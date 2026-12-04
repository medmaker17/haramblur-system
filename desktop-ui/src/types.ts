// HaramBlur System - Desktop UI Types
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

export type DetectionMode = 'balanced' | 'strict' | 'custom';
export type BlurStyle = 'gaussian' | 'pixelation';
export type MultiMonitorMode = 'all' | 'primary_only' | 'selected';
export type Language = 'en' | 'ar' | 'tr' | 'ur';
export type Theme = 'system' | 'light' | 'dark';
export type ProcessingResolution = '540p' | '720p' | '1080p';
export type InferenceBackend = 'auto' | 'webgl2' | 'wasm';
export type PerformanceProfile = 'eco' | 'balanced' | 'high_accuracy';

export interface NsfwCategoryToggles {
  hentai: boolean;
  porn: boolean;
  sexy: boolean;
}

export interface AppSettings {
  status: boolean;
  strictness: number;
  confidence_threshold: number;
  blur_nsfw: boolean;
  nsfw_categories: NsfwCategoryToggles;
  blur_female: boolean;
  blur_male: boolean;
  min_face_age: number;
  face_box_padding_pct: number;
  max_faces: number;
  blurry_start_mode: boolean;
  blur_images: boolean;
  blur_videos: boolean;
  detection_mode: DetectionMode;
  blur_style: BlurStyle;
  blur_amount: number;
  gray: boolean;
  selected_monitors: string[];
  multi_monitor_mode: MultiMonitorMode;
  screen_share_warning_ack: boolean;
  start_with_system: boolean;
  hotkey_hold_peek: string;
  hotkey_pause_resume: string;
  excluded_apps: string[];
  offline_mode: boolean;
  language: Language;
  theme: Theme;
  processing_resolution: ProcessingResolution;
  frame_interval_ms: number;
  inference_backend: InferenceBackend;
  performance_profile: PerformanceProfile;
  tracker_iou_threshold: number;
  tracker_ema_alpha: number;
}

export interface MonitorInfo {
  id: string;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  focused: boolean;
}

export interface WindowGeometry {
  id: string;
  app_id: string;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  monitor_id: string;
  pid: number;
}

export interface DaemonStatus {
  protection_active: boolean;
  capturing: boolean;
  peek_active: boolean;
  processing_fps: number;
  last_inference_ms: number;
  active_detections: number;
  captured_frames: number;
  dropped_frames: number;
  last_error: string | null;
  ai_worker: {
    backend: string;
    webglVendor: string | null;
    webglRenderer: string | null;
    modelsLoaded: boolean;
    offlineLocked: boolean;
    numTensors: number;
  } | null;
  models_verified: boolean;
  verified_model_files: number;
  system_metrics: {
    cpu_usage_pct: number;
    ram_used_mb: number;
    ram_total_mb: number;
    gpu_usage_pct: number | null;
    gpu_vram_used_mb: number | null;
    gpu_vram_total_mb: number | null;
    gpu_name: string | null;
  };
  compositor: {
    kind: string;
    version: string;
    self_capture_exclusion_supported: boolean;
    layer_rule_registered: boolean;
    warning: string | null;
  };
  monitors: MonitorInfo[];
}

export type ControlResponse =
  | { type: 'status'; data: DaemonStatus }
  | { type: 'settings'; data: AppSettings }
  | { type: 'monitors'; data: MonitorInfo[] }
  | { type: 'windows'; data: WindowGeometry[] }
  | { type: 'ok' }
  | { type: 'error'; data: string };
