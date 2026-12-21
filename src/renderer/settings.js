const api = window.wincy;

const el = {
  hotkey: document.getElementById('hotkey'),
  maxItems: document.getElementById('maxItems'),
  autoPaste: document.getElementById('autoPaste'),
  previewPane: document.getElementById('previewPane'),
  launchAtLogin: document.getElementById('launchAtLogin'),
  clearHistory: document.getElementById('clearHistory'),
  version: document.getElementById('version')
};

function acceleratorFromEvent(event) {
  const parts = [];
  if (event.ctrlKey) parts.push('Control');
  if (event.altKey) parts.push('Alt');
  if (event.shiftKey) parts.push('Shift');
  if (event.metaKey) parts.push('Super');
  const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(event.key)) return '';
  if (!parts.length && event.key !== 'F1' && !/^F([2-9]|1[0-2])$/.test(event.key)) return '';
  return parts.concat(key).join('+');
}

function fill(settings) {
  el.hotkey.value = settings.hotkey || '';
  el.maxItems.value = settings.maxItems;
  el.autoPaste.checked = Boolean(settings.pasteAutomatically);
  el.previewPane.checked = Boolean(settings.showPreviewPane);
  el.launchAtLogin.checked = Boolean(settings.launchAtLogin);
}

el.hotkey.addEventListener('keydown', (event) => {
  event.preventDefault();
  if (event.key === 'Escape') {
    el.hotkey.blur();
    api.getSettings().then(fill);
    return;
  }
  const accelerator = acceleratorFromEvent(event);
  if (!accelerator) return;
  el.hotkey.value = accelerator;
  el.hotkey.blur();
  api.setSettings({ hotkey: accelerator }).then((result) => {
    if (result && result.hotkeyOk === false) {
      el.hotkey.value = '注册失败，请换一个';
      api.getSettings().then(fill);
    }
  });
});

el.maxItems.addEventListener('change', () => {
  const value = Number(el.maxItems.value);
  if (!Number.isFinite(value) || value < 20) return;
  api.setSettings({ maxItems: Math.round(value) });
});

el.autoPaste.addEventListener('change', () => api.setSettings({ pasteAutomatically: el.autoPaste.checked }));
el.previewPane.addEventListener('change', () => api.setSettings({ showPreviewPane: el.previewPane.checked }));
el.launchAtLogin.addEventListener('change', () => api.setSettings({ launchAtLogin: el.launchAtLogin.checked }));

el.clearHistory.addEventListener('click', () => {
  api.clearAll().then(() => {
    el.clearHistory.textContent = '已清除';
    setTimeout(() => {
      el.clearHistory.textContent = '清除全部历史（含已固定）';
    }, 1200);
  });
});

api.getSettings().then(fill);
api.version().then((version) => {
  el.version.textContent = 'v' + version;
});
api.onSettingsChanged(fill);
