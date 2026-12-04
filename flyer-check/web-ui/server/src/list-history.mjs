// Lịch sử List đã nạp theo kỳ (号): đọc catalog/list-db/<kỳ>.json do flyer-check.exe ghi (chỉ đọc, không sửa).
// Kho dùng chung toàn máy và mọi tài khoản (.flyer-check/store hoặc FLYER_CHECK_STORE), giống exe.
import fs from 'node:fs';
import path from 'node:path';
import { paths } from './paths.mjs';

const listDbDir = () => path.join(process.env.FLYER_CHECK_STORE || path.join(paths.projectRoot, '.flyer-check', 'store'), 'catalog', 'list-db');

// File list-db nặng (vài MB, có cả records): đọc lại chỉ khi file đổi (mtime + size).
const cache = new Map();
function readDb(issue) {
  const file = path.join(listDbDir(), `${issue}.json`);
  let st;
  try {
    st = fs.statSync(file);
  } catch {
    return null;
  }
  const hit = cache.get(issue);
  if (hit && hit.mtimeMs === st.mtimeMs && hit.size === st.size) return hit.data;
  let db;
  try {
    db = JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch {
    return null;
  }
  const mark = (m) => ({ name: m.name ?? '', printKey: m.print_key ?? '', at: m.at ?? null, reason: m.reason ?? '' });
  // Cũ nhất (lượt in nhỏ nhất) trên cùng, mới nhất ở dưới (người dùng chốt 2026-10-30); bỏ records/pages cho nhẹ.
  const data = {
    issue,
    found: true,
    updatedAt: db.updated_at ?? null,
    sources: (db.sources ?? [])
      .map((s) => ({ name: s.name ?? '', printKey: s.print_key ?? '', addedAt: s.added_at ?? null }))
      .sort((a, b) => a.printKey.localeCompare(b.printKey) || String(a.addedAt).localeCompare(String(b.addedAt))),
    rejected: (db.rejected ?? []).map(mark),
    removed: (db.removed ?? []).map(mark),
  };
  cache.set(issue, { mtimeMs: st.mtimeMs, size: st.size, data });
  return data;
}

export function listHistory(issue) {
  return readDb(issue) ?? { issue, found: false, sources: [], rejected: [], removed: [] };
}

// Mọi kỳ đã có List lưu (kỳ mới nhất trước): số file và lúc cập nhật.
export function listIssues() {
  let names = [];
  try {
    names = fs.readdirSync(listDbDir());
  } catch {}
  return names
    .map((n) => /^(\d{3,5})\.json$/.exec(n)?.[1])
    .filter(Boolean)
    .map((issue) => readDb(issue))
    .filter(Boolean)
    .map(({ issue, updatedAt, sources, rejected }) => ({ issue, updatedAt, files: sources.length, rejected: rejected.length }))
    .sort((a, b) => Number(b.issue) - Number(a.issue));
}
