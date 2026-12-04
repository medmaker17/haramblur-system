// HaramBlur System - Linux Wayland PipeWire + XDG Desktop Portal Capture
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::queue::BoundedFrameQueue;
use crate::{CaptureError, CaptureState, CapturedFrame, ScreenCapture};
use ashpd::desktop::screencast::{CursorMode, Screencast, SourceType};
use ashpd::desktop::PersistMode;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;

pub struct PipeWirePortalCapture {
    queue: BoundedFrameQueue,
    state: CaptureState,
    restore_token: Option<String>,
    stop_flag: Arc<AtomicBool>,
    stop_tx: Option<oneshot::Sender<()>>,
}

impl PipeWirePortalCapture {
    pub fn new(queue: BoundedFrameQueue, restore_token: Option<String>) -> Self {
        Self {
            queue,
            state: CaptureState::Stopped,
            restore_token,
            stop_flag: Arc::new(AtomicBool::new(false)),
            stop_tx: None,
        }
    }

    pub fn restore_token(&self) -> Option<&str> {
        self.restore_token.as_deref()
    }

    pub async fn start_async(&mut self) -> Result<Option<String>, CaptureError> {
        if self.state == CaptureState::Running {
            return Ok(self.restore_token.clone());
        }
        gst::init().map_err(|e| CaptureError::Backend(format!("gstreamer init failed: {e}")))?;

        let (ready_tx, ready_rx) = oneshot::channel::<Result<Option<String>, CaptureError>>();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();

        let queue = self.queue.clone();
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::SeqCst);
        let initial_token = self.restore_token.clone();

        // Keep `proxy`, `session`, `fd`, and `pipelines` alive in this task until `stop_rx` fires.
        tokio::spawn(async move {
            let setup = async {
                let proxy = Screencast::new().await.map_err(|e| {
                    CaptureError::Backend(format!("Screencast portal unavailable: {e}"))
                })?;
                let session = proxy.create_session().await.map_err(|e| {
                    CaptureError::Backend(format!("Screencast create_session failed: {e}"))
                })?;

                proxy
                    .select_sources(
                        &session,
                        CursorMode::Hidden,
                        SourceType::Monitor.into(),
                        true,
                        initial_token.as_deref(),
                        PersistMode::ExplicitlyRevoked,
                    )
                    .await
                    .map_err(|e| {
                        CaptureError::Backend(format!("Screencast select_sources failed: {e}"))
                    })?;

                let response = proxy
                    .start(&session, None)
                    .await
                    .map_err(|e| CaptureError::Backend(format!("Screencast start failed: {e}")))?
                    .response()
                    .map_err(|e| {
                        CaptureError::Backend(format!("Screencast response failed: {e}"))
                    })?;

                let new_token = response.restore_token().map(|s| s.to_string());
                let fd = proxy.open_pipe_wire_remote(&session).await.map_err(|e| {
                    CaptureError::Backend(format!("open_pipe_wire_remote failed: {e}"))
                })?;

                let mut pipelines = Vec::new();
                for (idx, stream) in response.streams().iter().enumerate() {
                    let node_id = stream.pipe_wire_node_id();
                    let monitor_id = stream
                        .id()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("pw-{idx}"));

                    let pipeline_desc = format!(
                        "pipewiresrc fd={} path={} do-timestamp=true keepalive-time=1000 ! \
                         videoconvert ! video/x-raw,format=RGB ! \
                         appsink name=sink max-buffers=2 drop=true sync=false",
                        fd.as_raw_fd(),
                        node_id
                    );
                    tracing::info!("Launching GStreamer pipeline: {pipeline_desc}");
                    let element = gst::parse::launch(&pipeline_desc).map_err(|e| {
                        CaptureError::Backend(format!(
                            "Failed to build PipeWire GStreamer pipeline: {e}"
                        ))
                    })?;
                    let pipeline = element.downcast::<gst::Pipeline>().map_err(|_| {
                        CaptureError::Backend("Parsed element is not a gst::Pipeline".into())
                    })?;

                    let sink = pipeline
                        .by_name("sink")
                        .ok_or_else(|| {
                            CaptureError::Backend("appsink not found in pipeline".into())
                        })?
                        .downcast::<gst_app::AppSink>()
                        .map_err(|_| CaptureError::Backend("sink is not an AppSink".into()))?;

                    let queue_clone = queue.clone();
                    let stop_clone = Arc::clone(&stop_flag);
                    let mon_clone = monitor_id.clone();
                    let first_frame_logged = Arc::new(AtomicBool::new(false));
                    let first_flag = Arc::clone(&first_frame_logged);

                    sink.set_callbacks(
                        gst_app::AppSinkCallbacks::builder()
                            .new_sample(move |appsink| {
                                if stop_clone.load(Ordering::Relaxed) {
                                    return Err(gst::FlowError::Eos);
                                }
                                let sample =
                                    appsink.pull_sample().map_err(|_| gst::FlowError::Error)?;
                                let caps = sample.caps().ok_or(gst::FlowError::Error)?;
                                let info = gst_video::VideoInfo::from_caps(caps)
                                    .map_err(|_| gst::FlowError::Error)?;
                                let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
                                let map =
                                    buffer.map_readable().map_err(|_| gst::FlowError::Error)?;

                                let w = info.width();
                                let h = info.height();
                                if !first_flag.swap(true, Ordering::Relaxed) {
                                    tracing::info!("PipeWire first frame received: {w}x{h} on {mon_clone}");
                                }
                                let stride = info.stride()[0] as usize;
                                let row_bytes = (w as usize) * 3;
                                let mut rgb_bytes = Vec::with_capacity((h as usize) * row_bytes);
                                let raw = map.as_slice();
                                for row in 0..(h as usize) {
                                    let start = row * stride;
                                    if start + row_bytes <= raw.len() {
                                        rgb_bytes.extend_from_slice(&raw[start..start + row_bytes]);
                                    }
                                }

                                let ts = SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .map(|d| d.as_millis() as u64)
                                    .unwrap_or(0);

                                queue_clone.push(CapturedFrame {
                                    monitor_id: mon_clone.clone(),
                                    width: w,
                                    height: h,
                                    rgb_bytes,
                                    timestamp_ms: ts,
                                });
                                Ok(gst::FlowSuccess::Ok)
                            })
                            .build(),
                    );

                    pipeline.set_state(gst::State::Playing).map_err(|e| {
                        CaptureError::Backend(format!("Failed to start PipeWire pipeline: {e}"))
                    })?;
                    if let Some(bus) = pipeline.bus() {
                        std::thread::spawn(move || {
                            for msg in bus.iter_timed(gst::ClockTime::NONE) {
                                match msg.view() {
                                    gst::MessageView::Error(err) => {
                                        tracing::error!(
                                            "GStreamer PipeWire error from {:?}: {} ({:?})",
                                            err.src().map(|s| s.path_string()),
                                            err.error(),
                                            err.debug()
                                        );
                                        break;
                                    }
                                    gst::MessageView::Eos(_) => {
                                        tracing::warn!("GStreamer PipeWire stream reached EOS");
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        });
                    }
                    pipelines.push(pipeline);
                }

                Ok::<_, CaptureError>((proxy, session, fd, pipelines, new_token))
            };

            match setup.await {
                Ok((_proxy, session, _fd, pipelines, new_token)) => {
                    let _ = ready_tx.send(Ok(new_token));
                    let _ = stop_rx.await;
                    for pipeline in pipelines {
                        let _ = pipeline.set_state(gst::State::Null);
                    }
                    let _ = session.close().await;
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            }
        });

        let new_token = ready_rx
            .await
            .map_err(|_| CaptureError::Backend("PipeWire setup task aborted".into()))??;
        self.restore_token = new_token.clone();
        self.stop_tx = Some(stop_tx);
        self.state = CaptureState::Running;
        Ok(new_token)
    }
}

impl ScreenCapture for PipeWirePortalCapture {
    fn state(&self) -> CaptureState {
        self.state
    }

    fn start(&mut self) -> Result<(), CaptureError> {
        let rt = tokio::runtime::Handle::try_current().map_err(|_| {
            CaptureError::Backend("tokio runtime required for PipeWire portal".into())
        })?;
        tokio::task::block_in_place(|| rt.block_on(self.start_async()))?;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), CaptureError> {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        self.queue.clear();
        self.state = CaptureState::Stopped;
        Ok(())
    }

    fn restore_token(&self) -> Option<&str> {
        self.restore_token.as_deref()
    }
}

impl Drop for PipeWirePortalCapture {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Helper used by tests to verify real GStreamer RGB24 frame extraction from a pipeline.
pub fn test_gstreamer_rgb_pipeline(queue: &BoundedFrameQueue) -> Result<(), CaptureError> {
    gst::init().map_err(|e| CaptureError::Backend(format!("gstreamer init: {e}")))?;
    let elem = gst::parse::launch(
        "videotestsrc num-buffers=3 ! video/x-raw,width=160,height=90,format=RGB ! appsink name=sink sync=false",
    )
    .map_err(|e| CaptureError::Backend(e.to_string()))?;
    let pipeline = elem
        .downcast::<gst::Pipeline>()
        .map_err(|_| CaptureError::Backend("not a pipeline".into()))?;
    let sink = pipeline
        .by_name("sink")
        .ok_or_else(|| CaptureError::Backend("missing sink".into()))?
        .downcast::<gst_app::AppSink>()
        .map_err(|_| CaptureError::Backend("not appsink".into()))?;

    pipeline
        .set_state(gst::State::Playing)
        .map_err(|e| CaptureError::Backend(e.to_string()))?;

    while let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_mseconds(1000)) {
        let caps = sample.caps().ok_or_else(|| CaptureError::Backend("no caps".into()))?;
        let info = gst_video::VideoInfo::from_caps(caps)
            .map_err(|e| CaptureError::Backend(e.to_string()))?;
        let buf = sample.buffer().ok_or_else(|| CaptureError::Backend("no buf".into()))?;
        let map = buf.map_readable().map_err(|e| CaptureError::Backend(e.to_string()))?;
        queue.push(CapturedFrame {
            monitor_id: "test".into(),
            width: info.width(),
            height: info.height(),
            rgb_bytes: map.as_slice().to_vec(),
            timestamp_ms: 0,
        });
    }
    let _ = pipeline.set_state(gst::State::Null);
    Ok(())
}
