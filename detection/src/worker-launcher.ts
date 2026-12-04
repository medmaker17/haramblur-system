// HaramBlur System - Worker Process Launcher & IPC Client (TypeScript)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

import { spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  decodeResponseBody,
  encodeRequestFrame,
  LengthPrefixedReader,
} from './ipc-protocol.js';
import type {
  CropRegion,
  DetectFrameResponse,
  DetectionConfig,
  HealthResponse,
  IpcRequestHeader,
  IpcResponse,
} from './types.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

export function resolveElectronBinary(): string {
  if (process.env.HARAMBLUR_ELECTRON_BIN) {
    return process.env.HARAMBLUR_ELECTRON_BIN;
  }
  for (const candidate of ['/usr/bin/electron43', '/usr/bin/electron42', '/usr/bin/electron']) {
    if (fs.existsSync(candidate)) return candidate;
  }
  throw new Error(
    'No Electron binary found. Set HARAMBLUR_ELECTRON_BIN or install electron43/electron42.',
  );
}

export class DetectionIpcClient {
  private socket: net.Socket;
  private reader = new LengthPrefixedReader();
  private pending: Array<{
    resolve: (res: IpcResponse) => void;
    reject: (err: Error) => void;
  }> = [];

  private constructor(socket: net.Socket) {
    this.socket = socket;
    this.socket.on('data', (chunk) => {
      try {
        const frames = this.reader.push(chunk);
        for (const frame of frames) {
          const parsed = decodeResponseBody(frame);
          const next = this.pending.shift();
          if (next) {
            if (parsed.type === 'error') {
              next.reject(new Error(parsed.message));
            } else {
              next.resolve(parsed);
            }
          }
        }
      } catch (err) {
        const next = this.pending.shift();
        if (next) next.reject(err instanceof Error ? err : new Error(String(err)));
      }
    });

    this.socket.on('error', (err) => {
      while (this.pending.length > 0) {
        this.pending.shift()?.reject(err);
      }
    });
  }

  static connect(socketPath: string): Promise<DetectionIpcClient> {
    return new Promise((resolve, reject) => {
      const socket = net.createConnection(socketPath);
      socket.once('connect', () => resolve(new DetectionIpcClient(socket)));
      socket.once('error', reject);
    });
  }

  send(header: IpcRequestHeader, payload?: Uint8Array): Promise<IpcResponse> {
    return new Promise((resolve, reject) => {
      this.pending.push({ resolve, reject });
      const frame = encodeRequestFrame(header, payload);
      this.socket.write(frame);
    });
  }

  async health(requestId = 'health-1'): Promise<HealthResponse> {
    const res = await this.send({ type: 'health', requestId });
    if (res.type !== 'health_result') {
      throw new Error(`Unexpected response type: ${res.type}`);
    }
    return res;
  }

  async detectFrame(
    rgbBytes: Uint8Array,
    frameWidth: number,
    frameHeight: number,
    crops: CropRegion[],
    config: DetectionConfig,
    requestId = `frame-${Date.now()}`,
  ): Promise<DetectFrameResponse> {
    const res = await this.send(
      {
        type: 'detect_frame',
        requestId,
        frameWidth,
        frameHeight,
        channels: 3,
        crops,
        config,
      },
      rgbBytes,
    );
    if (res.type !== 'detect_frame_result') {
      throw new Error(`Unexpected response type: ${res.type}`);
    }
    return res;
  }

  async shutdown(requestId = 'shutdown-1'): Promise<void> {
    try {
      await this.send({ type: 'shutdown', requestId });
    } finally {
      this.socket.end();
    }
  }

  close(): void {
    this.socket.destroy();
  }
}

export interface SpawnWorkerOptions {
  socketPath: string;
  backend?: 'auto' | 'webgl2' | 'wasm';
  modelsRoot?: string;
  timeoutMs?: number;
}

export async function spawnElectronWorker(options: SpawnWorkerOptions): Promise<{
  child: ChildProcess;
  client: DetectionIpcClient;
}> {
  const electronBin = resolveElectronBinary();
  const mainScript = path.join(__dirname, 'electron-worker', 'main.cjs');
  const timeoutMs = options.timeoutMs ?? 25000;

  const child = spawn(electronBin, [mainScript], {
    stdio: ['ignore', 'pipe', 'pipe'],
    env: {
      ...process.env,
      HARAMBLUR_IPC_SOCKET: options.socketPath,
      HARAMBLUR_BACKEND: options.backend ?? 'auto',
      ...(options.modelsRoot ? { HARAMBLUR_MODELS_ROOT: options.modelsRoot } : {}),
    },
  });

  await new Promise<void>((resolve, reject) => {
    let stderrBuf = '';
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      reject(new Error(`Electron worker startup timed out after ${timeoutMs}ms.\nStderr: ${stderrBuf}`));
    }, timeoutMs);

    child.stdout?.on('data', (chunk: Buffer) => {
      const text = chunk.toString('utf8');
      if (text.includes('HARAMBLUR_WORKER_READY')) {
        clearTimeout(timer);
        resolve();
      }
    });

    child.stderr?.on('data', (chunk: Buffer) => {
      const text = chunk.toString('utf8');
      stderrBuf += text;
      if (text.includes('HARAMBLUR_WORKER_INIT_ERROR')) {
        clearTimeout(timer);
        reject(new Error(`Electron worker init error: ${stderrBuf}`));
      }
    });

    child.once('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`Electron worker exited prematurely with code ${code}.\nStderr: ${stderrBuf}`));
    });
  });

  const client = await DetectionIpcClient.connect(options.socketPath);
  return { child, client };
}
