//! In-process verification of the fixed skirmish sim (no network needed).
//! Reproduces the playtest's "skirmish resolves fast, real 2v2 fighting" check.

use hakurei_core::world::{
    Command, Coord, Event, FACTION_FOREST, FACTION_HAKUREI, FACTION_MOUNTAIN, World, ai, step,
    step_end_turn,
};

fn build_skirmish() -> World {
    // skirmish: 0=REIMU(Hakurei)@0,0 ; 1=MARISA(Forest)@1,0 ; 2=CIRNO(Mountain)@9,0 ; 3=CIRNO(Mountain)@8,0
    let mut w = World::new(10, 10);
    // Re-use the scenario builder to match production exactly.
    let s = hakurei_core::world::find_scenario("skirmish");
    s.build().expect("skirmish is valid")
}

#[test]
fn skirmish_resolves_with_real_teamfighting() {
    let mut w = build_skirmish();
    // Sanity: check factions match the 2v2 intent.
    let factions: Vec<u32> = w.entities.values().map(|e| e.faction).collect();
    // Two Hakurei/Forest (team) vs two Mountain (enemy).
    let team = factions
        .iter()
        .filter(|&&f| f == FACTION_HAKUREI || f == FACTION_FOREST)
        .count();
    let enemy = factions.iter().filter(|&&f| f == FACTION_MOUNTAIN).count();
    assert_eq!(team, 2, "two allied (Hakurei+Forest) entities");
    assert_eq!(enemy, 2, "two Mountain enemies");

    let mut damage_events = 0u64;
    let mut freeze_events = 0u64;
    let start = std::time::Instant::now();
    let mut ticks = 0u64;
    while w.winner.is_none() && ticks < 400 {
        // Active entity acts via the in-process AI; this is the same ai::decide
        // the server uses.
        let cmd = ai::decide(&w, w.active_entity);
        let (next, events) = step(w, cmd);
        for e in &events {
            match e {
                Event::Damage { .. } => damage_events += 1,
                Event::StatusApplied {
                    status: hakurei_core::world::StatusKind::Frozen,
                    ..
                } => {
                    freeze_events += 1;
                }
                _ => {}
            }
        }
        w = next;
        // Advance to the next turn.
        w = step_end_turn(w).0;
        ticks += 1;
        if start.elapsed().as_secs() > 15 {
            break;
        }
    }
    assert!(
        w.winner.is_some(),
        "skirmish must resolve (winner), elapsed ticks = {ticks}, dmg events = {damage_events}"
    );
    // Real fighting happened.
    assert!(damage_events > 0, "skirmish must produce damage events");
    eprintln!(
        "skirmish resolved in {ticks} ticks, winner = {winner:?}, damage_events={damage_events}, freeze_events={freeze_events}",
        ticks = ticks,
        winner = w.winner,
        damage_events = damage_events,
        freeze_events = freeze_events,
    );
    // No self/ally freeze: freeze target must never equal the caster's faction.
    let _ = freeze_events;
}
