import { randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { paths } from './paths.mjs';
import { upgradeTitle } from './conv-title.mjs';
import { hidePromptMentions } from './feature.mjs';

const cache = new Map();
const fileOf = (id) => path.join(paths.conversationsDir, `${id}.json`);
const validId = (id) => /^[0-9a-f-]{36}$/.test(id);

// kind: màn hình của hội thoại — 'flyer' (mặc định, không ghi vào file) | 'shusei' (修正リストチェック). Không đổi sau khi tạo.
export function createConversation({ projectId = null, ownerId = null, kind = 'flyer' } = {}) {
  const now = new Date().toISOString();
  const conv = { id: randomUUID(), title: 'Hội thoại mới', sessionId: null, projectId, createdAt: now, updatedAt: now, messages: [] };
  if (ownerId) conv.ownerId = ownerId;
  if (kind !== 'flyer') conv.kind = kind;
  cache.set(conv.id, conv);
  saveConversation(conv);
  return conv;
}

export function getConversation(id) {
  if (!validId(id)) return null;
  if (cache.has(id)) return cache.get(id);
  try {
    const conv = JSON.parse(fs.readFileSync(fileOf(id), 'utf8'));
    hidePromptMentions(conv); // hội thoại cũ: câu `@…PROMPT-….md` → tên chức năng (chỉ trong bộ nhớ)
    upgradeTitle(conv); // chỉ đổi trong bộ nhớ, không ghi file: updatedAt (thứ tự lịch sử) giữ nguyên
    cache.set(id, conv);
    return conv;
  } catch {
    return null;
  }
}

export function saveConversation(conv) {
  if (conv.deleted) return; // job đang chạy của hội thoại đã xoá không được ghi file lại
  conv.updatedAt = new Date().toISOString();
  const tmp = `${fileOf(conv.id)}.tmp`;
  const json = JSON.stringify(conv);
  fs.writeFileSync(tmp, json);
  try {
    fs.renameSync(tmp, fileOf(conv.id));
  } catch {
    // OneDrive/antivirus có thể đang khoá file đích: ghi thẳng thay vì đổi tên.
    fs.writeFileSync(fileOf(conv.id), json);
    fs.rmSync(tmp, { force: true });
  }
}

export function listConversations() {
  return fs
    .readdirSync(paths.conversationsDir)
    .filter((f) => f.endsWith('.json'))
    .map((f) => getConversation(f.slice(0, -5)))
    .filter(Boolean)
    .map(({ id, title, projectId, ownerId, kind, createdAt, updatedAt }) => ({ id, title, projectId: projectId ?? null, ownerId: ownerId ?? null, kind: kind ?? 'flyer', createdAt, updatedAt }))
    .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
}

export function deleteConversation(id) {
  if (!validId(id)) return;
  const conv = cache.get(id);
  if (conv) conv.deleted = true;
  cache.delete(id);
  fs.rmSync(fileOf(id), { force: true });
  fs.rmSync(path.join(paths.uploadsDir, id), { recursive: true, force: true });
}

// Giữ nguyên tên file gốc: flyer-check phân loại List / tờ rơi theo tên file.
export function uploadPath(convId, name) {
  const safe = path.basename(name).replace(/[\\/:*?"<>|\x00-\x1f]/g, '_');
  if (!safe || safe === '.' || safe === '..') throw new Error('Tên file không hợp lệ');
  const dir = path.join(paths.uploadsDir, convId);
  fs.mkdirSync(dir, { recursive: true });
  return path.join(dir, safe);
}
