// HaramBlur System - Capture Crate Root & Tests
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

#[cfg(target_os = "linux")]
pub mod pipewire_portal;
pub mod queue;
#[cfg(target_os = "windows")]
pub mod windows_wgc;
#[cfg(target_os = "linux")]
pub mod x11_capture;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("capture backend error: {0}")]
    Backend(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureState {
    Stopped,
    Running,
}

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub monitor_id: String,
    pub width: u32,
    pub height: u32,
    pub rgb_bytes: Vec<u8>,
    pub timestamp_ms: u64,
}

pub trait ScreenCapture: Send {
    fn state(&self) -> CaptureState;
    fn start(&mut self) -> Result<(), CaptureError>;
    fn stop(&mut self) -> Result<(), CaptureError>;
    fn restore_token(&self) -> Option<&str> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use queue::BoundedFrameQueue;

    fn dummy_frame(ts: u64) -> CapturedFrame {
        CapturedFrame {
            monitor_id: "DP-1".into(),
            width: 16,
            height: 9,
            rgb_bytes: vec![ts as u8; 16 * 9 * 3],
            timestamp_ms: ts,
        }
    }

    #[test]
    fn bounded_queue_drops_oldest_under_backpressure() {
        let q = BoundedFrameQueue::new(2);
        for i in 1..=1000u64 {
            q.push(dummy_frame(i));
        }
        assert_eq!(q.len(), 2);
        assert_eq!(q.dropped_frames(), 998);
        let latest = q.pop_latest().unwrap();
        assert_eq!(latest.timestamp_ms, 1000);
        assert!(q.is_empty());
        assert_eq!(q.dropped_frames(), 999);
    }

    #[test]
    fn bounded_queue_clear_empties_on_stop() {
        let q = BoundedFrameQueue::new(2);
        q.push(dummy_frame(1));
        q.push(dummy_frame(2));
        q.clear();
        assert!(q.is_empty());
        assert!(q.pop_latest().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn gstreamer_rgb_pipeline_extracts_valid_frames() {
        let q = BoundedFrameQueue::new(2);
        pipewire_portal::test_gstreamer_rgb_pipeline(&q).expect("gstreamer videotestsrc");
        let frame = q.pop_latest().expect("frame extracted");
        assert_eq!(frame.width, 160);
        assert_eq!(frame.height, 90);
        assert_eq!(frame.rgb_bytes.len(), 160 * 90 * 3);
    }
}
