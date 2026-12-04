// HaramBlur System - Windows Platform Adapter (Phase 8 Target)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::{MonitorInfo, PlatformError, WindowGeometry};

pub fn list_monitors() -> Result<Vec<MonitorInfo>, PlatformError> {
    Err(PlatformError::Unsupported(
        "Windows EnumDisplayMonitors runtime requires Windows host".into(),
    ))
}

pub fn list_visible_windows() -> Result<Vec<WindowGeometry>, PlatformError> {
    Err(PlatformError::Unsupported(
        "Windows EnumWindows runtime requires Windows host".into(),
    ))
}
