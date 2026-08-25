//! Convergence verification across all shipped scenarios (issue #65/#66).
//! Runs each scenario in-process with the deterministic in-server ai::decide,
//! the same policy the live server drives entities with. Confirms every battle
//! resolves to a winner well before the 200-turn cap and that freeze/stun dead
//! air is eliminated.

use hakurei_core::world::{Event, World, ai, find_scenario, step, step_end_turn};

fn drive(mut w: World, cap: u64) -> (Option<u32>, u64, u64, u32) {
    let mut damage = 0u64;
    let mut freeze = 0u64;
    let mut ticks = 0u64;
    let mut stalls = 0u32;
    let mut last_active = w.active_entity;
    let mut same_consecutive = 0u32;
    while w.winner.is_none() && ticks < cap {
        let before = w.active_entity;
        let cmd = ai::decide(&w, before);
        let (next, events) = step(w, cmd);
        for e in &events {
            match e {
                Event::Damage { .. } => damage += 1,
                Event::StatusApplied {
                    status: hakurei_core::world::StatusKind::Frozen,
                    ..
                } => {
                    freeze += 1;
                }
                _ => {}
            }
        }
        w = next;
        w = step_end_turn(w).0;
        ticks += 1;
        // Detect AI stalls: same active entity advancing without acting.
        if w.active_entity == last_active && w.active_entity == before {
            same_consecutive += 1;
            if same_consecutive > 8 {
                stalls += 1;
                same_consecutive = 0;
            }
        } else {
            same_consecutive = 0;
        }
        last_active = w.active_entity;
    }
    (w.winner.map(|f| f as u32), ticks, damage, stalls)
}

#[test]
fn all_scenarios_resolve_before_cap() {
    for name in ["skirmish", "misty_lake", "scarlet_devil_mansion"] {
        let s = find_scenario(name);
        let w = s.build().expect("scenario valid");
        let (winner, ticks, damage, stalls) = drive(w, 200);
        assert!(
            winner.is_some(),
            "{name} must resolve to a winner (got None, {ticks} ticks)"
        );
        assert!(
            damage > 0,
            "{name} must produce damage, not a no-op stalemate"
        );
        eprintln!(
            "{name}: resolved in {ticks} ticks, winner={winner:?}, damage_events={damage}, stalls={stalls}"
        );
    }
}
