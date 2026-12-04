# HaramBlur System — User & Developer Guide

## Running on Arch Linux + Hyprland
1. Ensure runtime dependencies are installed: `pipewire`, `wireplumber`, `xdg-desktop-portal-hyprland`, `gstreamer`, `gst-plugin-pipewire`, `electron43` (or `electron`).
2. Launch the integrated application:
   ```bash
   ./bin/haramblur-system
   ```
3. On first start of protection, XDG Desktop Portal will prompt once to select your monitor and grant screen capture permission; the `restore_token` is saved locally in `~/.config/haramblur/settings.db` (`0600`).

## Hyprland Global Hotkeys (Hold-to-Peek & Pause/Resume)
To bind the `org.freedesktop.portal.GlobalShortcuts` actions in `~/.config/hypr/hyprland.lua` (or `hyprland.conf`):
- **Hold-to-Peek**: `haramblur-hold-peek` (temporarily hides blur only while held; 10s failsafe auto-restore; detection stays active)
- **Pause/Resume**: `haramblur-pause-resume` (stops capture & clears overlay cleanly)

## Building from Source
```bash
cargo build --release -p native-service
npm --workspace=desktop-ui run build
```
