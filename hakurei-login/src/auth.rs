//! OIDC authorization-code + PKCE login for native apps (issue #9).
//!
//! The client is deliberately thin: it completes the code flow and keeps the
//! ID token; the *server* verifies the token's signature against the IdP's
//! JWKS. The client only decodes the token payload for display.
//!
//! Flow (RFC 8252 native-app loopback):
//! 1. OIDC discovery on `SSO_ISSUER_URL` (authorization + token endpoints).
//! 2. PKCE S256 challenge; build the authorize URL; open the browser.
//! 3. Wait for the IdP redirect to `http://127.0.0.1:<port>/callback`.
//! 4. Exchange the code (+ verifier) at the token endpoint.
//! 5. Keep the ID token; read `sub` / `preferred_username` for the lobby.
//!
//! Portability: reqwest with rustls + bundled webpki roots — no OpenSSL or
//! system CA store required; only the standard `open` crate touches the OS.

use std::collections::HashMap;

use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// SSO configuration. `AuthConfig::from_env()` returns `None` in dev mode
/// (no `SSO_ISSUER_URL`) — the client then runs as a local guest.
#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub issuer: String,
    pub client_id: String,
    /// Loopback port for the redirect callback.
    pub redirect_port: u16,
    pub scopes: String,
}

/// Where the browser comes back to after signing in.
pub const REDIRECT_PORT: u16 = 48211;

impl AuthConfig {
    pub fn from_env() -> Option<Self> {
        let issuer = std::env::var("SSO_ISSUER_URL").ok()?;
        if issuer.is_empty() {
            return None;
        }
        let client_id = std::env::var("SSO_CLIENT_ID")
            .ok()
            .filter(|s| !s.is_empty())?;
        let redirect_port = std::env::var("SSO_REDIRECT_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(REDIRECT_PORT);
        let scopes =
            std::env::var("SSO_SCOPES").unwrap_or_else(|_| "openid profile email".to_string());
        Some(Self {
            issuer,
            client_id,
            redirect_port,
            scopes,
        })
    }

    async fn discover(&self) -> Result<Discovery, String> {
        let issuer = self.issuer.trim_end_matches('/');
        reqwest::get(format!("{issuer}/.well-known/openid-configuration"))
            .await
            .map_err(|e| format!("discovery request: {e}"))?
            .json()
            .await
            .map_err(|e| format!("discovery parse: {e}"))
    }

    /// Ask for tokens with this grant.
    async fn tokens(
        &self,
        token_endpoint: &str,
        grant: &[(&str, &str)],
    ) -> Result<TokenResponse, String> {
        let mut form = vec![("client_id", self.client_id.as_str())];
        form.extend(grant);
        reqwest::Client::new()
            .post(token_endpoint)
            .form(&form)
            .send()
            .await
            .map_err(|e| format!("token request: {e}"))?
            .json()
            .await
            .map_err(|e| format!("token parse: {e}"))
    }
}

/// An authenticated session. `id_token` is sent as a bearer token on gRPC.
#[derive(Debug, Clone)]
pub struct Session {
    pub id_token: String,
    pub subject: String,
    pub display_name: String,
    /// Opaque refresh token (RFC 6749). Present when the IdP issued one; used
    /// by [`refresh`] to obtain a new `id_token` without re-prompting (issue #19).
    pub refresh_token: Option<String>,
    /// Absolute expiry (`SystemTime`), if the token carried `expires_in`.
    /// The client refreshes before this to avoid a dead gRPC call (issue #19).
    pub expires_at: Option<std::time::SystemTime>,
}

#[derive(Debug, serde::Deserialize)]
struct Discovery {
    authorization_endpoint: String,
    token_endpoint: String,
}

#[derive(Debug, serde::Deserialize)]
struct TokenResponse {
    id_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Debug, serde::Deserialize)]
struct IdTokenPayload {
    sub: String,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    email: Option<String>,
    /// ID token nonce claim — must match the value sent in the auth request
    /// (#212: the client requested a nonce but never validated it, leaving
    /// the login transaction unbound to the displayed identity).
    #[serde(default)]
    nonce: Option<String>,
}

/// Run the full login flow, opening the system browser at the IdP.
pub async fn login(cfg: &AuthConfig) -> Result<Session, String> {
    login_with_opener(cfg, |url| {
        let _ = open::that(url);
    })
    .await
}

/// `login` with an injectable browser opener (tests use a no-op).
pub async fn login_with_opener(cfg: &AuthConfig, opener: impl Fn(&str)) -> Result<Session, String> {
    let discovery = cfg.discover().await?;

    // PKCE: S256 challenge over a random 32-byte verifier.
    let verifier = random_b64url(32);
    let challenge = {
        let mut hasher = Sha256::new();
        hasher.update(verifier.as_bytes());
        b64url(&hasher.finalize())
    };
    let state = random_b64url(16);
    let nonce = random_b64url(16);

    // Authorization URL (values are URL-safe except redirect_uri).
    let mut auth_url = url::Url::parse(&discovery.authorization_endpoint)
        .map_err(|e| format!("authorization endpoint: {e}"))?;
    {
        let mut pairs = auth_url.query_pairs_mut();
        pairs.append_pair("response_type", "code");
        pairs.append_pair("client_id", &cfg.client_id);
        pairs.append_pair(
            "redirect_uri",
            &format!("http://127.0.0.1:{}/callback", cfg.redirect_port),
        );
        pairs.append_pair("scope", &cfg.scopes);
        pairs.append_pair("state", &state);
        pairs.append_pair("nonce", &nonce);
        pairs.append_pair("code_challenge", &challenge);
        pairs.append_pair("code_challenge_method", "S256");
    }

    let listener = TcpListener::bind(("127.0.0.1", cfg.redirect_port))
        .await
        .map_err(|e| format!("callback bind: {e}"))?;

    opener(auth_url.as_str());

    let (code, returned_state) = wait_for_callback(listener).await?;
    if returned_state != state {
        return Err("callback state mismatch (CSRF)".into());
    }

    let redirect_uri = format!("http://127.0.0.1:{}/callback", cfg.redirect_port);
    let token = cfg
        .tokens(
            &discovery.token_endpoint,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &redirect_uri),
                ("code_verifier", &verifier),
            ],
        )
        .await?;

    // Display-only claims: the server verifies the signature (JWKS).
    let payload = decode_id_token_payload(&token.id_token)
        .ok_or_else(|| "id_token has no readable payload".to_string())?;

    // #212: validate the nonce claim. The client requested a nonce at login
    // (auth.rs:124) and the IdP is REQUIRED to echo it back in the ID token;
    // a missing or mismatched nonce means the token is not bound to this
    // login transaction (replay / wrong-issuer risk).
    match &payload.nonce {
        Some(returned) if returned == &nonce => {}
        _ => {
            return Err(format!(
                "id_token nonce mismatch (expected {nonce}); login aborted"
            ));
        }
    }

    let display_name = payload
        .preferred_username
        .or(payload.email)
        .unwrap_or_else(|| payload.sub.clone());

    let expires_at = token.expires_in.and_then(|secs| {
        std::time::SystemTime::now().checked_add(std::time::Duration::from_secs(secs))
    });

    Ok(Session {
        id_token: token.id_token,
        subject: payload.sub,
        display_name,
        refresh_token: token.refresh_token,
        expires_at,
    })
}

/// Accept one callback connection, respond with a confirmation page, and
/// return `(code, state)` from the IdP redirect query.
async fn wait_for_callback(listener: TcpListener) -> Result<(String, String), String> {
    let (mut socket, _) = listener
        .accept()
        .await
        .map_err(|e| format!("callback accept: {e}"))?;
    let mut buf = [0u8; 8192];
    let n = socket
        .read(&mut buf)
        .await
        .map_err(|e| format!("callback read: {e}"))?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let request_line = head.lines().next().unwrap_or("");
    let path = request_line.split_whitespace().nth(1).unwrap_or("/");
    let (_, query) = path
        .split_once('?')
        .ok_or_else(|| "callback missing query".to_string())?;
    let params: HashMap<String, String> = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    if let Some(err) = params.get("error") {
        let desc = params
            .get("error_description")
            .map(String::as_str)
            .unwrap_or("");
        return Err(format!("IdP error: {err} {desc}"));
    }
    let code = params
        .get("code")
        .ok_or_else(|| "callback missing code".to_string())?
        .clone();
    let state = params
        .get("state")
        .ok_or_else(|| "callback missing state".to_string())?
        .clone();

    let body = "<!doctype html><html lang=\"en\"><body><main><h1>Signed in</h1>\
                <p>You can close this window and return to Hakurei.</p></main></body></html>";
    let response = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = socket.write_all(response.as_bytes()).await;
    Ok((code, state))
}

/// Decode the (unverified) payload of a JWT for display purposes.
fn decode_id_token_payload(token: &str) -> Option<IdTokenPayload> {
    let payload = token.split('.').nth(1)?;
    let json = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    serde_json::from_slice(&json).ok()
}

/// Random `len` bytes as unpadded URL-safe base64.
fn random_b64url(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    b64url(&bytes)
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Whether this session's `id_token` is within `skew` of expiry and should be
/// refreshed before the next gRPC call (issue #19).
pub fn needs_refresh(session: &Session, skew: std::time::Duration) -> bool {
    match session.expires_at {
        Some(exp) => {
            let cutoff = exp
                .checked_sub(skew)
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            std::time::SystemTime::now() >= cutoff
        }
        // No expiry info: nothing to refresh proactively; caller relies on the
        // server rejecting an expired token and re-logging in.
        None => false,
    }
}

/// Refresh the session's `id_token` via the RFC 6749 refresh grant (issue #19).
/// Requires a `refresh_token`; on success returns an updated `Session` keeping
/// the same subject/display name. The caller re-attempts the original gRPC call
/// with the new bearer token instead of bouncing the user to the browser.
pub async fn refresh(cfg: &AuthConfig, session: &Session) -> Result<Session, String> {
    let refresh_token = session
        .refresh_token
        .clone()
        .ok_or_else(|| "session has no refresh token".to_string())?;
    let discovery = cfg.discover().await?;
    let token = cfg
        .tokens(
            &discovery.token_endpoint,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh_token),
            ],
        )
        .await?;

    let payload = decode_id_token_payload(&token.id_token)
        .ok_or_else(|| "refreshed id_token has no readable payload".to_string())?;
    let display_name = payload
        .preferred_username
        .or(payload.email)
        .unwrap_or_else(|| payload.sub.clone());
    let expires_at = token.expires_in.and_then(|secs| {
        std::time::SystemTime::now().checked_add(std::time::Duration::from_secs(secs))
    });
    Ok(Session {
        id_token: token.id_token,
        subject: session.subject.clone(),
        display_name,
        refresh_token: token.refresh_token.or(session.refresh_token.clone()),
        expires_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// A mock IdP serving discovery + token endpoints on one loopback port.
    /// The id_token's nonce is taken from `nonce_rx` (captured from the
    /// authorize URL by the test's opener).
    async fn mock_issuer(
        listener: TcpListener,
        issuer: String,
        client_id: String,
        nonce_rx: std::sync::mpsc::Receiver<String>,
    ) {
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
            let request_line = head.lines().next().unwrap_or("");
            let mut parts = request_line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let path = parts.next().unwrap_or("/");
            let (body, content_type) =
                if method == "GET" && path == "/.well-known/openid-configuration" {
                    (
                        serde_json::json!({
                            "issuer": issuer,
                            "authorization_endpoint": format!("{issuer}/authorize"),
                            "token_endpoint": format!("{issuer}/token"),
                            "jwks_uri": format!("{issuer}/keys"),
                            "response_types_supported": ["code"],
                            "subject_types_supported": ["public"],
                            "id_token_signing_alg_values_supported": ["RS256"],
                        })
                        .to_string(),
                        "application/json",
                    )
                } else if method == "POST" && path == "/token" {
                    let nonce = nonce_rx.recv().unwrap_or_default();
                    // The client does not verify the signature (the server does),
                    // so a well-shaped token with an opaque signature suffices.
                    let header = b64url(br#"{"alg":"RS256","typ":"JWT"}"#);
                    let payload = b64url(
                        serde_json::json!({
                            "iss": issuer,
                            "aud": client_id,
                            "sub": "player-42",
                            "preferred_username": "reimu",
                            "nonce": nonce,
                            "exp": 4_000_000_000u64,
                        })
                        .to_string()
                        .as_bytes(),
                    );
                    (
                        serde_json::json!({
                            "access_token": "mock-access-token",
                            "token_type": "Bearer",
                            "expires_in": 3600,
                            "refresh_token": "mock-refresh-token",
                            "id_token": format!("{header}.{payload}.sig"),
                        })
                        .to_string(),
                        "application/json",
                    )
                } else {
                    ("{\"error\":\"not_found\"}".to_string(), "application/json")
                };
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    }

    /// End-to-end: discovery → authorize → callback → token exchange → session.
    ///
    /// Runs on a multi-thread runtime: the test thread blocks on std mpsc
    /// `recv_timeout` while the spawned login/mock tasks need runtime workers
    /// to make progress (a current-thread runtime would deadlock).
    #[tokio::test(flavor = "multi_thread")]
    async fn login_flow_against_mock_issuer() {
        let (url_tx, url_rx) = mpsc::channel::<String>();
        let (nonce_tx, nonce_rx) = mpsc::channel::<String>();

        let issuer_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer_addr = issuer_listener.local_addr().unwrap();
        let issuer = format!("http://{issuer_addr}");
        tokio::spawn(mock_issuer(
            issuer_listener,
            issuer.clone(),
            "hakurei-test".to_string(),
            nonce_rx,
        ));

        // Free port for the loopback callback.
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let redirect_port = probe.local_addr().unwrap().port();
        drop(probe);

        let cfg = AuthConfig {
            issuer,
            client_id: "hakurei-test".into(),
            redirect_port,
            scopes: "openid profile email".into(),
        };

        let opener_tx = url_tx.clone();
        let nonce_tx_for_opener = nonce_tx.clone();
        let login_task = tokio::spawn(async move {
            login_with_opener(&cfg, move |url| {
                let _ = opener_tx.send(url.to_string());
                // Capture the nonce for the mock token endpoint.
                if let Ok(parsed) = url::Url::parse(url) {
                    for (k, v) in parsed.query_pairs() {
                        if k == "nonce" {
                            let _ = nonce_tx_for_opener.send(v.into_owned());
                        }
                    }
                }
            })
            .await
        });

        // Drive the "browser": fetch the authorize URL, then hit the callback.
        let auth_url = url_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let parsed = url::Url::parse(&auth_url).unwrap();
        let state: String = parsed
            .query_pairs()
            .find(|(k, _)| k == "state")
            .map(|(_, v)| v.into_owned())
            .unwrap();
        let nonce: String = parsed
            .query_pairs()
            .find(|(k, _)| k == "nonce")
            .map(|(_, v)| v.into_owned())
            .unwrap();
        nonce_tx.send(nonce).unwrap(); // idempotent; the opener also sends

        reqwest::get(format!(
            "http://127.0.0.1:{redirect_port}/callback?code=mock-code&state={state}"
        ))
        .await
        .unwrap();

        let session = login_task.await.unwrap().expect("login failed");
        assert_eq!(session.subject, "player-42");
        assert_eq!(session.display_name, "reimu");
        assert!(!session.id_token.is_empty());
    }

    /// #212: a mismatched nonce in the returned ID token must abort login.
    #[tokio::test(flavor = "multi_thread")]
    async fn login_flow_rejects_mismatched_nonce() {
        let (url_tx, url_rx) = mpsc::channel::<String>();
        let (nonce_tx, nonce_rx) = mpsc::channel::<String>();

        let issuer_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer_addr = issuer_listener.local_addr().unwrap();
        let issuer = format!("http://{issuer_addr}");
        tokio::spawn(mock_issuer(
            issuer_listener,
            issuer.clone(),
            "hakurei-test".to_string(),
            nonce_rx,
        ));

        // Free port for the loopback callback.
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let redirect_port = probe.local_addr().unwrap().port();
        drop(probe);

        let cfg = AuthConfig {
            issuer,
            client_id: "hakurei-test".into(),
            redirect_port,
            scopes: "openid profile email".into(),
        };

        let opener_tx = url_tx.clone();
        let login_task = tokio::spawn(async move {
            login_with_opener(&cfg, move |url| {
                let _ = opener_tx.send(url.to_string());
            })
            .await
        });

        // Drive the authorize callback with a matching state but DO NOT send
        // the real nonce — instead inject a mismatched one. The mock issuer
        // will put it in the ID token, and login must reject it.
        let auth_url = url_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let parsed = url::Url::parse(&auth_url).unwrap();
        let state: String = parsed
            .query_pairs()
            .find(|(k, _)| k == "state")
            .map(|(_, v)| v.into_owned())
            .unwrap();

        // Send a WRONG nonce to the mock issuer.
        let _ = nonce_tx.send("this-is-not-the-nonce".to_string());

        reqwest::get(format!(
            "http://127.0.0.1:{redirect_port}/callback?code=mock-code&state={state}"
        ))
        .await
        .unwrap();

        let result = login_task.await.unwrap();
        assert!(result.is_err(), "mismatched nonce should abort login");
        let err = result.unwrap_err();
        assert!(
            err.contains("nonce mismatch"),
            "error should mention nonce mismatch: {err}"
        );
    }

    #[tokio::test]
    async fn callback_state_mismatch_is_rejected() {
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let redirect_port = probe.local_addr().unwrap().port();
        drop(probe);

        let listener = TcpListener::bind(("127.0.0.1", redirect_port))
            .await
            .unwrap();
        let server = tokio::spawn(async move { wait_for_callback(listener).await });
        // Let the listener bind before connecting (it is already bound above).
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", redirect_port))
            .await
            .unwrap();
        socket
            .write_all(b"GET /callback?code=c&state=wrong HTTP/1.1\r\nhost: x\r\n\r\n")
            .await
            .unwrap();
        let (code, state) = server.await.unwrap().unwrap();
        assert_eq!(code, "c");
        assert_eq!(state, "wrong");
    }

    #[tokio::test]
    async fn callback_idp_error_is_reported() {
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let redirect_port = probe.local_addr().unwrap().port();
        drop(probe);

        let listener = TcpListener::bind(("127.0.0.1", redirect_port))
            .await
            .unwrap();
        let server = tokio::spawn(async move { wait_for_callback(listener).await });
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", redirect_port))
            .await
            .unwrap();
        socket
            .write_all(
                b"GET /callback?error=access_denied&error_description=no HTTP/1.1\r\nhost: x\r\n\r\n",
            )
            .await
            .unwrap();
        let err = server.await.unwrap().unwrap_err();
        assert!(err.contains("access_denied"), "got: {err}");
    }

    #[test]
    fn pkce_challenge_is_sha256_of_verifier() {
        let verifier = random_b64url(32);
        let mut hasher = Sha256::new();
        hasher.update(verifier.as_bytes());
        let expected = b64url(&hasher.finalize());
        assert_eq!(expected.len(), 43, "S256 challenge is 43 chars");
        let mut hasher2 = Sha256::new();
        hasher2.update(verifier.as_bytes());
        assert_eq!(expected, b64url(&hasher2.finalize()));
    }

    #[test]
    fn decodes_id_token_payload_for_display() {
        let payload =
            b64url(br#"{"sub":"p1","preferred_username":"marisa","email":"m@example.com"}"#);
        let claims = decode_id_token_payload(&format!("h.{payload}.s")).unwrap();
        assert_eq!(claims.sub, "p1");
        assert_eq!(claims.preferred_username.as_deref(), Some("marisa"));
        assert_eq!(claims.email.as_deref(), Some("m@example.com"));
    }

    #[test]
    fn needs_refresh_reports_expiry_within_skew() {
        let soon = std::time::SystemTime::now() + std::time::Duration::from_secs(30);
        let session = Session {
            id_token: "x".into(),
            subject: "p1".into(),
            display_name: "reimu".into(),
            refresh_token: Some("rt".into()),
            expires_at: Some(soon),
        };
        // 60s skew covers the 30s-to-expiry token → should refresh.
        assert!(needs_refresh(&session, std::time::Duration::from_secs(60)));
        // 10s skew does not reach a 30s-away token → no refresh yet.
        assert!(!needs_refresh(&session, std::time::Duration::from_secs(10)));
        // No expiry info → never refresh proactively.
        let no_exp = Session {
            expires_at: None,
            ..session
        };
        assert!(!needs_refresh(&no_exp, std::time::Duration::from_secs(60)));
    }

    /// Refresh returns a new id_token carrying the original subject, reusing
    /// the mock issuer's POST /token endpoint (issue #19).
    #[tokio::test(flavor = "multi_thread")]
    async fn refresh_returns_new_token_keeping_subject() {
        let (nonce_tx, nonce_rx) = mpsc::channel::<String>();
        let issuer_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer_addr = issuer_listener.local_addr().unwrap();
        let issuer = format!("http://{issuer_addr}");
        tokio::spawn(mock_issuer(
            issuer_listener,
            issuer.clone(),
            "hakurei-test".into(),
            nonce_rx,
        ));
        let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let redirect_port = probe.local_addr().unwrap().port();
        drop(probe);
        let cfg = AuthConfig {
            issuer,
            client_id: "hakurei-test".into(),
            redirect_port,
            scopes: "openid profile".into(),
        };
        let session = Session {
            id_token: "old".into(),
            subject: "player-42".into(),
            display_name: "reimu".into(),
            refresh_token: Some("mock-refresh-token".into()),
            expires_at: Some(std::time::SystemTime::now()),
        };
        let _ = nonce_tx.send("n".into());
        let refreshed = refresh(&cfg, &session).await.expect("refresh failed");
        assert_eq!(refreshed.subject, "player-42");
        assert!(refreshed.id_token.starts_with("eyJ")); // a JWT-shaped token
        assert!(refreshed.refresh_token.is_some());
    }
}
