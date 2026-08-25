//! Vision frame transport (issue #100, slice 4/5 of #96).
//!
//! A `VisionFrame` is a single captured screen frame the renderer has pushed
//! into the client. The agent's vision-brain consumes these frames (like a
//! human player) to make decisions — no privileged server state access.
//!
//! The seam is a `FrameSource` trait in `hakurei-client`; `hakurei-desktop`
//! implements it via wgpu screenshot. An env-gated test harness provides a
//! stub for CI without GPU.

use std::future::Future;

/// One captured frame from the renderer. Pixel data is a 1D RGBA buffer
/// (row-major, width×height×4 bytes).
#[derive(Debug, Clone)]
pub struct VisionFrame {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Source of vision frames for the agent's vision-brain (issue #100).
///
/// `hakurei-desktop` implements this via wgpu screenshot; tests use a stub
/// that replays a recorded frame sequence.
pub trait FrameSource {
    /// Return the next available frame, or `None` if the source is closed.
    ///
    /// Blocking variant used by the vision brain's synchronous `decide` seam.
    fn next_frame(&mut self) -> Option<VisionFrame>;
}
