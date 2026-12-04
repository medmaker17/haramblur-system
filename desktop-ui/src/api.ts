// HaramBlur System - Typed Daemon RPC Client Bridge
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

import type { AppSettings, ControlResponse, DaemonStatus, MonitorInfo, WindowGeometry } from './types';

declare global {
  interface Window {
    haramblurApi?: {
      rpc: (request: Record<string, unknown>) => Promise<ControlResponse>;
    };
  }
}

async function callRpc(req: Record<string, unknown>): Promise<ControlResponse> {
  if (!window.haramblurApi) {
    throw new Error('Daemon IPC bridge unavailable');
  }
  const res = await window.haramblurApi.rpc(req);
  if (res.type === 'error') {
    throw new Error(res.data);
  }
  return res;
}

export async function getStatus(): Promise<DaemonStatus> {
  const res = await callRpc({ method: 'get_status' });
  if (res.type !== 'status') throw new Error('Unexpected response');
  return res.data;
}

export async function startProtection(): Promise<void> {
  await callRpc({ method: 'start_protection' });
}

export async function stopProtection(): Promise<void> {
  await callRpc({ method: 'stop_protection' });
}

export async function getSettings(): Promise<AppSettings> {
  const res = await callRpc({ method: 'get_settings' });
  if (res.type !== 'settings') throw new Error('Unexpected response');
  return res.data;
}

export async function updateSettings(settings: AppSettings): Promise<AppSettings> {
  const res = await callRpc({ method: 'update_settings', params: { settings } });
  if (res.type !== 'settings') throw new Error('Unexpected response');
  return res.data;
}

export async function listMonitors(): Promise<MonitorInfo[]> {
  const res = await callRpc({ method: 'list_monitors' });
  if (res.type !== 'monitors') throw new Error('Unexpected response');
  return res.data;
}

export async function listWindows(): Promise<WindowGeometry[]> {
  const res = await callRpc({ method: 'list_windows' });
  if (res.type !== 'windows') throw new Error('Unexpected response');
  return res.data;
}
