//! Touch → board bridge. Bevy's `ui_focus_system` already drives UI buttons
//! from touch (hover via `Touches::first_pressed_position`, press/release
//! from `any_just_pressed` / `any_just_released`), so this module only covers
//! what mouse-only systems miss: board taps (here) and camera drag/pinch
//! (`camera_input` in main.rs). Drags are distinguished from taps by a
//! movement slop; a pinch releases two fingers at once and is dropped so it
//! never registers as a pair of board taps.

use bevy::input::touch::Touches;
use bevy::prelude::*;

/// Max travel (logical px) before a touch counts as a drag instead of a tap.
pub const TAP_SLOP: f32 = 20.0;

/// Logical-pixel positions of taps waiting for the board system to consume.
/// Drained by `mouse_and_highlights`; at most one entry per frame.
#[derive(Resource, Default)]
pub struct TouchClicks(pub Vec<Vec2>);

/// Record a lone, still tap as a board click. Runs in Battle only (UI screens
/// handle their own taps via `ui_focus_system`).
pub fn touch_input(touches: Res<Touches>, mut clicks: ResMut<TouchClicks>) {
    let mut released = touches.iter_just_released();
    let single = released.next();
    if single.is_some() && released.next().is_none() {
        let t = single.unwrap();
        if t.distance().length() < TAP_SLOP {
            clicks.0.push(t.position());
        }
    }
}
