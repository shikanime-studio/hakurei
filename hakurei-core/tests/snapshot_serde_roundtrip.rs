//! Persistence serialization round-trip test (ADR-004).
//!
//! Verifies that `WorldSnapshot` survives serde JSON round-trip — the
//! contract the Postgres checkpoint store depends on. No database required.

use hakurei_core::world::StatusKind;
use hakurei_core::world::actor::{EntitySnapshot, WorldSnapshot};

#[test]
fn snapshot_serde_roundtrip_preserves_all_fields() {
    let snap = WorldSnapshot {
        tick: 42,
        active_entity: 1,
        entity_count: 2,
        width: 10,
        height: 10,
        winner: None,
        entities: vec![
            EntitySnapshot {
                id: 0,
                class: 0,
                faction: 0,
                x: 3,
                y: 4,
                hp: 90,
                max_hp: 100,
                ap: 7,
                mp: 5,
                alive: true,
                statuses: vec![],
                spellcard_set: vec![],
                // #282 postmortem counters — non-default values so the
                // round-trip assertion proves they survive serde JSON.
                damage_dealt: 120,
                damage_taken: 45,
                idle_ap_turns: 3,
                idle_ap_starved_turns: 2,
                idle_ap_banked_turns: 1,
            },
            EntitySnapshot {
                id: 1,
                class: 2,
                faction: 2,
                x: 5,
                y: 5,
                hp: 0,
                max_hp: 100,
                ap: 9,
                mp: 7,
                alive: false,
                statuses: vec![StatusKind::Frozen],
                spellcard_set: vec![],
                damage_dealt: 0,
                damage_taken: 100,
                idle_ap_turns: 9,
                idle_ap_starved_turns: 4,
                idle_ap_banked_turns: 5,
            },
        ],
    };

    let json = serde_json::to_string(&snap).expect("serialize");
    let back: WorldSnapshot = serde_json::from_str(&json).expect("deserialize");

    assert_eq!(snap, back, "round-trip must preserve all fields");
}
