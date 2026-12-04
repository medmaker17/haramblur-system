// HaramBlur System - Platform Abstraction & Linux/Hyprland Integration
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

pub mod autostart;
pub mod hotkeys;
#[cfg(target_os = "linux")]
pub mod hyprland;
pub mod metrics;
#[cfg(target_os = "windows")]
pub mod windows;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("platform I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("platform JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("compositor command failed: {0}")]
    Command(String),
    #[error("unsupported platform operation: {0}")]
    Unsupported(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompositorKind {
    Hyprland,
    WaylandOther,
    X11,
    Windows,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub focused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowGeometry {
    pub id: String,
    pub app_id: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub monitor_id: String,
    pub pid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompositorEvent {
    ConfigReloaded,
    WindowLayoutChanged,
    MonitorChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompositorStatus {
    pub kind: CompositorKind,
    pub version: String,
    pub self_capture_exclusion_supported: bool,
    pub layer_rule_registered: bool,
    pub warning: Option<String>,
}

pub fn detect_compositor() -> CompositorKind {
    #[cfg(target_os = "windows")]
    {
        return CompositorKind::Windows;
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            return CompositorKind::Hyprland;
        }
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").ok().as_deref() == Some("wayland")
        {
            return CompositorKind::WaylandOther;
        }
        if std::env::var_os("DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").ok().as_deref() == Some("x11")
        {
            return CompositorKind::X11;
        }
        CompositorKind::Unknown
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        CompositorKind::Unknown
    }
}
