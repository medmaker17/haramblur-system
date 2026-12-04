// HaramBlur System - Overlay ARGB Buffer Blitter & Dirty-Rect Damage Helper
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::{OverlayPatch, OverlayRect};

/// Blits `patches` into a `width x height` ARGB8888 canvas (`0x00000000` transparent outside patches)
/// and returns the list of dirty damage rectangles covering both `prev_rects` and the new patches.
pub fn render_patches_to_argb_buffer(
    buf: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    patches: &[OverlayPatch],
    prev_rects: &[OverlayRect],
    peek_active: bool,
) -> Vec<OverlayRect> {
    // Always start from a clean transparent ARGB8888 canvas so double-buffered
    // wl_shm slots from earlier frames can never retain stale blur pixels.
    buf.fill(0);

    let mut dirty = Vec::with_capacity(prev_rects.len() + patches.len());
    dirty.extend_from_slice(prev_rects);

    if peek_active {
        return dirty;
    }

    for patch in patches {
        let r = patch.rect;
        blit_patch_argb(buf, canvas_w, canvas_h, r, &patch.argb_bytes);
        dirty.push(r);
    }

    dirty
}

pub fn clear_rect_argb(buf: &mut [u8], canvas_w: u32, canvas_h: u32, rect: OverlayRect) {
    let x0 = rect.x.max(0) as u32;
    let y0 = rect.y.max(0) as u32;
    let x1 = (rect.x.saturating_add(rect.width as i32)).max(0) as u32;
    let y1 = (rect.y.saturating_add(rect.height as i32)).max(0) as u32;
    let x1 = x1.min(canvas_w);
    let y1 = y1.min(canvas_h);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let row_bytes = ((x1 - x0) as usize) * 4;
    let stride = (canvas_w as usize) * 4;
    for y in y0..y1 {
        let off = (y as usize) * stride + (x0 as usize) * 4;
        if off + row_bytes <= buf.len() {
            buf[off..off + row_bytes].fill(0);
        }
    }
}

pub fn blit_patch_argb(
    buf: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    rect: OverlayRect,
    argb: &[u8],
) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    let src_stride = (rect.width as usize) * 4;
    if argb.len() < src_stride * (rect.height as usize) {
        return;
    }
    let dst_stride = (canvas_w as usize) * 4;
    let start_x = rect.x.max(0) as u32;
    let start_y = rect.y.max(0) as u32;
    let end_x = (rect.x + rect.width as i32).max(0) as u32;
    let end_y = (rect.y + rect.height as i32).max(0) as u32;
    let end_x = end_x.min(canvas_w);
    let end_y = end_y.min(canvas_h);
    if end_x <= start_x || end_y <= start_y {
        return;
    }

    let copy_cols = (end_x - start_x) as usize;
    let src_x_off = (start_x as i32 - rect.x) as usize;
    let src_y_off = (start_y as i32 - rect.y) as usize;

    for row in 0..((end_y - start_y) as usize) {
        let s_off = (src_y_off + row) * src_stride + src_x_off * 4;
        let d_off = ((start_y as usize) + row) * dst_stride + (start_x as usize) * 4;
        let bytes = copy_cols * 4;
        if s_off + bytes <= argb.len() && d_off + bytes <= buf.len() {
            buf[d_off..d_off + bytes].copy_from_slice(&argb[s_off..s_off + bytes]);
        }
    }
}
