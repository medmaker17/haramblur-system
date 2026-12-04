// HaramBlur System - Hybrid Adaptive NSFWJS Localizer & Multi-Monitor Coordinate Mapper
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::types::{BoundingBox, DetectionRegion, RegionKind};

#[derive(Debug, Clone)]
pub struct WindowRect {
    pub app_id: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateCrop {
    pub id: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u8,
}

/// Maps coordinates between downscaled inference frames, captured physical monitor frames,
/// and compositor logical monitor coordinates (handling HiDPI fractional scaling).
#[derive(Debug, Clone, Copy)]
pub struct LogicalCoordMapper {
    pub monitor_logical_x: i32,
    pub monitor_logical_y: i32,
    pub monitor_logical_w: u32,
    pub monitor_logical_h: u32,
    pub capture_w: u32,
    pub capture_h: u32,
    pub infer_w: u32,
    pub infer_h: u32,
}

impl LogicalCoordMapper {
    pub fn infer_to_capture(&self, bbox: BoundingBox) -> BoundingBox {
        let sx = self.capture_w as f32 / (self.infer_w.max(1) as f32);
        let sy = self.capture_h as f32 / (self.infer_h.max(1) as f32);
        bbox.scale(sx, sy).clamp(self.capture_w as f32, self.capture_h as f32)
    }

    pub fn capture_to_monitor_logical(&self, bbox: BoundingBox) -> BoundingBox {
        let sx = self.monitor_logical_w as f32 / (self.capture_w.max(1) as f32);
        let sy = self.monitor_logical_h as f32 / (self.capture_h.max(1) as f32);
        bbox.scale(sx, sy)
            .clamp(self.monitor_logical_w as f32, self.monitor_logical_h as f32)
    }

    pub fn monitor_logical_to_global(&self, bbox: BoundingBox) -> BoundingBox {
        BoundingBox::new(
            bbox.x + self.monitor_logical_x as f32,
            bbox.y + self.monitor_logical_y as f32,
            bbox.width,
            bbox.height,
        )
    }
}

/// Generates hybrid adaptive candidate crops for unmodified NSFWJS classification:
/// - Window-aware cropping when visible non-excluded windows are available.
/// - Subdivides large windows (>40% of monitor) into overlapping 2x2 tiles so a single
///   NSFWJS hit never blurs the entire monitor.
/// - Falls back to an overlapping 3x2 grid when no reliable window geometry is available.
pub fn generate_candidate_crops(
    infer_w: u32,
    infer_h: u32,
    mapper: &LogicalCoordMapper,
    visible_windows: &[WindowRect],
    excluded_apps: &[String],
    max_crops: usize,
) -> Vec<CandidateCrop> {
    let mut crops = Vec::new();
    let frame_area = (infer_w as f32) * (infer_h as f32);
    let sx = infer_w as f32 / (mapper.monitor_logical_w.max(1) as f32);
    let sy = infer_h as f32 / (mapper.monitor_logical_h.max(1) as f32);

    for (idx, win) in visible_windows.iter().enumerate() {
        if is_excluded(&win.app_id, excluded_apps) {
            continue;
        }
        // Convert global window rect -> monitor-local -> inference pixel space
        let local_x = (win.x - mapper.monitor_logical_x) as f32 * sx;
        let local_y = (win.y - mapper.monitor_logical_y) as f32 * sy;
        let local_w = (win.width as f32) * sx;
        let local_h = (win.height as f32) * sy;

        let clamped = BoundingBox::new(local_x, local_y, local_w, local_h)
            .clamp(infer_w as f32, infer_h as f32);
        let cw = clamped.width.floor() as u32;
        let ch = clamped.height.floor() as u32;
        if cw < 64 || ch < 64 {
            continue;
        }

        if (cw as f32 * ch as f32) > frame_area * 0.40 {
            // Subdivide large/maximized windows (e.g. browsers) into 3x2 overlapping tiles
            // so small thumbnails remain large enough for BlazeFace & NSFWJS.
            crops.extend(overlapping_grid_crops(cw, ch, 3, 2, 0.15).into_iter().map(|mut c| {
                c.id = format!("win-{idx}-{}", c.id);
                c.x += clamped.x.floor() as u32;
                c.y += clamped.y.floor() as u32;
                c
            }));
        } else {
            crops.push(CandidateCrop {
                id: format!("win-{idx}"),
                x: clamped.x.floor() as u32,
                y: clamped.y.floor() as u32,
                width: cw,
                height: ch,
                depth: 0,
            });
        }
        if crops.len() >= max_crops {
            crops.truncate(max_crops);
            return crops;
        }
    }

    if crops.is_empty() {
        // Overlapping 3x2 adaptive screen grid fallback (15% overlap)
        crops = overlapping_grid_crops(infer_w, infer_h, 3, 2, 0.15);
        crops.truncate(max_crops);
    }

    crops
}

/// Subdivides a positive tile into 2x2 overlapping sub-tiles (15% overlap, bounded depth <= 2).
pub fn subdivide_crop_2x2(
    crop: &CandidateCrop,
    frame_w: u32,
    frame_h: u32,
) -> Vec<CandidateCrop> {
    if crop.depth >= 2 || crop.width < 160 || crop.height < 160 {
        return Vec::new();
    }
    let half_w = crop.width / 2;
    let half_h = crop.height / 2;
    let pad_x = ((crop.width as f32) * 0.08) as u32;
    let pad_y = ((crop.height as f32) * 0.08) as u32;

    let mut out = Vec::with_capacity(4);
    for gy in 0..2 {
        for gx in 0..2 {
            let x0 = (crop.x + gx * half_w).saturating_sub(if gx == 1 { pad_x } else { 0 });
            let y0 = (crop.y + gy * half_h).saturating_sub(if gy == 1 { pad_y } else { 0 });
            let x1 = (crop.x + (gx + 1) * half_w + if gx == 0 { pad_x } else { 0 }).min(frame_w);
            let y1 = (crop.y + (gy + 1) * half_h + if gy == 0 { pad_y } else { 0 }).min(frame_h);
            if x1 > x0 + 32 && y1 > y0 + 32 {
                out.push(CandidateCrop {
                    id: format!("{}-q{}{}", crop.id, gy, gx),
                    x: x0,
                    y: y0,
                    width: x1 - x0,
                    height: y1 - y0,
                    depth: crop.depth + 1,
                });
            }
        }
    }
    out
}

pub fn overlapping_grid_crops(
    frame_w: u32,
    frame_h: u32,
    cols: u32,
    rows: u32,
    overlap_frac: f32,
) -> Vec<CandidateCrop> {
    let mut out = Vec::new();
    if cols == 0 || rows == 0 || frame_w < 64 || frame_h < 64 {
        return out;
    }
    let cell_w = frame_w as f32 / cols as f32;
    let cell_h = frame_h as f32 / rows as f32;
    let ov_x = cell_w * overlap_frac;
    let ov_y = cell_h * overlap_frac;

    for r in 0..rows {
        for c in 0..cols {
            let x0 = ((c as f32 * cell_w) - ov_x * 0.5).max(0.0).floor() as u32;
            let y0 = ((r as f32 * cell_h) - ov_y * 0.5).max(0.0).floor() as u32;
            let x1 = (((c + 1) as f32 * cell_w) + ov_x * 0.5)
                .min(frame_w as f32)
                .ceil() as u32;
            let y1 = (((r + 1) as f32 * cell_h) + ov_y * 0.5)
                .min(frame_h as f32)
                .ceil() as u32;
            out.push(CandidateCrop {
                id: format!("grid-{r}-{c}"),
                x: x0,
                y: y0,
                width: x1.saturating_sub(x0),
                height: y1.saturating_sub(y0),
                depth: 0,
            });
        }
    }
    out
}

/// Hard safety invariant: never allow a single NSFWJS region to blur the entire monitor.
pub fn enforce_non_fullscreen_cap(
    regions: Vec<DetectionRegion>,
    frame_w: u32,
    frame_h: u32,
) -> Vec<DetectionRegion> {
    let max_area = (frame_w as f32) * (frame_h as f32) * 0.75;
    regions
        .into_iter()
        .filter(|r| r.kind == RegionKind::Face || r.bbox.area() <= max_area)
        .collect()
}

pub fn filter_excluded_windows(
    regions: Vec<DetectionRegion>,
    mapper: &LogicalCoordMapper,
    visible_windows: &[WindowRect],
    excluded_apps: &[String],
) -> Vec<DetectionRegion> {
    if excluded_apps.is_empty() {
        return regions;
    }
    let excluded_rects: Vec<BoundingBox> = visible_windows
        .iter()
        .filter(|w| is_excluded(&w.app_id, excluded_apps))
        .map(|w| {
            BoundingBox::new(
                (w.x - mapper.monitor_logical_x) as f32,
                (w.y - mapper.monitor_logical_y) as f32,
                w.width as f32,
                w.height as f32,
            )
        })
        .collect();

    if excluded_rects.is_empty() {
        return regions;
    }

    regions
        .into_iter()
        .filter(|r| {
            let (cx, cy) = r.bbox.center();
            !excluded_rects.iter().any(|ex| {
                cx >= ex.x && cx <= ex.x + ex.width && cy >= ex.y && cy <= ex.y + ex.height
            })
        })
        .collect()
}

fn is_excluded(app_id: &str, excluded_apps: &[String]) -> bool {
    let lower = app_id.to_lowercase();
    excluded_apps
        .iter()
        .any(|ex| !ex.is_empty() && lower.contains(&ex.to_lowercase()))
}
