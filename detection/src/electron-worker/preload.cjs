// HaramBlur System - Headless Chromium Worker Preload (Context-Isolated)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('haramblurWorker', {
  getConfig: () => ipcRenderer.invoke('worker:get-config'),
  notifyReady: (health) => ipcRenderer.send('worker:ready', health),
  notifyInitError: (message) => ipcRenderer.send('worker:init-error', message),
  onCommand: (handler) => {
    const listener = (_event, payload) => handler(payload);
    ipcRenderer.on('worker:command', listener);
    return () => ipcRenderer.removeListener('worker:command', listener);
  },
  sendCommandResult: (replyChannel, result) => {
    ipcRenderer.send(replyChannel, result);
  },
});
