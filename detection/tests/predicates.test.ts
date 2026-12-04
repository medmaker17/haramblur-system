// HaramBlur System - Unit Tests for Extracted HaramBlur Predicates & Binary IPC
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

import { describe, expect, it } from 'vitest';
import {
  computeFrameDiffScore,
  containsNsfw,
  extractMatchingFaces,
  genderPredicate,
  getNsfwClasses,
  padAndClampBox,
} from '../src/predicates.js';
import {
  decodeRequestBody,
  decodeResponseBody,
  encodeRequestFrame,
  encodeResponseFrame,
  LengthPrefixedReader,
} from '../src/ipc-protocol.js';

describe('Upstream HaramBlur NSFW predicates parity', () => {
  it('matches exact upstream getNsfwClasses thresholds at strictness 0.5', () => {
    const c = getNsfwClasses(0.5);
    expect(c[0]).toEqual({ className: 'Drawing', nsfw: false, thresh: 0.5 });
    expect(c[1].thresh).toBeCloseTo(0.75);
    expect(c[2].thresh).toBeCloseTo(0.75);
    expect(c[3].thresh).toBeCloseTo(0.3);
    expect(c[4].thresh).toBeCloseTo(0.3);
  });

  it('triggers containsNsfw only when highestNsfwDelta > highestSfwDelta', () => {
    const preds = [
      { id: 2, className: 'Neutral' as const, probability: 0.6 },
      { id: 4, className: 'Sexy' as const, probability: 0.35 },
      { id: 0, className: 'Drawing' as const, probability: 0.05 },
    ];
    // At strictness 0.5: Sexy thresh = 0.30 -> delta = +0.05; Neutral thresh = 0.75 -> delta = -0.15
    expect(containsNsfw(preds, 0.5)).toBe(true);
    // At strictness 0.1: Sexy thresh = 0.46 -> delta < 0
    expect(containsNsfw(preds, 0.1)).toBe(false);
    // Video 0.75 multiplier lowers factor to 0.375: Sexy thresh = 0.35 -> delta = 0
    expect(containsNsfw(preds, 0.5, { isVideo: true })).toBe(false);
  });

  it('respects per-category toggles when configured', () => {
    const preds = [
      { id: 4, className: 'Sexy' as const, probability: 0.7 },
      { id: 2, className: 'Neutral' as const, probability: 0.3 },
    ];
    expect(
      containsNsfw(preds, 0.5, {
        categories: { hentai: true, porn: true, sexy: false },
      }),
    ).toBe(false);
    expect(
      containsNsfw(preds, 0.5, {
        categories: { hentai: true, porn: true, sexy: true },
      }),
    ).toBe(true);
  });
});

describe('Upstream HaramBlur genderPredicate & face extraction parity', () => {
  it('preserves exact asymmetric male/female thresholds', () => {
    expect(genderPredicate('male', 0.31, true, false)).toBe(true);
    expect(genderPredicate('male', 0.3, true, false)).toBe(false);
    expect(genderPredicate('female', 0.19, true, false)).toBe(true);
    expect(genderPredicate('female', 0.2, true, false)).toBe(false);

    expect(genderPredicate('female', 0.26, false, true)).toBe(true);
    expect(genderPredicate('female', 0.25, false, true)).toBe(false);
    expect(genderPredicate('male', 0.9, false, true)).toBe(false);
  });

  it('excludes minors (age <= 20) and pads + clamps face boxes by 15%', () => {
    const faces = [
      {
        box: [100, 100, 100, 100] as [number, number, number, number],
        age: 20, // excluded (must be > 20)
        gender: 'female',
        genderScore: 0.9,
        boxScore: 0.95,
      },
      {
        box: [100, 100, 100, 100] as [number, number, number, number],
        age: 25,
        gender: 'female',
        genderScore: 0.9,
        boxScore: 0.95,
      },
      {
        box: [580, 460, 60, 40] as [number, number, number, number],
        age: 30,
        gender: 'female',
        genderScore: 0.85,
        boxScore: 0.9,
      },
    ];

    const out = extractMatchingFaces(faces, 640, 480, {
      blurMale: false,
      blurFemale: true,
      minFaceAge: 20,
      faceBoxPaddingPct: 15,
      confidenceThreshold: 0.25,
    });

    expect(out).toHaveLength(2);
    expect(out[0].box).toEqual({ x: 100, y: 100, width: 100, height: 100 });
    expect(out[0].paddedBox).toEqual({ x: 85, y: 85, width: 130, height: 130 });
    // Edge face clamped to 640x480 (clampedH = 20, 15% padY = 3 -> y = 457, height = 23)
    expect(out[1].paddedBox).toEqual({ x: 571, y: 457, width: 69, height: 23 });
  });

  it('padAndClampBox handles 0% padding cleanly', () => {
    expect(padAndClampBox({ x: 10, y: 20, width: 40, height: 50 }, 0, 100, 100)).toEqual({
      x: 10,
      y: 20,
      width: 40,
      height: 50,
    });
  });

  it('computeFrameDiffScore returns 0 for identical frames and >0 for changed frames', () => {
    const a = new Uint8Array([10, 20, 30, 40, 50, 60]);
    const b = new Uint8Array([10, 20, 30, 40, 50, 60]);
    const c = new Uint8Array([255, 20, 30, 40, 50, 60]);
    expect(computeFrameDiffScore(a, b)).toBe(0);
    expect(computeFrameDiffScore(a, c)).toBeGreaterThan(0.1);
  });
});

describe('Binary IPC framing', () => {
  it('round-trips request and response across chunked reads', () => {
    const rgb = new Uint8Array([1, 2, 3, 4, 5, 6]);
    const reqBuf = encodeRequestFrame(
      {
        type: 'detect_frame',
        requestId: 'r-1',
        frameWidth: 2,
        frameHeight: 1,
        channels: 3,
        crops: [{ id: 'c0', x: 0, y: 0, width: 2, height: 1 }],
        config: {
          strictness: 0.5,
          confidenceThreshold: 0.25,
          blurNsfw: true,
          nsfwCategories: { hentai: true, porn: true, sexy: true },
          blurFemale: true,
          blurMale: false,
          minFaceAge: 20,
          faceBoxPaddingPct: 15,
          maxFaces: 10,
          isVideo: false,
        },
      },
      rgb,
    );

    const reader = new LengthPrefixedReader();
    // Feed 1 byte at a time to test partial TCP/Unix chunk reassembly
    const bodies: Buffer[] = [];
    for (let i = 0; i < reqBuf.length; i++) {
      bodies.push(...reader.push(reqBuf.subarray(i, i + 1)));
    }
    expect(bodies).toHaveLength(1);
    const decoded = decodeRequestBody(bodies[0]);
    expect(decoded.header.type).toBe('detect_frame');
    expect(Array.from(decoded.payload)).toEqual([1, 2, 3, 4, 5, 6]);

    const respBuf = encodeResponseFrame({
      type: 'shutdown_ack',
      requestId: 's-1',
    });
    const respBodies = new LengthPrefixedReader().push(respBuf);
    expect(decodeResponseBody(respBodies[0])).toEqual({
      type: 'shutdown_ack',
      requestId: 's-1',
    });
  });
});
