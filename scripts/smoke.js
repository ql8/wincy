const path = require('node:path');
const { spawn } = require('node:child_process');

const electronPath = require('electron');
const root = path.join(__dirname, '..');

const child = spawn(electronPath, ['.'], {
  cwd: root,
  env: Object.assign({}, process.env, { WINCY_TEST: '1', WINCY_DEBUG: '1' }),
  stdio: 'inherit'
});

child.on('exit', (code) => process.exit(code === null ? 1 : code));
