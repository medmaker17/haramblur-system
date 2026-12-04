// HaramBlur System - SQLite Settings Store & Domain Configuration
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)
// Derived from https://github.com/alganzory/HaramBlur

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("filesystem error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid setting value: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DetectionMode {
    Balanced,
    Strict,
    Custom,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlurStyle {
    Gaussian,
    Pixelation,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MultiMonitorMode {
    All,
    PrimaryOnly,
    Selected,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    En,
    Ar,
    Tr,
    Ur,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProcessingResolution {
    #[serde(rename = "540p")]
    R540p,
    #[serde(rename = "720p")]
    R720p,
    #[serde(rename = "1080p")]
    R1080p,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InferenceBackend {
    Auto,
    Webgl2,
    Wasm,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    Eco,
    Balanced,
    HighAccuracy,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NsfwCategoryToggles {
    pub hentai: bool,
    pub porn: bool,
    pub sexy: bool,
}

impl Default for NsfwCategoryToggles {
    fn default() -> Self {
        Self {
            hentai: true,
            porn: true,
            sexy: true,
        }
    }
}

/// Complete desktop application configuration preserving all 13 upstream HaramBlur settings
/// plus desktop-specific capture, overlay, tracking, and performance controls.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    // --- Detection (Upstream HaramBlur parity) ---
    pub status: bool,
    pub strictness: f32,
    pub confidence_threshold: f32,
    pub blur_nsfw: bool,
    pub nsfw_categories: NsfwCategoryToggles,
    pub blur_female: bool,
    pub blur_male: bool,
    pub min_face_age: u8,
    pub face_box_padding_pct: u8,
    pub max_faces: u8,
    pub blurry_start_mode: bool,
    pub blur_images: bool,
    pub blur_videos: bool,
    pub detection_mode: DetectionMode,

    // --- Blur & Display ---
    pub blur_style: BlurStyle,
    pub blur_amount: u8,
    pub gray: bool,
    pub selected_monitors: Vec<String>,
    pub multi_monitor_mode: MultiMonitorMode,
    pub screen_share_warning_ack: bool,

    // --- Application ---
    pub start_with_system: bool,
    pub hotkey_hold_peek: String,
    pub hotkey_pause_resume: String,
    pub excluded_apps: Vec<String>,
    pub offline_mode: bool,
    pub language: Language,
    pub theme: Theme,

    // --- Performance & IoU+EMA Tracking ---
    pub processing_resolution: ProcessingResolution,
    pub frame_interval_ms: u32,
    pub inference_backend: InferenceBackend,
    pub performance_profile: PerformanceProfile,
    pub tracker_iou_threshold: f32,
    pub tracker_ema_alpha: f32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            status: true,
            strictness: 0.5,
            confidence_threshold: 0.25,
            blur_nsfw: true,
            nsfw_categories: NsfwCategoryToggles::default(),
            blur_female: true,
            blur_male: false,
            min_face_age: 20,
            face_box_padding_pct: 15,
            max_faces: 10,
            blurry_start_mode: false,
            blur_images: true,
            blur_videos: true,
            detection_mode: DetectionMode::Balanced,

            blur_style: BlurStyle::Gaussian,
            blur_amount: 20,
            gray: true,
            selected_monitors: Vec::new(),
            multi_monitor_mode: MultiMonitorMode::All,
            screen_share_warning_ack: false,

            start_with_system: false,
            hotkey_hold_peek: "Super+Alt+P".to_string(),
            hotkey_pause_resume: "Super+Shift+H".to_string(),
            excluded_apps: Vec::new(),
            offline_mode: true,
            language: Language::En,
            theme: Theme::System,

            processing_resolution: ProcessingResolution::R720p,
            frame_interval_ms: 150,
            inference_backend: InferenceBackend::Auto,
            performance_profile: PerformanceProfile::Balanced,
            tracker_iou_threshold: 0.30,
            tracker_ema_alpha: 0.45,
        }
    }
}

impl AppSettings {
    pub fn validate(&self) -> Result<(), SettingsError> {
        if !(0.1..=1.0).contains(&self.strictness) {
            return Err(SettingsError::Validation(format!(
                "strictness must be between 0.1 and 1.0, got {}",
                self.strictness
            )));
        }
        if !(0.05..=0.95).contains(&self.confidence_threshold) {
            return Err(SettingsError::Validation(format!(
                "confidence_threshold must be between 0.05 and 0.95, got {}",
                self.confidence_threshold
            )));
        }
        if !(10..=30).contains(&self.blur_amount) {
            return Err(SettingsError::Validation(format!(
                "blur_amount must be between 10 and 30, got {}",
                self.blur_amount
            )));
        }
        if self.face_box_padding_pct > 100 {
            return Err(SettingsError::Validation(format!(
                "face_box_padding_pct must be <= 100, got {}",
                self.face_box_padding_pct
            )));
        }
        if !(1..=50).contains(&self.max_faces) {
            return Err(SettingsError::Validation(format!(
                "max_faces must be between 1 and 50, got {}",
                self.max_faces
            )));
        }
        if !(33..=1000).contains(&self.frame_interval_ms) {
            return Err(SettingsError::Validation(format!(
                "frame_interval_ms must be between 33 and 1000, got {}",
                self.frame_interval_ms
            )));
        }
        if !(0.05..=0.95).contains(&self.tracker_iou_threshold) {
            return Err(SettingsError::Validation(format!(
                "tracker_iou_threshold must be between 0.05 and 0.95, got {}",
                self.tracker_iou_threshold
            )));
        }
        if !(0.05..=1.0).contains(&self.tracker_ema_alpha) {
            return Err(SettingsError::Validation(format!(
                "tracker_ema_alpha must be between 0.05 and 1.0, got {}",
                self.tracker_ema_alpha
            )));
        }
        Ok(())
    }
}

pub struct SettingsStore {
    conn: Connection,
    db_path: PathBuf,
}

impl SettingsStore {
    /// Opens or creates the SQLite settings database, runs idempotent migrations,
    /// and enforces strict local permissions (0o700 dir / 0o600 file on Unix).
    pub fn open(db_path: impl AsRef<Path>) -> Result<Self, SettingsError> {
        let db_path = db_path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|source| SettingsError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
                enforce_dir_permissions(parent)?;
            }
        }

        let conn = Connection::open(&db_path)?;
        enforce_file_permissions(&db_path)?;

        let store = Self { conn, db_path };
        store.migrate()?;
        Ok(store)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn migrate(&self) -> Result<(), SettingsError> {
        self.conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS schema_migrations (
                 version INTEGER PRIMARY KEY,
                 applied_at TEXT NOT NULL DEFAULT (datetime('now'))
             );",
        )?;

        let current_version: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )?;

        if current_version < 1 {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS app_settings (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     settings_json TEXT NOT NULL,
                     updated_at TEXT NOT NULL DEFAULT (datetime('now'))
                 );
                 CREATE TABLE IF NOT EXISTS runtime_state (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL,
                     updated_at TEXT NOT NULL DEFAULT (datetime('now'))
                 );
                 INSERT INTO schema_migrations (version) VALUES (1);",
            )?;
        }

        Ok(())
    }

    pub fn load(&self) -> Result<AppSettings, SettingsError> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT settings_json FROM app_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;

        match json {
            Some(raw) => {
                let settings: AppSettings = serde_json::from_str(&raw)?;
                settings.validate()?;
                Ok(settings)
            }
            None => {
                let defaults = AppSettings::default();
                self.save(&defaults)?;
                Ok(defaults)
            }
        }
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), SettingsError> {
        settings.validate()?;
        let json = serde_json::to_string_pretty(settings)?;
        self.conn.execute(
            "INSERT INTO app_settings (id, settings_json, updated_at)
             VALUES (1, ?1, datetime('now'))
             ON CONFLICT(id) DO UPDATE SET
               settings_json = excluded.settings_json,
               updated_at = datetime('now')",
            params![json],
        )?;
        Ok(())
    }

    pub fn get_restore_token(&self) -> Result<Option<String>, SettingsError> {
        let token = self
            .conn
            .query_row(
                "SELECT value FROM runtime_state WHERE key = 'portal_restore_token'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(token)
    }

    pub fn set_restore_token(&self, token: Option<&str>) -> Result<(), SettingsError> {
        match token {
            Some(value) => {
                self.conn.execute(
                    "INSERT INTO runtime_state (key, value, updated_at)
                     VALUES ('portal_restore_token', ?1, datetime('now'))
                     ON CONFLICT(key) DO UPDATE SET
                       value = excluded.value,
                       updated_at = datetime('now')",
                    params![value],
                )?;
            }
            None => {
                self.conn.execute(
                    "DELETE FROM runtime_state WHERE key = 'portal_restore_token'",
                    [],
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(unix)]
fn enforce_dir_permissions(dir: &Path) -> Result<(), SettingsError> {
    use std::os::unix::fs::PermissionsExt;
    let perms = fs::Permissions::from_mode(0o700);
    fs::set_permissions(dir, perms).map_err(|source| SettingsError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

#[cfg(not(unix))]
fn enforce_dir_permissions(_dir: &Path) -> Result<(), SettingsError> {
    Ok(())
}

#[cfg(unix)]
fn enforce_file_permissions(file: &Path) -> Result<(), SettingsError> {
    use std::os::unix::fs::PermissionsExt;
    let perms = fs::Permissions::from_mode(0o600);
    fs::set_permissions(file, perms).map_err(|source| SettingsError::Io {
        path: file.to_path_buf(),
        source,
    })
}

#[cfg(not(unix))]
fn enforce_file_permissions(_file: &Path) -> Result<(), SettingsError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn defaults_and_roundtrip_persist_across_reopen() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("nested").join("haramblur.db");

        {
            let store = SettingsStore::open(&db_path).unwrap();
            let loaded = store.load().unwrap();
            assert_eq!(loaded, AppSettings::default());
            assert_eq!(loaded.face_box_padding_pct, 15);
            assert_eq!(loaded.min_face_age, 20);
            assert!(loaded.gray);
            assert!(loaded.offline_mode);

            let mut updated = loaded;
            updated.strictness = 0.8;
            updated.blur_male = true;
            updated.blur_style = BlurStyle::Pixelation;
            updated.language = Language::Ar;
            updated.excluded_apps = vec!["gimp".to_string(), "org.kde.krita".to_string()];
            store.save(&updated).unwrap();
        }

        // Reopen DB from disk and verify exact round-trip
        let reopened = SettingsStore::open(&db_path).unwrap();
        let reloaded = reopened.load().unwrap();
        assert!((reloaded.strictness - 0.8).abs() < f32::EPSILON);
        assert!(reloaded.blur_male);
        assert_eq!(reloaded.blur_style, BlurStyle::Pixelation);
        assert_eq!(reloaded.language, Language::Ar);
        assert_eq!(reloaded.excluded_apps, vec!["gimp", "org.kde.krita"]);
    }

    #[test]
    fn validation_rejects_out_of_range_values() {
        let tmp = TempDir::new().unwrap();
        let store = SettingsStore::open(tmp.path().join("test.db")).unwrap();

        let mut invalid = AppSettings::default();
        invalid.blur_amount = 99;
        assert!(matches!(
            store.save(&invalid),
            Err(SettingsError::Validation(_))
        ));

        let mut invalid2 = AppSettings::default();
        invalid2.strictness = 1.5;
        assert!(matches!(
            store.save(&invalid2),
            Err(SettingsError::Validation(_))
        ));
    }

    #[test]
    fn restore_token_lifecycle() {
        let tmp = TempDir::new().unwrap();
        let store = SettingsStore::open(tmp.path().join("tokens.db")).unwrap();
        assert_eq!(store.get_restore_token().unwrap(), None);

        store.set_restore_token(Some("pipewire-token-123")).unwrap();
        assert_eq!(
            store.get_restore_token().unwrap().as_deref(),
            Some("pipewire-token-123")
        );

        store.set_restore_token(None).unwrap();
        assert_eq!(store.get_restore_token().unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn enforces_0600_permissions_on_sqlite_file() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("secure").join("settings.db");
        let _store = SettingsStore::open(&db_path).unwrap();

        let file_mode = fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(file_mode, 0o600);
        let dir_mode = fs::metadata(db_path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
    }
}
