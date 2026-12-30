//! The download server (ADR-0018). It serves one release from a folder, which is
//! a part of its image, so that putting a version out or taking it back is the
//! same as doing so for the server.
//!
//! The launcher and the installers are for anyone, as people need them to sign
//! in. The game is for who signed in, with the ID token that the game server
//! takes too.

mod page;
mod release;

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, WWW_AUTHENTICATE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::get;
use hakurei_gameserver::auth::JwtValidator;
use serde::Serialize;
use tower::ServiceExt;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeFile;

pub use release::{Content, File, Kind, Release};

/// How people sign in, as the launcher needs to know it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
    pub issuer: String,
    pub client_id: String,
    pub scope: String,
}

/// What the server gives, and to whom.
pub struct Downloads {
    pub release: Release,
    /// Where the game is played, for the launcher to pass on.
    pub game_server: Option<String>,
    /// Who may have the game. `None` lets anyone.
    pub sign_in: Option<(SignIn, JwtValidator)>,
}

type Shared = State<Arc<Downloads>>;

pub fn router(downloads: Downloads) -> Router {
    Router::new()
        .route("/", get(front_page))
        .route("/healthz", get(|| async { "ok" }))
        .route("/install.sh", get(install_script))
        .route("/api/launcher", get(offer))
        .route("/api/files/{sha256}", get(by_hash))
        .route("/api/latest/{platform}/{kind}", get(latest))
        // The game is a third of its size on the way to the launcher.
        .layer(CompressionLayer::new())
        .with_state(Arc::new(downloads))
}

/// It changes with every release, and an older one can come back.
const FRESH: [(axum::http::HeaderName, &str); 1] = [(CACHE_CONTROL, "no-store")];

async fn front_page(State(downloads): Shared, headers: HeaderMap) -> Response {
    let agent = headers
        .get("user-agent")
        .and_then(|agent| agent.to_str().ok())
        .unwrap_or_default();
    let host = headers
        .get("host")
        .and_then(|host| host.to_str().ok())
        .unwrap_or_default();
    (FRESH, Html(page::render(&downloads.release, agent, host))).into_response()
}

/// What the launcher asks first.
async fn offer(State(downloads): Shared) -> Response {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Offer<'a> {
        release: &'a Release,
        game_server: Option<&'a str>,
        sign_in: Option<&'a SignIn>,
    }
    let offer = Offer {
        release: &downloads.release,
        game_server: downloads.game_server.as_deref(),
        sign_in: downloads.sign_in.as_ref().map(|(sign_in, _)| sign_in),
    };
    (FRESH, Json(offer)).into_response()
}

async fn install_script(downloads: Shared, request: Request) -> Response {
    // Linux and macOS have the same script.
    let found = downloads
        .release
        .files
        .iter()
        .find(|file| file.kind == Kind::Installer && !file.platform.starts_with("windows-"));
    match found {
        Some(file) => send(&downloads, file, request).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn by_hash(downloads: Shared, Path(sha256): Path<String>, request: Request) -> Response {
    let Release { files, content, .. } = &downloads.release;
    if let Some(file) = files.iter().find(|f| f.sha256 == sha256) {
        send(&downloads, file, request).await
    } else if let Some(found) = content.iter().find(|c| c.sha256 == sha256) {
        // What the game shows is for who may have the game.
        match may_have_the_game(&downloads, request.headers()) {
            true => send_file(&found.file, &found.sha256, "content", request).await,
            false => sign_in_first(),
        }
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn latest(
    downloads: Shared,
    Path((platform, kind)): Path<(String, Kind)>,
    request: Request,
) -> Response {
    match downloads.release.file(&platform, kind) {
        Some(file) => send(&downloads, file, request).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The only way to a program, whatever address it was asked by.
async fn send(downloads: &Downloads, file: &File, request: Request) -> Response {
    if file.kind == Kind::Game && !may_have_the_game(downloads, request.headers()) {
        return sign_in_first();
    }
    send_file(&file.path, &file.sha256, file.saved_as(), request).await
}

fn sign_in_first() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(WWW_AUTHENTICATE, "Bearer")],
        "Sign in with the launcher to download the game.\n",
    )
        .into_response()
}

async fn send_file(
    path: &std::path::Path,
    sha256: &str,
    saved_as: &str,
    request: Request,
) -> Response {
    // Answers a request for a part too, which goes on with a broken download.
    let Ok(sent) = ServeFile::new(path).oneshot(request).await;
    let mut response = sent.into_response();
    let headers = response.headers_mut();
    let value = |text: &str| HeaderValue::from_str(text).expect("a hash or a file name");
    headers.insert("x-sha256", value(sha256));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_DISPOSITION,
        value(&format!("attachment; filename=\"{saved_as}\"")),
    );
    response
}

fn may_have_the_game(downloads: &Downloads, headers: &HeaderMap) -> bool {
    let Some((_, validator)) = &downloads.sign_in else {
        return true;
    };
    headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "))
        .is_some_and(|token| validator.validate(token).is_ok())
}
