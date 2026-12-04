// HaramBlur System - Windows Layered Click-Through Overlay (Phase 8 Target)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::{BlurOverlay, OverlayError, OverlayPatch};

pub struct WindowsLayeredOverlay;

impl BlurOverlay for WindowsLayeredOverlay {
    fn update_patches(
        &mut self,
        _monitor_name: Option<&str>,
        _patches: Vec<OverlayPatch>,
    ) -> Result<(), OverlayError> {
        Err(OverlayError::Backend(
            "Windows WS_EX_LAYERED | WDA_EXCLUDEFROMCAPTURE overlay requires Windows host".into(),
        ))
    }

    fn set_peek(&mut self, _peek_active: bool) -> Result<(), OverlayError> {
        Ok(())
    }

    fn clear_all(&mut self) -> Result<(), OverlayError> {
        Ok(())
    }
}
