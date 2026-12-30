//! For whoever writes the script of a content pack (docs/content-packs.md).
//!
//! A script is a function from a [`Turn`] to an [`Answer`]. The server calls it
//! as the turn of its owner begins, then plays the turn as usual.
//!
//! ```
//! use hakurei_script::{Answer, Turn};
//!
//! fn count(turn: Turn) -> Answer {
//!     let turns = turn.memory.first().unwrap_or(&0) + 1;
//!     Answer { memory: vec![turns], declare: None }
//! }
//!
//! hakurei_script::script!(count);
//! ```
//!
//! It runs in WebAssembly without a clock, a source of chance, files or a
//! network, so the same turn always has the same answer. Each call starts afresh:
//! only [`Answer::memory`] is there again next time.
//!
//! Scripts that are already built keep running on newer servers, so these types
//! only ever gain fields, and new ones have a default. Anything else needs a new
//! entry point beside `turn_1`.

use serde::{Deserialize, Serialize};

#[doc(hidden)]
pub use serde_json;

/// The battle as the turn of the script's owner begins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    /// The owner, by [`Fighter::id`].
    pub me: u32,
    /// The size of the board. Cells count from 0.
    pub width: i32,
    pub height: i32,
    /// What the script remembered last time, or nothing in the first turn.
    pub memory: Vec<i64>,
    /// The names of the cards that the pack gives the script.
    pub cards: Vec<String>,
    /// Everybody who still stands, by id.
    pub fighters: Vec<Fighter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fighter {
    pub id: u32,
    pub class: u32,
    /// Whether they fight against the owner.
    pub foe: bool,
    pub x: i32,
    pub y: i32,
    pub hp: u32,
    pub max_hp: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    /// Up to 16 numbers for the next turn.
    pub memory: Vec<i64>,
    pub declare: Option<Declare>,
}

/// Declare a card for no AP. It marks its cells now and goes off when the next
/// turn of the owner begins, unless enough damage breaks it. The server refuses
/// it beyond the card's range, or while the owner has declared another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declare {
    /// Its place in [`Turn::cards`].
    pub card: usize,
    pub x: i32,
    pub y: i32,
}

impl Turn {
    /// The owner.
    pub fn owner(&self) -> &Fighter {
        let me = self.fighters.iter().find(|f| f.id == self.me);
        me.expect("the owner stands")
    }

    /// The foe with the fewest steps to the owner, and of those the first.
    pub fn nearest_foe(&self) -> Option<&Fighter> {
        let me = self.owner();
        let steps = |f: &&Fighter| f.x.abs_diff(me.x).max(f.y.abs_diff(me.y));
        self.fighters.iter().filter(|f| f.foe).min_by_key(steps)
    }
}

/// Make a function from [`Turn`] to [`Answer`] the script of this crate.
#[macro_export]
macro_rules! script {
    ($turn:path) => {
        /// Room for the turn, which the server writes as JSON.
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        extern "C" fn room(len: usize) -> *mut u8 {
            Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
        }

        /// Where the answer is, in the upper half, and how long, in the lower.
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        extern "C" fn turn_1(turn: *const u8, len: usize) -> u64 {
            // SAFETY: the server wrote `len` bytes to what `room` gave it.
            let turn = unsafe { ::core::slice::from_raw_parts(turn, len) };
            let turn = $crate::serde_json::from_slice(turn).expect("a turn");
            let answer: $crate::Answer = $turn(turn);
            let answer = $crate::serde_json::to_vec(&answer).expect("plain data");
            let answer: &'static [u8] = answer.leak();
            (answer.as_ptr() as u64) << 32 | answer.len() as u64
        }
    };
}
