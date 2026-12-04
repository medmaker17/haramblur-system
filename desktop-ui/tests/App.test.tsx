// HaramBlur System - Desktop UI Unit & RTL Tests
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/App';
import type { AppSettings, ControlResponse, DaemonStatus } from '../src/types';

const mockStatus: DaemonStatus = {
  protection_active: true,
  capturing: true,
  peek_active: false,
  processing_fps: 18.4,
  last_inference_ms: 35.6,
  active_detections: 2,
  captured_frames: 42,
  dropped_frames: 1,
  last_error: null,
  ai_worker: {
    backend: 'humangl',
    webglVendor: 'NVIDIA Corporation',
    webglRenderer: 'ANGLE (NVIDIA GeForce RTX 4060 Ti)',
    modelsLoaded: true,
    offlineLocked: true,
    numTensors: 358,
  },
  models_verified: true,
  verified_model_files: 11,
  system_metrics: {
    cpu_usage_pct: 12.3,
    ram_used_mb: 4200,
    ram_total_mb: 32000,
    gpu_usage_pct: 14,
    gpu_vram_used_mb: 900,
    gpu_vram_total_mb: 8188,
    gpu_name: 'NVIDIA GeForce RTX 4060 Ti',
  },
  compositor: {
    kind: 'hyprland',
    version: '0.57.2',
    self_capture_exclusion_supported: true,
    layer_rule_registered: true,
    warning: null,
  },
  monitors: [
    {
      id: '0',
      name: 'DP-1',
      x: 0,
      y: 0,
      width: 2560,
      height: 1440,
      scale: 1,
      focused: true,
    },
  ],
};

const mockSettings: AppSettings = {
  status: true,
  strictness: 0.5,
  confidence_threshold: 0.25,
  blur_nsfw: true,
  nsfw_categories: { hentai: true, porn: true, sexy: true },
  blur_female: true,
  blur_male: false,
  min_face_age: 20,
  face_box_padding_pct: 15,
  max_faces: 10,
  blurry_start_mode: false,
  blur_images: true,
  blur_videos: true,
  detection_mode: 'balanced',
  blur_style: 'gaussian',
  blur_amount: 20,
  gray: true,
  selected_monitors: [],
  multi_monitor_mode: 'all',
  screen_share_warning_ack: false,
  start_with_system: false,
  hotkey_hold_peek: 'Super+Alt+P',
  hotkey_pause_resume: 'Super+Shift+H',
  excluded_apps: [],
  offline_mode: true,
  language: 'en',
  theme: 'system',
  processing_resolution: '720p',
  frame_interval_ms: 150,
  inference_backend: 'auto',
  performance_profile: 'balanced',
  tracker_iou_threshold: 0.3,
  tracker_ema_alpha: 0.45,
};

describe('HaramBlur Desktop UI', () => {
  beforeEach(() => {
    window.haramblurApi = {
      rpc: vi.fn(async (req): Promise<ControlResponse> => {
        if (req.method === 'get_status') return { type: 'status', data: mockStatus };
        if (req.method === 'get_settings') return { type: 'settings', data: mockSettings };
        if (req.method === 'update_settings') {
          const params = req.params as { settings: AppSettings };
          return { type: 'settings', data: params.settings };
        }
        if (req.method === 'list_windows') return { type: 'windows', data: [] };
        return { type: 'ok' };
      }),
    };
  });

  it('renders live dashboard telemetry and capture indicator', async () => {
    render(<App />);
    await waitFor(() => {
      expect(screen.getByText('Screen Capture Active')).toBeInTheDocument();
    });
    expect(screen.getByText('18.4 FPS')).toBeInTheDocument();
    expect(screen.getAllByText(/RTX 4060 Ti/).length).toBeGreaterThanOrEqual(2);
  });

  it('switches to Arabic RTL layout when language changes', async () => {
    render(<App />);
    await waitFor(() => screen.getByText('Application'));
    fireEvent.click(screen.getByText('Application'));
    const langSelect = await screen.findByLabelText('Language');
    fireEvent.change(langSelect, { target: { value: 'ar' } });
    await waitFor(() => {
      expect(document.documentElement.dir).toBe('rtl');
    });
  });
});
