use hakurei_world::{Command, Event, World, step};

#[test]
fn compiles_and_steps_a_noop() {
    let world = World { tick: 0 };
    let (next, events) = step(&world, &Command::Noop);
    assert_eq!(next.tick, 1);
    assert_eq!(events, vec![Event::Stepped]);
}
