# HaramBlur System Architecture

## Overview
HaramBlur System transforms the open-source HaramBlur browser extension into a standalone, offline-capable, system-wide desktop visual content filtering application.

```
[PipeWire XDG Portal / X11] --> [BoundedFrameQueue (cap=2, drop-oldest)]
                                        |
                                        v
[Hyprland IPC / Windows] --> [Hybrid Adaptive Localizer]
                                        |
                                        v  (Length-prefixed Binary Unix Socket)
[Headless Chromium AI Worker: Human (blazeface+faceres) + NSFWJS + TFJS WebGL2/WASM]
                                        |
                                        v
[blur-engine: Pure Rust SIMD + IoU+EMA Tracker + 15% Face Padding]
                                        |
                                        v
[overlay: Native Wayland zwlr_layer_shell_v1 (wl_shm, empty wl_region, no_screen_share)]
```

## Key Engineering Decisions
1. **Unmodified AI Models (100% Offline)**: Preserves upstream `@vladmandic/human` v3.2.2 (`blazeface` + `faceres`) and `nsfwjs` (`MobilenetV2`) inside an offline-locked headless Chromium worker (`haramblur-model://` custom protocol + `webRequest` blocking all external URLs). All model assets are verified via SHA-256 on startup (`model-manager/`).
2. **Hardware GPU + WASM Fallback**: Uses WebGL2 (`humangl`) on supported GPUs (verified on NVIDIA RTX 4060 Ti) with automatic/selectable WASM CPU fallback.
3. **Hybrid Adaptive Localization**: Face detection uses exact BlazeFace bounding boxes (`age > 20`, configurable padding defaulting to 15%). NSFWJS uses window-aware cropping (via Hyprland/X11/Win32 window rects) or overlapping 3x2 tiles, with bounded 2x2 subdivision on positive tiles and a hard invariant never to blur the entire monitor from a single NSFWJS hit.
4. **Pure Rust SIMD + IoU+EMA Tracking**: `blur-engine/` uses `fast_image_resize` + 3-pass separable box-Gaussian / block pixelation + BT.709 grayscale, paired with an IoU + EMA tracker (`alpha = 0.45`, `clear_threshold = 3`) to eliminate overlay flickering without Kalman complexity.
5. **Privacy**: Zero cloud dependency, zero telemetry, zero frame persistence, `0600` SQLite settings storage, and immediate capture teardown when protection is disabled.
