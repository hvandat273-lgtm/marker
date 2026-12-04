// Trang 掲載商品リスト (list-alloc, PLAN-danh-sach-dang-to-roi.md; hợp đồng tmp/list_alloc_impl/CONTRACT.md §5):
// nhận file List tải lên, gọi `flyer-check.exe list-alloc` rồi trả kết quả (result.json) và file Excel. Mọi tính
// toán nằm trong exe; server chỉ xếp lượt và chuyển file.
// Chỉ dùng file Excel (người dùng 2026-11-02 "file excel k có kì nên bỏ chức năng lưu kì, tắt chức năng đọc theo kì và
// file pdf đầu vào. chỉ dùng file excel"; hợp đồng tmp/list_alloc_impl/diff_v2/CONTRACT-v4-excel-only.md): file List là
// Excel .xlsx (bản xuất CEMGCSVXLS của một 実施店パターン, CONTRACT-v3-excel.md); List PDF không nhận nữa. Server chỉ kiểm
// tên / đầu file rồi chuyển nguyên cho exe (`--list-file`). Lượt không còn 号: exe tự lấy ngày 1 của 日替 từ các file
// Excel (号 nội bộ ghi ở result.json `issue`) và đặt tên kết quả theo セール指定コード (`sale_code`, vd 「３６土」) — nhãn
// của lượt (`label`). Không còn List đã lưu theo kỳ (kho list-db, `--store-dir` / `--list-db`) hay dự án theo 号; dữ liệu
// cũ của hai phần đó trên đĩa (<dataDir>\list-alloc\list-db, …\projects) để nguyên, không đọc / ghi.
// Mọi tài khoản đã đăng nhập đều dùng được và tải List lên được (R25).
// Chỉ tính trên file đính kèm (người dùng 2026-10-27: "không lấy kết quả cũ, chỉ lấy kết quả của file đã add vào"):
// lượt bắt buộc có file List đính kèm, exe chỉ đọc các file đó (`--list-file`) và tính 追加 / 変更 / 削除 chỉ trong các
// file đó. Gửi lại cùng các file thì tính lại từ đầu và ra cùng kết quả.
// Không bao giờ đọc / ghi kho List theo kỳ của chức năng kiểm tờ rơi (.flyer-check\store hoặc FLYER_CHECK_STORE); kho
// riêng cũ <dataDir>\list-alloc\store (nếu còn) bỏ nguyên, không dùng.
// Lịch sử dạng chat (người dùng 2026-10-27): mỗi 「Lượt mới」 là một phiên (session) gồm các lượt chạy của nó, hiện ở
// thanh bên trái như danh sách hội thoại của chat. Phiên lưu trên server theo người dùng
// (<dataDir>\list-alloc\sessions\<userId>\<id>.json, chỉ ghi mã lượt chạy), chỉ chủ phiên thấy; xoá phiên chỉ xoá lịch
// sử, không đụng kết quả của lượt đang chờ / chạy.
import { spawn } from 'node:child_process';
import { randomBytes, randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { Transform } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { reviewResult, reviewSettings } from './list-alloc-review.mjs';
import { runSelection, saveSelection, storesView, writeRunTable } from './list-alloc-stores.mjs';
import { paths } from './paths.mjs';
import { exeLock } from './runner.mjs';

// 号 (3–5 chữ số): tên thư mục kết quả của lượt cũ (trước v4 mỗi 号 một thư mục) — chỉ còn dùng để đọc lại lịch sử.
const ISSUE_RE = /^\d{3,5}$/;
const BATCH_RE = /^[A-Za-z0-9_-]{6,64}$/;
const RUN_RE = /^\d{8}-\d{6}-\d{3}-[0-9a-f]{4}$/;
const SESSION_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const TITLE_MAX = 100;
// Nhãn của lượt = セール指定コード client đọc được trong file Excel (vd 「３６土」): chuỗi ngắn, không ký tự điều khiển / dấu
// thư mục (sai thì bỏ, không lỗi).
const LABEL_MAX = 20;
const LABEL_BAD_RE = /[\x00-\x1f\x7f-\x9f/\\]/;
// Thư mục kết quả: lượt mới (v4, không có 号) nằm chung nhóm `excel`; lượt cũ nằm trong thư mục 号 của nó.
const EXCEL_GROUP = 'excel';
// Lượt / phiên 「リスト分析」 (người dùng 2026-11-06): một file Excel, exe `list-alloc --analyze` (không so sánh), không
// Claude review; lịch sử riêng với 「Excelから振り分け」 (`mode` của phiên). Mode khác → '' (振り分け).
const ANALYSIS = 'analysis';
const modeOf = (v) => (v === ANALYSIS ? ANALYSIS : '');
const isGroup = (name) => name === EXCEL_GROUP || ISSUE_RE.test(name);
// Tên thiết bị của Windows (CON.xlsx, "con .xlsx", COM¹.xlsx, NUL.xlsx…) không dùng làm tên file được.
const RESERVED_RE = /^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³]|conin\$|conout\$)\s*(\.|$)/i;
// Đuôi của file List nhận được: chỉ Excel .xlsx (CONTRACT-v4-excel-only.md). List PDF, Excel cũ .xls / .xlsm, .csv không
// nhận (exe chỉ đọc .xlsx).
const LIST_FILE_RE = /\.xlsx$/i;
// Đầu file: .xlsx là file zip, bắt đầu bằng 「PK\x03\x04」. File Excel đặt mật khẩu (hoặc .xls cũ đổi đuôi) là file OLE,
// bắt đầu bằng D0 CF 11 E0: báo riêng cách sửa.
const ZIP_MAGIC = Buffer.from([0x50, 0x4b, 0x03, 0x04]);
const OLE_MAGIC = Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
// 'reviewing': exe đã chia xong, Claude đang review (list-alloc-review.mjs); vẫn là lượt đang chạy của người dùng.
const ACTIVE = new Set(['queued', 'running', 'reviewing']);

// Đổi được trong test (server/test/list-alloc.test.mjs). Giới hạn tải lên: mỗi file, số file và tổng dung lượng
// của một lượt tải lên (client/src/components/ListAlloc.jsx kiểm tra trước cùng các số này).
const limits = {
  maxUpload: 300 << 20,
  maxBatchFiles: 40,
  maxBatchBytes: 1 << 30,
  runTimeoutMs: 30 * 60 * 1000,
  keepInMemory: 30,
  // Nhóm kết quả `excel` giữ bấy nhiêu thư mục kết quả mới nhất (cộng lượt đang chờ / chạy và lượt còn trong lịch sử).
  keepResults: 10,
  // File tải lên không có lượt chạy nào dùng (tải dở, bị từ chối, server tắt giữa chừng) quá hạn này thì xoá.
  uploadTtlMs: 24 * 60 * 60 * 1000,
  // Lịch sử lượt chạy của trang dạng chat (GET /api/list-alloc/runs): số lượt trả về mặc định / tối đa.
  historyRuns: 30,
  historyMax: 100,
  // Claude review sau khi exe chia xong (người dùng 2026-10-28: tự chạy mỗi lượt). Test đặt false.
  review: reviewSettings.enabled && process.env.FLYER_CHECK_LIST_ALLOC_REVIEW !== '0',
};
const STDOUT_MAX = 64 << 20;
const STDERR_TAIL = 4000;

const httpError = (status, message) => Object.assign(new Error(message), { status });
const mb = (n) => Math.round(n / (1 << 20));

const baseDir = () => path.join(paths.dataDir, 'list-alloc');
// Mỗi lượt chỉ giữ thư mục kết quả (run.json, result.json, file Excel); file List tải lên xoá sau khi chạy.
const resultsRoot = () => path.join(baseDir(), 'results');
const uploadsRoot = () => path.join(baseDir(), 'uploads');
const uploadDir = (owner, batch) => path.join(uploadsRoot(), owner, batch);
const sessionsRoot = () => path.join(baseDir(), 'sessions');
const sessionDir = (owner) => path.join(sessionsRoot(), owner);
// Các nhóm thư mục kết quả đang có trên đĩa: `excel` (lượt mới) và thư mục 号 của lượt cũ.
const resultGroups = () => readdirSafe(resultsRoot()).filter(isGroup);

// Ứng dụng desktop (không đăng nhập): mọi file tải lên chung một chủ 'local'.
const ownerKey = (user) => (user?.id && /^[\w-]{1,64}$/.test(user.id) ? user.id : 'local');

// Chương trình: FLYER_CHECK_EXE nếu đặt (script .mjs/.js thì chạy bằng node — dùng cho test), không thì bản build
// trong repo. Không gọi flyer-check.cmd (cần shell).
function exeCommand(args) {
  const exe = process.env.FLYER_CHECK_EXE || path.join(paths.projectRoot, 'rust', 'flyer-check', 'target', 'release', 'flyer-check.exe');
  return /\.m?js$/i.test(exe) ? [process.execPath, [exe, ...args]] : [exe, args];
}

function readdirSafe(dir) {
  try {
    return fs.readdirSync(dir);
  } catch {
    return [];
  }
}

// ---------- lượt chạy (khai báo trước: phần tải lên cần biết lượt đang chờ / chạy) ----------

// runId -> run. Lượt đã xong vẫn còn trên đĩa (run.json + result.json) nên chỉ giữ một số lượt gần nhất.
const runs = new Map();

const activeRuns = () => [...runs.values()].filter((r) => ACTIVE.has(r.status));
const activeRunOf = (owner) => activeRuns().find((r) => r.owner === owner) ?? null;

// Mỗi tài khoản một lượt chờ / chạy: lượt nào cũng giữ khoá exe toàn máy, job chat của mọi người phải chờ.
const busyError = (run) => httpError(409, `Bạn đang có một lượt${run.label ? ` ${run.label}` : ''} đang chờ / chạy: đợi lượt đó xong hoặc huỷ lượt đang chờ`);

// ---------- tải List lên ----------

// Tên file gốc (chỉ phần tên, .xlsx). Không nhận tên có dấu thư mục / '..' thay vì tự sửa: tên file hiện trong kết quả
// (danh sách file đã dùng, cột 「リスト（ファイル・ページ）」, Excel) nên phải giữ đúng tên người dùng chọn.
function checkUploadName(name) {
  if (!name || name.length > 200 || name.startsWith('.')) return 'Tên file không hợp lệ';
  if (/[\\/]/.test(name) || name.includes('..')) return 'Tên file không được chứa thư mục hoặc ".."';
  if (/[:*?"<>|\x00-\x1f]/.test(name) || RESERVED_RE.test(name) || name.trim() !== name) return 'Tên file không hợp lệ';
  if (!LIST_FILE_RE.test(name)) return 'Chỉ nhận file List Excel (.xlsx)';
  return null;
}

// Đầu file (tối đa 1 KB đầu) phải là file zip của Excel: file đổi đuôi (PDF đặt tên .xlsx…) bị từ chối. Trả câu lỗi, đúng
// thì null.
function checkUploadHead(name, head) {
  if (head.subarray(0, ZIP_MAGIC.length).equals(ZIP_MAGIC)) return null;
  if (head.subarray(0, OLE_MAGIC.length).equals(OLE_MAGIC)) {
    return `"${name}" không phải file Excel đọc được: file Excel có mật khẩu hoặc dạng .xls cũ — mở bằng Excel rồi lưu lại dạng .xlsx (không mật khẩu)`;
  }
  return `"${name}" không phải file Excel: đuôi .xlsx nhưng nội dung không phải file Excel (.xlsx)`;
}

// Số file List (Excel) và tổng dung lượng đã có trong thư mục một lượt tải lên (gồm cả file .part-* đang ghi dở của lần
// tải song song), trừ các tên trong `except` (file cùng tên sẽ bị thay; file tạm của chính lần tải này).
function batchUsage(dir, except) {
  const skip = new Set(except.map((n) => n.toLowerCase()));
  let count = 0;
  let bytes = 0;
  for (const n of readdirSafe(dir)) {
    if (skip.has(n.toLowerCase())) continue;
    try {
      const st = fs.statSync(path.join(dir, n));
      if (!st.isFile()) continue;
      if (LIST_FILE_RE.test(n)) count++;
      bytes += st.size;
    } catch {}
  }
  return { count, bytes };
}

// Thư mục rỗng (lượt tải lên bị từ chối ngay file đầu) thì xoá; còn file thì rmdir báo lỗi và giữ nguyên.
function removeIfEmpty(dir) {
  try {
    fs.rmdirSync(dir);
  } catch {}
}

// Giải base64 theo luồng (?enc=b64): giữ phần dư chưa đủ 4 ký tự cho khúc sau.
function base64Decoder() {
  let rest = '';
  return new Transform({
    transform(chunk, _enc, cb) {
      const s = rest + chunk.toString('latin1').replace(/[^A-Za-z0-9+/=]/g, '');
      const cut = s.length - (s.length % 4);
      rest = s.slice(cut);
      cb(null, Buffer.from(s.slice(0, cut), 'base64'));
    },
    flush(cb) {
      cb(null, Buffer.from(rest, 'base64'));
    },
  });
}

// Body là nội dung file thô; ?enc=b64: body là base64 của file — tường lửa của zrok đôi khi chặn nhầm (403) dữ liệu nhị
// phân thô (như tải file của chat, server.mjs).
async function saveUpload(req, url) {
  const batch = url.searchParams.get('batch') || '';
  const name = url.searchParams.get('name') || '';
  if (!BATCH_RE.test(batch)) throw httpError(400, 'Mã lượt tải lên không hợp lệ');
  const bad = checkUploadName(name);
  if (bad) throw httpError(400, bad);
  const owner = ownerKey(req.user);
  const busy = activeRunOf(owner);
  if (busy) throw busyError(busy);

  const dir = uploadDir(owner, batch);
  const dest = path.join(dir, name);
  if (path.dirname(dest) !== dir) throw httpError(400, 'Tên file không hợp lệ');
  // Giới hạn của một lượt tải lên: số file và tổng dung lượng; mỗi file tối đa limits.maxUpload.
  const tooMany = () => httpError(413, `Một lần tải lên tối đa ${limits.maxBatchFiles} file`);
  const before = batchUsage(dir, [name]);
  if (before.count >= limits.maxBatchFiles) throw tooMany();
  const room = Math.min(limits.maxUpload, limits.maxBatchBytes - before.bytes);
  const tooBig = () => (room < limits.maxUpload
    ? httpError(413, `Tổng dung lượng một lần tải lên tối đa ${mb(limits.maxBatchBytes)} MB`)
    : httpError(413, `File quá lớn (tối đa ${mb(limits.maxUpload)} MB)`));
  const b64 = url.searchParams.get('enc') === 'b64';
  // base64: 4 ký tự = 3 byte, phần đệm 「=」 bớt tối đa 2 byte.
  const length = Number(req.headers['content-length']);
  if (room <= 0 || (b64 ? Math.floor(length / 4) * 3 - 2 : length) > room) throw tooBig();

  const isNewBatch = !fs.existsSync(dir);
  fs.mkdirSync(dir, { recursive: true });
  if (isNewBatch) sweepUploads();
  // Ghi ra file tạm rồi mới đổi tên: lỗi giữa chừng không để lại file dở mang tên thật.
  const tmp = `${dest}.part-${randomBytes(4).toString('hex')}`;
  const fail = (err) => {
    fs.rmSync(tmp, { force: true });
    removeIfEmpty(dir);
    return err;
  };
  let size = 0;
  let head = Buffer.alloc(0);
  const counter = new Transform({
    transform(chunk, _enc, cb) {
      size += chunk.length;
      if (size > room) return cb(tooBig());
      if (head.length < 1024) head = Buffer.concat([head, chunk.subarray(0, 1024 - head.length)]);
      cb(null, chunk);
    },
  });
  try {
    await pipeline(req, ...(b64 ? [base64Decoder()] : []), counter, fs.createWriteStream(tmp));
  } catch (err) {
    throw fail(err.status ? err : httpError(400, `Tải file lỗi: ${err.message}`));
  }
  const badHead = checkUploadHead(name, head);
  if (badHead) throw fail(httpError(400, badHead));
  // Kiểm tra lại sau khi ghi xong: lần tải song song vào cùng lượt có thể đã thêm file trong lúc ghi.
  const after = batchUsage(dir, [name, path.basename(tmp)]);
  if (after.count >= limits.maxBatchFiles) throw fail(tooMany());
  if (after.bytes + size > limits.maxBatchBytes) throw fail(httpError(413, `Tổng dung lượng một lần tải lên tối đa ${mb(limits.maxBatchBytes)} MB`));
  fs.renameSync(tmp, dest);
  return { name, size, batch };
}

// File List (Excel .xlsx) của một lượt tải lên của chính người gọi.
function batchFiles(owner, batch) {
  const dir = uploadDir(owner, batch);
  return readdirSafe(dir)
    .filter((n) => LIST_FILE_RE.test(n) && !checkUploadName(n))
    .map((n) => path.join(dir, n))
    .filter((f) => {
      try {
        return fs.statSync(f).isFile();
      } catch {
        return false;
      }
    })
    .sort();
}

const dropBatch = (owner, batch) => fs.rm(uploadDir(owner, batch), { recursive: true, force: true }, () => {});

// Thời điểm sửa mới nhất của thư mục và các file trong đó (file đang ghi dở cũng làm mới).
function newestMtime(dir) {
  let t = 0;
  for (const p of [dir, ...readdirSafe(dir).map((n) => path.join(dir, n))]) {
    try {
      t = Math.max(t, fs.statSync(p).mtimeMs);
    } catch {}
  }
  return t;
}

// Dọn file tải lên bị bỏ lại (tải dở, lượt chạy bị từ chối, server tắt giữa chừng): lượt tải lên không có lượt
// chờ / chạy nào dùng và không đổi quá limits.uploadTtlMs thì xoá cả thư mục. Lượt chạy xong tự xoá file của mình.
function sweepUploads() {
  const inUse = new Set(activeRuns().filter((r) => r.batch).map((r) => uploadDir(r.owner, r.batch)));
  const now = Date.now();
  for (const owner of readdirSafe(uploadsRoot())) {
    const ownerDir = path.join(uploadsRoot(), owner);
    for (const batch of readdirSafe(ownerDir)) {
      const dir = path.join(ownerDir, batch);
      if (inUse.has(dir) || now - newestMtime(dir) <= limits.uploadTtlMs) continue;
      fs.rmSync(dir, { recursive: true, force: true });
    }
    removeIfEmpty(ownerDir);
  }
}

// ---------- lượt chạy ----------

function newRunId() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, '0');
  const ms = String(d.getMilliseconds()).padStart(3, '0');
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}-${ms}-${randomBytes(2).toString('hex')}`;
}

// group = nhóm thư mục kết quả (`excel`; lượt cũ: 号); issue = 号 nội bộ exe ghi ở result.json (lượt mới: '' tới khi exe
// xong); label = セール指定コード (nhãn của lượt).
// stores: cửa hàng đọc của lượt (list-alloc-stores.mjs `runSelection`: { total, read, excluded: [{ code, name, edition }] }),
// storeTable: bảng cửa hàng của lượt (stores.json trong thư mục kết quả) exe đọc.
const META_KEYS = ['id', 'group', 'mode', 'issue', 'label', 'owner', 'ownerName', 'batch', 'files', 'status', 'error', 'exitCode', 'stderrTail', 'createdAt', 'startedAt', 'finishedAt', 'review', 'stores', 'storeTable'];
function writeMeta(run) {
  try {
    fs.writeFileSync(path.join(run.outDir, 'run.json'), JSON.stringify(Object.fromEntries(META_KEYS.map((k) => [k, run[k] ?? null])), null, 2));
  } catch (err) {
    console.error('Không ghi được run.json của list-alloc:', err?.message || err);
  }
}

function readJsonFile(file) {
  try {
    // Bỏ BOM nếu có.
    return JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));
  } catch {
    return null;
  }
}

// v1 (3 bản, `patterns`) — kết quả cũ trong lịch sử; v2 (差分リスト một bảng chung, `schema` 2, `sections`; v2b thêm
// `editions` = 3 bản bên cạnh bảng chung, không bắt buộc).
const isV2 = (r) => !!r && typeof r === 'object' && Number(r.schema) >= 2 && Array.isArray(r.sections);
const validResult = (r) => !!r && typeof r === 'object' && (Array.isArray(r.patterns) || isV2(r));

function prune() {
  const finished = [...runs.values()].filter((r) => !ACTIVE.has(r.status));
  for (const r of finished.slice(0, Math.max(0, finished.length - limits.keepInMemory))) runs.delete(r.id);
}

// Mỗi nhóm thư mục kết quả (`excel`; thư mục 号 cũ) chỉ giữ limits.keepResults thư mục mới nhất; không xoá lượt đang chờ /
// chạy và lượt còn trong lịch sử (phiên) của ai đó. runId bắt đầu bằng ngày giờ nên xếp theo tên là theo thời gian.
function pruneResults(group) {
  const dir = path.join(resultsRoot(), group);
  const ids = readdirSafe(dir).filter((n) => RUN_RE.test(n)).sort().reverse();
  if (ids.length <= limits.keepResults) return;
  const keep = new Set(ids.slice(0, limits.keepResults));
  for (const r of activeRuns()) if (r.group === group) keep.add(r.id);
  // Lượt còn nằm trong lịch sử (phiên) của ai đó: giữ để mở lại phiên vẫn thấy kết quả; xoá phiên thì lượt được dọn.
  for (const id of sessionRunIds()) keep.add(id);
  for (const id of ids) {
    if (keep.has(id)) continue;
    fs.rmSync(path.join(dir, id), { recursive: true, force: true });
    runs.delete(id);
  }
}

// run.json của một lượt trong nhóm `group` trên đĩa (chưa đọc kết quả). Lượt cũ (thư mục 号): 号 = tên thư mục. Lượt ghi
// là đang chờ / chạy mà không còn trong bộ nhớ nghĩa là server đã khởi động lại giữa chừng: báo lỗi, không treo ở
// "đang chạy".
function readMeta(group, id) {
  const outDir = path.join(resultsRoot(), group, id);
  const meta = readJsonFile(path.join(outDir, 'run.json'));
  if (!meta) return null;
  const issue = ISSUE_RE.test(group) ? group : typeof meta.issue === 'string' ? meta.issue : '';
  const label = typeof meta.label === 'string' ? meta.label : '';
  const run = { ...meta, id, group, issue, label, outDir, position: 0, result: null };
  if (run.status === 'reviewing') {
    // Chương trình đã chia xong (result.json là kết quả của chương trình), chỉ phần Claude review bị dừng.
    run.status = 'done';
    run.review = { ...(run.review ?? {}), status: 'error', error: 'Server đã khởi động lại khi Claude đang review: đây là kết quả của chương trình, chưa review' };
  } else if (ACTIVE.has(run.status)) {
    run.status = 'error';
    run.error = 'Server đã khởi động lại khi lượt này đang chạy';
  }
  return run;
}

// Lượt không còn trong bộ nhớ (server khởi động lại, hoặc đã bỏ bớt): đọc lại từ đĩa.
function loadRun(id) {
  if (!RUN_RE.test(id)) return null;
  for (const group of resultGroups()) {
    const run = readMeta(group, id);
    if (!run) continue;
    if (run.status === 'done') {
      run.result = readJsonFile(path.join(run.outDir, 'result.json'));
      if (!validResult(run.result)) {
        run.status = 'error';
        run.error = 'Không đọc được result.json của lượt này';
      }
    }
    runs.set(id, run);
    prune();
    return run;
  }
  return null;
}

const findRun = (id) => runs.get(id) ?? loadRun(id);

// Lượt của chính người gọi (như phiên: chỉ chủ lượt xem được kết quả, file đính kèm và Excel); không có hoặc của người
// khác → null (route trả 404, không cho biết lượt có tồn tại).
function ownRun(user, id) {
  const run = findRun(id);
  return run && run.owner === ownerKey(user) ? run : null;
}

// Thông tin chung của một lượt, không kèm kết quả (danh sách lịch sử chỉ cần phần này).
// issue: lượt cũ = 号 của lượt (bong bóng hiện 「1107号」); lượt mới = 号 nội bộ của exe ('' khi chưa xong). label:
// セール指定コード của lượt mới (bong bóng hiện 「３６土」); lượt cũ = ''.
function brief(run) {
  return {
    id: run.id,
    mode: modeOf(run.mode),
    issue: run.issue ?? '',
    label: run.label ?? '',
    status: run.status,
    position: run.position ?? 0,
    error: run.error ?? null,
    files: run.files ?? [],
    createdAt: run.createdAt ?? null,
    startedAt: run.startedAt ?? null,
    finishedAt: run.finishedAt ?? null,
    review: run.review ?? null,
    stores: run.stores ?? null,
  };
}

// Mã từng thuộc một bản nhưng số mới nhất không còn cửa hàng nào của 3 bản (không hiện ở bảng nào, không vào 削除):
// lấy `vanished` của result.json ({no, name} như unread_grid) nếu exe ghi, không thì từ dòng 「Lưu ý: N mã … không hiện ở đâu …: uid, uid」 exe in
// ra stderr (review 2026-10-27: trước đây người dùng không thấy). Trả danh sách mã để hiện, rỗng nếu không có.
// Kết quả v2 (một bảng chung, mọi mã đều có đúng một dòng) không còn mã 「biến mất」: luôn rỗng, không đọc stderr.
const VANISHED_RE = /^Lưu ý: \d+ mã từng thuộc một bản[^\r\n]*không hiện ở đâu[^\r\n]*?: ([^\r\n]+)$/m;
function vanishedOf(run) {
  if (isV2(run.result)) return [];
  const listed = run.result?.vanished;
  if (Array.isArray(listed)) {
    return listed.map((u) => (typeof u === 'string' ? u : `${u?.no || u?.uid || ''} ${u?.name || ''}`.trim())).filter(Boolean);
  }
  const m = String(run.stderrTail ?? '').match(VANISHED_RE);
  return m ? m[1].split(/,\s*/).map((s) => s.trim()).filter(Boolean) : [];
}

// Lượt kèm kết quả (chỉ chủ lượt xem: `ownRun`). Kết quả chỉ tính trên file đính kèm của chính lượt nên không bao giờ
// 「cũ」 (không còn trường stale).
function view(run) {
  const done = run.status === 'done';
  return {
    ...brief(run),
    vanished: done ? vanishedOf(run) : [],
    result: done ? run.result : null,
  };
}

// Các lượt của chính người gọi trên đĩa (mọi nhóm: `excel` và thư mục 号 cũ): `limit` lượt mới nhất, xếp cũ → mới (mới
// nhất ở cuối). Chỉ đọc run.json.
function ownRuns(user, limit) {
  const owner = ownerKey(user);
  const entries = [];
  for (const group of resultGroups()) {
    for (const id of readdirSafe(path.join(resultsRoot(), group))) if (RUN_RE.test(id)) entries.push([id, group]);
  }
  // runId bắt đầu bằng ngày giờ nên xếp theo tên là theo thời gian: đọc từ mới tới cũ, đủ `limit` lượt thì dừng.
  entries.sort((a, b) => (a[0] < b[0] ? 1 : a[0] > b[0] ? -1 : 0));
  const out = [];
  for (const [id, group] of entries) {
    if (out.length >= limit) break;
    const run = runs.get(id) ?? readMeta(group, id);
    if (run?.owner === owner) out.push(run);
  }
  return out.reverse();
}

// Lịch sử lượt chạy của chính người gọi (trang dạng chat), không kèm kết quả: màn hình tải kết quả từng lượt xong qua
// GET /runs/:id khi cần.
const listRuns = (user, limit) => ownRuns(user, limit).map(brief);

// ---------- lịch sử dạng chat: phiên (「Lượt mới」) ----------

// Phiên: { id, title, mode, createdAt, updatedAt, runs: [{ id, group, issue, label, files, createdAt }] } (`mode`
// 'analysis' = phiên của リスト分析; không có = 振り分け). Lưu cả nhãn / 号 /
// file / giờ của mỗi lượt để vẫn hiện được bong bóng người dùng khi kết quả của lượt đã bị dọn. Dòng của lượt cũ (trước
// v4) không có `group`: thư mục kết quả của lượt là thư mục 号 (`issue`).
function readSession(owner, id) {
  if (!SESSION_RE.test(id)) return null;
  const s = readJsonFile(path.join(sessionDir(owner), `${id}.json`));
  return s && s.id === id && Array.isArray(s.runs) ? s : null;
}

function writeSession(owner, s) {
  const dir = sessionDir(owner);
  fs.mkdirSync(dir, { recursive: true });
  writeJson(path.join(dir, `${s.id}.json`), s);
}

// Ghi JSON qua file tạm rồi đổi tên (phiên).
function writeJson(file, value) {
  const json = JSON.stringify(value, null, 2);
  const tmp = `${file}.tmp-${randomBytes(3).toString('hex')}`;
  fs.writeFileSync(tmp, json);
  try {
    fs.renameSync(tmp, file);
  } catch {
    // OneDrive / phần mềm diệt virus có thể đang khoá file đích: ghi thẳng (như store.mjs của chat).
    fs.writeFileSync(file, json);
    fs.rmSync(tmp, { force: true });
  }
}

// Nhóm thư mục kết quả của một dòng trong phiên (`excel`, hoặc 号 của dòng cũ); dòng hỏng → ''.
function entryGroup(e) {
  const group = String(e?.group ?? e?.issue ?? '');
  return isGroup(group) ? group : '';
}

// Mọi mã lượt chạy đang nằm trong lịch sử của mọi người (pruneResults giữ các lượt này).
function sessionRunIds() {
  const ids = new Set();
  for (const owner of readdirSafe(sessionsRoot())) {
    for (const name of readdirSafe(sessionDir(owner))) {
      if (!name.endsWith('.json')) continue;
      for (const e of readJsonFile(path.join(sessionDir(owner), name))?.runs ?? []) if (RUN_RE.test(e?.id ?? '')) ids.add(e.id);
    }
  }
  return ids;
}

// Tên của lượt trong tiêu đề phiên: nhãn (セール指定コード); lượt mới chưa có nhãn: 「Excel」; lượt cũ: 「<号>号」.
const runName = (run) => run.label || (run.issue && run.group !== EXCEL_GROUP ? `${run.issue}号` : 'Excel');

// Tiêu đề tự đặt: lượt Excel → tên các file Excel tải lên, bỏ đuôi .xlsx: 「３６土6510102213 1 · ３６土6510103012 1」
// (người dùng 2026-11-05); lượt cũ (theo 号) / không có file: 「３６土 · 2 file · 02/11 09:31」 (giờ máy chủ).
function sessionTitle(run) {
  const names = run.group === EXCEL_GROUP ? (run.files ?? []).map((f) => String(f).replace(/\.xlsx$/i, '')).filter(Boolean) : [];
  if (names.length) return names.join(' · ').slice(0, TITLE_MAX);
  const d = new Date(run.createdAt ?? Date.now());
  const p = (n) => String(n).padStart(2, '0');
  return `${runName(run)} · ${run.files?.length ?? 0} file · ${p(d.getDate())}/${p(d.getMonth() + 1)} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

const sessionEntry = (run) => ({ id: run.id, group: run.group, issue: run.issue ?? '', label: run.label ?? '', files: run.files ?? [], createdAt: run.createdAt ?? null });

function newSession(runList) {
  const now = new Date().toISOString();
  return {
    id: randomUUID(),
    title: sessionTitle(runList[0]),
    ...(modeOf(runList[0].mode) ? { mode: ANALYSIS } : {}),
    createdAt: runList[0].createdAt ?? now,
    updatedAt: runList.at(-1).createdAt ?? now,
    runs: runList.map(sessionEntry),
  };
}

// Một dòng của danh sách lịch sử ở thanh bên: không kèm các lượt (chỉ số lượt, nhãn của các lượt mới và 号 của các lượt
// cũ — 号 nội bộ của lượt mới không hiện).
const sessionSummary = (s) => ({
  id: s.id,
  title: s.title,
  mode: modeOf(s.mode),
  createdAt: s.createdAt,
  updatedAt: s.updatedAt,
  runs: s.runs.length,
  labels: [...new Set(s.runs.map((e) => e?.label).filter((x) => typeof x === 'string' && x))],
  issues: [...new Set(s.runs.filter((e) => ISSUE_RE.test(entryGroup(e))).map((e) => e.issue))],
});

// Lần đầu người dùng mở lịch sử (chưa có thư mục phiên): gộp các lượt chạy có từ trước khi có lịch sử (trang 「Các lượt
// trước」 cũ là một hội thoại liền) thành một phiên, để không mất lượt cũ.
function migrateLegacyRuns(user) {
  const owner = ownerKey(user);
  if (fs.existsSync(sessionDir(owner))) return;
  const legacy = ownRuns(user, limits.historyMax);
  fs.mkdirSync(sessionDir(owner), { recursive: true });
  if (legacy.length) writeSession(owner, newSession(legacy));
}

// Lịch sử của chính người gọi ở một trang (`mode`: リスト分析 / 振り分け), mới cập nhật trước (như danh sách hội thoại
// của chat).
function listSessions(user, mode = '') {
  migrateLegacyRuns(user);
  const owner = ownerKey(user);
  return readdirSafe(sessionDir(owner))
    .filter((n) => n.endsWith('.json'))
    .map((n) => readSession(owner, n.slice(0, -5)))
    .filter((s) => s && modeOf(s.mode) === modeOf(mode))
    .sort((a, b) => String(b.updatedAt).localeCompare(String(a.updatedAt)))
    .map(sessionSummary);
}

// Phiên của chính người gọi; mã sai dạng → 400, không có / của người khác → 404 (không cho biết phiên có tồn tại).
function sessionOf(user, id) {
  if (!SESSION_RE.test(String(id ?? ''))) throw httpError(400, 'Mã lịch sử không hợp lệ');
  const s = readSession(ownerKey(user), id);
  if (!s) throw httpError(404, 'Không tìm thấy lịch sử này');
  return s;
}

// Phiên kèm các lượt (thông tin chung, không kèm kết quả: màn hình tải kết quả từng lượt qua GET /runs/:id). Lượt có kết
// quả đã bị dọn: status 'gone', vẫn có nhãn / 号 / file để hiện bong bóng người dùng.
function sessionView(user, s) {
  const owner = ownerKey(user);
  const text = (v) => (typeof v === 'string' ? v : '');
  const turns = s.runs.map((e) => {
    const group = entryGroup(e);
    const run = RUN_RE.test(String(e?.id)) && group ? runs.get(e.id) ?? readMeta(group, e.id) : null;
    if (run && run.owner === owner) return brief(run);
    return { id: e?.id ?? null, issue: text(e?.issue), label: text(e?.label), status: 'gone', position: 0, error: null, files: e?.files ?? [], createdAt: e?.createdAt ?? null, startedAt: null, finishedAt: null };
  });
  return { ...sessionSummary(s), runs: turns };
}

// Ghi lượt vừa tạo vào phiên đang mở (`sessionId`) hoặc vào phiên mới (lượt đầu của 「Lượt mới」). Lượt nhớ phiên của nó
// (`run.session`) để ghi nhãn mới khi exe xong (`syncSession`).
function attachRun(user, sessionId, run) {
  const owner = ownerKey(user);
  const s = sessionId ? readSession(owner, sessionId) : null;
  if (!s) {
    const created = newSession([run]);
    writeSession(owner, created);
    run.session = created.id;
    return created;
  }
  // Tiêu đề còn là tên tự đặt theo lượt trước (người dùng chưa đổi tên): đổi theo file của lượt mới.
  if (s.title === sessionTitle(s.runs.at(-1) ?? {})) s.title = sessionTitle(run);
  s.runs.push(sessionEntry(run));
  s.updatedAt = run.createdAt ?? new Date().toISOString();
  writeSession(owner, s);
  run.session = s.id;
  return s;
}

// Exe xong: ghi 号 nội bộ / nhãn (セール指定コード) mới của lượt vào dòng của lượt trong phiên (bong bóng của lượt đã bị dọn
// vẫn hiện nhãn); tiêu đề tự đặt theo lượt này (lượt đầu của phiên, chưa đổi tên) đổi theo nhãn mới. Phiên đã xoá thì
// thôi; lỗi ghi không làm hỏng lượt.
function syncSession(run) {
  if (!run.session) return;
  try {
    const s = readSession(run.owner, run.session);
    const e = s?.runs.find((x) => x?.id === run.id);
    if (!e || (e.issue === run.issue && e.label === run.label)) return;
    if (s.runs[0] === e && s.title === sessionTitle({ ...run, issue: e.issue, label: e.label })) s.title = sessionTitle(run);
    e.issue = run.issue;
    e.label = run.label;
    writeSession(run.owner, s);
  } catch (err) {
    console.error('Không ghi được lịch sử của list-alloc:', err?.message || err);
  }
}

function renameSession(user, id, body) {
  const s = sessionOf(user, id);
  const title = typeof body?.title === 'string' ? body.title.trim() : '';
  if (!title) throw httpError(400, 'Tên lịch sử không được để trống');
  s.title = title.slice(0, TITLE_MAX);
  writeSession(ownerKey(user), s);
  return sessionSummary(s);
}

// Xoá phiên: chỉ xoá lịch sử (file phiên). Lượt đang chờ / chạy không bị đụng; thư mục kết quả của các lượt trong phiên
// được pruneResults dọn dần như lượt thường.
function deleteSession(user, id) {
  sessionOf(user, id);
  fs.rmSync(path.join(sessionDir(ownerKey(user)), `${id}.json`), { force: true });
}

// Lỗi hiện cho người dùng: thay đường dẫn tuyệt đối của máy chủ (dữ liệu web-ui — gồm file tải lên và thư mục kết quả —,
// thư mục flyer-check) bằng nhãn ngắn. stderr đầy đủ vẫn nằm trong run.json.
function shortPaths(message) {
  let s = String(message);
  const roots = [[paths.dataDir, '<data>'], [paths.projectRoot, '<flyer-check>']]
    .filter(([dir]) => dir)
    .map(([dir, label]) => [path.resolve(dir), label])
    .sort((a, b) => b[0].length - a[0].length);
  for (const [dir, label] of roots) {
    const re = new RegExp(dir.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\\\\|\//g, '[\\\\/]'), 'gi');
    s = s.replace(re, label);
  }
  return s;
}

// Môi trường cho exe: bỏ FLYER_CHECK_STORE (kho của hệ thống kiểm tờ rơi). Lượt của trang này không bao giờ dùng kho đó;
// bỏ biến để exe không thể đọc / ghi nhầm kho đó. Windows không phân biệt hoa thường tên biến.
// (File Excel không đọc qua ODL nên không còn thư mục cache ODL riêng của lượt như khi còn nhận List PDF.)
// `extra`: biến đặt thêm cho lần chạy (bảng cửa hàng của lượt: FLYER_CHECK_LIST_ALLOC_STORES), thay biến cùng tên (không
// phân biệt hoa thường) đang có.
function exeEnv(extra = {}) {
  const env = { ...process.env };
  const drop = new Set(['FLYER_CHECK_STORE', ...Object.keys(extra).map((k) => k.toUpperCase())]);
  for (const k of Object.keys(env)) if (drop.has(k.toUpperCase())) delete env[k];
  return { ...env, ...extra };
}

// Biến môi trường của exe cho một lượt: bảng cửa hàng của lượt (cửa hàng bỏ tích → not_in_use) nếu có.
const runEnv = (run) => (run.storeTable ? { FLYER_CHECK_LIST_ALLOC_STORES: run.storeTable } : {});

// Chạy exe trực tiếp (không qua shell, tham số dạng mảng), cwd = thư mục flyer-check.
function runExe(args, extraEnv = {}) {
  return new Promise((resolve) => {
    const [cmd, argv] = exeCommand(args);
    const out = [];
    let outLen = 0;
    let errBuf = Buffer.alloc(0);
    let timedOut = false;
    let settled = false;
    let timer = null;
    const finish = (r) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve({ ...r, timedOut, stdout: Buffer.concat(out).toString('utf8'), stderr: errBuf.toString('utf8') });
    };
    let child;
    try {
      child = spawn(cmd, argv, { cwd: paths.projectRoot, env: exeEnv(extraEnv), windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (err) {
      return resolve({ code: null, spawnError: err, timedOut, stdout: '', stderr: '' });
    }
    timer = setTimeout(() => {
      timedOut = true;
      child.kill();
    }, limits.runTimeoutMs);
    child.stdout.on('data', (c) => {
      if (outLen < STDOUT_MAX) {
        out.push(c);
        outLen += c.length;
      }
    });
    child.stderr.on('data', (c) => {
      errBuf = Buffer.concat([errBuf, c]);
      if (errBuf.length > STDERR_TAIL * 4) errBuf = errBuf.subarray(errBuf.length - STDERR_TAIL * 4);
    });
    child.on('error', (err) => finish({ code: null, spawnError: err }));
    child.on('close', (code) => finish({ code }));
  });
}

const lastLines = (s, n = 6) => String(s).trim().split(/\r?\n/).slice(-n).join('\n');

// stdout của `--json`: cả khối là JSON; phòng khi exe in thêm dòng khác thì lấy dòng JSON cuối cùng.
function parseStdout(s) {
  const text = String(s).trim();
  for (const part of [text, ...text.split(/\r?\n/).filter((l) => l.trim().startsWith('{')).reverse()]) {
    try {
      return JSON.parse(part);
    } catch {}
  }
  return null;
}

// Lấy khoá exe dùng chung với job chat (mọi lần chạy flyer-check.exe xếp một hàng), chạy exe trên các file Excel đính kèm
// của lượt (`--list-file`, không `--issue`: exe tự lấy ngày 1 của 日替 từ các file), đọc result.json. Lỗi nào cũng ghi vào
// run. Exe xong: 号 nội bộ của lượt = `result.issue` (có thể rỗng), nhãn = `result.sale_code` (セール指定コード) nếu có.
// Xong (kể cả lỗi / huỷ) thì xoá file tải lên của lượt: mỗi lượt chỉ giữ result.json + file Excel (và run.json) trong thư
// mục kết quả; muốn tính lại thì đính kèm lại file.
async function execute(run, files) {
  let release = null;
  try {
    release = await exeLock.acquire(`list-alloc:${run.id}`, { onWait: (n) => { run.position = n; }, signal: run.abort.signal });
    if (run.cancelRequested) throw new Error('Đã huỷ');
    run.status = 'running';
    run.position = 0;
    run.startedAt = new Date().toISOString();
    writeMeta(run);
    const analysis = modeOf(run.mode) === ANALYSIS;
    const args = ['--output-dir', run.outDir, 'list-alloc', ...(analysis ? ['--analyze'] : []), ...files.flatMap((f) => ['--list-file', f]), '--json'];
    const r = await runExe(args, runEnv(run));
    run.exitCode = r.code;
    run.stderrTail = r.stderr ? r.stderr.slice(-STDERR_TAIL) : null;
    if (r.spawnError) throw new Error(`Không chạy được flyer-check.exe: ${r.spawnError.message}`);
    if (r.timedOut) throw new Error(`flyer-check.exe chạy quá ${Math.round(limits.runTimeoutMs / 60000)} phút, đã dừng`);
    const printed = parseStdout(r.stdout);
    if (r.code !== 0) {
      throw new Error(printed?.error || lastLines(r.stderr) || `flyer-check.exe kết thúc với mã ${r.code}`);
    }
    const resultFile = path.join(run.outDir, 'result.json');
    let result = readJsonFile(resultFile);
    if (!validResult(result) && validResult(printed)) {
      result = printed;
      fs.writeFileSync(resultFile, JSON.stringify(result, null, 2));
    }
    if (!validResult(result)) throw new Error('flyer-check.exe không trả về kết quả hợp lệ (result.json)');
    run.result = result;
    run.issue = typeof result.issue === 'string' ? result.issue : '';
    const sale = typeof result.sale_code === 'string' ? result.sale_code.trim() : '';
    if (sale) run.label = sale;
    // Claude review không dùng exe: trả khoá exe ngay cho job chat và lượt khác.
    release();
    release = null;
    // リスト分析 không có gì để so: không Claude review.
    if (limits.review && !analysis) await review(run, resultFile);
    run.status = 'done';
  } catch (err) {
    if (run.cancelRequested) {
      run.status = 'cancelled';
      run.error = null;
    } else {
      run.status = 'error';
      run.error = shortPaths(err?.message || String(err));
    }
  } finally {
    release?.();
    run.position = 0;
    run.finishedAt = new Date().toISOString();
    writeMeta(run);
    syncSession(run);
    if (run.batch) dropBatch(run.owner, run.batch);
    prune();
    pruneResults(run.group);
    sweepUploads();
  }
}

// Claude review (list-alloc-review.mjs): giữ kết quả chương trình ở result.program.json, áp phần Claude sửa vào
// result.json (bảng chung, rồi lan sang dòng cùng mã của 3 bản `editions`) rồi dựng lại file Excel bằng exe
// (`list-alloc-xlsx`, dựng lại mọi sheet: bảng chung, 3 bản, DPT分類まとめ). Review lỗi thì giữ nguyên kết quả của
// chương trình; lỗi nằm ở run.review, lượt vẫn xong.
async function review(run, resultFile) {
  run.status = 'reviewing';
  run.review = { status: 'running', done: 0, total: 0, model: reviewSettings.model ?? null };
  writeMeta(run);
  try {
    fs.copyFileSync(resultFile, path.join(run.outDir, 'result.program.json'));
    const out = await reviewResult({
      result: run.result,
      input: readJsonFile(path.join(run.outDir, 'review-input.json')),
      signal: run.abort.signal,
      onProgress: (done, total) => {
        run.review = { ...run.review, done, total };
      },
    });
    run.review = { ...out.review, done: out.review.chunks, total: out.review.chunks };
    if (out.review.status === 'done' && out.review.edits > 0) {
      const reviewed = { ...out.result, review: { edits: out.review.edits, removed: out.review.removed, model: out.review.model } };
      fs.writeFileSync(resultFile, JSON.stringify(reviewed, null, 2));
      run.result = reviewed;
      const r = await runExe(['list-alloc-xlsx', '--result', resultFile], runEnv(run));
      if (r.code !== 0) run.review.xlsxError = shortPaths(lastLines(r.stdout || r.stderr) || `flyer-check.exe kết thúc với mã ${r.code}`);
    }
  } catch (err) {
    run.review = { ...run.review, status: 'error', error: shortPaths(err?.message || String(err)) };
  }
  writeMeta(run);
}

// Nhãn client gửi (セール指定コード đọc được trong file Excel): chuỗi ≤ LABEL_MAX ký tự, không ký tự điều khiển / dấu thư
// mục; sai → '' (bỏ, không lỗi). Exe xong thì `sale_code` của kết quả thay nhãn này.
function cleanLabel(value) {
  const s = typeof value === 'string' ? value.trim() : '';
  return s && s.length <= LABEL_MAX && !LABEL_BAD_RE.test(s) ? s : '';
}

// body: { batch, session?, label?, mode?, stores? } (stores: cửa hàng bỏ tích, list-alloc-stores.mjs) — `issue` / `listDb` của client cũ bỏ qua (không còn 号, không còn List đã
// lưu); mode 'analysis' = リスト分析 (đúng một file Excel).
function startRun(user, body) {
  const owner = ownerKey(user);
  const mode = modeOf(body?.mode);
  // Lượt nào cũng phải có lượt tải lên (file Excel đính kèm).
  const batch = body?.batch == null ? '' : String(body.batch);
  if (!batch) throw httpError(400, 'Hãy đính kèm file List Excel (.xlsx) rồi gửi');
  if (!BATCH_RE.test(batch)) throw httpError(400, 'Mã lượt tải lên không hợp lệ');
  const busy = activeRunOf(owner);
  if (busy) {
    // Lượt tải lên này không chạy được: client tạo lượt tải lên mới mỗi lần bấm Chạy nên bỏ luôn.
    dropBatch(owner, batch);
    throw busyError(busy);
  }
  const files = batchFiles(owner, batch);
  if (!files.length) throw httpError(400, 'Không thấy file List đã tải lên của lượt này');
  if (mode && files.length !== 1) {
    dropBatch(owner, batch);
    throw httpError(400, 'リスト分析 chỉ nhận đúng 1 file List Excel (.xlsx)');
  }
  // Cửa hàng đọc của lượt (người dùng 2026-11-27): lựa chọn client gửi (`stores`: { excluded, version }) hoặc lựa chọn đang
  // lưu. Lựa chọn vừa bị người khác đổi → 409, client tải lại.
  let selection;
  try {
    selection = runSelection(body?.stores);
  } catch (err) {
    dropBatch(owner, batch);
    throw err;
  }
  const id = newRunId();
  const outDir = path.join(resultsRoot(), EXCEL_GROUP, id);
  fs.mkdirSync(outDir, { recursive: true });
  const storeTable = selection ? writeRunTable(outDir, selection) : null;
  const run = {
    id, group: EXCEL_GROUP, mode, issue: '', label: cleanLabel(body?.label), owner, ownerName: user?.displayName || user?.username || '', batch, files: files.map((f) => path.basename(f)),
    status: 'queued', position: 0, error: null, exitCode: null, stderrTail: null, createdAt: new Date().toISOString(), startedAt: null, finishedAt: null, outDir, result: null,
    stores: selection?.snapshot ?? null, storeTable,
    abort: new AbortController(), cancelRequested: false,
  };
  runs.set(id, run);
  writeMeta(run);
  execute(run, files);
  return run;
}

// Huỷ lượt đang chờ của chính mình (lượt đang chạy thì không: exe đang đọc List / ghi result.json và Excel, dừng giữa
// chừng để lại kết quả dở).
function cancelRun(user, id) {
  const run = findRun(id);
  if (!run) throw httpError(404, 'Không tìm thấy lượt chạy');
  if (run.owner !== ownerKey(user)) throw httpError(403, 'Chỉ người chạy mới huỷ được lượt này');
  if (run.status !== 'queued') throw httpError(409, 'Lượt này đã bắt đầu chạy hoặc đã xong, không huỷ được');
  run.cancelRequested = true;
  run.status = 'cancelled';
  run.position = 0;
  run.abort?.abort();
  return run;
}

// File Excel của lượt đã xong: đúng tên exe ghi trong result.json, nằm trong thư mục của lượt.
function xlsxOf(run) {
  if (run?.status !== 'done') return null;
  const name = path.basename(String(run.result?.xlsx ?? ''));
  if (name && /\.xlsx$/i.test(name)) {
    const file = path.join(run.outDir, name);
    if (fs.existsSync(file)) return file;
  }
  const any = readdirSafe(run.outDir).find((n) => /\.xlsx$/i.test(n));
  return any ? path.join(run.outDir, any) : null;
}

// Route cho server.mjs (nhận hàm tiện ích của server để không phải import vòng).
export function listAllocRoutes({ sendJson, readJson, serveFile }) {
  return [
    // Body là nội dung file thô; ?batch=<mã lượt>&name=<tên file gốc>
    ['PUT', /^\/api\/list-alloc\/uploads$/, async (req, res, _m, url) => sendJson(res, 201, await saveUpload(req, url))],

    // body: { batch, session?, label?, mode? } — batch = lượt tải lên chứa các file List Excel đính kèm (bắt buộc); label =
    // セール指定コード client đọc được trong file (không bắt buộc); session = mã phiên đang mở (của chính người gọi), không có
    // thì tạo phiên mới. Trả lượt vừa tạo kèm `session` (dòng lịch sử của phiên).
    ['POST', /^\/api\/list-alloc\/runs$/, async (req, res) => {
      const body = await readJson(req);
      const sessionId = body?.session == null || body.session === '' ? null : String(body.session);
      // Phiên đang mở phải cùng trang (リスト分析 / 振り分け) với lượt gửi.
      if (sessionId && modeOf(sessionOf(req.user, sessionId).mode) !== modeOf(body?.mode)) throw httpError(400, 'Lịch sử này thuộc trang khác');
      migrateLegacyRuns(req.user); // trước khi tạo lượt mới: lượt mới không bị gộp vào phiên của các lượt cũ
      const run = startRun(req.user, body);
      sendJson(res, 202, { ...view(run), session: sessionSummary(attachRun(req.user, sessionId, run)) });
    }],

    // Cửa hàng đọc (người dùng 2026-11-27): bảng cửa hàng theo bản + lựa chọn đang lưu (chung mọi tài khoản, cả hai trang).
    ['GET', /^\/api\/list-alloc\/stores$/, (_req, res) => sendJson(res, 200, storesView())],

    // Lưu lựa chọn: { excluded: [mã bỏ tích], version } (version = lựa chọn client đang thấy; khác lựa chọn đang lưu → 409).
    ['PUT', /^\/api\/list-alloc\/stores$/, async (req, res) => sendJson(res, 200, saveSelection(req.user, await readJson(req)))],

    // Lịch sử dạng chat (thanh bên trái): các phiên của chính người gọi ở trang ?mode= (analysis = リスト分析), mới cập
    // nhật trước.
    ['GET', /^\/api\/list-alloc\/sessions$/, (req, res, _m, url) => sendJson(res, 200, listSessions(req.user, url.searchParams.get('mode')))],

    ['GET', /^\/api\/list-alloc\/sessions\/([^/]+)$/, (req, res, [id]) => sendJson(res, 200, sessionView(req.user, sessionOf(req.user, id)))],

    // Đổi tên: { title }.
    ['PATCH', /^\/api\/list-alloc\/sessions\/([^/]+)$/, async (req, res, [id]) => sendJson(res, 200, renameSession(req.user, id, await readJson(req)))],

    ['DELETE', /^\/api\/list-alloc\/sessions\/([^/]+)$/, (req, res, [id]) => {
      deleteSession(req.user, id);
      sendJson(res, 200, { ok: true });
    }],

    // Lịch sử lượt chạy của chính người gọi, mới nhất ở cuối; ?limit=<số lượt> (mặc định / tối đa: limits).
    ['GET', /^\/api\/list-alloc\/runs$/, (req, res, _m, url) => {
      const n = Number(url.searchParams.get('limit') || limits.historyRuns);
      const limit = Number.isInteger(n) && n > 0 ? Math.min(n, limits.historyMax) : limits.historyRuns;
      sendJson(res, 200, listRuns(req.user, limit));
    }],

    ['GET', /^\/api\/list-alloc\/runs\/([\w-]+)$/, (req, res, [id]) => {
      const run = ownRun(req.user, id);
      if (!run) return sendJson(res, 404, { error: 'Không tìm thấy lượt chạy' });
      sendJson(res, 200, view(run));
    }],

    ['POST', /^\/api\/list-alloc\/runs\/([\w-]+)\/cancel$/, async (req, res, [id]) => {
      await readJson(req);
      sendJson(res, 200, view(cancelRun(req.user, id)));
    }],

    ['GET', /^\/api\/list-alloc\/runs\/([\w-]+)\/xlsx$/, (req, res, [id]) => {
      const file = xlsxOf(ownRun(req.user, id));
      if (!file) return sendJson(res, 404, { error: 'Không có file Excel của lượt này' });
      serveFile(res, file, { download: true });
    }],
  ];
}

// Cho test (server/test/list-alloc.test.mjs).
export const _internal = { limits, runs, sweepUploads, pruneResults, shortPaths, sessionDir, review };
