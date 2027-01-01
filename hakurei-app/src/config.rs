//! Persisted client config under the OS app-data directory (#207, acceptance
//! box 5). Previously the server address lived only in the `HAKUREI_SERVER`
//! env var, so a double-click launch (which cannot set env vars) always fell
//! back to the loopback default and every restart lost the address.
//!
//! Resolution order for the server address (first wins):
//! 1. `HAKUREI_SERVER` env var — explicit override, unchanged behavior.
//! 2. `<app-data>/hakurei/config.json` written by a previous launch.
//! 3. Built-in default (`http://127.0.0.1:50051`).
//!
//! The resolved address is written back at startup, so an env-var override
//! also becomes the persisted default for later env-free launches. Write
//! failures are non-fatal (read-only home, sandboxed dirs): the session
//! still starts, it just will not remember anything.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub(crate) const DEFAULT_SERVER_ADDRESS: &str = "http://127.0.0.1:50051";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AppConfig {
    pub(crate) server_address: String,
    pub(crate) text_size: TextSize,
    pub(crate) look: Look,
    /// Nothing moves that does not have to.
    pub(crate) less_motion: bool,
    /// Letters and digits work as shortcuts.
    pub(crate) letter_keys: bool,
    pub(crate) full_screen: bool,
    /// The cards the player last chose for each character.
    pub(crate) decks: HashMap<u32, Vec<String>>,
    /// The last issue of the newspaper that the player has heard of.
    pub(crate) issue: u32,
}

/// Daylight or evening.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Look {
    /// What the computer is set to.
    #[default]
    Computer,
    Light,
    Dark,
}

impl Look {
    pub(crate) const ALL: [(Self, &str); 3] = [
        (Self::Computer, "As my computer"),
        (Self::Light, "Light"),
        (Self::Dark, "Dark"),
    ];

    pub(crate) fn is_dark(self, computer: bool) -> bool {
        match self {
            Self::Computer => computer,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

/// How large the interface writes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum TextSize {
    Small,
    #[default]
    Normal,
    Large,
    Larger,
    Largest,
}

impl TextSize {
    pub(crate) const ALL: [(Self, &str); 5] = [
        (Self::Small, "90 %"),
        (Self::Normal, "100 %"),
        (Self::Large, "115 %"),
        (Self::Larger, "150 %"),
        (Self::Largest, "200 %"),
    ];

    /// Pixels of the unit that every text size is a multiple of.
    pub(crate) fn rem(self) -> f32 {
        match self {
            Self::Small => 14.5,
            Self::Normal => 16.0,
            Self::Large => 18.4,
            Self::Larger => 24.0,
            Self::Largest => 32.0,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server_address: DEFAULT_SERVER_ADDRESS.to_string(),
            text_size: TextSize::default(),
            look: Look::default(),
            less_motion: false,
            letter_keys: true,
            full_screen: false,
            decks: HashMap::new(),
            issue: 0,
        }
    }
}

impl AppConfig {
    /// Corrupt or partially-valid files fall back to the default wholesale —
    /// a half-written config must never wedge the client at startup.
    fn from_json(raw: &str) -> Self {
        serde_json::from_str(raw).unwrap_or_default()
    }
}

/// `<app-data>/hakurei/config.json`, or `None` where the OS provides no
/// app-data directory (resolution then degrades to env/default only).
pub(crate) fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("hakurei").join("config.json"))
}

fn load_dir(dir: &std::path::Path) -> AppConfig {
    match std::fs::read_to_string(dir.join("config.json")) {
        Ok(raw) => AppConfig::from_json(&raw),
        Err(_) => AppConfig::default(),
    }
}

fn save_dir(dir: &std::path::Path, cfg: &AppConfig) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("config.json"), serde_json::to_string_pretty(cfg)?)
}

/// Pure precedence rule: env > file > default. Split out from the I/O so the
/// contract is unit-testable without touching the real app-data directory.
fn resolve_address(env: Option<String>, file: Option<String>) -> String {
    env.or(file)
        .unwrap_or_else(|| DEFAULT_SERVER_ADDRESS.to_string())
}

/// Startup helper: the saved settings, with the server address resolved per the
/// precedence order and kept for the next launch.
pub(crate) fn startup() -> AppConfig {
    let env = std::env::var("HAKUREI_SERVER").ok();
    let dir = config_path().and_then(|p| p.parent().map(PathBuf::from));
    let mut config = dir.as_deref().map(load_dir).unwrap_or_default();
    config.server_address = resolve_address(env, Some(config.server_address));
    save(&config);
    config
}

/// Keep the settings for the next launch, if that is possible.
pub(crate) fn save(config: &AppConfig) {
    if let Some(dir) = config_path().as_ref().and_then(|p| p.parent()) {
        let _ = save_dir(dir, config);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_env_beats_file_beats_default() {
        assert_eq!(
            resolve_address(
                Some("http://env:1".to_string()),
                Some("http://file:2".to_string())
            ),
            "http://env:1"
        );
        assert_eq!(
            resolve_address(None, Some("http://file:2".to_string())),
            "http://file:2"
        );
        assert_eq!(resolve_address(None, None), DEFAULT_SERVER_ADDRESS);
    }

    #[test]
    fn save_load_roundtrip_preserves_address() {
        let dir = std::env::temp_dir().join(format!(
            "hakurei-cfg-roundtrip-{}-{}",
            std::process::id(),
            line!()
        ));
        let cfg = AppConfig {
            server_address: "http://10.0.1.7:50051".to_string(),
            text_size: TextSize::Large,
            decks: HashMap::from([(1, vec!["Stars".to_string()])]),
            ..AppConfig::default()
        };
        save_dir(&dir, &cfg).expect("save");
        assert_eq!(load_dir(&dir), cfg);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_file_from_an_older_version_keeps_its_address() {
        let cfg = AppConfig::from_json(r#"{"server_address": "http://old:1"}"#);
        assert_eq!(cfg.server_address, "http://old:1");
        assert_eq!(cfg.text_size, TextSize::Normal);
    }

    #[test]
    fn missing_or_corrupt_file_falls_back_to_default() {
        let dir = std::env::temp_dir().join(format!(
            "hakurei-cfg-corrupt-{}-{}",
            std::process::id(),
            line!()
        ));
        assert_eq!(load_dir(&dir), AppConfig::default());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "{not json").unwrap();
        assert_eq!(load_dir(&dir), AppConfig::default());
        std::fs::remove_dir_all(&dir).ok();
    }
}
