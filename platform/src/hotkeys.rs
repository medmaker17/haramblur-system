// HaramBlur System - Global Hotkeys (Hold-to-Peek + Pause/Resume)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

pub const HOLD_PEEK_SHORTCUT_ID: &str = "haramblur-hold-peek";
pub const PAUSE_RESUME_SHORTCUT_ID: &str = "haramblur-pause-resume";
pub const PEEK_FAILSAFE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    PeekPressed,
    PeekReleased,
    TogglePause,
}

/// Manages Hold-to-Peek state with an automatic failsafe timeout so a dropped
/// key-release event on Wayland/X11 can never leave protection permanently unblurred.
pub struct PeekFailsafeGuard {
    active: Arc<AtomicBool>,
    tx: mpsc::Sender<HotkeyEvent>,
}

impl PeekFailsafeGuard {
    pub fn new(tx: mpsc::Sender<HotkeyEvent>) -> Self {
        Self {
            active: Arc::new(AtomicBool::new(false)),
            tx,
        }
    }

    pub fn on_pressed(&self) {
        self.active.store(true, Ordering::SeqCst);
        let _ = self.tx.try_send(HotkeyEvent::PeekPressed);

        let active = Arc::clone(&self.active);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(PEEK_FAILSAFE_TIMEOUT).await;
            if active.swap(false, Ordering::SeqCst) {
                let _ = tx.send(HotkeyEvent::PeekReleased).await;
            }
        });
    }

    pub fn on_released(&self) {
        if self.active.swap(false, Ordering::SeqCst) {
            let _ = self.tx.try_send(HotkeyEvent::PeekReleased);
        }
    }
}

#[cfg(target_os = "linux")]
pub fn start_global_hotkeys(
    hold_peek_trigger: String,
    pause_resume_trigger: String,
) -> mpsc::Receiver<HotkeyEvent> {
    let (tx, rx) = mpsc::channel(32);

    tokio::spawn(async move {
        use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
        use futures_util::StreamExt;

        let Ok(proxy) = GlobalShortcuts::new().await else {
            tracing::warn!("XDG GlobalShortcuts portal unavailable; hotkeys disabled");
            return;
        };
        let Ok(session) = proxy.create_session().await else {
            tracing::warn!("Failed to create GlobalShortcuts portal session");
            return;
        };

        let shortcuts = [
            NewShortcut::new(HOLD_PEEK_SHORTCUT_ID, "Hold to peek beneath HaramBlur")
                .preferred_trigger(Some(hold_peek_trigger.as_str())),
            NewShortcut::new(PAUSE_RESUME_SHORTCUT_ID, "Pause or resume HaramBlur")
                .preferred_trigger(Some(pause_resume_trigger.as_str())),
        ];

        if let Err(err) = proxy.bind_shortcuts(&session, &shortcuts, None).await {
            tracing::warn!("Failed to bind GlobalShortcuts via portal: {err}");
            return;
        }

        let guard = PeekFailsafeGuard::new(tx.clone());
        let Ok(mut activated) = proxy.receive_activated().await else {
            return;
        };
        let Ok(mut deactivated) = proxy.receive_deactivated().await else {
            return;
        };

        loop {
            tokio::select! {
                Some(ev) = activated.next() => {
                    if ev.shortcut_id() == HOLD_PEEK_SHORTCUT_ID {
                        guard.on_pressed();
                    } else if ev.shortcut_id() == PAUSE_RESUME_SHORTCUT_ID {
                        let _ = tx.send(HotkeyEvent::TogglePause).await;
                    }
                }
                Some(ev) = deactivated.next() => {
                    if ev.shortcut_id() == HOLD_PEEK_SHORTCUT_ID {
                        guard.on_released();
                    }
                }
                else => break,
            }
        }
    });

    rx
}

#[cfg(not(target_os = "linux"))]
pub fn start_global_hotkeys(
    _hold_peek_trigger: String,
    _pause_resume_trigger: String,
) -> mpsc::Receiver<HotkeyEvent> {
    let (_tx, rx) = mpsc::channel(8);
    rx
}
