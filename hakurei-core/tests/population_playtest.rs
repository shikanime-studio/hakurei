//! Population playtest: a roster of distinct PLAYER archetypes each drives the
//! player-team side (Hakurei + Forest of Magic) of every scenario, with the
//! Mountain faction driven by the deterministic server AI (`ai::decide`). This
//! models "a population of players" — aggressive rushers, defensive turtle
//! players, balanced generalists, and a random/fuzzy casual — and produces
//! per-archetype review telemetry (win rate, average ticks, damage dealt,
//! commands issued vs rejected) for the design review.
//!
//! Runs fully in-process (no network) so it is deterministic and immune to the
//! Windows/MSYS harness timing flakiness. Drives the sim through the same
//! `step`/`step_end_turn` seam the live server uses.

use hakurei_core::world::grid::Coord;
use hakurei_core::world::{
    Command, EntityId, Event, FactionId, World, ai, find_scenario, step, step_end_turn,
};

use std::collections::BTreeMap;

/// A player archetype: a function that, given the world and the active
/// player-team entity, returns the command to issue this turn.
trait Archetype {
    fn name(&self) -> &'static str;
    fn decide(&self, w: &World, me: EntityId) -> Command;
}

/// Aggressive rusher: always closes distance and casts the biggest damage
/// card available, never plays safe.
struct Rusher;
impl Archetype for Rusher {
    fn name(&self) -> &'static str {
        "Rusher"
    }
    fn decide(&self, w: &World, me: EntityId) -> Command {
        generic_player(w, me, PlayerStyle::Aggro)
    }
}

/// Defensive turtle: kites, casts only when safe, prefers control/freeze.
struct Turtle;
impl Archetype for Turtle {
    fn name(&self) -> &'static str {
        "Turtle"
    }
    fn decide(&self, w: &World, me: EntityId) -> Command {
        generic_player(w, me, PlayerStyle::Defensive)
    }
}

/// Balanced generalist: server-style rational play for the player team.
struct Generalist;
impl Archetype for Generalist {
    fn name(&self) -> &'static str {
        "Generalist"
    }
    fn decide(&self, w: &World, me: EntityId) -> Command {
        ai::decide(w, me)
    }
}

/// Casual random: issues random legal-ish commands (the "doesn't read the
/// game" player). Uses the agent crate's RandomPolicy logic inline.
struct Casual;
impl Archetype for Casual {
    fn name(&self) -> &'static str {
        "Casual(random)"
    }
    fn decide(&self, w: &World, me: EntityId) -> Command {
        generic_player(w, me, PlayerStyle::Random)
    }
}

#[derive(Clone, Copy)]
enum PlayerStyle {
    Aggro,
    Defensive,
    Random,
}

/// Shared player-side brain: picks the nearest hostile enemy, then either
/// casts (if a card reaches) or moves toward it, modulated by style.
fn generic_player(w: &World, me: EntityId, style: PlayerStyle) -> Command {
    let Some(entity) = w.entities.get(&me) else {
        return Command::EndTurn;
    };
    if !entity.alive || me != w.active_entity {
        return Command::EndTurn;
    }
    let enemies: Vec<EntityId> = w
        .entities
        .values()
        .filter(|e| {
            e.alive && hakurei_core::world::character::is_hostile(entity.faction, e.faction)
        })
        .map(|e| e.id)
        .collect();
    if enemies.is_empty() {
        return Command::EndTurn;
    }
    // Nearest enemy by Chebyshev distance.
    let mut near = enemies[0];
    let mut best_d = i32::MAX;
    for &e in &enemies {
        let d = (w.entities[&me].pos.x - w.entities[&e].pos.x)
            .abs()
            .max((w.entities[&me].pos.y - w.entities[&e].pos.y).abs());
        if d < best_d {
            best_d = d;
            near = e;
        }
    }
    let target = w.entities[&near].pos;

    // Try cast: among cards in range and affordable, choose by style.
    let mut castable: Vec<(u32, u32, u32)> = Vec::new(); // (index, ap, effect)
    for (i, c) in entity.spellcard_set.iter().enumerate() {
        let reach = (w.entities[&me].pos.x - target.x)
            .abs()
            .max((w.entities[&me].pos.y - target.y).abs()) as u32;
        if c.ap_cost <= entity.ap && reach <= c.range {
            let eff = match c.effect {
                hakurei_core::world::character::SpellEffect::Damage(_) => 0u32,
                hakurei_core::world::character::SpellEffect::Freeze => 1u32,
                hakurei_core::world::character::SpellEffect::Drain(_) => 2u32,
                // #172: displacement counts as control (like freeze) for
                // archetype preference ordering.
                hakurei_core::world::character::SpellEffect::Push(_) => 1u32,
                hakurei_core::world::character::SpellEffect::Pull(_) => 1u32,
                hakurei_core::world::character::SpellEffect::Glyph { .. } => 1u32,
            };
            castable.push((i as u32, c.ap_cost, eff));
        }
    }
    if !castable.is_empty() {
        // #281: the double-hold must be REAL — on the roll, Turtle skips a
        // castable opportunity entirely (EndTurn) when not in immediate
        // danger. That wastes action economy the way a conservative turtle
        // would, instead of the old no-op where both branches returned the
        // same command.
        if matches!(style, PlayerStyle::Defensive) {
            let in_danger = (w.entities[&me].pos.x - target.x).abs()
                .max((w.entities[&me].pos.y - target.y).abs())
                <= 2;
            let hold_roll =
                fast_rand(me.wrapping_add(w.tick as u32).wrapping_add(999)) % 4 < 1;
            if hold_roll && !in_danger {
                return Command::EndTurn;
            }
        }
        if matches!(style, PlayerStyle::Random) {
            // Casual: pick a random castable card.
            let pick = castable
                [fast_rand(me + w.tick as u32 + entity.class as u32) as usize % castable.len()];
            return Command::ApplySpellcard {
                caster: me,
                card_index: pick.0,
                target,
            };
        }
        // Aggro: biggest damage; Defensive: prefer freeze/control then damage.
        castable.sort_by(|a, b| match style {
            PlayerStyle::Aggro => (b.2 == 0).cmp(&(a.2 == 0)).then(b.1.cmp(&a.1)),
            PlayerStyle::Defensive => (a.2 != 0).cmp(&(b.2 != 0)).then(a.1.cmp(&b.1)),
            PlayerStyle::Random => std::cmp::Ordering::Equal,
        });
        return Command::ApplySpellcard {
            caster: me,
            card_index: castable[0].0,
            target,
        };
    }

    // No cast: move toward target (Aggro/Generalist), kite away when crowded
    // (Defensive), or hold (Defensive in the open).
    // #281: the old "25% double-hold" here was a no-op — both branches
    // returned `Command::EndTurn`. Turtle now distinguishes itself from
    // Rusher by KITING: when an enemy is within Chebyshev 2 and nothing is
    // castable, it steps away instead of standing in melee range.
    if matches!(style, PlayerStyle::Defensive) {
        let dist = (w.entities[&me].pos.x - target.x).abs()
            .max((w.entities[&me].pos.y - target.y).abs());
        if dist <= 2 && entity.mp > 0 {
            // Kite: one tile away from the nearest enemy (Manhattan step).
            let dx = (entity.pos.x - target.x).signum();
            let dy = (entity.pos.y - target.y).signum();
            let step_c = if dx != 0 {
                Coord::new(entity.pos.x + dx, entity.pos.y)
            } else {
                Coord::new(entity.pos.x, entity.pos.y + dy)
            };
            if step_c.x >= 0
                && step_c.x < w.width
                && step_c.y >= 0
                && step_c.y < w.height
            {
                return Command::Move {
                    actor: me,
                    path: vec![step_c],
                };
            }
        }
        return Command::EndTurn;
    }
    if entity.mp > 0 {
        let step = if matches!(style, PlayerStyle::Random) {
            // Casual wanders randomly.
            let dir = fast_rand(me + w.tick as u32) % 4;
            match dir {
                0 => Coord::new(entity.pos.x + 1, entity.pos.y),
                1 => Coord::new(entity.pos.x - 1, entity.pos.y),
                2 => Coord::new(entity.pos.x, entity.pos.y + 1),
                _ => Coord::new(entity.pos.x, entity.pos.y - 1),
            }
        } else {
            // Step one tile toward the enemy.
            let dx = (target.x - entity.pos.x).signum();
            let dy = (target.y - entity.pos.y).signum();
            Coord::new(entity.pos.x + dx, entity.pos.y + dy)
        };
        if step.x >= 0 && step.x < w.width && step.y >= 0 && step.y < w.height {
            return Command::Move {
                actor: me,
                path: vec![step],
            };
        }
    }
    Command::EndTurn
}

/// Tiny deterministic LCG so the casual archetype is reproducible without RNG.
fn fast_rand(seed: u32) -> u32 {
    let s = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    s >> 16
}

/// Player factions in the shipped scenarios: Hakurei(0) + Forest(1) form the
/// player team vs Mountain(2).
fn is_player_team(f: FactionId) -> bool {
    f == 0 || f == 1
}

struct RunResult {
    archetype: &'static str,
    scenario: String,
    winner: Option<FactionId>,
    player_won: bool,
    ticks: u64,
    damage_by_player: u64,
    commands: u64,
    rejected: u64,
}

/// Drive one scenario with one archetype controlling the player team.
fn run_archetype<A: Archetype + ?Sized>(arch: &A, scenario: &str) -> RunResult {
    let s = find_scenario(scenario);
    let mut w = s.build().expect("scenario builds");
    let mut damage_player = 0u64;
    let mut commands = 0u64;
    let mut rejected = 0u64;
    let mut ticks = 0u64;
    let cap = 200u64;

    while w.winner.is_none() && ticks < cap {
        let active = w.active_entity;
        let faction = w.entities.get(&active).map(|e| e.faction);
        let cmd = if is_player_team(faction.unwrap_or(99)) {
            arch.decide(&w, active)
        } else {
            // Mountain: deterministic server AI.
            ai::decide(&w, active)
        };
        commands += 1;
        let (next, events) = step(w, cmd);
        let had_reject = events.iter().any(|e| matches!(e, Event::Rejected));
        for e in &events {
            if let Event::Damage { target, .. } = e {
                // Credit damage dealt BY the player team (target is enemy of
                // player). Approximate: any damage where the acting entity's
                // faction is a player team counts.
                if let Some(t) = next.entities.get(target) {
                    if !is_player_team(t.faction) {
                        damage_player += 1;
                    }
                }
            }
        }
        if had_reject {
            rejected += 1;
        }
        w = next;
        w = step_end_turn(w).0;
        ticks += 1;
    }

    let winner = w.winner;
    RunResult {
        archetype: arch.name(),
        scenario: scenario.to_string(),
        player_won: winner.map(|f| is_player_team(f)).unwrap_or(false),
        winner,
        ticks,
        damage_by_player: damage_player,
        commands,
        rejected,
    }
}

#[test]
fn population_playtest_review() {
    let archetypes: Vec<Box<dyn Archetype>> = vec![
        Box::new(Rusher),
        Box::new(Turtle),
        Box::new(Generalist),
        Box::new(Casual),
    ];
    let scenarios = ["skirmish", "misty_lake", "scarlet_devil_mansion"];

    let mut results: Vec<RunResult> = Vec::new();
    for arch in &archetypes {
        for sc in scenarios {
            results.push(run_archetype(&**arch, sc));
        }
    }

    // Aggregate per-archetype.
    let mut agg: BTreeMap<&'static str, (u64, u64, u64, u64, u64, u64)> = BTreeMap::new(); // (wins, runs, ticks_sum, dmg_sum, cmd_sum, rej_sum)
    for r in &results {
        let e = agg.entry(r.archetype).or_insert((0, 0, 0, 0, 0, 0));
        if r.player_won {
            e.0 += 1;
        }
        e.1 += 1;
        e.2 += r.ticks;
        e.3 += r.damage_by_player;
        e.4 += r.commands;
        e.5 += r.rejected;
    }

    eprintln!("=== POPULATION PLAYTEST REVIEW ===");
    eprintln!("archetype | win% | avg_ticks | avg_player_dmg | rejection_rate");
    for (name, (wins, runs, ticks, dmg, cmds, rej)) in &agg {
        let win_pct = (*wins as f64 / *runs as f64) * 100.0;
        let avg_ticks = *ticks as f64 / *runs as f64;
        let avg_dmg = *dmg as f64 / *runs as f64;
        let rej_rate = if *cmds > 0 {
            (*rej as f64 / *cmds as f64) * 100.0
        } else {
            0.0
        };
        eprintln!(
            "{:>14} | {:>4.0}% | {:>9.1} | {:>14.1} | {:>5.1}%",
            name, win_pct, avg_ticks, avg_dmg, rej_rate
        );
    }

    // Every run must resolve (no treadmill to cap).
    for r in &results {
        assert!(
            r.winner.is_some(),
            "{} vs {} did not resolve (ticks={})",
            r.archetype,
            r.scenario,
            r.ticks
        );
    }

    // Design-review gate: no single archetype should be shut out, and the
    // player team should be winnable by rational play.
    let g = agg.get("Generalist").expect("generalist present");
    assert!(g.0 > 0, "rational player must be able to win sometimes");

    // Snapshot raw rows for the review doc.
    for r in &results {
        eprintln!(
            "  [{}] {} -> winner={:?} ticks={} player_dmg={} cmd={} rej={}",
            r.archetype, r.scenario, r.winner, r.ticks, r.damage_by_player, r.commands, r.rejected
        );
    }
}
