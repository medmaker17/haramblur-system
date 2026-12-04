// HaramBlur System - Detection Engine Types
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

export type NsfwClassName = 'Drawing' | 'Hentai' | 'Neutral' | 'Porn' | 'Sexy';

export interface NsfwClassConfig {
  className: NsfwClassName;
  nsfw: boolean;
  thresh: number;
}

export interface NsfwClassPrediction {
  id: number;
  className: NsfwClassName;
  probability: number;
}

export interface NsfwCategoryToggles {
  hentai: boolean;
  porn: boolean;
  sexy: boolean;
}

export interface PixelBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface FaceDetection {
  box: PixelBox;
  paddedBox: PixelBox;
  age: number;
  gender: 'male' | 'female' | 'unknown';
  genderScore: number;
  boxScore: number;
}

export interface CropRegion {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface CropNsfwResult {
  cropId: string;
  region: CropRegion;
  isNsfw: boolean;
  topClasses: NsfwClassPrediction[];
  inferenceMs: number;
}

export interface DetectionConfig {
  strictness: number;
  confidenceThreshold: number;
  blurNsfw: boolean;
  nsfwCategories: NsfwCategoryToggles;
  blurFemale: boolean;
  blurMale: boolean;
  minFaceAge: number;
  faceBoxPaddingPct: number;
  maxFaces: number;
  isVideo: boolean;
}

export interface DetectFrameRequest {
  type: 'detect_frame';
  requestId: string;
  frameWidth: number;
  frameHeight: number;
  channels: 3;
  crops: CropRegion[];
  config: DetectionConfig;
}

export interface HealthRequest {
  type: 'health';
  requestId: string;
}

export interface ShutdownRequest {
  type: 'shutdown';
  requestId: string;
}

export type IpcRequestHeader = DetectFrameRequest | HealthRequest | ShutdownRequest;

export interface WorkerHealthInfo {
  backend: string;
  webglVendor: string | null;
  webglRenderer: string | null;
  modelsLoaded: boolean;
  offlineLocked: boolean;
  blockedExternalRequests: number;
  numTensors: number;
  numBytes: number;
  uptimeMs: number;
}

export interface DetectFrameResponse {
  type: 'detect_frame_result';
  requestId: string;
  faces: FaceDetection[];
  nsfwCrops: CropNsfwResult[];
  faceInferenceMs: number;
  totalInferenceMs: number;
  numTensors: number;
  numBytes: number;
}

export interface HealthResponse {
  type: 'health_result';
  requestId: string;
  health: WorkerHealthInfo;
}

export interface ShutdownResponse {
  type: 'shutdown_ack';
  requestId: string;
}

export interface ErrorResponse {
  type: 'error';
  requestId: string;
  message: string;
}

export type IpcResponse =
  | DetectFrameResponse
  | HealthResponse
  | ShutdownResponse
  | ErrorResponse;
