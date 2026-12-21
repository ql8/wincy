const path = require('node:path');
const { spawn } = require('node:child_process');

// 常驻的 PowerShell 助手：取前台窗口句柄 + 发送 Ctrl+V。
// 相比每次调用都冷启动 powershell，这里只付一次启动成本。
class NativeBridge {
  constructor() {
    this.proc = null;
    this.pending = [];
    this.buffer = '';
    this.dead = false;
  }

  start() {
    if (this.proc || this.dead) return;
    // 打包后脚本会被解包到 app.asar.unpacked，PowerShell 只能读真实文件路径
    const script = path.join(__dirname, 'helper.ps1').replace('app.asar', 'app.asar.unpacked');
    try {
      this.proc = spawn('powershell', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', script], {
        stdio: ['pipe', 'pipe', 'ignore'],
        windowsHide: true
      });
    } catch (error) {
      console.error('[wincy] 无法启动 PowerShell 助手', error);
      this.dead = true;
      return;
    }
    this.proc.stdout.setEncoding('utf8');
    this.proc.stdout.on('data', (chunk) => this.onData(chunk));
    this.proc.on('error', () => {
      this.dead = true;
      this.flushPending(new Error('助手进程错误'));
    });
    this.proc.on('exit', () => {
      this.proc = null;
      this.flushPending(new Error('助手进程退出'));
    });
  }

  onData(chunk) {
    this.buffer += chunk;
    let index;
    while ((index = this.buffer.indexOf('\n')) >= 0) {
      const line = this.buffer.slice(0, index).trim();
      this.buffer = this.buffer.slice(index + 1);
      const entry = this.pending.shift();
      if (entry) entry.resolve(line);
    }
  }

  flushPending(error) {
    const pending = this.pending;
    this.pending = [];
    for (const entry of pending) entry.reject(error);
  }

  request(line, timeout = 3000) {
    this.start();
    if (!this.proc) return Promise.reject(new Error('PowerShell 助手不可用'));
    return new Promise((resolve, reject) => {
      const entry = {
        resolve,
        reject,
        timer: setTimeout(() => {
          const index = this.pending.indexOf(entry);
          if (index >= 0) this.pending.splice(index, 1);
          reject(new Error('PowerShell 助手超时'));
        }, timeout)
      };
      entry.resolve = (value) => {
        clearTimeout(entry.timer);
        resolve(value);
      };
      this.pending.push(entry);
      this.proc.stdin.write(line + '\n');
    });
  }

  async foregroundWindow() {
    const value = await this.request('FG');
    const hwnd = Number.parseInt(value, 10);
    return Number.isFinite(hwnd) && hwnd > 0 ? hwnd : 0;
  }

  async paste(hwnd) {
    if (!hwnd) return false;
    const result = await this.request('PASTE ' + hwnd, 5000);
    return !String(result).startsWith('err');
  }

  stop() {
    if (this.proc) {
      this.proc.kill();
      this.proc = null;
    }
  }
}

module.exports = { NativeBridge };
