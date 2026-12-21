const fs = require('node:fs');
const path = require('node:path');
const { app } = require('electron');

// 打包后的 GUI 进程看不到 stdout，开启 WINCY_DEBUG=1 时把日志落到 userData 目录。
const enabled = process.env.WINCY_DEBUG === '1';
let file = null;

function target() {
  if (file) return file;
  try {
    file = path.join(app.getPath('userData'), 'wincy-debug.log');
  } catch {
    file = '';
  }
  return file;
}

function write(level, args) {
  const line = new Date().toISOString() + ' [' + level + '] ' + args.map((value) => {
    if (value instanceof Error) return value.stack || value.message;
    if (typeof value === 'object') {
      try {
        return JSON.stringify(value);
      } catch {
        return String(value);
      }
    }
    return String(value);
  }).join(' ') + '\n';
  if (enabled) {
    try {
      fs.appendFileSync(target(), line, 'utf8');
    } catch {
      /* 日志写失败不影响主流程 */
    }
  }
  if (level !== 'debug') console[level === 'error' ? 'error' : 'log']('[wincy]', line.trim());
}

module.exports = {
  debug: (...args) => write('debug', args),
  info: (...args) => write('info', args),
  error: (...args) => write('error', args)
};
