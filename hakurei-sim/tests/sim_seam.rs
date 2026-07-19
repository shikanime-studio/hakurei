use hakurei_sim::{step, Command, Event, World};

#[test]
fn compiles_and_steps_a_noop() {
    let w = World::default();
    let (next, events) = step(&w, &Command::Noop);
    assert_eq!(next.tick, 1);
    assert_eq!(events, vec![Event::Stepped]);
}

#[test]
fn step_is_deterministic() {
    let a = step(&World::default(), &Command::Noop);
    let b = step(&World::default(), &Command::Noop);
    assert_eq!(a, b);
}

// Noop is the only legal command in #2; there are no illegal commands yet.
// The Rejected path is asserted in #3/#4 where illegal commands exist.
// ponytail: invariant holds vacuously for the single legal command today.

use proptest::prelude::*;

proptest! {
    #[test]
    fn deterministic_across_many_seeds(seed in any::<u64>()) {
        let w = World { tick: seed };
        // Same input -> same output, always.
        prop_assert_eq!(step(&w, &Command::Noop), step(&w, &Command::Noop));
    }

    #[test]
    fn noop_advances_tick_by_one(seed in any::<u64>()) {
        let w = World { tick: seed };
        let (next, _) = step(&w, &Command::Noop);
        prop_assert_eq!(next.tick, seed.wrapping_add(1));
    }
}
