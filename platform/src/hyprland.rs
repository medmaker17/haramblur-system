// HaramBlur System - Hyprland IPC, Monitors, Windows, Layer Rules & Socket2 Events
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::{CompositorEvent, CompositorKind, CompositorStatus, MonitorInfo, PlatformError, WindowGeometry};
use serde::Deserialize;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::UnixStream as TokioUnixStream;
use tokio::sync::mpsc;

pub const OVERLAY_NAMESPACE: &str = "haramblur-overlay";

fn hypr_socket_dir() -> Option<PathBuf> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let runtime = std::env::var("XDG_RUNTIME_DIR").ok()?;
    Some(PathBuf::from(runtime).join("hypr").join(sig))
}

pub fn send_hypr_command(cmd: &str) -> Result<String, PlatformError> {
    let dir = hypr_socket_dir()
        .ok_or_else(|| PlatformError::Unsupported("HYPRLAND_INSTANCE_SIGNATURE not set".into()))?;
    let sock = dir.join(".socket.sock");
    let mut stream = UnixStream::connect(&sock)?;
    stream.write_all(cmd.as_bytes())?;
    stream.flush()?;
    let mut resp = String::new();
    stream.read_to_string(&mut resp)?;
    Ok(resp)
}

#[derive(Debug, Deserialize)]
struct HyprMonitorRaw {
    id: i64,
    name: String,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    scale: f64,
    focused: bool,
    #[serde(rename = "activeWorkspace")]
    active_workspace: HyprWorkspaceRef,
}

#[derive(Debug, Deserialize)]
struct HyprWorkspaceRef {
    id: i64,
}

#[derive(Debug, Deserialize)]
struct HyprClientRaw {
    address: String,
    mapped: bool,
    hidden: bool,
    at: [i32; 2],
    size: [i32; 2],
    workspace: HyprWorkspaceRef,
    class: String,
    #[serde(rename = "initialClass")]
    initial_class: String,
    title: String,
    monitor: i64,
    pid: u32,
}

#[derive(Debug, Deserialize)]
struct HyprVersionRaw {
    #[serde(default)]
    version: String,
    #[serde(default)]
    tag: String,
}

pub fn parse_monitors_json(raw: &str) -> Result<(Vec<MonitorInfo>, HashSet<i64>), PlatformError> {
    let parsed: Vec<HyprMonitorRaw> = serde_json::from_str(raw)?;
    let mut active_workspaces = HashSet::new();
    let monitors = parsed
        .into_iter()
        .map(|m| {
            active_workspaces.insert(m.active_workspace.id);
            MonitorInfo {
                id: m.id.to_string(),
                name: m.name,
                x: m.x,
                y: m.y,
                width: m.width,
                height: m.height,
                scale: m.scale,
                focused: m.focused,
            }
        })
        .collect();
    Ok((monitors, active_workspaces))
}

pub fn parse_visible_clients_json(
    raw: &str,
    active_workspaces: &HashSet<i64>,
) -> Result<Vec<WindowGeometry>, PlatformError> {
    let clients: Vec<HyprClientRaw> = serde_json::from_str(raw)?;
    Ok(clients
        .into_iter()
        .filter(|c| {
            c.mapped
                && !c.hidden
                && c.size[0] > 0
                && c.size[1] > 0
                && (active_workspaces.is_empty() || active_workspaces.contains(&c.workspace.id))
        })
        .map(|c| {
            let app_id = if !c.class.is_empty() {
                c.class
            } else {
                c.initial_class
            };
            WindowGeometry {
                id: c.address,
                app_id,
                title: c.title,
                x: c.at[0],
                y: c.at[1],
                width: c.size[0].max(0) as u32,
                height: c.size[1].max(0) as u32,
                monitor_id: c.monitor.to_string(),
                pid: c.pid,
            }
        })
        .collect())
}

pub fn list_monitors() -> Result<Vec<MonitorInfo>, PlatformError> {
    let raw = send_hypr_command("j/monitors")?;
    let (monitors, _) = parse_monitors_json(&raw)?;
    Ok(monitors)
}

pub fn list_visible_windows() -> Result<Vec<WindowGeometry>, PlatformError> {
    let mon_raw = send_hypr_command("j/monitors")?;
    let (_, active_ws) = parse_monitors_json(&mon_raw)?;
    let cli_raw = send_hypr_command("j/clients")?;
    parse_visible_clients_json(&cli_raw, &active_ws)
}

pub fn hyprland_version() -> String {
    if let Ok(raw) = send_hypr_command("j/version") {
        if let Ok(v) = serde_json::from_str::<HyprVersionRaw>(&raw) {
            if !v.version.is_empty() {
                return v.version;
            }
            if !v.tag.is_empty() {
                return v.tag;
            }
        }
    }
    "unknown".to_string()
}

/// Registers `no_screen_share = true` and `no_anim = true` for the `haramblur-overlay`
/// layer surface so PipeWire/XDG Portal capture omits the blur overlay (zero recursive loop).
/// Uses Lua `hyprctl eval` on Hyprland >= 0.57 and falls back to legacy `keyword layerrule`.
pub fn register_overlay_layer_rules(namespace: &str) -> Result<(), PlatformError> {
    let lua = format!(
        "hl.layer_rule({{ name = \"{namespace}\", match = {{ namespace = \"^{namespace}$\" }}, no_screen_share = true, no_anim = true }})"
    );
    let out = Command::new("hyprctl").args(["eval", &lua]).output();
    if let Ok(res) = out {
        let stdout = String::from_utf8_lossy(&res.stdout);
        if res.status.success() && !stdout.contains("err") {
            return Ok(());
        }
    }

    // Legacy (<0.57 hyprlang) fallback
    let r1 = send_hypr_command(&format!("keyword layerrule no_screen_share, ^{namespace}$"))?;
    let r2 = send_hypr_command(&format!("keyword layerrule no_anim, ^{namespace}$"))?;
    if r1.trim() == "ok" && r2.trim() == "ok" {
        return Ok(());
    }
    Err(PlatformError::Command(format!(
        "failed to register Hyprland layer rule for {namespace}: {r1} / {r2}"
    )))
}

pub fn query_compositor_status(layer_rule_registered: bool) -> CompositorStatus {
    CompositorStatus {
        kind: CompositorKind::Hyprland,
        version: hyprland_version(),
        self_capture_exclusion_supported: true,
        layer_rule_registered,
        warning: Some(
            "Screen-share notice: Hyprland no_screen_share excludes the blur overlay from all screen captures, including OBS/Discord/Zoom.".to_string()
        ),
    }
}

pub fn parse_socket2_event(line: &str) -> Option<CompositorEvent> {
    let event = line.split(">>").next()?.trim();
    match event {
        "configreloaded" => Some(CompositorEvent::ConfigReloaded),
        "openwindow" | "closewindow" | "movewindow" | "workspace" | "workspacev2"
        | "activewindow" | "fullscreen" => Some(CompositorEvent::WindowLayoutChanged),
        "monitoradded" | "monitorremoved" => Some(CompositorEvent::MonitorChanged),
        _ => None,
    }
}

pub fn spawn_socket2_watcher() -> Option<mpsc::Receiver<CompositorEvent>> {
    let dir = hypr_socket_dir()?;
    let sock = dir.join(".socket2.sock");
    let (tx, rx) = mpsc::channel(64);
    tokio::spawn(async move {
        let Ok(stream) = TokioUnixStream::connect(&sock).await else {
            return;
        };
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(ev) = parse_socket2_event(&line) {
                if tx.send(ev).await.is_err() {
                    break;
                }
            }
        }
    });
    Some(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hyprland_monitors_and_visible_clients() {
        let mon_json = r#"[{"id":0,"name":"DP-1","width":2560,"height":1440,"x":0,"y":0,"scale":1.0,"focused":true,"activeWorkspace":{"id":1,"name":"1"}}]"#;
        let (mons, ws) = parse_monitors_json(mon_json).unwrap();
        assert_eq!(mons.len(), 1);
        assert_eq!(mons[0].name, "DP-1");
        assert!(ws.contains(&1));

        let cli_json = r#"[
            {"address":"0x1","mapped":true,"hidden":false,"at":[100,50],"size":[1200,800],"workspace":{"id":1},"class":"firefox","initialClass":"firefox","title":"Docs","monitor":0,"pid":123},
            {"address":"0x2","mapped":true,"hidden":false,"at":[0,0],"size":[800,600],"workspace":{"id":2},"class":"kitty","initialClass":"kitty","title":"HiddenWS","monitor":0,"pid":124}
        ]"#;
        let wins = parse_visible_clients_json(cli_json, &ws).unwrap();
        assert_eq!(wins.len(), 1);
        assert_eq!(wins[0].app_id, "firefox");
    }

    #[test]
    fn parses_socket2_events() {
        assert_eq!(
            parse_socket2_event("configreloaded>>"),
            Some(CompositorEvent::ConfigReloaded)
        );
        assert_eq!(
            parse_socket2_event("closewindow>>0x55a"),
            Some(CompositorEvent::WindowLayoutChanged)
        );
        assert_eq!(
            parse_socket2_event("monitoradded>>DP-2"),
            Some(CompositorEvent::MonitorChanged)
        );
        assert_eq!(parse_socket2_event("unknown>>foo"), None);
    }
}
