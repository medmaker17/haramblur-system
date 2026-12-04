// HaramBlur System - XDG Autostart Management
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use crate::PlatformError;
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_autostart_dir() -> Option<PathBuf> {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config_home.join("autostart"))
}

pub fn set_autostart_in_dir(
    autostart_dir: &Path,
    enabled: bool,
    exec_path: &str,
) -> Result<(), PlatformError> {
    let desktop_file = autostart_dir.join("haramblur-system.desktop");
    if enabled {
        fs::create_dir_all(autostart_dir)?;
        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=HaramBlur System\n\
             Comment=System-wide offline visual content protection\n\
             Exec={exec_path}\n\
             Terminal=false\n\
             Categories=Utility;Security;\n\
             X-GNOME-Autostart-enabled=true\n"
        );
        fs::write(desktop_file, content)?;
    } else if desktop_file.exists() {
        fs::remove_file(desktop_file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn autostart_desktop_file_create_and_remove() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("autostart");
        set_autostart_in_dir(&dir, true, "/usr/bin/haramblur-system").unwrap();
        let path = dir.join("haramblur-system.desktop");
        assert!(path.is_file());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("Exec=/usr/bin/haramblur-system"));

        set_autostart_in_dir(&dir, false, "/usr/bin/haramblur-system").unwrap();
        assert!(!path.exists());
    }
}
