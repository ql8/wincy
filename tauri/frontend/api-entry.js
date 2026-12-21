import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

window.wincy = {
  listHistory: () => invoke('list_history'),
  paste: (id, shouldPaste = true) => invoke('paste_item', { id, paste: shouldPaste }),
  pin: (id) => invoke('pin_item', { id }),
  remove: (id) => invoke('delete_item', { id }),
  clear: () => invoke('clear_history', { all: false }),
  clearAll: () => invoke('clear_history', { all: true }),
  hide: () => invoke('hide_popup_cmd'),
  resize: (height, width) => invoke('resize_popup', { height, width }),
  ready: () => invoke('popup_ready'),
  moveBy: (dx, dy) => invoke('move_popup_by', { dx, dy }),
  dragState: (active) => invoke('drag_state', { active }),
  moved: () => invoke('popup_moved'),
  getSettings: () => invoke('get_settings'),
  setSettings: (settings) => invoke('set_settings', { settings }),
  version: () => invoke('app_version'),
  imageDataUrl: (id) => invoke('get_image_data_url', { id }),
  openSettings: () => invoke('open_settings_cmd'),
  onShow: (callback) => listen('popup:show', () => callback()),
  onHistoryChanged: (callback) => listen('history:changed', () => callback()),
  onSettingsChanged: (callback) => listen('settings:changed', (event) => callback(event.payload))
};
