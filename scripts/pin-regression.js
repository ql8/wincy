const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const { HistoryStore } = require('../src/main/store');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'wincy-pin-'));
const store = new HistoryStore(dir, { maxItems: 20 });

const first = store.add({ type: 'text', text: 'first' });
const pinned = store.add({ type: 'text', text: 'pinned' });
const last = store.add({ type: 'text', text: 'last' });

store.togglePin(pinned.id);
assert.deepEqual(store.toJSON().map((item) => item.id), [pinned.id, last.id, first.id]);

const newer = store.add({ type: 'text', text: 'newer' });
assert.equal(store.toJSON()[0].id, pinned.id, 'new item must not precede pinned item');

store.add({ type: 'text', text: 'first' });
assert.equal(store.toJSON()[0].id, pinned.id, 'recopied item must not precede pinned item');

store.touch(newer.id);
assert.equal(store.toJSON()[0].id, pinned.id, 'pasted item must not precede pinned item');

store.togglePin(pinned.id);
assert.equal(store.toJSON()[0].id, pinned.id, 'unpinning should leave most recent item on top');

const flushSave = (target) => new Promise((resolve) => {
  clearTimeout(target.saveTimer);
  fs.writeFileSync(
    target.file,
    JSON.stringify({ version: 1, items: target.items }, null, 2),
    'utf8'
  );
  resolve();
});

async function checkPersistence() {
  await flushSave(store);
  const persisted = new HistoryStore(dir, { maxItems: 20 });
  assert.equal(persisted.toJSON().filter((item) => item.pinned).length, 0);

  store.togglePin(pinned.id);
  await flushSave(store);
  const reloaded = new HistoryStore(dir, { maxItems: 20 });
  assert.equal(reloaded.toJSON()[0].id, pinned.id, 'pinned item must stay on top after reload');

  fs.rmSync(dir, { recursive: true, force: true });
  console.log('pin ordering: ok');
}

checkPersistence().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
