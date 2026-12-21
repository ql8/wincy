const crypto = require('node:crypto');
const { clipboard } = require('electron');
const log = require('./log');

// Windows 没有剪贴板变更事件，只能轮询；用内容哈希判断是否需要入库。
class ClipboardMonitor {
  constructor({ interval = 350, maxTextLength = 50000, onChange } = {}) {
    this.interval = interval;
    this.maxTextLength = maxTextLength;
    this.onChange = onChange;
    this.timer = null;
    this.lastHash = '';
  }

  // 启动时先把当前剪贴板记为“已知”，避免无故产生一条历史
  prime() {
    const payload = this.read();
    if (payload) this.lastHash = this.hashOf(payload);
  }

  start() {
    if (this.timer) return;
    this.timer = setInterval(() => this.tick(), this.interval);
  }

  stop() {
    clearInterval(this.timer);
    this.timer = null;
  }

  // 粘贴前我们自己写剪贴板，这里同步一次指纹以免产生一条重复记录。
  setFingerprint(payload) {
    this.lastHash = this.hashOf(payload);
  }

  tick() {
    let payload;
    try {
      payload = this.read();
    } catch (error) {
      log.error('读取剪贴板失败', error);
      return;
    }
    if (!payload) return;
    const hash = this.hashOf(payload);
    if (hash === this.lastHash) return;
    this.lastHash = hash;
    this.onChange(payload, hash);
  }

  hashOf(payload) {
    const source = payload.type === 'image' ? payload.buffer : payload.text;
    return payload.type + ':' + crypto.createHash('sha1').update(source).digest('hex');
  }

  read() {
    const image = clipboard.readImage();
    if (!image.isEmpty()) {
      const size = image.getSize();
      // 超大截图直接丢弃，避免历史文件膨胀。
      if (size.width > 8000 || size.height > 8000) return null;
      const buffer = image.toPNG();
      if (buffer.length > 12 * 1024 * 1024) return null;
      return { type: 'image', buffer, width: size.width, height: size.height };
    }

    const text = clipboard.readText();
    if (!text || !text.trim()) return null;
    if (text.length > this.maxTextLength) return null;
    let html = '';
    let rtf = '';
    try {
      html = clipboard.readHTML();
      rtf = clipboard.readRTF();
    } catch {
      /* 某些应用不提供富文本，忽略 */
    }
    return { type: 'text', text, html, rtf };
  }
}

module.exports = { ClipboardMonitor };
