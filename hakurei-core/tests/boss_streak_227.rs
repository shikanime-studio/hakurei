//! #227 regression: the SDM boss must not turret-siege from one tile.
//!
//! Root cause was two-fold: (1) `attach_boss_phases` never ran in the live
//! boot path (content-crate test-only), and (2) once attached, a full AP
//! refill every turn let the boss cast on every turn forever. This drives the
//! real SDM scenario through the authoritative `sim::step` loop and asserts
//! the boss is never allowed to run more than three consecutive casts from the
//! same tile — the positional-staleness cutoff in `step_end_turn` zeroes its
//! income on the third, forcing a reposition.

use hakurei_content::boss_attachments::attach_boss_phases;
use hakurei_core::world::sim;
use hakurei_core::world::types::{Command, World};

#[test]
fn boss_never_turret_sieges_sdm() {
    let sc = hakurei_content::find_scenario("scarlet_devil_mansion");
    let mut w: World = sc.build().expect("build sdm");
    attach_boss_phases(&mut w, 3);
    assert!(
        w.boss_phases.contains_key(&2),
        "boss phases must attach in the simulated build path"
    );

    let mut worst_streak = 0u32;

    for _ in 0..120 {
        if w.winner.is_some() {
            break;
        }
        let active = w.active_entity;
        let faction = w.entities.get(&active).map(|e| e.faction).unwrap_or(99);
        let cmd = if active == 2 {
            // Read the authoritative streak the sim maintains.
            let s = w.cast_streaks.get(&2u32).map(|(_, n)| *n).unwrap_or(0);
            worst_streak = worst_streak.max(s);
            hakurei_core::world::ai::decide(&w, 2)
        } else if faction == 0 || faction == 1 {
            Command::EndTurn
        } else {
            hakurei_core::world::ai::decide(&w, active)
        };
        let (next, _) = sim::step(w, cmd);
        w = next;
    }

    // The stale-cutoff zeroes the boss's AP on its 3rd consecutive same-tile cast,
    // so the next turn is forced to reposition — the streak must never exceed 3.
    assert!(
        worst_streak <= 3,
        "boss ran {worst_streak} consecutive casts from one tile; turret siege (#227)"
    );
}

#[test]
fn sdm_boss_strafes_once_its_ap_is_spent() {
    let sdm = hakurei_content::find_scenario("scarlet_devil_mansion");
    let strafed = (0..60).any(|tick| {
        let mut w = sdm.build().expect("build sdm");
        w.tick = tick;
        w.active_entity = 2;
        w.entities.get_mut(&2).unwrap().ap = 0;
        matches!(hakurei_core::world::ai::decide(&w, 2), Command::Move { .. })
    });
    assert!(strafed, "boss never strafed across 60 ticks");
}
