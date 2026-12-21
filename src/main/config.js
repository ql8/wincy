const fs = require('node:fs');
const path = require('node:path');
const { app } = require('electron');

const DEFAULTS = {
  hotkey: 'Control+Shift+V',
  maxItems: 200,
  maxTextLength: 50000,
  pasteAutomatically: true,
  showPreviewPane: true,
  launchAtLogin: false,
  monitorInterval: 350
};

let settings = null;

function settingsFile() {
  return path.join(app.getPath('userData'), 'settings.json');
}

function load() {
  try {
    settings = Object.assign({}, DEFAULTS, JSON.parse(fs.readFileSync(settingsFile(), 'utf8')));
  } catch {
    settings = Object.assign({}, DEFAULTS);
  }
  return settings;
}

function get() {
  return settings || load();
}

function set(patch) {
  settings = Object.assign(get(), patch);
  try {
    fs.writeFileSync(settingsFile(), JSON.stringify(settings, null, 2), 'utf8');
  } catch (error) {
    console.error('[wincy] 保存设置失败', error);
  }
  return settings;
}

module.exports = { DEFAULTS, load, get, set };
