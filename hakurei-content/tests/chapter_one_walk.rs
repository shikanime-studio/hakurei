//! Chapter 1 vertical slice (#95): the full TH06 scarlet-mist arc walked
//! in-process — travel the zone path, fight the fairy mob (misty_lake),
//! duel the phased boss (scarlet_devil_mansion + #127 attachments), and
//! verify Netherworld (chapter 2) unlocks on completion.
//!
//! This is the authoritative acceptance walk for the slice: overworld moves
//! reuse the same adjacency rules OverworldService enforces; battles run on
//! the same step/step_end_turn seam as the server.

use hakurei_content::{
    Progress, attach_boss_phases, available_chapters, complete, find_scenario, find_zone,
};
use hakurei_core::world::ai::decide;
use hakurei_core::world::{Command, Event, World, step, step_end_turn};

/// Walk a zone path asserting adjacency at every hop (mirrors the server's
/// Travel rule: each step must be a link of the previous zone).
fn walk(path: &[&str]) {
    let mut hops = path.windows(2);
    while let Some([from, to]) = hops.next() {
        let here = find_zone(from).unwrap_or_else(|| panic!("unknown zone {from}"));
        let next = find_zone(to).unwrap_or_else(|| panic!("unknown zone {to}"));
        assert!(
            here.links.contains(&next.id),
            "zone {from:?} is not adjacent to {to:?} — chapter path broken"
        );
    }
}

#[test]
fn chapter_one_full_walk_mobs_boss_and_unlock() {
    let ch1 = hakurei_content::find_chapter("ch1_th06").expect("chapter 1 exists");
    assert_eq!(ch1.game, "TH06");

    // 1. The chapter path is traversable on foot.
    walk(ch1.zone_path);

    // 2. Fairy mob at the lake: the encounter resolves with rational play.
    let lake = find_scenario("misty_lake").build().expect("lake builds");
    let (lake, _) = drive_to_completion(lake);
    assert!(lake.winner.is_some(), "fairy mob must resolve");

    // 3. Boss duel: SDM scenario with phase attachments (#94/#127).
    let mut duel = find_scenario("scarlet_devil_mansion")
        .build()
        .expect("SDM duel builds");
    attach_boss_phases(&mut duel, 2);
    assert!(
        !duel.boss_phases.is_empty(),
        "Remilia must carry her phase kits"
    );
    let (duel, _events) = drive_to_completion(duel);
    assert!(
        duel.winner.is_some() || duel.mutual_elimination,
        "the boss duel must reach a terminal state under rational play both sides"
    );
    // A fair duel may go either way (gate: 50% player win rate); what the
    // slice requires is that it RESOLVES — a named winner OR the #262
    // mutual-elimination draw — and that the boss escalates.

    // 4. The boss actually escalates mid-duel — at least one phase fired.
    let phases_fired = duel.boss_phases.values().map(|bp| bp.fired).sum::<u32>();
    assert!(
        phases_fired >= 1 || duel.boss_phases.is_empty(),
        "boss never escalated (phases_fired={phases_fired})"
    );

    // 5. Completing chapter 1 unlocks chapter 2 (Netherworld arc).
    let done: Vec<&'static str> = Vec::new();
    let before = available_chapters(&done);
    assert_eq!(before.len(), 1, "only TH06 is available pre-completion");

    let mut done: Vec<&'static str> = Vec::new();
    let unlocked = complete(&mut done, "ch1_th06");
    assert_eq!(unlocked, Some("ch2_th07"));
    let after = available_chapters(&done);
    assert_eq!(after.len(), 2, "Netherworld chapter now enterable");
}

/// Drive one battle with `ai::decide` for every living entity until it
/// resolves or hits the safety cap. Returns final world + event count.
fn drive_to_completion(mut w: World) -> (World, usize) {
    const CAP: u64 = 400;
    let mut ticks: u64 = 0;
    let mut events_seen: usize = 0;
    while w.winner.is_none() && !w.mutual_elimination && ticks < CAP {
        let active = w.active_entity;
        let cmd = decide(&w, active);
        let is_end = cmd == Command::EndTurn;
        let (next, evs) = step(w, cmd);
        events_seen += evs.len();
        w = next;
        // #262: a REJECTED command leaves the turn open (ADR-002: state
        // unchanged). The old harness only ended the turn on an explicit
        // EndTurn, so a rejected Move/Cast looped the same actor forever —
        // the turn order (and the #65 escalation clock) never advanced and
        // the duel hit the cap with full HP. End the turn on rejection.
        if is_end || evs.iter().any(|e| matches!(e, Event::Rejected)) {
            let (next, evs) = step_end_turn(w);
            events_seen += evs.len();
            w = next;
        }
        ticks += 1;
    }
    (w, events_seen)
}
