//! Background networking for the thin client (framework-agnostic).
//!
//! A dedicated tokio runtime (in its own OS thread) owns the gRPC connection.
//! It:
//! 1. Connects to the server and calls Subscribe() — a stream of full world
//!    snapshots (one immediately, then one per state change; ADR-0007).
//! 2. Forwards each snapshot into an unbounded channel to the UI.
//! 3. Reads outgoing commands from the UI and issues them as individual
//!    Move/CastSpellcard/EndTurn RPCs.
//!
//! The UI communicates purely via channels — no locks on the render path.
//! This module carries no UI-framework imports so the gpui port reuses it
//! unchanged (the `Resource` wrappers live in `resources.rs`).

use std::sync::Arc;
use std::thread;

use hakurei_client::world::{
    BeginRequest, CastRequest, DeclaredCard, EndTurnRequest, EntityState, GetStateRequest, Glyph,
    MoveRequest, SubscribeRequest, World, battle_service_client::BattleServiceClient,
    lobby_service_client::LobbyServiceClient,
};
use hakurei_core::world::character::is_player_faction;
use hakurei_core::world::{FACTION_HAKUREI, FACTION_MOUNTAIN};
use tokio::sync::mpsc;

use crate::char_select::character_name;

/// #401 (UI half): the declared-deck join request. The net task performs the
/// `SelectCharacter` handshake before subscribing, which starts a private
/// battle with the player's declared kit.
#[derive(Debug, Clone, Default)]
pub struct JoinRequest {
    pub class: u32,
    pub declared_cards: Vec<String>,
    /// #317: the authored spell-point build (deck index -> points, cap 5).
    /// Empty = the stored sheet build applies.
    pub spell_points: std::collections::HashMap<u32, u32>,
    /// The battle of a friend to join, instead of starting one.
    pub friend: Option<u64>,
    /// The number of a player to ask for a duel, instead of fighting here.
    pub spar_with: Option<u64>,
    /// Look for a ranked duel instead.
    pub ranked: bool,
    /// The id of an item to use up for this duel, or empty.
    pub item: String,
}

/// Which battle to play.
pub enum Join {
    New(JoinRequest),
    /// The unfinished battle the player left, by id.
    Back(u64),
}

/// A command from the UI, already split by verb (ADR-0007: one RPC per verb
/// instead of a generic Apply envelope).
pub enum Command {
    Move {
        actor: u32,
        path: Vec<hakurei_client::world::Coord>,
    },
    Cast {
        caster: u32,
        card_index: u32,
        target: hakurei_client::world::Coord,
    },
    EndTurn,
    /// Stop waiting for the group.
    Begin,
    /// Stop following the battle, so that another one can start.
    Leave,
}

/// #229: minimal progression readout for the HUD.
#[derive(Clone, Debug)]
pub(crate) struct ProgressionInfo {
    pub level: u32,
    pub xp: u64,
    /// XP required to clear the *current* level (i.e. threshold for `level+1`).
    pub xp_for_next: u64,
    /// #233: next kit-width unlock level (L3 = 2nd card, L5 = 3rd card), or 0
    /// when maxed.
    pub next_unlock_level: u32,
    /// Cumulative XP needed for `next_unlock_level`.
    pub next_unlock_xp: u64,
    /// Human label for the next unlock, e.g. "2nd spellcard".
    pub next_unlock_label: String,
}

/// net task → UI: a fresh authoritative snapshot replaces the projection.
pub enum ProjectionUpdate {
    Snapshot(ProjectionWorld),
    /// #401: the SelectCharacter join handshake succeeded. Every later request
    /// carries this battle id.
    Joined(u64),
    /// #401: the join handshake was rejected (bad declaration, subject
    /// missing, nobody to fight). The player returns to the deck screen and
    /// may fix the deck and retry.
    JoinFailed(String),
    /// The connection broke. A snapshot follows once it is back.
    Offline,
    /// The server no longer has the battle.
    Lost,
}

/// Simplified snapshot — carries full entity list.
pub struct ProjectionWorld {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub winner: Option<u32>,
    pub entities: Vec<EntityState>,
    /// Announced cards that have not gone off yet.
    pub declared: Vec<DeclaredCard>,
    /// Zones that hurt whoever starts a turn in them.
    pub glyphs: Vec<Glyph>,
    /// The battle waits for the group, and nobody can act yet.
    pub waiting: bool,
    /// Two players fight each other for nothing.
    pub sparring: bool,
    /// The duel changes the ratings of both.
    pub ranked: bool,
    /// It ended before it began.
    pub called_off: bool,
    /// When the wait or the turn ends by itself.
    pub ends_at: Option<std::time::Instant>,
    /// #229: account progression for the authenticated subject.
    pub progression: Option<ProgressionInfo>,
    /// #208: server build version from the snapshot (negotiation check).
    pub server_version: String,
}

impl ProjectionWorld {
    /// The board as the player with this number sees it. The screen draws the
    /// player's own side as Hakurei's, so whoever was asked to spar, and stands on
    /// the other one, sees the sides exchanged.
    pub fn seen_by(mut self, me: Option<u64>) -> Self {
        // Nobody knows yet who comes for a ranked duel, or as which character.
        if self.ranked && self.waiting {
            self.entities.retain(|e| e.player.is_some());
            if let Some(own) = self.entities.first() {
                self.active_entity = own.id;
            }
        }
        let mut units = self.entities.iter();
        let own = units.find(|e| me.is_some() && e.player.as_ref().map(|p| p.number) == me);
        if !self.sparring || own.is_none_or(|e| is_player_faction(e.faction)) {
            return self;
        }
        let other = |side: u32| match is_player_faction(side) {
            true => FACTION_MOUNTAIN,
            false => FACTION_HAKUREI,
        };
        for unit in &mut self.entities {
            unit.faction = other(unit.faction);
        }
        for glyph in &mut self.glyphs {
            glyph.owner = other(glyph.owner);
        }
        self.winner = self.winner.map(other);
        self
    }

    /// What to call a unit: its character, or its player when two players spar,
    /// who may both play the same one.
    pub fn name_of(&self, unit: &EntityState) -> String {
        let player = unit.player.as_ref().filter(|_| self.sparring);
        player.map_or_else(
            || character_name(unit.class).to_string(),
            |player| player.name.clone(),
        )
    }
}

/// Plays battles on a thread of its own for as long as the app runs. Every
/// `Join` starts or finds one; it is followed until `Command::Leave`. The world
/// link keeps `token` fresh (issue #28).
pub fn spawn_net_task(
    addr: String,
    token: TokenSlot,
    mut join_rx: mpsc::UnboundedReceiver<Join>,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    update_tx: mpsc::UnboundedSender<ProjectionUpdate>,
) {
    thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("net: failed to start tokio runtime: {e}");
                return;
            }
        };
        rt.block_on(async move {
            while let Some(join) = join_rx.recv().await {
                // Left over from the battle before.
                while cmd_rx.try_recv().is_ok() {}
                // A new connection after a lost one returns to the same battle.
                let (join, mut joined_battle_id) = match join {
                    Join::New(join) => (join, None),
                    Join::Back(id) => (JoinRequest::default(), Some(id)),
                };
                while net_main(
                    &addr,
                    &join,
                    &mut joined_battle_id,
                    &mut cmd_rx,
                    &update_tx,
                    &token,
                )
                .await
                {}
            }
        });
    });
}

/// Shared bearer-token slot. The interceptor reads it per request so a
/// background refresh takes effect without rebuilding clients.
pub(crate) type TokenSlot = Arc<std::sync::RwLock<Option<String>>>;

/// Rotate the shared token slot when the session is within `skew` of expiry
/// (issue #28). Returns the new session when rotated. Dev mode is a no-op.
pub(crate) async fn refresh_if_due(
    auth_cfg: Option<&hakurei_login::AuthConfig>,
    session: Option<&hakurei_login::Session>,
    slot: &TokenSlot,
) -> Option<hakurei_login::Session> {
    let (cfg, sess) = match (auth_cfg, session) {
        (Some(cfg), Some(sess))
            if hakurei_login::needs_refresh(sess, std::time::Duration::from_secs(60)) =>
        {
            (cfg, sess)
        }
        _ => return None,
    };
    match hakurei_login::refresh(cfg, sess).await {
        Ok(new) => {
            if let Ok(mut guard) = slot.write() {
                *guard = Some(new.id_token.clone());
            }
            Some(new)
        }
        Err(e) => {
            eprintln!("net: token refresh failed (continuing with current token): {e}");
            None
        }
    }
}

/// Attach `authorization: Bearer <token>` to every outgoing request; no-op in
/// dev mode. Reads the shared slot per request so a refresh applies instantly.
pub(crate) fn auth_interceptor(
    token_slot: TokenSlot,
) -> impl FnMut(tonic::Request<()>) -> Result<tonic::Request<()>, tonic::Status> {
    move |mut req: tonic::Request<()>| {
        if let Ok(guard) = token_slot.read() {
            if let Some(token) = guard.as_ref() {
                if let Ok(value) = format!("Bearer {token}")
                    .parse::<tonic::metadata::MetadataValue<tonic::metadata::Ascii>>()
                {
                    req.metadata_mut().insert("authorization", value);
                }
            }
        }
        Ok(req)
    }
}

/// One connection lifetime. Returns true when the caller should reconnect,
/// false when the battle is left or cannot start.
async fn net_main(
    addr: &str,
    join: &JoinRequest,
    joined_battle_id: &mut Option<u64>,
    cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
    update_tx: &mpsc::UnboundedSender<ProjectionUpdate>,
    token_slot: &TokenSlot,
) -> bool {
    let connected = match hakurei_client::endpoint(addr) {
        Ok(endpoint) => endpoint.connect().await,
        Err(e) => Err(e),
    };
    let channel = match connected {
        Ok(ch) => ch,
        Err(e) => {
            eprintln!("net: connect to {addr} failed: {e}");
            if joined_battle_id.is_none() {
                let msg = "the server does not answer".to_string();
                let _ = update_tx.send(ProjectionUpdate::JoinFailed(msg));
            }
            return resume(*joined_battle_id, update_tx).await;
        }
    };

    // #401: the deck-declaration join handshake. A rejection (InvalidArgument
    // naming the full class kit, nobody to fight here) goes back to the deck
    // screen, whose next choice is a new request. A reconnect skips the
    // handshake and returns to the same battle.
    let battle_id = match *joined_battle_id {
        Some(id) => id,
        None => {
            let mut lobby = LobbyServiceClient::with_interceptor(
                channel.clone(),
                auth_interceptor(token_slot.clone()),
            );
            let request = hakurei_client::world::SelectCharacterRequest {
                class: join.class,
                declared_cards: join.declared_cards.clone(),
                spell_points: join.spell_points.clone(),
                battle_id: join.friend,
                with_group: true,
                item: join.item.clone(),
                spar_with: join.spar_with,
                ranked: join.ranked,
            };
            match lobby.select_character(request).await {
                Ok(resp) => {
                    let id = resp.into_inner().battle_id;
                    // A friend or an agent joins with this number.
                    eprintln!("net: joined battle {id}");
                    *joined_battle_id = Some(id);
                    let _ = update_tx.send(ProjectionUpdate::Joined(id));
                    id
                }
                Err(status) => {
                    eprintln!("net: join failed: {status}");
                    let msg = status.message().to_string();
                    let _ = update_tx.send(ProjectionUpdate::JoinFailed(msg));
                    return false;
                }
            }
        }
    };

    let mut subscribe_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut stream = match subscribe_client
        .subscribe(SubscribeRequest { battle_id })
        .await
    {
        Ok(s) => s.into_inner(),
        Err(e) => {
            eprintln!("net: subscribe failed: {e}");
            if e.code() == tonic::Code::NotFound {
                let _ = update_tx.send(ProjectionUpdate::Lost);
                return false;
            }
            return resume(*joined_battle_id, update_tx).await;
        }
    };
    // Clicks made without a connection were meant for a board that has changed
    // since.
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, Command::Leave) {
            return false;
        }
    }

    // Outgoing mutation clients (ADR-0007: one RPC per verb).
    let mut move_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut cast_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    let mut turn_client = BattleServiceClient::with_interceptor(
        channel.clone(),
        auth_interceptor(token_slot.clone()),
    );
    // Liveness probe (replaces Keepalive): a cheap unary GetState.
    let mut state_client =
        BattleServiceClient::with_interceptor(channel, auth_interceptor(token_slot.clone()));

    // Liveness ping cadence (was Keepalive; now GetState per ADR-0007).
    let mut keepalive = tokio::time::interval(std::time::Duration::from_secs(20));

    loop {
        tokio::select! {
            // Incoming server → UI: full snapshots only.
            msg = stream.message() => {
                match msg {
                    Ok(Some(world)) => {
                        handle_snapshot(world, update_tx);
                    }
                    Ok(None) => {
                        eprintln!("net: subscribe stream closed by server");
                        return resume(*joined_battle_id, update_tx).await;
                    }
                    Err(e) => {
                        eprintln!("net: subscribe stream error: {e}");
                        return resume(*joined_battle_id, update_tx).await;
                    }
                }
            }
            // Outgoing UI → server: verb RPCs.
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(Command::Move { actor, path }) => {
                        if let Err(e) = move_client.r#move(MoveRequest { battle_id,
                            actor,
                            path,
                        }).await {
                            eprintln!("net: move failed: {e}");
                        }
                    }
                    Some(Command::Cast { caster, card_index, target }) => {
                        if let Err(e) = cast_client.cast_spellcard(CastRequest { battle_id,
                            caster,
                            card_index,
                            target: Some(target),
                        }).await {
                            eprintln!("net: cast failed: {e}");
                        }
                    }
                    Some(Command::EndTurn) => {
                        if let Err(e) = turn_client.end_turn(EndTurnRequest { battle_id }).await {
                            eprintln!("net: end_turn failed: {e}");
                        }
                    }
                    Some(Command::Begin) => {
                        if let Err(e) = turn_client.begin(BeginRequest { battle_id }).await {
                            eprintln!("net: begin failed: {e}");
                        }
                    }
                    Some(Command::Leave) => return false,
                    None => {
                        eprintln!("net: command channel closed, shutting down");
                        return false;
                    }
                }
            }
            // Liveness: cheap unary GetState keeps intermediaries happy and
            // detects a dead connection even when no snapshots are flowing.
            _ = keepalive.tick() => {
                if let Err(e) = state_client.get_state(GetStateRequest { battle_id }).await {
                    eprintln!("net: liveness get_state failed: {e}");
                    return resume(*joined_battle_id, update_tx).await;
                }
            }
        }
    }
}

/// Whether to reconnect after losing the server. The server saves every battle,
/// so a joined one is still there once a server answers again.
async fn resume(
    joined_battle_id: Option<u64>,
    update_tx: &mpsc::UnboundedSender<ProjectionUpdate>,
) -> bool {
    if joined_battle_id.is_some() {
        let _ = update_tx.send(ProjectionUpdate::Offline);
        // Not all at the same moment, when a server with many players dies.
        let pause = rand::Rng::gen_range(&mut rand::thread_rng(), 1000..3000);
        tokio::time::sleep(std::time::Duration::from_millis(pause)).await;
    }
    joined_battle_id.is_some()
}

fn handle_snapshot(world: World, update_tx: &mpsc::UnboundedSender<ProjectionUpdate>) {
    let _ = update_tx.send(ProjectionUpdate::Snapshot(ProjectionWorld {
        tick: world.tick,
        active_entity: world.active_entity,
        width: world.width,
        height: world.height,
        winner: world.winner,
        entities: world.entities,
        declared: world.declared,
        glyphs: world.glyphs,
        waiting: world.waiting,
        sparring: world.sparring,
        ranked: world.ranked,
        called_off: world.called_off,
        ends_at: world
            .time_left_ms
            .map(|left| std::time::Instant::now() + std::time::Duration::from_millis(left.into())),
        server_version: world.server_version,
        progression: world.progress.as_ref().map(|p| ProgressionInfo {
            level: p.level,
            xp: p.xp,
            xp_for_next: p.xp_for_next,
            next_unlock_level: p.next_unlock_level,
            next_unlock_xp: p.next_unlock_xp,
            next_unlock_label: p.next_unlock_label.clone(),
        }),
    }));
}
