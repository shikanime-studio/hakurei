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
use std::path::PathBuf;

pub(crate) const DEFAULT_SERVER_ADDRESS: &str = "http://127.0.0.1:50051";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AppConfig {
    pub(crate) server_address: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server_address: DEFAULT_SERVER_ADDRESS.to_string(),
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
    std::fs::write(
        dir.join("config.json"),
        serde_json::to_string_pretty(cfg)?,
    )
}

/// Pure precedence rule: env > file > default. Split out from the I/O so the
/// contract is unit-testable without touching the real app-data directory.
fn resolve_address(env: Option<String>, file: Option<String>) -> String {
    env.or(file).unwrap_or_else(|| DEFAULT_SERVER_ADDRESS.to_string())
}

/// Startup helper: resolve the server address per the precedence order and
/// persist the result for the next launch.
pub(crate) fn startup_server_address() -> String {
    let env = std::env::var("HAKUREI_SERVER").ok();
    let path = config_path();
    let file = path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|raw| AppConfig::from_json(&raw).server_address);
    let addr = resolve_address(env, file);
    if let Some(dir) = path.as_ref().and_then(|p| p.parent()) {
        let _ = save_dir(
            dir,
            &AppConfig {
                server_address: addr.clone(),
            },
        );
    }
    addr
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
        };
        save_dir(&dir, &cfg).expect("save");
        assert_eq!(load_dir(&dir), cfg);
        std::fs::remove_dir_all(&dir).ok();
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
