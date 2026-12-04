// HaramBlur System - Bounded Latest-Frame Queue (Zero Backlog Guarantee)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::CapturedFrame;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Thread-safe bounded frame queue (capacity = 2, latest-frame-wins).
/// Pushing into a full queue drops the oldest unseen frame immediately so
/// slow AI inference can never build up an unbounded backlog of stale frames.
#[derive(Clone)]
pub struct BoundedFrameQueue {
    inner: Arc<Mutex<VecDeque<CapturedFrame>>>,
    capacity: usize,
    dropped_count: Arc<AtomicU64>,
}

impl Default for BoundedFrameQueue {
    fn default() -> Self {
        Self::new(2)
    }
}

impl BoundedFrameQueue {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            inner: Arc::new(Mutex::new(VecDeque::with_capacity(cap))),
            capacity: cap,
            dropped_count: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn push(&self, frame: CapturedFrame) {
        let mut q = self.inner.lock().expect("frame queue lock poisoned");
        while q.len() >= self.capacity {
            q.pop_front();
            self.dropped_count.fetch_add(1, Ordering::Relaxed);
        }
        q.push_back(frame);
    }

    /// Pops the newest available frame and discards any older queued frame.
    pub fn pop_latest(&self) -> Option<CapturedFrame> {
        let mut q = self.inner.lock().expect("frame queue lock poisoned");
        let latest = q.pop_back();
        let skipped = q.len() as u64;
        if skipped > 0 {
            q.clear();
            self.dropped_count.fetch_add(skipped, Ordering::Relaxed);
        }
        latest
    }

    pub fn clear(&self) {
        let mut q = self.inner.lock().expect("frame queue lock poisoned");
        q.clear();
    }

    pub fn len(&self) -> usize {
        self.inner.lock().expect("frame queue lock poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn dropped_frames(&self) -> u64 {
        self.dropped_count.load(Ordering::Relaxed)
    }
}
