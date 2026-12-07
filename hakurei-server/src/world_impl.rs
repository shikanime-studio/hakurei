//! `BattleService` gRPC facade (ADR-0007): state-oriented RPCs over the
//! authoritative actor (ADR-003). The actor's internal event broadcast stays
//! an implementation detail — the subscriber bridge folds events into fresh
//! `World` snapshots, so event deltas never reach the wire.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use kameo::actor::{ActorRef, Spawn};
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Response, Status, async_trait};
use tracing::Instrument;
use {futures::Stream, hakurei_core::world as core};

use crate::auth;
use crate::obs;
use crate::persistence::Persistence;
use crate::world::battle_service_server::BattleService;
use crate::world::{
    CastRequest, CastResult, Coord as ProtoCoord, EndTurnRequest, EndTurnResult, EntityState,
    GetStateRequest, MoveRequest, MoveResult, ProgressionInfo, ResetRequest, ResetResponse,
    SpellcardInfo, SubscribeRequest, World as ProtoWorld,
};
use hakurei_core::world::actor::{
    Apply, NoCheckpoint, OwnerOf, Reset, Snapshot, Subscribe, WorldActor, WorldSnapshot,
};
use hakurei_core::world::ownership::Owner;
use hakurei_core::world::types::{Command, Event, StatusKind};

/// How long the subscriber bridge waits before re-polling after observing an
/// event: small enough to feel instant, large enough to coalesce a burst of
/// events into one snapshot push.
const SNAPSHOT_COALESCE: std::time::Duration = std::time::Duration::from_millis(16);

/// Adapter bridging `persistence::Persistence` → `Checkpoint` trait.
/// Spawns the async save on a background tokio task so the actor message
/// handler stays non-blocking.
struct PgCheckpoint {
    persistence: Persistence,
    runtime: tokio::runtime::Handle,
}

impl hakurei_core::world::actor::Checkpoint for PgCheckpoint {
    fn save(&self, snap: &WorldSnapshot) {
        let p = self.persistence.clone();
        let snap = snap.clone();
        // Fire-and-forget: persistence errors are non-critical (ADR-004).
        let _ = self.runtime.spawn(async move { p.save(&snap).await });
    }
}

/// The battle service wraps the combat `WorldActor` (ADR-003) — the single
/// authoritative sim (ADR-001) — and routes state-oriented RPCs to actor asks.
#[derive(Clone)]
pub struct WorldServiceImpl {
    /// Legacy boot actor: serves every request that carries no `battle_id`
    /// (expand phase of #84 — the singleton remains the default path).
    pub actor: ActorRef<WorldActor>,
    pub epoch: Arc<AtomicU64>,
    /// Per-battle instances (#84). `None` = registry routing disabled (pure
    /// legacy service, e.g. the plain boot path).
    pub registry: Option<crate::battle_registry::BattleRegistry>,
    /// Account-level progression (#79): XP/level sheets keyed by subject.
    pub progression:
        std::sync::Arc<tokio::sync::Mutex<hakurei_core::progression::ProgressionStore>>,
    /// Durable sheet persistence (#79 slice 2): Postgres when `DATABASE_URL`
    /// is set, in-memory otherwise. The watcher mirrors every award here so
    /// sheets survive restarts.
    pub sheets: crate::sheet::SheetStore,
    /// #178 slice 1: identity rows behind subjects (data-model minimum).
    pub accounts: crate::accounts::AccountStore,
    /// Scenario name for grant attribution (env-selected at boot).
    scenario_name: String,
    /// #79 idempotence: the winner already granted this actor lifetime.
    awarded_winner:
        std::sync::Arc<tokio::sync::Mutex<Option<hakurei_core::world::types::FactionId>>>,
    /// Latest authoritative snapshot kept warm for subscribers. Written on
    /// every mutation; each Subscribe stream reads it.
    latest: Arc<tokio::sync::RwLock<Option<ProtoWorld>>>,
}

impl WorldServiceImpl {
    /// Spawn the single authoritative world. Connects to Postgres if
    /// `DATABASE_URL` is set (ADR-004); otherwise runs in-memory (dev mode).
    pub async fn new() -> Self {
        let persistence = Persistence::connect().await;
        let runtime = tokio::runtime::Handle::current();

        // Load a checkpoint if present. A corrupt/truncated blob is a FATAL
        // boot error (issue #106): we must NOT silently fall back to a fresh
        // world — that would resurrect a default state and lose all progress.
        // `Ok(None)` (empty table / persistence disabled) is the only valid
        // path to seeding a fresh world.
        let world = match persistence.load().await {
            Ok(Some(snap)) => rebuild_world_from_snapshot(snap),
            Ok(None) => seed_world(),
            Err(e) => panic!("refusing to boot on bad checkpoint: {e}"),
        };

        let checkpoint: Box<dyn hakurei_core::world::actor::Checkpoint> =
            if persistence.is_enabled() {
                Box::new(PgCheckpoint {
                    persistence,
                    runtime,
                })
            } else {
                Box::new(NoCheckpoint)
            };

        let actor = WorldActor::spawn((world, checkpoint));
        let epoch = Arc::new(AtomicU64::new(0));
        // #216: rehydrate the live progression store from the durable sheet
        // store so XP/level/plays survive restarts. Without this, every boot
        // reset the in-memory store to empty and the HUD's "restart the
        // server to play again" was literally true — progress evaporated.
        let sheets = crate::sheet::SheetStore::connect().await;
        let mut prog = hakurei_core::progression::ProgressionStore::new();
        prog.rehydrate(sheets.all().await);
        Self {
            actor,
            epoch,
            registry: None,
            progression: std::sync::Arc::new(tokio::sync::Mutex::new(prog)),
            accounts: crate::accounts::AccountStore::connect().await,
            sheets,
            scenario_name: std::env::var("HAKUREI_SCENARIO").unwrap_or_else(|_| "skirmish".into()),
            awarded_winner: std::sync::Arc::new(tokio::sync::Mutex::new(None)),
            latest: Arc::new(tokio::sync::RwLock::new(None)),
        }
    }

    /// #79: award XP to every subject owning an entity once a battle resolves.
    /// Idempotent per resolution: only fires on the None -> Some transition.
    async fn maybe_award_progress(&self, snap: &WorldSnapshot) {
        self.maybe_award_progress_on(&self.actor, snap).await;
    }

    async fn maybe_award_progress_on(
        &self,
        battle_actor: &ActorRef<WorldActor>,
        snap: &WorldSnapshot,
    ) {
        let Some(winner) = snap.winner else {
            return;
        };
        // Cheap idempotence: the award map rides the progression lock; a
        // resolved battle is only granted once per actor lifetime (reset
        // clears winner back to None, re-arming).
        let mut awarded = self.awarded_winner.lock().await;
        if awarded.is_some() {
            return;
        }
        *awarded = Some(winner);

        let mut prog = self.progression.lock().await;
        for e in &snap.entities {
            if let Ok(hakurei_core::world::Owner::Subject(ref subject)) = battle_actor
                .ask(hakurei_core::world::actor::OwnerOf { entity: e.id })
                .await
            {
                let won = e.faction == winner;
                let outcome = hakurei_core::progression::BattleOutcome {
                    outcome: if won {
                        hakurei_core::progression::Outcome::Win
                    } else {
                        hakurei_core::progression::Outcome::Loss
                    },
                    scenario: self.scenario_name.clone(),
                };
                let (xp, levels) = prog.record(subject, &outcome);
                tracing::info!(subject, xp, levels, won, "progression: battle recorded");
            }
        }
    }

    /// #79: watch the actor's event stream and grant XP when a battle ends.
    /// Lives on the actor broadcast so EVERY resolution path (human RPCs AND
    /// the AI driver's direct applies) is covered exactly once.
    pub fn spawn_progression_watcher(&self) {
        let actor = self.actor.clone();
        let progression = self.progression.clone();
        let awarded = self.awarded_winner.clone();
        let scenario = self.scenario_name.clone();
        let sheets = self.sheets.clone();
        let accounts = self.accounts.clone_arc();
        tokio::spawn(async move {
            let Ok(mut rx) = actor.ask(Subscribe).into_future().await else {
                tracing::error!("progression watcher: subscribe failed");
                return;
            };
            loop {
                // Broadcast receiver: a lagged recv wraps; the battle this
                // watcher cares about is over by then, so treat errors as exit.
                let Ok((_, event)) = rx.recv().await else {
                    break;
                };
                // #268: classify the terminal event — BattleEnded awards
                // Win/Loss per faction; Event::Draw (#267 mutual elimination)
                // awards the draw grant to every participant.
                let outcome_for_all = match event {
                    hakurei_core::world::Event::Draw { .. } => {
                        Some(hakurei_core::progression::Outcome::Draw)
                    }
                    _ => None,
                };
                let winner = match event {
                    hakurei_core::world::Event::BattleEnded { winner } => Some(winner),
                    _ if outcome_for_all.is_some() => None, // draw: no winner
                    _ => continue,
                };
                let mut awarded = awarded.lock().await;
                if awarded.is_some() {
                    continue;
                }
                *awarded = winner;
                drop(awarded);

                // Resolve ownership for every entity via the actor seam.
                let Ok(snap) = actor.ask(Snapshot).into_future().await else {
                    continue;
                };
                let mut prog = progression.lock().await;
                for e in &snap.entities {
                    if let Ok(hakurei_core::world::Owner::Subject(ref subject)) = actor
                        .ask(hakurei_core::world::actor::OwnerOf { entity: e.id })
                        .await
                    {
                        // #178 slice 1: ensure the identity row exists for any
                        // subject that reaches the progression path.
                        let _ = accounts.get_or_create(subject).await;
                        let result = match outcome_for_all {
                            Some(o) => o,
                            None => {
                                let w = winner.unwrap();
                                if e.faction == w {
                                    hakurei_core::progression::Outcome::Win
                                } else {
                                    hakurei_core::progression::Outcome::Loss
                                }
                            }
                        };
                        let outcome = hakurei_core::progression::BattleOutcome {
                            outcome: result,
                            scenario: scenario.clone(),
                        };
                        let (xp, levels) = prog.record(subject, &outcome);
                        tracing::info!(subject, xp, levels, "progression: battle recorded");
                        // #79 slice 2 + #216: mirror into the durable sheet
                        // store so XP, level, AND the per-scenario play
                        // counters (anti-farm decay state) survive restarts.
                        if let Some(sheet) = prog.get(subject) {
                            let mut durable = sheets.load(subject).await;
                            durable.xp = sheet.xp;
                            durable.level = sheet.level;
                            durable.plays = sheet.scenario_plays.clone();
                            sheets.save(subject, &durable).await;
                        }
                    }
                }
            }
        });
    }

    /// Route to the battle instance addressed by `battle_id` (#84): a live
    /// id resolves to its registry actor; absent/zero falls back to the
    /// legacy boot actor; an unknown id is a NOT_FOUND.
    /// Test/registry-facing alias for `resolve_actor` (#84 isolation proof).
    pub fn resolve_actor_pub(&self, battle_id: u64) -> Result<ActorRef<WorldActor>, Status> {
        self.resolve_actor(battle_id)
    }

    fn resolve_actor(&self, battle_id: u64) -> Result<ActorRef<WorldActor>, Status> {
        match (battle_id, &self.registry) {
            (0, _) | (_, None) => Ok(self.actor.clone()),
            (id, Some(reg)) => reg
                .get(id)
                .map(|h| h.actor)
                .ok_or_else(|| Status::not_found(format!("battle {id} not found"))),
        }
    }

    async fn snapshot(&self) -> Result<WorldSnapshot, Status> {
        self.snapshot_of(self.actor.clone()).await
    }

    async fn snapshot_of(&self, actor: ActorRef<WorldActor>) -> Result<WorldSnapshot, Status> {
        actor
            .ask(Snapshot)
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))
    }

    /// Authoritative snapshot → wire type.
    fn proto_world(snap: &WorldSnapshot) -> ProtoWorld {
        ProtoWorld {
            tick: snap.tick,
            active_entity: snap.active_entity,
            entity_count: snap.entity_count as u32,
            width: snap.width as u32,
            height: snap.height as u32,
            winner: snap.winner,
            progress: None,
            // #208: version negotiation — every snapshot carries the server
            // build so clients can detect skew on connect.
            server_version: env!("CARGO_PKG_VERSION").to_string(),
            entities: snapshot_to_proto_entities(snap),
        }
    }

    /// Re-pull the authoritative snapshot and cache it for subscribers.
    async fn refresh_latest(&self) -> Result<ProtoWorld, Status> {
        let world = Self::proto_world(&self.snapshot().await?);
        *self.latest.write().await = Some(world.clone());
        Ok(world)
    }

    /// Apply a converted command with metrics + tracing. Returns whether the
    /// sim accepted it (`Event::Rejected` alone = rejected).
    async fn apply_command(
        &self,
        actor: ActorRef<WorldActor>,
        command: Command,
        kind: &'static str,
        op: &'static str,
    ) -> Result<bool, Status> {
        let events: Vec<Event> = actor
            .ask(Apply { command })
            .into_future()
            .instrument(tracing::info_span!("battle.apply", kind))
            .await
            .map_err(|e| {
                tracing::error!(error = %e, kind, "apply failed");
                obs::metrics().errors.add(1, &[obs::kv("op", op)]);
                Status::internal(format!("actor error: {e}"))
            })?;
        obs::metrics().commands.add(1, &[obs::kv("kind", kind)]);
        if actor == self.actor {
            self.refresh_latest().await?;
        }
        Ok(!matches!(events.as_slice(), [Event::Rejected]))
    }

    /// The entity whose turn is currently active (authorizes `EndTurn`).
    async fn active_entity_of(&self, actor: &ActorRef<WorldActor>) -> u32 {
        match actor.ask(Snapshot).await {
            Ok(s) => s.active_entity,
            Err(_) => 0,
        }
    }

    /// Whether `entity` is owned by `subject` (issues #15/#20).
    async fn owns(&self, actor: &ActorRef<WorldActor>, entity: u32, subject: &str) -> bool {
        matches!(
            actor.ask(OwnerOf { entity }).await,
            Ok(Owner::Subject(ref owner)) if owner == subject
        )
    }
}

/// Rebuild a `World` from a deserialized `WorldSnapshot`.
pub(crate) fn rebuild_world_from_snapshot(snap: WorldSnapshot) -> core::World {
    let mut world = core::World::new(snap.width, snap.height);
    world.tick = snap.tick;
    world.winner = snap.winner;
    for e in &snap.entities {
        world.spawn_entity(e.id, e.class, e.faction, core::Coord::new(e.x, e.y));
        let entity = world.entities.get_mut(&e.id).unwrap();
        entity.hp = e.hp;
        entity.max_hp = e.max_hp;
        entity.ap = e.ap;
        entity.mp = e.mp;
        entity.alive = e.alive;
        entity.statuses = e.statuses.clone();
        // #282: postmortem counters survive checkpoints too.
        entity.damage_dealt = e.damage_dealt;
        entity.damage_taken = e.damage_taken;
        entity.idle_ap_turns = e.idle_ap_turns;
        entity.idle_ap_starved_turns = e.idle_ap_starved_turns;
        entity.idle_ap_banked_turns = e.idle_ap_banked_turns;
    }
    // Restore AFTER the spawn loop: `spawn_entity` seeds `active_entity` with
    // the first id it inserts, which would otherwise clobber the snapshot's
    // real active entity and make every server-AI `decide` see
    // `actor != active_entity` → permanent `EndTurn` stalling (issue #56).
    world.active_entity = snap.active_entity;
    world
}

/// Build the boot scenario: `HAKUREI_SCENARIO` names it (issue #35); unknown
/// names fall back to `skirmish` inside `find_scenario`. A structurally
/// invalid scenario fails loudly — a broken encounter must not boot.
pub(crate) fn seed_world() -> core::World {
    seed_world_named().1
}

/// Build the boot scenario and report its name (#364): the private-battle
/// join path needs the scenario name to apply the shared enemy-tier
/// scaling tables (`hakurei_content::tier_scaling`), which key the SDM
/// gatekeeper coupling and the bamboo ambush on scenario identity.
pub(crate) fn seed_world_named() -> (String, core::World) {
    let name = std::env::var("HAKUREI_SCENARIO").unwrap_or_else(|_| "skirmish".into());
    seed_world_for(&name)
}

/// Seed a battle for a named scenario (zone encounters pass their zone's
/// scenario here; unknown names fall back to `skirmish` in `find_scenario`).
pub(crate) fn seed_world_for(name: &str) -> (String, core::World) {
    let scenario = hakurei_core::world::find_scenario(name);
    match scenario.build() {
        Ok(world) => {
            // #227 wiring gap: phase attachments (#165) and the boss-posture
            // scaffolding existed only in content-crate tests — the live boot
            // path never attached them, so every boss-driven posture rule
            // no-op'd in production. Attach here so the SDM boss gets its
            // three-phase kit and the AP-economy posture can engage.
            // NOTE: the private-battle join path overwrites this fixed depth
            // with the tier-coupled phase count (#141) via
            // `apply_enemy_tier_scaling`; the legacy boot world keeps depth 3.
            let mut world = world;
            hakurei_content::boss_attachments::attach_boss_phases(&mut world, 3);
            tracing::info!(scenario = scenario.name, "seeded battle scenario");
            (name.to_string(), world)
        }
        Err(e) => panic!("invalid scenario {name}: {e}"),
    }
}

fn snapshot_to_proto_entities(snap: &WorldSnapshot) -> Vec<EntityState> {
    snap.entities
        .iter()
        .map(|e| EntityState {
            id: e.id,
            class: e.class,
            faction: e.faction,
            pos: Some(ProtoCoord { x: e.x, y: e.y }),
            hp: e.hp,
            max_hp: e.max_hp,
            ap: e.ap,
            mp: e.mp,
            alive: e.alive,
            frozen: e.statuses.iter().any(|s| matches!(s, StatusKind::Frozen)),
            damage_dealt: e.damage_dealt,
            damage_taken: e.damage_taken,
            idle_ap_turns: e.idle_ap_turns,
            idle_ap_starved_turns: e.idle_ap_starved_turns,
            idle_ap_banked_turns: e.idle_ap_banked_turns,
            spellcards: e
                .spellcard_set
                .iter()
                .map(|c| SpellcardInfo {
                    ap_cost: c.ap_cost,
                    range: c.range,
                    effect: c.effect,
                    power: c.power,
                    aoe: c.aoe,
                    aoe_radius: c.aoe_radius,
                })
                .collect(),
        })
        .collect()
}

fn kind_name(command: &Command) -> &'static str {
    match command {
        Command::ApplySpellcard { .. } => "apply_spellcard",
        Command::Move { .. } => "move",
        Command::EndTurn => "end_turn",
    }
}

#[async_trait]
impl BattleService for WorldServiceImpl {
    async fn get_state(
        &self,
        request: Request<GetStateRequest>,
    ) -> Result<Response<ProtoWorld>, Status> {
        let subject = auth::require_subject(&request)?;
        let actor = self.resolve_actor(request.get_ref().battle_id.unwrap_or(0))?;
        let mut world = Self::proto_world(&self.snapshot_of(actor).await?);
        // #229: surface the subject's account progression so the client HUD can
        // show the carry (XP bar, level, kit-unlock hint) during play.
        world.progress = self.progression_for(&subject).await;
        Ok(Response::new(world))
    }

    async fn r#move(&self, request: Request<MoveRequest>) -> Result<Response<MoveResult>, Status> {
        let subject = auth::require_subject(&request)?;
        let req = request.into_inner();
        let actor = self.resolve_actor(req.battle_id.unwrap_or(0))?;
        if !self.owns(&actor, req.actor, &subject).await {
            return Err(Status::permission_denied(format!(
                "entity {} is not controlled by {}",
                req.actor, subject
            )));
        }
        let path: Vec<core::Coord> = req
            .path
            .iter()
            .map(|c| core::Coord::new(c.x, c.y))
            .collect();
        let command = Command::Move {
            actor: req.actor,
            path,
        };
        let kind = kind_name(&command);
        let accepted = self.apply_command(actor, command, kind, "move").await?;
        Ok(Response::new(MoveResult { accepted }))
    }

    async fn cast_spellcard(
        &self,
        request: Request<CastRequest>,
    ) -> Result<Response<CastResult>, Status> {
        let subject = auth::require_subject(&request)?;
        let req = request.into_inner();
        let actor = self.resolve_actor(req.battle_id.unwrap_or(0))?;
        if !self.owns(&actor, req.caster, &subject).await {
            return Err(Status::permission_denied(format!(
                "entity {} is not controlled by {}",
                req.caster, subject
            )));
        }
        let target = req
            .target
            .ok_or_else(|| Status::invalid_argument("target missing"))?;
        let command = Command::ApplySpellcard {
            caster: req.caster,
            card_index: req.card_index,
            target: core::Coord::new(target.x, target.y),
        };
        let accepted = self
            .apply_command(actor, command, "apply_spellcard", "cast")
            .await?;
        Ok(Response::new(CastResult { accepted }))
    }

    async fn end_turn(
        &self,
        request: Request<EndTurnRequest>,
    ) -> Result<Response<EndTurnResult>, Status> {
        let subject = auth::require_subject(&request)?;
        let actor = self.resolve_actor(request.get_ref().battle_id.unwrap_or(0))?;
        let controlled = self.active_entity_of(&actor).await;
        if !self.owns(&actor, controlled, &subject).await {
            return Err(Status::permission_denied(format!(
                "entity {controlled} is not controlled by {subject}"
            )));
        }
        let accepted = self
            .apply_command(actor, Command::EndTurn, "end_turn", "end_turn")
            .await?;
        Ok(Response::new(EndTurnResult { accepted }))
    }

    type SubscribeStream = Pin<Box<dyn Stream<Item = Result<ProtoWorld, Status>> + Send>>;

    async fn subscribe(
        &self,
        request: Request<SubscribeRequest>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        auth::require_subject(&request)?;
        let actor = self.resolve_actor(request.get_ref().battle_id.unwrap_or(0))?;

        // First frame: current state immediately.
        let first = Self::proto_world(&self.snapshot_of(actor.clone()).await?);

        let mut rx = actor
            .ask(Subscribe)
            .into_future()
            .instrument(tracing::info_span!("battle.subscribe"))
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        obs::metrics().watch_streams.add(1, &[]);

        let (tx, rx_out) = tokio::sync::mpsc::channel::<Result<ProtoWorld, Status>>(8);
        let _ = tx.send(Ok(first)).await;

        // Bridge: internal actor broadcast → fresh full-snapshot pushes.
        // Events themselves never cross this boundary; they only trigger a
        // re-pull of the authoritative state. We pull a FRESH snapshot from the
        // actor on every event rather than reading the shared `latest`, because
        // the in-process AI driver mutates the world via `actor.ask(Apply)`
        // directly and never goes through `refresh_latest` — so `latest` would
        // go stale across AI turns and a subscriber (e.g. an agent driving the
        // player faction) would never see the turn advance (issue #49).
        let actor = self.actor.clone();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(_) => {
                        // Coalesce bursts, then push a fresh snapshot.
                        while rx.try_recv().is_ok() {}
                        tokio::time::sleep(SNAPSHOT_COALESCE).await;
                        while rx.try_recv().is_ok() {}
                        match actor.ask(Snapshot).await {
                            Ok(snap) => {
                                let world = WorldServiceImpl::proto_world(&snap);
                                if tx.send(Ok(world)).await.is_err() {
                                    break; // client went away
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        // Harmless under ADR-0007: dropped notifications cost
                        // nothing — every later event triggers a fresh pull.
                        tracing::warn!(skipped = n, "subscribe lagged");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        Ok(Response::new(Box::pin(ReceiverStream::new(rx_out))))
    }

    async fn reset(
        &self,
        request: Request<ResetRequest>,
    ) -> Result<Response<ResetResponse>, Status> {
        // #214: ownership check. A bearer token alone must not be enough to
        // tear down someone else's match.
        let subject = auth::require_subject(&request)?;
        let battle_id = request.get_ref().battle_id.unwrap_or(0);
        let (actor, epoch) = match (battle_id, &self.registry) {
            (id, Some(reg)) if id != 0 => {
                let h = reg
                    .get(id)
                    .ok_or_else(|| Status::not_found(format!("battle {id} not found")))?;
                if h.creator != subject {
                    return Err(Status::permission_denied(format!(
                        "battle {id} belongs to another subject"
                    )));
                }
                (h.actor, h.epoch)
            }
            // Legacy singleton: only a subject owning an entity in this world
            // may reset it. Fresh boot binds player entities to the dev
            // subject, so dev mode keeps working (#15 seed).
            _ => {
                let snap = self
                    .actor
                    .ask(Snapshot)
                    .await
                    .map_err(|e| Status::internal(format!("actor error: {e}")))?;
                let mut owns_any = false;
                for e in &snap.entities {
                    if let Ok(Owner::Subject(ref owner)) =
                        self.actor.ask(OwnerOf { entity: e.id }).await
                    {
                        if owner == &subject {
                            owns_any = true;
                            break;
                        }
                    }
                }
                if !owns_any {
                    return Err(Status::permission_denied(
                        "only a participant may reset this battle",
                    ));
                }
                (self.actor.clone(), self.epoch.clone())
            }
        };
        actor
            .ask(Reset {
                world: seed_world(),
            })
            .into_future()
            .instrument(tracing::info_span!("battle.reset"))
            .await
            .map_err(|e| Status::internal(format!("actor error: {e}")))?;
        // Bump the epoch so any in-flight driver stops itself, then spawn a
        // fresh driver for the reset world (issue #12).
        epoch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        crate::ai::spawn_ai_driver(actor.clone(), epoch.clone());
        Ok(Response::new(ResetResponse {}))
    }
}

/// #229 progression resolution for the HUD (inherent helper, not a trait method).
impl WorldServiceImpl {
    async fn progression_for(&self, subject: &str) -> Option<ProgressionInfo> {
        // Live store wins when present (same battle, pre-mirror); fall back to
        // the durable sheet, then defaults. Mirrors `get_progress` precedence.
        // Both sheet types carry `xp`/`level`; the durable sheet is the one with
        // `xp_for_level` thresholds, so read through it when available.
        let (level, xp) = {
            let live: Option<hakurei_core::progression::CharacterSheet> = self
                .progression
                .try_lock()
                .ok()
                .and_then(|s| s.get(subject).cloned());
            if let Some(l) = live {
                (l.level, l.xp)
            } else {
                let d = self.sheets.load(subject).await;
                (d.level, d.xp)
            }
        };
        let cur = crate::sheet::xp_for_level(level);
        let next = crate::sheet::xp_for_level(level + 1);
        // #233: next kit-width unlock (L3 = 2nd card, L5 = 3rd card). The
        // cumulative-XP thresholds come from the same curve `xp_for_level` uses,
        // so the HUD can name the payoff the XP bar fills toward.
        // #184 slice 2: post-max levels surface milestone callouts instead of a
        // blank label — vertical progression stays legible past the full kit.
        let (unlock_level, unlock_label) = match level {
            0..=1 => (3, "2nd spellcard"),
            2..=3 => (5, "3rd spellcard"),
            4..=6 => (7, "+1 AP milestone"),
            7..=8 => (9, "+2 AP · +1 MP milestone"),
            _ => (0, ""),
        };
        let unlock_xp = if unlock_level == 0 {
            0
        } else {
            // Remaining cumulative XP from the current total to the unlock level
            // (not the within-level `xp` the proto also carries), so the client
            // can print "N XP to go" directly without re-deriving the curve.
            crate::sheet::xp_for_level(unlock_level).saturating_sub(xp)
        };
        Some(ProgressionInfo {
            xp: xp.saturating_sub(cur),
            level,
            xp_for_next: next.saturating_sub(cur).max(1),
            next_unlock_level: unlock_level,
            next_unlock_xp: unlock_xp,
            next_unlock_label: unlock_label.to_string(),
        })
    }
}
