// HaramBlur System - Linux X11 Capture Fallback (x11rb GetImage)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::queue::BoundedFrameQueue;
use crate::{CaptureError, CaptureState, CapturedFrame, ScreenCapture};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

pub struct X11Capture {
    queue: BoundedFrameQueue,
    state: CaptureState,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    interval_ms: u64,
}

impl X11Capture {
    pub fn new(queue: BoundedFrameQueue, interval_ms: u64) -> Self {
        Self {
            queue,
            state: CaptureState::Stopped,
            stop_flag: Arc::new(AtomicBool::new(false)),
            worker: None,
            interval_ms: interval_ms.max(33),
        }
    }
}

impl ScreenCapture for X11Capture {
    fn state(&self) -> CaptureState {
        self.state
    }

    fn start(&mut self) -> Result<(), CaptureError> {
        if self.state == CaptureState::Running {
            return Ok(());
        }
        let (conn, screen_num) =
            x11rb::connect(None).map_err(|e| CaptureError::Backend(format!("X11 connect: {e}")))?;
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;
        let width = screen.width_in_pixels;
        let height = screen.height_in_pixels;

        self.stop_flag.store(false, Ordering::SeqCst);
        let stop = Arc::clone(&self.stop_flag);
        let queue = self.queue.clone();
        let interval = Duration::from_millis(self.interval_ms);

        self.worker = Some(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if let Ok(cookie) =
                    conn.get_image(ImageFormat::Z_PIXMAP, root, 0, 0, width, height, !0)
                {
                    if let Ok(reply) = cookie.reply() {
                        let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
                        for px in reply.data.chunks_exact(4) {
                            rgb.push(px[2]); // R
                            rgb.push(px[1]); // G
                            rgb.push(px[0]); // B
                        }
                        let ts = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        queue.push(CapturedFrame {
                            monitor_id: "x11-root".into(),
                            width: width as u32,
                            height: height as u32,
                            rgb_bytes: rgb,
                            timestamp_ms: ts,
                        });
                    }
                }
                thread::sleep(interval);
            }
        }));

        self.state = CaptureState::Running;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), CaptureError> {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.queue.clear();
        self.state = CaptureState::Stopped;
        Ok(())
    }
}

impl Drop for X11Capture {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
