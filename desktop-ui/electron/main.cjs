// HaramBlur System - Electron Desktop UI Main Process
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

const { app, BrowserWindow, ipcMain, Menu, Tray, nativeImage, session } = require('electron');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');

const REPO_ROOT = path.resolve(__dirname, '..', '..');
const RUNTIME_DIR =
  process.env.HARAMBLUR_RUNTIME_DIR ||
  path.join(process.env.XDG_RUNTIME_DIR || '/tmp', 'haramblur');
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

  fs.mkdirSync(RUNTIME_DIR, { recursive: true, mode: 0o700 });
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

  const devUrl = process.env.HARAMBLUR_UI_DEV_URL;
  if (devUrl) {
    mainWindow.loadURL(devUrl);
  } else {
    mainWindow.loadFile(path.join(__dirname, '..', 'dist', 'index.html'));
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
    const isDevLocal =
      process.env.HARAMBLUR_UI_DEV_URL && url.startsWith(process.env.HARAMBLUR_UI_DEV_URL);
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

  ipcMain.handle('daemon:rpc', async (_event, req) => {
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
