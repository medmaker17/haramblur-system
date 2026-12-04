// HaramBlur System - Blur Engine Core Types
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BlurEngineError {
    #[error("invalid buffer dimensions: {0}")]
    InvalidDimensions(String),
    #[error("image resize error: {0}")]
    Resize(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionKind {
    Face,
    Nsfw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlurMode {
    Gaussian,
    Pixelation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlurParams {
    pub mode: BlurMode,
    /// Upstream range: 10..=30 (default 20).
    pub blur_amount: u8,
    /// Upstream grayscale desaturation toggle.
    pub grayscale: bool,
}

impl Default for BlurParams {
    fn default() -> Self {
        Self {
            mode: BlurMode::Gaussian,
            blur_amount: 20,
            grayscale: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BoundingBox {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    pub fn area(&self) -> f32 {
        self.width.max(0.0) * self.height.max(0.0)
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    pub fn iou(&self, other: &Self) -> f32 {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        let inter_w = (x1 - x0).max(0.0);
        let inter_h = (y1 - y0).max(0.0);
        let inter = inter_w * inter_h;
        let union = self.area() + other.area() - inter;
        if union <= 0.0 {
            0.0
        } else {
            inter / union
        }
    }

    pub fn clamp(&self, max_w: f32, max_h: f32) -> Self {
        let x0 = self.x.clamp(0.0, max_w);
        let y0 = self.y.clamp(0.0, max_h);
        let x1 = (self.x + self.width).clamp(0.0, max_w);
        let y1 = (self.y + self.height).clamp(0.0, max_h);
        Self {
            x: x0,
            y: y0,
            width: (x1 - x0).max(0.0),
            height: (y1 - y0).max(0.0),
        }
    }

    pub fn scale(&self, sx: f32, sy: f32) -> Self {
        Self {
            x: self.x * sx,
            y: self.y * sy,
            width: self.width * sx,
            height: self.height * sy,
        }
    }

    pub fn expand_pct(&self, pct: u8, max_w: f32, max_h: f32) -> Self {
        let frac = (pct as f32) / 100.0;
        let px = self.width * frac;
        let py = self.height * frac;
        Self {
            x: self.x - px,
            y: self.y - py,
            width: self.width + 2.0 * px,
            height: self.height + 2.0 * py,
        }
        .clamp(max_w, max_h)
    }

    pub fn union(&self, other: &Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.width).max(other.x + other.width);
        let y1 = (self.y + self.height).max(other.y + other.height);
        Self {
            x: x0,
            y: y0,
            width: (x1 - x0).max(0.0),
            height: (y1 - y0).max(0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectionRegion {
    pub bbox: BoundingBox,
    pub kind: RegionKind,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackedRegion {
    pub id: u64,
    pub bbox: BoundingBox,
    pub kind: RegionKind,
    pub confidence: f32,
    pub hit_streak: u32,
    pub miss_streak: u32,
    pub visible: bool,
}

/// Merges overlapping boxes of the same kind when their IoU exceeds `iou_thresh`.
pub fn merge_overlapping_regions(
    regions: Vec<DetectionRegion>,
    iou_thresh: f32,
) -> Vec<DetectionRegion> {
    let mut result: Vec<DetectionRegion> = Vec::with_capacity(regions.len());
    for det in regions {
        if let Some(existing) = result
            .iter_mut()
            .find(|r| r.kind == det.kind && r.bbox.iou(&det.bbox) >= iou_thresh)
        {
            existing.bbox = existing.bbox.union(&det.bbox);
            existing.confidence = existing.confidence.max(det.confidence);
        } else {
            result.push(det);
        }
    }
    result
}
