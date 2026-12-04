// Trang 掲載商品リスト (list-alloc.mjs): tải List lên, chạy exe (giả) xếp chung khoá với job chat, trả kết quả / Excel,
// lịch sử dạng chat. exe là bản giả (không chạy exe thật, ghi result.json schema 2 — 差分リスト), dữ liệu trong thư mục tạm.
// Chỉ tính trên file đính kèm (người dùng 2026-10-27: "không lấy kết quả cũ, chỉ lấy kết quả của file đã add vào"): lượt
// phải có file đính kèm, exe chỉ nhận các file đó (`--list-file`). Không bao giờ đụng kho của hệ thống kiểm tờ rơi
// (FLYER_CHECK_STORE, không truyền biến đó cho exe) hay kho riêng cũ của trang (<dataDir>\list-alloc\store).
// v4 — chỉ Excel, không 号 (người dùng 2026-11-02, tmp/list_alloc_impl/diff_v2/CONTRACT-v4-excel-only.md): chỉ nhận file
// .xlsx; lượt gửi { batch, session?, label? }, exe chạy không `--issue` / `--store-dir` / `--list-db`; kết quả nằm trong
// nhóm thư mục `excel`; nhãn của lượt = セール指定コード (client gửi, exe xong thì lấy `sale_code`). Không còn List đã lưu theo
// kỳ hay dự án theo 号 (API trả 404, dữ liệu cũ trên đĩa giữ nguyên); lượt cũ trong thư mục 号 vẫn mở lại được.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { after, before, describe, test } from 'node:test';
import { client, makeUser, projectRoot, startTestServer } from './helpers.mjs';

const FAKE_EXE = path.join(path.dirname(fileURLToPath(import.meta.url)), 'fixtures', 'fake-flyer-check.mjs');
// File List Excel .xlsx giả (CONTRACT-v3-excel.md): file zip, bắt đầu bằng 「PK\x03\x04」 (server chỉ kiểm đầu file, exe giả
// chỉ xem 「PK」).
const XLSX = Buffer.concat([Buffer.from([0x50, 0x4b, 0x03, 0x04, 0x14, 0x00]), Buffer.from('[Content_Types].xml giả')]);
const xlsxOf = (tag) => Buffer.concat([XLSX, Buffer.from(` ${tag}`)]);
const PDF = Buffer.from('%PDF-1.7\n% giả\n1 0 obj << >> endobj\n%%EOF\n');
const OLE = Buffer.concat([Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]), Buffer.alloc(64)]);
// Tên file Excel mẫu (không có 号): セール指定コード 「３６土」, 実施店パターン 6510; exe giả lấy lượt xuất từ tên
// (102213 → 202610221300, 103012 → 202610301200).
const XLSX_NAME = '３６土6510102213 1.xlsx';
const XLSX_NAME2 = '３６土6510103012 1.xlsx';
const SALE = '３６土';
const tick = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const p2 = (n) => String(n).padStart(2, '0');
// Giờ trong tiêu đề phiên: 「dd/MM HH:mm」 (giờ máy chủ).
const hm = (iso) => {
  const d = new Date(iso);
  return `${p2(d.getDate())}/${p2(d.getMonth() + 1)} ${p2(d.getHours())}:${p2(d.getMinutes())}`;
};

let srv;
let sysStore; // kho List của hệ thống kiểm tờ rơi (FLYER_CHECK_STORE): không được đụng tới
let sysBefore;
let oldStore; // kho riêng cũ của trang (<dataDir>\list-alloc\store): không còn dùng, không được tạo
let oldData; // dữ liệu cũ của List đã lưu theo kỳ / dự án theo 号 (trước v4): giữ nguyên trên đĩa
let oldDataBefore;
let A;
let B;
let userA;
let userB;
let L;
let R;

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

// Xoá thư mục chạy nền (fs.rm có callback) nên chờ một chút.
async function waitGone(p, ms = 3000) {
  const end = Date.now() + ms;
  while (fs.existsSync(p)) {
    if (Date.now() > end) throw new Error(`chưa xoá: ${p}`);
    await tick(20);
  }
}

const uploadsOf = (user, batch) => path.join(srv.dataDir, 'list-alloc', 'uploads', user.id, batch);
const sessionsOf = (user) => path.join(srv.dataDir, 'list-alloc', 'sessions', user.id);
// Thư mục kết quả: lượt mới nằm trong nhóm `excel`; lượt cũ trong thư mục 号.
const resultsDir = (group = 'excel') => path.join(srv.dataDir, 'list-alloc', 'results', group);
const argsOf = (id) => JSON.parse(fs.readFileSync(path.join(resultsDir(), id, 'args.json'), 'utf8'));

// Xoá file phiên (lịch sử) của mọi người nhưng giữ thư mục của từng người (đánh dấu đã chuyển lượt cũ vào lịch sử):
// cho test dọn kết quả theo kiểu cũ, khi không lượt nào nằm trong lịch sử.
function clearSessions() {
  const root = path.join(srv.dataDir, 'list-alloc', 'sessions');
  for (const owner of fs.existsSync(root) ? fs.readdirSync(root) : []) {
    for (const n of fs.readdirSync(path.join(root, owner))) fs.rmSync(path.join(root, owner, n), { force: true });
  }
}

// fetch có cookie phiên (cần đọc header tải về).
async function rawLogin(base, username, password) {
  const res = await fetch(`${base}/api/auth/login`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ username, password }) });
  return res.headers.get('set-cookie').split(';')[0];
}

const upload = (c, batch, name, body = XLSX) => c.put(`/api/list-alloc/uploads?batch=${encodeURIComponent(batch)}&name=${encodeURIComponent(name)}`, body);

// Gửi một lượt như màn hình: tải các file List lên một lượt tải lên mới rồi gửi. files: [tên] (nội dung khác nhau theo
// tên) hoặc [[tên, nội dung]]; mặc định một file XLSX_NAME. label: セール指定コード client đọc được (không gửi nếu không có).
// mode: 'analysis' = lượt リスト分析. Trả phản hồi của POST /runs.
let batchSeq = 0;
async function send(c, { files = [XLSX_NAME], session, label, mode } = {}) {
  const batch = `lo-${++batchSeq}-${Date.now().toString(36)}`;
  for (const f of files) {
    const [name, body] = Array.isArray(f) ? f : [f, xlsxOf(f)];
    const r = await upload(c, batch, name, body);
    assert.equal(r.status, 201, r.text);
  }
  return c.post('/api/list-alloc/runs', { batch, ...(session ? { session } : {}), ...(label !== undefined ? { label } : {}), ...(mode ? { mode } : {}) });
}

// Nội dung + thời điểm sửa của mọi file trong một thư mục (để kiểm tra không bị ghi).
function snapshotDir(dir) {
  return fs.readdirSync(dir, { recursive: true }).sort().map((rel) => {
    const p = path.join(dir, rel);
    const st = fs.statSync(p);
    return [rel, st.isFile() ? fs.readFileSync(p, 'utf8') : 'dir', st.mtimeMs];
  });
}

before(async () => {
  // Kho của hệ thống kiểm tờ rơi: có List của 1121号; trang này không được đọc / ghi.
  sysStore = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-test-sys-store-'));
  const sysDb = path.join(sysStore, 'catalog', 'list-db');
  fs.mkdirSync(sysDb, { recursive: true });
  fs.writeFileSync(path.join(sysDb, '1121.json'), JSON.stringify({ issue: '1121', sources: [{ name: '1121号YO202609201200.pdf', print_key: '202609201200' }], products: [] }));
  sysBefore = snapshotDir(sysStore);
  process.env.FLYER_CHECK_STORE = sysStore;
  process.env.FLYER_CHECK_EXE = FAKE_EXE;
  srv = await startTestServer({ auth: true });
  userA = await makeUser('la-a');
  userB = await makeUser('la-b');
  A = client(srv.base);
  B = client(srv.base);
  await A.login('la-a', userA.password);
  await B.login('la-b', userB.password);
  L = (await import('../src/list-alloc.mjs'))._internal;
  L.limits.review = false; // Claude review: chỉ bật trong test riêng, với người review giả
  R = await import('../src/list-alloc-review.mjs');
  oldStore = path.join(srv.dataDir, 'list-alloc', 'store');
  // Dữ liệu cũ (trước v4): kho List đã lưu theo kỳ của trang + nhật ký nạp, thông tin dự án theo 号.
  oldData = path.join(srv.dataDir, 'list-alloc');
  fs.mkdirSync(path.join(oldData, 'list-db', 'catalog', 'list-db'), { recursive: true });
  fs.writeFileSync(path.join(oldData, 'list-db', 'catalog', 'list-db', '1107.json'), JSON.stringify({ issue: '1107', sources: [{ name: '1107号YO202610221200.pdf', print_key: '202610221200' }], rejected: [] }));
  fs.mkdirSync(path.join(oldData, 'list-db', 'load-log'), { recursive: true });
  fs.writeFileSync(path.join(oldData, 'list-db', 'load-log', '1107.jsonl'), `${JSON.stringify({ runId: 'x', saved: ['1107号YO202610221200.pdf'] })}\n`);
  fs.mkdirSync(path.join(oldData, 'projects', userA.id), { recursive: true });
  fs.writeFileSync(path.join(oldData, 'projects', userA.id, '1107.json'), JSON.stringify({ issue: '1107', name: 'Kỳ 1107', note: 'Đã gửi khách' }));
  oldDataBefore = [snapshotDir(path.join(oldData, 'list-db')), snapshotDir(path.join(oldData, 'projects'))];
});

after(() => {
  srv.close();
  fs.rmSync(sysStore, { recursive: true, force: true });
  delete process.env.FLYER_CHECK_STORE;
  delete process.env.FLYER_CHECK_EXE;
});

describe('掲載商品リスト (list-alloc)', () => {
  test('cần đăng nhập', async () => {
    const anon = client(srv.base);
    assert.equal((await upload(anon, 'batch01', 'a.xlsx')).status, 401);
    assert.equal((await anon.post('/api/list-alloc/runs', { batch: 'batch01' })).status, 401);
    assert.equal((await anon.post('/api/list-alloc/runs/20261026-160000-000-abcd/cancel', {})).status, 401);
  });

  test('đã bỏ API theo 号: List đã lưu, dự án theo 号, chọn 号 đã lưu / kết quả gần nhất (404, dù dữ liệu cũ còn trên đĩa)', async () => {
    for (const url of ['/api/list-alloc/issues', '/api/list-alloc/latest/1121', '/api/list-alloc/list-db', '/api/list-alloc/list-db/1107', '/api/list-alloc/projects', '/api/list-alloc/projects/1107']) {
      assert.equal((await A.get(url)).status, 404, url);
    }
    assert.equal((await A.patch('/api/list-alloc/projects/1107', { name: 'x' })).status, 404);
  });

  test('chạy không đính kèm file: 400, không gọi exe, không thêm vào lịch sử (issue / listDb của client cũ không còn tác dụng)', async () => {
    const before = (await A.get('/api/list-alloc/sessions')).data.length;
    for (const body of [{}, { batch: '' }, { batch: null }, { listDb: true }, { issue: '1107', listDb: true }, { issue: '1107', batch: '', label: SALE }]) {
      const r = await A.post('/api/list-alloc/runs', body);
      assert.equal(r.status, 400, JSON.stringify(body));
      assert.equal(r.data.error, 'Hãy đính kèm file List Excel (.xlsx) rồi gửi');
    }
    assert.equal(fs.existsSync(path.join(srv.dataDir, 'list-alloc', 'results')), false);
    assert.equal((await A.get('/api/list-alloc/sessions')).data.length, before);
  });

  test('tải List: chỉ Excel .xlsx (đầu file zip 「PK\\x03\\x04」), PDF / đuôi khác / file giả mạo → 400; chặn thư mục / ".."; giới hạn dung lượng; ghi theo người + lượt', async () => {
    for (const batch of ['ab', '../batch01', 'batch 01', 'x'.repeat(65)]) {
      assert.equal((await upload(A, batch, 'a.xlsx')).status, 400, batch);
    }
    for (const name of ['a/b.xlsx', 'a\\b.xlsx', '../a.xlsx', '..\\a.xlsx', 'a..xlsx', 'CON.xlsx', 'con .xlsx', 'COM¹.xlsx', 'lpt³.xlsx', 'CONIN$.xlsx', 'nul.x.xlsx', '.xlsx', '.a.xlsx', 'a:b.xlsx', '', 'a.xlsx.exe']) {
      assert.equal((await upload(A, 'batch01', name)).status, 400, name);
    }
    // List PDF (kể cả PDF thật mang 号) và đuôi khác (Excel cũ .xls, .xlsm, .csv…): câu lỗi nói rõ chỉ nhận Excel .xlsx.
    for (const [name, body] of [['1107号YO202610221200.pdf', PDF], ['a.PDF', PDF], ['a.xls', OLE], ['a.xlsm', XLSX], ['a.csv', XLSX], ['a.docx', XLSX], ['a.zip', XLSX], ['a.txt', XLSX]]) {
      const r = await upload(A, 'batch01', name, body);
      assert.equal(r.status, 400, name);
      assert.equal(r.data.error, 'Chỉ nhận file List Excel (.xlsx)', name);
    }
    // Giả mạo: .xlsx mà nội dung là PDF / chữ / rỗng; Excel có mật khẩu / .xls cũ đổi đuôi (file OLE).
    const fakes = [
      ['gia.xlsx', PDF, /^"gia\.xlsx" không phải file Excel: đuôi \.xlsx nhưng nội dung không phải file Excel \(\.xlsx\)$/],
      ['chu.xlsx', Buffer.from('PK nhưng không phải zip'), /không phải file Excel/],
      ['rong.xlsx', Buffer.alloc(0), /không phải file Excel/],
      ['matkhau.xlsx', OLE, /không phải file Excel đọc được: file Excel có mật khẩu hoặc dạng \.xls cũ/],
    ];
    for (const [name, body, msg] of fakes) {
      const r = await upload(A, 'batch01', name, body);
      assert.equal(r.status, 400, name);
      assert.match(r.data.error, msg, name);
    }
    assert.equal(fs.existsSync(uploadsOf(userA, 'batch01')), false, 'bị từ chối: không để lại thư mục rỗng');
    // Một lượt tải lên: tối đa maxBatchFiles file và maxBatchBytes tổng (file cùng tên thì thay, không tính thêm).
    const savedLimits = { ...L.limits };
    L.limits.maxBatchFiles = 2;
    L.limits.maxBatchBytes = XLSX.length * 2 + 5;
    try {
      assert.equal((await upload(A, 'gioihan01', 'a.xlsx')).status, 201);
      assert.equal((await upload(A, 'gioihan01', 'b.xlsx')).status, 201);
      assert.equal((await upload(A, 'gioihan01', 'B.xlsx')).status, 201, 'cùng tên (không phân biệt hoa thường) = thay file');
      const third = await upload(A, 'gioihan01', 'c.xlsx');
      assert.equal(third.status, 413);
      assert.match(third.data.error, /tối đa 2 file/);
      L.limits.maxBatchFiles = 10;
      const big = await upload(A, 'gioihan01', 'c.xlsx');
      assert.equal(big.status, 413);
      assert.match(big.data.error, /Tổng dung lượng/);
      assert.equal(fs.readdirSync(uploadsOf(userA, 'gioihan01')).length, 2);
    } finally {
      Object.assign(L.limits, savedLimits);
    }
    const saved = L.limits.maxUpload;
    L.limits.maxUpload = 20;
    try {
      assert.equal((await upload(A, 'batch01', 'lon.xlsx', Buffer.concat([XLSX, Buffer.alloc(100)]))).status, 413);
      // Không có Content-Length (gửi từng khúc): vượt giới hạn thì dừng ghi, không để lại file.
      const cookie = await rawLogin(srv.base, 'la-a', userA.password);
      const body = new ReadableStream({
        start(ctrl) {
          for (let i = 0; i < 5; i++) ctrl.enqueue(new Uint8Array(XLSX));
          ctrl.close();
        },
      });
      const status = await fetch(`${srv.base}/api/list-alloc/uploads?batch=batch01&name=khuc.xlsx`, { method: 'PUT', headers: { cookie }, body, duplex: 'half' })
        .then((res) => res.status, () => 'ngắt kết nối');
      assert.ok([413, 'ngắt kết nối'].includes(status), String(status));
    } finally {
      L.limits.maxUpload = saved;
    }
    const ok = await upload(A, 'batch01', XLSX_NAME);
    assert.equal(ok.status, 201, ok.text);
    assert.deepEqual(ok.data, { name: XLSX_NAME, size: XLSX.length, batch: 'batch01' });
    const dir = uploadsOf(userA, 'batch01');
    assert.deepEqual(fs.readdirSync(dir), [XLSX_NAME], 'không còn file tạm / file bị từ chối');
    assert.deepEqual(fs.readFileSync(path.join(dir, XLSX_NAME)), XLSX);
    // ?enc=b64 (giao diện gửi base64 vì tường lửa của zrok): ghi ra file gốc; khúc cắt giữa nhóm 4 ký tự vẫn giải đúng.
    const bin = Buffer.concat([XLSX, Buffer.from([0, 255, 128, 10, 13, 61])]);
    const enc = await A.put(`/api/list-alloc/uploads?batch=batchb64&name=${encodeURIComponent('b64.XLSX')}&enc=b64`, bin.toString('base64'));
    assert.equal(enc.status, 201, enc.text);
    assert.equal(enc.data.size, bin.length);
    assert.deepEqual(fs.readFileSync(path.join(uploadsOf(userA, 'batchb64'), 'b64.XLSX')), bin);
    const text = bin.toString('base64');
    const pieces = new ReadableStream({
      start(ctrl) {
        for (let i = 0; i < text.length; i += 5) ctrl.enqueue(new TextEncoder().encode(text.slice(i, i + 5)));
        ctrl.close();
      },
    });
    const cookie = await rawLogin(srv.base, 'la-a', userA.password);
    const res = await fetch(`${srv.base}/api/list-alloc/uploads?batch=batchb64&name=khuc.xlsx&enc=b64`, { method: 'PUT', headers: { cookie }, body: pieces, duplex: 'half' });
    assert.equal(res.status, 201, await res.text());
    assert.deepEqual(fs.readFileSync(path.join(uploadsOf(userA, 'batchb64'), 'khuc.xlsx')), bin);
    assert.equal((await A.put('/api/list-alloc/uploads?batch=batchb64&name=x.xlsx&enc=b64', PDF.toString('base64'))).status, 400, 'base64 của file không phải Excel');
    fs.rmSync(uploadsOf(userA, 'batchb64'), { recursive: true, force: true });
  });

  test('chạy: kiểm tra lượt tải lên; lượt tải lên của người khác không dùng được', async () => {
    for (const batch of ['bad!', 'ab', '../batch01', 42]) {
      assert.equal((await A.post('/api/list-alloc/runs', { batch })).status, 400, String(batch));
    }
    const empty = await A.post('/api/list-alloc/runs', { batch: 'chua-co-file' });
    assert.equal(empty.status, 400);
    assert.match(empty.data.error, /Không thấy file List đã tải lên/);
    const r = await B.post('/api/list-alloc/runs', { batch: 'batch01' });
    assert.equal(r.status, 400, 'batch01 là của la-a');
    assert.equal(fs.existsSync(uploadsOf(userA, 'batch01')), true, 'lượt bị từ chối không xoá file của người khác');
    assert.equal((await A.get('/api/list-alloc/runs/khong-co')).status, 404);
    assert.equal((await A.get('/api/list-alloc/runs/20261026-160000-000-abcd/xlsx')).status, 404);
  });

  test('gọi exe trực tiếp chỉ với file Excel đính kèm (không --issue / --store-dir / --list-db, không FLYER_CHECK_STORE), cwd = thư mục flyer-check; kết quả trong nhóm excel; nhãn = セール指定コード; trả kết quả và Excel', async () => {
    // issue / listDb của client cũ bị bỏ qua.
    const r = await A.post('/api/list-alloc/runs', { batch: 'batch01', label: SALE, issue: '1121', listDb: true });
    assert.equal(r.status, 202, r.text);
    assert.ok(['queued', 'running'].includes(r.data.status));
    assert.deepEqual(r.data.files, [XLSX_NAME]);
    assert.deepEqual([r.data.label, r.data.issue, 'listDb' in r.data], [SALE, '', false], 'lúc chờ: nhãn của client, chưa có 号 nội bộ');
    const run = await waitRun(A, r.data.id);
    assert.equal(run.status, 'done', run.error);
    // Exe xong: nhãn = sale_code, 号 nội bộ = result.issue.
    assert.deepEqual([run.label, run.issue], [SALE, '1107']);
    // Kết quả schema 2 (差分リスト) đi nguyên qua server.
    assert.equal(run.result.schema, 2);
    assert.equal(run.result.sale_code, SALE);
    assert.equal(run.result.title, `【${SALE} 差分リスト（実施店パターン6510）】`);
    assert.deepEqual(run.result.sections.map((s) => s.label), ['1日目', '通し']);
    assert.deepEqual([run.result.deleted.length, run.result.branch_only.length], [1, 1]);
    assert.deepEqual(run.vanished, []);
    assert.deepEqual(run.result.inputs, { used: [XLSX_NAME], skipped: [], page_warnings: [] });
    assert.deepEqual(run.result.lists, { sources: 1, first: '202610221300', latest: '202610221300', files: [XLSX_NAME] });
    assert.equal('stale' in run, false, 'kết quả chỉ của file đính kèm: không còn 「kết quả cũ」');

    const outDir = path.join(resultsDir(), run.id);
    const { args, cwd, envStore } = argsOf(run.id);
    const file = path.join(uploadsOf(userA, 'batch01'), XLSX_NAME);
    assert.deepEqual(args, ['--output-dir', outDir, 'list-alloc', '--list-file', file, '--json']);
    const meta = JSON.parse(fs.readFileSync(path.join(outDir, 'run.json'), 'utf8'));
    assert.deepEqual([meta.group, meta.issue, meta.label, 'listDb' in meta], ['excel', '1107', SALE, false]);
    assert.equal(fs.existsSync(resultsDir('1121')), false, 'không tạo thư mục 号');
    assert.equal(path.resolve(cwd).toLowerCase(), path.resolve(projectRoot).toLowerCase());
    assert.equal(process.env.FLYER_CHECK_STORE, sysStore);
    assert.equal(envStore, null, 'exe không nhận FLYER_CHECK_STORE của hệ thống kiểm tờ rơi');
    assert.ok(fs.existsSync(path.join(outDir, 'run.json')));
    // Chạy xong: xoá file tải lên; lượt chỉ giữ run.json + result.json + Excel.
    await waitGone(uploadsOf(userA, 'batch01'));

    const cookie = await rawLogin(srv.base, 'la-a', userA.password);
    const x = await fetch(`${srv.base}/api/list-alloc/runs/${run.id}/xlsx`, { headers: { cookie } });
    assert.equal(x.status, 200);
    assert.equal(x.headers.get('content-type'), 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
    assert.equal(x.headers.get('content-disposition'), `attachment; filename*=UTF-8''${encodeURIComponent(`${SALE}_差分リスト_202610221300.xlsx`)}`);
    assert.equal(await x.text(), 'PK fake xlsx');

    // Chỉ chủ lượt xem được kết quả / Excel (như phiên): người khác nhận 404 như lượt không có.
    assert.equal('mine' in run, false);
    assert.equal((await B.get(`/api/list-alloc/runs/${run.id}`)).status, 404);
    const cookieB = await rawLogin(srv.base, 'la-b', userB.password);
    assert.equal((await fetch(`${srv.base}/api/list-alloc/runs/${run.id}/xlsx`, { headers: { cookie: cookieB } })).status, 404);
  });

  test('nhãn của lượt: label của client (sai → bỏ, không lỗi), exe xong thì = sale_code; exe không ghi sale_code thì giữ nhãn client; 号 nội bộ có thể rỗng', async () => {
    for (const label of ['a/b', 'a\\b', 'x'.repeat(21), 'a\u0007', '\u0085x', 42, null, '   ']) {
      const r = await send(A, { label });
      assert.equal(r.status, 202, r.text);
      assert.equal(r.data.label, '', JSON.stringify(label));
      const done = await waitRun(A, r.data.id);
      assert.equal(done.label, SALE, 'exe xong: nhãn = sale_code');
    }
    // Cắt khoảng trắng hai đầu; đúng 20 ký tự vẫn nhận.
    const twenty = 'あ'.repeat(20);
    for (const [label, want] of [['  ３７土 ', '３７土'], [twenty, twenty]]) {
      const r = await send(A, { label, files: [['３６土6510102213 1@4444.xlsx', XLSX]] });
      assert.equal(r.data.label, want);
      const done = await waitRun(A, r.data.id);
      // Exe cũ chưa ghi sale_code (@4444): giữ nhãn của client, 号 nội bộ vẫn có, file Excel đặt tên theo 号.
      assert.deepEqual([done.status, done.label, done.issue, done.result.xlsx], ['done', want, '1107', '1107号_差分リスト_202610221300.xlsx']);
    }
    // Không có ngày 日替 nào (@0000): 号 nội bộ rỗng, mọi dòng 通し.
    const noDay = await waitRun(A, (await send(A, { files: ['３６土6510102213 1@0000.xlsx'] })).data.id);
    assert.deepEqual([noDay.status, noDay.issue, noDay.label], ['done', '', SALE]);
    assert.deepEqual(noDay.result.sections.map((s) => s.label), ['通し']);
    assert.equal(JSON.parse(fs.readFileSync(path.join(resultsDir(), noDay.id, 'run.json'), 'utf8')).issue, '');
  });

  test('nhiều file Excel: exe nhận đủ các file theo thứ tự tên; kết quả (inputs) đi nguyên qua server; gửi lại cùng file ra cùng kết quả', async () => {
    const copy = '３６土6510102213 1_ban-sao.xlsx';
    const files = [[XLSX_NAME, xlsxOf('a')], [XLSX_NAME2, xlsxOf('b')], [copy, xlsxOf('a')]]; // bản sao cùng nội dung file đầu
    const names = files.map(([n]) => n).sort();
    const r1 = await send(A, { files, label: SALE });
    assert.equal(r1.status, 202, r1.text);
    assert.deepEqual(r1.data.files, names);
    const d1 = await waitRun(A, r1.data.id);
    assert.equal(d1.status, 'done', d1.error);
    const listed = argsOf(d1.id).args.flatMap((a, i, all) => (a === '--list-file' ? [all[i + 1]] : []));
    assert.deepEqual(listed.map((f) => path.basename(f)), names, 'mọi file đính kèm đều chuyển cho exe, exe tự bỏ');
    assert.ok(listed.every((f) => path.isAbsolute(f) && f.endsWith('.xlsx')), 'đường dẫn đầy đủ của file đã tải lên');
    assert.deepEqual(d1.result.inputs.used, [XLSX_NAME, XLSX_NAME2]);
    assert.deepEqual(d1.result.inputs.skipped.map((x) => [x.name, x.code, x.params]), [[copy, 'duplicate_in_batch', { same: XLSX_NAME }]]);
    assert.deepEqual(d1.result.lists, { sources: 2, first: '202610221300', latest: '202610301200', files: [XLSX_NAME, XLSX_NAME2] });
    // Dòng của số Excel đi nguyên qua server (cột リスト 「<file>.xlsx・<n>行」).
    const excelRow = d1.result.sections[0].rows.find((x) => x.no === '0305-07');
    assert.deepEqual([excelRow.list, excelRow.key, excelRow.change, excelRow.price], [`${XLSX_NAME}・121行`, `0305-07｜${XLSX_NAME}・121行`, '枝番 07：チラシ商品名', '1,480円（差替 1,280円）']);
    await waitGone(path.dirname(listed[0])); // chạy xong: xoá file tải lên
    // Gửi lại cùng các file: tính lại từ đầu (exe chạy lần nữa), cùng kết quả.
    const d2 = await waitRun(A, (await send(A, { files })).data.id);
    assert.notEqual(d2.id, d1.id);
    assert.ok(fs.existsSync(path.join(resultsDir(), d2.id, 'args.json')));
    assert.deepEqual(d2.result, d1.result);
    // Lượt sau chỉ một file: chỉ tính trên file đó, không cộng file của lượt trước.
    const d3 = await waitRun(A, (await send(A, { files: [[XLSX_NAME2, xlsxOf('b')]] })).data.id);
    assert.deepEqual(d3.result.inputs.used, [XLSX_NAME2]);
    assert.deepEqual(d3.result.lists, { sources: 1, first: '202610301200', latest: '202610301200', files: [XLSX_NAME2] });
    assert.equal(d3.result.xlsx, `${SALE}_差分リスト_202610301200.xlsx`);
  });

  test('xếp chung hàng khoá flyer-check.exe với job chat: báo vị trí chờ, chạy lần lượt', async () => {
    const { exeLock } = await import('../src/runner.mjs');
    const release = await exeLock.acquire('chat-tool-use-1'); // job chat đang chạy exe
    const r1 = await send(A, { label: SALE });
    const r2 = await send(B);
    await tick(50);
    const s1 = (await A.get(`/api/list-alloc/runs/${r1.data.id}`)).data;
    const s2 = (await B.get(`/api/list-alloc/runs/${r2.data.id}`)).data;
    assert.deepEqual([s1.status, s1.position], ['queued', 1]);
    assert.deepEqual([s2.status, s2.position], ['queued', 2]);
    assert.equal(exeLock.holderKey(), 'chat-tool-use-1');
    // Mỗi tài khoản một lượt chờ / chạy: lượt thứ hai và tải file lên đều bị từ chối (câu lỗi nêu nhãn của lượt đang chờ).
    const again = await A.post('/api/list-alloc/runs', { batch: 'lo-dang-ban' });
    assert.equal(again.status, 409);
    assert.match(again.data.error, /lượt ３６土 đang chờ/);
    assert.equal((await upload(A, 'batch02', 'x.xlsx')).status, 409);
    assert.equal(fs.existsSync(uploadsOf(userA, 'batch02')), false);
    assert.match((await B.post('/api/list-alloc/runs', { batch: 'lo-dang-ban' })).data.error, /^Bạn đang có một lượt đang chờ/, 'lượt không có nhãn');
    release();
    const d1 = await waitRun(A, r1.data.id);
    const d2 = await waitRun(B, r2.data.id);
    assert.equal(d1.status, 'done');
    assert.equal(d2.status, 'done');
    assert.ok(d1.finishedAt <= d2.startedAt, 'không chạy chồng nhau');
    assert.equal(exeLock.holderKey(), null);
    // Job chat đến sau phải chờ lượt list-alloc đang giữ khoá.
    const r3 = await send(A);
    const rel = await exeLock.acquire('chat-tool-use-2');
    const d3 = (await A.get(`/api/list-alloc/runs/${r3.data.id}`)).data;
    assert.equal(d3.status, 'done', 'chat chỉ lấy được khoá sau khi list-alloc xong');
    rel();
  });

  test('huỷ lượt đang chờ: chỉ người chạy, chỉ khi chưa chạy; lượt sau lên hàng, file tải lên bị xoá', async () => {
    const { exeLock } = await import('../src/runner.mjs');
    const release = await exeLock.acquire('chat-tool-use-3');
    assert.equal((await upload(A, 'batch03', XLSX_NAME)).status, 201);
    const r1 = await A.post('/api/list-alloc/runs', { batch: 'batch03', label: SALE });
    const r2 = await send(B);
    await tick(50);
    assert.equal((await B.get(`/api/list-alloc/runs/${r2.data.id}`)).data.position, 2);
    assert.equal((await B.post(`/api/list-alloc/runs/${r1.data.id}/cancel`, {})).status, 403);
    assert.equal((await A.post('/api/list-alloc/runs/20261026-160000-000-abcd/cancel', {})).status, 404);
    const c = await A.post(`/api/list-alloc/runs/${r1.data.id}/cancel`, {});
    assert.equal(c.status, 200, c.text);
    assert.equal(c.data.status, 'cancelled');
    await tick(50);
    assert.equal((await B.get(`/api/list-alloc/runs/${r2.data.id}`)).data.position, 1, 'lượt sau lên hàng');
    await waitGone(uploadsOf(userA, 'batch03'));
    // Đã huỷ thì chạy lượt khác được ngay.
    const r3 = await send(A);
    assert.equal(r3.status, 202, r3.text);
    release();
    assert.equal((await waitRun(B, r2.data.id)).status, 'done');
    assert.equal((await waitRun(A, r3.data.id)).status, 'done');
    const c1 = await waitRun(A, r1.data.id);
    assert.deepEqual([c1.status, c1.error, c1.label, c1.issue], ['cancelled', null, SALE, '']);
    assert.equal(fs.existsSync(path.join(resultsDir(), r1.data.id, 'args.json')), false, 'exe không chạy');
    assert.equal((await A.post(`/api/list-alloc/runs/${r3.data.id}/cancel`, {})).status, 409, 'đã xong thì không huỷ');
    assert.equal(exeLock.holderKey(), null);
  });

  test('exe lỗi / không có kết quả / nhiều セール指定コード / không chạy được: báo lỗi rõ và nhả khoá', async () => {
    const { exeLock } = await import('../src/runner.mjs');
    const e1 = await waitRun(A, (await send(A, { files: ['a@9999.xlsx'] })).data.id);
    assert.equal(e1.status, 'error');
    assert.equal(e1.error, 'Không có file List Excel nào dùng được');
    const e2 = await waitRun(A, (await send(A, { files: ['a@8888.xlsx'] })).data.id);
    assert.match(e2.error, /lỗi giả: hỏng file List/);
    const e3 = await waitRun(A, (await send(A, { files: ['a@7777.xlsx'] })).data.id);
    assert.match(e3.error, /không trả về kết quả hợp lệ/);
    // Các file thuộc nhiều セール指定コード: exe báo lỗi cả lượt; nhãn giữ của client, không có 号 nội bộ.
    const multi = await waitRun(A, (await send(A, { files: [XLSX_NAME, '３７土6510103012 1.xlsx'], label: SALE })).data.id);
    assert.deepEqual([multi.status, multi.error, multi.label, multi.issue, multi.result], ['error', 'Các file Excel thuộc nhiều セール指定コード (３６土、３７土): mỗi lượt chỉ tính một mã', SALE, '', null]);
    // Lỗi hiện cho người dùng không lộ đường dẫn tuyệt đối của máy chủ (file đính kèm nằm trong thư mục dữ liệu).
    const e5 = await waitRun(A, (await send(A, { files: ['a@6666.xlsx'] })).data.id);
    assert.match(e5.error, /^Không đọc được <data>[\\/]list-alloc[\\/]uploads[\\/][^\\/]+[\\/][^\\/]+[\\/]a@6666\.xlsx$/);
    assert.ok(!e5.error.toLowerCase().includes(srv.dataDir.toLowerCase()));
    assert.equal(L.shortPaths(`x ${srv.dataDir.toUpperCase().replaceAll('\\', '/')}/a.json`), 'x <data>/a.json');
    assert.equal(L.shortPaths(`y ${path.join(projectRoot, 'rust', 'a.rs')}`), `y ${path.join('<flyer-check>', 'rust', 'a.rs')}`);
    process.env.FLYER_CHECK_EXE = path.join(srv.dataDir, 'khong-co', 'flyer-check.exe');
    try {
      const e4 = await waitRun(A, (await send(A)).data.id);
      assert.match(e4.error, /Không chạy được flyer-check\.exe/);
    } finally {
      process.env.FLYER_CHECK_EXE = FAKE_EXE;
    }
    assert.equal(exeLock.holderKey(), null);
    assert.equal((await A.get(`/api/list-alloc/runs/${e1.id}/xlsx`)).status, 404);
  });

  test('đọc lại lượt từ đĩa (server khởi động lại / đã bỏ khỏi bộ nhớ)', async () => {
    const done = await waitRun(A, (await send(A, { label: SALE })).data.id);
    L.runs.delete(done.id);
    const again = (await A.get(`/api/list-alloc/runs/${done.id}`)).data;
    assert.deepEqual([again.status, again.label, again.issue], ['done', SALE, '1107']);
    assert.deepEqual(again.result, done.result);
    // Lượt đang chạy lúc server tắt: báo lỗi, không treo ở "đang chạy".
    const id = '20261026-235959-999-0a0b';
    const dir = path.join(resultsDir(), id);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'run.json'), JSON.stringify({ id, group: 'excel', issue: '', status: 'running' }));
    assert.equal((await A.get(`/api/list-alloc/runs/${id}`)).status, 404, 'run.json không có chủ: không ai xem được');
    const ownedId = '20261026-235959-998-0a0b';
    const ownedDir = path.join(resultsDir(), ownedId);
    fs.mkdirSync(ownedDir, { recursive: true });
    fs.writeFileSync(path.join(ownedDir, 'run.json'), JSON.stringify({ id: ownedId, group: 'excel', issue: '', label: SALE, owner: userA.id, status: 'running' }));
    const stale = (await A.get(`/api/list-alloc/runs/${ownedId}`)).data;
    assert.deepEqual([stale.status, stale.label, stale.issue], ['error', SALE, '']);
    assert.match(stale.error, /khởi động lại/);
  });

  test('lượt cũ (thư mục 号, trước v4: List PDF / List đã lưu) vẫn đọc được: kết quả, Excel, lịch sử lượt chạy, phiên cũ; mã "biến mất" của kết quả schema 1; v2 không đọc stderr', async () => {
    const createdAt = '2026-10-30T01:00:00.000Z';
    const legacy = (issue, id, meta, result, extra = {}) => {
      const dir = path.join(resultsDir(issue), id);
      fs.mkdirSync(dir, { recursive: true });
      fs.writeFileSync(path.join(dir, 'run.json'), JSON.stringify({ id, issue, owner: userA.id, status: 'done', files: [`${issue}号YO202610221200.pdf`], createdAt, finishedAt: createdAt, ...meta }));
      if (result) fs.writeFileSync(path.join(dir, 'result.json'), JSON.stringify(result));
      for (const [n, body] of Object.entries(extra)) fs.writeFileSync(path.join(dir, n), body);
    };
    // v2 cũ: List PDF, bật List đã lưu (list_db), tên theo 号, chưa có sale_code.
    const row = { no: '0305-07', key: '0305-07｜1107号YO202610221200.pdf・8ページ', kind: '変更', dpt: '511', cls: '調味料', dept: '加工食品部', name: '味の素 ほんだし(450g)', price: '1,480円', change: '枝番 06→07：チラシ商品名変更', list: '1107号YO202610221200.pdf・8ページ', prev_list: '', section: '1日目' };
    const v2 = {
      schema: 2, format: 'diff', issue: '1107', period: '11/07(土)～11/10(火)', generated_at: '2026/11/01 10:00', title: '【1107号 差分リスト（実施店パターン6510）】', sheet: '出力_1107号',
      store_patterns: ['6510'], lists: { sources: 1, first: 'YO202610221200', latest: 'YO202610221200', files: ['1107号YO202610221200.pdf'] },
      inputs: { used: ['1107号YO202610221200.pdf'], skipped: [], page_warnings: [] }, list_db: { enabled: true, from_db: [], saved: ['1107号YO202610221200.pdf'], error: null },
      counts: { 追加: 0, 変更: 1, 削除: 0, 枝番のみ: 0 }, sections: [{ label: '1日目', rows: [row] }], deleted: [], branch_only: [], unread_grid: [], xlsx: '1107号_差分リスト_YO202610221200.xlsx',
    };
    const id1 = '20261030-100000-000-0e01';
    legacy('1107', id1, { listDb: true, stderrTail: 'Lưu ý: 1 mã từng thuộc một bản nhưng số mới nhất không còn cửa hàng nào của 3 bản nên không hiện ở đâu: 6510/0099-01' }, v2, { [v2.xlsx]: 'PK cũ' });
    // v1 (3 bản): mã 「biến mất」 lấy từ `vanished` của result.json, không có thì từ dòng Lưu ý của stderr (run.json).
    const v1row = { no: '0012-00', kind: '追加', name: 'まぐろたたき', price: '398円', change: '', list: '1121号YO202610221400.pdf・12ページ' };
    const v1 = {
      schema: 1, issue: '1121', period: '11/21(土)～11/24(火)', generated_at: '2026/10/26 10:00', lists: { sources: 1, latest: 'YO202610221400', files: ['1121号YO202610221400.pdf'] },
      inputs: { used: ['1121号YO202610221400.pdf'], skipped: [], page_warnings: [] }, unread_grid: [], xlsx: '1121号_掲載商品リスト_YO202610221400.xlsx',
      patterns: ['日常版', '郊外小型版', '毎日来店型版'].map((key) => ({ key, title: `【${key}】`, sheet: `出力_${key}`, counts: { 追加: 1, 変更: 0, 削除: 0 }, sections: [{ label: '1日目', rows: [v1row] }], deleted: [] })),
    };
    const id2 = '20261030-100000-000-0e02';
    legacy('1121', id2, { stderrTail: 'Lưu ý: 2 mã từng thuộc một bản nhưng số mới nhất không còn cửa hàng nào của 3 bản (không X, lưới chưa xám hết) nên không hiện ở đâu và không vào 削除: 6530/0037-01, 6530/0128-02' }, v1);
    const id3 = '20261030-100000-000-0e03';
    legacy('1123', id3, {}, { ...v1, issue: '1123', vanished: [{ no: '0037-01', name: 'みかん' }] });
    try {
      const r1 = (await A.get(`/api/list-alloc/runs/${id1}`)).data;
      assert.deepEqual([r1.status, r1.issue, r1.label, 'listDb' in r1], ['done', '1107', '', false], 'lượt cũ: 号 = thư mục, không nhãn');
      assert.deepEqual(r1.result, v2);
      assert.deepEqual(r1.vanished, [], 'v2: không đọc dòng Lưu ý của stderr');
      const cookie = await rawLogin(srv.base, 'la-a', userA.password);
      const x = await fetch(`${srv.base}/api/list-alloc/runs/${id1}/xlsx`, { headers: { cookie } });
      assert.equal(x.status, 200);
      assert.equal(await x.text(), 'PK cũ');
      assert.equal((await B.get(`/api/list-alloc/runs/${id1}`)).status, 404, 'chỉ chủ lượt');
      const r2 = (await A.get(`/api/list-alloc/runs/${id2}`)).data;
      assert.deepEqual([r2.status, r2.result.patterns.length, r2.vanished], ['done', 3, ['6530/0037-01', '6530/0128-02']]);
      assert.deepEqual((await A.get(`/api/list-alloc/runs/${id3}`)).data.vanished, ['0037-01 みかん']);
      // Lịch sử lượt chạy gồm cả lượt cũ (với 号) lẫn lượt mới.
      const all = (await A.get('/api/list-alloc/runs?limit=100')).data;
      assert.deepEqual([id1, id2, id3].map((id) => all.find((x) => x.id === id)?.issue), ['1107', '1121', '1123']);
      assert.ok(all.some((x) => x.label === SALE), 'có cả lượt mới');
      // Phiên cũ (dòng chưa có group / label, có listDb): mở phiên vẫn tìm thấy lượt trong thư mục 号; dòng mất kết quả →
      // gone giữ 号. Thanh bên: 号 của lượt cũ.
      const sid = '0e0e0e0e-0000-4000-8000-00000000e001';
      const gone = '20261029-090000-000-0e09';
      fs.writeFileSync(path.join(sessionsOf(userA), `${sid}.json`), JSON.stringify({
        id: sid, title: '1107号 · 1 file · 30/10 10:00', createdAt, updatedAt: createdAt,
        runs: [{ id: id1, issue: '1107', files: ['1107号YO202610221200.pdf'], listDb: true, createdAt }, { id: gone, issue: '1107', files: ['x.pdf'], listDb: true, createdAt }],
      }));
      const sv = (await A.get(`/api/list-alloc/sessions/${sid}`)).data;
      assert.deepEqual(sv.runs.map((x) => [x.id, x.status, x.issue, x.label]), [[id1, 'done', '1107', ''], [gone, 'gone', '1107', '']]);
      assert.deepEqual(sv.runs[1].files, ['x.pdf']);
      assert.deepEqual([sv.issues, sv.labels], [['1107'], []]);
      // Dọn nhóm excel không đụng thư mục 号 cũ.
      L.pruneResults('excel');
      for (const [issue, id] of [['1107', id1], ['1121', id2], ['1123', id3]]) assert.ok(fs.existsSync(path.join(resultsDir(issue), id)), issue);
      fs.rmSync(path.join(sessionsOf(userA), `${sid}.json`), { force: true });

      // Lượt mới v2 mà stderr có dòng 「Lưu ý … không hiện ở đâu」: không đọc (mọi mã đều có một dòng), kể cả khi đọc lại từ đĩa.
      const v5 = await waitRun(A, (await send(A, { files: ['３６土6510102213 1@5557.xlsx'] })).data.id);
      assert.equal(v5.status, 'done', v5.error);
      assert.deepEqual(v5.vanished, []);
      L.runs.delete(v5.id);
      assert.deepEqual((await A.get(`/api/list-alloc/runs/${v5.id}`)).data.vanished, []);
    } finally {
      for (const [issue, id] of [['1107', id1], ['1121', id2], ['1123', id3]]) {
        fs.rmSync(path.join(resultsDir(issue), id), { recursive: true, force: true });
        L.runs.delete(id);
      }
    }
  });

  test('dọn: nhóm excel giữ vài thư mục kết quả mới nhất (cộng lượt còn trong lịch sử); file tải lên bị bỏ quá hạn thì xoá', async () => {
    const resDir = resultsDir();
    clearSessions(); // lượt nằm trong lịch sử thì được giữ (test riêng ở phần lịch sử)
    const saved = L.limits.keepResults;
    L.limits.keepResults = 2;
    try {
      const last = await waitRun(A, (await send(A)).data.id);
      assert.equal(last.status, 'done');
      const left = fs.readdirSync(resDir);
      assert.equal(left.length, 2, left.join(', '));
      assert.ok(left.includes(last.id));
      // Nhiều lượt lỗi mới hơn: lượt xong còn trong lịch sử (phiên của lượt gửi) vẫn được giữ.
      const fakes = ['29991231-235959-999-0a0c', '29991231-235959-999-0a0d'];
      for (const id of fakes) {
        fs.mkdirSync(path.join(resDir, id));
        fs.writeFileSync(path.join(resDir, id, 'run.json'), JSON.stringify({ id, group: 'excel', issue: '', status: 'error', error: 'x' }));
      }
      L.pruneResults('excel');
      assert.ok(fs.existsSync(path.join(resDir, last.id)));
      assert.equal(fs.readdirSync(resDir).length, 3);
      // Lượt xong không còn trong lịch sử nào: dọn như mọi lượt.
      clearSessions();
      L.pruneResults('excel');
      assert.deepEqual(fs.readdirSync(resDir).sort(), fakes);
      for (const id of fakes) fs.rmSync(path.join(resDir, id), { recursive: true, force: true });
    } finally {
      L.limits.keepResults = saved;
    }

    // File tải lên: lượt tải lên cũ hơn hạn bị xoá, lượt mới giữ nguyên.
    const oldDir = uploadsOf(userA, 'cu-qua-han');
    const newDir = uploadsOf(userA, 'con-moi-01');
    for (const d of [oldDir, newDir]) {
      fs.mkdirSync(d, { recursive: true });
      fs.writeFileSync(path.join(d, 'a.xlsx'), XLSX);
    }
    const old = new Date(Date.now() - L.limits.uploadTtlMs - 60000);
    fs.utimesSync(path.join(oldDir, 'a.xlsx'), old, old);
    fs.utimesSync(oldDir, old, old);
    L.sweepUploads();
    assert.equal(fs.existsSync(oldDir), false);
    assert.equal(fs.existsSync(newDir), true);
  });

  test('lịch sử lượt chạy (trang dạng chat): chỉ lượt của mình, mới nhất ở cuối, không kèm kết quả, có giới hạn', async () => {
    assert.equal((await client(srv.base).get('/api/list-alloc/runs')).status, 401);
    const { exeLock } = await import('../src/runner.mjs');
    const mineA = await waitRun(A, (await send(A, { label: SALE })).data.id);
    const mineB = await waitRun(B, (await send(B)).data.id);
    // Lượt ghi là đang chạy nhưng không còn trong bộ nhớ (server khởi động lại): hiện là lỗi.
    const lostId = '20261027-000000-001-0f0f';
    const lostDir = path.join(resultsDir(), lostId);
    fs.mkdirSync(lostDir, { recursive: true });
    fs.writeFileSync(path.join(lostDir, 'run.json'), JSON.stringify({ id: lostId, group: 'excel', issue: '', owner: userA.id, status: 'running', files: ['a.xlsx'], createdAt: '2026-10-27T00:00:00.001Z' }));
    // Lượt đang chờ của mình cũng có (mở lại trang vẫn theo dõi được), đứng cuối vì mới nhất.
    const release = await exeLock.acquire('chat-tool-use-4');
    const waiting = (await send(A)).data;
    try {
      const r = await A.get('/api/list-alloc/runs');
      assert.equal(r.status, 200, r.text);
      const ids = r.data.map((x) => x.id);
      assert.deepEqual(ids, [...ids].sort(), 'cũ → mới');
      assert.equal(ids.at(-1), waiting.id);
      assert.equal(r.data.at(-1).status, 'queued');
      assert.ok(ids.includes(mineA.id));
      assert.ok(!ids.includes(mineB.id), 'không có lượt của người khác');
      assert.ok(!ids.includes('20261026-235959-999-0a0b'), 'run.json không có chủ: không hiện');
      const lost = r.data.find((x) => x.id === lostId);
      assert.equal(lost.status, 'error');
      assert.match(lost.error, /khởi động lại/);
      const one = r.data.find((x) => x.id === mineA.id);
      assert.deepEqual(Object.keys(one).sort(), ['createdAt', 'error', 'files', 'finishedAt', 'id', 'issue', 'label', 'mode', 'position', 'review', 'startedAt', 'status', 'stores']);
      assert.deepEqual([one.label, one.issue, one.status, one.createdAt, one.finishedAt], [SALE, '1107', 'done', mineA.createdAt, mineA.finishedAt]);
      // Kết quả tải riêng từng lượt.
      const full = await A.get(`/api/list-alloc/runs/${mineA.id}`);
      assert.equal(full.data.result.sale_code, SALE);
      assert.equal('stale' in full.data, false);

      const rb = await B.get('/api/list-alloc/runs');
      assert.ok(rb.data.some((x) => x.id === mineB.id));
      assert.ok(rb.data.every((x) => !ids.includes(x.id)));

      // Giới hạn: lấy các lượt mới nhất; số không hợp lệ thì dùng mặc định; không vượt mức tối đa.
      const two = await A.get('/api/list-alloc/runs?limit=2');
      assert.deepEqual(two.data.map((x) => x.id), ids.slice(-2));
      assert.equal((await A.get('/api/list-alloc/runs?limit=abc')).data.length, Math.min(ids.length, L.limits.historyRuns));
      const saved = { ...L.limits };
      L.limits.historyRuns = 1;
      L.limits.historyMax = 3;
      try {
        assert.deepEqual((await A.get('/api/list-alloc/runs')).data.map((x) => x.id), ids.slice(-1));
        assert.equal((await A.get('/api/list-alloc/runs?limit=999')).data.length, 3);
      } finally {
        Object.assign(L.limits, saved);
      }
    } finally {
      release();
    }
    assert.equal((await waitRun(A, waiting.id)).status, 'done');
  });

  test('lịch sử dạng chat (phiên): tiêu đề theo tên file Excel tải lên, đổi theo file lượt sau (khi chưa đổi tên); cần đăng nhập, mã hợp lệ, chỉ chủ phiên thấy / sửa / xoá', async () => {
    const anon = client(srv.base);
    const someId = '0f0e0d0c-0b0a-4908-8706-050403020100';
    assert.equal((await anon.get('/api/list-alloc/sessions')).status, 401);
    assert.equal((await anon.get(`/api/list-alloc/sessions/${someId}`)).status, 401);
    assert.equal((await anon.patch(`/api/list-alloc/sessions/${someId}`, { title: 'x' })).status, 401);
    assert.equal((await anon.del(`/api/list-alloc/sessions/${someId}`)).status, 401);

    // Lượt đầu của 「Lượt mới」 (không gửi session): tạo phiên mới, tiêu đề = tên các file Excel đính kèm (bỏ .xlsx);
    // thanh bên có nhãn, không có 号 nội bộ của lượt mới.
    const r1 = await send(A, { files: [XLSX_NAME, XLSX_NAME2], label: SALE });
    assert.equal(r1.status, 202, r1.text);
    const sid = r1.data.session.id;
    assert.match(sid, /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/);
    assert.equal(r1.data.session.title, '３６土6510102213 1 · ３６土6510103012 1');
    assert.deepEqual([r1.data.session.runs, r1.data.session.labels, r1.data.session.issues], [1, [SALE], []]);
    await waitRun(A, r1.data.id);
    assert.deepEqual((await A.get(`/api/list-alloc/sessions/${sid}`)).data.issues, [], '号 nội bộ của lượt mới không hiện ở thanh bên');
    // Không có nhãn: tiêu đề vẫn là tên file; exe xong thì nhãn = sale_code, ghi vào dòng của phiên, tiêu đề không đổi.
    const other = (await send(A)).data;
    assert.deepEqual([other.label, other.session.title, other.session.labels], ['', '３６土6510102213 1', []]);
    await waitRun(A, other.id);
    const otherS = (await A.get(`/api/list-alloc/sessions/${other.session.id}`)).data;
    assert.deepEqual([otherS.title, otherS.labels, otherS.runs[0].label, otherS.runs[0].issue], ['３６土6510102213 1', [SALE], SALE, '1107']);
    const otherFile = JSON.parse(fs.readFileSync(path.join(sessionsOf(userA), `${other.session.id}.json`), 'utf8'));
    assert.deepEqual(otherFile.runs.map((e) => [e.group, e.issue, e.label]), [['excel', '1107', SALE]]);
    // Lượt sau trong phiên đang mở: cùng phiên, phiên lên đầu danh sách; tiêu đề tự đặt đổi theo file của lượt mới.
    const r2 = await send(A, { session: sid, files: [XLSX_NAME2], label: SALE });
    assert.equal(r2.status, 202, r2.text);
    assert.equal(r2.data.session.id, sid);
    assert.deepEqual([r2.data.session.runs, r2.data.session.labels, r2.data.session.title], [2, [SALE], '３６土6510103012 1']);
    await waitRun(A, r2.data.id);
    const list = (await A.get('/api/list-alloc/sessions')).data;
    assert.equal(list[0].id, sid, 'phiên vừa thêm lượt đứng đầu');
    assert.ok(list.some((x) => x.id === other.session.id));
    assert.deepEqual(Object.keys(list[0]).sort(), ['createdAt', 'id', 'issues', 'labels', 'mode', 'runs', 'title', 'updatedAt']);
    assert.ok(list.every((x, i) => i === 0 || x.updatedAt <= list[i - 1].updatedAt), 'mới cập nhật trước');
    // Mở phiên: các lượt theo thứ tự gửi (thông tin chung, không kèm kết quả), file của lượt.
    const one = await A.get(`/api/list-alloc/sessions/${sid}`);
    assert.equal(one.status, 200, one.text);
    assert.deepEqual(one.data.runs.map((x) => [x.id, x.label, x.status]), [[r1.data.id, SALE, 'done'], [r2.data.id, SALE, 'done']]);
    assert.deepEqual(one.data.runs[0].files, [XLSX_NAME, XLSX_NAME2]);
    assert.equal(one.data.runs[0].result, undefined);

    // Chỉ chủ phiên: người khác không thấy, không mở / đổi tên / xoá / gửi vào được (404, như không có).
    assert.ok(!(await B.get('/api/list-alloc/sessions')).data.some((x) => x.id === sid));
    assert.equal((await B.get(`/api/list-alloc/sessions/${sid}`)).status, 404);
    assert.equal((await B.patch(`/api/list-alloc/sessions/${sid}`, { title: 'của B' })).status, 404);
    assert.equal((await B.del(`/api/list-alloc/sessions/${sid}`)).status, 404);
    const bRuns = (await B.get('/api/list-alloc/runs?limit=100')).data.length;
    const bIn = await send(B, { session: sid });
    assert.equal(bIn.status, 404);
    assert.equal((await B.get('/api/list-alloc/runs?limit=100')).data.length, bRuns, 'không chạy lượt nào');
    assert.equal(fs.existsSync(path.join(sessionsOf(userA), `${sid}.json`)), true);

    // Kiểm tra dữ liệu vào: mã sai dạng → 400; mã đúng dạng nhưng không có → 404; tên trống / không phải chuỗi → 400.
    for (const bad of ['abc', '..%2F..%2Fx', 'ABCDEF00-0000-4000-8000-000000000000']) {
      assert.equal((await A.get(`/api/list-alloc/sessions/${bad}`)).status, 400, bad);
      assert.equal((await A.post('/api/list-alloc/runs', { batch: 'lo-phien-x', session: bad })).status, 400, bad);
    }
    assert.equal((await A.get(`/api/list-alloc/sessions/${someId}`)).status, 404);
    assert.equal((await A.post('/api/list-alloc/runs', { batch: 'lo-phien-x', session: someId })).status, 404);
    assert.equal((await A.post('/api/list-alloc/runs', { batch: 'bad!', session: sid })).status, 400, 'mã lượt tải lên sai: không thêm lượt');
    assert.equal((await A.post('/api/list-alloc/runs', { session: sid })).status, 400, 'không đính kèm file: không thêm lượt');
    for (const title of ['', '   ', 123, null]) {
      assert.equal((await A.patch(`/api/list-alloc/sessions/${sid}`, { title })).status, 400, String(title));
    }
    const renamed = await A.patch(`/api/list-alloc/sessions/${sid}`, { title: `  ${'Tên mới '.repeat(20)}  ` });
    assert.equal(renamed.status, 200, renamed.text);
    assert.equal(renamed.data.title.length, 100);
    assert.equal((await A.get(`/api/list-alloc/sessions/${sid}`)).data.title, renamed.data.title);
    assert.equal((await A.get(`/api/list-alloc/sessions/${sid}`)).data.runs.length, 2, 'lượt bị từ chối không vào phiên');

    // Phiên đã đổi tên trong lúc lượt đầu đang chờ: exe xong vẫn giữ tên người dùng đặt (chỉ ghi nhãn vào dòng của lượt).
    const { exeLock } = await import('../src/runner.mjs');
    const release = await exeLock.acquire('chat-tool-use-5');
    let held = true;
    try {
      const q = (await send(A)).data;
      assert.equal((await A.patch(`/api/list-alloc/sessions/${q.session.id}`, { title: 'Kỳ 36土 của tôi' })).status, 200);
      release();
      held = false;
      await waitRun(A, q.id);
      const qs = (await A.get(`/api/list-alloc/sessions/${q.session.id}`)).data;
      assert.deepEqual([qs.title, qs.labels], ['Kỳ 36土 của tôi', [SALE]]);
      // Đã đổi tên: lượt sau trong phiên không đổi tiêu đề theo file.
      const q2 = await send(A, { session: q.session.id, files: [XLSX_NAME2] });
      assert.equal(q2.data.session.title, 'Kỳ 36土 của tôi');
      await waitRun(A, q2.data.id);
    } finally {
      if (held) release();
    }

    // Xoá phiên: chỉ xoá lịch sử; kết quả của lượt còn nguyên.
    const del = await A.del(`/api/list-alloc/sessions/${sid}`);
    assert.equal(del.status, 200, del.text);
    assert.equal((await A.get(`/api/list-alloc/sessions/${sid}`)).status, 404);
    assert.ok(!(await A.get('/api/list-alloc/sessions')).data.some((x) => x.id === sid));
    assert.equal((await A.del(`/api/list-alloc/sessions/${sid}`)).status, 404);
    assert.equal((await A.get(`/api/list-alloc/runs/${r2.data.id}`)).data.status, 'done');
  });

  test('lịch sử: lượt trong phiên không bị dọn; kết quả đã dọn vẫn hiện bong bóng (gone, có nhãn); lượt cũ gộp thành một phiên', async () => {
    const resDir = resultsDir();
    const saved = L.limits.keepResults;
    L.limits.keepResults = 1;
    try {
      clearSessions();
      const first = (await send(A, { label: SALE })).data;
      await waitRun(A, first.id);
      const sid = first.session.id;
      const loose = (await send(A)).data; // phiên khác, xoá ngay
      await waitRun(A, loose.id);
      assert.equal((await A.del(`/api/list-alloc/sessions/${loose.session.id}`)).status, 200);
      const second = (await send(A, { session: sid, label: SALE })).data;
      await waitRun(A, second.id);
      L.pruneResults('excel');
      const left = fs.readdirSync(resDir);
      assert.ok(left.includes(first.id) && left.includes(second.id), 'lượt trong phiên được giữ');
      assert.ok(!left.includes(loose.id), 'lượt không còn trong lịch sử nào thì dọn như cũ');
      // Kết quả bị xoá (dọn tay): mở phiên vẫn thấy lượt với nhãn / file, trạng thái gone.
      fs.rmSync(path.join(resDir, first.id), { recursive: true, force: true });
      L.runs.delete(first.id);
      const view = (await A.get(`/api/list-alloc/sessions/${sid}`)).data;
      assert.deepEqual(view.runs.map((x) => [x.id, x.label, x.status]), [[first.id, SALE, 'gone'], [second.id, SALE, 'done']]);
      assert.deepEqual(view.runs[0].files, [XLSX_NAME]);
      assert.equal((await A.get(`/api/list-alloc/runs/${first.id}`)).status, 404);
      // Xoá phiên → lượt của nó lại được dọn như thường (chỉ còn limits.keepResults lượt mới nhất của nhóm excel).
      assert.equal((await A.del(`/api/list-alloc/sessions/${sid}`)).status, 200);
      L.pruneResults('excel');
      assert.deepEqual(fs.readdirSync(resDir), [second.id], 'chỉ còn lượt mới nhất');
    } finally {
      L.limits.keepResults = saved;
    }

    // Người dùng có lượt chạy từ trước khi có lịch sử (chưa có thư mục phiên; lượt cũ trong thư mục 号): lần đầu mở lịch sử,
    // các lượt cũ gộp thành một phiên (trang 「Các lượt trước」 cũ), tiêu đề theo 号 của lượt cũ; chỉ một lần.
    const userC = await makeUser('la-c');
    const C = client(srv.base);
    await C.login('la-c', userC.password);
    const ids = ['20261026-100000-000-0c01', '20261026-110000-000-0c02'];
    for (const [i, id] of ids.entries()) {
      const dir = path.join(resultsDir('1121'), id);
      fs.mkdirSync(dir, { recursive: true });
      const createdAt = `2026-10-26T0${i + 1}:00:00.000Z`;
      fs.writeFileSync(path.join(dir, 'run.json'), JSON.stringify({ id, issue: '1121', owner: userC.id, status: 'done', files: i ? [] : ['a.pdf', 'b.pdf'], createdAt, finishedAt: createdAt }));
      fs.writeFileSync(path.join(dir, 'result.json'), JSON.stringify({ issue: '1121', patterns: [] }));
    }
    const cl = (await C.get('/api/list-alloc/sessions')).data;
    assert.equal(cl.length, 1);
    assert.equal(cl[0].title, `1121号 · 2 file · ${hm('2026-10-26T01:00:00.000Z')}`);
    assert.deepEqual([cl[0].issues, cl[0].labels], [['1121'], []]);
    assert.deepEqual((await C.get(`/api/list-alloc/sessions/${cl[0].id}`)).data.runs.map((x) => [x.id, x.issue, x.status]), ids.map((id) => [id, '1121', 'done']));
    assert.equal((await C.del(`/api/list-alloc/sessions/${cl[0].id}`)).status, 200);
    assert.deepEqual((await C.get('/api/list-alloc/sessions')).data, [], 'đã xoá thì không gộp lại lần nữa');
    assert.ok(!(await A.get('/api/list-alloc/sessions')).data.some((x) => x.id === cl[0].id), 'người khác không thấy');
    for (const id of ids) fs.rmSync(path.join(resultsDir('1121'), id), { recursive: true, force: true });
  });

  test('リスト分析 (mode analysis): đúng 1 file, exe nhận --analyze, không review; lịch sử riêng (?mode=analysis), không gửi lẫn sang phiên 振り分け', async () => {
    const r = await send(A, { files: [XLSX_NAME2], mode: 'analysis' });
    assert.equal(r.status, 202, r.text);
    assert.deepEqual([r.data.mode, r.data.session.mode, r.data.session.title], ['analysis', 'analysis', '３６土6510103012 1']);
    const done = await waitRun(A, r.data.id);
    assert.equal(done.status, 'done');
    assert.equal(done.review, null, 'không Claude review');
    const { args } = argsOf(r.data.id);
    assert.deepEqual(args.slice(2, 4), ['list-alloc', '--analyze']);
    assert.equal(args.filter((a) => a === '--list-file').length, 1);
    // Lịch sử riêng: chỉ ở ?mode=analysis; danh sách 振り分け (mặc định) không có.
    const mine = (await A.get('/api/list-alloc/sessions?mode=analysis')).data;
    assert.ok(mine.some((x) => x.id === r.data.session.id) && mine.every((x) => x.mode === 'analysis'));
    assert.ok(!(await A.get('/api/list-alloc/sessions')).data.some((x) => x.id === r.data.session.id));
    // Lượt sau trong cùng phiên リスト分析: được; gửi lượt 振り分け vào phiên đó (hoặc ngược lại) → 400.
    const next = await send(A, { files: [XLSX_NAME], mode: 'analysis', session: r.data.session.id });
    assert.equal(next.status, 202, next.text);
    await waitRun(A, next.data.id);
    assert.equal((await send(A, { session: r.data.session.id })).status, 400);
    const plain = await send(A);
    assert.equal(plain.status, 202, plain.text);
    await waitRun(A, plain.data.id);
    assert.equal((await send(A, { mode: 'analysis', session: plain.data.session.id })).status, 400);
    assert.ok(!argsOf(plain.data.id).args.includes('--analyze'));
    // 2 file → 400, exe không chạy, file tải lên bị xoá.
    const runsBefore = (await A.get('/api/list-alloc/runs?limit=100')).data.length;
    const two = await send(A, { files: [XLSX_NAME, XLSX_NAME2], mode: 'analysis' });
    assert.equal(two.status, 400);
    assert.match(two.data.error, /1 file/);
    assert.equal((await A.get('/api/list-alloc/runs?limit=100')).data.length, runsBefore);
  });

  test('Claude review (v2): tự chạy sau exe, áp phần sửa (đánh dấu ai + giá trị cũ), giữ result.program.json, dựng lại Excel; lỗi thì giữ kết quả chương trình', async () => {
    const OLD_MILK = '【10/21 14:40】新規（枝番00）\n【10/22 13:04】枝番 00→01：対象外データ';
    const NEW_MILK = '【10/21 14:40】新規（枝番00）\n【10/22 13:04】枝番 00→01：チラシ商品名';
    const NEW_DEL = '枝番 01：実施店、販売売価（本体価格）（全店舗グレー）';
    const seen = [];
    R.setReviewer(async ({ chunk, input }) => {
      seen.push({
        keys: chunk.map((c) => c.key),
        data: chunk.every((c) => input.codes[c.key]?.latest?.no === c.no && Array.isArray(input.codes[c.key]?.versions)),
        where: Object.fromEntries(chunk.map((c) => [c.no, c.where])),
      });
      const k = (no) => chunk.find((c) => c.no === no)?.key;
      const pork = k('0015-01');
      const del = k('0018-01');
      const branch = k('0222-01');
      const milk = k('0040-01');
      return {
        checked: chunk.map((c) => c.key),
        ops: [
          ...(milk ? [{ key: milk, op: 'set', field: 'change', reason: 'ô チラシ商品名 tô 変更', value: NEW_MILK }] : []),
          ...(pork ? [
            { key: pork, op: 'set', field: 'name', value: '国産豚こま切落し', reason: 'チラシ商品名' },
            { key: pork, op: 'set', field: 'price', value: '178円', reason: '販売売価（本体価格） 178' },
            { key: pork, op: 'set', field: 'day', value: '4,3日目', reason: '日替 11/9・10' },
            { key: pork, op: 'set', field: 'kind', value: '追加', reason: 'sai loại' }, // không được đổi kind
            { key: pork, op: 'remove', reason: 'bỏ dòng' }, // không được bỏ dòng
            { key: pork, op: 'set', field: 'day', value: '削除', reason: 'chuyển vào 削除' }, // không chuyển vào 削除
          ] : []),
          ...(del ? [
            { key: del, op: 'set', field: 'change', value: NEW_DEL, reason: 'ô 販売売価 tô 変更' },
            { key: del, op: 'set', field: 'day', value: '1日目', reason: 'chuyển dòng 削除' }, // dòng 削除 không chuyển mục
          ] : []),
          ...(branch ? [{ key: branch, op: 'set', field: 'day', value: '通し', reason: 'chuyển dòng 枝番のみ' }] : []),
          { key: 'không-có', op: 'set', field: 'name', value: 'x', reason: 'x' },
        ],
      };
    });
    L.limits.review = true;
    try {
      const r = await send(A, { label: SALE });
      assert.equal(r.status, 202, r.text);
      const run = await waitRun(A, r.data.id);
      assert.equal(run.status, 'done', run.error);
      assert.equal(run.review.status, 'done');
      assert.equal(run.review.codes, 6, 'mọi dòng: mục ngày + 削除 + 枝番のみ');
      assert.ok(seen.length >= 1 && seen.every((x) => x.data), 'Claude nhận dữ liệu List (review-input.json, có versions) của từng mã, không mở file');
      assert.deepEqual(Object.assign({}, ...seen.map((x) => x.where)), { '0012-00': 'day', '0015-01': 'day', '0305-07': 'day', '0040-01': 'day', '0018-01': 'deleted', '0222-01': 'branch_only' });
      assert.equal(run.review.edits, 5);
      assert.deepEqual(run.review.rejected.map((x) => x.key === 'không-có' ? 'không-có' : `${x.field ?? x.op}:${x.value ?? ''}`).sort(),
        ['day:1日目', 'day:削除', 'day:通し', 'kind:追加', 'remove:', 'không-có'].sort());
      assert.ok(run.review.rejected.every((x) => x.why), 'thao tác bị bỏ có lý do');
      assert.deepEqual(run.review.removed, []);
      // Dòng 0015-01: đổi tên / giá, chuyển sang mục 3,4日目 (nhãn chuẩn hoá), kind giữ nguyên.
      assert.deepEqual(run.result.sections.map((s) => s.label), ['1日目', '3,4日目', '通し'], 'mục mới đứng đúng thứ tự (trước 通し)');
      const moved = run.result.sections[1].rows[0];
      assert.equal(moved.no, '0015-01');
      assert.deepEqual([moved.name, moved.price, moved.kind, moved.section], ['国産豚こま切落し', '178円', '変更', '3,4日目']);
      assert.deepEqual(moved.ai.old, { name: '国産豚こま', price: '198円', day: '1日目' });
      assert.equal(moved.ai.reasons.length, 3);
      assert.deepEqual(run.result.deleted.map((x) => [x.no, x.change]), [['0018-01', NEW_DEL]]);
      assert.deepEqual(run.result.branch_only.map((x) => x.no), ['0222-01']);
      assert.deepEqual(run.result.counts, { 追加: 2, 変更: 2, 削除: 1, 枝番のみ: 1 }, 'kind không đổi: số đếm giữ nguyên');
      assert.deepEqual(run.result.review.removed, []);
      assert.deepEqual(run.review.emptyChange, []);
      assert.equal(run.label, SALE, 'review không đổi nhãn');

      // v2b: thao tác lan sang dòng cùng mã của 3 bản. 日常版: 0015-01 đổi tên / giá (giá bản = giá chung cũ) và chuyển
      // sang 3,4日目; 変更内容 của 0040-01 có phần 実施店 theo sau → thay phần đầu, giữ phần 実施店; dòng 削除 đổi theo.
      const [daily, suburb, everyday] = run.result.editions;
      const rowsOf = (e) => e.sections.map((s) => [s.label, s.rows.map((x) => x.no)]);
      assert.deepEqual(rowsOf(daily), [['1日目', ['0012-00']], ['3,4日目', ['0015-01']], ['通し', ['0040-01']]]);
      const dPork = daily.sections[1].rows[0];
      assert.deepEqual([dPork.name, dPork.price, dPork.kind, dPork.section], ['国産豚こま切落し', '178円', '変更', '3,4日目']);
      assert.deepEqual(dPork.ai.old, { name: '国産豚こま', price: '198円', day: '1日目' });
      assert.equal(daily.sections[2].rows[0].change, `${NEW_MILK}／実施店：追加 505洋光台・508桂台・588新田`);
      assert.deepEqual(daily.sections[2].rows[0].ai.old, { change: `${OLD_MILK}／実施店：追加 505洋光台・508桂台・588新田` });
      assert.equal(daily.deleted[0].change, NEW_DEL);
      assert.deepEqual(daily.branch_only.map((x) => [x.no, 'ai' in x]), [['0222-01', false]]);
      assert.equal('ai' in daily.sections[0].rows[0], false, 'dòng không có thao tác giữ nguyên');
      // 郊外小型版: giá của bản (giá nhóm) khác giá chung → giữ; mục 1日目 trống sau khi chuyển → bỏ.
      assert.deepEqual(rowsOf(suburb), [['3,4日目', ['0015-01']], ['通し', ['0040-01']]]);
      assert.deepEqual([suburb.sections[0].rows[0].name, suburb.sections[0].rows[0].price], ['国産豚こま切落し', '348円（①店のみ）']);
      assert.deepEqual(suburb.sections[0].rows[0].ai.old, { name: '国産豚こま', day: '1日目' });
      assert.equal(suburb.sections[1].rows[0].change, `${NEW_MILK}／実施店：削除 202下板橋`);
      assert.equal(suburb.deleted[0].change, NEW_DEL);
      // 毎日来店型版: không có mã nào bị sửa → giữ nguyên.
      assert.deepEqual(rowsOf(everyday), [['1日目', ['0012-00']]]);
      assert.equal('ai' in everyday.sections[0].rows[0], false);
      assert.deepEqual(run.result.editions.map((e) => e.counts), [
        { 追加: 2, 変更: 1, 削除: 1, 枝番のみ: 1 }, { 追加: 1, 変更: 1, 削除: 1, 枝番のみ: 0 }, { 追加: 1, 変更: 0, 削除: 0, 枝番のみ: 0 },
      ], 'số đếm của bản giữ nguyên');
      assert.equal(run.review.spread, 9, '日常版 5 ô + 郊外小型版 4 ô');

      const outDir = path.join(resultsDir(), run.id);
      const program = JSON.parse(fs.readFileSync(path.join(outDir, 'result.program.json'), 'utf8'));
      assert.equal(program.sections[0].rows[1].name, '国産豚こま', 'kết quả chương trình giữ nguyên');
      assert.equal(program.editions[0].sections[0].rows[1].name, '国産豚こま', 'bản trong kết quả chương trình giữ nguyên');
      assert.equal(fs.readFileSync(path.join(outDir, `${SALE}_差分リスト_202610221300.xlsx`), 'utf8'), 'PK rebuilt 4 (5 sheet)', 'Excel dựng lại (cả 5 sheet) từ result.json đã sửa');
      // Đọc lại từ đĩa: vẫn là kết quả đã review.
      L.runs.delete(run.id);
      const again = await waitRun(A, run.id);
      assert.equal(again.review.edits, 5);
      assert.equal(again.result.sections[1].rows[0].ai.old.name, '国産豚こま');
      assert.equal(again.result.editions[1].sections[0].rows[0].ai.old.name, '国産豚こま');

      // Mọi phiên Claude lỗi → giữ kết quả chương trình, lượt vẫn xong, báo lỗi review.
      R.setReviewer(async () => { throw new Error('hết lượt dùng'); });
      const bad = await waitRun(A, (await send(A)).data.id);
      assert.equal(bad.status, 'done');
      assert.equal(bad.review.status, 'error');
      assert.match(bad.review.error, /hết lượt dùng/);
      assert.deepEqual(bad.review.failedCodes.sort(), ['0012-00', '0015-01', '0018-01', '0040-01', '0222-01', '0305-07']);
      assert.equal(bad.result.sections[0].rows[1].name, '国産豚こま');
      assert.equal('ai' in bad.result.sections[0].rows[1], false);
    } finally {
      L.limits.review = false;
      R.setReviewer(null);
    }
  });

  test('Claude review (v2) — applyOps: chỉ đổi name / price / change / day; mục ngày trống bị bỏ; từ chối đổi kind, thêm / bỏ dòng, vào / ra 削除・枝番のみ', () => {
    const row = (no, kind, section, extra = {}) => ({ no, key: `${no}｜f.xlsx・1行`, kind, dpt: '553', cls: '鶏肉', dept: '精肉部', name: `tên ${no}`, price: '100円', change: '', list: 'f.xlsx・1行', prev_list: '', section, ...extra });
    const result = {
      schema: 2,
      sections: [
        { label: '1日目', rows: [row('0001-00', '追加', '1日目'), row('0009-00', '追加', '1日目')] },
        { label: '3日目', rows: [row('0005-01', '変更', '3日目', { change: '枝番 01：販売売価（本体価格）' })] },
        { label: '通し', rows: [row('0002-00', '追加', '通し')] },
      ],
      deleted: [row('0003-01', '削除', '2日目')],
      branch_only: [row('0004-01', '変更', '通し', { change: '枝番 01：対象外データ' })],
      counts: { 追加: 3, 変更: 1, 削除: 1, 枝番のみ: 1 },
    };
    const key = (no) => `${no}｜f.xlsx・1行`;
    const ops = [
      { key: key('0005-01'), op: 'set', field: 'day', value: '1,2日目', reason: 'a' }, // 3日目 trống → bỏ; 1,2日目 sau 1日目
      { key: key('0002-00'), op: 'set', field: 'day', value: '1日目', reason: 'b' }, // vào 1日目, xếp theo リスト番号
      { key: key('0003-01'), op: 'set', field: 'name', value: 'tên mới', reason: 'c' }, // ô của dòng 削除: được
      { key: key('0004-01'), op: 'set', field: 'change', value: '枝番 01：対象外データ', reason: 'd' }, // không đổi gì
      { key: key('0001-00'), op: 'set', field: 'kind', value: '削除', reason: 'e' },
      { key: key('0001-00'), op: 'add', row: { day: '2日目' }, reason: 'f' },
      { key: key('0001-00'), op: 'set', field: 'day', value: '枝番のみ', reason: 'g' },
      { key: key('0001-00'), op: 'set', field: 'day', value: '1日目', reason: 'h' }, // đang ở 1日目
      { key: key('0001-00'), op: 'set', field: 'name', value: 42, reason: 'i' },
      { key: key('0004-01'), op: 'set', field: 'day', value: '2日目', reason: 'j' },
      { key: key('0001-00'), op: 'set', field: 'orig_day', value: '1日目', reason: 'k' },
      null,
    ];
    const out = R.applyOps(result, ops);
    assert.deepEqual(out.applied.map((o) => o.reason), ['a', 'b', 'c']);
    assert.deepEqual(out.rejected.map((o) => o.reason ?? null), ['d', 'e', 'f', 'g', 'h', 'i', 'j', 'k', null]);
    assert.deepEqual(out.removed, []);
    assert.deepEqual(out.result.sections.map((s) => [s.label, s.rows.map((r) => r.no)]), [
      ['1日目', ['0001-00', '0002-00', '0009-00']],
      ['1,2日目', ['0005-01']],
    ], 'mục 3日目 / 通し trống bị bỏ; mục mới đúng thứ tự; dòng xếp theo リスト番号');
    assert.deepEqual(out.result.sections[1].rows[0].ai.old, { day: '3日目' });
    assert.equal(out.result.sections[1].rows[0].section, '1,2日目');
    assert.deepEqual([out.result.deleted[0].name, out.result.deleted[0].kind, out.result.deleted[0].ai.old], ['tên mới', '削除', { name: 'tên 0003-01' }]);
    assert.equal('ai' in out.result.branch_only[0], false);
    assert.deepEqual(out.result.counts, result.counts);
    assert.equal(result.sections.length, 3, 'không sửa result gốc');
  });

  test('Claude review (v2b) — applyOps lan sang 3 bản: ô bằng giá trị cũ thì đổi; 変更内容 giữ phần 実施店 (cuối / giữa); giá riêng của bản giữ; mục ngày chỉ chuyển khi cùng mục cũ', () => {
    const key = (no) => `${no}｜f.xlsx・1行`;
    const row = (no, kind, section, extra = {}) => ({ no, key: key(no), kind, dpt: '553', cls: '鶏肉', dept: '精肉部', name: `tên ${no}`, price: '100円', change: '', list: 'f.xlsx・1行', prev_list: '', section, ...extra });
    const three = '【10/21 14:40】新規（枝番00）\n【10/22 13:04】枝番 00→01：部門テーマ\n【10/23 12:00】枝番 01→02：売価差替（本体価格）';
    const common = {
      schema: 2,
      sections: [
        { label: '1日目', rows: [row('0001-00', '追加', '1日目'), row('0002-01', '変更', '1日目', { change: three })] },
        { label: '通し', rows: [row('0003-01', '変更', '通し', { change: '枝番 01：部門テーマ' }), row('0006-00', '追加', '通し')] },
      ],
      deleted: [],
      branch_only: [],
      counts: { 追加: 2, 変更: 2, 削除: 0, 枝番のみ: 0 },
    };
    const editions = [
      {
        key: '日常版', title: '【日常版（IY3店舗含む）】', counts: { 追加: 2, 変更: 2, 削除: 0, 枝番のみ: 0 }, deleted: [], branch_only: [],
        sections: [
          { label: '1日目', rows: [
            row('0001-00', '追加', '1日目', { price: '100円（①店のみ）' }),
            // 実施店 ở số giữa (dòng 2 / 3): thay từng dòng.
            row('0002-01', '変更', '1日目', { change: '【10/21 14:40】新規（枝番00）\n【10/22 13:04】枝番 00→01：部門テーマ／実施店：追加 505洋光台\n【10/23 12:00】枝番 01→02：売価差替（本体価格）' }),
          ] },
          { label: '通し', rows: [row('0003-01', '変更', '通し', { change: '枝番 01：部門テーマ' }), row('0006-00', '追加', '通し', { change: '' })] },
        ],
      },
      {
        // Bản có dòng ở mục khác mục cũ (không chuyển), 変更内容 không khớp (giữ), không có 0003-01.
        key: '郊外小型版', title: '【郊外小型版】', counts: { 追加: 1, 変更: 1, 削除: 0, 枝番のみ: 0 }, deleted: [], branch_only: [],
        sections: [{ label: '2日目', rows: [row('0001-00', '追加', '2日目'), row('0002-01', '変更', '2日目', { change: 'nội dung khác' }), row('0006-00', '追加', '2日目', { change: 'giữ' })] }],
      },
      { key: 'hỏng', sections: null },
    ];
    const result = { ...common, editions };
    const ops = [
      { key: key('0001-00'), op: 'set', field: 'price', value: '98円', reason: 'giá' }, // 日常版 giá riêng → giữ; 郊外 bằng giá cũ → đổi
      { key: key('0001-00'), op: 'set', field: 'day', value: '通し', reason: 'ngày' }, // 日常版 1日目 → 通し; 郊外 đang 2日目 → giữ
      { key: key('0002-01'), op: 'set', field: 'change', value: three.replace('部門テーマ', '部門テーマ、チラシ商品名'), reason: 'ô 変更' },
      { key: key('0003-01'), op: 'set', field: 'name', value: 'tên mới', reason: 'tên' },
      { key: key('0006-00'), op: 'set', field: 'change', value: 'x', reason: 'trống → x' }, // ô cũ trống: chỉ ô bản cũng trống mới đổi
      { key: key('0003-01'), op: 'set', field: 'kind', value: '追加', reason: 'không được' }, // bị bỏ: không lan
    ];
    const out = R.applyOps(result, ops);
    assert.deepEqual(out.applied.map((o) => o.reason), ['giá', 'ngày', 'ô 変更', 'tên', 'trống → x']);
    const [daily, suburb, broken] = out.result.editions;
    assert.deepEqual(daily.sections.map((s) => [s.label, s.rows.map((r) => r.no)]), [['1日目', ['0002-01']], ['通し', ['0001-00', '0003-01', '0006-00']]], 'chuyển sang 通し, xếp theo リスト番号');
    const d1 = daily.sections[1].rows[0];
    assert.deepEqual([d1.price, d1.section, d1.ai.old], ['100円（①店のみ）', '通し', { day: '1日目' }]);
    assert.equal(daily.sections[0].rows[0].change, '【10/21 14:40】新規（枝番00）\n【10/22 13:04】枝番 00→01：部門テーマ、チラシ商品名／実施店：追加 505洋光台\n【10/23 12:00】枝番 01→02：売価差替（本体価格）');
    assert.equal(daily.sections[1].rows[1].name, 'tên mới');
    assert.equal(daily.sections[1].rows[2].change, 'x');
    assert.deepEqual(suburb.sections.map((s) => [s.label, s.rows.map((r) => r.no)]), [['2日目', ['0001-00', '0002-01', '0006-00']]], 'đang ở 2日目 (khác mục cũ 1日目): không chuyển');
    assert.deepEqual([suburb.sections[0].rows[0].price, suburb.sections[0].rows[0].ai.old], ['98円', { price: '100円' }]);
    assert.deepEqual([suburb.sections[0].rows[1].change, 'ai' in suburb.sections[0].rows[1]], ['nội dung khác', false]);
    assert.deepEqual([suburb.sections[0].rows[2].change, 'ai' in suburb.sections[0].rows[2]], ['giữ', false], 'ô cũ trống: ô bản có chữ thì giữ');
    assert.deepEqual(broken, { key: 'hỏng', sections: null }, 'bản hỏng bỏ qua');
    assert.equal(out.spread, 5, '日常版: ngày + 変更内容 + tên + 変更内容 trống; 郊外小型版: giá');
    assert.deepEqual(out.result.editions.slice(0, 2).map((e) => e.counts), [editions[0].counts, editions[1].counts]);
    assert.equal(result.editions[0].sections[0].rows.length, 2, 'không sửa result gốc');
    // Không có `editions` (v2 trước v2b): như cũ, spread 0.
    assert.equal(R.applyOps(common, ops.slice(0, 1)).spread, 0);
  });

  test('Claude review (v5 so trực tiếp Excel) — applyOps lan 変更内容 sang 3 bản khi mục 実施店 của bản khác bảng chung: mục cửa hàng của bản, bản bỏ mục, 「他の版の実施店のみ変更」, nhiều dòng 【giờ】', () => {
    const key = (no) => `${no}｜b.xlsx・1行`;
    const row = (no, change) => ({ no, key: key(no), kind: '変更', dpt: '552', cls: '豚肉', dept: '精肉部', name: `tên ${no}`, price: '108円', change, list: 'a.xlsx・1行\nb.xlsx・1行', prev_list: 'a.xlsx・1行', section: '1,2日目' });
    const table = (changes) => ({ sections: [{ label: '1,2日目', rows: Object.entries(changes).map(([no, change]) => row(no, change)) }], deleted: [], branch_only: [] });
    const two = (first, second) => `【10/25 10:00】${first}\n【10/30 10:00】${second}`;
    const common = {
      '0007-03': two('枝番 01→02：金額 198円→178円／実施店：削除 202下板橋', '枝番 02→03：日替 11/7（土）→11/8（日）'),
      '0065-05': '枝番 01→05：メーカー／ブランド／産地 熊本県などの国内産→北海道などの国内産／金額 168円→158円／実施店：削除 20店舗',
      '0167-01': '枝番 00→01：実施店：削除 275妙蓮寺',
      '0168-01': '枝番 00→01：実施店：削除 275妙蓮寺',
      '0226-04': '枝番 01→04：日替 11/8（日）→11/7（土）・8（日）／実施店：削除 20店舗',
    };
    // 日常版: mục 実施店 của bản (0226), bản không đổi cửa hàng nên bỏ mục (0065, dòng 1 của 0007), chỉ cửa hàng bản khác đổi
    // (0167, 0168). 毎日来店型版: ô bằng ô chung.
    const daily = {
      '0007-03': two('枝番 01→02：金額 198円→178円', '枝番 02→03：日替 11/7（土）→11/8（日）'),
      '0065-05': '枝番 01→05：メーカー／ブランド／産地 熊本県などの国内産→北海道などの国内産／金額 168円→158円',
      '0167-01': '枝番 00→01：他の版の実施店のみ変更',
      '0168-01': '枝番 00→01：他の版の実施店のみ変更',
      '0226-04': '枝番 01→04：日替 11/8（日）→11/7（土）・8（日）／実施店：削除 320P野田',
    };
    const everyDay = { '0167-01': common['0167-01'], '0226-04': common['0226-04'] };
    const result = {
      schema: 2, mode: 'compare', ...table(common), counts: { 追加: 0, 変更: 5, 削除: 0, 枝番のみ: 0 },
      editions: [{ key: '日常版', ...table(daily) }, { key: '毎日来店型版', ...table(everyDay) }],
    };
    const set = (no, value) => ({ key: key(no), op: 'set', field: 'change', value, reason: no });
    const ops = [
      set('0007-03', two('枝番 01→02：金額 198円→178円／実施店：削除 202下板橋', '枝番 02→03：日替 11/7（土）→11/7（土）・8（日）')),
      set('0065-05', common['0065-05'].replace('熊本県などの国内産', '熊本県産')),
      set('0167-01', '枝番 00→01：金額 98円→88円／実施店：削除 275妙蓮寺'),
      set('0168-01', '枝番 00→02：実施店：削除 275妙蓮寺'),
      set('0226-04', '枝番 01→04：日替 11/8（日）→11/7（土）／実施店：削除 20店舗'),
    ];
    const out = R.applyOps(result, ops);
    assert.equal(out.applied.length, 5);
    const cells = (edition) => Object.fromEntries(edition.sections[0].rows.map((r) => [r.no, r.change]));
    assert.deepEqual(cells(out.result.editions[0]), {
      '0007-03': two('枝番 01→02：金額 198円→178円', '枝番 02→03：日替 11/7（土）→11/7（土）・8（日）'),
      '0065-05': '枝番 01→05：メーカー／ブランド／産地 熊本県産→北海道などの国内産／金額 168円→158円',
      '0167-01': '枝番 00→01：金額 98円→88円',
      '0168-01': '枝番 00→02：他の版の実施店のみ変更',
      '0226-04': '枝番 01→04：日替 11/8（日）→11/7（土）／実施店：削除 320P野田',
    });
    assert.deepEqual(cells(out.result.editions[1]), { '0167-01': ops[2].value, '0226-04': ops[4].value });
    assert.equal(out.spread, 7, '日常版 5 ô + 毎日来店型版 2 ô');
    assert.equal(out.result.editions[0].sections[0].rows[3].ai.old.change, daily['0168-01'], 'dòng của bản mang ai + giá trị cũ của bản');
    // Ô của bản không suy ra được từ ô chung (khác phần trước mục 実施店) → giữ.
    const odd = structuredClone(result);
    odd.editions[0].sections[0].rows[4].change = '枝番 01→04：日替 khác／実施店：削除 320P野田';
    const kept = R.applyOps(odd, ops.slice(4));
    assert.deepEqual([kept.result.editions[0].sections[0].rows[4].change, kept.spread], ['枝番 01→04：日替 khác／実施店：削除 320P野田', 1]);
  });

  test('Claude review: kết quả không phải schema 2 → không review, giữ nguyên', async () => {
    const v1 = { schema: 1, issue: '1121', patterns: [{ key: '日常版', sections: [{ label: '通し', rows: [{ no: '0001-00', kind: '追加', name: 'x', list: 'a' }] }], deleted: [] }] };
    let called = false;
    R.setReviewer(async () => { called = true; return { checked: [], ops: [] }; });
    try {
      const out = await R.reviewResult({ result: v1, input: { codes: {} } });
      assert.equal(out.result, v1);
      assert.equal(out.review.status, 'error');
      assert.match(out.review.error, /schema 2/);
      assert.equal(called, false);
    } finally {
      R.setReviewer(null);
    }
  });

  test('Claude review (Excel): câu hỏi có dữ liệu dòng Excel + luật 変更内容 / 金額 của Excel + 号 nội bộ = ngày 日替 sớm nhất; thao tác trên dòng Excel áp như mọi dòng', async () => {
    const seen = [];
    R.setReviewer(async (args) => {
      const { chunk, input } = args;
      const c = chunk.find((x) => x.no === '0305-07');
      if (c) seen.push({ key: c.key, text: input.codes[c.key]?.latest?.page_text ?? '', prompt: R.reviewPrompt(args.result, chunk, input) });
      return {
        checked: chunk.map((x) => x.key),
        ops: c ? [{ key: c.key, op: 'set', field: 'change', value: '枝番 07：メーカー／ブランド／産地、チラシ商品名', reason: 'change_box của dòng Excel' }] : [],
      };
    });
    L.limits.review = true;
    try {
      const run = await waitRun(A, (await send(A, { label: SALE })).data.id);
      assert.equal(run.status, 'done', run.error);
      assert.equal(run.review.status, 'done');
      assert.equal(run.review.codes, 6, 'mọi dòng');
      assert.equal(seen.length, 1);
      const key = `0305-07｜${XLSX_NAME}・121行`;
      assert.equal(seen[0].key, key);
      assert.match(seen[0].text, /^\[Excel\] /, 'Claude nhận chữ của dòng Excel (review-input.json)');
      // Câu hỏi nói rõ dữ liệu Excel, luật riêng và 号 nội bộ; dữ liệu của mã Excel nằm trong câu hỏi.
      const p = seen[0].prompt;
      for (const s of ['Kỳ: 1107号', `【${SALE} 差分リスト（実施店パターン6510）】`, '号 = ngày 日替 sớm nhất', '「<file>.xlsx・<n>行」', '「tên cột: giá trị」', '「対象外データ」', '変更データ', '「（差替 1,280円）」', '「（差替複数あり）」',
        'KHÔNG chọn / ghi giá theo nhóm cửa hàng', '「枝番 07：チラシ商品名」', '1日目', '撮影方法', '実施店']) {
        assert.ok(p.includes(s), `câu hỏi thiếu: ${s}`);
      }
      assert.ok(p.includes(JSON.stringify(key)), 'mã Excel có trong danh sách mã của câu hỏi');
      // Thao tác trên dòng Excel áp như mọi dòng (ghi ai + giá trị cũ).
      const row = run.result.sections.flatMap((s) => s.rows).find((x) => x.key === key);
      assert.equal(row.change, '枝番 07：メーカー／ブランド／産地、チラシ商品名');
      assert.deepEqual(row.ai.old, { change: '枝番 07：チラシ商品名' });
      assert.equal(run.review.edits, 1);
    } finally {
      L.limits.review = false;
      R.setReviewer(null);
    }
    // Không có ngày 日替 nào (号 nội bộ rỗng): câu hỏi không ghi 「号」 trống.
    const noDay = R.reviewPrompt({ issue: '', period: '', title: `【${SALE} 差分リスト】` }, [], { codes: {} });
    assert.ok(noDay.includes(`Kỳ: — (không có ngày 日替) () — 【${SALE} 差分リスト】`));
    assert.ok(!noDay.includes('Kỳ: 号'));
  });

  test('Claude review (v5 so trực tiếp Excel): câu hỏi nêu nhóm file so trực tiếp — 変更内容 do chương trình so từng ô, không viết lại theo PDF / màu ô; lượt theo màu ô không có đoạn này', () => {
    const files = ['３６土6510102213 1.xlsx', '３６土6510103012 1.xlsx'];
    const base = { issue: '1107', period: '', title: `【${SALE} 差分リスト（実施店パターン6510）】` };
    const p = R.reviewPrompt({ ...base, mode: 'compare', compare: [{ pattern: '6510', files, base: files[0], latest: files[1] }] }, [], { codes: {} });
    for (const s of ['SO TRỰC TIẾP CÁC FILE EXCEL', `実施店パターン 6510: ${files.join(' → ')}`, 'so GIÁ TRỊ từng ô', '最新のリスト', '（全店舗×）', '「金額 {cũ}→{mới}」',
      '「内容変更なし」', '「対象外データ」', 'KHÔNG dùng để sửa 変更内容', 'SAI RÕ RÀNG', 'theo kiểu PDF hay theo màu ô']) {
      assert.ok(p.includes(s), `câu hỏi thiếu: ${s}`);
    }
    // Đoạn so trực tiếp đứng sau luật chung, trước danh sách mã.
    assert.ok(p.indexOf('SO TRỰC TIẾP CÁC FILE EXCEL') > p.indexOf('Luật của chức năng') && p.indexOf('SO TRỰC TIẾP CÁC FILE EXCEL') < p.indexOf('Các mã cần xem'));
    for (const color of [{ mode: 'color', compare: [] }, {}, { mode: 'compare', compare: [{ pattern: '6510', files: files.slice(0, 1) }] }]) {
      assert.ok(!R.reviewPrompt({ ...base, ...color }, [], { codes: {} }).includes('SO TRỰC TIẾP CÁC FILE EXCEL'));
    }
  });

  test('sau mọi lượt chạy: không đụng kho của hệ thống kiểm tờ rơi; dữ liệu cũ của List đã lưu / dự án theo 号 giữ nguyên trên đĩa; không tạo kho riêng cũ', async () => {
    // exe giả ghi file đánh dấu vào FLYER_CHECK_STORE nếu nhận được biến đó: kho không đổi = server không chuyển biến.
    assert.ok(fs.readdirSync(resultsDir()).length > 0, 'đã có lượt chạy exe');
    assert.equal(fs.existsSync(path.join(sysStore, 'list-alloc-da-dung-kho.txt')), false);
    assert.deepEqual(snapshotDir(sysStore), sysBefore);
    assert.deepEqual([snapshotDir(path.join(oldData, 'list-db')), snapshotDir(path.join(oldData, 'projects'))], oldDataBefore);
    assert.equal(fs.existsSync(oldStore), false);
  });
});
