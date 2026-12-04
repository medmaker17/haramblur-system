// HaramBlur System - Local Offline Model Manager
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)
// Derived from https://github.com/alganzory/HaramBlur

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("failed to read manifest at {path}: {source}")]
    ManifestIo {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("invalid manifest JSON at {path}: {source}")]
    ManifestParse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("missing model asset: {0}")]
    MissingFile(PathBuf),
    #[error("I/O error reading {path}: {source}")]
    AssetIo {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("size mismatch for {path}: expected {expected} bytes, got {actual} bytes")]
    SizeMismatch {
        path: PathBuf,
        expected: u64,
        actual: u64,
    },
    #[error("SHA-256 checksum mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        actual: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelFileEntry {
    pub relative_path: String,
    pub bytes: u64,
    pub sha256: String,
    pub upstream_commit: String,
    pub license: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelManifest {
    pub schema_version: u32,
    pub files: Vec<ModelFileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationReport {
    pub verified_files: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedModelPaths {
    pub root_dir: PathBuf,
    pub nsfwjs_model_json: PathBuf,
    pub human_models_dir: PathBuf,
    pub vendor_human_js: PathBuf,
}

pub struct ModelManager {
    root_dir: PathBuf,
    manifest: ModelManifest,
}

impl ModelManager {
    /// Opens the local `model-manager` root directory and parses `models/manifest.json`.
    pub fn open(root_dir: impl AsRef<Path>) -> Result<Self, ModelError> {
        let root_dir = root_dir.as_ref().to_path_buf();
        let manifest_path = root_dir.join("models").join("manifest.json");
        let raw = fs::read_to_string(&manifest_path).map_err(|source| ModelError::ManifestIo {
            path: manifest_path.clone(),
            source,
        })?;
        let manifest: ModelManifest =
            serde_json::from_str(&raw).map_err(|source| ModelError::ManifestParse {
                path: manifest_path,
                source,
            })?;
        Ok(Self { root_dir, manifest })
    }

    pub fn manifest(&self) -> &ModelManifest {
        &self.manifest
    }

    /// Verifies that every local model and vendored runtime exists, matches its expected byte size,
    /// and passes SHA-256 integrity verification with zero network access.
    pub fn verify_all(&self) -> Result<VerificationReport, ModelError> {
        let mut total_bytes: u64 = 0;

        for entry in &self.manifest.files {
            let full_path = self.root_dir.join(&entry.relative_path);
            let metadata = fs::metadata(&full_path).map_err(|err| {
                if err.kind() == io::ErrorKind::NotFound {
                    ModelError::MissingFile(full_path.clone())
                } else {
                    ModelError::AssetIo {
                        path: full_path.clone(),
                        source: err,
                    }
                }
            })?;

            let actual_bytes = metadata.len();
            if actual_bytes != entry.bytes {
                return Err(ModelError::SizeMismatch {
                    path: full_path,
                    expected: entry.bytes,
                    actual: actual_bytes,
                });
            }

            let actual_sha256 = sha256_file(&full_path)?;
            if actual_sha256 != entry.sha256 {
                return Err(ModelError::ChecksumMismatch {
                    path: full_path,
                    expected: entry.sha256.clone(),
                    actual: actual_sha256,
                });
            }

            total_bytes += actual_bytes;
        }

        Ok(VerificationReport {
            verified_files: self.manifest.files.len(),
            total_bytes,
        })
    }

    /// Verifies all files and returns canonical local paths for the detection worker.
    pub fn resolve_model_paths(&self) -> Result<ResolvedModelPaths, ModelError> {
        self.verify_all()?;
        Ok(ResolvedModelPaths {
            root_dir: self.root_dir.clone(),
            nsfwjs_model_json: self.root_dir.join("models/nsfwjs/model.json"),
            human_models_dir: self.root_dir.join("models/human"),
            vendor_human_js: self.root_dir.join("vendor/human.js"),
        })
    }
}

fn sha256_file(path: &Path) -> Result<String, ModelError> {
    let file = File::open(path).map_err(|source| ModelError::AssetIo {
        path: path.to_path_buf(),
        source,
    })?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|source| ModelError::AssetIo {
            path: path.to_path_buf(),
            source,
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::Write;
    use tempfile::TempDir;

    fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            let dest_path = dst.join(entry.file_name());
            if ty.is_dir() {
                copy_dir_recursive(&entry.path(), &dest_path)?;
            } else {
                fs::copy(entry.path(), dest_path)?;
            }
        }
        Ok(())
    }

    #[test]
    fn bundled_models_verify_cleanly_offline() {
        let manager = ModelManager::open(env!("CARGO_MANIFEST_DIR")).expect("manifest should open");
        let report = manager.verify_all().expect("all bundled models must pass SHA-256");
        assert_eq!(report.verified_files, 11);
        assert!(report.total_bytes > 24_000_000);

        let paths = manager.resolve_model_paths().expect("paths resolve");
        assert!(paths.nsfwjs_model_json.is_file());
        assert!(paths.human_models_dir.join("blazeface.json").is_file());
        assert!(paths.human_models_dir.join("faceres.json").is_file());
        assert!(paths.vendor_human_js.is_file());
    }

    #[test]
    fn missing_file_is_detected() {
        let tmp = TempDir::new().unwrap();
        copy_dir_recursive(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("models"),
            &tmp.path().join("models"),
        )
        .unwrap();
        copy_dir_recursive(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor"),
            &tmp.path().join("vendor"),
        )
        .unwrap();

        fs::remove_file(tmp.path().join("models/human/blazeface.bin")).unwrap();
        let manager = ModelManager::open(tmp.path()).unwrap();
        let err = manager.verify_all().unwrap_err();
        assert!(matches!(err, ModelError::MissingFile(_)));
    }

    #[test]
    fn tampered_byte_triggers_checksum_mismatch() {
        let tmp = TempDir::new().unwrap();
        copy_dir_recursive(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("models"),
            &tmp.path().join("models"),
        )
        .unwrap();
        copy_dir_recursive(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor"),
            &tmp.path().join("vendor"),
        )
        .unwrap();

        let target = tmp.path().join("models/human/blazeface.json");
        let mut data = fs::read(&target).unwrap();
        data[0] = if data[0] == b'{' { b' ' } else { b'{' };
        let mut f = OpenOptions::new().write(true).truncate(true).open(&target).unwrap();
        f.write_all(&data).unwrap();

        let manager = ModelManager::open(tmp.path()).unwrap();
        let err = manager.verify_all().unwrap_err();
        assert!(matches!(err, ModelError::ChecksumMismatch { .. }));
    }
}
