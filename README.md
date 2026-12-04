# HaramBlur System

Standalone, offline-capable, system-wide visual content filtering desktop application built in **Rust**, **Electron**, **React**, and **TypeScript**, derived from [alganzory/HaramBlur](https://github.com/alganzory/HaramBlur) under **AGPL-3.0**.

The supported target is Arch Linux with Hyprland. The app needs an installed Electron
runtime (`electron43` or `electron`) and the PipeWire, XDG portal, and GStreamer
packages listed in the [user guide](documentation/USER_GUIDE.md); the installer does
not install operating-system packages. Building from source also requires Rust/Cargo
and Node.js/npm.

## Easy Install (Arch Linux / Hyprland)

### Option 1: One-Line Installer (Prebuilt Release)
```bash
curl -fsSL https://raw.githubusercontent.com/medmaker17/haramblur-system/main/install.sh | bash
```
Then run:
```bash
~/.local/bin/haramblur-system
```

### Option 2: Direct Release Download
Download `haramblur-system-v0.1.0-linux-x86_64.tar.gz` from the [Releases](https://github.com/medmaker17/haramblur-system/releases) page, extract it, and run `./bin/haramblur-system`.

### Option 3: Build from Source
```bash
git clone https://github.com/medmaker17/haramblur-system.git
cd haramblur-system
cargo build --release -p native-service
npm ci
npm --workspace=desktop-ui run build
./bin/haramblur-system
```

## Key Features
- **System-Wide & Browser-Independent**: Captures desktop frames via PipeWire + XDG Desktop Portal (Wayland/Hyprland) with `restore_token` persistence. X11 protection is currently disabled because this build has no functioning blur overlay there.
- **Unmodified Offline AI Engine**: Runs `@vladmandic/human` (`blazeface` + `faceres`) and `nsfwjs` (`MobilenetV2`) + TensorFlow.js locally inside a network-locked headless Chromium worker with **WebGL2 GPU acceleration** and **WASM CPU fallback**. All model weights are SHA-256 verified offline.
- **Hybrid Adaptive Localization & IoU+EMA Tracking**: Exact BlazeFace bounding boxes (`age > 20`, configurable padding defaulting to `15%`) and window-aware / overlapping-tile NSFWJS localization with bounded 2×2 refinement and IoU+EMA smoothing.
- **Transparent Click-Through Overlay**: Native Rust Wayland `zwlr_layer_shell_v1` overlay (`Layer::Overlay`, empty `wl_region` input passthrough) with automatic Hyprland `no_screen_share` registration to prevent recursive self-capture.
- **Desktop UI**: Electron + React + TypeScript interface with Dashboard, Detection, Display, Application, and Performance pages, System Tray, global **Hold-to-Peek** & **Pause/Resume** hotkeys, and `en`/`ar`/`tr`/`ur` (with RTL/LTR).

## Documentation
- [Architecture](documentation/ARCHITECTURE.md)
- [Compositor & Platform Limitations](documentation/COMPOSITOR_LIMITATIONS.md)
- [User & Developer Guide](documentation/USER_GUIDE.md)
- [Third-Party Licenses](documentation/THIRD_PARTY_LICENSES.md)

## License
GNU Affero General Public License v3.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)).
