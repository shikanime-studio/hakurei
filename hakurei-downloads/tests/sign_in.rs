//! Someone signs in as the launcher does, at a provider that lives in the test,
//! and gets the game with it.

use std::sync::{Arc, Mutex};

use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hakurei_downloads::{Downloads, Release, SignIn, router};
use hakurei_gameserver::auth::JwtValidator;
use hakurei_login::AuthConfig;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use rsa::PrivateKey;
use rsa::pkcs8::{EncodePrivateKey, LineEnding};
use rsa::traits::PublicKeyParts;
use serde_json::{Value, json};
use std::collections::HashMap;

struct Provider {
    url: String,
    key: PrivateKey,
    nonce: Mutex<String>,
}

impl Provider {
    fn token(&self, audience: &str) -> String {
        let pem = self.key.to_pkcs8_pem(LineEnding::LF).unwrap();
        let claims = json!({
            "iss": self.url,
            "aud": audience,
            "sub": "player-42",
            "exp": 4_000_000_000_u64,
            "nonce": *self.nonce.lock().unwrap(),
        });
        jsonwebtoken::encode(
            &Header::new(Algorithm::RS256),
            &claims,
            &EncodingKey::from_rsa_pem(pem.as_bytes()).unwrap(),
        )
        .unwrap()
    }
}

async fn listen(app: impl FnOnce(String) -> Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = app(url.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

async fn provider() -> Arc<Provider> {
    let key = PrivateKey::new(&mut rand::rng(), 2048).unwrap();
    let kept = Arc::new(Mutex::new(None));
    let keep = kept.clone();
    listen(move |url| {
        let provider = Arc::new(Provider {
            url,
            key,
            nonce: Mutex::default(),
        });
        *keep.lock().unwrap() = Some(provider.clone());
        Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(|State(at): State<Arc<Provider>>| async move {
                    Json(json!({
                        "authorization_endpoint": format!("{}/api/authorize", at.url),
                        "token_endpoint": format!("{}/api/token", at.url),
                        "jwks_uri": format!("{}/api/keys", at.url),
                    }))
                }),
            )
            .route(
                "/api/keys",
                get(|State(at): State<Arc<Provider>>| async move {
                    let number = |n: Box<[u8]>| URL_SAFE_NO_PAD.encode(n);
                    Json(json!({ "keys": [{
                        "kty": "RSA", "use": "sig", "alg": "RS256",
                        "n": number(at.key.n().to_be_bytes()),
                        "e": number(at.key.e().to_be_bytes()),
                    }]}))
                }),
            )
            .route(
                "/api/authorize",
                // As if the person had signed in at once.
                get(
                    |State(at): State<Arc<Provider>>,
                     Query(asked): Query<HashMap<String, String>>| async move {
                        *at.nonce.lock().unwrap() = asked["nonce"].clone();
                        axum::response::Redirect::to(&format!(
                            "{}?code=c&state={}",
                            asked["redirect_uri"], asked["state"]
                        ))
                    },
                ),
            )
            .route(
                "/api/token",
                post(
                    |State(at): State<Arc<Provider>>,
                     Form(asked): Form<HashMap<String, String>>| async move {
                        assert_eq!(asked["code"], "c");
                        Json(json!({ "id_token": at.token(&asked["client_id"]) }))
                    },
                ),
            )
            .with_state(provider)
    })
    .await;
    let provider = kept.lock().unwrap().take().unwrap();
    provider
}

/// A release with a file of each kind, and a system with less.
fn release(name: &str) -> Release {
    let folder =
        std::env::temp_dir().join(format!("hakurei-downloads-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    for (path, content) in [
        ("windows-x86_64/game", "the game"),
        ("windows-x86_64/launcher", "the launcher"),
        ("windows-x86_64/installer", "the installer"),
        ("linux-x86_64/installer", "#!/bin/sh\n"),
        ("content/plants/pine.png", "a pine"),
        // Not a part of a release.
        ("windows-x86_64/notes", "secret"),
        ("version", "1.2.3\n"),
    ] {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    Release::read(&folder).unwrap()
}

/// The status and the text of an answer.
async fn ask(url: &str, token: Option<&str>) -> (u16, String) {
    let mut asked = reqwest::Client::new().get(url);
    if let Some(token) = token {
        asked = asked.bearer_auth(token);
    }
    let answer = asked.send().await.unwrap();
    (answer.status().as_u16(), answer.text().await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn only_who_signed_in_gets_the_game() {
    let provider = provider().await;
    let sign_in = SignIn {
        issuer: provider.url.clone(),
        client_id: "hakurei".into(),
        scope: "openid".into(),
    };
    let validator = JwtValidator::from_issuer(&provider.url, "hakurei")
        .await
        .unwrap();
    let site = listen(|_| {
        router(Downloads {
            release: release("signed-in"),
            game_server: Some("https://game.test".into()),
            sign_in: Some((sign_in, validator)),
        })
    })
    .await;

    // The launcher learns from the server where to sign in.
    let (_, offer) = ask(&format!("{site}/api/launcher"), None).await;
    let offer: Value = serde_json::from_str(&offer).unwrap();
    assert_eq!(offer["gameServer"], "https://game.test");
    assert_eq!(offer["release"]["version"], "1.2.3");
    let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let redirect_port = free.local_addr().unwrap().port();
    drop(free);
    let at = AuthConfig {
        issuer: offer["signIn"]["issuer"].as_str().unwrap().into(),
        client_id: offer["signIn"]["clientId"].as_str().unwrap().into(),
        scopes: offer["signIn"]["scope"].as_str().unwrap().into(),
        redirect_port,
    };
    let session = hakurei_login::login_with_opener(&at, |url| {
        tokio::spawn(reqwest::get(url.to_owned()));
    })
    .await
    .unwrap();

    let game = offer["release"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["kind"] == "game")
        .unwrap();
    let addresses = [
        format!("{site}/api/files/{}", game["sha256"].as_str().unwrap()),
        format!("{site}/api/latest/windows-x86_64/game"),
    ];
    let pine = &offer["release"]["content"][0];
    assert_eq!(pine["path"], "plants/pine.png");
    let pine = format!("{site}/api/files/{}", pine["sha256"].as_str().unwrap());
    let [by_hash, latest] = &addresses;
    for (address, content) in [
        (by_hash, "the game"),
        (latest, "the game"),
        (&pine, "a pine"),
    ] {
        let given = ask(address, Some(&session.id_token)).await;
        assert_eq!(given, (200, content.into()));
        let other_app = provider.token("another-app");
        for refused in [None, Some("nonsense"), Some(other_app.as_str())] {
            let (status, said) = ask(address, refused).await;
            assert_eq!(status, 401);
            assert!(said.starts_with("Sign in"));
        }
    }
}

#[tokio::test]
async fn anyone_gets_the_launcher_and_the_installers() {
    let provider = provider().await;
    let sign_in = SignIn {
        issuer: provider.url.clone(),
        client_id: "hakurei".into(),
        scope: "openid".into(),
    };
    let validator = JwtValidator::from_issuer(&provider.url, "hakurei")
        .await
        .unwrap();
    let site = listen(|_| {
        router(Downloads {
            release: release("anyone"),
            game_server: None,
            sign_in: Some((sign_in, validator)),
        })
    })
    .await;
    for (address, content) in [
        ("/api/latest/windows-x86_64/launcher", "the launcher"),
        ("/api/latest/windows-x86_64/installer", "the installer"),
        ("/install.sh", "#!/bin/sh\n"),
    ] {
        let given = ask(&format!("{site}{address}"), None).await;
        assert_eq!(given, (200, content.into()), "{address}");
    }
    for nowhere in [
        "/api/latest/windows-x86_64/notes",
        "/api/latest/linux-x86_64/launcher",
        "/api/latest/..%2Fwindows-x86_64/game",
        "/api/files/0000",
    ] {
        let (status, _) = ask(&format!("{site}{nowhere}"), None).await;
        assert!(matches!(status, 400 | 404), "{nowhere}: {status}");
    }

    let page = reqwest::get(&site).await.unwrap().text().await.unwrap();
    assert!(page.contains("Download for Windows") && page.contains("Linux"));
    assert!(!page.contains("macOS"), "there is no build for it");

    // A broken download can go on where it stopped.
    let part = reqwest::Client::new()
        .get(format!("{site}/api/latest/windows-x86_64/installer"))
        .header("range", "bytes=4-")
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.text().await.unwrap(), "installer");
}
