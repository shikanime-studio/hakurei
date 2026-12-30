//! The folder that holds the launcher and the game, side by side.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command};

use sha2::{Digest, Sha256};

use crate::downloads::{Content, Offer, hex};

const EXE: &str = std::env::consts::EXE_SUFFIX;

/// Where everything is installed.
#[derive(Debug, Clone)]
pub struct Home {
    folder: PathBuf,
    launcher: PathBuf,
}

impl Home {
    /// Beside the launcher that runs, unless `HAKUREI_HOME` says otherwise. Ask
    /// before anything is replaced: Linux loses the path of a replaced program.
    pub fn find() -> Result<Self, String> {
        let launcher = std::env::current_exe().map_err(|e| e.to_string())?;
        let folder = match std::env::var_os("HAKUREI_HOME") {
            Some(folder) => folder.into(),
            None => launcher.parent().ok_or("no folder")?.to_path_buf(),
        };
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        Ok(Self { folder, launcher })
    }

    #[cfg(test)]
    pub fn at(folder: &Path) -> Self {
        Self {
            folder: folder.to_path_buf(),
            launcher: folder.join(format!("hakurei{EXE}")),
        }
    }

    pub fn game(&self) -> PathBuf {
        self.folder.join(format!("hakurei-game{EXE}"))
    }

    /// Where the game looks for its pictures and fonts.
    fn content(&self) -> PathBuf {
        self.folder.join("content")
    }

    /// The place of one of them. `None` if it would be outside of the folder.
    pub fn content_file(&self, content: &Content) -> Option<PathBuf> {
        let path = Path::new(&content.path);
        let inside = path.file_name().is_some()
            && !content.path.contains(['\\', ':'])
            && path.components().all(|c| matches!(c, Component::Normal(_)));
        inside.then(|| self.content().join(path))
    }

    pub fn launcher(&self) -> &Path {
        &self.launcher
    }

    /// Where a download goes until all of it is there.
    pub fn part(&self) -> PathBuf {
        // Of this process, as two launchers can run at once.
        self.folder.join(format!("{}.part", std::process::id()))
    }

    fn offer_path(&self) -> PathBuf {
        self.folder.join("launcher.json")
    }

    /// Keep what the server said, to start the game without a connection.
    pub fn remember(&self, offer: &Offer) {
        let kept = serde_json::to_string_pretty(offer)
            .map_err(|e| e.to_string())
            .and_then(|json| std::fs::write(self.offer_path(), json).map_err(|e| e.to_string()));
        if let Err(e) = kept {
            eprintln!("launcher: the offer was not kept: {e}");
        }
    }

    pub fn remembered(&self) -> Option<Offer> {
        serde_json::from_str(&std::fs::read_to_string(self.offer_path()).ok()?).ok()
    }

    /// Start the game, told where to play.
    pub fn play(&self, offer: Option<&Offer>) -> Result<Child, String> {
        let mut game = Command::new(self.game());
        if let Some(server) = offer.and_then(|offer| offer.game_server.as_ref()) {
            game.env("HAKUREI_SERVER", server);
        }
        if let Some(at) = offer.and_then(|offer| offer.sign_in.as_ref()) {
            game.env("SSO_ISSUER_URL", &at.issuer)
                .env("SSO_CLIENT_ID", &at.client_id)
                .env("SSO_SCOPES", &at.scope);
        }
        start(&mut game).map_err(|e| format!("The game does not start ({e})."))
    }
}

/// Start a program that may have been written a moment ago.
///
/// Another process started during the download holds the file open until it
/// runs its own program, and Linux refuses to start a file that is still open
/// for writing. That takes milliseconds, so wait for it instead of giving up.
pub fn start(program: &mut Command) -> std::io::Result<Child> {
    for _ in 0..40 {
        match program.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            started => return started,
        }
    }
    program.spawn()
}

/// The hash of a file, or `None` where there is none.
pub fn hash_of(path: &Path) -> Option<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path).ok()?, &mut hash).ok()?;
    Some(hex(&hash.finalize()))
}

/// Put a finished download in place of a picture or a font.
pub fn place(part: &Path, file: &Path) -> Result<(), String> {
    let folder = file.parent().unwrap_or(file);
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::rename(part, file))
        .map_err(|e| format!("{} can't be written ({e}).", file.display()))
}

/// Delete the content that is not in `wanted`, as the release no longer has it.
pub fn sweep(home: &Home, wanted: &HashSet<PathBuf>) {
    let mut folders = vec![home.content()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            // A link is not followed out of the folder.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if !wanted.contains(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn old(path: &Path) -> PathBuf {
    path.with_extension("old")
}

/// Put a finished download in place of a program, which can be running.
pub fn replace(part: &Path, program: &Path) -> Result<(), String> {
    let put = || -> std::io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(part, std::fs::Permissions::from_mode(0o755))?;
        }
        // Windows does not write over a program that runs, but renames it.
        if cfg!(windows) && program.exists() {
            let _ = std::fs::remove_file(old(program));
            std::fs::rename(program, old(program))?;
        }
        std::fs::rename(part, program)
    };
    put().map_err(|e| format!("{} can't be replaced ({e}).", program.display()))
}

/// Delete what [`replace`] left behind on Windows, once it no longer runs.
pub fn tidy(home: &Home) {
    if cfg!(windows) {
        for program in [&home.game(), home.launcher()] {
            let _ = std::fs::remove_file(old(program));
        }
    }
}
