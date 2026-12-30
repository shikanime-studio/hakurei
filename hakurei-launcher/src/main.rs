//! Hakurei's launcher. Players install this, and it installs the game: it signs
//! them in, downloads the game, keeps both up to date and starts the game.
//!
//! - `downloads` — what the download server offers
//! - `install` — the folder with the launcher and the game
//! - `update` — what has to be done, in order
//! - `session` — the same, with the player's answers
//! - `window` — shows it, with the `window` feature. Else the terminal does

// Without a terminal behind the window.
#![cfg_attr(
    all(feature = "window", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod downloads;
mod install;
mod session;
#[cfg(test)]
mod tests;
mod update;
#[cfg(feature = "window")]
mod window;

use hakurei_login::session_store::KeyringStore;

fn launcher() -> Result<update::Launcher, String> {
    Ok(update::Launcher {
        site: downloads::site(),
        platform: downloads::platform(),
        home: install::Home::find()?,
        // The one of the game, which then opens signed in.
        store: Box::new(KeyringStore),
    })
}

#[cfg(feature = "window")]
fn main() {
    window::open(launcher());
}

#[cfg(not(feature = "window"))]
#[tokio::main]
async fn main() -> std::process::ExitCode {
    use session::Shown;
    use update::Step;

    let launcher = match launcher() {
        Ok(launcher) => launcher,
        Err(e) => {
            eprintln!("{e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let (press, pressed) = tokio::sync::mpsc::unbounded_channel();
    let press = std::cell::Cell::new(Some(press));
    let failed = std::cell::Cell::new(false);
    session::run(launcher, pressed, |shown| match shown {
        // There is nobody to press a button, so signing in starts by itself and
        // a failure ends it.
        Shown::SignIn => {
            let sender = press.take();
            if let Some(sender) = &sender {
                let _ = sender.send(());
            }
            press.set(sender);
        }
        Shown::SigningIn => println!("Sign in with your browser."),
        Shown::Failed(e) => {
            eprintln!("{e}");
            failed.set(true);
            press.set(None);
        }
        Shown::Step(Step::Looking) => println!("Looking for a new version."),
        Shown::Step(Step::Starting) => println!("Starting the game."),
        Shown::Step(Step::Downloading { done, size }) if done == size => println!("Downloaded."),
        Shown::Step(Step::Downloading { .. }) | Shown::Done => {}
    })
    .await;
    match failed.get() {
        true => std::process::ExitCode::FAILURE,
        false => std::process::ExitCode::SUCCESS,
    }
}
