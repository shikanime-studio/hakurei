//! Shared client resources: config, session, channels, selection state.

use crate::auth::{AuthConfig, Session};
use crate::net::Command;
use crate::net::ProjectionUpdate;
use crate::net::ProgressionInfo;
use bevy::prelude::Resource;
use hakurei_client::world::EntityState;
use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;

/// UI → net task: outgoing commands to apply.
#[derive(Resource)]
pub(crate) struct NetCommands(pub mpsc::UnboundedSender<Command>);

/// UI → net task: request a battle reset ("Play Again").
#[derive(Resource)]
pub(crate) struct ResetCommands(pub mpsc::UnboundedSender<()>);

/// The read-only world projection held by the UI, replaced wholesale by each
/// incoming snapshot (no local folding — ADR-0007).
#[derive(Resource)]
pub(crate) struct WorldProjection {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub winner: Option<u32>,
    pub entities: HashMap<u32, EntityState>,
    pub frozen_entities: HashSet<u32>,
    pub flash_rejected: bool,
    /// #204: human-readable rejection reason, set from the server's rejected
    /// event payload so the HUD can show WHY a cast was refused.
    pub rejection_reason: Option<String>,
    /// #208: server build version from snapshots (negotiation check).
    pub server_version: Option<String>,
    /// #208: set when the server build differs from this client — the HUD
    /// surfaces a clear upgrade prompt instead of opaque failures.
    pub version_mismatch: Option<String>,
    /// #229: account progression (level + XP) for the authenticated subject,
    /// carried on every GetState so the HUD can show the carry during play.
    pub progression: Option<ProgressionInfo>,
}

impl Default for WorldProjection {
    fn default() -> Self {
        Self {
            tick: 0,
            active_entity: 0,
            width: 0,
            height: 0,
            winner: None,
            entities: HashMap::new(),
            frozen_entities: HashSet::new(),
            flash_rejected: false,
            rejection_reason: None,
            server_version: None,
            version_mismatch: None,
            progression: None,
        }
    }
}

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

// ---------- #401 (UI half): declared-deck join flow ----------

/// The deck the player declared on the character-select picker, plus the
/// #317 spell-point build authored beside it. `choice: None` when the
/// picker was skipped (dev mode guest) — the join then declares nothing
/// and the server's legacy table-order fill applies.
#[derive(Resource, Default)]
pub(crate) struct DeclaredDeck {
    pub(crate) choice: Option<crate::deck::DeckChoice>,
    /// #317: the index-keyed wire build (deck::wire_build output), keyed by
    /// class-table position in the declared kit.
    pub(crate) spell_points: std::collections::HashMap<u32, u32>,
}

/// Bevy → net task: a deck (re)declaration to join with. The first choice
/// rides `spawn_net_task`; re-entries after a rejected join come through here.
#[derive(Resource, Clone)]
pub(crate) struct JoinTx(pub(crate) mpsc::UnboundedSender<crate::net::JoinRequest>);

/// A SelectCharacter join is in flight — Enter Battle waits for the outcome
/// instead of switching to the battle screen immediately.
#[derive(Resource, Default)]
pub(crate) struct JoinInFlight(pub(crate) bool);

/// Last join rejection, shown on the world-hub status line.
#[derive(Resource, Default)]
pub(crate) struct JoinError(pub(crate) Option<String>);

/// #401: the battle instance the join handshake returned (`Some(battle_id)`
/// = registry-backed private battle, `None` = legacy shared field) —
/// re-entering the battle re-attaches to it instead of re-joining.
#[derive(Resource, Default)]
pub(crate) struct JoinEstablished(pub(crate) Option<u64>);

/// The player's account level fetched via GetProgress; drives the deck
/// picker's mastery cap. `None` until the fetch resolves (or fails).
#[derive(Resource, Default)]
pub(crate) struct PlayerLevel(pub(crate) Option<u32>);

/// Guards one GetProgress fetch at a time for the deck picker.
#[derive(Resource, Default)]
pub(crate) struct ProgressFetchInFlight(pub(crate) bool);

/// #401: background GetProgress result (account level) → Bevy.
#[derive(Resource, Clone)]
pub(crate) struct ProgressTx(pub(crate) mpsc::UnboundedSender<Result<u32, String>>);

#[derive(Resource)]
pub(crate) struct ProgressRx(pub(crate) mpsc::UnboundedReceiver<Result<u32, String>>);
