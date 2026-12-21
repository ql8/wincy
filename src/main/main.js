const fs = require('node:fs');
const path = require('node:path');
const {
  app,
  BrowserWindow,
  Menu,
  Tray,
  clipboard,
  globalShortcut,
  ipcMain,
  nativeImage,
  protocol,
  screen
} = require('electron');

const log = require('./log');
const config = require('./config');
const { HistoryStore } = require('./store');
const { ClipboardMonitor } = require('./clipboard-monitor');
const { NativeBridge } = require('./native-bridge');

if (!app.requestSingleInstanceLock()) {
  app.quit();
}

process.on('uncaughtException', (error) => log.error('uncaughtException', error));
process.on('unhandledRejection', (error) => log.error('unhandledRejection', error));

const PRELOAD = path.join(__dirname, 'preload.js');
let win = null;
let settingsWin = null;
let tray = null;
let store = null;
let monitor = null;
let bridge = null;
let targetHwnd = 0n;
let popupVisible = false;
let dragging = false;         // 拖动过程中不要因为失焦而关闭
let userPosition = null;      // 用户手动拖过之后记住位置
let expectedPosition = null;  // 程序自己设置位置时记录，用来区分是否是用户拖动

protocol.registerSchemesAsPrivileged([
  { scheme: 'wincyimg', privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true } }
]);

function ownWindowHandle() {
  try {
    const handle = win.getNativeWindowHandle();
    if (handle.length === 8) return handle.readBigInt64LE();
    return BigInt(handle.readInt32LE());
  } catch {
    return 0n;
  }
}

function applyPosition(x, y) {
  const next = { x: Math.round(x), y: Math.round(y) };
  expectedPosition = next;
  win.setPosition(next.x, next.y);
}

function positionWindow() {
  const cursor = screen.getCursorScreenPoint();
  const area = screen.getDisplayNearestPoint(cursor).workArea;
  const [width, height] = win.getSize();
  const clamp = (value, min, max) => Math.min(Math.max(value, min), Math.max(min, max));
  const limitX = (value) => clamp(value, area.x + 8, area.x + area.width - width - 8);
  const limitY = (value) => clamp(value, area.y + 8, area.y + area.height - height - 8);

  if (userPosition) {
    // 拖到别的显示器后可能已经不在当前工作区里，拉回来再用
    applyPosition(limitX(userPosition.x), limitY(userPosition.y));
    return;
  }
  applyPosition(limitX(cursor.x - Math.round(width / 2)), limitY(cursor.y + 24));
}

// 尺寸变化时不重新跟随鼠标，只在越界时拉回屏幕内
function keepOnScreen() {
  const area = screen.getDisplayNearestPoint(screen.getCursorScreenPoint()).workArea;
  const [width, height] = win.getSize();
  const [x, y] = win.getPosition();
  const clamp = (value, min, max) => Math.min(Math.max(value, min), Math.max(min, max));
  const nextX = clamp(x, area.x + 8, area.x + area.width - width - 8);
  const nextY = clamp(y, area.y + 8, area.y + area.height - height - 8);
  if (nextX !== x || nextY !== y) applyPosition(nextX, nextY);
}

function createWindow() {
  win = new BrowserWindow({
    width: 720,
    height: 460,
    show: false,
    frame: false,
    resizable: false,
    movable: false,
    minimizable: false,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    alwaysOnTop: true,
    roundedCorners: true,
    hasShadow: true,
    backgroundColor: '#1c1c1e',
    title: 'Wincy',
    webPreferences: {
      preload: PRELOAD,
      contextIsolation: true,
      sandbox: false,
      spellcheck: false,
      backgroundThrottling: false
    }
  });

  win.loadFile(path.join(__dirname, '..', 'renderer', 'index.html'));

  win.on('close', (event) => {
    if (!app.isQuitting) {
      event.preventDefault();
      hidePopup();
    }
  });

  win.on('blur', () => {
    if (popupVisible && !dragging && !process.env.WINCY_KEEP_OPEN) hidePopup();
  });

  // 位置与我们自己设置的不一致，说明是用户拖动的：记下来，下次还在这个位置弹出
  win.on('moved', () => {
    const [x, y] = win.getPosition();
    if (expectedPosition && (expectedPosition.x !== x || expectedPosition.y !== y)) {
      userPosition = { x, y };
    }
  });
}

function showPopup() {
  if (popupVisible) {
    hidePopup();
    return Promise.resolve();
  }
  return bridge
    .foregroundWindow()
    .catch(() => 0)
    .then((hwnd) => {
      if (hwnd) {
        const foreground = BigInt(hwnd);
        if (foreground !== ownWindowHandle()) targetHwnd = foreground;
      }
      positionWindow();
      // 先透明显示，等渲染层算好高度再淡入，避免尺寸跳动
      win.setOpacity(0);
      win.show();
      win.focus();
      setTimeout(() => {
        if (popupVisible) win.setOpacity(1);
      }, 400);
      popupVisible = true;
      win.webContents.send('popup:show');
    });
}

function hidePopup() {
  if (!popupVisible) return;
  popupVisible = false;
  win.hide();
}

function createTray() {
  const iconPath = path.join(__dirname, '..', 'assets', 'tray.png');
  const icon = fs.existsSync(iconPath)
    ? nativeImage.createFromPath(iconPath)
    : nativeImage.createFromDataURL(
        'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFAAH/q842iQAAAABJRU5ErkJggg=='
      );
  tray = new Tray(icon.resize({ width: 16, height: 16 }));
  tray.setToolTip('Wincy 剪贴板历史');
  tray.on('click', () => showPopup());
  refreshTrayMenu();
}

function refreshTrayMenu() {
  if (!tray) return;
  const settings = config.get();
  const template = [
    { label: '显示剪贴板历史', click: () => showPopup() },
    {
      label: '清除历史记录',
      click: () => {
        store.clear(true);
        win.webContents.send('history:changed');
      }
    },
    { label: '设置...', click: () => openSettings() },
    { type: 'separator' },
    {
      label: '开机自启动',
      type: 'checkbox',
      checked: settings.launchAtLogin,
      click: (item) => applySettings(config.set({ launchAtLogin: item.checked }))
    },
    { type: 'separator' },
    { label: '退出 Wincy', click: () => quitApp() }
  ];
  tray.setContextMenu(Menu.buildFromTemplate(template));
}

function quitApp() {
  app.isQuitting = true;
  app.quit();
}

function openSettings() {
  if (settingsWin) {
    settingsWin.focus();
    return;
  }
  settingsWin = new BrowserWindow({
    width: 460,
    height: 430,
    title: 'Wincy 设置',
    resizable: false,
    maximizable: false,
    fullscreenable: false,
    backgroundColor: '#1c1c1e',
    autoHideMenuBar: true,
    webPreferences: { preload: PRELOAD, contextIsolation: true, sandbox: false }
  });
  settingsWin.setMenu(null);
  settingsWin.loadFile(path.join(__dirname, '..', 'renderer', 'settings.html'));
  settingsWin.on('closed', () => {
    settingsWin = null;
  });
}

function applySettings(settings) {
  globalShortcut.unregisterAll();
  let hotkeyOk = true;
  if (settings.hotkey) {
    hotkeyOk = globalShortcut.register(settings.hotkey, () => showPopup());
    if (!hotkeyOk) console.warn('[wincy] 快捷键注册失败:', settings.hotkey);
  }
  if (store) store.maxItems = settings.maxItems;
  if (monitor) monitor.maxTextLength = settings.maxTextLength;
  app.setLoginItemSettings({ openAtLogin: Boolean(settings.launchAtLogin) });
  refreshTrayMenu();
  if (settingsWin) settingsWin.webContents.send('settings:changed', settings);
  if (win) win.webContents.send('settings:changed', settings);
  return hotkeyOk;
}

function writeToClipboard(item) {
  if (item.type === 'image') {
    clipboard.writeImage(nativeImage.createFromPath(item.imagePath));
    return;
  }
  const data = { text: item.text || '' };
  if (item.html) data.html = item.html;
  if (item.rtf) data.rtf = item.rtf;
  clipboard.write(data);
}

function pasteItem(id, shouldPaste) {
  const item = store.get(id);
  if (!item) return false;
  writeToClipboard(item);
  store.touch(id);
  // 我们自己写入的剪贴板内容不该再进历史，重新对齐一次哈希指纹。
  const snapshot = monitor.read();
  if (snapshot) monitor.setFingerprint(snapshot);
  const hwnd = targetHwnd;
  hidePopup();
  const settings = config.get();
  if (shouldPaste && settings.pasteAutomatically && hwnd) {
    setTimeout(() => {
      bridge.paste(hwnd).catch((error) => console.warn('[wincy] 自动粘贴失败', error.message));
    }, 80);
  }
  return true;
}

function registerIpc() {
  ipcMain.handle('history:list', () => store.toJSON());
  ipcMain.handle('item:paste', (_event, payload) => pasteItem(payload.id, payload.paste !== false));
  ipcMain.handle('item:pin', (_event, id) => Boolean(store.togglePin(id)));
  ipcMain.handle('item:delete', (_event, id) => store.remove(id));
  ipcMain.handle('history:clear', () => {
    store.clear(true);
    return true;
  });
  ipcMain.handle('history:clearAll', () => {
    store.clear(false);
    return true;
  });
  ipcMain.handle('popup:ready', () => {
    if (win) win.setOpacity(1);
    return true;
  });
  ipcMain.handle('popup:hide', () => {
    hidePopup();
    return true;
  });
  ipcMain.handle('popup:resize', (_event, height) => {
    if (!win || !popupVisible) return;
    if (process.env.WINCY_DEBUG === '1') console.log('[resize] request', height, 'current', win.getSize()[1]);
    const [width, current] = win.getSize();
    const next = Math.round(Math.min(Math.max(height, 130), 640));
    if (Math.abs(next - current) < 2) return;
    const [x, y] = win.getPosition();
    win.setBounds({ x, y, width, height: next });
    keepOnScreen();
  });
  ipcMain.handle('popup:moved', () => {
    dragging = false;
    if (win) {
      const [x, y] = win.getPosition();
      userPosition = { x, y };
    }
    return true;
  });
  ipcMain.handle('popup:moveBy', (_event, { dx, dy }) => {
    if (!win) return;
    const [x, y] = win.getPosition();
    const nextX = Math.round(x + dx);
    const nextY = Math.round(y + dy);
    expectedPosition = { x: nextX, y: nextY };
    win.setPosition(nextX, nextY);
    userPosition = { x: nextX, y: nextY };
  });
  ipcMain.handle('popup:dragging', (_event, active) => {
    dragging = Boolean(active);
    return true;
  });
  ipcMain.handle('settings:get', () => config.get());
  ipcMain.handle('settings:set', (_event, patch) => {
    const settings = config.set(patch);
    const hotkeyOk = applySettings(settings);
    return Object.assign({}, settings, { hotkeyOk });
  });
  ipcMain.handle('app:version', () => app.getVersion());
}

app.whenReady().then(() => {
  log.info('ready, packaged =', app.isPackaged);
  const settings = config.load();
  const dataDir = path.join(app.getPath('userData'), 'history');
  store = new HistoryStore(dataDir, { maxItems: settings.maxItems, maxTextLength: settings.maxTextLength });

  protocol.handle('wincyimg', async (request) => {
    const id = decodeURIComponent(new URL(request.url).hostname);
    const file = path.join(store.imagesDir, id + '.png');
    try {
      const data = await fs.promises.readFile(file);
      return new Response(data, { headers: { 'content-type': 'image/png', 'cache-control': 'no-store' } });
    } catch {
      return new Response('', { status: 404 });
    }
  });

  bridge = new NativeBridge();
  bridge.start();

  monitor = new ClipboardMonitor({
    interval: settings.monitorInterval,
    maxTextLength: settings.maxTextLength,
    onChange: (payload) => {
      const item = store.add(payload);
      log.debug('clipboard changed:', payload.type, 'stored =', Boolean(item));
      if (win && popupVisible) win.webContents.send('history:changed');
    }
  });
  monitor.prime();
  monitor.start();
  log.info('monitor started, interval =', settings.monitorInterval);

  createWindow();
  createTray();
  registerIpc();
  applySettings(settings);
  log.info('window, tray and ipc ready');

  if (process.env.WINCY_DEBUG === '1') {
    win.webContents.on('console-message', (_event, level, message, line, sourceId) => {
      console.log('[renderer:' + level + ']', message, sourceId + ':' + line);
    });
    win.webContents.on('did-fail-load', (_event, code, description) => {
      console.error('[renderer] 加载失败', code, description);
    });
  }

  if (process.env.WINCY_SHOW === '1') {
    setTimeout(() => showPopup(), 1500);
  }

  if (process.env.WINCY_TEST === '1') {
    setTimeout(async () => {
      await showPopup();
      await new Promise((resolve) => setTimeout(resolve, 1500));
      const info = await win.webContents.executeJavaScript(`
        (() => {
          const rows = document.querySelectorAll('.row');
          return {
            rows: rows.length,
            first: rows[0] ? rows[0].innerText.replace(/\\s+/g, ' ').trim() : null,
            count: document.getElementById('count').textContent,
            previewVisible: !document.getElementById('preview').hidden,
            images: Array.from(document.images).map((image) => image.naturalWidth + 'x' + image.naturalHeight),
            windowHeight: window.innerHeight,
            bodyHeight: document.querySelector('.app').getBoundingClientRect().height
          };
        })()
      `);
      console.log('[smoke]', JSON.stringify(info));
      openSettings();
      await new Promise((resolve) => setTimeout(resolve, 1500));
      const settings = await settingsWin.webContents.executeJavaScript(`
        (() => ({
          hotkey: document.getElementById('hotkey').value,
          maxItems: document.getElementById('maxItems').value,
          autoPaste: document.getElementById('autoPaste').checked,
          version: document.getElementById('version').textContent
        }))()
      `);
      console.log('[smoke:settings]', JSON.stringify(settings));
      app.isQuitting = true;
      app.quit();
    }, 1000);
  }

  app.on('activate', () => showPopup());
});

app.on('window-all-closed', (event) => event.preventDefault());

app.on('before-quit', () => {
  app.isQuitting = true;
  if (monitor) monitor.stop();
  if (bridge) bridge.stop();
  globalShortcut.unregisterAll();
});
