//! SocialService: names, groups, and what players say to each other (ADR-0014).

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::{Stream, StreamExt as _};
use tonic::{Request, Response, Status};

use crate::accounts::{AccountStore, NameError, Player};
use crate::auth;
use crate::battles::Battles;
use crate::cluster::{Cluster, PEER_TIMEOUT};
use crate::groups::{GroupError, GroupStore, Refusal};
use crate::locations::LocationStore;
use crate::sheet::SheetStore;
use crate::world::say_request::To;
use crate::world::social_event::Event;
use crate::world::social_service_server::SocialService;
use crate::world::{
    self, AnswerInvitationRequest, BattleCall, ChatMessage, GetGroupRequest, GetProfileRequest,
    Group, GroupChanged, GroupMember, InvitationDeclined, InviteRequest, InviteResponse,
    LeaveGroupRequest, ListenRequest, Location, RenameRequest, SayRequest, SayResponse,
    SocialEvent,
};

/// Longest message, in characters.
const LONGEST_TEXT: usize = 200;
/// A player may send this many messages at once, and then one for every
/// `PAUSE`. Each server counts for itself.
const BURST: u32 = 5;
const PAUSE: Duration = Duration::from_secs(1);

/// Carries events to players on any server.
pub type Post = hakurei_gameserver::post::Post<SocialEvent>;

#[derive(Clone)]
pub struct SocialServiceImpl {
    pub accounts: AccountStore,
    pub locations: LocationStore,
    pub sheets: SheetStore,
    pub groups: GroupStore,
    pub battles: Battles,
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

impl From<GroupError> for Status {
    fn from(e: GroupError) -> Self {
        let refusal = match e {
            GroupError::Database(e) => return storage_failed(e),
            GroupError::Refused(refusal) => refusal,
        };
        match refusal {
            Refusal::Full => Status::failed_precondition("the group is full"),
            Refusal::Grouped => Status::failed_precondition("already in a group"),
            Refusal::NotInvited => Status::not_found("the invitation is over"),
        }
    }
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

    /// Tell players about something. Those who miss it lose nothing that they
    /// cannot ask for, so a failure does not undo what has happened.
    async fn tell(&self, to: Vec<i64>, event: Event) {
        let event = SocialEvent { event: Some(event) };
        if let Err(e) = self.post.send(to, &event).await {
            tracing::warn!(error = %e, "players were not told");
        }
    }

    /// The player's group as they see it.
    async fn group(&self, player: i64) -> Result<Response<Group>, Status> {
        let group = self.read_group(player).await.map_err(storage_failed)?;
        Ok(Response::new(group))
    }

    /// How to join a battle, if it waits for that.
    async fn battle_call(&self, battle_id: u64) -> Option<BattleCall> {
        // Without an answer, the player's client asks again.
        let state = self.battles.peek(battle_id).await.ok()??;
        if !state.waiting {
            return None;
        }
        let (entity, _) = state.seats.iter().find(|(_, seat)| !seat.picked)?;
        let class = state.world.entities.get(entity)?.class;
        Some(BattleCall {
            battle_id,
            scenario: state.scenario,
            class,
        })
    }

    async fn read_group(&self, player: i64) -> Result<Group, sqlx::Error> {
        let mut group = Group::default();
        let members = self.groups.members(player).await?;
        for (subject, player) in self.accounts.by_number(&members).await? {
            let standing = if self.locations.present(&subject).await? {
                Some(self.locations.load(&subject).await?)
            } else {
                None
            };
            let call = match standing.and_then(|standing| standing.battle) {
                Some(battle) => self.battle_call(battle).await,
                None => None,
            };
            group.members.push(GroupMember {
                player: Some(player.into()),
                level: self.sheets.load(&subject).await?.level,
                location: standing.map(Location::from),
                call,
            });
        }
        let hosts = self.groups.invitations(player).await?;
        let hosts = self.accounts.by_number(&hosts).await?;
        group.invitations = hosts.into_iter().map(|(_, host)| host.into()).collect();
        Ok(group)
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
        let to_group = matches!(to, Some(To::Group(_)));
        let (mut hearers, whisper_to) = match to {
            Some(To::Nearby(_)) => {
                let nearby = self.nearby(&subject).await.map_err(storage_failed)?;
                (nearby, None)
            }
            Some(To::Whisper(name)) => {
                let other = self.present(name.trim()).await?;
                (vec![other.number], Some(other.into()))
            }
            Some(To::Group(_)) => {
                let members = self.groups.members(player.number).await;
                let members = members.map_err(storage_failed)?;
                if members.is_empty() {
                    return Err(Status::failed_precondition("you are not in a group"));
                }
                (members, None)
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
            to_group,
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

    async fn get_group(
        &self,
        request: Request<GetGroupRequest>,
    ) -> Result<Response<Group>, Status> {
        let (_, player) = self.caller(&request).await?;
        self.group(player.number).await
    }

    async fn invite(
        &self,
        request: Request<InviteRequest>,
    ) -> Result<Response<InviteResponse>, Status> {
        let (_, player) = self.caller(&request).await?;
        self.patience.spend(player.number, Instant::now())?;
        let guest = self.present(request.into_inner().name.trim()).await?;
        if guest.number == player.number {
            return Err(Status::invalid_argument("you cannot invite yourself"));
        }
        match self.groups.invite(player.number, guest.number).await {
            Err(GroupError::Refused(Refusal::Grouped)) => {
                let why = format!("{} is already in a group", guest.name);
                return Err(Status::failed_precondition(why));
            }
            invited => invited?,
        }
        let changed = Event::GroupChanged(GroupChanged {});
        self.tell(vec![guest.number], changed).await;
        Ok(Response::new(InviteResponse {}))
    }

    async fn answer_invitation(
        &self,
        request: Request<AnswerInvitationRequest>,
    ) -> Result<Response<Group>, Status> {
        let (_, player) = self.caller(&request).await?;
        let AnswerInvitationRequest { from, accept } = request.into_inner();
        let (host, guest) = (from as i64, player.number);
        if accept {
            let members = self.groups.accept(host, guest).await?;
            self.tell(members, Event::GroupChanged(GroupChanged {}))
                .await;
        } else {
            let open = self.groups.decline(host, guest).await;
            if open.map_err(storage_failed)? {
                let by = Some(player.into());
                let declined = Event::InvitationDeclined(InvitationDeclined { by });
                self.tell(vec![host], declined).await;
            }
        }
        self.group(guest).await
    }

    async fn leave_group(
        &self,
        request: Request<LeaveGroupRequest>,
    ) -> Result<Response<Group>, Status> {
        let (_, player) = self.caller(&request).await?;
        let left = self.groups.leave(player.number).await;
        let mut told = left.map_err(storage_failed)?;
        if !told.is_empty() {
            // The player's other clients.
            told.push(player.number);
            self.tell(told, Event::GroupChanged(GroupChanged {})).await;
        }
        self.group(player.number).await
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
