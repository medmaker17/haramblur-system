// HaramBlur System - Native Service Daemon (`haramblur-daemon`)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use blur_engine::{
    enforce_non_fullscreen_cap, filter_excluded_windows, generate_candidate_crops,
    subdivide_crop_2x2, BlurMode, BlurParams, BoundingBox, DetectionRegion,
    ImageProcessor, IouEmaTracker, LogicalCoordMapper, RegionKind, SimdImageProcessor,
    TrackerConfig,
};
use capture::queue::BoundedFrameQueue;
use capture::{CaptureState, ScreenCapture};
use model_manager::ModelManager;
use native_service::control::{ControlRequest, ControlResponse, DaemonStatus};
use native_service::ipc_client::{CropRegion, DetectionConfig, DetectionIpcClient, NsfwCategoryToggles};
use overlay::{BlurOverlay, OverlayPatch, OverlayRect};
use platform::hotkeys::{start_global_hotkeys, HotkeyEvent};
use platform::metrics::MetricsSampler;
use platform::{detect_compositor, CompositorEvent, CompositorKind, CompositorStatus, MonitorInfo, WindowGeometry};
use settings::{AppSettings, BlurStyle, InferenceBackend, ProcessingResolution, SettingsStore};
use std::fs;
use std::io::{BufRead, BufReader as StdBufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tracing::{error, info, warn};

fn resolve_repo_or_app_root() -> PathBuf {
    if let Ok(p) = std::env::var("HARAMBLUR_APP_ROOT") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            if dir.join("model-manager").is_dir() {
                return dir.to_path_buf();
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

fn resolve_runtime_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("HARAMBLUR_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        return PathBuf::from(xdg).join("haramblur");
    }
    std::env::temp_dir().join(format!("haramblur-{}", std::process::id()))
}

fn resolve_settings_db_path() -> PathBuf {
    if let Ok(p) = std::env::var("HARAMBLUR_SETTINGS_DB") {
        return PathBuf::from(p);
    }
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    cfg.join("haramblur").join("settings.db")
}

fn resolve_electron_bin() -> String {
    if let Ok(bin) = std::env::var("HARAMBLUR_ELECTRON_BIN") {
        return bin;
    }
    for cand in ["/usr/bin/electron43", "/usr/bin/electron42", "/usr/bin/electron"] {
        if Path::new(cand).exists() {
            return cand.to_string();
        }
    }
    "electron".to_string()
}

fn spawn_ai_worker(
    app_root: &Path,
    socket_path: &Path,
    backend: InferenceBackend,
) -> Result<Child, String> {
    if socket_path.exists() {
        let _ = fs::remove_file(socket_path);
    }
    let worker_script = app_root.join("detection/src/electron-worker/main.cjs");
    if !worker_script.is_file() {
        return Err(format!("AI worker entrypoint not found: {}", worker_script.display()));
    }
    let backend_str = match backend {
        InferenceBackend::Auto => "auto",
        InferenceBackend::Webgl2 => "webgl2",
        InferenceBackend::Wasm => "wasm",
    };

    let mut child = Command::new(resolve_electron_bin())
        .arg(&worker_script)
        .env("HARAMBLUR_IPC_SOCKET", socket_path)
        .env("HARAMBLUR_BACKEND", backend_str)
        .env("HARAMBLUR_MODELS_ROOT", app_root.join("model-manager"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn Electron AI worker: {e}"))?;

    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Missing worker stdout".into());
    };
    let Some(stderr) = child.stderr.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Missing worker stderr".into());
    };

    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
    std::thread::spawn(move || {
        let mut sent_ready = false;
        for line in StdBufReader::new(stdout).lines() {
            match line {
                Ok(line) if !sent_ready && line.contains("HARAMBLUR_WORKER_READY") => {
                    sent_ready = true;
                    let _ = ready_tx.send(Ok(()));
                }
                Ok(_) => {}
                Err(e) => {
                    if !sent_ready {
                        let _ = ready_tx.send(Err(format!("Failed to read worker stdout: {e}")));
                    }
                    return;
                }
            }
        }
        if !sent_ready {
            let _ = ready_tx.send(Err("Electron AI worker exited before HARAMBLUR_WORKER_READY".into()));
        }
    });
    std::thread::spawn(move || {
        for line in StdBufReader::new(stderr).lines().map_while(Result::ok) {
            warn!("AI worker: {line}");
        }
    });

    match ready_rx.recv_timeout(Duration::from_secs(120)) {
        Ok(Ok(())) => Ok(child),
        Ok(Err(e)) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(e)
        }
        Err(RecvTimeoutError::Timeout) => {
            let _ = child.kill();
            let _ = child.wait();
            Err("Electron AI worker did not become ready within 120 seconds".into())
        }
        Err(RecvTimeoutError::Disconnected) => {
            let _ = child.kill();
            let _ = child.wait();
            Err("Electron AI worker readiness monitor stopped unexpectedly".into())
        }
    }
}

fn target_infer_dims(res: ProcessingResolution, src_w: u32, src_h: u32) -> (u32, u32) {
    let target_h = match res {
        ProcessingResolution::R540p => 540,
        ProcessingResolution::R720p => 720,
        ProcessingResolution::R1080p => 1080,
    };
    if src_h <= target_h || src_h == 0 || src_w == 0 {
        return (src_w.max(1), src_h.max(1));
    }
    let aspect = (src_w as f32) / (src_h as f32);
    let target_w = ((target_h as f32 * aspect).round() as u32).max(1);
    (target_w, target_h)
}

fn to_detection_config(s: &AppSettings) -> DetectionConfig {
    DetectionConfig {
        strictness: s.strictness,
        confidence_threshold: s.confidence_threshold,
        blur_nsfw: s.blur_nsfw,
        nsfw_categories: NsfwCategoryToggles {
            hentai: s.nsfw_categories.hentai,
            porn: s.nsfw_categories.porn,
            sexy: s.nsfw_categories.sexy,
        },
        blur_female: s.blur_female,
        blur_male: s.blur_male,
        min_face_age: s.min_face_age,
        face_box_padding_pct: s.face_box_padding_pct,
        max_faces: s.max_faces,
        is_video: s.blur_videos,
    }
}

struct SharedState {
    settings: AppSettings,
    store: SettingsStore,
    protection_active: bool,
    protection_available: bool,
    capturing: bool,
    peek_active: bool,
    processing_fps: f32,
    last_inference_ms: f64,
    active_detections: usize,
    captured_frames: u64,
    last_error: Option<String>,
    compositor: CompositorStatus,
    verified_model_files: usize,
    system_metrics: platform::metrics::SystemMetrics,
    ai_health: Option<native_service::ipc_client::WorkerHealthInfo>,
}

struct WorkerChild {
    child: Child,
}

impl Drop for WorkerChild {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let app_root = resolve_repo_or_app_root();
    let runtime_dir = resolve_runtime_dir();
    if let Err(e) = fs::create_dir_all(&runtime_dir) {
        error!("Failed to create runtime directory {}: {e}", runtime_dir.display());
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match fs::symlink_metadata(&runtime_dir) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                error!("Refusing symbolic-link runtime directory: {}", runtime_dir.display());
                return;
            }
            Ok(_) => {}
            Err(e) => {
                error!("Failed to inspect runtime directory {}: {e}", runtime_dir.display());
                return;
            }
        }
        if let Err(e) = fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700)) {
            error!("Failed to secure runtime directory {}: {e}", runtime_dir.display());
            return;
        }
    }
    let db_path = resolve_settings_db_path();

    info!("HaramBlur System daemon starting (root={})", app_root.display());

    // 1. Offline Model Verification
    let model_mgr = ModelManager::open(app_root.join("model-manager"))
        .expect("Failed to open model-manager manifest");
    let model_report = model_mgr
        .verify_all()
        .expect("Offline model integrity verification failed");
    info!(
        "Verified {} offline model assets ({} bytes)",
        model_report.verified_files, model_report.total_bytes
    );

    // 2. Settings Store
    let store = SettingsStore::open(&db_path).expect("Failed to open SQLite settings store");
    let mut settings = store.load().expect("Failed to load settings");

    // 3. Compositor Setup (Hyprland primary)
    let compositor_kind = detect_compositor();
    #[cfg(target_os = "linux")]
    let compositor_status = match compositor_kind {
        CompositorKind::Hyprland => {
            let reg = platform::hyprland::register_overlay_layer_rules(
                platform::hyprland::OVERLAY_NAMESPACE,
            )
            .is_ok();
            platform::hyprland::query_compositor_status(reg)
        }
        CompositorKind::WaylandOther => CompositorStatus {
            kind: CompositorKind::WaylandOther,
            version: "generic".into(),
            self_capture_exclusion_supported: false,
            layer_rule_registered: false,
            warning: Some("Generic Wayland compositor detected: no standard protocol excludes the overlay from PipeWire capture; recursive blur may occur.".into()),
        },
        CompositorKind::X11 => CompositorStatus {
            kind: CompositorKind::X11,
            version: "x11".into(),
            self_capture_exclusion_supported: false,
            layer_rule_registered: false,
            warning: Some("X11 capture is available, but no X11 blur overlay is implemented; protection is unavailable.".into()),
        },
        _ => CompositorStatus {
            kind: compositor_kind,
            version: "unknown".into(),
            self_capture_exclusion_supported: false,
            layer_rule_registered: false,
            warning: None,
        },
    };
    #[cfg(not(target_os = "linux"))]
    let compositor_status = CompositorStatus {
        kind: compositor_kind,
        version: "windows".into(),
        self_capture_exclusion_supported: true,
        layer_rule_registered: true,
        warning: None,
    };

    // 4. Spawn Headless Chromium AI Worker (unless HARAMBLUR_NO_AI_WORKER=1 for unit/control tests)
    let ai_socket = runtime_dir.join("ai-worker.sock");
    let mut ai_child: Option<WorkerChild> = None;
    let mut ai_client: Option<DetectionIpcClient> = None;
    let mut initial_ai_health = None;
    let mut initial_ai_error = None;

    if std::env::var("HARAMBLUR_NO_AI_WORKER").ok().as_deref() != Some("1") {
        match spawn_ai_worker(&app_root, &ai_socket, settings.inference_backend) {
            Ok(child) => {
                ai_child = Some(WorkerChild { child });
                match DetectionIpcClient::connect(&ai_socket) {
                    Ok(mut client) => {
                        match client.health() {
                            Ok(h) => {
                                info!(
                                    "AI Worker ready: backend={} renderer={:?}",
                                    h.backend, h.webgl_renderer
                                );
                                initial_ai_health = Some(h);
                                ai_client = Some(client);
                            }
                            Err(e) => {
                                error!("AI worker health check failed: {e}");
                                initial_ai_error = Some(format!("AI worker health check failed: {e}"));
                                if let Some(child) = ai_child.take() {
                                    drop(child);
                                }
                            }
                        }
                    }
                    Err(e) => {
                        error!("Failed to connect to AI worker socket: {e}");
                        initial_ai_error = Some(format!("Failed to connect to AI worker: {e}"));
                        if let Some(child) = ai_child.take() {
                            drop(child);
                        }
                    }
                }
            }
            Err(e) => {
                error!("AI worker failed to start: {e}");
                initial_ai_error = Some(format!("AI worker failed to start: {e}"));
            }
        }
    }

    let mut overlay: Option<Box<dyn BlurOverlay>> = init_overlay(compositor_kind);
    let protection_available = ai_client.is_some() && overlay.is_some();
    if overlay.is_none() {
        initial_ai_error.get_or_insert_with(|| {
            format!("No working blur overlay is available for {:?}", compositor_kind)
        });
    }
    settings.status &= protection_available;

    let shared = Arc::new(Mutex::new(SharedState {
        protection_active: settings.status,
        protection_available,
        capturing: false,
        peek_active: false,
        processing_fps: 0.0,
        last_inference_ms: 0.0,
        active_detections: 0,
        captured_frames: 0,
        last_error: initial_ai_error,
        compositor: compositor_status,
        verified_model_files: model_report.verified_files,
        system_metrics: MetricsSampler::new().sample(),
        ai_health: initial_ai_health,
        settings,
        store,
    }));

    let shutdown_flag = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    {
        let signal_shutdown = Arc::clone(&shutdown_flag);
        tokio::spawn(async move {
            let mut terminate = match tokio::signal::unix::signal(
                tokio::signal::unix::SignalKind::terminate(),
            ) {
                Ok(signal) => signal,
                Err(e) => {
                    error!("Failed to register SIGTERM handler: {e}");
                    return;
                }
            };
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminate.recv() => {}
            }
            signal_shutdown.store(true, Ordering::SeqCst);
        });
    }
    let frame_queue = BoundedFrameQueue::new(2);

    // 5. Global Hotkeys (Hold-to-Peek + Pause/Resume)
    let (init_peek, init_pause) = {
        let g = shared.lock().unwrap();
        (
            g.settings.hotkey_hold_peek.clone(),
            g.settings.hotkey_pause_resume.clone(),
        )
    };
    let mut hotkey_rx = start_global_hotkeys(init_peek, init_pause);

    // 6. Control JSON-RPC Unix Socket Server
    let control_sock = runtime_dir.join("control.sock");
    if control_sock.exists() {
        let _ = fs::remove_file(&control_sock);
    }
    let listener = UnixListener::bind(&control_sock).expect("Failed to bind control.sock");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&control_sock, fs::Permissions::from_mode(0o600));
    }
    info!("Control socket listening at {}", control_sock.display());

    let shared_rpc = Arc::clone(&shared);
    let shutdown_rpc = Arc::clone(&shutdown_flag);
    let queue_rpc = frame_queue.clone();
    tokio::spawn(async move {
        while !shutdown_rpc.load(Ordering::Relaxed) {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let shared_conn = Arc::clone(&shared_rpc);
            let shutdown_conn = Arc::clone(&shutdown_rpc);
            let queue_conn = queue_rpc.clone();
            tokio::spawn(async move {
                let (read_half, mut write_half) = stream.into_split();
                let mut lines = BufReader::new(read_half).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let resp = match serde_json::from_str::<ControlRequest>(&line) {
                        Ok(ControlRequest::GetStatus) => {
                            let g = shared_conn.lock().unwrap();
                            let monitors = query_monitors_safe(g.compositor.kind);
                            ControlResponse::Status(DaemonStatus {
                                protection_active: g.protection_active,
                                capturing: g.capturing,
                                peek_active: g.peek_active,
                                processing_fps: g.processing_fps,
                                last_inference_ms: g.last_inference_ms,
                                active_detections: g.active_detections,
                                captured_frames: g.captured_frames,
                                dropped_frames: queue_conn.dropped_frames(),
                                last_error: g.last_error.clone(),
                                ai_worker: g.ai_health.clone(),
                                models_verified: true,
                                verified_model_files: g.verified_model_files,
                                system_metrics: g.system_metrics.clone(),
                                compositor: g.compositor.clone(),
                                monitors,
                            })
                        }
                        Ok(ControlRequest::StartProtection) => {
                            let mut g = shared_conn.lock().unwrap();
                            if !g.protection_available {
                                ControlResponse::Error(g.last_error.clone().unwrap_or_else(|| {
                                    "Protection cannot start because AI or the blur overlay is unavailable.".into()
                                }))
                            } else {
                                g.protection_active = true;
                                g.last_error = None;
                                g.settings.status = true;
                                let _ = g.store.save(&g.settings);
                                ControlResponse::Ok
                            }
                        }
                        Ok(ControlRequest::StopProtection) => {
                            let mut g = shared_conn.lock().unwrap();
                            g.protection_active = false;
                            g.settings.status = false;
                            let _ = g.store.save(&g.settings);
                            ControlResponse::Ok
                        }
                        Ok(ControlRequest::SetPeek { active }) => {
                            let mut g = shared_conn.lock().unwrap();
                            g.peek_active = active;
                            ControlResponse::Ok
                        }
                        Ok(ControlRequest::GetSettings) => {
                            let g = shared_conn.lock().unwrap();
                            ControlResponse::Settings(g.settings.clone())
                        }
                        Ok(ControlRequest::UpdateSettings { settings: new_s }) => {
                            let mut g = shared_conn.lock().unwrap();
                            if new_s.status && !g.protection_available {
                                ControlResponse::Error(g.last_error.clone().unwrap_or_else(|| {
                                    "Protection cannot start because AI or the blur overlay is unavailable.".into()
                                }))
                            } else {
                            match g.store.save(&new_s) {
                                Ok(()) => {
                                    #[cfg(target_os = "linux")]
                                    if let Some(dir) = platform::autostart::default_autostart_dir() {
                                        let _ = platform::autostart::set_autostart_in_dir(
                                            &dir,
                                            new_s.start_with_system,
                                            "haramblur-system",
                                        );
                                    }
                                    g.protection_active = new_s.status;
                                    g.settings = new_s.clone();
                                    ControlResponse::Settings(new_s)
                                }
                                Err(e) => ControlResponse::Error(e.to_string()),
                            }
                            }
                        }
                        Ok(ControlRequest::ListMonitors) => {
                            let kind = shared_conn.lock().unwrap().compositor.kind;
                            ControlResponse::Monitors(query_monitors_safe(kind))
                        }
                        Ok(ControlRequest::ListWindows) => {
                            let kind = shared_conn.lock().unwrap().compositor.kind;
                            ControlResponse::Windows(query_windows_safe(kind))
                        }
                        Ok(ControlRequest::Shutdown) => {
                            shutdown_conn.store(true, Ordering::SeqCst);
                            ControlResponse::Ok
                        }
                        Err(e) => ControlResponse::Error(format!("Invalid request: {e}")),
                    };
                    if let Ok(mut json) = serde_json::to_string(&resp) {
                        json.push('\n');
                        if write_half.write_all(json.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                    if shutdown_conn.load(Ordering::Relaxed) {
                        break;
                    }
                }
            });
        }
    });

    // 7. Hyprland Socket2 Event Watcher
    #[cfg(target_os = "linux")]
    let mut comp_events = if compositor_kind == CompositorKind::Hyprland {
        platform::hyprland::spawn_socket2_watcher()
    } else {
        None
    };

    // 8. Initialize Native Overlay & Capture Adapter (lazy start when protection_active)
    #[cfg(target_os = "linux")]
    let mut capture_backend: Option<Box<dyn ScreenCapture>> = None;

    let mut tracker = IouEmaTracker::new(TrackerConfig::default());
    let processor = SimdImageProcessor::new();
    let mut metrics_sampler = MetricsSampler::new();
    let mut last_metrics_at = Instant::now();
    let mut last_tick_at = Instant::now();

    // 9. Main Daemon Loop
    while !shutdown_flag.load(Ordering::Relaxed) {
        // Drain hotkeys
        while let Ok(ev) = hotkey_rx.try_recv() {
            let mut g = shared.lock().unwrap();
            match ev {
                HotkeyEvent::PeekPressed => g.peek_active = true,
                HotkeyEvent::PeekReleased => g.peek_active = false,
                HotkeyEvent::TogglePause => {
                    if g.protection_available {
                        g.protection_active = !g.protection_active;
                        g.settings.status = g.protection_active;
                        let _ = g.store.save(&g.settings);
                    } else {
                        g.last_error = Some(
                            "Protection cannot start because AI or the blur overlay is unavailable.".into(),
                        );
                    }
                }
            }
        }

        // Drain compositor events (re-apply Hyprland no_screen_share on reload; clear stale on window change)
        #[cfg(target_os = "linux")]
        if let Some(rx) = comp_events.as_mut() {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    CompositorEvent::ConfigReloaded => {
                        let reg = platform::hyprland::register_overlay_layer_rules(
                            platform::hyprland::OVERLAY_NAMESPACE,
                        )
                        .is_ok();
                        shared.lock().unwrap().compositor.layer_rule_registered = reg;
                    }
                    CompositorEvent::WindowLayoutChanged => {
                        tracker.reset();
                        if let Some(ov) = overlay.as_mut() {
                            let _ = ov.clear_all();
                        }
                    }
                    CompositorEvent::MonitorChanged => {}
                }
            }
        }

        // Refresh system metrics at 1 Hz
        if last_metrics_at.elapsed() >= Duration::from_secs(1) {
            let sample = metrics_sampler.sample();
            shared.lock().unwrap().system_metrics = sample;
            last_metrics_at = Instant::now();
        }

        let (protection_active, peek_active, settings_snapshot) = {
            let g = shared.lock().unwrap();
            (g.protection_active, g.peek_active, g.settings.clone())
        };

        if let Some(ov) = overlay.as_mut() {
            let _ = ov.set_peek(peek_active);
        }

        // Start or Stop capture cleanly based on protection_active (never capture when disabled!)
        #[cfg(target_os = "linux")]
        if protection_active && std::env::var("HARAMBLUR_NO_CAPTURE").ok().as_deref() != Some("1") {
            if capture_backend.is_none() {
                let mut cap: Box<dyn ScreenCapture> = match compositor_kind {
                    CompositorKind::X11 => Box::new(capture::x11_capture::X11Capture::new(
                        frame_queue.clone(),
                        settings_snapshot.frame_interval_ms as u64,
                    )),
                    _ => {
                        let token = shared.lock().unwrap().store.get_restore_token().ok().flatten();
                        Box::new(capture::pipewire_portal::PipeWirePortalCapture::new(
                            frame_queue.clone(),
                            token,
                        ))
                    }
                };
                match cap.start() {
                    Ok(()) => {
                        let new_token = cap.restore_token().map(|s| s.to_string());
                        let mut g = shared.lock().unwrap();
                        g.capturing = cap.state() == CaptureState::Running;
                        g.last_error = None;
                        if let Some(tok) = new_token.as_deref() {
                            let _ = g.store.set_restore_token(Some(tok));
                        }
                        capture_backend = Some(cap);
                    }
                    Err(e) => {
                        warn!("Screen capture start failed (will retry if re-enabled): {e}");
                        let mut g = shared.lock().unwrap();
                        g.capturing = false;
                        g.protection_active = false;
                        g.last_error = Some(format!("Screen capture failed: {e}"));
                    }
                }
            }
        } else if let Some(mut cap) = capture_backend.take() {
            let _ = cap.stop();
            shared.lock().unwrap().capturing = false;
            tracker.reset();
            if let Some(ov) = overlay.as_mut() {
                let _ = ov.clear_all();
            }
        }

        // Process latest captured frame
        if protection_active {
            if let Some(frame) = frame_queue.pop_latest() {
                tracker.update_config(TrackerConfig {
                    iou_threshold: settings_snapshot.tracker_iou_threshold,
                    ema_alpha: settings_snapshot.tracker_ema_alpha,
                    appear_threshold: 1,
                    clear_threshold: 3,
                });

                let (infer_w, infer_h) = target_infer_dims(
                    settings_snapshot.processing_resolution,
                    frame.width,
                    frame.height,
                );

                if let Ok(infer_rgb) =
                    processor.resize_rgb(&frame.rgb_bytes, frame.width, frame.height, infer_w, infer_h)
                {
                    let monitors = query_monitors_safe(compositor_kind);
                    let mon = monitors.first().cloned().unwrap_or(MonitorInfo {
                        id: "0".into(),
                        name: frame.monitor_id.clone(),
                        x: 0,
                        y: 0,
                        width: frame.width,
                        height: frame.height,
                        scale: 1.0,
                        focused: true,
                    });
                    let mapper = LogicalCoordMapper {
                        monitor_logical_x: mon.x,
                        monitor_logical_y: mon.y,
                        monitor_logical_w: mon.width,
                        monitor_logical_h: mon.height,
                        capture_w: frame.width,
                        capture_h: frame.height,
                        infer_w,
                        infer_h,
                    };

                    let windows = query_windows_safe(compositor_kind);
                    let win_rects: Vec<blur_engine::WindowRect> = windows
                        .iter()
                        .map(|w| blur_engine::WindowRect {
                            app_id: w.app_id.clone(),
                            x: w.x,
                            y: w.y,
                            width: w.width,
                            height: w.height,
                        })
                        .collect();

                    let cand_crops = generate_candidate_crops(
                        infer_w,
                        infer_h,
                        &mapper,
                        &win_rects,
                        &settings_snapshot.excluded_apps,
                        8,
                    );
                    let ipc_crops: Vec<CropRegion> = cand_crops
                        .iter()
                        .map(|c| CropRegion {
                            id: c.id.clone(),
                            x: c.x,
                            y: c.y,
                            width: c.width,
                            height: c.height,
                        })
                        .collect();

                    let det_cfg = to_detection_config(&settings_snapshot);
                    if let Some(client) = ai_client.as_mut() {
                        match client.detect_frame(&infer_rgb, infer_w, infer_h, &ipc_crops, &det_cfg) {
                            Err(e) => {
                                error!("AI detect_frame IPC error: {e}");
                                let mut g = shared.lock().unwrap();
                                g.protection_active = false;
                                g.protection_available = false;
                                g.settings.status = false;
                                g.ai_health = None;
                                g.last_error = Some(format!("AI worker stopped responding: {e}"));
                                let _ = g.store.save(&g.settings);
                                if let Some(ov) = overlay.as_mut() {
                                    let _ = ov.clear_all();
                                }
                            }
                            Ok(res) => {
                            let mut raw_dets = Vec::new();
                            for f in &res.faces {
                                raw_dets.push(DetectionRegion {
                                    bbox: BoundingBox::new(
                                        f.padded_box.x as f32,
                                        f.padded_box.y as f32,
                                        f.padded_box.width as f32,
                                        f.padded_box.height as f32,
                                    ),
                                    kind: RegionKind::Face,
                                    confidence: f.box_score,
                                });
                            }

                            // Coarse-to-fine 2x2 refinement for positive NSFW tiles
                            let mut refine_crops = Vec::new();
                            let mut refined_parent_ids = std::collections::HashSet::new();
                            for c_res in &res.nsfw_crops {
                                if c_res.is_nsfw {
                                    if let Some(orig) =
                                        cand_crops.iter().find(|c| c.id == c_res.crop_id)
                                    {
                                        let sub = subdivide_crop_2x2(orig, infer_w, infer_h);
                                        if !sub.is_empty() {
                                            refined_parent_ids.insert(orig.id.clone());
                                            for s in sub {
                                                refine_crops.push(CropRegion {
                                                    id: s.id,
                                                    x: s.x,
                                                    y: s.y,
                                                    width: s.width,
                                                    height: s.height,
                                                });
                                            }
                                        }
                                    }
                                }
                            }

                            if !refine_crops.is_empty() {
                                let mut nsfw_only = det_cfg.clone();
                                nsfw_only.blur_female = false;
                                nsfw_only.blur_male = false;
                                if let Ok(ref_res) = client.detect_frame(
                                    &infer_rgb,
                                    infer_w,
                                    infer_h,
                                    &refine_crops,
                                    &nsfw_only,
                                ) {
                                    for c_res in ref_res.nsfw_crops {
                                        if c_res.is_nsfw {
                                            raw_dets.push(DetectionRegion {
                                                bbox: BoundingBox::new(
                                                    c_res.region.x as f32,
                                                    c_res.region.y as f32,
                                                    c_res.region.width as f32,
                                                    c_res.region.height as f32,
                                                ),
                                                kind: RegionKind::Nsfw,
                                                confidence: c_res
                                                    .top_classes
                                                    .first()
                                                    .map(|t| t.probability)
                                                    .unwrap_or(0.5),
                                            });
                                        }
                                    }
                                }
                            } else {
                                for c_res in &res.nsfw_crops {
                                    if c_res.is_nsfw && !refined_parent_ids.contains(&c_res.crop_id) {
                                        raw_dets.push(DetectionRegion {
                                            bbox: BoundingBox::new(
                                                c_res.region.x as f32,
                                                c_res.region.y as f32,
                                                c_res.region.width as f32,
                                                c_res.region.height as f32,
                                            ),
                                            kind: RegionKind::Nsfw,
                                            confidence: c_res
                                                .top_classes
                                                .first()
                                                .map(|t| t.probability)
                                                .unwrap_or(0.5),
                                        });
                                    }
                                }
                            }

                            let capped = enforce_non_fullscreen_cap(raw_dets, infer_w, infer_h);
                            let logical_dets: Vec<DetectionRegion> = capped
                                .into_iter()
                                .map(|mut d| {
                                    let cap_box = mapper.infer_to_capture(d.bbox);
                                    d.bbox = mapper.capture_to_monitor_logical(cap_box);
                                    d
                                })
                                .collect();
                            let unexcluded = filter_excluded_windows(
                                logical_dets,
                                &mapper,
                                &win_rects,
                                &settings_snapshot.excluded_apps,
                            );

                            let tracked = tracker.update(unexcluded);
                            let blur_params = BlurParams {
                                mode: match settings_snapshot.blur_style {
                                    BlurStyle::Gaussian => BlurMode::Gaussian,
                                    BlurStyle::Pixelation => BlurMode::Pixelation,
                                },
                                blur_amount: settings_snapshot.blur_amount,
                                grayscale: settings_snapshot.gray,
                            };

                            let mut patches = Vec::with_capacity(tracked.len());
                            for tr in &tracked {
                                // Map logical monitor coords back to capture frame coords for pixel sampling
                                let sx = frame.width as f32 / (mon.width.max(1) as f32);
                                let sy = frame.height as f32 / (mon.height.max(1) as f32);
                                let cap_rect = tr.bbox.scale(sx, sy);
                                if let Ok((pw, ph, argb)) = processor.apply_region_blur_argb(
                                    &frame.rgb_bytes,
                                    frame.width,
                                    frame.height,
                                    cap_rect,
                                    blur_params,
                                ) {
                                    patches.push(OverlayPatch {
                                        rect: OverlayRect {
                                            x: tr.bbox.x.floor() as i32,
                                            y: tr.bbox.y.floor() as i32,
                                            width: pw,
                                            height: ph,
                                        },
                                        argb_bytes: argb,
                                    });
                                }
                            }

                            if let Some(ov) = overlay.as_mut() {
                                if let Err(e) = ov.update_patches(Some(&mon.name), patches) {
                                    error!("Blur overlay update failed: {e}");
                                    let mut g = shared.lock().unwrap();
                                    g.protection_active = false;
                                    g.protection_available = false;
                                    g.settings.status = false;
                                    g.last_error = Some(format!("Blur overlay stopped responding: {e}"));
                                    let _ = g.store.save(&g.settings);
                                    let _ = ov.clear_all();
                                }
                            }

                            let dt = last_tick_at.elapsed().as_secs_f32().max(0.001);
                            last_tick_at = Instant::now();
                            let mut g = shared.lock().unwrap();
                            g.processing_fps = 1.0 / dt;
                            g.last_inference_ms = res.total_inference_ms;
                            g.active_detections = tracked.len();
                            g.captured_frames += 1;
                            if g.captured_frames == 1 || g.captured_frames % 30 == 0 || !tracked.is_empty() {
                                info!(
                                    "Frame #{}: {}x{} infer={}x{} faces={} tracked={} infer_ms={:.1}",
                                    g.captured_frames,
                                    frame.width,
                                    frame.height,
                                    infer_w,
                                    infer_h,
                                    res.faces.len(),
                                    tracked.len(),
                                    res.total_inference_ms
                                );
                            }
                        }
                        }
                    }
                }
            }
        }

        let sleep_ms = shared.lock().unwrap().settings.frame_interval_ms.clamp(33, 1000);
        tokio::time::sleep(Duration::from_millis(sleep_ms as u64)).await;
    }

    // Clean shutdown
    info!("HaramBlur System daemon shutting down...");
    #[cfg(target_os = "linux")]
    if let Some(mut cap) = capture_backend {
        let _ = cap.stop();
    }
    if let Some(mut ov) = overlay {
        let _ = ov.clear_all();
    }
    if let Some(mut client) = ai_client {
        let _ = client.shutdown();
    }
    if let Some(mut child) = ai_child.take() {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match child.child.try_wait() {
                Ok(Some(_)) => break,
                Err(e) => {
                    warn!("Failed waiting for AI worker shutdown: {e}");
                    break;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
    let _ = fs::remove_file(&control_sock);
}

fn query_monitors_safe(kind: CompositorKind) -> Vec<MonitorInfo> {
    #[cfg(target_os = "linux")]
    if kind == CompositorKind::Hyprland {
        if let Ok(m) = platform::hyprland::list_monitors() {
            return m;
        }
    }
    let _ = kind;
    Vec::new()
}

fn query_windows_safe(kind: CompositorKind) -> Vec<WindowGeometry> {
    #[cfg(target_os = "linux")]
    if kind == CompositorKind::Hyprland {
        if let Ok(w) = platform::hyprland::list_visible_windows() {
            return w;
        }
    }
    let _ = kind;
    Vec::new()
}

fn init_overlay(kind: CompositorKind) -> Option<Box<dyn BlurOverlay>> {
    if std::env::var("HARAMBLUR_NO_OVERLAY").ok().as_deref() == Some("1") {
        return None;
    }
    #[cfg(target_os = "linux")]
    match kind {
        CompositorKind::Hyprland | CompositorKind::WaylandOther => {
            match overlay::wayland_layer::WaylandLayerOverlay::spawn() {
                Ok(ov) => return Some(Box::new(ov)),
                Err(e) => error!("Failed to initialize Wayland layer-shell overlay: {e}"),
            }
        }
        CompositorKind::X11 => warn!("X11 capture is available, but its blur overlay is not implemented"),
        _ => {}
    }
    let _ = kind;
    None
}
