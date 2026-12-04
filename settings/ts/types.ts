// HaramBlur System - Shared TypeScript Settings Types (mirrors settings/src/lib.rs)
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
