// Lịch sử List đã nạp của hệ 万代 (shusei-check, người dùng 2026-11-17): đọc <kho>\list-db\<năm>-<tuần>w.json do
// shusei-check.exe ghi (chỉ đọc, không sửa). Kho chia theo tuần (35w, 36w, 37w…); mỗi List (A, B…) của tuần là một
// chuỗi: ラフリスト đầy đủ + các 修正リスト 「差分のみ」 áp theo SP, bản nạp sau đè lên bản cũ.
// Kho: SHUSEI_STORE, không thì `shuseiStore` trong config.json, không thì `store` cạnh thư mục prompt của hệ
// (`promptDirs`: D:\mandai-system\prompts → D:\mandai-system\store) — đúng chỗ exe ghi mặc định.
import fs from 'node:fs';
import path from 'node:path';
import { config, extraPromptDirs } from './paths.mjs';

export const KEY_RE = /^(\d{4})-(\d{1,2})w$/;

export function shuseiStoreDir() {
  if (process.env.SHUSEI_STORE) return path.resolve(process.env.SHUSEI_STORE);
  if (config.shuseiStore) return path.resolve(config.shuseiStore);
  const candidates = extraPromptDirs.map((d) => path.join(path.dirname(d), 'store'));
  return candidates.find((d) => fs.existsSync(d)) ?? candidates[0] ?? null;
}

const dbDir = () => {
  const store = shuseiStoreDir();
  return store ? path.join(store, 'list-db') : null;
};

// exe ghi giờ máy dạng `2026-11-17 10:00:00`; đổi sang ISO (giờ máy) cho formatDate.
const iso = (s) => (s ? String(s).replace(' ', 'T') : null);

const cache = new Map();
function readDb(key) {
  const dir = dbDir();
  if (!dir || !KEY_RE.test(key)) return null;
  const file = path.join(dir, `${key}.json`);
  let st;
  try {
    st = fs.statSync(file);
  } catch {
    return null;
  }
  const hit = cache.get(key);
  if (hit && hit.mtimeMs === st.mtimeMs && hit.size === st.size) return hit.data;
  let db;
  try {
    db = JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));
  } catch {
    return null;
  }
  const [, year, week] = KEY_RE.exec(key);
  const note = (m) => ({ name: m.name ?? '', tag: m.tag ?? '', at: iso(m.at), reason: m.reason ?? '' });
  const tags = Object.entries(db.tags ?? {})
    .map(([tag, t]) => ({
      tag,
      headSp: t.head_sp ?? null,
      headTime: t.head_time ?? '',
      rowsNow: t.rows_now ?? null,
      orikomi: t.orikomi ?? '',
      listTitle: t.list_title ?? '',
      period: t.period ?? null,
      files: t.files ?? 0,
      pending: t.pending ?? 0,
    }))
    .sort((a, b) => a.tag.localeCompare(b.tag));
  // Theo thứ tự áp của exe (gốc trước, rồi các bản sửa theo SP): cũ trên, mới dưới như lịch sử List của York.
  const files = (db.files ?? []).map((f) => ({
    tag: f.tag ?? '',
    name: f.name ?? '',
    kind: f.kind === 'diff' ? 'diff' : 'base',
    spNow: f.sp_now ?? null,
    spCompare: f.sp_compare ?? null,
    spTime: f.sp_time ?? '',
    rows: f.rows ?? 0,
    marks: f.marks ?? null,
    addedAt: iso(f.added_at),
    status: f.status ?? '',
    statusNote: f.status_note ?? '',
  }));
  const data = {
    key,
    found: true,
    year,
    week: `${Number(week)}w`,
    updatedAt: iso(db.updated_at),
    tags,
    files,
    replaced: (db.replaced ?? []).map(note),
    removed: (db.removed ?? []).map(note),
  };
  cache.set(key, { mtimeMs: st.mtimeMs, size: st.size, data });
  return data;
}

export function shuseiListHistory(key) {
  return readDb(key) ?? { key, found: false, tags: [], files: [], replaced: [], removed: [] };
}

// Mọi tuần đã có List lưu, tuần mới nhất trước.
export function shuseiListWeeks() {
  const dir = dbDir();
  let names = [];
  try {
    names = dir ? fs.readdirSync(dir) : [];
  } catch {}
  return names
    .map((n) => /^(\d{4}-\d{1,2}w)\.json$/.exec(n)?.[1])
    .filter(Boolean)
    .map((key) => readDb(key))
    .filter(Boolean)
    .map(({ key, year, week, updatedAt, tags, files }) => ({ key, year, week, updatedAt, tags, files: files.length }))
    .sort((a, b) => Number(b.year) - Number(a.year) || parseInt(b.week, 10) - parseInt(a.week, 10));
}
