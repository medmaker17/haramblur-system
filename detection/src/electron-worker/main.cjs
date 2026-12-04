// HaramBlur System - Headless Chromium AI Worker Main Process
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

const { app, BrowserWindow, ipcMain, protocol, session, net: electronNet } = require('electron');
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');
const MODEL_MANAGER_ROOT = process.env.HARAMBLUR_MODELS_ROOT || path.join(REPO_ROOT, 'model-manager');
const SOCKET_PATH = process.env.HARAMBLUR_IPC_SOCKET
  ? path.resolve(process.env.HARAMBLUR_IPC_SOCKET)
  : null;
const REQUESTED_BACKEND = process.env.HARAMBLUR_BACKEND || 'auto';

const WASM_DIST_DIR = (() => {
  const local = path.join(REPO_ROOT, 'detection', 'node_modules', '@tensorflow', 'tfjs-backend-wasm', 'dist');
  if (fs.existsSync(local)) return local;
  return path.join(REPO_ROOT, 'node_modules', '@tensorflow', 'tfjs-backend-wasm', 'dist');
})();

// Must be called before app.whenReady()
protocol.registerSchemesAsPrivileged([
  {
    scheme: 'haramblur-model',
    privileges: {
      standard: true,
      secure: true,
      supportFetchAPI: true,
      corsEnabled: true,
    },
  },
]);

// GPU acceleration flags for NVIDIA WebGL2 on Linux/Wayland/X11
app.commandLine.appendSwitch('enable-webgl');
app.commandLine.appendSwitch('ignore-gpu-blocklist');
app.commandLine.appendSwitch('ozone-platform-hint', 'auto');
if (REQUESTED_BACKEND === 'wasm') {
  app.commandLine.appendSwitch('disable-gpu');
}

let mainWindow = null;
let ipcServer = null;
let blockedExternalRequests = 0;
let workerReadyHealth = null;
let commandSeq = 0;

function resolveModelProtocolPath(rawUrl) {
  const url = new URL(rawUrl);
  const host = url.hostname;
  const relPath = decodeURIComponent(url.pathname).replace(/^\/+/, '');
  if (relPath.includes('..')) {
    throw new Error(`Path traversal rejected: ${rawUrl}`);
  }

  if (host === 'nsfwjs') {
    return path.join(MODEL_MANAGER_ROOT, 'models', 'nsfwjs', relPath);
  }
  if (host === 'human') {
    return path.join(MODEL_MANAGER_ROOT, 'models', 'human', relPath);
  }
  if (host === 'vendor') {
    return path.join(MODEL_MANAGER_ROOT, 'vendor', relPath);
  }
  if (host === 'wasm') {
    return path.join(WASM_DIST_DIR, relPath);
  }
  if (host === 'worker') {
    return path.join(__dirname, relPath);
  }
  throw new Error(`Unknown haramblur-model host: ${host}`);
}

function encodeResponseFrame(response) {
  const jsonBytes = Buffer.from(JSON.stringify(response), 'utf8');
  const out = Buffer.allocUnsafe(4 + jsonBytes.length);
  out.writeUInt32LE(jsonBytes.length, 0);
  jsonBytes.copy(out, 4);
  return out;
}

function dispatchToRenderer(header, payload) {
  return new Promise((resolve, reject) => {
    if (!mainWindow || mainWindow.isDestroyed()) {
      reject(new Error('Renderer window is not available'));
      return;
    }
    const replyChannel = `worker:reply:${++commandSeq}`;
    const timer = setTimeout(() => {
      ipcMain.removeAllListeners(replyChannel);
      reject(new Error(`Inference timeout for request ${header.requestId}`));
    }, 30000);

    ipcMain.once(replyChannel, (_event, result) => {
      clearTimeout(timer);
      if (result && result.type === 'health_result' && result.health) {
        result.health.blockedExternalRequests = blockedExternalRequests;
      }
      resolve(result);
    });

    mainWindow.webContents.send('worker:command', {
      replyChannel,
      header,
      payload,
    });
  });
}

function startUnixSocketServer() {
  if (!SOCKET_PATH) throw new Error('HARAMBLUR_IPC_SOCKET is required.');
  const socketDir = path.dirname(SOCKET_PATH);
  fs.mkdirSync(socketDir, { recursive: true, mode: 0o700 });
  const dirStat = fs.lstatSync(socketDir);
  if (dirStat.isSymbolicLink()) throw new Error('AI worker socket directory must not be a symlink.');
  if (typeof process.getuid === 'function' && dirStat.uid !== process.getuid()) {
    throw new Error('AI worker socket directory is owned by another user.');
  }
  if (process.platform !== 'win32') {
    fs.chmodSync(socketDir, 0o700);
  }
  if (fs.existsSync(SOCKET_PATH)) {
    throw new Error('AI worker socket already exists; refusing to replace it.');
  }

  ipcServer = net.createServer((socket) => {
    let buf = Buffer.alloc(0);
    // Serialize inference requests per connection to preserve GPU memory stability
    let chain = Promise.resolve();

    socket.on('data', (chunk) => {
      buf = buf.length === 0 ? chunk : Buffer.concat([buf, chunk]);
      while (buf.length >= 4) {
        const bodyLen = buf.readUInt32LE(0);
        if (bodyLen > 64 * 1024 * 1024) {
          socket.destroy(new Error(`Frame too large: ${bodyLen}`));
          return;
        }
        if (buf.length < 4 + bodyLen) break;
        const body = Buffer.from(buf.subarray(4, 4 + bodyLen));
        buf = buf.subarray(4 + bodyLen);

        chain = chain.then(async () => {
          let requestId = 'unknown';
          try {
            const headerLen = body.readUInt32LE(0);
            const header = JSON.parse(body.subarray(4, 4 + headerLen).toString('utf8'));
            requestId = header.requestId || 'unknown';
            const payload = body.subarray(4 + headerLen);

            if (header.type === 'shutdown') {
              socket.write(encodeResponseFrame({ type: 'shutdown_ack', requestId }));
              setImmediate(() => {
                if (ipcServer) ipcServer.close();
                app.quit();
              });
              return;
            }

            const result = await dispatchToRenderer(header, payload);
            if (!socket.destroyed) {
              socket.write(encodeResponseFrame(result));
            }
          } catch (err) {
            if (!socket.destroyed) {
              socket.write(
                encodeResponseFrame({
                  type: 'error',
                  requestId,
                  message: err?.stack || String(err),
                }),
              );
            }
          }
        });
      }
    });
  });

  ipcServer.listen(SOCKET_PATH, () => {
    try {
      fs.chmodSync(SOCKET_PATH, 0o600);
    } catch {
      // ignore if platform does not support chmod on socket
    }
    process.stdout.write(`HARAMBLUR_WORKER_READY ${SOCKET_PATH}\n`);
  });
}

app.whenReady().then(() => {
  if (!SOCKET_PATH) {
    process.stderr.write('HARAMBLUR_WORKER_INIT_ERROR HARAMBLUR_IPC_SOCKET is required.\n');
    app.exit(1);
    return;
  }

  // Strict Offline Lock: block ALL external network protocols
  session.defaultSession.webRequest.onBeforeRequest((details, callback) => {
    const url = details.url || '';
    if (
      url.startsWith('http://') ||
      url.startsWith('https://') ||
      url.startsWith('ws://') ||
      url.startsWith('wss://')
    ) {
      blockedExternalRequests += 1;
      callback({ cancel: true });
      return;
    }
    callback({ cancel: false });
  });

  protocol.handle('haramblur-model', (request) => {
    try {
      const targetPath = resolveModelProtocolPath(request.url);
      return electronNet.fetch(pathToFileURL(targetPath).toString());
    } catch (err) {
      return new Response(String(err), { status: 403 });
    }
  });

  ipcMain.handle('worker:get-config', () => ({
    backend: REQUESTED_BACKEND,
    modelsRoot: MODEL_MANAGER_ROOT,
  }));

  ipcMain.once('worker:ready', (_event, health) => {
    workerReadyHealth = { ...health, blockedExternalRequests };
    try {
      startUnixSocketServer();
    } catch (err) {
      process.stderr.write(`HARAMBLUR_WORKER_INIT_ERROR ${err?.stack || String(err)}\n`);
      app.exit(1);
    }
  });

  ipcMain.once('worker:init-error', (_event, message) => {
    process.stderr.write(`HARAMBLUR_WORKER_INIT_ERROR ${message}\n`);
    app.exit(1);
  });

  mainWindow = new BrowserWindow({
    show: false,
    width: 512,
    height: 512,
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      preload: path.join(__dirname, 'preload.cjs'),
      backgroundThrottling: false,
    },
  });

  mainWindow.loadURL('haramblur-model://worker/renderer.html');
});

app.on('window-all-closed', () => {
  app.quit();
});

app.on('before-quit', () => {
  if (ipcServer) {
    try {
      ipcServer.close();
    } catch {
      // ignore
    }
  }
  if (fs.existsSync(SOCKET_PATH)) {
    try {
      fs.unlinkSync(SOCKET_PATH);
    } catch {
      // ignore
    }
  }
});
