// Chọn cửa hàng đọc của 掲載商品リスト (người dùng 2026-11-27: "nghiệp vụ check danh sách sản phẩm có sự thay đổi đọc list
// cửa hàng theo các kì … thêm chức năng cho phép tích chọn cửa hàng cần đọc và phân chia theo bản như 日常型版, 毎日来店型版,
// 郊外小型版"). Bảng cửa hàng (list-alloc-stores.json, đặt cạnh CLAUDE.md của flyer-check; FLYER_CHECK_LIST_ALLOC_STORES
// thay được) là danh sách đầy đủ theo bản; người dùng tích / bỏ tích trên trang, lựa chọn lưu chung cho mọi tài khoản và cả
// hai trang (xuất chênh lệch List + phân tích List) ở <dataDir>\list-alloc\store-selection.json. Mỗi lượt chạy chụp lại lựa
// chọn lúc gửi: server ghi bảng của lượt (stores.json trong thư mục kết quả) = bảng gốc với `not_in_use` = cửa hàng bỏ tích,
// rồi chạy exe với FLYER_CHECK_LIST_ALLOC_STORES trỏ vào bảng đó. Exe không đổi: cửa hàng ở `not_in_use` bị bỏ khỏi lưới
// List (ô ○ / × không tính) và khỏi các bản, như 259 藤原 trước đây.
// Chưa lưu lựa chọn nào: mặc định bỏ tích đúng các cửa hàng `not_in_use` của bảng gốc (259 / 293 / 309 lúc làm chức năng).
// Cửa hàng mới thêm vào bảng sau này: mặc định được đọc (lựa chọn chỉ lưu cửa hàng bỏ tích).
import fs from 'node:fs';
import path from 'node:path';
import { paths } from './paths.mjs';

export const TABLE_NAME = 'list-alloc-stores.json';
// Bản 日常版 của exe = 日常型版 ∪ store_limits.IY3 (list_alloc.rs `patterns_from`): nhóm IY3 hiện ngay sau 日常型版.
const DAILY = '日常型版';
const IY3 = 'IY3';
const CODE_RE = /^[0-9A-Za-z]{1,10}$/;
const NAME_MAX = 40;
const RUN_REASON = 'Cửa hàng bỏ tích trên trang (lượt này không đọc): bỏ khỏi lưới List và khỏi các bản.';

const httpError = (status, message) => Object.assign(new Error(message), { status });

// Bảng gốc: FLYER_CHECK_LIST_ALLOC_STORES nếu đặt, không thì list-alloc-stores.json trong thư mục flyer-check (exe tìm cùng
// chỗ: cạnh exe / thư mục cha).
export function tablePath() {
  return process.env.FLYER_CHECK_LIST_ALLOC_STORES || path.join(paths.projectRoot, TABLE_NAME);
}

const selectionFile = () => path.join(paths.dataDir, 'list-alloc', 'store-selection.json');

function readJson(file) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8').replace(/^﻿/, ''));
  } catch {
    return null;
  }
}

const storesOf = (body) => {
  const s = body && typeof body === 'object' ? body.stores : null;
  if (!s || typeof s !== 'object' || Array.isArray(s)) return [];
  return Object.entries(s)
    .filter(([code]) => CODE_RE.test(code))
    .map(([code, name]) => ({ code, name: typeof name === 'string' ? name.slice(0, NAME_MAX) : '' }));
};

// Đọc bảng gốc → { raw, groups, codes }. groups theo thứ tự bản của bảng (IY3 ngay sau 日常型版): { key, title, parent?,
// stores: [{ code, name }] } — mã nằm ở hai nhóm thì chỉ giữ ở nhóm đầu. Không đọc được → null.
export function readTable() {
  const raw = readJson(tablePath());
  if (!raw || typeof raw !== 'object' || !raw.editions || typeof raw.editions !== 'object') return null;
  const seen = new Set();
  const take = (list) => list.filter((s) => !seen.has(s.code) && seen.add(s.code));
  const groups = [];
  for (const [key, body] of Object.entries(raw.editions)) {
    groups.push({ key, title: key, stores: take(storesOf(body)) });
    if (key === DAILY) {
      const iy = raw.store_limits?.[IY3];
      if (iy) groups.push({ key: IY3, title: `${IY3}店舗`, parent: DAILY, stores: take(storesOf(iy)) });
    }
  }
  const names = new Map(groups.flatMap((g) => g.stores.map((s) => [s.code, s.name])));
  const edition = new Map(groups.flatMap((g) => g.stores.map((s) => [s.code, g.parent ?? g.key])));
  return { raw, groups, names, edition };
}

// Cửa hàng `not_in_use` của bảng gốc (mặc định bỏ tích khi chưa lưu lựa chọn).
const tableUnused = (table) => storesOf(table.raw.not_in_use).map((s) => s.code);

// Lựa chọn đang lưu: { excluded (chỉ mã có trong bảng), version, updatedAt, updatedBy, isDefault }. `version` = updatedAt
// ('' khi chưa lưu): client gửi lại khi lưu / chạy để biết lựa chọn có vừa bị người khác đổi không.
function currentSelection(table) {
  const saved = readJson(selectionFile());
  const valid = (codes) => [...new Set(codes)].filter((c) => table.names.has(c));
  if (saved && Array.isArray(saved.excluded)) {
    const at = typeof saved.updatedAt === 'string' ? saved.updatedAt : '';
    return { excluded: valid(saved.excluded.map(String)), version: at, updatedAt: at || null, updatedBy: typeof saved.updatedBy === 'string' ? saved.updatedBy : '', isDefault: false };
  }
  return { excluded: valid(tableUnused(table)), version: '', updatedAt: null, updatedBy: '', isDefault: true };
}

// GET /api/list-alloc/stores: bảng (theo nhóm) + lựa chọn đang lưu.
export function storesView() {
  const table = readTable();
  if (!table) throw httpError(500, 'Không đọc được bảng cửa hàng của Danh sách đăng tờ rơi');
  const sel = currentSelection(table);
  const defaults = [...new Set(tableUnused(table))].filter((c) => table.names.has(c));
  return { groups: table.groups.map(({ key, title, parent, stores }) => ({ key, title, parent: parent ?? null, stores })), ...sel, defaults, total: table.names.size };
}

// Mã client gửi: mảng chuỗi; mã lạ (không có trong bảng) bỏ qua.
function cleanExcluded(table, value) {
  if (!Array.isArray(value)) throw httpError(400, 'Danh sách cửa hàng bỏ tích không hợp lệ');
  if (value.length > 2000) throw httpError(400, 'Danh sách cửa hàng quá dài');
  return [...new Set(value.map(String))].filter((c) => table.names.has(c)).sort();
}

// Lựa chọn client đang thấy phải là lựa chọn đang lưu (`version`): người khác vừa đổi thì báo để tải lại, không ghi đè.
function checkVersion(sel, version) {
  if (version !== undefined && String(version ?? '') !== sel.version) {
    throw httpError(409, 'Danh sách cửa hàng đọc vừa được người khác đổi. Đã tải lại danh sách mới, hãy xem lại rồi thử lại.');
  }
}

let lastStamp = '';
// updatedAt tăng dần (hai lần lưu trong cùng mili giây vẫn khác version).
function stamp() {
  let at = new Date().toISOString();
  if (at <= lastStamp) at = new Date(Date.parse(lastStamp) + 1).toISOString();
  lastStamp = at;
  return at;
}

// PUT /api/list-alloc/stores { excluded, version }: lưu lựa chọn chung (ghi file tạm rồi đổi tên).
export function saveSelection(user, body) {
  const table = readTable();
  if (!table) throw httpError(500, 'Không đọc được bảng cửa hàng của Danh sách đăng tờ rơi');
  checkVersion(currentSelection(table), body?.version);
  const excluded = cleanExcluded(table, body?.excluded);
  const file = selectionFile();
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const value = { excluded, updatedAt: stamp(), updatedBy: user?.displayName || user?.username || '' };
  const tmp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(value, null, 2));
  fs.renameSync(tmp, file);
  return storesView();
}

// Lựa chọn của một lượt: `stores` client gửi ({ excluded, version }) hoặc, không gửi (client cũ), lựa chọn đang lưu. Trả
// { table, snapshot } — snapshot ghi vào run.json (bong bóng của lượt hiện cửa hàng không đọc). Không đọc được bảng gốc →
// null (exe tự tìm bảng như trước, báo lỗi nếu thiếu).
export function runSelection(stores) {
  const table = readTable();
  if (!table) return null;
  const sel = currentSelection(table);
  let excluded = sel.excluded;
  if (stores && typeof stores === 'object') {
    checkVersion(sel, stores.version);
    excluded = cleanExcluded(table, stores.excluded);
  }
  const snapshot = {
    total: table.names.size,
    read: table.names.size - excluded.length,
    excluded: excluded.map((code) => ({ code, name: table.names.get(code) ?? '', edition: table.edition.get(code) ?? '' })),
  };
  return { table, excluded, snapshot };
}

// Bảng của lượt = bảng gốc, `not_in_use` = cửa hàng bỏ tích (cộng mã `not_in_use` của bảng gốc không nằm trong bản nào —
// trang không hiện được nên giữ nguyên). Ghi vào `dir` (thư mục kết quả của lượt), trả đường dẫn.
export function writeRunTable(dir, { table, excluded }) {
  const raw = table.raw;
  const baseNotes = raw.not_in_use?.notes && typeof raw.not_in_use.notes === 'object' ? raw.not_in_use.notes : {};
  const outside = storesOf(raw.not_in_use).filter((s) => !table.names.has(s.code));
  const stores = Object.fromEntries([...excluded.map((code) => [code, table.names.get(code) ?? '']), ...outside.map((s) => [s.code, s.name])]);
  const notes = Object.fromEntries(Object.keys(stores).filter((c) => typeof baseNotes[c] === 'string').map((c) => [c, baseNotes[c]]));
  const out = { ...raw, not_in_use: { stores, notes, reason: RUN_REASON } };
  const file = path.join(dir, 'stores.json');
  fs.writeFileSync(file, JSON.stringify(out, null, 2));
  return file;
}
