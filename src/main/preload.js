const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('wincy', {
  listHistory: () => ipcRenderer.invoke('history:list'),
  paste: (id, shouldPaste = true) => ipcRenderer.invoke('item:paste', { id, paste: shouldPaste }),
  pin: (id) => ipcRenderer.invoke('item:pin', id),
  remove: (id) => ipcRenderer.invoke('item:delete', id),
  clear: () => ipcRenderer.invoke('history:clear'),
  clearAll: () => ipcRenderer.invoke('history:clearAll'),
  hide: () => ipcRenderer.invoke('popup:hide'),
  resize: (height) => ipcRenderer.invoke('popup:resize', height),
  ready: () => ipcRenderer.invoke('popup:ready'),
  moveBy: (dx, dy) => ipcRenderer.invoke('popup:moveBy', { dx, dy }),
  dragState: (active) => ipcRenderer.invoke('popup:dragging', active),
  moved: () => ipcRenderer.invoke('popup:moved'),
  getSettings: () => ipcRenderer.invoke('settings:get'),
  setSettings: (patch) => ipcRenderer.invoke('settings:set', patch),
  version: () => ipcRenderer.invoke('app:version'),
  onShow: (callback) => ipcRenderer.on('popup:show', () => callback()),
  onHistoryChanged: (callback) => ipcRenderer.on('history:changed', () => callback()),
  onSettingsChanged: (callback) => ipcRenderer.on('settings:changed', (_event, settings) => callback(settings))
});
