//! The night is running out, and Kaguya knows it.
//!
//! She counts her turns. Once the evening has gone on for a while, she declares a
//! card for every watch that passes, each wider than the last. Whoever duels at a
//! good pace never sees one: only slow play costs time.

use hakurei_script::{Answer, Declare, Turn};

/// Her turn in which the first watch passes.
pub const FIRST: i64 = 8;
/// Turns from one watch to the next.
pub const EVERY: i64 = 2;

pub fn night(turn: Turn) -> Answer {
    let now = turn.memory.first().unwrap_or(&0) + 1;
    let passed = now - FIRST;
    let watch = (passed >= 0 && passed % EVERY == 0).then_some(passed / EVERY);
    let declare = watch.and_then(|watch| {
        let foe = turn.nearest_foe()?;
        Some(Declare {
            // The last card stays until dawn.
            card: (watch as usize).min(turn.cards.len().checked_sub(1)?),
            x: foe.x,
            y: foe.y,
        })
    });
    Answer {
        memory: vec![now],
        declare,
    }
}

hakurei_script::script!(night);
