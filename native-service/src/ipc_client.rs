// HaramBlur System - Rust Binary IPC Client for Detection Worker
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;
use thiserror::Error;

pub const MAX_IPC_FRAME_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("IPC I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("IPC JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IPC frame exceeds max size ({0} bytes)")]
    FrameTooLarge(usize),
    #[error("detection worker returned error: {0}")]
    WorkerError(String),
    #[error("unexpected IPC response variant")]
    UnexpectedResponse,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NsfwCategoryToggles {
    pub hentai: bool,
    pub porn: bool,
    pub sexy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DetectionConfig {
    pub strictness: f32,
    pub confidence_threshold: f32,
    pub blur_nsfw: bool,
    pub nsfw_categories: NsfwCategoryToggles,
    pub blur_female: bool,
    pub blur_male: bool,
    pub min_face_age: u8,
    pub face_box_padding_pct: u8,
    pub max_faces: u8,
    pub is_video: bool,
}

impl Default for DetectionConfig {
    fn default() -> Self {
        Self {
            strictness: 0.5,
            confidence_threshold: 0.25,
            blur_nsfw: true,
            nsfw_categories: NsfwCategoryToggles {
                hentai: true,
                porn: true,
                sexy: true,
            },
            blur_female: true,
            blur_male: false,
            min_face_age: 20,
            face_box_padding_pct: 15,
            max_faces: 10,
            is_video: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CropRegion {
    pub id: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PixelBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FaceDetection {
    pub box_rect: Option<PixelBox>,
    #[serde(rename = "box")]
    pub raw_box: PixelBox,
    pub padded_box: PixelBox,
    pub age: f32,
    pub gender: String,
    pub gender_score: f32,
    pub box_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NsfwClassPrediction {
    pub id: u32,
    pub class_name: String,
    pub probability: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CropNsfwResult {
    pub crop_id: String,
    pub region: CropRegion,
    pub is_nsfw: bool,
    pub top_classes: Vec<NsfwClassPrediction>,
    pub inference_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkerHealthInfo {
    pub backend: String,
    pub webgl_vendor: Option<String>,
    pub webgl_renderer: Option<String>,
    pub models_loaded: bool,
    pub offline_locked: bool,
    pub blocked_external_requests: u64,
    pub num_tensors: u64,
    pub num_bytes: u64,
    pub uptime_ms: u64,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum RequestHeader<'a> {
    Health {
        #[serde(rename = "requestId")]
        request_id: &'a str,
    },
    DetectFrame {
        #[serde(rename = "requestId")]
        request_id: &'a str,
        #[serde(rename = "frameWidth")]
        frame_width: u32,
        #[serde(rename = "frameHeight")]
        frame_height: u32,
        channels: u8,
        crops: &'a [CropRegion],
        config: &'a DetectionConfig,
    },
    Shutdown {
        #[serde(rename = "requestId")]
        request_id: &'a str,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcResponse {
    HealthResult {
        #[serde(rename = "requestId")]
        request_id: String,
        health: WorkerHealthInfo,
    },
    DetectFrameResult {
        #[serde(rename = "requestId")]
        request_id: String,
        faces: Vec<FaceDetection>,
        #[serde(rename = "nsfwCrops")]
        nsfw_crops: Vec<CropNsfwResult>,
        #[serde(rename = "faceInferenceMs")]
        face_inference_ms: f64,
        #[serde(rename = "totalInferenceMs")]
        total_inference_ms: f64,
        #[serde(rename = "numTensors")]
        num_tensors: u64,
        #[serde(rename = "numBytes")]
        num_bytes: u64,
    },
    ShutdownAck {
        #[serde(rename = "requestId")]
        request_id: String,
    },
    Error {
        #[serde(rename = "requestId")]
        request_id: String,
        message: String,
    },
}

#[derive(Debug, Clone)]
pub struct DetectFrameOutput {
    pub faces: Vec<FaceDetection>,
    pub nsfw_crops: Vec<CropNsfwResult>,
    pub face_inference_ms: f64,
    pub total_inference_ms: f64,
    pub num_tensors: u64,
    pub num_bytes: u64,
}

pub fn encode_request_frame(header_json: &[u8], payload: &[u8]) -> Result<Vec<u8>, IpcError> {
    let body_len = 4usize
        .checked_add(header_json.len())
        .and_then(|v| v.checked_add(payload.len()))
        .ok_or(IpcError::FrameTooLarge(usize::MAX))?;

    if body_len > MAX_IPC_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(body_len));
    }

    let mut out = Vec::with_capacity(4 + body_len);
    out.extend_from_slice(&(body_len as u32).to_le_bytes());
    out.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    out.extend_from_slice(header_json);
    out.extend_from_slice(payload);
    Ok(out)
}

pub struct DetectionIpcClient {
    stream: UnixStream,
    next_id: u64,
}

impl DetectionIpcClient {
    pub fn connect(socket_path: impl AsRef<Path>) -> Result<Self, IpcError> {
        let stream = UnixStream::connect(socket_path)?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;
        stream.set_read_timeout(Some(Duration::from_secs(35)))?;
        Ok(Self { stream, next_id: 1 })
    }

    fn next_request_id(&mut self, prefix: &str) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("{prefix}-{id}")
    }

    fn send_and_recv(
        &mut self,
        header: &RequestHeader<'_>,
        payload: &[u8],
    ) -> Result<IpcResponse, IpcError> {
        let header_json = serde_json::to_vec(header)?;
        let frame = encode_request_frame(&header_json, payload)?;
        self.stream.write_all(&frame)?;
        self.stream.flush()?;

        let mut len_buf = [0u8; 4];
        self.stream.read_exact(&mut len_buf)?;
        let resp_len = u32::from_le_bytes(len_buf) as usize;
        if resp_len > MAX_IPC_FRAME_BYTES {
            return Err(IpcError::FrameTooLarge(resp_len));
        }
        let mut resp_buf = vec![0u8; resp_len];
        self.stream.read_exact(&mut resp_buf)?;

        let parsed: IpcResponse = serde_json::from_slice(&resp_buf)?;
        if let IpcResponse::Error { message, .. } = parsed {
            return Err(IpcError::WorkerError(message));
        }
        Ok(parsed)
    }

    pub fn health(&mut self) -> Result<WorkerHealthInfo, IpcError> {
        let req_id = self.next_request_id("health");
        let resp = self.send_and_recv(&RequestHeader::Health { request_id: &req_id }, &[])?;
        match resp {
            IpcResponse::HealthResult { health, .. } => Ok(health),
            _ => Err(IpcError::UnexpectedResponse),
        }
    }

    pub fn detect_frame(
        &mut self,
        rgb_bytes: &[u8],
        frame_width: u32,
        frame_height: u32,
        crops: &[CropRegion],
        config: &DetectionConfig,
    ) -> Result<DetectFrameOutput, IpcError> {
        let req_id = self.next_request_id("frame");
        let resp = self.send_and_recv(
            &RequestHeader::DetectFrame {
                request_id: &req_id,
                frame_width,
                frame_height,
                channels: 3,
                crops,
                config,
            },
            rgb_bytes,
        )?;
        match resp {
            IpcResponse::DetectFrameResult {
                faces,
                nsfw_crops,
                face_inference_ms,
                total_inference_ms,
                num_tensors,
                num_bytes,
                ..
            } => Ok(DetectFrameOutput {
                faces,
                nsfw_crops,
                face_inference_ms,
                total_inference_ms,
                num_tensors,
                num_bytes,
            }),
            _ => Err(IpcError::UnexpectedResponse),
        }
    }

    pub fn shutdown(&mut self) -> Result<(), IpcError> {
        let req_id = self.next_request_id("shutdown");
        let resp = self.send_and_recv(&RequestHeader::Shutdown { request_id: &req_id }, &[])?;
        match resp {
            IpcResponse::ShutdownAck { .. } => Ok(()),
            _ => Err(IpcError::UnexpectedResponse),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_frame_encoding_matches_protocol_layout() {
        let header = br#"{"type":"health","requestId":"h1"}"#;
        let payload = [10u8, 20, 30];
        let frame = encode_request_frame(header, &payload).unwrap();

        let body_len = u32::from_le_bytes(frame[0..4].try_into().unwrap()) as usize;
        let header_len = u32::from_le_bytes(frame[4..8].try_into().unwrap()) as usize;
        assert_eq!(body_len, 4 + header.len() + payload.len());
        assert_eq!(header_len, header.len());
        assert_eq!(&frame[8..8 + header_len], header);
        assert_eq!(&frame[8 + header_len..], &payload);
    }

    #[test]
    fn live_worker_ipc_roundtrip_if_socket_env_provided() {
        let Ok(socket_path) = std::env::var("HARAMBLUR_TEST_SOCKET") else {
            return;
        };
        let mut client = DetectionIpcClient::connect(&socket_path).expect("connect to worker");
        let health = client.health().expect("health query");
        assert!(health.models_loaded);
        assert!(health.offline_locked);

        let rgb = vec![128u8; 224 * 224 * 3];
        let out = client
            .detect_frame(&rgb, 224, 224, &[], &DetectionConfig::default())
            .expect("detect_frame");
        assert_eq!(out.nsfw_crops.len(), 1);
        assert!(!out.nsfw_crops[0].top_classes.is_empty());
    }
}
