// HaramBlur System - Electron Preload Bridge (Context-Isolated)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)

const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('haramblurApi', {
  rpc: (request) => ipcRenderer.invoke('daemon:rpc', request),
});
