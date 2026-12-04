// Project: gom hội thoại và lưu BẢN SAO các báo cáo .md, để vẫn xem lại được khi thư mục kết quả
// trên Desktop đã bị dọn. Mỗi project là một thư mục data/projects/<id>/ gồm project.json + reports/.
import { randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { paths } from './paths.mjs';

const cache = new Map();
const validId = (id) => /^[0-9a-f-]{36}$/.test(id);
const dirOf = (id) => path.join(paths.projectsDir, id);
const fileOf = (id) => path.join(dirOf(id), 'project.json');
const safeName = (s) => String(s).replace(/[\\/:*?"<>|\x00-\x1f]/g, '_').slice(0, 120) || '_';

export function saveProject(p) {
  p.updatedAt = new Date().toISOString();
  fs.mkdirSync(dirOf(p.id), { recursive: true });
  fs.writeFileSync(fileOf(p.id), JSON.stringify(p, null, 1));
}

// Loại project theo màn hình chat, như `kind` của hội thoại: 'flyer' (mặc định, không ghi vào file cũ) | 'shusei'
// (修正リストチェック). Project chỉ nhận hội thoại cùng loại.
export const PROJECT_KINDS = ['flyer', 'shusei'];
export const kindOf = (x) => (x?.kind === 'shusei' ? 'shusei' : 'flyer');

export function createProject({ name, description = '', ownerId = null, kind = 'flyer' }) {
  const now = new Date().toISOString();
  const p = { id: randomUUID(), name: String(name).trim().slice(0, 100), description: String(description).slice(0, 4000), createdAt: now, updatedAt: now, reports: [] };
  if (ownerId) p.ownerId = ownerId;
  if (kind === 'shusei') p.kind = 'shusei';
  cache.set(p.id, p);
  saveProject(p);
  return p;
}

export function getProject(id) {
  if (!id || !validId(id)) return null;
  if (cache.has(id)) return cache.get(id);
  try {
    const p = JSON.parse(fs.readFileSync(fileOf(id), 'utf8'));
    cache.set(id, p);
    return p;
  } catch {
    return null;
  }
}

export function listProjects() {
  let dirs = [];
  try {
    dirs = fs.readdirSync(paths.projectsDir);
  } catch {}
  return dirs
    .map(getProject)
    .filter(Boolean)
    .map(({ id, name, description, ownerId, kind, createdAt, updatedAt, reports, jobs = [] }) => ({ id, name, description, ownerId: ownerId ?? null, kind: kindOf({ kind }), createdAt, updatedAt, reportCount: reports.length + jobs.reduce((n, j) => n + (j.mdCount ?? 0), 0), jobCount: jobs.length }))
    .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
}

export function deleteProject(id) {
  if (!validId(id)) return;
  cache.delete(id);
  fs.rmSync(dirOf(id), { recursive: true, force: true });
}

// Chép một file .md vào project. Cùng file nguồn (vd báo cáo được ghi lại sau bước AI review)
// thì cập nhật bản sao cũ thay vì thêm dòng mới.
export function addReportFile(p, { sourcePath, name, jobName = '', convId = null, content }) {
  const existing = sourcePath ? p.reports.find((r) => r.sourcePath === sourcePath) : null;
  const entry = existing ?? { id: randomUUID(), sourcePath: sourcePath || null, convId };
  entry.name = safeName(name);
  entry.jobName = jobName;
  entry.addedAt = new Date().toISOString();
  const dir = path.join(dirOf(p.id), 'reports', safeName(jobName || 'thu-cong'), entry.id.slice(0, 8));
  fs.mkdirSync(dir, { recursive: true });
  entry.path = path.join(dir, entry.name);
  if (content !== undefined) fs.writeFileSync(entry.path, content);
  else fs.copyFileSync(sourcePath, entry.path);
  entry.size = fs.statSync(entry.path).size;
  if (!existing) p.reports.unshift(entry);
  return entry;
}

// ---------- thư mục kết quả (job) ----------

export function listFiles(dir, base = dir, out = [], depth = 0) {
  if (depth > 4 || out.length > 3000) return out;
  let entries = [];
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  for (const e of entries) {
    const full = path.join(dir, e.name);
    if (e.isDirectory()) listFiles(full, base, out, depth + 1);
    else {
      try {
        out.push({ rel: path.relative(base, full).split(path.sep).join('/'), path: full, size: fs.statSync(full).size });
      } catch {}
    }
  }
  return out;
}

// Chép nguyên một thư mục kết quả (レポート, 切り抜き画像, 内部データ...) vào project,
// để vẫn xem lại được khi thư mục gốc trên Desktop bị dọn. Cùng thư mục nguồn thì chép đè (cập nhật).
export function addJobDir(p, sourceDir, convId = null) {
  const src = path.resolve(sourceDir);
  if (!fs.statSync(src).isDirectory()) throw new Error('Không phải thư mục');
  p.jobs ??= [];
  const existing = p.jobs.find((j) => j.sourceDir.toLowerCase() === src.toLowerCase());
  const job = existing ?? { id: randomUUID(), sourceDir: src, name: path.basename(src), convId };
  job.storedDir = path.join(dirOf(p.id), 'jobs', `${safeName(job.name)}-${job.id.slice(0, 8)}`);
  if (existing) fs.rmSync(job.storedDir, { recursive: true, force: true });
  fs.cpSync(src, job.storedDir, { recursive: true });
  const files = listFiles(job.storedDir);
  job.fileCount = files.length;
  job.mdCount = files.filter((f) => /\.md$/i.test(f.rel)).length;
  job.size = files.reduce((s, f) => s + f.size, 0);
  job.addedAt = new Date().toISOString();
  try {
    job.createdAt = fs.statSync(src).birthtime.toISOString();
  } catch {}
  if (!existing) p.jobs.unshift(job);
  return job;
}

export function removeJob(p, jobId) {
  const i = (p.jobs ?? []).findIndex((j) => j.id === jobId);
  if (i < 0) return false;
  const [j] = p.jobs.splice(i, 1);
  fs.rmSync(j.storedDir, { recursive: true, force: true });
  saveProject(p);
  return true;
}

// Project kèm danh sách file của từng thư mục đã lưu; báo cáo = .md thêm tay + .md trong các thư mục.
export function projectDetail(p) {
  const jobs = (p.jobs ?? []).map((j) => ({ ...j, files: listFiles(j.storedDir) }));
  const jobReports = jobs.flatMap((j) =>
    j.files.filter((f) => /\.md$/i.test(f.rel)).map((f) => ({ id: `${j.id}:${f.rel}`, jobId: j.id, jobName: j.name, name: path.basename(f.path), path: f.path, size: f.size, addedAt: j.addedAt })),
  );
  return { ...p, kind: kindOf(p), jobs, reports: [...jobReports, ...p.reports] };
}

// Số kỳ từ tên thư mục job: "1003号_AB面_..." hoặc "business-check-1003-AB-...".
export function issueOf(jobName) {
  const m = String(jobName).match(/^(\d{3,5})号/) || String(jobName).match(/business-check-(\d{3,5})-/);
  return m ? m[1] : null;
}

// 折込 (ngày phát, MMDD) của 万代 từ tên thư mục kết quả shusei-check: "修正リスト_1101_表ウラ面_大型版_20261112_01".
export function orikomiOf(jobName) {
  return String(jobName).match(/^修正リスト_(\d{3,4})_/)?.[1] ?? null;
}

// Project tự động cho một kỳ: tờ rơi "<kỳ>号", 修正リスト "<折込>折込"; tạo nếu chưa có. Mỗi người dùng và mỗi
// loại (màn hình) một project riêng cho cùng kỳ.
export function issueProject(issue, ownerId = null, kind = 'flyer') {
  const name = kind === 'shusei' ? `${issue}折込` : `${issue}号`;
  const found = listProjects().find((p) => p.name === name && p.kind === kind && (p.ownerId ?? null) === (ownerId ?? null));
  return found ? getProject(found.id) : createProject({ name, ownerId, kind });
}

// Đưa các thư mục job của một lượt chạy (sự kiện `outputs`) vào project.
export function addReportsFromOutputs(projectId, convId, outputs) {
  const p = getProject(projectId);
  if (!p || !outputs?.length) return 0;
  let n = 0;
  for (const job of outputs) {
    try {
      if (fs.existsSync(job.dir)) {
        addJobDir(p, job.dir, convId);
        n++;
      }
    } catch {}
  }
  if (n) saveProject(p);
  return n;
}

export function removeReport(p, reportId) {
  const i = p.reports.findIndex((r) => r.id === reportId);
  if (i < 0) return false;
  const [r] = p.reports.splice(i, 1);
  fs.rmSync(path.dirname(r.path), { recursive: true, force: true });
  saveProject(p);
  return true;
}

// Ghi chú gửi kèm prompt khi chat trong project: Claude biết các báo cáo đã lưu để đọc khi cần đối chiếu.
export function projectContext(projectId, lang) {
  const p = getProject(projectId);
  if (!p) return '';
  const { reports } = projectDetail(p);
  const list = reports.slice(0, 40).map((r) => `- ${r.path}${r.jobName ? ` (${r.jobName})` : ''}`).join('\n');
  // 万代 (người dùng 2026-11-17): báo cáo cũ không được dùng làm List của lượt kiểm mới.
  const shusei = p.kind === 'shusei';
  if (lang === 'ja') {
    const note = shusei ? '保存済みレポート（ユーザーが過去との比較を求めたときだけ読む。リストの内容や判定の根拠には使わない）' : '保存済みレポート（比較が必要なときだけ読んでください）';
    return `\n\n[このチャットはプロジェクト「${p.name}」に属しています。${p.description ? `説明: ${p.description}\n` : ''}${list ? `${note}:\n${list}` : ''}]`;
  }
  const note = shusei ? 'Báo cáo đã lưu trong project (chỉ đọc khi người dùng yêu cầu so với lần trước; không dùng làm List hay căn cứ kết luận)' : 'Báo cáo đã lưu trong project (chỉ đọc khi cần đối chiếu)';
  return `\n\n[Hội thoại thuộc project "${p.name}".${p.description ? ` Mô tả: ${p.description}` : ''}${list ? `\n${note}:\n${list}` : ''}]`;
}
