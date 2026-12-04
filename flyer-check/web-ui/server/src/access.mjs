// Quyền theo chủ sở hữu (chế độ nhiều người dùng): hội thoại, project, file tải lên và thư mục kết quả
// thuộc về người tạo. auth.enabled = false (ứng dụng desktop) thì mọi kiểm tra đều cho qua như cũ.
import fs from 'node:fs';
import path from 'node:path';
import { auth, defaultOwnerId } from './auth.mjs';
import { extraPromptDirs, extraResultDirs, flyerResultsDir, paths } from './paths.mjs';
import { getProject, listProjects, saveProject } from './projects.mjs';
import { getConversation, listConversations, saveConversation } from './store.mjs';

// Dữ liệu tạo trước khi có tài khoản (chưa có ownerId) thuộc admin đầu tiên.
export const ownerOf = (obj) => obj?.ownerId ?? defaultOwnerId();
export const canAccess = (user, obj) => !auth.enabled || (!!obj && !!user && ownerOf(obj) === user.id);

// Lọc danh sách tóm tắt (listConversations / listProjects) theo người gọi.
export const mine = (user, list) => (auth.enabled ? list.filter((x) => ownerOf(x) === user?.id) : list);

// Gán chủ cho dữ liệu cũ, một lần khi đã có admin. Trả về số mục đã gán.
let migrated = false;
export function migrateOwners() {
  if (!auth.enabled || migrated) return 0;
  const owner = defaultOwnerId();
  if (!owner) return 0;
  let n = 0;
  for (const c of listConversations()) {
    if (c.ownerId) continue;
    const conv = getConversation(c.id);
    conv.ownerId = owner;
    saveConversation(conv);
    n++;
  }
  for (const s of listProjects()) {
    if (s.ownerId) continue;
    const p = getProject(s.id);
    p.ownerId = owner;
    saveProject(p);
    n++;
  }
  migrated = true;
  return n;
}

// File gốc của hệ thống mà giao diện được mở (prompt nghiệp vụ, bảng cửa hàng theo bản).
function systemFiles() {
  const out = [];
  try {
    out.push(...fs.readdirSync(paths.projectRoot).filter((f) => /^(PROMPT-.*\.md|CLAUDE\.md|STORE-EDITIONS\.md)$/i.test(f)).map((f) => path.join(paths.projectRoot, f)));
  } catch {}
  // Prompt của hệ riêng dùng chung web (config.promptDirs).
  for (const dir of extraPromptDirs) {
    try {
      out.push(...fs.readdirSync(dir).filter((f) => /^PROMPT-.*\.md$/i.test(f)).map((f) => path.join(dir, f)));
    } catch {}
  }
  return out;
}

const norm = (p) => path.resolve(p).toLowerCase();
const outputDirs = (conv) => (conv?.messages ?? []).flatMap((m) => (m.outputs ?? []).map((o) => o.dir)).filter(Boolean);

// Thư mục kết quả trên máy chưa thuộc hội thoại nào (kết quả cũ trước khi có tài khoản) -> admin đầu tiên.
function referencedDirs() {
  const set = new Set();
  for (const c of listConversations()) for (const d of outputDirs(getConversation(c.id))) set.add(norm(d));
  return set;
}

// Các thư mục / file người dùng được đọc qua /api/files, đính kèm, thêm vào project.
// null = không giới hạn theo người (auth tắt): isServablePath dùng danh sách mặc định.
export function userRoots(user) {
  if (!auth.enabled) return null;
  const roots = systemFiles();
  for (const c of mine(user, listConversations())) {
    roots.push(path.join(paths.uploadsDir, c.id));
    roots.push(...outputDirs(getConversation(c.id)));
  }
  for (const p of mine(user, listProjects())) roots.push(path.join(paths.projectsDir, p.id));
  if (user && user.id === defaultOwnerId()) {
    const used = referencedDirs();
    for (const base of [flyerResultsDir, path.join(paths.projectRoot, 'output', 'pdf'), path.join(paths.projectRoot, 'ket-qua'), ...extraResultDirs]) {
      let entries = [];
      try {
        entries = fs.readdirSync(base, { withFileTypes: true });
      } catch {}
      for (const e of entries) if (e.isDirectory() && !used.has(norm(path.join(base, e.name)))) roots.push(path.join(base, e.name));
    }
  }
  return roots;
}

// ---------- chặn Claude đọc dữ liệu của người khác (hook PreToolUse) ----------

// Chuẩn hoá chuỗi để so đường dẫn: chữ thường, mọi dấu \ (kể cả \\ trong JSON) và / thành một dấu /.
const flat = (s) => String(s).toLowerCase().replace(/[\\/]+/g, '/');

// Tên file/thư mục luôn bị chặn: tài khoản, phiên, sổ token, transcript Claude của mọi hội thoại,
// thông tin đăng nhập Claude, dữ liệu giao diện cũ và của ứng dụng desktop.
// `/.codex/…`: phiên (lịch sử chat GPT của mọi người) và khoá đăng nhập của Codex CLI (thêm 2026-10-06 cùng
// lựa chọn model GPT).
// `/.gemini/`: khoá đăng nhập Google, hội thoại / artifact của mọi phiên agy và Antigravity (thêm 2026-10-07 cùng
// lựa chọn model Gemini); riêng thư mục artifact của chính phiên agy đang chạy được phép (xem dưới).
const ALWAYS_BLOCKED = ['users.json', 'sessions.json', 'usage.jsonl', '.credentials.json', '/.claude/projects', '/web-ui/data/', '/roaming/marker/', '/.codex/sessions', '/.codex/archived_sessions', '/.codex/auth.json', '/.gemini/'];

// Trả về lý do chặn (string) hoặc null. Chỉ cho đụng vào thư mục dữ liệu ở phần thuộc hội thoại/ project
// của chính người đó. Đối chiếu theo tên thư mục dữ liệu nên bắt được cả đường dẫn tương đối.
export function blockedReason(toolInput, conv) {
  let text = flat(JSON.stringify(toolInput ?? {}));
  // Claude Code lưu output quá dài của tool vào ~/.claude/projects/<dự án>/<session>/tool-results/ rồi tự
  // đọc lại: cho phép đúng thư mục đó của session đang chạy, transcript của hội thoại khác vẫn bị chặn.
  // Chỉ cho qua khi phần đường dẫn phía sau không có `..` (không lách ra transcript bằng memory/../x.jsonl).
  const allowUnder = (re, label) => {
    text = text.replace(re, (match, rest) => (rest.includes('..') ? match : `/${label}/${rest}`));
  };
  if (conv.sessionId && /^[\w-]+$/.test(conv.sessionId)) {
    allowUnder(new RegExp(`/\\.claude/projects/[^/"']+/${conv.sessionId.toLowerCase()}/tool-results/([^"'\\s;&|]*)`, 'g'), 'tool-results');
  }
  // Bộ nhớ dự án (~/.claude/projects/<dự án>/memory/*.md) là kiến thức chung của hệ thống, không phải lịch sử
  // chat: các job kiểm tra đọc nó (vd codex-machine-judge.md). Transcript .jsonl vẫn bị chặn.
  allowUnder(/\/\.claude\/projects\/[^/"']+\/memory\/([^"'\s;&|]*)/g, 'project-memory');
  // agy ghi artifact (kế hoạch, ghi chú) của phiên vào ~/.gemini/antigravity-cli/brain/<id phiên>/: cho phép đúng
  // thư mục của phiên agy đang chạy, của phiên khác vẫn bị chặn.
  if (conv.agyConversationId && /^[\w-]+$/.test(conv.agyConversationId)) {
    allowUnder(new RegExp(`/\\.gemini/antigravity-cli/brain/${conv.agyConversationId.toLowerCase()}((?:/[^"'\\s;&|]*)?)(?![\\w-])`, 'g'), 'agy-brain');
  }
  const hit = ALWAYS_BLOCKED.find((b) => text.includes(b));
  if (hit) return `Không được truy cập ${hit.replace(/^\/|\/$/g, '')}`;
  // Mọi lần nhắc tới thư mục dữ liệu (kể cả chính thư mục gốc, vd tìm đệ quy) phải nằm trong phần được phép.
  const anchor = flat(path.basename(paths.dataDir));
  const owner = ownerOf(conv);
  const allowed = [
    `${anchor}/${flat(path.relative(paths.dataDir, path.join(paths.uploadsDir, conv.id)))}`,
    ...listProjects().filter((p) => ownerOf(p) === owner).map((p) => `${anchor}/${flat(path.relative(paths.dataDir, path.join(paths.projectsDir, p.id)))}`),
  ];
  for (let i = text.indexOf(anchor); i >= 0; i = text.indexOf(anchor, i + 1)) {
    const rest = text.slice(i);
    if (!allowed.some((a) => rest.startsWith(a) && (rest.length === a.length || /[/"'\s]/.test(rest[a.length])))) {
      return 'Chỉ được truy cập file của hội thoại / project của chính người dùng này';
    }
  }
  return null;
}
