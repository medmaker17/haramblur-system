// HaramBlur System - Live RTX 4060 Ti WebGL2, WASM Fallback & Rust IPC Verification Gate
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { PNG } from 'pngjs';
import { spawnElectronWorker } from '../src/worker-launcher.js';
import type { DetectionConfig } from '../src/types.js';

const DEFAULT_CONFIG: DetectionConfig = {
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
};

function loadPngAsRgb(pngPath: string): { width: number; height: number; rgb: Uint8Array } {
  const data = fs.readFileSync(pngPath);
  const png = PNG.sync.read(data);
  const rgb = new Uint8Array(png.width * png.height * 3);
  for (let i = 0, j = 0; i < png.data.length; i += 4, j += 3) {
    rgb[j] = png.data[i];
    rgb[j + 1] = png.data[i + 1];
    rgb[j + 2] = png.data[i + 2];
  }
  return { width: png.width, height: png.height, rgb };
}

function makeTestFrame(width: number, height: number, seed: number): Uint8Array {
  const rgb = new Uint8Array(width * height * 3);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const idx = (y * width + x) * 3;
      rgb[idx] = (x + seed) & 0xff;
      rgb[idx + 1] = (y + seed * 2) & 0xff;
      rgb[idx + 2] = ((x ^ y) + seed) & 0xff;
    }
  }
  return rgb;
}

async function verifyBackend(backend: 'webgl2' | 'wasm', runRustIpcTest: boolean) {
  const socketPath = path.join(
    os.tmpdir(),
    `haramblur-verify-${backend}-${process.pid}.sock`,
  );
  if (fs.existsSync(socketPath)) fs.unlinkSync(socketPath);

  console.log(`\n=== Verifying backend: ${backend} ===`);
  const { child, client } = await spawnElectronWorker({
    socketPath,
    backend,
    timeoutMs: 30000,
  });

  try {
    const healthRes = await client.health();
    const h = healthRes.health;
    console.log('Health:', JSON.stringify(h, null, 2));

    if (!h.modelsLoaded) throw new Error('Models failed to load');
    if (!h.offlineLocked) throw new Error('Offline lock is not active');
    if (h.blockedExternalRequests !== 0) {
      throw new Error(`Unexpected external request attempts: ${h.blockedExternalRequests}`);
    }

    if (backend === 'webgl2') {
      const renderer = (h.webglRenderer || '').toLowerCase();
      if (
        !renderer.includes('nvidia') &&
        !renderer.includes('4060') &&
        !renderer.includes('geforce')
      ) {
        throw new Error(
          `Expected NVIDIA RTX 4060 Ti WebGL2 renderer, got: "${h.webglRenderer}"`,
        );
      }
      if (renderer.includes('swiftshader') || renderer.includes('llvmpipe')) {
        throw new Error(`Software renderer rejected: "${h.webglRenderer}"`);
      }
      if (h.backend !== 'humangl' && h.backend !== 'webgl') {
        throw new Error(`Expected WebGL2/humangl backend, got: "${h.backend}"`);
      }
    } else if (h.backend !== 'wasm') {
      throw new Error(`Expected wasm backend, got: "${h.backend}"`);
    }

    // Run 20 real frames + icon PNG to verify inference + zero tensor leaks
    const iconPath = path.resolve(
      process.cwd(),
      '../model-manager/assets/hb-icon-128.png',
    );
    const icon = loadPngAsRgb(iconPath);
    const iconRes = await client.detectFrame(
      icon.rgb,
      icon.width,
      icon.height,
      [{ id: 'icon', x: 0, y: 0, width: icon.width, height: icon.height }],
      DEFAULT_CONFIG,
      'icon-0',
    );
    const probSum = iconRes.nsfwCrops[0].topClasses.reduce(
      (acc, c) => acc + c.probability,
      0,
    );
    if (probSum <= 0.5 || probSum > 1.01) {
      throw new Error(`Invalid NSFW top-3 probability sum: ${probSum}`);
    }

    let baselineTensors = -1;
    let totalMs = 0;
    const frames = 20;
    for (let i = 0; i < frames; i++) {
      const rgb = makeTestFrame(640, 360, i * 7);
      const res = await client.detectFrame(
        rgb,
        640,
        360,
        [{ id: 'tile-0', x: 0, y: 0, width: 320, height: 180 }],
        DEFAULT_CONFIG,
        `bench-${i}`,
      );
      totalMs += res.totalInferenceMs;
      if (i === 1) {
        baselineTensors = res.numTensors;
      } else if (i === frames - 1) {
        if (res.numTensors !== baselineTensors) {
          throw new Error(
            `Tensor leak detected! Frame 2 tensors=${baselineTensors}, Frame ${frames} tensors=${res.numTensors}`,
          );
        }
      }
    }

    const avgMs = totalMs / frames;
    console.log(
      `[${backend}] 20 frames (640x360) passed | avg=${avgMs.toFixed(2)}ms/frame | stable numTensors=${baselineTensors}`,
    );

    if (runRustIpcTest) {
      console.log('Running Rust native-service <-> Electron worker live IPC test...');
      execFileSync(
        'cargo',
        [
          'test',
          '-p',
          'native-service',
          'live_worker_ipc_roundtrip_if_socket_env_provided',
          '--',
          '--nocapture',
        ],
        {
          cwd: path.resolve(process.cwd(), '..'),
          env: { ...process.env, HARAMBLUR_TEST_SOCKET: socketPath },
          stdio: 'inherit',
        },
      );
      console.log('Rust <-> Electron worker live IPC test PASSED!');
    }

    await client.shutdown();
  } finally {
    if (!child.killed) {
      child.kill('SIGTERM');
    }
    if (fs.existsSync(socketPath)) {
      fs.unlinkSync(socketPath);
    }
  }
}

async function main() {
  await verifyBackend('webgl2', true);
  await verifyBackend('wasm', false);
  console.log('\nALL GPU (RTX 4060 Ti WebGL2), WASM FALLBACK & RUST IPC GATES PASSED!');
}

main().catch((err) => {
  console.error('VERIFICATION FAILED:', err);
  process.exit(1);
});
