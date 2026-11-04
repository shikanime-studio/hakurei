//! Shared client resources: config, session, channels, selection state.

use crate::auth::{AuthConfig, Session};
use crate::net::Command;
use crate::net::ProjectionUpdate;
use bevy::prelude::Resource;
use tokio::sync::mpsc;

#[derive(Resource)]
pub(crate) struct ServerAddr(pub(crate) String);

/// SSO config; `None` = dev mode (local guest).
#[derive(Resource)]
pub(crate) struct SsoConfig(pub(crate) Option<AuthConfig>);

/// Authenticated session; `None` until login completes.
#[derive(Resource, Default)]
pub(crate) struct AuthSession(pub(crate) Option<Session>);

/// The player's chosen character class (set on the character select screen).
#[derive(Resource, Default)]
pub(crate) struct PlayerCharacter(pub(crate) Option<u32>);

/// OS-keyring backed session persistence (#207 box 6).
#[derive(Resource, Clone)]
pub(crate) struct SessionStoreRes(
    pub(crate) std::sync::Arc<dyn crate::session_store::SessionStore>,
);

/// Net task receivers held until the player presses "Enter Battle".
#[derive(Resource, Default)]
pub(crate) struct PendingNet(
    pub(crate)  Option<(
        mpsc::UnboundedReceiver<Command>,
        mpsc::UnboundedReceiver<()>,
        mpsc::UnboundedSender<ProjectionUpdate>,
    )>,
);

/// Login result channel (background login thread → Bevy).
#[derive(Resource)]
pub(crate) struct LoginRx(pub(crate) mpsc::UnboundedReceiver<Result<Session, String>>);

#[derive(Resource, Clone)]
pub(crate) struct LoginTx(pub(crate) mpsc::UnboundedSender<Result<Session, String>>);

/// Last login error to show on the login screen.
#[derive(Resource, Default)]
pub(crate) struct LoginError(pub(crate) Option<String>);

/// Guards against double-submitting the login flow.
#[derive(Resource, Default)]
pub(crate) struct LoginInFlight(pub(crate) bool);

/// The currently selected spellcard index (None = movement mode).
#[derive(Resource, Default)]
pub(crate) struct SelectedCard(pub(crate) Option<u32>);

/// Class of the entity the spellbook was built for; triggers repopulation.
#[derive(Resource, Default)]
pub(crate) struct ActiveClass(pub(crate) Option<u32>);
