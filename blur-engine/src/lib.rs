// HaramBlur System - Blur Engine Crate Root & Comprehensive Tests
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

pub mod localizer;
pub mod processor;
pub mod tracker;
pub mod types;

pub use localizer::*;
pub use processor::*;
pub use tracker::*;
pub use types::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn make_checkerboard_rgb(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                if (x + y) % 2 == 0 {
                    out.extend_from_slice(&[250, 20, 40]);
                } else {
                    out.extend_from_slice(&[10, 220, 180]);
                }
            }
        }
        out
    }

    #[test]
    fn gaussian_blur_and_grayscale_reduce_variance_and_equalize_channels() {
        let src = make_checkerboard_rgb(96, 96);
        let proc = SimdImageProcessor::new();
        let (w, h, argb) = proc
            .apply_region_blur_argb(
                &src,
                96,
                96,
                BoundingBox::new(8.0, 8.0, 64.0, 64.0),
                BlurParams {
                    mode: BlurMode::Gaussian,
                    blur_amount: 20,
                    grayscale: true,
                },
            )
            .unwrap();
        assert_eq!(w, 64);
        assert_eq!(h, 64);
        assert_eq!(argb.len(), 64 * 64 * 4);
        // Alpha is 0xFF and B==G==R due to grayscale
        for px in argb.chunks_exact(4) {
            assert_eq!(px[3], 0xFF);
            assert_eq!(px[0], px[1]);
            assert_eq!(px[1], px[2]);
        }
        // Center pixel should be smoothed near mid-gray rather than extreme 10 or 250
        let center = argb[(32 * 64 + 32) * 4];
        assert!(center > 70 && center < 180, "center={center}");
    }

    #[test]
    fn pixelation_produces_uniform_blocks() {
        let src = make_checkerboard_rgb(64, 64);
        let proc = SimdImageProcessor::new();
        let (w, h, argb) = proc
            .apply_region_blur_argb(
                &src,
                64,
                64,
                BoundingBox::new(0.0, 0.0, 64.0, 64.0),
                BlurParams {
                    mode: BlurMode::Pixelation,
                    blur_amount: 16,
                    grayscale: false,
                },
            )
            .unwrap();
        assert_eq!((w, h), (64, 64));
        let first = &argb[0..4];
        // Pixels inside the first 16x16 block must be identical
        assert_eq!(&argb[(5 * 64 + 5) * 4..(5 * 64 + 5) * 4 + 4], first);
    }

    #[test]
    fn resize_rgb_scales_to_target_dimensions() {
        let src = make_checkerboard_rgb(128, 72);
        let proc = SimdImageProcessor::new();
        let resized = proc.resize_rgb(&src, 128, 72, 64, 36).unwrap();
        assert_eq!(resized.len(), 64 * 36 * 3);
    }

    #[test]
    fn iou_ema_tracker_smooths_motion_and_clears_stale_regions() {
        let mut tracker = IouEmaTracker::new(TrackerConfig {
            iou_threshold: 0.3,
            ema_alpha: 0.5,
            appear_threshold: 1,
            clear_threshold: 3,
        });

        let r1 = tracker.update(vec![DetectionRegion {
            bbox: BoundingBox::new(100.0, 100.0, 100.0, 100.0),
            kind: RegionKind::Face,
            confidence: 0.9,
        }]);
        assert_eq!(r1.len(), 1);
        let track_id = r1[0].id;

        // Slight movement -> same track ID, EMA-smoothed coordinates
        let r2 = tracker.update(vec![DetectionRegion {
            bbox: BoundingBox::new(120.0, 100.0, 100.0, 100.0),
            kind: RegionKind::Face,
            confidence: 0.9,
        }]);
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].id, track_id);
        assert!((r2[0].bbox.x - 110.0).abs() < 0.01);

        // 2 empty frames -> still visible (hysteresis prevents flicker)
        assert_eq!(tracker.update(vec![]).len(), 1);
        assert_eq!(tracker.update(vec![]).len(), 1);
        // 3rd empty frame -> stale region removed immediately
        assert_eq!(tracker.update(vec![]).len(), 0);
    }

    #[test]
    fn multi_monitor_hidpi_coord_mapper_and_never_blur_full_monitor() {
        let mapper = LogicalCoordMapper {
            monitor_logical_x: 2560,
            monitor_logical_y: 0,
            monitor_logical_w: 1920,
            monitor_logical_h: 1080,
            capture_w: 3840,
            capture_h: 2160,
            infer_w: 1280,
            infer_h: 720,
        };
        let cap = mapper.infer_to_capture(BoundingBox::new(640.0, 360.0, 100.0, 100.0));
        assert!((cap.x - 1920.0).abs() < 0.1);
        let log = mapper.capture_to_monitor_logical(cap);
        assert!((log.x - 960.0).abs() < 0.1);
        let glob = mapper.monitor_logical_to_global(log);
        assert!((glob.x - 3520.0).abs() < 0.1);

        // Fullscreen window must be subdivided, never returned as one giant crop
        let crops = generate_candidate_crops(
            1280,
            720,
            &mapper,
            &[WindowRect {
                app_id: "firefox".into(),
                x: 2560,
                y: 0,
                width: 1920,
                height: 1080,
            }],
            &[],
            8,
        );
        assert_eq!(crops.len(), 4);
        for c in &crops {
            assert!((c.width * c.height) < (1280 * 720 * 3 / 4));
        }

        // Enforce non-fullscreen cap drops oversized NSFW region but keeps face
        let filtered = enforce_non_fullscreen_cap(
            vec![
                DetectionRegion {
                    bbox: BoundingBox::new(0.0, 0.0, 1280.0, 720.0),
                    kind: RegionKind::Nsfw,
                    confidence: 0.9,
                },
                DetectionRegion {
                    bbox: BoundingBox::new(100.0, 100.0, 80.0, 80.0),
                    kind: RegionKind::Face,
                    confidence: 0.9,
                },
            ],
            1280,
            720,
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].kind, RegionKind::Face);
    }
}
