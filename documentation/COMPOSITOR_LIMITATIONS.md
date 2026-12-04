# Compositor & Platform Compatibility Matrix

| Platform / Compositor | Capture | Click-Through Overlay | Self-Capture Exclusion | Status |
|---|---|---|---|---|
| **Arch Linux + Hyprland (0.57.2+)** | PipeWire via XDG Desktop Portal (`restore_token`) | Native `zwlr_layer_shell_v1` (`Layer::Overlay`, empty `wl_region`) | `no_screen_share = true` via `hyprctl eval` + `configreloaded` re-apply | **Primary Target — Live Tested** |
| **Other Wayland (GNOME, KDE, Sway)** | PipeWire via XDG Desktop Portal | `zwlr_layer_shell_v1` (Sway/wlroots) or unsupported (GNOME) | **No standard Wayland protocol** — recursive blur feedback may occur | **Unsupported / Experimental** |
| **Linux X11** | `x11rb` `GetImage` | `x11rb` `override_redirect` + `XFixes` | Root `GetImage` can observe overlay | **Fallback** |
| **Windows 10 / 11** | `Windows.Graphics.Capture` (module stubbed) | `WS_EX_LAYERED \| WS_EX_TRANSPARENT \| WS_EX_TOPMOST` (module stubbed) | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | **Secondary Target (Phase 8)** |

## Important Screen-Sharing Caveat
On Hyprland, `no_screen_share = true` omits the `haramblur-overlay` layer surface from **all** screen captures — including external apps like OBS, Discord, and Zoom. Remote viewers in a screen share will see the unblurred desktop. Do not rely on HaramBlur System to censor an active screen broadcast.
