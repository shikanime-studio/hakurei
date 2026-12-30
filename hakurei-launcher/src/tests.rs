//! The launcher against a download server that lives in the test. The game is a
//! shell script, so these need Unix.
#![cfg(unix)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hakurei_login::Session;
use hakurei_login::session_store::{SessionStore, StoredSession};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::downloads::hex;
use crate::install::Home;
use crate::update::{End, Launcher, Step};

struct NoStore;

impl SessionStore for NoStore {
    fn save(&self, _: &StoredSession) -> Result<(), String> {
        Ok(())
    }
    fn load(&self) -> Result<Option<StoredSession>, String> {
        Ok(None)
    }
    fn delete(&self) -> Result<(), String> {
        Ok(())
    }
}

/// What the server gives, which a test can change while it runs.
#[derive(Clone, Default)]
struct Files {
    game: String,
    launcher: Option<String>,
    /// Sent in place of the game, which stays announced.
    damaged: Option<String>,
    /// Pictures and fonts: the path and what is in it.
    content: Vec<(&'static str, &'static str)>,
    /// What was downloaded, to see that nothing is fetched twice.
    asked: Vec<String>,
}

const TOKEN: &str = "a-good-token";

struct Server {
    site: String,
    files: Arc<Mutex<Files>>,
    task: tokio::task::JoinHandle<()>,
}

fn file(kind: &str, content: &str) -> serde_json::Value {
    serde_json::json!({
        "platform": "test",
        "kind": kind,
        "size": content.len(),
        "sha256": hex(&Sha256::digest(content)),
    })
}

fn answer(files: &mut Files, asked: &str) -> (u16, String) {
    let path = asked.split_whitespace().nth(1).unwrap_or_default();
    let signed_in = asked.contains(&format!("Bearer {TOKEN}"));
    files.asked.push(path.to_owned());
    let content = files.content.iter().find(|(_, c)| path == address(c));
    match path {
        "/api/launcher" => {
            let mut offered = vec![file("game", &files.game)];
            offered.extend(files.launcher.as_deref().map(|l| file("launcher", l)));
            let content: Vec<_> = files
                .content
                .iter()
                .map(|(path, content)| {
                    let mut file = file("content", content);
                    file["path"] = (*path).into();
                    file
                })
                .collect();
            let offer = serde_json::json!({
                "release": { "version": "1", "files": offered, "content": content },
                "gameServer": "http://game.test:1",
                "signIn": {
                    "issuer": "http://127.0.0.1:1",
                    "clientId": "hakurei",
                    "scope": "openid",
                },
            });
            (200, offer.to_string())
        }
        _ if path == address(&files.game) => match signed_in {
            true => (200, files.damaged.clone().unwrap_or(files.game.clone())),
            false => (401, String::new()),
        },
        _ if content.is_some() => match (signed_in, content) {
            (true, Some((_, content))) => (200, (*content).into()),
            _ => (401, String::new()),
        },
        _ => match &files.launcher {
            Some(launcher) if path == address(launcher) => (200, launcher.clone()),
            _ => (404, String::new()),
        },
    }
}

fn address(content: &str) -> String {
    format!("/api/files/{}", hex(&Sha256::digest(content)))
}

async fn serve(files: Files) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
    let files = Arc::new(Mutex::new(files));
    let shared = files.clone();
    let task = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0; 8192];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let (status, body) = answer(
                &mut shared.lock().unwrap(),
                &String::from_utf8_lossy(&buf[..n]),
            );
            let head = format!(
                "HTTP/1.1 {status} x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all((head + &body).as_bytes()).await;
        }
    });
    Server { site, files, task }
}

/// A folder of its own for each test.
fn folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("hakurei-launcher-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn launcher(server: &Server, folder: &std::path::Path) -> Launcher {
    Launcher {
        site: server.site.clone(),
        platform: "test".into(),
        home: Home::at(folder),
        store: Box::new(NoStore),
    }
}

fn someone(token: &str) -> Option<Session> {
    Some(Session {
        id_token: token.into(),
        subject: "p1".into(),
        display_name: "reimu".into(),
        refresh_token: None,
        expires_at: None,
    })
}

/// A game that writes down where it was told to play.
fn game(folder: &std::path::Path, version: &str) -> String {
    format!(
        "#!/bin/sh\necho {version} $HAKUREI_SERVER >> {}/played\n",
        folder.display()
    )
}

fn played(folder: &std::path::Path) -> String {
    std::fs::read_to_string(folder.join("played")).unwrap_or_default()
}

#[tokio::test]
async fn who_signs_in_gets_the_game_and_its_updates() {
    let folder = folder("updates");
    let server = serve(Files {
        game: game(&folder, "one"),
        ..Files::default()
    })
    .await;
    let launcher = launcher(&server, &folder);

    let end = launcher.run(None, |_| {}).await.unwrap();
    let End::SignIn(at) = end else {
        panic!("{end:?}")
    };
    assert_eq!(at.client_id, "hakurei");
    assert!(!launcher.home.game().exists());

    let steps = Mutex::new(Vec::new());
    let end = launcher
        .run(someone(TOKEN), |step| steps.lock().unwrap().push(step))
        .await;
    assert!(matches!(end, Ok(End::Playing)), "{end:?}");
    assert_eq!(played(&folder), "one http://game.test:1\n");
    let steps = steps.into_inner().unwrap();
    assert!(
        steps
            .iter()
            .any(|step| matches!(step, Step::Downloading { done, size } if done == size))
    );

    // Up to date: nobody has to sign in to play.
    let end = launcher.run(None, |_| {}).await;
    assert!(matches!(end, Ok(End::Playing)), "{end:?}");

    server.files.lock().unwrap().game = game(&folder, "two");
    let end = launcher.run(someone(TOKEN), |_| {}).await;
    assert!(matches!(end, Ok(End::Playing)), "{end:?}");
    assert!(played(&folder).ends_with("two http://game.test:1\n"));
    assert!(!launcher.home.part().exists());
}

#[tokio::test]
async fn a_refused_sign_in_does_not_ask_again_and_again() {
    let folder = folder("refused");
    let server = serve(Files {
        game: game(&folder, "one"),
        ..Files::default()
    })
    .await;
    let refused = launcher(&server, &folder)
        .run(someone("a-bad-token"), |_| {})
        .await
        .unwrap_err();
    assert!(refused.contains("did not accept"), "{refused}");
}

#[tokio::test]
async fn a_damaged_download_leaves_the_installed_game() {
    let folder = folder("damaged");
    let server = serve(Files {
        game: game(&folder, "one"),
        ..Files::default()
    })
    .await;
    let launcher = launcher(&server, &folder);
    launcher.run(someone(TOKEN), |_| {}).await.unwrap();

    {
        let mut files = server.files.lock().unwrap();
        files.game = game(&folder, "two");
        // As long as the right one, and then longer.
        files.damaged = Some(game(&folder, "bad"));
    }
    for longer in ["", " and much more"] {
        if let Some(damaged) = &mut server.files.lock().unwrap().damaged {
            damaged.push_str(longer);
        }
        let failed = launcher.run(someone(TOKEN), |_| {}).await.unwrap_err();
        assert!(failed.contains("damaged"), "{failed}");
        assert!(!launcher.home.part().exists());
    }
    let installed = std::fs::read_to_string(launcher.home.game()).unwrap();
    assert_eq!(installed, game(&folder, "one"));
}

#[tokio::test]
async fn the_game_starts_without_the_download_server() {
    let folder = folder("offline");
    let server = serve(Files {
        game: game(&folder, "one"),
        ..Files::default()
    })
    .await;
    let launcher = launcher(&server, &folder);
    launcher.run(someone(TOKEN), |_| {}).await.unwrap();
    server.task.abort();
    let _ = server.task.await;

    let end = launcher.run(None, |_| {}).await;
    assert!(matches!(end, Ok(End::Playing)), "{end:?}");
    // It still knows where to play.
    assert_eq!(
        played(&folder),
        "one http://game.test:1\none http://game.test:1\n"
    );
}

#[tokio::test]
async fn the_launcher_replaces_itself_first() {
    let folder = folder("itself");
    std::fs::write(folder.join("hakurei"), "old launcher").unwrap();
    let server = serve(Files {
        game: game(&folder, "one"),
        launcher: Some("new launcher".into()),
        ..Files::default()
    })
    .await;
    let launcher = launcher(&server, &folder);
    let end = launcher.run(None, |_| {}).await;
    assert!(matches!(end, Ok(End::Restart)), "{end:?}");
    assert_eq!(
        std::fs::read_to_string(launcher.home.launcher()).unwrap(),
        "new launcher"
    );
    // The new one goes on to the game.
    let end = launcher.run(None, |_| {}).await;
    assert!(matches!(end, Ok(End::SignIn(_))), "{end:?}");
}

#[tokio::test]
async fn a_game_that_can_not_start_says_so() {
    let folder = folder("broken");
    let server = serve(Files {
        game: "#!/bin/sh\nexit 127\n".into(),
        ..Files::default()
    })
    .await;
    let failed = launcher(&server, &folder)
        .run(someone(TOKEN), |_| {})
        .await
        .unwrap_err();
    assert!(failed.contains("stopped as soon as it started"), "{failed}");
}

/// A file that is still open for writing can not be started yet.
#[cfg(target_os = "linux")]
#[test]
fn a_game_that_is_still_being_written_starts_a_moment_later() {
    use std::os::unix::fs::PermissionsExt;
    let path = folder("busy").join("game");
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let writing = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    let mut game = std::process::Command::new(&path);
    let busy = game.spawn().unwrap_err();
    assert_eq!(busy.kind(), std::io::ErrorKind::ExecutableFileBusy);
    let done = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(writing);
    });
    assert!(
        crate::install::start(&mut game)
            .unwrap()
            .wait()
            .unwrap()
            .success()
    );
    done.join().unwrap();
}

#[tokio::test]
async fn only_the_pictures_that_changed_are_downloaded() {
    let folder = folder("content");
    let server = serve(Files {
        game: game(&folder, "one"),
        content: vec![
            ("plants/pine.png", "a pine"),
            ("plants/bush.png", "a bush"),
            ("fonts/serif.ttf", "a font"),
        ],
        ..Files::default()
    })
    .await;
    let launcher = launcher(&server, &folder);
    let end = launcher.run(None, |_| {}).await;
    assert!(matches!(end, Ok(End::SignIn(_))), "{end:?}");
    launcher.run(someone(TOKEN), |_| {}).await.unwrap();
    let read = |path: &str| std::fs::read_to_string(folder.join("content").join(path)).ok();
    assert_eq!(read("plants/pine.png").as_deref(), Some("a pine"));
    assert_eq!(read("fonts/serif.ttf").as_deref(), Some("a font"));

    {
        let mut files = server.files.lock().unwrap();
        files.asked.clear();
        // One is new, one is gone and one stays.
        files.content = vec![
            ("plants/pine.png", "a taller pine"),
            ("fonts/serif.ttf", "a font"),
        ];
    }
    let sizes = Mutex::new(Vec::new());
    launcher
        .run(someone(TOKEN), |step| {
            if let Step::Downloading { size, .. } = step {
                sizes.lock().unwrap().push(size);
            }
        })
        .await
        .unwrap();
    assert_eq!(read("plants/pine.png").as_deref(), Some("a taller pine"));
    assert_eq!(read("plants/bush.png"), None);
    assert_eq!(read("fonts/serif.ttf").as_deref(), Some("a font"));
    let asked = server.files.lock().unwrap().asked.clone();
    assert_eq!(asked, ["/api/launcher".into(), address("a taller pine")]);
    assert_eq!(sizes.into_inner().unwrap(), [13]);
}

#[tokio::test]
async fn content_stays_in_its_folder() {
    for bad in [
        "../hakurei",
        "/etc/passwd",
        "a/../../b",
        "C:\\b",
        "a\\..\\b",
        "",
    ] {
        let folder = folder("outside");
        let server = serve(Files {
            game: game(&folder, "one"),
            content: vec![(bad, "surprise")],
            ..Files::default()
        })
        .await;
        let failed = launcher(&server, &folder)
            .run(someone(TOKEN), |_| {})
            .await
            .unwrap_err();
        assert!(failed.contains("bad name"), "{bad}: {failed}");
    }
}
