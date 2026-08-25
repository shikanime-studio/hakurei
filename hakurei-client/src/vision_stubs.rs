//! Stubs for vision frame sources (issue #100).
//!
//! Used in CI (no GPU) to provide a `FrameSource` that replays recorded
//! frames or generates synthetic test patterns.

use crate::vision::{FrameSource, VisionFrame};
use std::future::ready;

/// A frame source that yields frames from an internal queue.
pub struct QueueFrameSource {
    frames: Vec<VisionFrame>,
    idx: usize,
}

impl QueueFrameSource {
    pub fn new(frames: Vec<VisionFrame>) -> Self {
        Self { frames, idx: 0 }
    }
}

impl FrameSource for QueueFrameSource {
    fn next_frame(&mut self) -> Option<VisionFrame> {
        if self.idx < self.frames.len() {
            let f = self.frames[self.idx].clone();
            self.idx += 1;
            Some(f)
        } else {
            None
        }
    }
}

/// A frame source that generates a static color for the entire screen.
/// Useful for testing that the vision pipeline processes frames without
/// GPU capture.
pub struct ColorFrameSource {
    pub tick: u64,
    pub active_entity: u32,
    pub width: u32,
    pub height: u32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub idx: usize,
}

impl ColorFrameSource {
    pub fn new(
        tick: u64,
        active_entity: u32,
        width: u32,
        height: u32,
        r: u8,
        g: u8,
        b: u8,
    ) -> Self {
        Self {
            tick,
            active_entity,
            width,
            height,
            r,
            g,
            b,
            idx: 0,
        }
    }
}

impl FrameSource for ColorFrameSource {
    fn next_frame(&mut self) -> Option<VisionFrame> {
        if self.idx == 0 {
            self.idx += 1;
            let pixels = (self.width * self.height) as usize;
            let mut rgba = Vec::with_capacity(pixels * 4);
            for _ in 0..pixels {
                rgba.push(self.r);
                rgba.push(self.g);
                rgba.push(self.b);
                rgba.push(255);
            }
            Some(VisionFrame {
                tick: self.tick,
                active_entity: self.active_entity,
                width: self.width,
                height: self.height,
                rgba,
            })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_frame_source_emits_one_well_formed_frame() {
        let mut src = ColorFrameSource::new(7, 0, 2, 2, 10, 20, 30);
        let f = src.next_frame().expect("first frame");
        assert_eq!(f.tick, 7);
        assert_eq!(f.active_entity, 0);
        assert_eq!((f.width, f.height), (2, 2));
        // 2*2 pixels * 4 channels = 16 bytes, all (10,20,30,255).
        assert_eq!(f.rgba.len(), 16);
        assert_eq!(
            &f.rgba,
            &[
                10, 20, 30, 255, 10, 20, 30, 255, 10, 20, 30, 255, 10, 20, 30, 255
            ]
        );
        // Second call yields None (single-shot source).
        assert!(src.next_frame().is_none());
    }

    #[test]
    fn queue_frame_source_replays_in_order() {
        let frames = vec![
            VisionFrame {
                tick: 1,
                active_entity: 0,
                width: 1,
                height: 1,
                rgba: vec![1, 2, 3, 4],
            },
            VisionFrame {
                tick: 2,
                active_entity: 1,
                width: 1,
                height: 1,
                rgba: vec![5, 6, 7, 8],
            },
        ];
        let mut src = QueueFrameSource::new(frames);
        let a = src.next_frame().expect("frame 1");
        let b = src.next_frame().expect("frame 2");
        assert_eq!(a.tick, 1);
        assert_eq!(b.tick, 2);
        assert!(src.next_frame().is_none());
    }
}
