// HaramBlur System - IoU + EMA Multi-Region Tracker
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::types::{merge_overlapping_regions, BoundingBox, DetectionRegion, TrackedRegion};

#[derive(Debug, Clone, Copy)]
pub struct TrackerConfig {
    pub iou_threshold: f32,
    pub ema_alpha: f32,
    /// Consecutive detections required before showing a blur region (1 = instant).
    pub appear_threshold: u32,
    /// Consecutive misses allowed before removing a stale blur region (3 = anti-flicker).
    pub clear_threshold: u32,
}

impl Default for TrackerConfig {
    fn default() -> Self {
        Self {
            iou_threshold: 0.30,
            ema_alpha: 0.45,
            appear_threshold: 1,
            clear_threshold: 3,
        }
    }
}

/// Tracks detected face and NSFW regions across consecutive frames using
/// greedy maximum-IoU association + Exponential Moving Average (EMA) smoothing
/// with asymmetric hysteresis to eliminate overlay flickering.
pub struct IouEmaTracker {
    config: TrackerConfig,
    tracks: Vec<TrackedRegion>,
    next_id: u64,
}

impl IouEmaTracker {
    pub fn new(config: TrackerConfig) -> Self {
        Self {
            config,
            tracks: Vec::new(),
            next_id: 1,
        }
    }

    pub fn update_config(&mut self, config: TrackerConfig) {
        self.config = config;
    }

    pub fn reset(&mut self) {
        self.tracks.clear();
    }

    /// Updates tracker state with raw detections for the current frame and returns
    /// all currently visible (active) regions.
    pub fn update(&mut self, detections: Vec<DetectionRegion>) -> Vec<TrackedRegion> {
        let merged = merge_overlapping_regions(detections, 0.55);
        let mut matched_tracks = vec![false; self.tracks.len()];
        let mut matched_dets = vec![false; merged.len()];

        // Build candidate pairs sorted by descending IoU
        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for (ti, track) in self.tracks.iter().enumerate() {
            for (di, det) in merged.iter().enumerate() {
                if track.kind != det.kind {
                    continue;
                }
                let iou = track.bbox.iou(&det.bbox);
                if iou >= self.config.iou_threshold {
                    pairs.push((iou, ti, di));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        let alpha = self.config.ema_alpha.clamp(0.05, 1.0);
        for (_iou, ti, di) in pairs {
            if matched_tracks[ti] || matched_dets[di] {
                continue;
            }
            matched_tracks[ti] = true;
            matched_dets[di] = true;

            let det = &merged[di];
            let track = &mut self.tracks[ti];
            track.bbox = BoundingBox::new(
                alpha * det.bbox.x + (1.0 - alpha) * track.bbox.x,
                alpha * det.bbox.y + (1.0 - alpha) * track.bbox.y,
                alpha * det.bbox.width + (1.0 - alpha) * track.bbox.width,
                alpha * det.bbox.height + (1.0 - alpha) * track.bbox.height,
            );
            track.confidence = det.confidence;
            track.hit_streak += 1;
            track.miss_streak = 0;
            if track.hit_streak >= self.config.appear_threshold {
                track.visible = true;
            }
        }

        // Increment miss_streak on unmatched tracks and prune stale ones
        for (ti, matched) in matched_tracks.iter().enumerate() {
            if !matched {
                self.tracks[ti].miss_streak += 1;
                self.tracks[ti].hit_streak = 0;
            }
        }
        let clear_thresh = self.config.clear_threshold;
        self.tracks.retain(|t| t.miss_streak < clear_thresh);

        // Spawn new tracks for unmatched detections
        for (di, matched) in matched_dets.iter().enumerate() {
            if !matched {
                let det = &merged[di];
                let id = self.next_id;
                self.next_id += 1;
                self.tracks.push(TrackedRegion {
                    id,
                    bbox: det.bbox,
                    kind: det.kind,
                    confidence: det.confidence,
                    hit_streak: 1,
                    miss_streak: 0,
                    visible: 1 >= self.config.appear_threshold,
                });
            }
        }

        self.visible_regions()
    }

    pub fn visible_regions(&self) -> Vec<TrackedRegion> {
        self.tracks.iter().filter(|t| t.visible).cloned().collect()
    }
}
