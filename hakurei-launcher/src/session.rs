//! One run of the launcher, from opening it to playing. Whatever shows it hears
//! [`Shown`] and answers with a press of its only button.

use tokio::sync::mpsc::UnboundedReceiver;

use crate::update::{End, Launcher, Step};

/// What there is to see.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Step(Step),
    /// The button signs in.
    SignIn,
    /// The browser is open. The button opens it again.
    SigningIn,
    /// The button tries again.
    Failed(String),
    Done,
}

const RESTARTED: &str = "HAKUREI_LAUNCHER_RESTARTED";

pub async fn run(launcher: Launcher, mut pressed: UnboundedReceiver<()>, show: impl Fn(Shown)) {
    let mut session = None;
    loop {
        let end = launcher
            .run(session.take(), |step| show(Shown::Step(step)))
            .await;
        let failed = match end {
            Ok(End::Playing) => return show(Shown::Done),
            Ok(End::Restart) => match restart(&launcher) {
                Ok(()) => return show(Shown::Done),
                Err(e) => e,
            },
            Ok(End::SignIn(at)) => {
                show(Shown::SignIn);
                if pressed.recv().await.is_none() {
                    return;
                }
                let signed_in = loop {
                    show(Shown::SigningIn);
                    tokio::select! {
                        signed_in = hakurei_login::login(&at) => break signed_in,
                        again = pressed.recv() => if again.is_none() { return },
                    }
                };
                match signed_in {
                    Ok(new) => {
                        launcher.signed_in(&new);
                        session = Some(new);
                        continue;
                    }
                    Err(e) => format!("You are not signed in ({e})."),
                }
            }
            Err(e) => e,
        };
        show(Shown::Failed(failed));
        if pressed.recv().await.is_none() {
            return;
        }
    }
}

/// Run the launcher that took the place of this one.
fn restart(launcher: &Launcher) -> Result<(), String> {
    // Not forever, if the file that is offered never matches.
    if std::env::var_os(RESTARTED).is_some() {
        return Err("The launcher could not update itself.".into());
    }
    let mut next = std::process::Command::new(launcher.home.launcher());
    crate::install::start(next.env(RESTARTED, "1"))
        .map(drop)
        .map_err(|e| format!("The new launcher does not start ({e})."))
}
