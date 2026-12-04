// HaramBlur System - Main React Desktop Application
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

import React, { useEffect, useState } from 'react';
import {
  Activity,
  Cpu,
  Eye,
  Gauge,
  Monitor,
  Settings as SettingsIcon,
  Shield,
  ShieldOff,
  Sliders,
} from 'lucide-react';
import {
  getSettings,
  getStatus,
  listWindows,
  startProtection,
  stopProtection,
  updateSettings,
} from './api';
import { TRANSLATIONS } from './i18n';
import type { AppSettings, DaemonStatus, Language, WindowGeometry } from './types';

type Tab = 'dashboard' | 'detection' | 'display' | 'application' | 'performance';

export function App() {
  const [tab, setTab] = useState<Tab>('dashboard');
  const [status, setStatus] = useState<DaemonStatus | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [windows, setWindows] = useState<WindowGeometry[]>([]);
  const [newExcluded, setNewExcluded] = useState('');
  const [dismissNotice, setDismissNotice] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const lang: Language = settings?.language ?? 'en';
  const t = TRANSLATIONS[lang];

  useEffect(() => {
    document.documentElement.dir = t.dir;
    document.documentElement.lang = lang;
  }, [t.dir, lang]);

  useEffect(() => {
    const theme = settings?.theme ?? 'system';
    const resolved =
      theme === 'system'
        ? window.matchMedia?.('(prefers-color-scheme: dark)').matches
          ? 'dark'
          : 'light'
        : theme;
    document.documentElement.setAttribute('data-theme', resolved);
  }, [settings?.theme]);

  useEffect(() => {
    let mounted = true;
    const load = async () => {
      try {
        const [st, cfg] = await Promise.all([getStatus(), getSettings()]);
        if (mounted) {
          setStatus(st);
          setSettings(cfg);
          setError(null);
        }
      } catch (err) {
        if (mounted) setError(err instanceof Error ? err.message : String(err));
      }
    };
    load();
    const timer = setInterval(load, 1000);
    return () => {
      mounted = false;
      clearInterval(timer);
    };
  }, []);

  const patchSettings = async (partial: Partial<AppSettings>) => {
    if (!settings) return;
    const next = { ...settings, ...partial };
    setSettings(next);
    try {
      const saved = await updateSettings(next);
      setSettings(saved);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const toggleProtection = async () => {
    try {
      if (status?.protection_active) {
        await stopProtection();
      } else {
        await startProtection();
      }
      setStatus(await getStatus());
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="layout">
      <aside className="sidebar">
        <div className="brand">
          <Shield size={20} />
          <span>{t.appTitle}</span>
        </div>
        <button
          className={`nav-btn ${tab === 'dashboard' ? 'active' : ''}`}
          onClick={() => setTab('dashboard')}
        >
          <Activity size={16} /> {t.navDashboard}
        </button>
        <button
          className={`nav-btn ${tab === 'detection' ? 'active' : ''}`}
          onClick={() => setTab('detection')}
        >
          <Sliders size={16} /> {t.navDetection}
        </button>
        <button
          className={`nav-btn ${tab === 'display' ? 'active' : ''}`}
          onClick={() => setTab('display')}
        >
          <Monitor size={16} /> {t.navDisplay}
        </button>
        <button
          className={`nav-btn ${tab === 'application' ? 'active' : ''}`}
          onClick={async () => {
            setTab('application');
            try {
              setWindows(await listWindows());
            } catch {
              // ignore
            }
          }}
        >
          <SettingsIcon size={16} /> {t.navApp}
        </button>
        <button
          className={`nav-btn ${tab === 'performance' ? 'active' : ''}`}
          onClick={() => setTab('performance')}
        >
          <Gauge size={16} /> {t.navPerformance}
        </button>
      </aside>

      <div className="main">
        <header className="topbar">
          <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
            <span className={`pill ${status?.capturing ? 'live' : ''}`}>
              <Eye size={14} />
              {status?.capturing ? t.capturingActive : t.captureStopped}
            </span>
            {status?.peek_active && <span className="pill warn">{t.peekActive}</span>}
          </div>
          <button
            className={`btn ${status?.protection_active ? 'danger' : 'primary'}`}
            onClick={toggleProtection}
          >
            {status?.protection_active ? (
              <>
                <ShieldOff size={14} style={{ marginInlineEnd: 6 }} />
                {t.stopProtection}
              </>
            ) : (
              <>
                <Shield size={14} style={{ marginInlineEnd: 6 }} />
                {t.startProtection}
              </>
            )}
          </button>
        </header>

        <main className="content">
          {(error || status?.last_error) && (
            <div className="card" style={{ borderColor: 'var(--danger)' }}>
              <strong>Daemon / Capture Notice:</strong> {error ?? status?.last_error}
            </div>
          )}

          {tab === 'dashboard' && status && (
            <>
              <div className="grid-cards">
                <div className="card">
                  <h3>{t.protectionActive}</h3>
                  <div className="metric-val">
                    {status.protection_active ? t.protectionActive : t.protectionPaused}
                  </div>
                </div>
                <div className="card">
                  <h3>{t.processingFps}</h3>
                  <div className="metric-val">{status.processing_fps.toFixed(1)} FPS</div>
                </div>
                <div className="card">
                  <h3>{t.activeDetections}</h3>
                  <div className="metric-val">{status.active_detections}</div>
                </div>
                <div className="card">
                  <h3>{t.droppedFrames}</h3>
                  <div className="metric-val">
                    {status.captured_frames} / {status.dropped_frames}
                  </div>
                </div>
              </div>

              <div className="grid-cards">
                <div className="card">
                  <h3>{t.cpuUsage}</h3>
                  <div className="metric-val">{status.system_metrics.cpu_usage_pct.toFixed(1)}%</div>
                </div>
                <div className="card">
                  <h3>{t.ramUsage}</h3>
                  <div className="metric-val">
                    {status.system_metrics.ram_used_mb} / {status.system_metrics.ram_total_mb} MB
                  </div>
                </div>
                <div className="card">
                  <h3>{t.gpuUsage}</h3>
                  <div className="metric-val">
                    {status.system_metrics.gpu_usage_pct !== null
                      ? `${status.system_metrics.gpu_usage_pct.toFixed(0)}%`
                      : 'N/A'}
                  </div>
                  <small>{status.system_metrics.gpu_name ?? 'No NVIDIA GPU reported'}</small>
                </div>
              </div>

              <div className="card">
                <h3>
                  <Cpu size={14} style={{ marginInlineEnd: 6 }} />
                  {t.aiEngine}
                </h3>
                <div className="row">
                  <span>Backend</span>
                  <strong>{status.ai_worker?.backend ?? 'Disconnected'}</strong>
                </div>
                <div className="row">
                  <span>Renderer</span>
                  <strong>{status.ai_worker?.webglRenderer ?? 'WASM CPU'}</strong>
                </div>
                <div className="row">
                  <span>Offline Model Integrity</span>
                  <strong>
                    {status.models_verified
                      ? `Verified (${status.verified_model_files} files, 100% offline)`
                      : 'Unverified'}
                  </strong>
                </div>
                <div className="row">
                  <span>Compositor</span>
                  <strong>
                    {status.compositor.kind} ({status.compositor.version})
                  </strong>
                </div>
              </div>

              {status.compositor.warning && !dismissNotice && (
                <div
                  className="card"
                  style={{
                    background: 'var(--surface-alt)',
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    gap: 12,
                    fontSize: 13,
                  }}
                >
                  <span>{status.compositor.warning}</span>
                  <button className="btn" onClick={() => setDismissNotice(true)}>
                    OK
                  </button>
                </div>
              )}
            </>
          )}

          {tab === 'detection' && settings && (
            <div className="card">
              <h3>{t.detectionCategories}</h3>
              <div className="row">
                <span>{t.blurNsfw}</span>
                <input
                  type="checkbox"
                  checked={settings.blur_nsfw}
                  onChange={(e) => patchSettings({ blur_nsfw: e.target.checked })}
                />
              </div>
              <div className="row">
                <span>NSFW Categories (Hentai / Porn / Sexy)</span>
                <div style={{ display: 'flex', gap: 12 }}>
                  {(['hentai', 'porn', 'sexy'] as const).map((cat) => (
                    <label key={cat} style={{ display: 'flex', gap: 4, alignItems: 'center' }}>
                      <input
                        type="checkbox"
                        checked={settings.nsfw_categories[cat]}
                        onChange={(e) =>
                          patchSettings({
                            nsfw_categories: {
                              ...settings.nsfw_categories,
                              [cat]: e.target.checked,
                            },
                          })
                        }
                      />
                      {cat}
                    </label>
                  ))}
                </div>
              </div>
              <div className="row">
                <span>{t.blurFemale}</span>
                <input
                  type="checkbox"
                  checked={settings.blur_female}
                  onChange={(e) => patchSettings({ blur_female: e.target.checked })}
                />
              </div>
              <div className="row">
                <span>{t.blurMale}</span>
                <input
                  type="checkbox"
                  checked={settings.blur_male}
                  onChange={(e) => patchSettings({ blur_male: e.target.checked })}
                />
              </div>
              <div className="row">
                <span>{t.minFaceAge} ({settings.min_face_age})</span>
                <input
                  type="range"
                  min={0}
                  max={30}
                  value={settings.min_face_age}
                  onChange={(e) => patchSettings({ min_face_age: Number(e.target.value) })}
                />
              </div>
              <div className="row">
                <span>{t.facePadding} ({settings.face_box_padding_pct}%)</span>
                <input
                  type="range"
                  min={0}
                  max={50}
                  value={settings.face_box_padding_pct}
                  onChange={(e) => patchSettings({ face_box_padding_pct: Number(e.target.value) })}
                />
              </div>
              <div className="row">
                <span>{t.strictness} ({settings.strictness.toFixed(1)})</span>
                <input
                  type="range"
                  min={0.1}
                  max={1.0}
                  step={0.1}
                  value={settings.strictness}
                  onChange={(e) => patchSettings({ strictness: Number(e.target.value) })}
                />
              </div>
              <div className="row">
                <span>{t.confidenceThreshold} ({settings.confidence_threshold.toFixed(2)})</span>
                <input
                  type="range"
                  min={0.1}
                  max={0.9}
                  step={0.05}
                  value={settings.confidence_threshold}
                  onChange={(e) => patchSettings({ confidence_threshold: Number(e.target.value) })}
                />
              </div>
              <div className="row">
                <span>{t.blurIntensity} ({settings.blur_amount}px)</span>
                <input
                  type="range"
                  min={10}
                  max={30}
                  value={settings.blur_amount}
                  onChange={(e) => patchSettings({ blur_amount: Number(e.target.value) })}
                />
              </div>
              <div className="row">
                <span>{t.grayscaleToggle}</span>
                <input
                  type="checkbox"
                  checked={settings.gray}
                  onChange={(e) => patchSettings({ gray: e.target.checked })}
                />
              </div>
              <div className="row">
                <span>{t.detectionMode}</span>
                <select
                  value={settings.detection_mode}
                  onChange={(e) =>
                    patchSettings({ detection_mode: e.target.value as AppSettings['detection_mode'] })
                  }
                >
                  <option value="balanced">Balanced</option>
                  <option value="strict">Strict</option>
                  <option value="custom">Custom</option>
                </select>
              </div>
            </div>
          )}

          {tab === 'display' && settings && (
            <div className="card">
              <h3>{t.navDisplay}</h3>
              <div className="row">
                <span>{t.blurStyle}</span>
                <select
                  value={settings.blur_style}
                  onChange={(e) =>
                    patchSettings({ blur_style: e.target.value as AppSettings['blur_style'] })
                  }
                >
                  <option value="gaussian">{t.gaussian}</option>
                  <option value="pixelation">{t.pixelation}</option>
                </select>
              </div>
              <div className="row">
                <span>{t.multiMonitorMode}</span>
                <select
                  value={settings.multi_monitor_mode}
                  onChange={(e) =>
                    patchSettings({
                      multi_monitor_mode: e.target.value as AppSettings['multi_monitor_mode'],
                    })
                  }
                >
                  <option value="all">All Monitors</option>
                  <option value="primary_only">Primary Only</option>
                  <option value="selected">Selected</option>
                </select>
              </div>
              <div className="row">
                <span>{t.monitorSelection}</span>
                <div>
                  {(status?.monitors ?? []).map((m) => (
                    <div key={m.id}>
                      {m.name} ({m.width}×{m.height} @ {m.scale}x)
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}

          {tab === 'application' && settings && (
            <div className="card">
              <h3>{t.navApp}</h3>
              <div className="row">
                <span>{t.startWithSystem}</span>
                <input
                  type="checkbox"
                  checked={settings.start_with_system}
                  onChange={(e) => patchSettings({ start_with_system: e.target.checked })}
                />
              </div>
              <div className="row">
                <span>{t.holdToPeekHotkey}</span>
                <input
                  type="text"
                  value={settings.hotkey_hold_peek}
                  onChange={(e) => patchSettings({ hotkey_hold_peek: e.target.value })}
                />
              </div>
              <div className="row">
                <span>{t.pauseResumeHotkey}</span>
                <input
                  type="text"
                  value={settings.hotkey_pause_resume}
                  onChange={(e) => patchSettings({ hotkey_pause_resume: e.target.value })}
                />
              </div>
              <div className="row">
                <span>{t.offlineMode}</span>
                <strong>{settings.offline_mode ? 'Enabled (Zero Cloud)' : 'Off'}</strong>
              </div>
              <div className="row">
                <span>{t.languageLabel}</span>
                <select
                  aria-label={t.languageLabel}
                  value={settings.language}
                  onChange={(e) => patchSettings({ language: e.target.value as Language })}
                >
                  <option value="en">English</option>
                  <option value="ar">العربية</option>
                  <option value="tr">Türkçe</option>
                  <option value="ur">اردو</option>
                </select>
              </div>
              <div className="row">
                <span>{t.themeLabel}</span>
                <select
                  value={settings.theme}
                  onChange={(e) =>
                    patchSettings({ theme: e.target.value as AppSettings['theme'] })
                  }
                >
                  <option value="system">System</option>
                  <option value="light">Light</option>
                  <option value="dark">Dark</option>
                </select>
              </div>
              <div className="row">
                <span>{t.excludedApps}</span>
                <div style={{ display: 'flex', gap: 8 }}>
                  <input
                    type="text"
                    placeholder={t.addExcludedApp}
                    value={newExcluded}
                    onChange={(e) => setNewExcluded(e.target.value)}
                  />
                  <button
                    className="btn"
                    onClick={() => {
                      if (!newExcluded.trim()) return;
                      patchSettings({
                        excluded_apps: [...settings.excluded_apps, newExcluded.trim()],
                      });
                      setNewExcluded('');
                    }}
                  >
                    Add
                  </button>
                </div>
              </div>
              {windows.length > 0 && (
                <div style={{ marginTop: 8, fontSize: 12, color: 'var(--text-muted)' }}>
                  Active windows: {windows.map((w) => w.app_id).join(', ')}
                </div>
              )}
            </div>
          )}

          {tab === 'performance' && settings && (
            <div className="card">
              <h3>{t.navPerformance}</h3>
              <div className="row">
                <span>{t.processingResolution}</span>
                <select
                  value={settings.processing_resolution}
                  onChange={(e) =>
                    patchSettings({
                      processing_resolution: e.target
                        .value as AppSettings['processing_resolution'],
                    })
                  }
                >
                  <option value="540p">540p (Fastest)</option>
                  <option value="720p">720p (Balanced)</option>
                  <option value="1080p">1080p (High Accuracy)</option>
                </select>
              </div>
              <div className="row">
                <span>{t.frameInterval} ({settings.frame_interval_ms} ms)</span>
                <input
                  type="range"
                  min={33}
                  max={1000}
                  step={10}
                  value={settings.frame_interval_ms}
                  onChange={(e) => patchSettings({ frame_interval_ms: Number(e.target.value) })}
                />
              </div>
              <div className="row">
                <span>{t.backendLabel}</span>
                <select
                  value={settings.inference_backend}
                  onChange={(e) =>
                    patchSettings({
                      inference_backend: e.target.value as AppSettings['inference_backend'],
                    })
                  }
                >
                  <option value="auto">Auto (WebGL2 GPU → WASM)</option>
                  <option value="webgl2">WebGL2 GPU</option>
                  <option value="wasm">WASM CPU</option>
                </select>
              </div>
              <div className="row">
                <span>{t.performanceProfile}</span>
                <select
                  value={settings.performance_profile}
                  onChange={(e) =>
                    patchSettings({
                      performance_profile: e.target.value as AppSettings['performance_profile'],
                    })
                  }
                >
                  <option value="eco">Eco</option>
                  <option value="balanced">Balanced</option>
                  <option value="high_accuracy">High Accuracy</option>
                </select>
              </div>
            </div>
          )}
        </main>
      </div>
    </div>
  );
}
