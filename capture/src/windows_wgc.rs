// HaramBlur System - Windows Graphics Capture (WGC) Adapter (Phase 8 Target)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::{CaptureError, CaptureState, ScreenCapture};

pub struct WindowsWgcCapture {
    state: CaptureState,
}

impl Default for WindowsWgcCapture {
    fn default() -> Self {
        Self {
            state: CaptureState::Stopped,
        }
    }
}

impl ScreenCapture for WindowsWgcCapture {
    fn state(&self) -> CaptureState {
        self.state
    }

    fn start(&mut self) -> Result<(), CaptureError> {
        Err(CaptureError::Backend(
            "Windows.Graphics.Capture requires Windows 10/11 host".into(),
        ))
    }

    fn stop(&mut self) -> Result<(), CaptureError> {
        self.state = CaptureState::Stopped;
        Ok(())
    }
}
