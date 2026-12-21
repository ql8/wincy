const wincy = window.wincy;
const ICON_TEXT =
  '<svg viewBox="0 0 24 24"><path d="M5 5h14M5 10h14M5 15h9" /></svg>';
const ICON_PIN =
  '<svg viewBox="0 0 24 24"><path d="M12 17v5M8 3h8l-1 6 3 3H6l3-3-1-6" /></svg>';
const ICON_TRASH =
  '<svg viewBox="0 0 24 24"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" /></svg>';

const MAX_WINDOW_HEIGHT = 620;
const LIST_WIDTH = 520;
const PREVIEW_WIDTH = 520;

const state = {
  items: [],
  filtered: [],
  query: '',
  selected: 0,
  settings: {},
  previewToken: 0
};

const el = {
  list: document.getElementById('list'),
  empty: document.getElementById('empty'),
  search: document.getElementById('search'),
  count: document.getElementById('count'),
  preview: document.getElementById('preview'),
  previewTitle: null,
  previewBody: null,
  clearAll: document.getElementById('clear-all')
};

const api = window.wincy;

function escapeHtml(value) {
  return String(value).replace(/[&<>"']/g, (char) => ({
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;'
  })[char]);
}

function formatSize(bytes) {
  if (!bytes) return '';
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
  return (bytes / 1024 / 1024).toFixed(1) + ' MB';
}

function formatTime(timestamp) {
  const date = new Date(timestamp);
  const now = new Date();
  const diff = Math.floor((now - date) / 1000);
  if (diff < 60) return '刚刚';
  if (diff < 3600) return Math.floor(diff / 60) + ' 分钟前';
  const sameDay = date.toDateString() === now.toDateString();
  const pad = (n) => String(n).padStart(2, '0');
  if (sameDay) return '今天 ' + pad(date.getHours()) + ':' + pad(date.getMinutes());
  const yesterday = new Date(now.getTime() - 86400000);
  if (date.toDateString() === yesterday.toDateString()) {
    return '昨天 ' + pad(date.getHours()) + ':' + pad(date.getMinutes());
  }
  return (
    date.getFullYear() + '-' + pad(date.getMonth() + 1) + '-' + pad(date.getDate()) +
    ' ' + pad(date.getHours()) + ':' + pad(date.getMinutes())
  );
}

function oneLine(text) {
  return String(text || '').replace(/\s+/g, ' ').trim();
}

function applyFilter() {
  const query = state.query.trim().toLowerCase();
  if (!query) {
    state.filtered = state.items.slice();
  } else {
    state.filtered = state.items.filter((item) =>
      (item.text || '').toLowerCase().includes(query)
    );
  }
  if (state.selected >= state.filtered.length) state.selected = Math.max(0, state.filtered.length - 1);
}

function rowHtml(item, index) {
  const isImage = item.type === 'image';
  const thumb = isImage && item.thumb ? '<img src="' + item.thumb + '" alt="" />' : ICON_TEXT;
  const title = isImage
    ? '图片 ' + (item.width || '?') + '×' + (item.height || '?')
    : oneLine(item.text).slice(0, 300) || '（空内容）';
  const metaParts = [formatTime(item.createdAt)];
  if (isImage) metaParts.push(formatSize(item.bytes));
  else metaParts.push(formatSize(item.bytes), '文本');
  const shortcut = index < 9 ? '<span class="shortcut">Alt+' + (index + 1) + '</span>' : '';
  const pin = item.pinned ? '<span title="已固定">' + ICON_PIN + '</span>' : '';
  return (
    '<div class="row' + (index === state.selected ? ' selected' : '') + '" data-id="' + item.id + '">' +
      '<div class="thumb">' + (isImage ? thumb : ICON_TEXT) + '</div>' +
      '<div class="content">' +
        '<div class="title">' + escapeHtml(title) + '</div>' +
        '<div class="meta">' + escapeHtml(metaParts.filter(Boolean).join(' · ')) + '</div>' +
      '</div>' +
      '<div class="badges">' + pin + shortcut + '</div>' +
      '<div class="actions">' +
        '<button data-act="pin" title="' + (item.pinned ? '取消固定' : '固定') + '">' + ICON_PIN + '</button>' +
        '<button data-act="delete" title="删除">' + ICON_TRASH + '</button>' +
      '</div>' +
    '</div>'
  );
}

function renderPreview() {
  const item = state.filtered[state.selected];
  const enabled = state.settings.showPreviewPane !== false;
  if (!item || !enabled) {
    el.preview.hidden = true;
    state.previewToken += 1;
    return;
  }
  el.preview.hidden = false;
  if (!el.previewTitle) {
    el.preview.innerHTML = '<div class="preview-title"></div><div class="preview-body"></div>';
    el.previewTitle = el.preview.querySelector('.preview-title');
    el.previewBody = el.preview.querySelector('.preview-body');
  }
  const token = ++state.previewToken;
  el.previewTitle.textContent = item.type === 'image' ? '图片预览' : '文本预览';
  if (item.type === 'image') {
    let image = el.previewBody.querySelector('img');
    if (!image) {
      el.previewBody.replaceChildren();
      image = document.createElement('img');
      image.alt = '';
      el.previewBody.appendChild(image);
    }
    // WebView2 在 Windows 上把自定义协议映射成 http://wincyimg.localhost/...
    const url = 'http://wincyimg.localhost/' + encodeURIComponent(item.id);
    if (image.dataset.src !== url) {
      const next = new Image();
      next.onload = () => {
        if (token === state.previewToken) {
          image.src = url;
          image.dataset.src = url;
        }
      };
      next.onerror = () => console.error('image preview request failed', item.id);
      next.src = url;
    }
  } else {
    const image = el.previewBody.querySelector('img');
    if (image) image.remove();
    el.previewBody.textContent = oneLine(item.text).slice(0, 4000);
  }
}

function syncSize() {
  const chrome =
    document.querySelector('.search').offsetHeight + document.querySelector('.footer').offsetHeight;
  const listMax = MAX_WINDOW_HEIGHT - chrome;
  const visibleList = !el.list.hidden;
  el.list.style.maxHeight = listMax + 'px';
  const contentHeight = visibleList ? el.list.scrollHeight : el.empty.offsetHeight + 8;
  const previewEnabled = state.settings.showPreviewPane !== false;
  const height = chrome + Math.min(Math.max(contentHeight, previewEnabled ? 360 : 0), listMax) + 2;
  api.resize(height, previewEnabled ? LIST_WIDTH + PREVIEW_WIDTH : LIST_WIDTH);
}

function renderList() {
  const html = [];
  let pinnedHeaderDone = false;
  state.filtered.forEach((item, index) => {
    if (item.pinned && !pinnedHeaderDone) {
      pinnedHeaderDone = true;
      html.push('<div class="section">已固定</div>');
    }
    html.push(rowHtml(item, index));
  });
  el.list.innerHTML = html.join('');
}

function updateSelection() {
  const rows = el.list.querySelectorAll('.row');
  rows.forEach((row, index) => row.classList.toggle('selected', index === state.selected));
  renderPreview();
  syncSize();
  const selectedRow = el.list.querySelector('.row.selected');
  if (selectedRow) selectedRow.scrollIntoView({ block: 'nearest' });
}

function render() {
  applyFilter();
  const hasItems = state.filtered.length > 0;
  el.list.hidden = !hasItems;
  el.empty.hidden = hasItems;
  el.empty.textContent = state.query
    ? '没有匹配 “' + state.query + '” 的记录'
    : '还没有剪贴板记录，复制点什么试试';
  renderList();

  const total = state.items.length;
  el.count.textContent = state.query
    ? state.filtered.length + ' / ' + total + ' 项'
    : total + ' 项' + (total ? ' · ' + state.items.filter((i) => i.pinned).length + ' 项已固定' : '');

  updateSelection();
  api.ready();
}

async function reload() {
  state.items = await api.listHistory();
  render();
}

function move(delta) {
  if (!state.filtered.length) return;
  state.selected = (state.selected + delta + state.filtered.length) % state.filtered.length;
  updateSelection();
}

function selectIndex(index) {
  if (index < 0 || index >= state.filtered.length) return;
  state.selected = index;
  updateSelection();
}

function pasteSelected(shouldPaste) {
  const item = state.filtered[state.selected];
  if (item) api.paste(item.id, shouldPaste);
}


function bindWindowDrag() {
  const header = document.querySelector('.search');
  const footer = document.querySelector('.footer');
  if (!header || !footer) return;

  const canDrag = (event) =>
    !event.target.closest('#search') && !event.target.closest('button') && !event.target.closest('.row');

  let dragging = false;
  let lastX = 0;
  let lastY = 0;

  const onDragMove = (event) => {
    if (!dragging) return;
    const dx = event.screenX - lastX;
    const dy = event.screenY - lastY;
    lastX = event.screenX;
    lastY = event.screenY;
    if (dx || dy) api.moveBy(dx, dy);
  };

  const endDrag = () => {
    if (!dragging) return;
    dragging = false;
    window.removeEventListener('pointermove', onDragMove);
    window.removeEventListener('pointerup', endDrag);
    window.removeEventListener('pointercancel', endDrag);
    window.removeEventListener('blur', endDrag);
    api.dragState(false);
    api.moved();
  };

  // 用 pointer 事件并设置捕获，鼠标划出窗口也不会丢事件
  const onPointerDown = (event) => {
    if (event.button !== 0 || !canDrag(event)) return;
    event.preventDefault();
    dragging = true;
    lastX = event.screenX;
    lastY = event.screenY;
    api.dragState(true);
    try {
      event.target.setPointerCapture(event.pointerId);
    } catch (error) {
      /* 老版本浏览器忽略 */
    }
    window.addEventListener('pointermove', onDragMove);
    window.addEventListener('pointerup', endDrag);
    window.addEventListener('pointercancel', endDrag);
    window.addEventListener('blur', endDrag);
  };

  header.addEventListener('pointerdown', onPointerDown);
  footer.addEventListener('pointerdown', onPointerDown);

  // 拖动过程中不要让悬停改选，避免列表重排
  el.list.addEventListener('pointermove', (event) => {
    if (dragging) return;
    const row = event.target.closest('.row');
    if (!row) return;
    const index = Array.prototype.indexOf.call(el.list.querySelectorAll('.row'), row);
    if (index >= 0 && index !== state.selected) selectIndex(index);
  });
}

function bindEvents() {
  bindWindowDrag();
  el.search.addEventListener('input', () => {
    state.query = el.search.value;
    state.selected = 0;
    render();
  });

  el.clearAll.addEventListener('click', async () => {
    await api.clear();
    reload();
  });

  el.list.addEventListener('click', (event) => {
    const row = event.target.closest('.row');
    if (!row) return;
    const button = event.target.closest('button[data-act]');
    const id = row.dataset.id;
    if (button) {
      event.stopPropagation();
      if (button.dataset.act === 'pin') api.pin(id).then(reload);
      else api.remove(id).then(reload);
      return;
    }
    api.paste(id, !event.altKey);
  });

  document.addEventListener('keydown', (event) => {
    if (event.altKey && event.code && /^(Digit|Numpad)[1-9]$/.test(event.code)) {
      event.preventDefault();
      const index = Number(event.code.slice(-1)) - 1;
      if (index < state.filtered.length) {
        state.selected = index;
        api.paste(state.filtered[index].id, true);
      }
      return;
    }
    switch (event.key) {
      case 'Escape':
        event.preventDefault();
        if (state.query) {
          state.query = '';
          el.search.value = '';
          state.selected = 0;
          render();
        } else {
          api.hide();
        }
        break;
      case 'ArrowDown':
        event.preventDefault();
        move(1);
        break;
      case 'ArrowUp':
        event.preventDefault();
        move(-1);
        break;
      case 'Enter':
        event.preventDefault();
        pasteSelected(!event.altKey);
        break;
      case 'Delete':
        if (!state.query && state.filtered.length) {
          event.preventDefault();
          api.remove(state.filtered[state.selected].id).then(reload);
        }
        break;
      case 'Tab':
        event.preventDefault();
        break;
      default:
        break;
    }
  });
}

async function bootstrap() {
  state.settings = await api.getSettings();
  bindEvents();
  await reload();

  api.onShow(async () => {
    state.query = '';
    el.search.value = '';
    state.selected = 0;
    await reload();
    el.search.focus();
  });

  api.onHistoryChanged(() => {
    reload();
  });

  api.onSettingsChanged((settings) => {
    state.settings = settings;
    render();
  });

  el.search.focus();
}

bootstrap().catch((error) => console.error(error));
