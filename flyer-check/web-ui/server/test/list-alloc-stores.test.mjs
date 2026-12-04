// Chọn cửa hàng đọc của 掲載商品リスト (list-alloc-stores.mjs, người dùng 2026-11-27): bảng theo bản, lựa chọn chung lưu trên
// server, mỗi lượt chụp lựa chọn và chạy exe (giả) với bảng của lượt (not_in_use = cửa hàng bỏ tích).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { after, before, describe, test } from 'node:test';
import { client, makeUser, startTestServer } from './helpers.mjs';

const FAKE_EXE = path.join(path.dirname(fileURLToPath(import.meta.url)), 'fixtures', 'fake-flyer-check.mjs');
// File .xlsx giả: server chỉ kiểm đuôi + đầu file zip.
const XLSX = Buffer.concat([Buffer.from([0x50, 0x4b, 0x03, 0x04]), Buffer.from('giả xlsx')]);
const tick = (ms = 20) => new Promise((r) => setTimeout(r, ms));

const TABLE = {
  _note: 'bảng thử',
  editions: {
    日常型版: { count: 3, stores: { 202: '下板橋', 204: '磯子', 293: '辻堂太平' } },
    毎日来店型版: { count: 2, stores: { 270: '中町', 309: '小手指' } },
    郊外小型版: { count: 2, stores: { 203: '習志野台', 259: '藤原' } },
  },
  store_limits: { IY3: { stores: { 505: '洋光台' }, reason: 'IY3' } },
  not_in_use: { stores: { 259: '藤原', 293: '辻堂太平', 309: '小手指', 999: 'ngoài bảng' }, notes: { 259: 'chưa hoạt động', 999: 'mã ngoài bản' }, reason: 'mặc định' },
};

let srv;
let dir;
let A;
let B;
let userA;
let L;

async function waitRun(c, id, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    const r = await c.get(`/api/list-alloc/runs/${id}`);
    assert.equal(r.status, 200, r.text);
    if (['done', 'error', 'cancelled'].includes(r.data.status)) return r.data;
    if (Date.now() > end) throw new Error(`lượt ${id} chưa xong: ${r.text}`);
    await tick(30);
  }
}

let seq = 0;
async function startRun(c, body = {}) {
  const batch = `stores${++seq}x`;
  const up = await c.put(`/api/list-alloc/uploads?batch=${batch}&name=${encodeURIComponent('３６土6510102213 1.xlsx')}`, XLSX);
  assert.equal(up.status, 201, up.text);
  return { batch, r: await c.post('/api/list-alloc/runs', { batch, ...body }) };
}

const runDir = (id) => path.join(srv.dataDir, 'list-alloc', 'results', 'excel', id);
const readJson = (f) => JSON.parse(fs.readFileSync(f, 'utf8'));

before(async () => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-test-stores-'));
  fs.writeFileSync(path.join(dir, 'list-alloc-stores.json'), JSON.stringify(TABLE));
  process.env.FLYER_CHECK_LIST_ALLOC_STORES = path.join(dir, 'list-alloc-stores.json');
  process.env.FLYER_CHECK_EXE = FAKE_EXE;
  process.env.FLYER_CHECK_LIST_ALLOC_REVIEW = '0';
  srv = await startTestServer({ auth: true });
  userA = await makeUser('st-a');
  const userB = await makeUser('st-b');
  A = client(srv.base);
  B = client(srv.base);
  await A.login('st-a', userA.password);
  await B.login('st-b', userB.password);
  L = (await import('../src/list-alloc.mjs'))._internal;
  L.limits.review = false;
});

after(() => {
  srv.close();
  fs.rmSync(dir, { recursive: true, force: true });
  delete process.env.FLYER_CHECK_LIST_ALLOC_STORES;
  delete process.env.FLYER_CHECK_EXE;
  delete process.env.FLYER_CHECK_LIST_ALLOC_REVIEW;
});

describe('掲載商品リスト: chọn cửa hàng đọc', () => {
  test('cần đăng nhập', async () => {
    const anon = client(srv.base);
    assert.equal((await anon.get('/api/list-alloc/stores')).status, 401);
    const put = await fetch(`${srv.base}/api/list-alloc/stores`, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ excluded: [] }) });
    assert.equal(put.status, 401);
  });

  test('bảng theo bản (IY3 ngay sau 日常型版) + mặc định bỏ tích = not_in_use có trong bảng', async () => {
    const r = await A.get('/api/list-alloc/stores');
    assert.equal(r.status, 200, r.text);
    assert.deepEqual(r.data.groups.map((g) => [g.key, g.parent, g.stores.map((s) => s.code)]), [
      ['日常型版', null, ['202', '204', '293']],
      ['IY3', '日常型版', ['505']],
      ['毎日来店型版', null, ['270', '309']],
      ['郊外小型版', null, ['203', '259']],
    ]);
    assert.equal(r.data.total, 8);
    assert.deepEqual(r.data.excluded, ['259', '293', '309'], '999 không có trong bản nào: không hiện');
    assert.deepEqual(r.data.defaults, ['259', '293', '309']);
    assert.equal(r.data.isDefault, true);
    assert.equal(r.data.version, '');
  });

  test('lượt không gửi lựa chọn: dùng lựa chọn đang lưu; exe đọc bảng của lượt', async () => {
    const { r } = await startRun(A);
    assert.equal(r.status, 202, r.text);
    assert.deepEqual(r.data.stores, {
      total: 8,
      read: 5,
      excluded: [
        { code: '259', name: '藤原', edition: '郊外小型版' },
        { code: '293', name: '辻堂太平', edition: '日常型版' },
        { code: '309', name: '小手指', edition: '毎日来店型版' },
      ],
    });
    const done = await waitRun(A, r.data.id);
    assert.equal(done.status, 'done', done.error);
    const args = readJson(path.join(runDir(r.data.id), 'args.json'));
    assert.equal(path.resolve(args.storesEnv), path.join(runDir(r.data.id), 'stores.json'));
    const table = readJson(args.storesEnv);
    assert.deepEqual(table.editions, JSON.parse(JSON.stringify(TABLE.editions)), 'các bản giữ nguyên bảng gốc');
    assert.deepEqual(Object.keys(table.not_in_use.stores).sort(), ['259', '293', '309', '999'], 'mã ngoài bản của bảng gốc giữ nguyên');
    assert.deepEqual(table.not_in_use.notes, { 259: 'chưa hoạt động', 999: 'mã ngoài bản' });
    assert.equal(fs.existsSync(path.join(runDir(r.data.id), 'run.json')) && readJson(path.join(runDir(r.data.id), 'run.json')).stores.read, 5);
  });

  test('lượt gửi lựa chọn: tích tất cả / bỏ cả một bản; mã lạ bỏ qua', async () => {
    const st = (await A.get('/api/list-alloc/stores')).data;
    const all = await startRun(A, { stores: { excluded: [], version: st.version } });
    assert.equal(all.r.status, 202, all.r.text);
    assert.deepEqual(all.r.data.stores, { total: 8, read: 8, excluded: [] });
    await waitRun(A, all.r.data.id);
    const t1 = readJson(path.join(runDir(all.r.data.id), 'stores.json'));
    assert.deepEqual(Object.keys(t1.not_in_use.stores), ['999']);

    const some = await startRun(A, { stores: { excluded: ['203', '259', '505', 'xx', '../a'], version: st.version } });
    assert.equal(some.r.status, 202, some.r.text);
    assert.deepEqual(some.r.data.stores.excluded.map((s) => [s.code, s.edition]), [['203', '郊外小型版'], ['259', '郊外小型版'], ['505', '日常型版']]);
    await waitRun(A, some.r.data.id);
    const t2 = readJson(path.join(runDir(some.r.data.id), 'stores.json'));
    assert.deepEqual(Object.keys(t2.not_in_use.stores).sort(), ['203', '259', '505', '999']);
    // Lượt không đổi lựa chọn đang lưu.
    assert.deepEqual((await A.get('/api/list-alloc/stores')).data.excluded, ['259', '293', '309']);
  });

  test('lưu lựa chọn: chung mọi tài khoản; version cũ → 409 (không ghi đè); dữ liệu sai → 400', async () => {
    const st = (await A.get('/api/list-alloc/stores')).data;
    const put = (c, body) => fetch(`${srv.base}/api/list-alloc/stores`, { method: 'PUT', headers: { 'content-type': 'application/json', cookie: c.cookie }, body: JSON.stringify(body) });
    // client() của helpers không có PUT JSON: dùng fetch với cookie đăng nhập riêng.
    const login = async (u) => {
      const res = await fetch(`${srv.base}/api/auth/login`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(u) });
      return { cookie: res.headers.get('set-cookie').split(';')[0] };
    };
    const ca = await login({ username: 'st-a', password: userA.password });
    const r1 = await put(ca, { excluded: ['259', '270', '270', 'zz'], version: st.version });
    assert.equal(r1.status, 200, await r1.clone().text());
    const saved = await r1.json();
    assert.deepEqual(saved.excluded, ['259', '270']);
    assert.equal(saved.isDefault, false);
    assert.ok(saved.version);
    assert.ok(saved.updatedBy);
    const seen = (await B.get('/api/list-alloc/stores')).data;
    assert.deepEqual(seen.excluded, ['259', '270'], 'tài khoản khác thấy cùng lựa chọn');

    const stale = await put(ca, { excluded: [], version: st.version });
    assert.equal(stale.status, 409);
    assert.deepEqual((await B.get('/api/list-alloc/stores')).data.excluded, ['259', '270'], '409 không ghi đè');
    assert.equal((await put(ca, { excluded: 'x', version: saved.version })).status, 400);

    // Lượt gửi version cũ → 409, file tải lên của lượt bị xoá.
    const { batch, r } = await startRun(A, { stores: { excluded: [], version: st.version } });
    assert.equal(r.status, 409, r.text);
    const up = path.join(srv.dataDir, 'list-alloc', 'uploads', userA.id, batch);
    for (let i = 0; i < 100 && fs.existsSync(up); i++) await tick(20);
    assert.equal(fs.existsSync(up), false);
    // Lượt không gửi lựa chọn dùng lựa chọn vừa lưu.
    const cur = await startRun(A);
    assert.equal(cur.r.status, 202, cur.r.text);
    assert.deepEqual(cur.r.data.stores.excluded.map((s) => s.code), ['259', '270']);
    await waitRun(A, cur.r.data.id);
  });

  test('bảng gốc không đọc được: GET báo lỗi, lượt vẫn chạy như trước (không bảng của lượt)', async () => {
    const saved = process.env.FLYER_CHECK_LIST_ALLOC_STORES;
    process.env.FLYER_CHECK_LIST_ALLOC_STORES = path.join(dir, 'khong-co.json');
    try {
      assert.equal((await A.get('/api/list-alloc/stores')).status, 500);
      const { r } = await startRun(A);
      assert.equal(r.status, 202, r.text);
      assert.equal(r.data.stores, null);
      await waitRun(A, r.data.id);
      assert.equal(fs.existsSync(path.join(runDir(r.data.id), 'stores.json')), false);
      const args = readJson(path.join(runDir(r.data.id), 'args.json'));
      assert.equal(args.storesEnv, path.join(dir, 'khong-co.json'), 'exe nhận biến môi trường của server như trước');
    } finally {
      process.env.FLYER_CHECK_LIST_ALLOC_STORES = saved;
    }
  });
});
