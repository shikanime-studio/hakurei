//! SocialService: names, and what players say to each other (ADR-0014).

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::{Stream, StreamExt as _};
use tonic::{Request, Response, Status};

use crate::accounts::{AccountStore, NameError, Player};
use crate::auth;
use crate::cluster::{Cluster, PEER_TIMEOUT};
use crate::locations::LocationStore;
use crate::post::Post;
use crate::world::say_request::To;
use crate::world::social_event::Event;
use crate::world::social_service_server::SocialService;
use crate::world::{
    self, ChatMessage, GetProfileRequest, ListenRequest, RenameRequest, SayRequest, SayResponse,
    SocialEvent,
};

/// Longest message, in characters.
const LONGEST_TEXT: usize = 200;
/// A player may send this many messages at once, and then one for every
/// `PAUSE`. Each server counts for itself.
const BURST: u32 = 5;
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct SocialServiceImpl {
    pub accounts: AccountStore,
    pub locations: LocationStore,
    pub post: Post,
    pub cluster: Cluster,
    pub patience: Patience,
}

/// Slows down players who send too much.
#[derive(Clone, Default)]
pub struct Patience {
    /// When each player will have waited for all they sent.
    spent: Arc<Mutex<HashMap<i64, Instant>>>,
}

impl Patience {
    fn spend(&self, player: i64, now: Instant) -> Result<(), Status> {
        let mut spent = self.spent.lock().unwrap();
        if spent.len() > 1000 {
            spent.retain(|_, until| *until > now);
        }
        let until = spent.entry(player).or_insert(now);
        let next = (*until).max(now) + PAUSE;
        if next > now + PAUSE * BURST {
            return Err(Status::resource_exhausted("not so fast, wait a moment"));
        }
        *until = next;
        Ok(())
    }
}

fn storage_failed(e: sqlx::Error) -> Status {
    tracing::error!(error = %e, "social storage failed");
    Status::unavailable("storage failed, try again")
}

/// One line of visible text. Control characters could break the line, and the
/// marks that turn the writing direction could make it look like another one.
fn clean(text: &str) -> Result<String, Status> {
    let direction = |c| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let text: String = text
        .chars()
        .filter(|c| !direction(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text = text.trim();
    if text.is_empty() {
        return Err(Status::invalid_argument("the message is empty"));
    }
    if text.chars().count() > LONGEST_TEXT {
        return Err(Status::invalid_argument(format!(
            "a message has at most {LONGEST_TEXT} characters"
        )));
    }
    Ok(text.to_string())
}

impl SocialServiceImpl {
    async fn caller<T>(&self, request: &Request<T>) -> Result<(String, Player), Status> {
        let subject = auth::require_subject(request)?;
        let player = self.accounts.get_or_create(&subject).await;
        Ok((subject, player.map_err(storage_failed)?))
    }

    /// The players who hear what `subject` says aloud, without themselves.
    async fn nearby(&self, subject: &str) -> Result<Vec<i64>, sqlx::Error> {
        let here = self.locations.load(subject).await?.spot.cell;
        let others = self.locations.others(here, subject).await?;
        let others: Vec<_> = others.into_iter().map(|(subject, _)| subject).collect();
        let others = self.accounts.players(&others).await?;
        Ok(others.into_values().map(|player| player.number).collect())
    }

    /// The player called `name`, if they are in the game right now.
    async fn present(&self, name: &str) -> Result<Player, Status> {
        let found = self.accounts.find(name).await.map_err(storage_failed)?;
        let (subject, player) =
            found.ok_or_else(|| Status::not_found(format!("nobody is called {name}")))?;
        let present = self.locations.present(&subject).await;
        if !present.map_err(storage_failed)? {
            let away = format!("{} is not in Gensokyo right now", player.name);
            return Err(Status::failed_precondition(away));
        }
        Ok(player)
    }
}

#[async_trait::async_trait]
impl SocialService for SocialServiceImpl {
    async fn get_profile(
        &self,
        request: Request<GetProfileRequest>,
    ) -> Result<Response<world::Player>, Status> {
        let (_, player) = self.caller(&request).await?;
        Ok(Response::new(player.into()))
    }

    async fn rename(
        &self,
        request: Request<RenameRequest>,
    ) -> Result<Response<world::Player>, Status> {
        let (subject, player) = self.caller(&request).await?;
        self.patience.spend(player.number, Instant::now())?;
        let name = request.into_inner().name;
        match self.accounts.rename(&subject, &name).await {
            Ok(player) => Ok(Response::new(player.into())),
            Err(NameError::Invalid) => Err(Status::invalid_argument(
                "a name has 3 to 16 letters, digits or dashes, and starts with a letter",
            )),
            Err(NameError::Taken) => {
                Err(Status::already_exists(format!("{name} is already taken")))
            }
            Err(NameError::Database(e)) => Err(storage_failed(e)),
        }
    }

    async fn say(&self, request: Request<SayRequest>) -> Result<Response<SayResponse>, Status> {
        let (subject, player) = self.caller(&request).await?;
        let SayRequest { text, to } = request.into_inner();
        let text = clean(&text)?;
        self.patience.spend(player.number, Instant::now())?;
        let (mut hearers, whisper_to) = match to {
            Some(To::Nearby(_)) => {
                let nearby = self.nearby(&subject).await.map_err(storage_failed)?;
                (nearby, None)
            }
            Some(To::Whisper(name)) => {
                let other = self.present(name.trim()).await?;
                (vec![other.number], Some(other.into()))
            }
            None => return Err(Status::invalid_argument("who is the message for?")),
        };
        // The sender reads their own message in the same order as the others.
        if !hearers.contains(&player.number) {
            hearers.push(player.number);
        }
        let message = ChatMessage {
            from: Some(player.into()),
            text,
            whisper_to,
        };
        let event = SocialEvent {
            event: Some(Event::Message(message)),
        };
        self.post
            .send(hearers, &event)
            .await
            .map_err(storage_failed)?;
        Ok(Response::new(SayResponse {}))
    }

    type ListenStream = Pin<Box<dyn Stream<Item = Result<SocialEvent, Status>> + Send>>;

    async fn listen(
        &self,
        request: Request<ListenRequest>,
    ) -> Result<Response<Self::ListenStream>, Status> {
        let (_, player) = self.caller(&request).await?;
        let events = tokio::time::timeout(PEER_TIMEOUT, self.post.listen(player.number))
            .await
            .map_err(|_| Status::unavailable("this server cannot hear the others, try again"))?;
        let events = events.map(Ok).take_until(self.cluster.stopped());
        Ok(Response::new(Box::pin(events)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_one_visible_line() {
        assert_eq!(clean("  hi\n[Reimu] hello ").unwrap(), "hi [Reimu] hello");
        assert_eq!(clean("a\u{202e}b").unwrap(), "ab");
        assert_eq!(clean(&"霊".repeat(200)).unwrap().chars().count(), 200);
        for bad in ["", " \n ", "\u{202e}", &"a".repeat(201)] {
            assert!(clean(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn fast_talkers_wait() {
        let patience = Patience::default();
        let now = Instant::now();
        for _ in 0..BURST {
            patience.spend(1, now).unwrap();
        }
        assert!(patience.spend(1, now).is_err());
        assert!(patience.spend(2, now).is_ok(), "each player for themselves");
        assert!(patience.spend(1, now + PAUSE).is_ok());
        assert!(patience.spend(1, now + PAUSE).is_err());
    }
}
