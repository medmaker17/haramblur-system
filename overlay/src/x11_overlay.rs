// HaramBlur System - Linux X11 Click-Through Overlay Fallback
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::{BlurOverlay, OverlayError, OverlayPatch};

pub struct X11Overlay {
    _peek_active: bool,
}

impl X11Overlay {
    pub fn new() -> Result<Self, OverlayError> {
        let (_conn, _screen) =
            x11rb::connect(None).map_err(|e| OverlayError::Backend(format!("X11 connect: {e}")))?;
        Ok(Self {
            _peek_active: false,
        })
    }
}

impl BlurOverlay for X11Overlay {
    fn update_patches(
        &mut self,
        _monitor_name: Option<&str>,
        _patches: Vec<OverlayPatch>,
    ) -> Result<(), OverlayError> {
        Ok(())
    }

    fn set_peek(&mut self, peek_active: bool) -> Result<(), OverlayError> {
        self._peek_active = peek_active;
        Ok(())
    }

    fn clear_all(&mut self) -> Result<(), OverlayError> {
        Ok(())
    }
}
