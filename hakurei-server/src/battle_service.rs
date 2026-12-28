//! `BattleService` (ADR-0007): state-oriented RPCs over the battle actors.
//! Clients receive whole `World` snapshots, never event deltas.

use std::pin::Pin;
use std::time::Duration;

use futures::Stream;
use hakurei_core::progression::xp_to_reach;
use hakurei_core::world as core;
use hakurei_core::world::Command;
use hakurei_core::world::character::{SpellEffect, Spellcard};
use hakurei_core::world::grid::AoeShape;
use tokio::sync::mpsc;
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::{ReceiverStream, WatchStream};
use tonic::metadata::MetadataMap;
use tonic::{Code, Request, Response, Status, async_trait};
use tracing::Instrument;

use crate::auth;
use crate::battle::{BattleError, BattleState};
use crate::battles::Battles;
use crate::cluster::{self, Cluster};
use crate::obs;
use crate::sheet::{CharacterSheet, SheetStore};
use crate::world::battle_service_server::BattleService;
use crate::world::{
    BeginRequest, BeginResponse, CastRequest, CastResult, Coord, DeclaredCard, EndTurnRequest,
    EndTurnResult, EntityState, GetStateRequest, Glyph, MoveRequest, MoveResult, Player,
    ProgressionInfo, ResetRequest, ResetResponse, SpellcardInfo, SubscribeRequest, World,
};

#[derive(Clone)]
pub struct BattleServiceImpl {
    pub battles: Battles,
    pub cluster: Cluster,
    pub sheets: SheetStore,
}

impl BattleServiceImpl {
    /// Apply a player's command, with metrics and tracing.
    async fn play(
        &self,
        battle_id: u64,
        subject: String,
        command: Command,
        kind: &'static str,
    ) -> Result<bool, Status> {
        let accepted = self
            .battles
            .play(battle_id, subject, command)
            .instrument(tracing::info_span!("battle.play", kind))
            .await
            .inspect_err(|e| {
                if matches!(e, BattleError::Unavailable(_)) {
                    obs::metrics().errors.add(1, &[obs::kv("op", kind)]);
                }
            })?;
        obs::metrics().commands.add(1, &[obs::kv("kind", kind)]);
        Ok(accepted)
    }
}

type Worlds = Pin<Box<dyn Stream<Item = Result<World, Status>> + Send>>;

/// How long a stream looks for the new owner of its battle before it gives up.
/// Longer than it takes to notice that a server died.
const FOLLOW_FOR: Duration = Duration::from_secs(15);
const FOLLOW_RETRY: Duration = Duration::from_millis(200);

impl BattleServiceImpl {
    /// The battle's worlds, from this server's own actor. Ends when the battle
    /// leaves this server.
    async fn watch_here(&self, battle_id: u64) -> Result<Worlds, Status> {
        let view = self.battles.view(battle_id).await?;
        // A slow client skips to the newest world instead of falling behind.
        let worlds = WatchStream::new(view.state.clone()).map(move |state| {
            let _keep_in_memory = &view;
            Ok(wire_world(&state))
        });
        Ok(Box::pin(worlds))
    }

    /// The battle's worlds, from whichever server owns it now.
    async fn watch(&self, battle_id: u64, headers: &MetadataMap) -> Result<Worlds, Status> {
        let Some(peer) = self.cluster.owner(battle_id)? else {
            return self.watch_here(battle_id).await;
        };
        let request = cluster::forward_stream(headers, SubscribeRequest { battle_id });
        let answer = tokio::time::timeout(cluster::PEER_TIMEOUT, peer.battle().subscribe(request))
            .await
            .map_err(|_| Status::unavailable("the battle's server did not answer"))?;
        Ok(Box::pin(cluster::answer(answer)?.into_inner()))
    }

    /// Send `worlds` to the client. When they end because the battle moved or
    /// its server died, go on with the new owner's.
    async fn follow(
        self,
        battle_id: u64,
        headers: MetadataMap,
        mut worlds: Worlds,
        client: mpsc::Sender<Result<World, Status>>,
    ) {
        let mut stopped = std::pin::pin!(self.cluster.stopped());
        loop {
            loop {
                let next = tokio::select! {
                    next = worlds.next() => next,
                    () = client.closed() => return,
                    () = &mut stopped => {
                        let e = Status::unavailable("this server is stopping, connect again");
                        let _ = client.send(Err(e)).await;
                        return;
                    }
                };
                let Some(Ok(world)) = next else { break };
                if client.send(Ok(world)).await.is_err() {
                    return;
                }
            }
            let give_up = tokio::time::Instant::now() + FOLLOW_FOR;
            worlds = loop {
                match self.watch(battle_id, &headers).await {
                    Ok(worlds) => break worlds,
                    Err(e)
                        if e.code() != Code::Unavailable
                            || tokio::time::Instant::now() > give_up =>
                    {
                        let _ = client.send(Err(e)).await;
                        return;
                    }
                    Err(_) if client.is_closed() => return,
                    Err(_) => tokio::time::sleep(FOLLOW_RETRY).await,
                }
            };
        }
    }
}

fn coord(c: &Coord) -> core::Coord {
    core::Coord::new(c.x, c.y)
}

#[async_trait]
impl BattleService for BattleServiceImpl {
    async fn get_state(
        &self,
        request: Request<GetStateRequest>,
    ) -> Result<Response<World>, Status> {
        let subject = auth::require_subject(&request)?;
        if let Some(peer) = self
            .cluster
            .peer_for(request.get_ref().battle_id, &request)?
        {
            return cluster::answer(peer.battle().get_state(cluster::forward(request)).await);
        }
        let view = self.battles.view(request.get_ref().battle_id).await?;
        let mut world = wire_world(&view.state.borrow());
        // #229: the HUD shows the caller's account progression during play.
        world.progress = match self.sheets.load(&subject).await {
            Ok(sheet) => Some(progression_info(&sheet)),
            Err(e) => {
                tracing::warn!(error = %e, "progression left out of the snapshot");
                None
            }
        };
        Ok(Response::new(world))
    }

    async fn r#move(&self, request: Request<MoveRequest>) -> Result<Response<MoveResult>, Status> {
        let subject = auth::require_subject(&request)?;
        if let Some(peer) = self
            .cluster
            .peer_for(request.get_ref().battle_id, &request)?
        {
            return cluster::answer(peer.battle().r#move(cluster::forward(request)).await);
        }
        let req = request.into_inner();
        let command = Command::Move {
            actor: req.actor,
            path: req.path.iter().map(coord).collect(),
        };
        let accepted = self.play(req.battle_id, subject, command, "move").await?;
        Ok(Response::new(MoveResult { accepted }))
    }

    async fn cast_spellcard(
        &self,
        request: Request<CastRequest>,
    ) -> Result<Response<CastResult>, Status> {
        let subject = auth::require_subject(&request)?;
        if let Some(peer) = self
            .cluster
            .peer_for(request.get_ref().battle_id, &request)?
        {
            return cluster::answer(
                peer.battle()
                    .cast_spellcard(cluster::forward(request))
                    .await,
            );
        }
        let req = request.into_inner();
        let target = req
            .target
            .as_ref()
            .ok_or_else(|| Status::invalid_argument("target missing"))?;
        let command = Command::ApplySpellcard {
            caster: req.caster,
            card_index: req.card_index,
            target: coord(target),
        };
        let accepted = self
            .play(req.battle_id, subject, command, "apply_spellcard")
            .await?;
        Ok(Response::new(CastResult { accepted }))
    }

    async fn end_turn(
        &self,
        request: Request<EndTurnRequest>,
    ) -> Result<Response<EndTurnResult>, Status> {
        let subject = auth::require_subject(&request)?;
        if let Some(peer) = self
            .cluster
            .peer_for(request.get_ref().battle_id, &request)?
        {
            return cluster::answer(peer.battle().end_turn(cluster::forward(request)).await);
        }
        let battle_id = request.get_ref().battle_id;
        let accepted = self
            .play(battle_id, subject, Command::EndTurn, "end_turn")
            .await?;
        Ok(Response::new(EndTurnResult { accepted }))
    }

    type SubscribeStream = Worlds;

    async fn subscribe(
        &self,
        request: Request<SubscribeRequest>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        auth::require_subject(&request)?;
        let battle_id = request.get_ref().battle_id;
        if self.cluster.peer_for(battle_id, &request)?.is_none() {
            obs::metrics().watch_streams.add(1, &[]);
        }
        if request.metadata().contains_key(cluster::FORWARDED) {
            // The server that forwarded this follows the battle.
            return Ok(Response::new(self.watch_here(battle_id).await?));
        }
        let headers = request.metadata().clone();
        let first = self.watch(battle_id, &headers).await?;
        let (tx, rx) = mpsc::channel(1);
        let service = self.clone();
        tokio::spawn(async move { service.follow(battle_id, headers, first, tx).await });
        Ok(Response::new(Box::pin(ReceiverStream::new(rx))))
    }

    async fn reset(
        &self,
        request: Request<ResetRequest>,
    ) -> Result<Response<ResetResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        if let Some(peer) = self
            .cluster
            .peer_for(request.get_ref().battle_id, &request)?
        {
            return cluster::answer(peer.battle().reset(cluster::forward(request)).await);
        }
        let sheet = self.sheets.load(&subject).await.map_err(|e| {
            tracing::error!(error = %e, "loading the sheet failed");
            Status::unavailable("storage failed, try again")
        })?;
        self.battles
            .restart(request.get_ref().battle_id, subject, sheet.losses)
            .await?;
        Ok(Response::new(ResetResponse {}))
    }

    async fn begin(
        &self,
        request: Request<BeginRequest>,
    ) -> Result<Response<BeginResponse>, Status> {
        let subject = auth::require_subject(&request)?;
        let battle_id = request.get_ref().battle_id;
        if let Some(peer) = self.cluster.peer_for(battle_id, &request)? {
            return cluster::answer(peer.battle().begin(cluster::forward(request)).await);
        }
        self.battles.begin(battle_id, subject).await?;
        Ok(Response::new(BeginResponse {}))
    }
}

fn wire_world(state: &BattleState) -> World {
    let world = &state.world;
    let player = |entity| Some(state.seats.get(&entity)?.player.clone()?.into());
    World {
        tick: world.tick,
        active_entity: world.active_entity,
        entity_count: world.entities.len() as u32,
        width: world.width as u32,
        height: world.height as u32,
        entities: world
            .entities
            .values()
            .map(|e| wire_entity(e, player(e.id)))
            .collect(),
        winner: world.winner,
        progress: None,
        waiting: state.waiting,
        time_left_ms: state.time_left().map(|left| left.as_millis() as u32),
        // #208: lets a client detect that it was built for another server.
        server_version: env!("CARGO_PKG_VERSION").to_string(),
        declared: world
            .declared
            .iter()
            .map(|d| DeclaredCard {
                caster: d.caster,
                card: Some(wire_card(&d.card, 0)),
                cells: d.cells.iter().map(wire_coord).collect(),
                guard: d.guard.unwrap_or(0),
            })
            .collect(),
        glyphs: world
            .glyphs
            .iter()
            .map(|g| Glyph {
                cells: g.cells.iter().map(wire_coord).collect(),
                damage: g.damage,
                remaining: g.remaining,
                owner: g.owner,
            })
            .collect(),
    }
}

fn wire_entity(e: &core::Entity, player: Option<Player>) -> EntityState {
    EntityState {
        id: e.id,
        class: e.class,
        faction: e.faction,
        pos: Some(wire_coord(&e.pos)),
        hp: e.hp,
        max_hp: e.max_hp,
        ap: e.ap,
        mp: e.mp,
        alive: e.alive,
        spellcards: e
            .spellcard_set
            .iter()
            .zip(0..)
            .map(|(card, i)| wire_card(card, e.cooldowns.get(&i).copied().unwrap_or(0)))
            .collect(),
        frozen: e.is_frozen(),
        damage_dealt: e.damage_dealt,
        damage_taken: e.damage_taken,
        idle_ap_turns: e.idle_ap_turns,
        idle_ap_starved_turns: e.idle_ap_starved_turns,
        idle_ap_banked_turns: e.idle_ap_banked_turns,
        graze: e.graze,
        counter: e.counter.as_ref().map(|c| wire_card(&c.card, 0)),
        counter_in: e.counter_in().unwrap_or(0),
        player,
    }
}

fn wire_coord(c: &core::Coord) -> Coord {
    Coord { x: c.x, y: c.y }
}

fn wire_card(c: &Spellcard, resting: u32) -> SpellcardInfo {
    let (effect, power) = match c.effect {
        SpellEffect::Damage(n) => (0, n),
        SpellEffect::Freeze => (1, 0),
        SpellEffect::Drain(n) => (2, n),
        SpellEffect::Push(n) => (3, n),
        SpellEffect::Pull(n) => (4, n),
        SpellEffect::Glyph { damage, .. } => (5, damage),
    };
    let (aoe, aoe_radius) = match c.aoe {
        AoeShape::Single => (0, 0),
        AoeShape::Cross => (1, 0),
        AoeShape::Radius(n) => (2, n),
        AoeShape::Beam(n) => (3, n),
    };
    SpellcardInfo {
        ap_cost: c.ap_cost,
        range: c.range,
        effect,
        power,
        aoe,
        aoe_radius,
        name: c.name.to_string(),
        cooldown: c.cooldown,
        resting,
        declared: c.declared,
    }
}

/// The HUD's progress bar and the payoff it fills towards (#229, #233, #184).
fn progression_info(sheet: &CharacterSheet) -> ProgressionInfo {
    let current = xp_to_reach(sheet.level);
    let next = xp_to_reach(sheet.level + 1);
    let (next_unlock_level, label) = match sheet.level {
        0..=2 => (3, "2nd spellcard"),
        3..=4 => (5, "3rd spellcard"),
        5..=6 => (7, "+1 AP milestone"),
        7..=8 => (9, "+2 AP · +1 MP milestone"),
        _ => (0, ""),
    };
    ProgressionInfo {
        xp: sheet.xp.saturating_sub(current),
        level: sheet.level,
        xp_for_next: next - current,
        next_unlock_level,
        next_unlock_xp: match next_unlock_level {
            0 => 0,
            level => xp_to_reach(level).saturating_sub(sheet.xp),
        },
        next_unlock_label: label.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_unlock_is_always_ahead_of_the_level() {
        for level in 1..9 {
            let sheet = CharacterSheet {
                level,
                xp: xp_to_reach(level),
                ..Default::default()
            };
            let info = progression_info(&sheet);
            assert!(info.next_unlock_level > level);
            assert!(info.next_unlock_xp > 0);
        }
    }
}
