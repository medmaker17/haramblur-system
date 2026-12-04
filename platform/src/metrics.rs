// HaramBlur System - System CPU, RAM & GPU Telemetry
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use serde::{Deserialize, Serialize};
use std::process::Command;
use sysinfo::System;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SystemMetrics {
    pub cpu_usage_pct: f32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub gpu_usage_pct: Option<f32>,
    pub gpu_vram_used_mb: Option<u64>,
    pub gpu_vram_total_mb: Option<u64>,
    pub gpu_name: Option<String>,
}

pub struct MetricsSampler {
    sys: System,
}

impl Default for MetricsSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl MetricsSampler {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        Self { sys }
    }

    pub fn sample(&mut self) -> SystemMetrics {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let cpu_usage_pct = self.sys.global_cpu_usage();
        let ram_used_mb = self.sys.used_memory() / (1024 * 1024);
        let ram_total_mb = self.sys.total_memory() / (1024 * 1024);

        let (gpu_usage_pct, gpu_vram_used_mb, gpu_vram_total_mb, gpu_name) = query_nvidia_smi();

        SystemMetrics {
            cpu_usage_pct,
            ram_used_mb,
            ram_total_mb,
            gpu_usage_pct,
            gpu_vram_used_mb,
            gpu_vram_total_mb,
            gpu_name,
        }
    }
}

fn query_nvidia_smi() -> (Option<f32>, Option<u64>, Option<u64>, Option<String>) {
    let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=utilization.gpu,memory.used,memory.total,name",
            "--format=csv,noheader,nounits",
        ])
        .output()
    else {
        return (None, None, None, None);
    };
    if !out.status.success() {
        return (None, None, None, None);
    }
    let line = String::from_utf8_lossy(&out.stdout);
    let first = line.lines().next().unwrap_or("").trim();
    let parts: Vec<&str> = first.split(',').map(|s| s.trim()).collect();
    if parts.len() < 4 {
        return (None, None, None, None);
    }
    (
        parts[0].parse::<f32>().ok(),
        parts[1].parse::<u64>().ok(),
        parts[2].parse::<u64>().ok(),
        Some(parts[3].to_string()),
    )
}
