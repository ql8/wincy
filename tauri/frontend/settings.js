const wincy = window.wincy;

const el = {
  hotkey: document.getElementById('hotkey'),
  maxItems: document.getElementById('maxItems'),
  autoPaste: document.getElementById('autoPaste'),
  previewPane: document.getElementById('previewPane'),
  launchAtLogin: document.getElementById('launchAtLogin'),
  clearHistory: document.getElementById('clearHistory'),
  version: document.getElementById('version')
};

let current = {};

function fill(settings) {
  current = settings;
  el.hotkey.value = settings.hotkey || '';
  el.maxItems.value = settings.maxItems;
  el.autoPaste.checked = Boolean(settings.pasteAutomatically);
  el.previewPane.checked = Boolean(settings.showPreviewPane);
  el.launchAtLogin.checked = Boolean(settings.launchAtLogin);
}

async function update(patch) {
  const next = Object.assign({}, current, patch);
  const result = await wincy.setSettings(next);
  fill(result);
  return result;
}

function acceleratorFromEvent(event) {
  const parts = [];
  if (event.ctrlKey) parts.push('Control');
  if (event.altKey) parts.push('Alt');
  if (event.shiftKey) parts.push('Shift');
  if (event.metaKey) parts.push('Super');
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(event.key)) return '';
  if (!parts.length && !/^F([1-9]|1[0-2])$/.test(event.key)) return '';
  const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
  return parts.concat(key).join('+');
}

el.hotkey.addEventListener('keydown', async (event) => {
  event.preventDefault();
  if (event.key === 'Escape') {
    el.hotkey.blur();
    fill(await wincy.getSettings());
    return;
  }
  const accelerator = acceleratorFromEvent(event);
  if (!accelerator) return;
  el.hotkey.value = accelerator;
  el.hotkey.blur();
  const result = await update({ hotkey: accelerator });
  if (result.hotkey !== accelerator) {
    el.hotkey.value = '注册失败，请换一个';
  }
});

el.maxItems.addEventListener('change', () => {
  const value = Number(el.maxItems.value);
  if (!Number.isFinite(value) || value < 20) return;
  update({ maxItems: Math.round(value) });
});

el.autoPaste.addEventListener('change', () => update({ pasteAutomatically: el.autoPaste.checked }));
el.previewPane.addEventListener('change', () => update({ showPreviewPane: el.previewPane.checked }));
el.launchAtLogin.addEventListener('change', () => update({ launchAtLogin: el.launchAtLogin.checked }));

el.clearHistory.addEventListener('click', async () => {
  await wincy.clearAll();
  el.clearHistory.textContent = '已清除';
  setTimeout(() => {
    el.clearHistory.textContent = '清除全部历史（含已固定）';
  }, 1200);
});

wincy.getSettings().then(fill);
wincy.version().then((value) => {
  el.version.textContent = 'v' + value;
});
wincy.onSettingsChanged(fill);
