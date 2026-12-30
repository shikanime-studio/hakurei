//! What the download server offers, and how a file is taken from it.
//!
//! The other side is `hakurei-downloads`. Older launchers have to understand what
//! it says, as this is how they get a new one.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use hakurei_login::{AuthConfig, REDIRECT_PORT};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Where the launcher looks for the game. `HAKUREI_SITE` overrides it, when the
/// launcher is built or when it runs.
pub fn site() -> String {
    std::env::var("HAKUREI_SITE")
        .ok()
        .or(option_env!("HAKUREI_SITE").map(str::to_owned))
        .filter(|site| !site.is_empty())
        .unwrap_or_else(|| "https://hakurei-downloads.i.shikanime.studio".into())
}

/// This computer, as the download server names it.
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// How to sign in somewhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
    pub issuer: String,
    pub client_id: String,
    pub scope: String,
}

impl From<SignIn> for AuthConfig {
    fn from(at: SignIn) -> Self {
        Self {
            issuer: at.issuer,
            client_id: at.client_id,
            redirect_port: REDIRECT_PORT,
            scopes: at.scope,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Game,
    Launcher,
    Installer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub platform: String,
    pub kind: Kind,
    pub size: u64,
    pub sha256: String,
}

/// A picture or a font of the game, which is the same on every platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Content {
    /// Where it belongs in the folder of the content, such as `plants/pine.png`.
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub files: Vec<File>,
    #[serde(default)]
    pub content: Vec<Content>,
}

impl Release {
    pub fn file(&self, platform: &str, kind: Kind) -> Option<&File> {
        self.files
            .iter()
            .find(|file| file.platform == platform && file.kind == kind)
    }
}

/// The answer of `/api/launcher`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub release: Release,
    /// Where the game is played.
    pub game_server: Option<String>,
    /// How to sign in, to download the game and to play. `None` lets anyone.
    pub sign_in: Option<SignIn>,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Sign in first, or again.
    SignIn,
    Failed(String),
}

/// The download server.
pub struct Site {
    url: String,
    client: reqwest::Client,
}

impl Site {
    pub fn new(url: &str) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // Without an end, but never silent for this long.
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let url = url.trim_end_matches('/').to_owned();
        Ok(Self { url, client })
    }

    pub async fn offer(&self) -> Result<Offer, String> {
        self.client
            .get(format!("{}/api/launcher", self.url))
            .send()
            .await
            .and_then(|answer| answer.error_for_status())
            .map_err(|e| format!("The download server can't be reached ({e})."))?
            .json()
            .await
            .map_err(|e| format!("The download server gave an answer that makes no sense ({e})."))
    }

    /// Write the file with this size and hash to `to`, and check that it is the
    /// right one. `progress` hears how many bytes there are so far.
    pub async fn download(
        &self,
        (size, sha256): (u64, &str),
        token: Option<&str>,
        to: &Path,
        progress: impl FnMut(u64),
    ) -> Result<(), Refused> {
        let mut asked = self.client.get(format!("{}/api/files/{sha256}", self.url));
        if let Some(token) = token {
            asked = asked.bearer_auth(token);
        }
        write(asked, (size, sha256), to, progress).await
    }
}

async fn write(
    asked: reqwest::RequestBuilder,
    (wanted, sha256): (u64, &str),
    to: &Path,
    mut progress: impl FnMut(u64),
) -> Result<(), Refused> {
    let failed = |e: &dyn std::fmt::Display| Refused::Failed(format!("The download failed ({e})."));
    let answer = asked.send().await.map_err(|e| failed(&e))?;
    if answer.status() == StatusCode::UNAUTHORIZED {
        return Err(Refused::SignIn);
    }
    if answer.status() == StatusCode::NOT_FOUND {
        return Err(Refused::Failed(
            "A new version came out just now. Try again.".into(),
        ));
    }
    let mut answer = answer.error_for_status().map_err(|e| failed(&e))?;

    let mut out = std::fs::File::create(to).map_err(|e| failed(&e))?;
    let mut hash = Sha256::new();
    let mut size = 0;
    while let Some(chunk) = answer.chunk().await.map_err(|e| failed(&e))? {
        size += chunk.len() as u64;
        // Never more than was said, whatever is sent.
        if size > wanted {
            break;
        }
        hash.update(&chunk);
        out.write_all(&chunk).map_err(|e| failed(&e))?;
        progress(size);
    }
    out.sync_all().map_err(|e| failed(&e))?;
    if size != wanted || hex(&hash.finalize()) != sha256 {
        let _ = std::fs::remove_file(to);
        return Err(failed(&"the file arrived damaged"));
    }
    Ok(())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
