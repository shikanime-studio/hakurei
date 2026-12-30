//! What the launcher does when it opens: bring itself and the game up to date,
//! with a sign-in where one is needed, and start the game.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hakurei_login::session_store::{self, SessionStore};
use hakurei_login::{AuthConfig, Session};

use crate::downloads::{Kind, Offer, Refused, Site};
use crate::install::{self, Home};

const SETTLES: Duration = Duration::from_secs(1);

/// Where the launcher is, for who looks at it.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Looking,
    Downloading { done: u64, size: u64 },
    Starting,
}

/// How it ended.
#[derive(Debug)]
pub enum End {
    /// The game runs.
    Playing,
    /// The launcher was replaced, and its new version has to run.
    Restart,
    /// The game can only be downloaded by someone who signs in.
    SignIn(Box<AuthConfig>),
}

pub struct Launcher {
    pub site: String,
    pub platform: String,
    pub home: Home,
    pub store: Box<dyn SessionStore>,
}

/// A file to download, and where it goes.
struct Wanted<'a> {
    size: u64,
    sha256: &'a str,
    to: PathBuf,
    /// Whether the system runs it.
    program: bool,
}

fn differs(installed: &Path, sha256: &str) -> bool {
    install::hash_of(installed).as_deref() != Some(sha256)
}

impl Launcher {
    /// Go as far as possible without asking anything. `session` is who just
    /// signed in.
    pub async fn run(&self, session: Option<Session>, step: impl Fn(Step)) -> Result<End, String> {
        step(Step::Looking);
        install::tidy(&self.home);
        let site = Site::new(&self.site)?;
        let offer = match site.offer().await {
            Ok(offer) => offer,
            // What is there can be played, even if its update has to wait.
            Err(e) if self.home.game().exists() => {
                eprintln!("launcher: {e}");
                return self.play(self.home.remembered().as_ref(), step).await;
            }
            Err(e) => return Err(e),
        };
        self.home.remember(&offer);

        // The launcher first, as a new game can need a new one.
        let part = self.home.part();
        if let Some(file) = offer.release.file(&self.platform, Kind::Launcher)
            && differs(self.home.launcher(), &file.sha256)
        {
            let size = file.size;
            let progress = |done| step(Step::Downloading { done, size });
            let done = site.download((size, &file.sha256), None, &part, progress);
            match done.await {
                Ok(()) => {
                    install::replace(&part, self.home.launcher())?;
                    return Ok(End::Restart);
                }
                // An old launcher is better than none.
                Err(e) => eprintln!("launcher: not updated: {e:?}"),
            }
        }

        if offer.release.file(&self.platform, Kind::Game).is_none() && !self.home.game().exists() {
            return Err(format!("There is no game for {} yet.", self.platform));
        }
        let wanted = self.wanted(&offer)?;
        if !wanted.is_empty() {
            let just_signed_in = session.is_some();
            let session = match (session, &offer.sign_in) {
                (None, Some(at)) => self.resume(&at.clone().into()).await,
                (session, _) => session,
            };
            let token = session.as_ref().map(|s| s.id_token.as_str());
            match self.fetch(&site, &wanted, token, &step).await {
                Ok(()) => {}
                Err(Refused::SignIn) => {
                    return match offer.sign_in {
                        Some(at) if !just_signed_in => Ok(End::SignIn(Box::new(at.into()))),
                        _ => Err("The download server did not accept your sign-in.".into()),
                    };
                }
                Err(Refused::Failed(e)) => return Err(e),
            }
        }
        self.play(Some(&offer), step).await
    }

    /// Keep who signed in, so that updates come without asking.
    pub fn signed_in(&self, session: &Session) {
        session_store::persist(&*self.store, session);
    }

    async fn resume(&self, at: &AuthConfig) -> Option<Session> {
        session_store::restore_session(at, &*self.store)
            .await
            .inspect_err(|e| eprintln!("launcher: {e}"))
            .ok()
    }

    /// What is installed and differs from the release: the content, and then the
    /// game. An older release counts too: that is how a bad one is taken back.
    fn wanted<'a>(&self, offer: &'a Offer) -> Result<Vec<Wanted<'a>>, String> {
        let mut wanted = Vec::new();
        let mut kept = HashSet::new();
        for content in &offer.release.content {
            let to = self.home.content_file(content).ok_or_else(|| {
                format!("The release has a file with a bad name: {}", content.path)
            })?;
            if differs(&to, &content.sha256) {
                wanted.push(Wanted {
                    size: content.size,
                    sha256: &content.sha256,
                    to: to.clone(),
                    program: false,
                });
            }
            kept.insert(to);
        }
        // A release without any is not a reason to delete what the game shows.
        if !kept.is_empty() {
            install::sweep(&self.home, &kept);
        }
        let game = offer.release.file(&self.platform, Kind::Game);
        wanted.extend(game.and_then(|file| {
            let to = self.home.game();
            differs(&to, &file.sha256).then_some(Wanted {
                size: file.size,
                sha256: &file.sha256,
                to,
                program: true,
            })
        }));
        Ok(wanted)
    }

    /// Download them one after the other, each in its place once it is complete.
    /// What was done stays done when a later one fails.
    async fn fetch(
        &self,
        site: &Site,
        wanted: &[Wanted<'_>],
        token: Option<&str>,
        step: &impl Fn(Step),
    ) -> Result<(), Refused> {
        let part = self.home.part();
        let size = wanted.iter().map(|file| file.size).sum();
        let mut before = 0;
        for file in wanted {
            site.download((file.size, file.sha256), token, &part, |done| {
                step(Step::Downloading {
                    done: before + done,
                    size,
                })
            })
            .await
            .inspect_err(|_| drop(std::fs::remove_file(&part)))?;
            match file.program {
                true => install::replace(&part, &file.to),
                false => install::place(&part, &file.to),
            }
            .map_err(Refused::Failed)?;
            before += file.size;
        }
        Ok(())
    }

    async fn play(&self, offer: Option<&Offer>, step: impl Fn(Step)) -> Result<End, String> {
        step(Step::Starting);
        let mut game = self.home.play(offer)?;
        // Long enough to notice one that can't start, for want of a library.
        tokio::time::sleep(SETTLES).await;
        match game.try_wait() {
            Ok(Some(status)) if !status.success() => Err(format!(
                "The game stopped as soon as it started ({status})."
            )),
            _ => Ok(End::Playing),
        }
    }
}
