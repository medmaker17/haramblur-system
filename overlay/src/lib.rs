// HaramBlur System - Overlay Crate Root & Tests
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

pub mod buffer;
#[cfg(target_os = "linux")]
pub mod wayland_layer;
#[cfg(target_os = "windows")]
pub mod windows_overlay;
#[cfg(target_os = "linux")]
pub mod x11_overlay;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum OverlayError {
    #[error("overlay backend error: {0}")]
    Backend(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct OverlayPatch {
    pub rect: OverlayRect,
    pub argb_bytes: Vec<u8>,
}

pub trait BlurOverlay: Send {
    fn update_patches(
        &mut self,
        monitor_name: Option<&str>,
        patches: Vec<OverlayPatch>,
    ) -> Result<(), OverlayError>;
    fn set_peek(&mut self, peek_active: bool) -> Result<(), OverlayError>;
    fn clear_all(&mut self) -> Result<(), OverlayError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use buffer::render_patches_to_argb_buffer;

    #[test]
    fn buffer_remains_transparent_outside_patches_and_clears_stale_rects() {
        let mut buf = vec![0u8; 64 * 64 * 4];
        let patch = OverlayPatch {
            rect: OverlayRect {
                x: 8,
                y: 8,
                width: 16,
                height: 16,
            },
            argb_bytes: vec![0xFF; 16 * 16 * 4],
        };

        let dirty1 = render_patches_to_argb_buffer(&mut buf, 64, 64, &[patch], &[], false);
        assert_eq!(dirty1.len(), 1);
        // Outside patch is 0x00000000
        assert_eq!(&buf[0..4], &[0, 0, 0, 0]);
        // Inside patch is opaque
        assert_eq!(&buf[(10 * 64 + 10) * 4..(10 * 64 + 10) * 4 + 4], &[0xFF, 0xFF, 0xFF, 0xFF]);

        // Peek hides patch immediately and returns dirty rect to clear
        let dirty2 = render_patches_to_argb_buffer(&mut buf, 64, 64, &[], &[dirty1[0]], true);
        assert_eq!(dirty2.len(), 1);
        assert_eq!(&buf[(10 * 64 + 10) * 4..(10 * 64 + 10) * 4 + 4], &[0, 0, 0, 0]);
    }
}
