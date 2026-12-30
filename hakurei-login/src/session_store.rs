//! #207 box 6: the OIDC refresh token survives a restart via the OS keyring.
//!
//! RFC 8252 native apps must not store secrets in plaintext config files.
//! This module persists the minimal resumable session — subject, display
//! name, and the opaque refresh token — in the OS credential store
//! (Windows Credential Manager, macOS Keychain, the Secret Service of a Linux desktop) and
//! restores it on the next launch by running the RFC 6749 refresh grant
//! against the issuer before showing the login screen.
//!
//! Storage shape: one credential per app (`service = "shikanime.studio.hakurei"`,
//! `user = "oidc-refresh"`), payload = JSON [`StoredSession`]. Single-account:
//! the most recent sign-in wins; signing in as another player overwrites it.
//!
//! Failure policy: persistence is best-effort. A failed save/delete only
//! downgrades to the old behavior (a fresh login next launch); it never
//! blocks login or panics the client.

use serde::{Deserialize, Serialize};

use crate::{AuthConfig, Session};

/// The resumable core of a session, stored as JSON in the keyring.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredSession {
    pub subject: String,
    pub display_name: String,
    pub refresh_token: String,
}

impl StoredSession {
    /// Extract the resumable core from a live session (None = dev guest or
    /// an IdP that issued no refresh token — nothing to persist).
    pub fn from_session(s: &Session) -> Option<Self> {
        let refresh_token = s.refresh_token.as_deref()?.to_string();
        if refresh_token.is_empty() {
            return None;
        }
        Some(Self {
            subject: s.subject.clone(),
            display_name: s.display_name.clone(),
            refresh_token,
        })
    }
}

/// Abstraction over the credential store so the restore/save flow is
/// testable without touching the OS keyring (tests use [`MemStore`]).
pub trait SessionStore: Send + Sync {
    fn save(&self, s: &StoredSession) -> Result<(), String>;
    /// `Ok(None)` = no saved session (first launch or deleted).
    fn load(&self) -> Result<Option<StoredSession>, String>;
    fn delete(&self) -> Result<(), String>;
}

/// Real store: the OS keyring via the `keyring` crate. Platform stores are
/// selected by the crate; where there is none, such as a Linux without a
/// desktop, it surfaces an error, which the
/// callers downgrade to a re-login.
#[derive(Default)]
pub struct KeyringStore;

const SERVICE: &str = "shikanime.studio.hakurei";
const USER: &str = "oidc-refresh";

impl SessionStore for KeyringStore {
    fn save(&self, s: &StoredSession) -> Result<(), String> {
        let entry = keyring::Entry::new(SERVICE, USER).map_err(|e| e.to_string())?;
        let json = serde_json::to_string(s).map_err(|e| e.to_string())?;
        entry.set_password(&json).map_err(|e| e.to_string())
    }

    fn load(&self) -> Result<Option<StoredSession>, String> {
        let entry = keyring::Entry::new(SERVICE, USER).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(json) => {
                let s = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                Ok(Some(s))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn delete(&self) -> Result<(), String> {
        let entry = keyring::Entry::new(SERVICE, USER).map_err(|e| e.to_string())?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Best-effort persist after a login or a token rotation. Never panics.
pub fn persist(store: &dyn SessionStore, session: &Session) {
    match StoredSession::from_session(session) {
        Some(stored) => {
            if let Err(e) = store.save(&stored) {
                eprintln!("session-store: save failed (next launch re-prompts): {e}");
            }
        }
        // No refresh token (guest / IdP choice): drop any stale credential so
        // the next launch does not resurrect a session the IdP can't resume.
        None => {
            if let Err(e) = store.delete() {
                eprintln!("session-store: delete failed (ignored): {e}");
            }
        }
    }
}

/// Resume a saved session on startup: load the stored refresh token, run the
/// refresh grant against the issuer, and re-persist the (possibly rotated)
/// token. `Err` = the caller should show the login screen; the message is
/// user-facing status text.
pub async fn restore_session(
    cfg: &AuthConfig,
    store: &dyn SessionStore,
) -> Result<Session, String> {
    let stored = store
        .load()?
        .ok_or_else(|| "no saved sign-in to resume".to_string())?;
    // A stale expiry forces `needs_refresh` so the refresh grant runs even
    // though the stored id_token itself is never trusted (the server
    // verifies signatures; the client only decodes claims for display).
    let stale = Session {
        id_token: String::new(),
        subject: stored.subject.clone(),
        display_name: stored.display_name.clone(),
        refresh_token: Some(stored.refresh_token),
        expires_at: Some(std::time::SystemTime::UNIX_EPOCH),
    };
    let fresh = crate::refresh(cfg, &stale).await?;
    persist(store, &fresh);
    Ok(fresh)
}

/// Run [`restore_session`] on a background thread (own tokio runtime, same
/// pattern as the login screen) and deliver the outcome on the
/// login channel so `drain_login` routes it: Ok → lobby, Err → login screen
/// with a "resume failed" status.
pub fn spawn_restore(
    cfg: AuthConfig,
    store: std::sync::Arc<dyn SessionStore>,
    tx: tokio::sync::mpsc::UnboundedSender<Result<Session, String>>,
) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                let _ = tx.send(Err(format!("failed to start runtime: {e}")));
                return;
            }
        };
        let result = rt.block_on(restore_session(&cfg, &*store));
        let result = result.map_err(|e| format!("saved sign-in could not be resumed: {e}"));
        let _ = tx.send(result);
    });
}

#[cfg(test)]
pub(crate) mod mem_store {
    //! In-memory store for tests (kept pub(crate) so sibling test modules
    //! can exercise the restore flow without the OS keyring).
    use super::StoredSession;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct MemStore {
        entries: Mutex<HashMap<String, StoredSession>>,
    }

    impl MemStore {
        pub fn with(entry: StoredSession) -> Self {
            let store = Self::default();
            store
                .entries
                .lock()
                .unwrap()
                .insert("oidc-refresh".into(), entry);
            store
        }
    }

    impl super::SessionStore for MemStore {
        fn save(&self, s: &StoredSession) -> Result<(), String> {
            self.entries
                .lock()
                .unwrap()
                .insert("oidc-refresh".into(), s.clone());
            Ok(())
        }

        fn load(&self) -> Result<Option<StoredSession>, String> {
            Ok(self.entries.lock().unwrap().get("oidc-refresh").cloned())
        }

        fn delete(&self) -> Result<(), String> {
            self.entries.lock().unwrap().remove("oidc-refresh");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use mem_store::MemStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn stored(subject: &str, token: &str) -> StoredSession {
        StoredSession {
            subject: subject.into(),
            display_name: "reimu".into(),
            refresh_token: token.into(),
        }
    }

    #[test]
    fn mem_store_roundtrips_and_deletes() {
        let store = MemStore::default();
        assert_eq!(store.load().unwrap(), None, "empty store loads None");
        store.save(&stored("player-42", "rt-1")).unwrap();
        assert_eq!(store.load().unwrap(), Some(stored("player-42", "rt-1")));
        store.save(&stored("player-42", "rt-2")).unwrap();
        assert_eq!(store.load().unwrap(), Some(stored("player-42", "rt-2")));
        store.delete().unwrap();
        assert_eq!(store.load().unwrap(), None);
    }

    #[test]
    fn stored_session_requires_a_refresh_token() {
        let session = Session {
            id_token: "x".into(),
            subject: "p".into(),
            display_name: "reimu".into(),
            refresh_token: None,
            expires_at: None,
        };
        assert_eq!(StoredSession::from_session(&session), None);
        let session = Session {
            refresh_token: Some("".into()),
            ..session
        };
        assert_eq!(StoredSession::from_session(&session), None);
        let session = Session {
            refresh_token: Some("rt".into()),
            ..session
        };
        assert_eq!(
            StoredSession::from_session(&session).unwrap().refresh_token,
            "rt"
        );
    }

    #[test]
    fn persist_without_refresh_token_clears_stale_credential() {
        let store = MemStore::with(stored("old", "stale-token"));
        let session = Session {
            id_token: "x".into(),
            subject: "guest".into(),
            display_name: "Guest".into(),
            refresh_token: None,
            expires_at: None,
        };
        persist(&store, &session);
        assert_eq!(store.load().unwrap(), None, "stale credential removed");
    }

    #[test]
    fn persist_with_refresh_token_saves_the_credential() {
        let store = MemStore::default();
        let session = Session {
            id_token: "id-tok".into(),
            subject: "player-42".into(),
            display_name: "reimu".into(),
            refresh_token: Some("rt-login".into()),
            expires_at: None,
        };
        persist(&store, &session);
        assert_eq!(
            store.load().unwrap(),
            Some(stored("player-42", "rt-login")),
            "successful login result is persisted for the next launch"
        );
    }

    fn b64url(bytes: &[u8]) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    }

    /// Minimal mock issuer: discovery names an endpoint of its own choosing, as
    /// Authelia and Better Auth do, which honors the refresh grant. Tokens
    /// starting with "bad" are rejected (missing id_token → parse error);
    /// success returns a JWT-shaped id_token and a ROTATED refresh token.
    async fn mock_token_issuer(listener: TcpListener) {
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        loop {
            let (mut socket, _) = match listener.accept().await {
                Ok(s) => s,
                Err(_) => return,
            };
            let mut buf = [0u8; 8192];
            let n = match socket.read(&mut buf).await {
                Ok(n) => n,
                Err(_) => continue,
            };
            let head = String::from_utf8_lossy(&buf[..n]);
            let requested_token = head
                .split("refresh_token=")
                .nth(1)
                .and_then(|rest| rest.split('&').next())
                .unwrap_or("")
                .to_string();
            let body = if head.starts_with("GET /.well-known/openid-configuration ") {
                serde_json::json!({
                    "authorization_endpoint": format!("{issuer}/oauth2/authorize"),
                    "token_endpoint": format!("{issuer}/oauth2/token"),
                })
                .to_string()
            } else if !head.starts_with("POST /oauth2/token ") || requested_token.starts_with("bad")
            {
                serde_json::json!({"error": "invalid_grant"}).to_string()
            } else {
                let header = b64url(br#"{"alg":"RS256","typ":"JWT"}"#);
                let payload = b64url(
                    br#"{"iss":"mock","aud":"hakurei-test","sub":"player-42","preferred_username":"reimu"}"#,
                );
                serde_json::json!({
                    "access_token": "mock-access",
                    "token_type": "Bearer",
                    "expires_in": 3600,
                    "refresh_token": "rotated-token",
                    "id_token": format!("{header}.{payload}.sig"),
                })
                .to_string()
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    }

    async fn test_config(listener: TcpListener) -> (AuthConfig, tokio::task::JoinHandle<()>) {
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(mock_token_issuer(listener));
        (
            AuthConfig {
                issuer: format!("http://{addr}"),
                client_id: "hakurei-test".into(),
                redirect_port: 0,
                scopes: "openid profile".into(),
            },
            handle,
        )
    }

    #[tokio::test]
    async fn restore_resumes_a_saved_session_and_persists_rotation() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (cfg, _issuer) = test_config(listener).await;
        let store = MemStore::with(stored("player-42", "stale-token"));

        let fresh = restore_session(&cfg, &store)
            .await
            .expect("restore should resume the saved session");
        assert_eq!(fresh.subject, "player-42");
        assert_eq!(fresh.display_name, "reimu");
        assert!(fresh.id_token.starts_with("eyJ"), "JWT-shaped id_token");
        assert!(fresh.refresh_token.as_deref() == Some("rotated-token"));
        // The rotated token replaced the stale one for the NEXT launch.
        assert_eq!(
            store.load().unwrap().map(|s| s.refresh_token),
            Some("rotated-token".into())
        );
    }

    #[tokio::test]
    async fn restore_fails_cleanly_with_an_empty_store() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (cfg, _issuer) = test_config(listener).await;
        let store = MemStore::default();
        let err = restore_session(&cfg, &store).await.unwrap_err();
        assert!(
            err.contains("no saved sign-in"),
            "error should explain the empty store: {err}"
        );
    }

    #[tokio::test]
    async fn restore_propagates_idp_rejection_of_a_dead_token() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (cfg, _issuer) = test_config(listener).await;
        // The mock rejects any token starting with "bad" (revoked/rotated).
        let store = MemStore::with(stored("player-42", "bad-revoked-token"));
        let result = restore_session(&cfg, &store).await;
        assert!(result.is_err(), "a dead refresh token must not resume");
        // The stale credential survives a failed refresh so a transient
        // issuer outage does not log the player out permanently.
        assert_eq!(
            store.load().unwrap().map(|s| s.refresh_token),
            Some("bad-revoked-token".into())
        );
    }
}
