// HaramBlur System - 100-Frame Memory Stability Soak Test (RTX 4060 Ti WebGL2)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnElectronWorker } from '../detection/src/worker-launcher.js';
import type { DetectionConfig } from '../detection/src/types.js';

const CONFIG: DetectionConfig = {
  strictness: 0.5,
  confidenceThreshold: 0.25,
  blurNsfw: true,
  nsfwCategories: { hentai: true, porn: true, sexy: true },
  blurFemale: true,
  blurMale: false,
  minFaceAge: 20,
  faceBoxPaddingPct: 15,
  maxFaces: 10,
  isVideo: true,
};

function makeFrame(w: number, h: number, seed: number): Uint8Array {
  const rgb = new Uint8Array(w * h * 3);
  for (let i = 0; i < rgb.length; i += 3) {
    rgb[i] = (i + seed) & 0xff;
    rgb[i + 1] = (i * 2 + seed) & 0xff;
    rgb[i + 2] = (i * 3 + seed) & 0xff;
  }
  return rgb;
}

async function main() {
  const socketPath = path.join(os.tmpdir(), `haramblur-soak-${process.pid}.sock`);
  const { child, client } = await spawnElectronWorker({
    socketPath,
    backend: 'webgl2',
    modelsRoot: path.resolve(process.cwd(), 'model-manager'),
  });

  try {
    const h = await client.health();
    console.log(`Soak Worker: backend=${h.health.backend}, renderer=${h.health.webglRenderer}`);

    let baselineTensors = -1;
    let baselineBytes = -1;
    let totalMs = 0;
    const totalFrames = 100;

    for (let i = 0; i < totalFrames; i++) {
      const res = await client.detectFrame(
        makeFrame(640, 360, i),
        640,
        360,
        [
          { id: 't0', x: 0, y: 0, width: 320, height: 180 },
          { id: 't1', x: 320, y: 180, width: 320, height: 180 },
        ],
        CONFIG,
        `soak-${i}`,
      );
      totalMs += res.totalInferenceMs;
      if (i === 5) {
        baselineTensors = res.numTensors;
        baselineBytes = res.numBytes;
      } else if (i === totalFrames - 1) {
        if (res.numTensors !== baselineTensors || res.numBytes !== baselineBytes) {
          throw new Error(
            `Memory leak in 100-frame soak! Frame 6: tensors=${baselineTensors} bytes=${baselineBytes}, Frame 100: tensors=${res.numTensors} bytes=${res.numBytes}`,
          );
        }
      }
    }

    console.log(
      `100-FRAME SOAK PASSED: avg=${(totalMs / totalFrames).toFixed(2)}ms/frame | flat numTensors=${baselineTensors} | flat numBytes=${baselineBytes}`,
    );
    await client.shutdown();
  } finally {
    if (!child.killed) child.kill('SIGTERM');
    if (fs.existsSync(socketPath)) fs.unlinkSync(socketPath);
  }
}

main().catch((err) => {
  console.error('SOAK TEST FAILED:', err);
  process.exit(1);
});
