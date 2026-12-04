// HaramBlur System - Daemon Control & Telemetry JSON-RPC Types
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::ipc_client::WorkerHealthInfo;
use platform::metrics::SystemMetrics;
use platform::{CompositorStatus, MonitorInfo, WindowGeometry};
use serde::{Deserialize, Serialize};
use settings::AppSettings;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub protection_active: bool,
    pub capturing: bool,
    pub peek_active: bool,
    pub processing_fps: f32,
    pub last_inference_ms: f64,
    pub active_detections: usize,
    pub captured_frames: u64,
    pub dropped_frames: u64,
    pub last_error: Option<String>,
    pub ai_worker: Option<WorkerHealthInfo>,
    pub models_verified: bool,
    pub verified_model_files: usize,
    pub system_metrics: SystemMetrics,
    pub compositor: CompositorStatus,
    pub monitors: Vec<MonitorInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum ControlRequest {
    GetStatus,
    StartProtection,
    StopProtection,
    SetPeek { active: bool },
    GetSettings,
    UpdateSettings { settings: AppSettings },
    ListMonitors,
    ListWindows,
    Shutdown,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum ControlResponse {
    Status(DaemonStatus),
    Settings(AppSettings),
    Monitors(Vec<MonitorInfo>),
    Windows(Vec<WindowGeometry>),
    Ok,
    Error(String),
}
