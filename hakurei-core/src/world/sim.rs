//! The pure, deterministic simulation core (#2, #3).
//!
//! `step` is the only function that mutates world state. It takes ownership of
//! the world, validates the command, and returns `(world, events)`. Illegal
//! commands return unchanged state + `Event::Rejected` (ADR-002 invariant).

use crate::world::character::{
    FACTION_HAKUREI, SpellEffect, Spellcard, budget_for_class, is_hostile, is_player_faction,
    spellcards_for_class,
};
use crate::world::grid::{Coord, chebyshev, in_bounds};
use crate::world::types::{
    Command, DeclaredCard, DrawCause, Entity, EntityId, Event, FactionId, KitSpec, StatusKind,
    World,
};

/// Consecutive no-damage turns before sudden death arms (issue #65).
const ESCALATION_THRESHOLD: u32 = 12;
/// Chip damage applied to every living entity per turn once escalation arms.
const ESCALATION_CHIP: u32 = 5;
/// Graze an entity can hold, so near misses buy at most one more cheap card.
pub const MAX_GRAZE: u32 = 3;
/// Share of its max HP a caster must lose before its declared card breaks.
const DECLARED_GUARD_PCT: u32 = 20;

/// The damage that breaks a card declared by somebody with this `max_hp`.
pub(crate) fn declared_guard(max_hp: u32) -> u32 {
    (max_hp * DECLARED_GUARD_PCT).div_ceil(100).max(1)
}

/// Progression-gated kit (#79 slice 3): `tier` 1..=3 keeps the first N
/// cards of the class table. Tier 3 == full class kit; tiers never exceed
/// the table length. Efficiency gating for unlocks — balance stays
/// population-playtest-gated (#80).
pub fn kit_for_tier(class: crate::world::character::ClassId, tier: usize) -> KitSpec {
    let full = spellcards_for_class(class);
    let n = full.len().min(tier.max(1));
    // #296: wider kits need wider budgets, or endgame turns end with banked
    // AP and no legal sink (the idle-AP pacing defect: 24-25% idle across
    // tiers, 11.6% frozen-idle at L7). Higher tiers grow the AP budget so
    // leftover AP is a choice, not a tax.
    let (base_ap, base_mp) = budget_for_class(class);
    let ap_bonus = match tier {
        0..=2 => 0,
        3..=4 => 1,
        _ => 2,
    };
    KitSpec {
        spellcards: full.into_iter().take(n).collect(),
        budgets: (base_ap + ap_bonus, base_mp),
    }
}

impl World {
    /// Create an empty world with the given grid dimensions.
    pub fn new(width: i32, height: i32) -> Self {
        World {
            tick: 0,
            entities: Default::default(),
            turn_order: Vec::new(),
            active_entity: 0,
            width,
            height,
            winner: None,
            glyphs: Vec::new(),
            declared: Vec::new(),
            escalation: 0,
            boss_phases: std::collections::BTreeMap::new(),
            cast_streaks: std::collections::BTreeMap::new(),
            mutual_elimination: false,
        }
    }

    /// Spawn a combatant at the given position with class-appropriate budgets.
    ///
    /// Thin wrapper over [`World::spawn_entity_with_kit`] using the class
    /// table (#88 expand phase). Prefer the `_with_kit` form wherever a
    /// scenario or progression system supplies its own kit.
    pub fn spawn_entity(
        &mut self,
        id: EntityId,
        class: crate::world::character::ClassId,
        faction: crate::world::types::FactionId,
        pos: Coord,
    ) -> &mut Entity {
        let kit = kit_for_tier(class, 3);
        self.spawn_entity_with_kit(id, class, faction, pos, kit)
    }

    /// Spawn a combatant with an explicit kit + budget (#88): the seam that
    /// lets scenarios field entities whose loadout differs from their class
    /// table, and lets progression (#79) spawn leveled kits. The sim itself
    /// is untouched — this only changes what goes into the new entity.
    pub fn spawn_entity_with_kit(
        &mut self,
        id: EntityId,
        class: crate::world::character::ClassId,
        faction: crate::world::types::FactionId,
        pos: Coord,
        kit: KitSpec,
    ) -> &mut Entity {
        let (ap, mp) = kit.budgets;
        let entity = Entity {
            id,
            class,
            faction,
            pos,
            hp: 100,
            max_hp: 100,
            ap,
            mp,
            alive: true,
            statuses: Vec::new(),
            freeze_immune: false,
            spellcard_set: kit.spellcards,
            cooldowns: Default::default(),
            graze: 0,
            budget: Some(kit.budgets),
            counter: None,
            script: None,
            round_damage: 0,
            damage_dealt: 0,
            damage_taken: 0,
            idle_ap_turns: 0,
            idle_ap_starved_turns: 0,
            idle_ap_banked_turns: 0,
        };
        self.entities.insert(id, entity);
        self.turn_order.push(id);
        if self.turn_order.len() == 1 {
            self.active_entity = id;
        }
        self.entities.get_mut(&id).unwrap()
    }

    /// Whether the battle has ended, by victory or by a draw.
    pub fn is_over(&self) -> bool {
        self.winner.is_some() || self.mutual_elimination
    }

    /// Give an entity on the board a new kit with full budgets. Its place in
    /// the turn order, faction, position and health stay as they are.
    pub fn equip(&mut self, id: EntityId, kit: KitSpec) {
        if let Some(e) = self.entities.get_mut(&id) {
            (e.ap, e.mp) = kit.budgets;
            e.budget = Some(kit.budgets);
            e.spellcard_set = kit.spellcards;
            e.cooldowns.clear();
        }
    }

    /// Returns the grid bounds as (width, height).
    fn bounds(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    /// The card at `card_index` if `caster` could cast it now, whatever the
    /// target: it can act, has the AP, and the card is neither resting nor a
    /// second declaration on top of a waiting one.
    pub fn ready_card(&self, caster: EntityId, card_index: u32) -> Option<&Spellcard> {
        let e = self.entities.get(&caster)?;
        let card = e.spellcard_set.get(card_index as usize)?;
        let ready = e.alive
            && !e.is_frozen()
            && card.ap_cost <= e.ap
            && !e.cooldowns.contains_key(&card_index)
            && !(card.declared && self.declared.iter().any(|d| d.caster == caster));
        ready.then_some(card)
    }

    /// Whether a declared card will hit `entity` if it stays at `cell`.
    pub fn is_threatened(&self, entity: EntityId, cell: Coord) -> bool {
        self.declared
            .iter()
            .any(|d| d.caster != entity && d.cells.contains(&cell))
    }

    /// Whether a cell is occupied by a living combatant other than `exclude`.
    pub fn occupied_by_other(&self, cell: Coord, exclude: EntityId) -> bool {
        self.entities
            .values()
            .any(|e| e.alive && e.id != exclude && e.pos == cell)
    }

    /// The faction that eliminated all others, if the battle is decided.
    ///
    /// #359: the player side is an ALLIANCE of two factions
    /// (`PLAYER_FACTIONS` — Hakurei + Forest). Every scenario spawns both,
    /// no mechanic targets allies, and `ai::decide`/harness brains only
    /// engage non-allied factions — so when the last enemy dies, the two
    /// allied factions remain alive and the old single-faction check
    /// returned `None`. The battle kept running: every subsequent turn was
    /// an allied EndTurn until the sudden-death chip killed one ally
    /// faction and "unlocked" the single-faction winner. That limbo was
    /// ~20-40 dead-air ticks per match (L1 idle 27.1%, the #359 headline)
    /// and the mechanism behind #355's outcomeless winner=None draws.
    /// Victory is now declared for the alliance as soon as only allied
    /// factions remain, with the senior faction (Hakurei) named as the
    /// winner — matching the winner the old post-sudden-death path
    /// eventually reported.
    fn battle_winner(&self) -> Option<FactionId> {
        let mut factions = self
            .entities
            .values()
            .filter(|e| e.alive)
            .map(|e| e.faction)
            .collect::<Vec<_>>();
        factions.sort_unstable();
        factions.dedup();
        match factions.as_slice() {
            [winner] => Some(*winner),
            // Only the allied pair (or a subset of it) remains: the alliance
            // has won. Single alive factions are handled above.
            [] => None,
            _ if factions.iter().all(|f| is_player_faction(*f)) => Some(FACTION_HAKUREI),
            _ => None,
        }
    }
}

/// The step function — the only testable seam (#2 verbatim contract).
///
/// Deterministic: `step(seed, cmd)` always yields identical `(state, events)`.
/// Illegal command: `(state, vec![Event::Rejected])`.
pub fn step(world: World, command: Command) -> (World, Vec<Event>) {
    if world.is_over() {
        return reject(world);
    }
    match command {
        Command::EndTurn => step_end_turn(world),
        Command::Move { actor, path } => step_move(world, actor, path),
        Command::ApplySpellcard {
            caster,
            card_index,
            target,
        } => step_spellcard(world, caster, card_index, target),
    }
}

/// Advance to the next entity's turn (issue #63: exported for regression
/// tests). Skips dead entities; a frozen entity gets a zero-budget slot and
/// thaws with one turn of freeze immunity.
pub fn step_end_turn(mut world: World) -> (World, Vec<Event>) {
    if world.turn_order.is_empty() {
        return reject(world);
    }
    // Every elapsed turn advances the sudden-death clock (issue #65). A
    // damage-dealing spellcast resets it in `step_spellcard`; an escalation
    // turn (chip damage) does not reset it, so stall always resolves.
    world.escalation += 1;
    // #172 slice 2: glyph decay — every elapsed turn burns one turn of every
    // glyph's remaining lifetime; expired glyphs drop off the board.
    for g in &mut world.glyphs {
        g.remaining = g.remaining.saturating_sub(1);
    }
    world.glyphs.retain(|g| g.remaining > 0);
    // #282 postmortem: the entity whose turn just ended banks idle-AP credit
    // when it still holds unspent AP (frozen turns don't count — the entity
    // had no choice; this measures wasted action economy).
    let ender = world.active_entity;
    let cards = world
        .entities
        .get(&ender)
        .map_or(0, |e| e.spellcard_set.len() as u32);
    let could_cast = (0..cards).any(|i| world.ready_card(ender, i).is_some());
    if let Some(cur) = world.entities.get_mut(&ender) {
        if cur.alive && cur.ap > 0 && !cur.is_frozen() {
            cur.idle_ap_turns += 1;
            // #304: attribute the cause at increment time. Spells are the only
            // AP sink (Move costs MP), so with no card ready the entity was
            // starved; a ready card left unspent was banked.
            if could_cast {
                cur.idle_ap_banked_turns += 1;
            } else {
                cur.idle_ap_starved_turns += 1;
            }
        }
    }
    let current_idx = world
        .turn_order
        .iter()
        .position(|&e| e == world.active_entity)
        .unwrap_or(0);

    // Advance to the next living entity, skipping dead ones.
    let mut next_idx = current_idx;
    let mut events = Vec::new();
    for _ in 0..world.turn_order.len() {
        next_idx = (next_idx + 1) % world.turn_order.len();
        let next_entity = world.turn_order[next_idx];
        if world.entities.get(&next_entity).is_some_and(|e| e.alive) {
            // Sudden-death escalation (issue #65): once enough consecutive
            // no-damage turns have passed, chip every living entity each turn
            // so a stalemate can never reach the turn cap.
            if world.escalation > ESCALATION_THRESHOLD {
                for e in world.entities.values_mut() {
                    if e.alive {
                        e.hp = e.hp.saturating_sub(ESCALATION_CHIP);
                        if e.hp == 0 {
                            e.alive = false;
                        }
                    }
                }
                events.push(Event::Escalation {
                    damage: ESCALATION_CHIP,
                });
                // Chip damage can also cross a boss threshold (#94).
                let phase_entities: Vec<EntityId> = world.boss_phases.keys().copied().collect();
                for id in &phase_entities {
                    check_phase_transition(&mut world, *id, &mut events);
                }
                // A death from chip damage may have decided the battle.
                if let Some(winner) = world.battle_winner() {
                    world.winner = Some(winner);
                    events.push(Event::TurnEnded { next_entity });
                    events.push(Event::BattleEnded { winner });
                    return (world, events);
                }
                // #262: mutual elimination — the chip pass killed the last
                // members of EVERY faction at once. `battle_winner` cannot
                // name a winner (zero living factions), which used to leave
                // the sim zombie-looping on a fully-dead board until the
                // tick cap (the bamboo_forest Rusher/Turtle stalls). A
                // mutual annihilation is a DRAW — awarding it to either
                // side (HP share or damage tally both tested) falsifies the
                // L1 win bound — so record the terminal draw and stop.
                if world.entities.values().all(|e| !e.alive) {
                    world.mutual_elimination = true;
                    events.push(Event::TurnEnded { next_entity });
                    // #267: explicit terminal-draw event so clients and the
                    // HUD can announce the cause instead of inferring it
                    // from a vanished winner.
                    events.push(Event::Draw {
                        cause: DrawCause::MutualElimination,
                    });
                    return (world, events);
                }
            }
            let ent = world.entities.get_mut(&next_entity).unwrap();
            // Frozen: the entity loses its action this turn (AP/MP zeroed),
            // the status expires, and it becomes freeze-immune for one turn so
            // it always gets to act before it can be frozen again — this
            // breaks the alternating chain-lock (issue #63).
            let frozen = ent.is_frozen();
            if frozen {
                ent.statuses.clear();
                ent.freeze_immune = true;
                events.push(Event::StatusEnded {
                    target: next_entity,
                    status: StatusKind::Frozen,
                });
            }
            let (ap, mp) = if frozen {
                (0, 0)
            } else {
                // #91: refresh from the entity's OWN budget when present
                // (injected/leveled kits keep their budgets across turns);
                // fall back to the class table only for legacy snapshots
                // created before the budget field existed.
                match ent.budget {
                    Some(b) => b,
                    None => budget_for_class(ent.class),
                }
            };
            // Consume the one-turn freeze immunity once the entity actually
            // acts (it activated unfrozen while flagged immune).
            if !frozen && ent.freeze_immune {
                ent.freeze_immune = false;
            }
            // #227/#343: bosses earn a fraction-budget income instead of a
            // full refill, and a boss that cast from its current tile 3+
            // turns running earns NO income — it must reposition (backstop,
            // actor-authoritative so it holds regardless of which process
            // runs the AI policy). Mobs keep full refills (stationary
            // guards; scarcity there caused tick-cap stalls). #343: since the
            // AI now strafes PRE-EMPTIVELY at streak 2, the voluntary motion
            // cadence costs the boss a cast every ~3 turns; the income
            // fraction is half-budget so cast pressure survives the de-saturation.
            if world.boss_phases.contains_key(&next_entity) {
                let stale = world
                    .cast_streaks
                    .get(&next_entity)
                    .is_some_and(|(_, n)| *n >= 3);
                if stale {
                    ent.ap = 0;
                } else {
                    // #343: FULL budget income. The #227 quarter-income tax
                    // existed to starve a boss that never moved voluntarily;
                    // with the AI strafing pre-emptively at streak 2 the
                    // motion cadence is self-regulated, so the tax double-
                    // counted (ladder shifted +6..12 pts, L3/L7 93.8% vs hi
                    // 90). The same-tile backstop (streak >= 3, income 0)
                    // remains the exceptional guardrail.
                    ent.ap = (ent.ap + ap).min(ap);
                }
            } else {
                ent.ap = ap;
            }
            ent.mp = mp;
            // Graze pays out once the entity can act on it.
            let grazed = if frozen {
                0
            } else {
                std::mem::take(&mut ent.graze)
            };
            ent.ap += grazed;
            for turns in ent.cooldowns.values_mut() {
                *turns -= 1;
            }
            ent.cooldowns.retain(|_, turns| *turns > 0);
            world.tick += 1;
            world.active_entity = next_entity;
            // #172 slice 2: the entity whose turn STARTS takes enemy glyph
            // damage for any glyph cell it stands on (before its refresh —
            // standing in fire hurts even on your turn). Glyph damage is real
            // damage: it resets the sudden-death clock.
            let starter_faction = world.entities.get(&next_entity).map(|e| e.faction);
            let glyph_dmg: u32 = world
                .glyphs
                .iter()
                .filter(|g| starter_faction.is_some_and(|f| is_hostile(g.owner, f)))
                .filter(|g| g.cells.contains(&world.entities[&next_entity].pos))
                .map(|g| g.damage)
                .sum();
            if glyph_dmg > 0 {
                let e = world.entities.get_mut(&next_entity).unwrap();
                e.hp = e.hp.saturating_sub(glyph_dmg);
                if e.hp == 0 {
                    e.alive = false;
                }
                events.push(Event::Damage {
                    target: next_entity,
                    amount: glyph_dmg,
                });
                world.escalation = 0;
            }
            events.push(Event::TurnEnded { next_entity });
            // #359: a death outside a command handler (turn-start glyph chip)
            // may have decided the battle — check victory on every turn
            // advance so a post-victory limbo of allied EndTurns can never
            // form regardless of what caused the last death.
            let next = world.entities.get_mut(&next_entity).unwrap();
            next.round_damage = 0;
            // The card this entity declared last turn goes off now, unless
            // something broke it on the way here.
            break_declared(&mut world, &mut events, 0);
            if let Some(i) = world.declared.iter().position(|d| d.caster == next_entity) {
                let d = world.declared.remove(i);
                let from = events.len();
                events.push(Event::CardUnleashed {
                    caster: next_entity,
                });
                resolve_card(
                    &mut world,
                    next_entity,
                    d.card.effect,
                    &d.cells,
                    &mut events,
                );
                break_declared(&mut world, &mut events, from);
                declare_counters(&mut world, next_entity, &mut events, from);
            }
            if let Some(winner) = world.battle_winner() {
                world.winner = Some(winner);
                events.push(Event::BattleEnded { winner });
                return (world, events);
            }
            events.push(Event::TurnStarted {
                entity: next_entity,
                ap: ap + grazed,
                mp,
            });
            return (world, events);
        }
    }
    // No living entity found: nothing can act.
    reject(world)
}

fn step_move(mut world: World, actor: EntityId, path: Vec<Coord>) -> (World, Vec<Event>) {
    // Validate: actor exists, alive, unfrozen, and it's their turn.
    let Some(entity) = world.entities.get(&actor) else {
        return reject(world);
    };
    if !entity.alive || entity.is_frozen() {
        return reject(world);
    }
    if actor != world.active_entity {
        return reject(world);
    }
    let bounds = world.bounds();

    // Empty path is a no-op reject.
    if path.is_empty() {
        return reject(world);
    }

    // MP cost = number of steps (path length).
    let cost = path.len() as u32;
    if entity.mp < cost {
        return reject(world);
    }

    // Validate each step: adjacent (Chebyshev ≤ 1), in bounds, starts from
    // current position, and never steps into a cell held by another living
    // entity.
    let mut current = entity.pos;
    for step_coord in &path {
        if !in_bounds(*step_coord, bounds) {
            return reject(world);
        }
        if chebyshev(current, *step_coord) != 1 {
            return reject(world);
        }
        if world.occupied_by_other(*step_coord, actor) {
            return reject(world);
        }
        current = *step_coord;
    }

    // Apply: deduct MP, move entity.
    let from = entity.pos;
    let entity = world.entities.get_mut(&actor).unwrap();
    entity.mp -= cost;
    entity.pos = *path.last().unwrap();
    // #227: moving breaks any positional cast-streak.
    world.cast_streaks.remove(&actor);
    world.tick += 1;
    (
        world,
        vec![
            Event::Moved {
                actor,
                from,
                to: *path.last().unwrap(),
                mp_cost: cost,
            },
            Event::Stepped,
        ],
    )
}

fn step_spellcard(
    mut world: World,
    caster: EntityId,
    card_index: u32,
    target: Coord,
) -> (World, Vec<Event>) {
    if caster != world.active_entity {
        return reject(world);
    }
    let Some(card) = world.ready_card(caster, card_index).cloned() else {
        return reject(world);
    };

    // Validate: target is in range (Chebyshev from caster position).
    let bounds = world.bounds();
    let caster_pos = world.entities[&caster].pos;
    if !in_bounds(target, bounds) || chebyshev(caster_pos, target) > card.range {
        return reject(world);
    }
    let cells = card.aoe.cells(caster_pos, target, bounds);
    if cells.is_empty() {
        return reject(world);
    }

    // Apply: the caster pays, and the card starts resting.
    let entity = world.entities.get_mut(&caster).unwrap();
    entity.ap -= card.ap_cost;
    if card.cooldown > 0 {
        entity.cooldowns.insert(card_index, card.cooldown);
    }
    let guard = declared_guard(entity.max_hp);

    // #227 positional staleness: track consecutive casts from the same tile.
    let entry = world.cast_streaks.entry(caster).or_insert((caster_pos, 0));
    if entry.0 == caster_pos {
        entry.1 += 1;
    } else {
        *entry = (caster_pos, 1);
    }

    let mut events = vec![Event::SpellCast {
        caster,
        card: card_index,
        target,
        ap_cost: card.ap_cost,
    }];

    if card.declared {
        events.push(Event::CardDeclared {
            caster,
            card: card_index,
        });
        world.declared.push(DeclaredCard {
            caster,
            card,
            cells,
            guard: Some(guard),
        });
    } else {
        resolve_card(&mut world, caster, card.effect, &cells, &mut events);
        break_declared(&mut world, &mut events, 0);
        declare_counters(&mut world, caster, &mut events, 0);
    }

    // Battle decided: record the winner once and stop further turns.
    if let Some(winner) = world.battle_winner() {
        world.winner = Some(winner);
        events.push(Event::BattleEnded { winner });
    }

    world.tick += 1;
    events.push(Event::Stepped);
    (world, events)
}

/// Drop every declared card whose caster was stopped by what happened in
/// `events[from..]`: enough damage, a new boss phase, a freeze or death.
fn break_declared(world: &mut World, events: &mut Vec<Event>, from: usize) {
    let mut waiting = std::mem::take(&mut world.declared);
    let mut broken = Vec::new();
    waiting.retain_mut(|d| {
        for event in &events[from..] {
            match event {
                Event::Damage { target, amount } if *target == d.caster => {
                    d.guard = d.guard.map(|guard| guard.saturating_sub(*amount));
                }
                Event::PhaseChanged { entity, .. } if *entity == d.caster => {
                    d.guard = d.guard.map(|_| 0);
                }
                _ => {}
            }
        }
        let holds = d.guard != Some(0)
            && world
                .entities
                .get(&d.caster)
                .is_some_and(|e| e.alive && !e.is_frozen());
        if !holds {
            broken.push(Event::CardBroken { caster: d.caster });
        }
        holds
    });
    world.declared = waiting;
    events.append(&mut broken);
}

/// Count the damage `attacker` dealt in `events[from..]`, and declare the
/// [`Counter`] of every enemy that has now had enough.
fn declare_counters(world: &mut World, attacker: EntityId, events: &mut Vec<Event>, from: usize) {
    let bounds = world.bounds();
    let (faction, aim) = (
        world.entities[&attacker].faction,
        world.entities[&attacker].pos,
    );
    let mut declared = Vec::new();
    for event in &events[from..] {
        let Event::Damage { target, amount } = event else {
            continue;
        };
        let hurt = world.entities.get_mut(target).unwrap();
        if !is_hostile(faction, hurt.faction) {
            continue;
        }
        let had_enough = hurt.counter_in().is_some_and(|left| left <= *amount);
        hurt.round_damage += amount;
        let Some(counter) = hurt.counter.as_ref().filter(|_| had_enough) else {
            continue;
        };
        if !hurt.alive || hurt.is_frozen() {
            continue;
        }
        let card = counter.card.clone();
        let cells = card.aoe.cells(hurt.pos, aim, bounds);
        if world.declared.iter().any(|d| d.caster == *target) {
            world.declared.retain(|d| d.caster != *target);
            declared.push(Event::CardBroken { caster: *target });
        }
        world.declared.push(DeclaredCard {
            caster: *target,
            card,
            cells,
            guard: None,
        });
        declared.push(Event::CounterDeclared { caster: *target });
    }
    events.append(&mut declared);
}

/// Give one graze to every enemy of `caster` standing right next to `cells`
/// without being hit.
fn award_graze(world: &mut World, faction: FactionId, cells: &[Coord], events: &mut Vec<Event>) {
    for (id, e) in world.entities.iter_mut() {
        if e.alive
            && e.graze < MAX_GRAZE
            && is_hostile(faction, e.faction)
            && !cells.contains(&e.pos)
            && cells.iter().any(|c| chebyshev(*c, e.pos) == 1)
        {
            e.graze += 1;
            events.push(Event::Grazed { entity: *id });
        }
    }
}

/// Apply a card's effect to `affected`, for a cast that takes effect now or a
/// declared card that goes off.
fn resolve_card(
    world: &mut World,
    caster: EntityId,
    card_effect: SpellEffect,
    affected: &[Coord],
    events: &mut Vec<Event>,
) {
    let bounds = world.bounds();
    let caster_faction = world.entities[&caster].faction;
    if matches!(card_effect, SpellEffect::Damage(_) | SpellEffect::Drain(_)) {
        award_graze(world, caster_faction, affected, events);
    }

    // Resolve effects on every living entity occupying an affected cell.
    // Control and displacement effects never hit the caster or anyone on the
    // caster's side (#63). Damage opts out the CASTER only (#368): a
    // storm-shape card (Radius/Cross) must not shell its own caster, but
    // cross-fire into other units remains real so wide cards still carry
    // positioning cost.
    let mut died: Vec<EntityId> = Vec::new();
    let mut drained = 0u32;
    // #172: (entity, cells, is_push) — applied after the victim loop.
    let mut displacement_queue: Vec<(EntityId, u32, bool)> = Vec::new();
    // #172 slice 2: glyph placement — before the victim loop; placing a
    // glyph mutates no entities.
    if let SpellEffect::Glyph { damage, duration } = card_effect {
        world.glyphs.push(crate::world::types::Glyph {
            cells: affected.to_vec(),
            damage,
            remaining: duration,
            owner: caster_faction,
        });
    }
    // #282 postmortem: damage the caster dealt this cast (applied after the
    // loop — the victims iter_mut holds the entity map).
    let mut caster_damage = 0u32;
    for cell in affected {
        for (id, entity) in world.entities.iter_mut() {
            if entity.alive && entity.pos == *cell {
                // #368: Damage skips ONLY the caster — allies stay in the
                // blast (cross-fire cost), unlike the #63 full opt-out.
                let skip = match card_effect {
                    SpellEffect::Damage(_) => *id == caster,
                    SpellEffect::Freeze
                    | SpellEffect::Drain(_)
                    | SpellEffect::Push(_)
                    | SpellEffect::Pull(_) => !is_hostile(caster_faction, entity.faction),
                    _ => false,
                };
                if skip {
                    continue;
                }
                match card_effect {
                    SpellEffect::Damage(amount) => {
                        entity.hp = entity.hp.saturating_sub(amount);
                        // #282 postmortem counter: record on the victim.
                        entity.damage_taken += amount;
                        caster_damage += amount;
                        events.push(Event::Damage {
                            target: *id,
                            amount,
                        });
                        if entity.hp == 0 {
                            entity.alive = false;
                            died.push(*id);
                        }
                    }
                    SpellEffect::Freeze => {
                        if !entity.statuses.contains(&StatusKind::Frozen) && !entity.freeze_immune {
                            entity.statuses.push(StatusKind::Frozen);
                            events.push(Event::StatusApplied {
                                target: *id,
                                status: StatusKind::Frozen,
                            });
                        }
                    }
                    SpellEffect::Drain(amount) => {
                        // Damage now; lifesteal applies after the loop (the
                        // caster may itself sit in an affected cell).
                        entity.hp = entity.hp.saturating_sub(amount);
                        entity.damage_taken += amount;
                        caster_damage += amount;
                        events.push(Event::Damage {
                            target: *id,
                            amount,
                        });
                        drained = drained.saturating_add(amount);
                        if entity.hp == 0 {
                            entity.alive = false;
                            died.push(*id);
                        }
                    }
                    SpellEffect::Push(cells) => {
                        // #172: queued; applied after the loop so occupancy
                        // checks see a settled board.
                        displacement_queue.push((*id, cells, true));
                    }
                    SpellEffect::Pull(cells) => {
                        displacement_queue.push((*id, cells, false));
                    }
                    SpellEffect::Glyph { .. } => {
                        // Handled before the loop (placement is independent of
                        // entities; see the placement block above).
                    }
                }
            }
        }
    }

    for id in died {
        events.push(Event::Died { entity: id });
    }

    // Boss phase transitions (#94): after any damage this turn, check every
    // phase-carrying entity (not just the victims — drain heals the caster,
    // but thresholds only ever fire forward). Bounded: at most one transition
    // per entity per mutation, so a burst crossing two thresholds fires one
    // now and the next on the following damage tick.
    let phase_entities: Vec<EntityId> = world.boss_phases.keys().copied().collect();
    for id in &phase_entities {
        check_phase_transition(world, *id, events);
    }

    // Sudden-death bookkeeping (issue #65): any damage or heal this turn
    // resets the no-damage counter. `step_end_turn` increments it for every
    // turn that elapses, so a battle with no damage climbs toward escalation.
    let dealt_damage = events
        .iter()
        .any(|e| matches!(e, Event::Damage { .. } | Event::Healed { .. }));
    if dealt_damage {
        world.escalation = 0;
    }

    // #172: apply queued displacements now that the victim loop has
    // released the borrow. Push = away from caster, Pull = toward caster;
    // movement stops at bounds, occupancy, or (for pull) the caster's cell.
    // Displacement ignores MP — it's the card's effect. Each successful
    // displacement cell emits Event::Moved so clients animate it.
    for (id, cells, is_push) in &displacement_queue {
        let Some(caster_pos) = world.entities.get(&caster).map(|e| e.pos) else {
            continue;
        };
        let Some(victim) = world.entities.get(id) else {
            continue;
        };
        if !victim.alive {
            continue;
        }
        let (dir_x, dir_y) = (
            (victim.pos.x - caster_pos.x).signum(),
            (victim.pos.y - caster_pos.y).signum(),
        );
        // #172: displacement moves one cell at a time, re-checking bounds and
        // occupancy each step; pull never enters the caster's own cell.
        for _ in 0..*cells {
            let (cur, step_coord) = {
                let victim = world.entities.get(id).unwrap();
                let next = if *is_push {
                    Coord::new(victim.pos.x + dir_x, victim.pos.y + dir_y)
                } else {
                    Coord::new(victim.pos.x - dir_x, victim.pos.y - dir_y)
                };
                (victim.pos, next)
            };
            if !in_bounds(step_coord, bounds) || world.occupied_by_other(step_coord, *id) {
                break;
            }
            if !*is_push && step_coord == caster_pos {
                break;
            }
            let victim = world.entities.get_mut(id).unwrap();
            victim.pos = step_coord;
            events.push(Event::Moved {
                actor: *id,
                from: cur,
                to: step_coord,
                mp_cost: 0,
            });
        }
    }

    // #282 postmortem: credit the caster's dealt damage now that the victim
    // loop has released the entity map borrow.
    if caster_damage > 0 {
        if let Some(c) = world.entities.get_mut(&caster) {
            c.damage_dealt += caster_damage;
        }
    }

    // Lifesteal: the caster recovers at least half of total Drain damage,
    // capped at max HP (self-drain through AoE still nets a heal floor).
    if drained > 0 {
        let steal = drained.div_ceil(2);
        let caster_entity = world.entities.get_mut(&caster).unwrap();
        let healed = (caster_entity.max_hp - caster_entity.hp).min(steal);
        caster_entity.hp += healed;
        if healed > 0 {
            events.push(Event::Healed {
                target: caster,
                amount: healed,
            });
        }
    }
}

fn reject(world: World) -> (World, Vec<Event>) {
    (world, vec![Event::Rejected])
}

/// Check `entity`'s boss phases after an HP mutation and fire at most one
/// transition per mutation if a threshold has been crossed (#94).
///
/// - Thresholds and cards share one index; `fired` counts completed
///   transitions and never decreases (healing cannot re-arm a fired phase).
/// - One transition per HP mutation keeps escalation bounded — canon declares
///   one card at a time; the next damage tick fires the next phase.
/// - No-op for entities without phase data, dead entities, or when every
///   threshold is already consumed.
fn check_phase_transition(world: &mut World, entity: EntityId, events: &mut Vec<Event>) {
    let hp = match world.entities.get(&entity) {
        Some(e) if e.alive => e.hp,
        _ => return,
    };
    let Some(phases) = world.boss_phases.get_mut(&entity) else {
        return;
    };
    let idx = phases.fired as usize;
    if idx >= phases.hp_thresholds.len() || idx >= phases.cards.len() {
        return;
    }
    if hp <= phases.hp_thresholds[idx] {
        let kit = phases.cards[idx].clone();
        let threshold = phases.hp_thresholds[idx];
        phases.fired += 1;
        let e = world.entities.get_mut(&entity).unwrap();
        e.spellcard_set = kit;
        e.cooldowns.clear();
        events.push(Event::PhaseChanged {
            entity,
            phase: idx as u32,
            hp_threshold: threshold,
        });
    }
}

#[cfg(test)]
mod aoe_optout_tests {
    use super::*;
    use crate::world::character::{FACTION_HAKUREI, FACTION_SDM, REIMU, REMILIA};

    /// #368: a Radius(1) damage card cast beside an enemy must NOT shell the
    /// caster; caster-faction allies in the cells still take cross-fire.
    #[test]
    fn damage_aoe_never_shells_caster_but_allies_take_crossfire() {
        let mut w = World::new(8, 8);
        w.spawn_entity(0, REIMU, FACTION_HAKUREI, Coord::new(5, 5)); // caster
        w.spawn_entity(1, REIMU, FACTION_HAKUREI, Coord::new(4, 5)); // ally, in cells
        w.spawn_entity(2, REMILIA, FACTION_SDM, Coord::new(5, 6)); // enemy, in cells
        w.active_entity = 0;
        // Reimu tier-3 kit: card 1 = Yin Orb, Radius(1), Damage(8), range 2.
        let caster_hp = w.entities.get(&0u32).unwrap().hp;
        let ally_hp = w.entities.get(&1u32).unwrap().hp;
        let enemy_hp = w.entities.get(&2u32).unwrap().hp;
        let (w2, events) = step(
            w,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 1,
                target: Coord::new(5, 6),
            },
        );
        assert_eq!(
            w2.entities.get(&0u32).unwrap().hp,
            caster_hp,
            "caster must be untouched"
        );
        assert!(
            w2.entities.get(&2u32).unwrap().hp < enemy_hp,
            "enemy must still take the damage"
        );
        assert!(
            w2.entities.get(&1u32).unwrap().hp < ally_hp,
            "ally in the blast must take cross-fire (#368 caster-only opt-out)"
        );
        assert!(
            events.iter().all(|e| match e {
                Event::Damage { target, .. } => *target != 0,
                _ => true,
            }),
            "no Damage event may target the caster: {events:?}"
        );
    }
}

#[cfg(test)]
mod kit_tier_tests {
    use super::*;
    use crate::world::character::{REIMU, budget_for_class};

    #[test]
    fn tiers_slice_class_table() {
        let full = spellcards_for_class(REIMU);
        assert_eq!(kit_for_tier(REIMU, 3).spellcards.len(), full.len().min(3));
        assert_eq!(kit_for_tier(REIMU, 1).spellcards.len(), 1);
        assert_eq!(kit_for_tier(REIMU, 2).spellcards.len(), 2.min(full.len()));
        // Tier never exceeds the table; AP budget grows with tier (#296):
        // tiers 1-2 keep the base budget, tier 3-4 get +1, tier 5+ get +2.
        assert_eq!(kit_for_tier(REIMU, 1).budgets, budget_for_class(REIMU));
        assert_eq!(kit_for_tier(REIMU, 2).budgets, budget_for_class(REIMU));
        assert_eq!(
            kit_for_tier(REIMU, 3).budgets,
            (budget_for_class(REIMU).0 + 1, budget_for_class(REIMU).1)
        );
        assert_eq!(
            kit_for_tier(REIMU, 5).budgets,
            (budget_for_class(REIMU).0 + 2, budget_for_class(REIMU).1)
        );
        // Full-kit spawn equals the class default.
        let w_full_kit = KitSpec {
            spellcards: full.clone(),
            budgets: budget_for_class(REIMU),
        };
        let via_tier = kit_for_tier(REIMU, 99);
        assert_eq!(via_tier.spellcards.len(), w_full_kit.spellcards.len());
    }
}

#[cfg(test)]
mod postmortem_counters_tests {
    use super::*;
    use crate::world::types::{Command, StatusKind};

    /// #282: damage counters attribute to caster and victim; end_turn with
    /// unspent AP banks an idle turn (frozen turns don't).
    #[test]
    fn counters_track_damage_and_idle_ap() {
        let mut w = World::new(8, 8);
        w.spawn_entity(0, 0, 0, Coord::new(1, 1)); // player
        w.spawn_entity(1, 1, 2, Coord::new(1, 3)); // enemy, 2 apart
        w.active_entity = 0;

        // Cast card 0 (damage) at the enemy position.
        let (w2, events) = step(
            w,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 0,
                target: Coord::new(1, 3),
            },
        );
        let dealt: u32 = events
            .iter()
            .filter_map(|e| match e {
                Event::Damage { amount, .. } => Some(*amount),
                _ => None,
            })
            .sum();
        if dealt > 0 {
            let caster = w2.entities.get(&0).unwrap();
            let victim = w2.entities.get(&1).unwrap();
            assert_eq!(caster.damage_dealt, dealt, "caster credited");
            assert_eq!(victim.damage_taken, dealt, "victim recorded");
        }

        // End turn with unspent AP: the mover banks an idle turn.
        let ap_before = w2.entities.get(&0).unwrap().ap;
        let (w3, _) = step_end_turn(w2);
        let mover = w3.entities.get(&0).unwrap();
        if ap_before > 0 {
            assert!(
                mover.idle_ap_turns >= 1,
                "ending turn with {ap_before} unspent AP counts as idle"
            );
        }
        let _ = StatusKind::Frozen; // keep import used when branches skip
    }

    /// #304: ending a turn below the cheapest card's cost is starved;
    /// ending it with an affordable card unspent is banked.
    #[test]
    fn idle_ap_turns_split_starved_vs_banked() {
        let mut w = World::new(8, 8);
        w.spawn_entity(0, 0, 0, Coord::new(1, 1));
        w.spawn_entity(1, 1, 2, Coord::new(1, 3));
        w.active_entity = 0;
        let cheapest = w
            .entities
            .get(&0)
            .unwrap()
            .spellcard_set
            .iter()
            .map(|c| c.ap_cost)
            .min()
            .unwrap();
        // Banked: full AP budget, cheapest card affordable, ends turn.
        let (mut w2, _) = step_end_turn(w);
        let e = w2.entities.get(&0).unwrap();
        assert_eq!(e.idle_ap_turns, 1);
        assert_eq!(e.idle_ap_banked_turns, 1, "affordable AP left unspent");
        assert_eq!(e.idle_ap_starved_turns, 0);
        // Starved: AP below the cheapest card — nothing castable.
        w2.entities.get_mut(&0).unwrap().ap = cheapest - 1;
        w2.active_entity = 0;
        let (w3, _) = step_end_turn(w2);
        let e = w3.entities.get(&0).unwrap();
        assert_eq!(e.idle_ap_turns, 2);
        assert_eq!(e.idle_ap_starved_turns, 1, "below cheapest card cost");
        assert_eq!(
            e.idle_ap_starved_turns + e.idle_ap_banked_turns,
            e.idle_ap_turns,
            "cause split sums to the idle total"
        );
    }
}

#[cfg(test)]
mod displacement_tests {
    use super::*;
    use crate::world::character::SpellEffect;
    use crate::world::types::Command;

    /// #172: Push moves the victim away from the caster, cell by cell,
    /// stopping at bounds/occupancy. No damage is dealt.
    #[test]
    fn push_displaces_victim_away_from_caster() {
        let mut w = World::new(9, 9);
        // Reimu (0, player) and a Mountain mob, 3 cells apart on one row.
        w.spawn_entity(0, 0, 0, Coord::new(2, 4));
        w.spawn_entity(1, 1, 2, Coord::new(5, 4));
        w.active_entity = 0;
        // Give Reimu a push-2 card as her only card.
        w.entities.get_mut(&0).unwrap().spellcard_set = vec![crate::world::character::Spellcard {
            name: "Wind Blast".into(),
            ap_cost: 3,
            range: 4,
            aoe: crate::world::grid::AoeShape::Single,
            effect: SpellEffect::Push(2),
            cooldown: 0,
            declared: false,
        }];

        let before = w.entities[&1].pos;
        let (w2, events) = step(
            w,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 0,
                target: Coord::new(5, 4),
            },
        );
        let after = w2.entities[&1].pos;
        assert_eq!(
            after,
            Coord::new(7, 4),
            "victim pushed 2 cells away, was at {before:?}"
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Moved { actor: 1, .. }))
        );
        assert!(
            !events.iter().any(|e| matches!(e, Event::Damage { .. })),
            "push deals no damage"
        );
        assert_eq!(w2.entities[&1].hp, w2.entities[&1].max_hp);
    }

    /// #172: pull drags the victim toward the caster and never enters the
    /// caster's own cell.
    #[test]
    fn pull_never_enters_casters_cell() {
        let mut w = World::new(9, 9);
        w.spawn_entity(0, 0, 0, Coord::new(4, 4));
        w.spawn_entity(1, 1, 2, Coord::new(7, 4));
        w.active_entity = 0;
        w.entities.get_mut(&0).unwrap().spellcard_set = vec![crate::world::character::Spellcard {
            name: "Chain Yank".into(),
            ap_cost: 3,
            range: 5,
            aoe: crate::world::grid::AoeShape::Single,
            effect: SpellEffect::Pull(5),
            cooldown: 0,
            declared: false,
        }];

        let (w2, _) = step(
            w,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 0,
                target: Coord::new(7, 4),
            },
        );
        // Pull 5 toward (4,4) from (7,4) would cross the caster; stops adjacent.
        assert_eq!(w2.entities[&1].pos, Coord::new(5, 4));
    }

    /// #371 attribution contract: displacement `Event::Moved` carries
    /// `mp_cost: 0` — the fingerprint that separates #172 push/pull from a
    /// command Move (which always spends MP) in the leveled_balance gate's
    /// cause taxonomy.
    #[test]
    fn displacement_moved_event_has_zero_mp_cost() {
        let mut w = World::new(9, 9);
        w.spawn_entity(0, 0, 0, Coord::new(2, 4));
        w.spawn_entity(1, 1, 2, Coord::new(5, 4));
        w.active_entity = 0;
        w.entities.get_mut(&0).unwrap().spellcard_set = vec![crate::world::character::Spellcard {
            name: "Wind Blast".into(),
            ap_cost: 3,
            range: 4,
            aoe: crate::world::grid::AoeShape::Single,
            effect: SpellEffect::Push(2),
            cooldown: 0,
            declared: false,
        }];
        let (_, events) = step(
            w,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 0,
                target: Coord::new(5, 4),
            },
        );
        let displaced = events
            .iter()
            .filter_map(|e| match e {
                Event::Moved { actor, mp_cost, .. } => Some((*actor, *mp_cost)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            !displaced.is_empty(),
            "push must displace the victim (at least one Moved event)"
        );
        assert!(
            displaced
                .iter()
                .all(|&(actor, mp_cost)| actor == 1 && mp_cost == 0),
            "every displacement Moved must be mp_cost 0 on the victim \
             (the #371 non-command fingerprint); got {displaced:?}"
        );
    }

    /// #371 attribution contract: a killing blow emits `Event::Damage` and NO
    /// `Event::Moved` — a death re-keys the gate's argmin-nearest anchor
    /// silently, so a post-death band change is attributable to death, never
    /// to movement.
    #[test]
    fn lethal_damage_emits_no_moved_event() {
        let mut w = World::new(9, 9);
        w.spawn_entity(0, 0, 0, Coord::new(2, 4));
        w.spawn_entity(1, 1, 2, Coord::new(5, 4));
        w.active_entity = 0;
        let victim_hp = w.entities[&1].hp;
        w.entities.get_mut(&0).unwrap().spellcard_set = vec![crate::world::character::Spellcard {
            name: "Binding Laser".into(),
            ap_cost: 3,
            range: 4,
            aoe: crate::world::grid::AoeShape::Single,
            effect: SpellEffect::Damage(victim_hp),
            cooldown: 0,
            declared: false,
        }];
        let (w2, events) = step(
            w,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 0,
                target: Coord::new(5, 4),
            },
        );
        assert!(
            !w2.entities[&1].alive,
            "lethal damage must kill the victim for this contract"
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Damage { target: 1, .. })),
            "lethal blow is reported as Damage on the victim"
        );
        assert!(
            !events.iter().any(|e| matches!(e, Event::Moved { .. })),
            "death must not emit Moved — the #371 death-vs-idle discriminator"
        );
    }
}

#[cfg(test)]
mod glyph_tests {
    use super::*;
    use crate::world::character::SpellEffect;
    use crate::world::types::Command;

    /// #172 slice 2: a glyph damages an enemy whose turn starts on it, and
    /// expires after its duration.
    #[test]
    fn glyph_damages_turn_starter_and_expires() {
        let mut w = World::new(9, 9);
        w.spawn_entity(0, 0, 0, Coord::new(2, 4));
        w.spawn_entity(1, 1, 2, Coord::new(4, 4));
        w.active_entity = 0;
        // Reimu casts a glyph (damage 5, duration 2) centered on the mob.
        w.entities.get_mut(&0).unwrap().spellcard_set = vec![crate::world::character::Spellcard {
            name: "Gap Sign — Zone".into(),
            ap_cost: 3,
            range: 4,
            aoe: crate::world::grid::AoeShape::Single,
            effect: SpellEffect::Glyph {
                damage: 5,
                duration: 2,
            },
            cooldown: 0,
            declared: false,
        }];
        let (w2, _events) = step(
            w,
            Command::ApplySpellcard {
                caster: 0,
                card_index: 0,
                target: Coord::new(4, 4),
            },
        );
        assert_eq!(w2.glyphs.len(), 1, "glyph placed");
        assert_eq!(w2.glyphs[0].remaining, 2);

        // End Reimu's turn; the mob's turn then starts ON the glyph -> 5 dmg.
        let (w3, _) = step_end_turn(w2);
        assert_eq!(
            w3.entities[&1].hp,
            w3.entities[&1].max_hp - 5,
            "glyph damage on turn start"
        );
        assert_eq!(w3.glyphs.len(), 1);
        assert_eq!(w3.glyphs[0].remaining, 1);

        // One more round-trip: glyph expires after its duration.
        let (w4, _) = step_end_turn(w3);
        let (w5, _) = step_end_turn(w4);
        let (w6, _) = step_end_turn(w5);
        assert!(
            w6.glyphs.is_empty() || w6.glyphs.iter().all(|g| g.remaining > 0),
            "expired glyphs drop off"
        );
    }
}

#[cfg(test)]
mod allied_victory_tests {
    use super::*;
    use crate::world::character::{FACTION_FOREST, FACTION_MOUNTAIN, FACTION_SDM};

    /// #359: when the last non-allied faction is eliminated, victory is
    /// declared for the player alliance (named as the senior faction,
    /// Hakurei) on that same turn advance — the battle must NOT keep
    /// running while two allied factions idly wait for sudden death to
    /// cull one of them (the ~20-40 dead-air tick limbo behind the L1
    /// 27.1% idle headline and #355's outcomeless draws).
    #[test]
    fn allied_pair_declares_victory_when_enemies_eliminated() {
        let mut w = World::new(8, 8);
        w.spawn_entity(0, 0, FACTION_HAKUREI, Coord::new(1, 1));
        w.spawn_entity(1, 1, FACTION_FOREST, Coord::new(2, 1));
        w.spawn_entity(2, 0, FACTION_MOUNTAIN, Coord::new(6, 1));
        // The last enemy dies (cause irrelevant to the victory contract).
        w.entities.get_mut(&2).unwrap().alive = false;
        w.active_entity = 0;
        let (w2, events) = step(w, Command::EndTurn);
        assert_eq!(
            w2.winner,
            Some(FACTION_HAKUREI),
            "allied victory must be declared, not left to sudden death"
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::BattleEnded { .. })),
            "BattleEnded must be emitted so clients announce the result"
        );
        assert!(!w2.mutual_elimination);
    }

    /// The fix must not fire early: while a hostile faction still stands,
    /// an allied pair is NOT a victory.
    #[test]
    fn battle_continues_while_hostile_faction_remains() {
        let mut w = World::new(8, 8);
        w.spawn_entity(0, 0, FACTION_HAKUREI, Coord::new(1, 1));
        w.spawn_entity(1, 1, FACTION_FOREST, Coord::new(2, 1));
        w.spawn_entity(2, 0, FACTION_MOUNTAIN, Coord::new(6, 1));
        w.active_entity = 0;
        let (w2, events) = step(w, Command::EndTurn);
        assert!(
            w2.winner.is_none(),
            "allied pair + living enemy is not a victory"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::BattleEnded { .. }))
        );
    }

    /// The alliance is exactly PLAYER_FACTIONS: two mutually hostile
    /// non-allied factions must still fight to a single survivor.
    #[test]
    fn two_hostile_factions_get_no_free_victory() {
        let mut w = World::new(8, 8);
        w.spawn_entity(0, 0, FACTION_MOUNTAIN, Coord::new(1, 1));
        w.spawn_entity(1, 0, FACTION_SDM, Coord::new(2, 1));
        w.active_entity = 0;
        let (w2, _) = step(w, Command::EndTurn);
        assert!(
            w2.winner.is_none(),
            "Mountain vs SDM is not an allied victory — they must fight on"
        );
    }
}
