const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

// 历史记录持久化：JSON 索引 + 独立图片文件，避免引入原生数据库依赖。
class HistoryStore {
  constructor(dir, options = {}) {
    this.dir = dir;
    this.imagesDir = path.join(dir, 'images');
    this.file = path.join(dir, 'history.json');
    this.maxItems = options.maxItems || 200;
    this.maxTextLength = options.maxTextLength || 50000;
    this.items = [];
    this.saveTimer = null;
    fs.mkdirSync(this.imagesDir, { recursive: true });
    this.load();
  }

  load() {
    try {
      const parsed = JSON.parse(fs.readFileSync(this.file, 'utf8'));
      this.items = Array.isArray(parsed.items) ? parsed.items.filter((item) => item && item.id) : [];
    } catch {
      this.items = [];
    }
    this.sortPinned();
    const known = new Set(this.items.filter((i) => i.type === 'image').map((i) => i.id + '.png'));
    for (const file of fs.readdirSync(this.imagesDir)) {
      if (!known.has(file)) fs.rmSync(path.join(this.imagesDir, file), { force: true });
    }
  }

  save() {
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => {
      try {
        fs.writeFileSync(this.file, JSON.stringify({ version: 1, items: this.items }, null, 2), 'utf8');
      } catch (error) {
        console.error('[wincy] 保存历史失败', error);
      }
    }, 300);
  }

  hash(payload) {
    const source = payload.type === 'image' ? payload.buffer : payload.text;
    return payload.type + ':' + crypto.createHash('sha1').update(source).digest('hex');
  }

  add(payload) {
    const hash = this.hash(payload);
    const existingIndex = this.items.findIndex((item) => item.hash === hash);
    if (existingIndex >= 0) {
      const [existing] = this.items.splice(existingIndex, 1);
      existing.copiedAt = Date.now();
      if (!existing.pinned) this.items.unshift(existing);
      else this.items.splice(this.firstUnpinnedIndex(), 0, existing);
      this.sortPinned();
      this.save();
      return existing;
    }

    const id = crypto.randomUUID();
    const item = {
      id,
      hash,
      type: payload.type,
      pinned: false,
      createdAt: Date.now(),
      copiedAt: Date.now()
    };

    if (payload.type === 'image') {
      item.width = payload.width;
      item.height = payload.height;
      item.imagePath = path.join(this.imagesDir, id + '.png');
      item.bytes = payload.buffer.length;
      try {
        fs.writeFileSync(item.imagePath, payload.buffer);
      } catch (error) {
        console.error('[wincy] 写入图片失败', error);
        return null;
      }
    } else {
      item.text = payload.text.slice(0, this.maxTextLength);
      item.html = payload.html ? payload.html.slice(0, this.maxTextLength) : '';
      item.rtf = payload.rtf ? payload.rtf.slice(0, this.maxTextLength) : '';
      item.bytes = Buffer.byteLength(item.text, 'utf8');
    }

    this.items.unshift(item);
    this.sortPinned();
    this.trim();
    this.save();
    return item;
  }

  firstUnpinnedIndex() {
    const index = this.items.findIndex((item) => !item.pinned);
    return index < 0 ? this.items.length : index;
  }

  sortPinned() {
    this.items.sort((a, b) => Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)));
  }

  trim() {
    if (this.items.length <= this.maxItems) return;
    for (let i = this.items.length - 1; i >= 0 && this.items.length > this.maxItems; i -= 1) {
      if (this.items[i].pinned) continue;
      this.removeFile(this.items[i]);
      this.items.splice(i, 1);
    }
  }

  removeFile(item) {
    if (item.imagePath) fs.rmSync(item.imagePath, { force: true });
  }

  get(id) {
    return this.items.find((item) => item.id === id) || null;
  }

  togglePin(id) {
    const item = this.get(id);
    if (!item) return null;
    item.pinned = !item.pinned;
    this.sortPinned();
    this.save();
    return item;
  }

  remove(id) {
    const index = this.items.findIndex((item) => item.id === id);
    if (index < 0) return false;
    this.removeFile(this.items[index]);
    this.items.splice(index, 1);
    this.save();
    return true;
  }

  clear(unpinnedOnly = true) {
    const kept = unpinnedOnly ? this.items.filter((item) => item.pinned) : [];
    for (const item of this.items) {
      if (!kept.includes(item)) this.removeFile(item);
    }
    this.items = kept;
    this.save();
  }

  touch(id) {
    const index = this.items.findIndex((item) => item.id === id);
    if (index <= 0) return;
    const [item] = this.items.splice(index, 1);
    item.copiedAt = Date.now();
    const insertAt = item.pinned ? 0 : this.firstUnpinnedIndex();
    this.items.splice(insertAt, 0, item);
    this.sortPinned();
    this.save();
  }

  // 供渲染进程使用的精简视图，避免把整段原文/路径都塞进 IPC。
  toJSON() {
    return this.items.map((item) => ({
      id: item.id,
      type: item.type,
      pinned: item.pinned,
      createdAt: item.createdAt,
      bytes: item.bytes,
      width: item.width,
      height: item.height,
      text: item.type === 'text' ? item.text : '',
      hasHtml: Boolean(item.html),
      imageUrl: item.type === 'image' ? 'wincyimg://' + item.id : ''
    }));
  }
}

module.exports = { HistoryStore };
