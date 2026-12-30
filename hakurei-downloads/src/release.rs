//! A release, read from its folder:
//!
//! ```text
//! version                    0.1.0+e27416f
//! windows-x86_64/game        what the launcher downloads and starts
//! windows-x86_64/launcher
//! windows-x86_64/installer   what people download from the page
//! content/plants/pine.png    pictures and fonts, the same on every platform
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Game,
    Launcher,
    Installer,
}

impl Kind {
    const ALL: [(Self, &str); 3] = [
        (Self::Game, "game"),
        (Self::Launcher, "launcher"),
        (Self::Installer, "installer"),
    ];
}

#[derive(Debug, Clone, Serialize)]
pub struct File {
    /// The system and the processor, such as `windows-x86_64`.
    pub platform: String,
    pub kind: Kind,
    pub size: u64,
    pub sha256: String,
    #[serde(skip)]
    pub path: PathBuf,
}

impl File {
    /// The name that a browser gives it.
    pub fn saved_as(&self) -> &'static str {
        match (self.kind, self.platform.starts_with("windows-")) {
            (Kind::Installer, true) => "hakurei-setup.exe",
            (Kind::Installer, false) => "install.sh",
            (Kind::Launcher, true) => "hakurei.exe",
            (Kind::Launcher, false) => "hakurei",
            (Kind::Game, true) => "hakurei-game.exe",
            (Kind::Game, false) => "hakurei-game",
        }
    }
}

/// A file that the game reads, such as a picture or a font.
#[derive(Debug, Clone, Serialize)]
pub struct Content {
    /// Where it belongs in the folder of the content, with `/` between names.
    pub path: String,
    pub size: u64,
    pub sha256: String,
    #[serde(skip)]
    pub file: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct Release {
    pub version: String,
    pub files: Vec<File>,
    pub content: Vec<Content>,
}

/// The size and the hash of a file.
fn measure(path: &Path) -> std::io::Result<(u64, String)> {
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut std::fs::File::open(path)?, &mut hash)?;
    let hash = hash.finalize();
    Ok((
        size,
        hash.iter().map(|byte| format!("{byte:02x}")).collect(),
    ))
}

/// Every file in `folder`, whose own path is `at`.
fn content(folder: &Path, at: &str, found: &mut Vec<Content>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().into_string().map_err(|name| {
            std::io::Error::other(format!("{} is not a name for content", name.display()))
        })?;
        let path = format!("{at}{name}");
        if entry.path().is_dir() {
            content(&entry.path(), &format!("{path}/"), found)?;
        } else {
            let (size, sha256) = measure(&entry.path())?;
            found.push(Content {
                path,
                size,
                sha256,
                file: entry.path(),
            });
        }
    }
    Ok(())
}

impl Release {
    /// Read the folder, and hash what is in it. It must not change after that.
    pub fn read(folder: &Path) -> std::io::Result<Self> {
        let version = std::fs::read_to_string(folder.join("version"))?
            .trim()
            .to_owned();
        let mut files = Vec::new();
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let Ok(platform) = entry.file_name().into_string() else {
                continue;
            };
            for (kind, name) in Kind::ALL {
                let path = entry.path().join(name);
                if !path.is_file() {
                    continue;
                }
                let (size, sha256) = measure(&path)?;
                files.push(File {
                    platform: platform.clone(),
                    kind,
                    size,
                    sha256,
                    path,
                });
            }
        }
        files.sort_by(|a, b| a.platform.cmp(&b.platform));
        let mut found = Vec::new();
        let folder = folder.join("content");
        if folder.is_dir() {
            content(&folder, "", &mut found)?;
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Self {
            version,
            files,
            content: found,
        })
    }

    pub fn file(&self, platform: &str, kind: Kind) -> Option<&File> {
        self.files
            .iter()
            .find(|file| file.platform == platform && file.kind == kind)
    }
}
