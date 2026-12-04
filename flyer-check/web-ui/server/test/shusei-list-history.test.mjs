// Lịch sử List 万代 theo tuần (2026-11-17): đọc <kho>\list-db\<năm>-<tuần>w.json do shusei-check.exe ghi.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

const store = fs.mkdtempSync(path.join(os.tmpdir(), 'shusei-lh-'));
process.env.SHUSEI_STORE = store;
const { shuseiListHistory, shuseiListWeeks, shuseiStoreDir } = await import('../src/shusei-list-history.mjs');

const write = (key, db) => {
  fs.mkdirSync(path.join(store, 'list-db'), { recursive: true });
  fs.writeFileSync(path.join(store, 'list-db', `${key}.json`), JSON.stringify(db));
};

test('kho theo tuần: tuần mới nhất trước, đọc chuỗi file và trạng thái', () => {
  assert.equal(shuseiStoreDir(), path.resolve(store));
  assert.deepEqual(shuseiListWeeks(), []);
  write('2026-36w', {
    key: '2026-36w', updated_at: '2026-11-17 10:58:17',
    tags: { A: { head_sp: 19, head_time: '2026/10/20 17:59', rows_now: 793, orikomi: '1027', files: 2, pending: 0 } },
    files: [
      { tag: 'A', name: '36w_A_ラフリスト_1006.pdf', kind: 'base', sp_now: 4, sp_compare: 4, rows: 776, status: 'base', added_at: '2026-11-17 10:50:00' },
      { tag: 'A', name: '36w_A_ラフ戻し_修正リスト_1013.pdf', kind: 'diff', sp_now: 8, sp_compare: 4, rows: 97, marks: { add: 16, chg: 79, del: 2 }, status: 'applied', added_at: '2026-11-17 10:51:00' },
    ],
    replaced: [], removed: [{ name: 'x.pdf', tag: 'A', reason: 'gỡ', at: '2026-11-17 11:00:00' }],
  });
  write('2026-35w', { key: '2026-35w', updated_at: '2026-11-10 09:00:00', tags: {}, files: [] });
  write('2025-52w', { key: '2025-52w', updated_at: '2025-12-20 09:00:00', tags: {}, files: [] });
  fs.writeFileSync(path.join(store, 'list-db', 'rac.json'), '{}');

  const weeks = shuseiListWeeks();
  assert.deepEqual(weeks.map((w) => w.key), ['2026-36w', '2026-35w', '2025-52w']);
  assert.equal(weeks[0].files, 2);
  assert.deepEqual(weeks[0].tags.map((t) => [t.tag, t.headSp, t.rowsNow]), [['A', 19, 793]]);

  const h = shuseiListHistory('2026-36w');
  assert.equal(h.found, true);
  assert.equal(h.week, '36w');
  assert.equal(h.updatedAt, '2026-11-17T10:58:17');
  assert.deepEqual(h.files.map((f) => [f.kind, f.spCompare, f.spNow, f.status]), [['base', 4, 4, 'base'], ['diff', 4, 8, 'applied']]);
  assert.equal(h.removed[0].tag, 'A');
});

test('khoá tuần sai / chưa có → found false, không đọc file ngoài kho', () => {
  assert.equal(shuseiListHistory('2026-40w').found, false);
  assert.equal(shuseiListHistory('../../x').found, false);
});
