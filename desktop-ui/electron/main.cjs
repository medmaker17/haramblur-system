// HaramBlur System - Electron Desktop UI Main Process
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

const { app, BrowserWindow, ipcMain, Menu, Tray, nativeImage, session } = require('electron');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const net = require('node:net');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const REPO_ROOT = path.resolve(__dirname, '..', '..');
const UI_FILE = path.join(__dirname, '..', 'dist', 'index.html');
const UI_FILE_URL = pathToFileURL(UI_FILE).href;
const LOOPBACK_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]', '::1']);
const ALLOWED_RPC_METHODS = new Set([
  'get_status',
  'start_protection',
  'stop_protection',
  'set_peek',
  'get_settings',
  'update_settings',
  'list_monitors',
  'list_windows',
]);

function resolveDevUi() {
  const raw = process.env.HARAMBLUR_UI_DEV_URL;
  if (!raw) return null;
  const url = new URL(raw);
  if (
    !['http:', 'https:'].includes(url.protocol) ||
    !LOOPBACK_HOSTS.has(url.hostname.toLowerCase()) ||
    url.username ||
    url.password
  ) {
    throw new Error('HARAMBLUR_UI_DEV_URL must point to a local HTTP(S) development server.');
  }
  return { href: url.href, origin: url.origin };
}

const DEV_UI = resolveDevUi();

function requestOrigin(raw) {
  const url = new URL(raw);
  if (url.protocol === 'ws:') url.protocol = 'http:';
  if (url.protocol === 'wss:') url.protocol = 'https:';
  return url.origin;
}

function isDevServerRequest(raw) {
  if (!DEV_UI) return false;
  try {
    const url = new URL(raw);
    return LOOPBACK_HOSTS.has(url.hostname.toLowerCase()) && requestOrigin(raw) === DEV_UI.origin;
  } catch {
    return false;
  }
}

function isTrustedUiUrl(raw) {
  if (DEV_UI) return isDevServerRequest(raw);
  return raw.split(/[?#]/, 1)[0] === UI_FILE_URL;
}

function resolveRuntimeDir() {
  if (process.env.HARAMBLUR_RUNTIME_DIR) {
    return path.resolve(process.env.HARAMBLUR_RUNTIME_DIR);
  }
  if (process.env.XDG_RUNTIME_DIR) {
    return path.join(process.env.XDG_RUNTIME_DIR, 'haramblur');
  }
  const uid = typeof process.getuid === 'function' ? process.getuid() : process.pid;
  return fs.mkdtempSync(path.join(os.tmpdir(), `haramblur-${uid}-`));
}

const RUNTIME_DIR = resolveRuntimeDir();
const CONTROL_SOCKET = path.join(RUNTIME_DIR, 'control.sock');

let mainWindow = null;
let tray = null;
let daemonProcess = null;
let isQuitting = false;

function findDaemonBinary() {
  if (process.env.HARAMBLUR_DAEMON_BIN && fs.existsSync(process.env.HARAMBLUR_DAEMON_BIN)) {
    return process.env.HARAMBLUR_DAEMON_BIN;
  }
  for (const cand of [
    path.join(REPO_ROOT, 'target', 'release', 'haramblur-daemon'),
    path.join(REPO_ROOT, 'target', 'debug', 'haramblur-daemon'),
  ]) {
    if (fs.existsSync(cand)) return cand;
  }
  return null;
}

function sendControlRpc(request) {
  return new Promise((resolve, reject) => {
    const socket = net.createConnection(CONTROL_SOCKET);
    let buf = '';
    const timer = setTimeout(() => {
      socket.destroy();
      reject(new Error('Daemon control RPC timeout'));
    }, 8000);

    socket.on('connect', () => {
      socket.write(`${JSON.stringify(request)}\n`);
    });
    socket.on('data', (chunk) => {
      buf += chunk.toString('utf8');
      const idx = buf.indexOf('\n');
      if (idx !== -1) {
        clearTimeout(timer);
        const line = buf.slice(0, idx);
        socket.end();
        try {
          resolve(JSON.parse(line));
        } catch (err) {
          reject(err);
        }
      }
    });
    socket.on('error', (err) => {
      clearTimeout(timer);
      reject(err);
    });
  });
}

async function ensureDaemonRunning() {
  fs.mkdirSync(RUNTIME_DIR, { recursive: true, mode: 0o700 });
  const runtimeStat = fs.lstatSync(RUNTIME_DIR);
  if (runtimeStat.isSymbolicLink()) {
    throw new Error(`Runtime directory must not be a symbolic link: ${RUNTIME_DIR}`);
  }
  if (typeof process.getuid === 'function' && runtimeStat.uid !== process.getuid()) {
    throw new Error(`Runtime directory is owned by another user: ${RUNTIME_DIR}`);
  }
  if (process.platform !== 'win32') {
    fs.chmodSync(RUNTIME_DIR, 0o700);
  }

  if (fs.existsSync(CONTROL_SOCKET)) {
    try {
      await sendControlRpc({ method: 'get_status' });
      return;
    } catch {
      // Stale socket; spawn fresh daemon
    }
  }
  const bin = findDaemonBinary();
  if (!bin) return;

  const logFd = fs.openSync(path.join(RUNTIME_DIR, 'daemon.log'), 'a');

  daemonProcess = spawn(bin, [], {
    env: {
      ...process.env,
      HARAMBLUR_APP_ROOT: REPO_ROOT,
      HARAMBLUR_RUNTIME_DIR: RUNTIME_DIR,
    },
    stdio: ['ignore', logFd, logFd],
    detached: false,
  });

  for (let i = 0; i < 60; i++) {
    if (fs.existsSync(CONTROL_SOCKET)) {
      try {
        await sendControlRpc({ method: 'get_status' });
        return;
      } catch {
        // wait
      }
    }
    await new Promise((r) => setTimeout(r, 250));
  }
}

function createTray() {
  const iconPath = path.join(REPO_ROOT, 'model-manager', 'assets', 'hb-icon-128.png');
  const icon = fs.existsSync(iconPath)
    ? nativeImage.createFromPath(iconPath).resize({ width: 22, height: 22 })
    : nativeImage.createEmpty();

  tray = new Tray(icon);
  tray.setToolTip('HaramBlur System');
  const menu = Menu.buildFromTemplate([
    {
      label: 'Open Dashboard',
      click: () => {
        if (mainWindow) {
          mainWindow.show();
          mainWindow.focus();
        }
      },
    },
    {
      label: 'Start Protection',
      click: () => sendControlRpc({ method: 'start_protection' }).catch(() => {}),
    },
    {
      label: 'Stop Protection',
      click: () => sendControlRpc({ method: 'stop_protection' }).catch(() => {}),
    },
    { type: 'separator' },
    {
      label: 'Quit HaramBlur System',
      click: () => {
        isQuitting = true;
        app.quit();
      },
    },
  ]);
  tray.setContextMenu(menu);
  tray.on('click', () => {
    if (mainWindow) {
      mainWindow.isVisible() ? mainWindow.hide() : mainWindow.show();
    }
  });
}

function createWindow() {
  const iconPath = path.join(REPO_ROOT, 'model-manager', 'assets', 'hb-icon-128.png');
  mainWindow = new BrowserWindow({
    width: 1120,
    height: 760,
    minWidth: 920,
    minHeight: 640,
    title: 'HaramBlur System',
    icon: fs.existsSync(iconPath) ? iconPath : undefined,
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      preload: path.join(__dirname, 'preload.cjs'),
    },
  });

  mainWindow.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  mainWindow.webContents.on('will-navigate', (event, targetUrl) => {
    if (!isTrustedUiUrl(targetUrl)) event.preventDefault();
  });

  if (DEV_UI) {
    mainWindow.loadURL(DEV_UI.href);
  } else {
    mainWindow.loadFile(UI_FILE);
  }

  mainWindow.on('close', (e) => {
    if (!isQuitting && tray) {
      e.preventDefault();
      mainWindow.hide();
    }
  });
}

app.whenReady().then(async () => {
  // Block external network requests in offline mode
  session.defaultSession.webRequest.onBeforeRequest((details, callback) => {
    const url = details.url || '';
    const isDevLocal = isDevServerRequest(url);
    if (
      !isDevLocal &&
      (url.startsWith('http://') ||
        url.startsWith('https://') ||
        url.startsWith('ws://') ||
        url.startsWith('wss://'))
    ) {
      callback({ cancel: true });
      return;
    }
    callback({ cancel: false });
  });

  await ensureDaemonRunning();

  ipcMain.handle('daemon:rpc', async (event, req) => {
    if (event.sender !== mainWindow?.webContents || !isTrustedUiUrl(event.senderFrame?.url || '')) {
      throw new Error('Daemon RPC is available only to the HaramBlur UI.');
    }
    if (!req || typeof req !== 'object' || Array.isArray(req) || !ALLOWED_RPC_METHODS.has(req.method)) {
      throw new Error('Unsupported daemon RPC method.');
    }
    return sendControlRpc(req);
  });

  createTray();
  createWindow();
});

app.on('before-quit', async () => {
  isQuitting = true;
  if (daemonProcess) {
    try {
      await sendControlRpc({ method: 'shutdown' });
    } catch {
      daemonProcess.kill('SIGTERM');
    }
  }
});
