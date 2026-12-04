// HaramBlur System - Extracted Upstream HaramBlur Detection Predicates
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)
// Derived from https://github.com/alganzory/HaramBlur (src/modules/detector.js)

import type {
  DetectionConfig,
  FaceDetection,
  NsfwCategoryToggles,
  NsfwClassConfig,
  NsfwClassPrediction,
  PixelBox,
} from './types.js';

/**
 * Exact upstream HaramBlur NSFW class thresholds (`src/modules/detector.js:55-86`).
 * `factor` is `strictness * (isVideo ? 0.75 : 1)`.
 */
export function getNsfwClasses(factor = 0): Record<number, NsfwClassConfig> {
  return {
    0: {
      className: 'Drawing',
      nsfw: false,
      thresh: 0.5,
    },
    1: {
      className: 'Hentai',
      nsfw: true,
      thresh: 0.5 + (1 - factor) * 0.5,
    },
    2: {
      className: 'Neutral',
      nsfw: false,
      thresh: 0.5 + factor * 0.5,
    },
    3: {
      className: 'Porn',
      nsfw: true,
      thresh: 0.1 + (1 - factor) * 0.4,
    },
    4: {
      className: 'Sexy',
      nsfw: true,
      thresh: 0.1 + (1 - factor) * 0.4,
    },
  };
}

/**
 * Exact upstream `containsNsfw` decision (`src/modules/detector.js:307-327`),
 * extended with optional per-category toggles (`hentai`, `porn`, `sexy`).
 * When all 3 categories are enabled, behavior is 100% identical to upstream.
 */
export function containsNsfw(
  nsfwDetections: readonly NsfwClassPrediction[] | undefined,
  strictness: number,
  options?: {
    isVideo?: boolean;
    categories?: NsfwCategoryToggles;
  },
): boolean {
  if (!nsfwDetections?.length) return false;
  const factor = strictness * (options?.isVideo ? 0.75 : 1);
  const categories = options?.categories;

  let highestNsfwDelta = 0;
  let highestSfwDelta = 0;

  const nsfwClasses = getNsfwClasses(factor);
  for (const det of nsfwDetections) {
    const cls = nsfwClasses[det.id];
    if (!cls) continue;

    if (cls.nsfw) {
      if (categories) {
        if (cls.className === 'Hentai' && !categories.hentai) continue;
        if (cls.className === 'Porn' && !categories.porn) continue;
        if (cls.className === 'Sexy' && !categories.sexy) continue;
      }
      highestNsfwDelta = Math.max(highestNsfwDelta, det.probability - cls.thresh);
    } else {
      highestSfwDelta = Math.max(highestSfwDelta, det.probability - cls.thresh);
    }
  }

  return highestNsfwDelta > highestSfwDelta;
}

/**
 * Exact upstream `genderPredicate` (`src/modules/detector.js:329-346`).
 */
export function genderPredicate(
  gender: string | undefined,
  score: number | undefined,
  detectMale: boolean,
  detectFemale: boolean,
): boolean {
  const safeScore = score ?? 0;
  const mPredicate =
    (gender === 'male' && safeScore > 0.3) ||
    (gender === 'female' && safeScore < 0.2);

  const fePredicate = gender === 'female' && safeScore > 0.25;

  if (detectMale && detectFemale) return mPredicate || fePredicate;
  if (detectMale && !detectFemale) return mPredicate;
  if (!detectMale && detectFemale) return fePredicate;
  return false;
}

export interface RawHumanFace {
  box: [number, number, number, number];
  age?: number;
  gender?: string;
  genderScore?: number;
  boxScore?: number;
  score?: number;
}

/**
 * Expands a bounding box by `paddingPct` (default 15% on each side) and clamps to frame bounds.
 */
export function padAndClampBox(
  box: PixelBox,
  paddingPct: number,
  frameWidth: number,
  frameHeight: number,
): PixelBox {
  const padFrac = Math.max(0, paddingPct) / 100;
  const padX = box.width * padFrac;
  const padY = box.height * padFrac;

  const x0 = Math.max(0, Math.floor(box.x - padX));
  const y0 = Math.max(0, Math.floor(box.y - padY));
  const x1 = Math.min(frameWidth, Math.ceil(box.x + box.width + padX));
  const y1 = Math.min(frameHeight, Math.ceil(box.y + box.height + padY));

  return {
    x: x0,
    y: y0,
    width: Math.max(0, x1 - x0),
    height: Math.max(0, y1 - y0),
  };
}

/**
 * Extracts all matching adult faces (`age > minFaceAge`, default 20) with their exact
 * BlazeFace bounding boxes and padded boxes. Unlike upstream (which returned a boolean),
 * this preserves every detected bounding box for the desktop overlay.
 */
export function extractMatchingFaces(
  faces: readonly RawHumanFace[] | undefined,
  frameWidth: number,
  frameHeight: number,
  config: Pick<
    DetectionConfig,
    'blurMale' | 'blurFemale' | 'minFaceAge' | 'faceBoxPaddingPct' | 'confidenceThreshold'
  >,
): FaceDetection[] {
  if (!faces?.length) return [];
  if (!config.blurMale && !config.blurFemale) return [];

  const matched: FaceDetection[] = [];
  for (const face of faces) {
    const age = face.age ?? 0;
    const boxScore = face.boxScore ?? face.score ?? 1;
    if (boxScore < config.confidenceThreshold) continue;
    if (age <= config.minFaceAge) continue;
    if (!genderPredicate(face.gender, face.genderScore, config.blurMale, config.blurFemale)) {
      continue;
    }

    const [rawX, rawY, rawW, rawH] = face.box;
    const clampedX = Math.max(0, Math.floor(rawX));
    const clampedY = Math.max(0, Math.floor(rawY));
    const clampedW = Math.max(0, Math.min(frameWidth - clampedX, Math.ceil(rawW)));
    const clampedH = Math.max(0, Math.min(frameHeight - clampedY, Math.ceil(rawH)));
    if (clampedW === 0 || clampedH === 0) continue;

    const box: PixelBox = {
      x: clampedX,
      y: clampedY,
      width: clampedW,
      height: clampedH,
    };
    const paddedBox = padAndClampBox(
      box,
      config.faceBoxPaddingPct,
      frameWidth,
      frameHeight,
    );

    const gender: 'male' | 'female' | 'unknown' =
      face.gender === 'male' || face.gender === 'female' ? face.gender : 'unknown';

    matched.push({
      box,
      paddedBox,
      age,
      gender,
      genderScore: face.genderScore ?? 0,
      boxScore,
    });
  }

  return matched;
}

/**
 * Normalized mean squared pixel difference in [0, 1] between two equal-length RGB buffers.
 * Replaces upstream's broken 4D-shape-check skip logic cleanly.
 */
export function computeFrameDiffScore(prev: Uint8Array, curr: Uint8Array): number {
  if (prev.length !== curr.length || prev.length === 0) return 1;
  let sumSq = 0;
  for (let i = 0; i < prev.length; i++) {
    const d = (curr[i] - prev[i]) / 255;
    sumSq += d * d;
  }
  return sumSq / prev.length;
}
