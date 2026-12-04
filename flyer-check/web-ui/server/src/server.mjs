import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { authStatus, claudePath, clientDist, config, extraResultDirs, flyerResultsDir, isServablePath, paths } from './paths.mjs';
import { addJobDir, addReportFile, addReportsFromOutputs, createProject, deleteProject, getProject, kindOf, listProjects, projectDetail, removeJob, removeReport, saveProject } from './projects.mjs';
import { getModels } from './models.mjs';
import { backfillProjects } from './autoproject.mjs';
import { textLanguage } from './prompts.mjs';
import { findFeature, publicPrompts } from './feature.mjs';
import { answerPermission, handleAgyHook, handleCodexHook, runState, setAutoApprove, startTurn, stop, subscribe } from './runner.mjs';
import { hookToken, setHookPort } from './codex-runner.mjs';
import { setAgyHookPort } from './agy-runner.mjs';
import { timingSafeEqual } from 'node:crypto';
import { createConversation, deleteConversation, getConversation, listConversations, saveConversation, uploadPath } from './store.mjs';
import {
  auth, changePassword, clearCookie, clientIp, createUser, defaultOwnerId, deleteUser, getUser, listUsers, login, logout,
  publicUser, requestTokenHash, resetPassword, sessionCookie, sessionUser,
} from './auth.mjs';
import { canAccess, migrateOwners, mine, ownerOf, userRoots } from './access.mjs';
import { importLegacyUsage, summarizeUsage, userTurns } from './usage.mjs';
import { listAllocRoutes } from './list-alloc.mjs';
import { listHistory, listIssues } from './list-history.mjs';
import { shuseiListHistory, shuseiListWeeks } from './shusei-list-history.mjs';

const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.md': 'text/markdown; charset=utf-8', '.txt': 'text/plain; charset=utf-8',
  '.log': 'text/plain; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg',
  '.webp': 'image/webp', '.pdf': 'application/pdf', '.ico': 'image/x-icon', '.woff2': 'font/woff2',
  '.xlsx': 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', '.csv': 'text/csv; charset=utf-8',
};

function sendJson(res, status, body) {
  res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' });
  res.end(JSON.stringify(body));
}

async function readBody(req, limit = 1 << 20) {
  const chunks = [];
  let size = 0;
  for await (const c of req) {
    size += c.length;
    if (size > limit) throw Object.assign(new Error('Body quá lớn'), { status: 413 });
    chunks.push(c);
  }
  return Buffer.concat(chunks);
}

async function readJson(req) {
  // Chỉ nhận application/json: trang web khác không gửi được kiểu này mà không qua preflight CORS.
  if (!String(req.headers['content-type']).startsWith('application/json')) throw Object.assign(new Error('Cần Content-Type: application/json'), { status: 415 });
  const buf = await readBody(req);
  return buf.length ? JSON.parse(buf.toString('utf8')) : {};
}

function serveFile(res, file, { download = false } = {}) {
  fs.stat(file, (err, st) => {
    if (err || !st.isFile()) return sendJson(res, 404, { error: 'Không tìm thấy file' });
    const headers = { 'Content-Type': MIME[path.extname(file).toLowerCase()] || 'application/octet-stream', 'Content-Length': st.size };
    if (download) headers['Content-Disposition'] = `attachment; filename*=UTF-8''${encodeURIComponent(path.basename(file))}`;
    res.writeHead(200, headers);
    fs.createReadStream(file).pipe(res);
  });
}

function serveClient(res, urlPath) {
  const file = path.join(clientDist, path.normalize(decodeURIComponent(urlPath)).replace(/^([\\/]\.\.)+/, ''));
  if (file.startsWith(clientDist) && fs.existsSync(file) && fs.statSync(file).isFile()) return serveFile(res, file);
  const index = path.join(clientDist, 'index.html');
  if (fs.existsSync(index)) return serveFile(res, index);
  res.writeHead(500, { 'Content-Type': 'text/plain; charset=utf-8' });
  res.end('Chưa build giao diện: chạy "npm run build" trong web-ui');
}

// Chế độ nhiều người dùng: chỉ thấy / đụng được dữ liệu của chính mình (auth tắt thì luôn cho qua).
const convOf = (req, id) => {
  const c = getConversation(id);
  return canAccess(req.user, c) ? c : null;
};
const projectOf = (req, id) => {
  const p = getProject(id);
  return canAccess(req.user, p) ? p : null;
};

// Khoảng thời gian ?from=&to= (ISO) cho thống kê token.
function usageRange(url) {
  const iso = (v) => (v && !Number.isNaN(Date.parse(v)) ? new Date(v).toISOString() : null);
  return { from: iso(url.searchParams.get('from')), to: iso(url.searchParams.get('to')) };
}

// Loại hội thoại theo màn hình chat: 'flyer' = nghiệp vụ tờ rơi, 'shusei' = 修正リストチェック.
const CONV_KINDS = ['flyer', 'shusei'];

const routes = [
  // ---------- đăng nhập ----------
  ['POST', /^\/api\/auth\/login$/, async (req, res) => {
    if (!auth.enabled) return sendJson(res, 400, { error: 'Chế độ này không dùng đăng nhập' });
    const { username, password } = await readJson(req);
    const { token, user } = login(username, password, clientIp(req));
    res.setHeader('Set-Cookie', sessionCookie(token));
    sendJson(res, 200, { user });
  }],

  ['POST', /^\/api\/auth\/logout$/, async (req, res) => {
    logout(req);
    res.setHeader('Set-Cookie', clearCookie());
    sendJson(res, 200, { ok: true });
  }],

  ['GET', /^\/api\/auth\/me$/, (req, res) => {
    if (!auth.enabled) return sendJson(res, 200, { enabled: false, user: null });
    const u = sessionUser(req);
    if (!u) return sendJson(res, 401, { enabled: true, error: 'Chưa đăng nhập' });
    sendJson(res, 200, { enabled: true, user: publicUser(u) });
  }],

  ['POST', /^\/api\/auth\/password$/, async (req, res) => {
    const { current, next } = await readJson(req);
    changePassword(req.user, current, next, requestTokenHash(req));
    sendJson(res, 200, { user: publicUser(getUser(req.user.id)) });
  }],

  // ---------- admin: cấp tài khoản, xoá người dùng, đo token ----------
  ['GET', /^\/api\/admin\/users$/, (req, res) => {
    const counts = new Map();
    for (const c of listConversations()) counts.set(ownerOf(c), (counts.get(ownerOf(c)) ?? 0) + 1);
    sendJson(res, 200, listUsers().map((u) => ({ ...u, conversationCount: counts.get(u.id) ?? 0 })));
  }],

  ['POST', /^\/api\/admin\/users$/, async (req, res) => {
    const { username, displayName, role } = await readJson(req);
    sendJson(res, 201, createUser({ username, displayName, role }));
  }],

  ['POST', /^\/api\/admin\/users\/([\w-]+)\/reset-password$/, async (req, res, [id]) => {
    sendJson(res, 200, { password: resetPassword(id) });
  }],

  // Xoá tài khoản cùng hội thoại, file tải lên, project của người đó. Kết quả trên Desktop và sổ token giữ nguyên.
  ['DELETE', /^\/api\/admin\/users\/([\w-]+)$/, (req, res, [id]) => {
    const convs = listConversations().filter((c) => ownerOf(c) === id);
    const projects = listProjects().filter((p) => ownerOf(p) === id);
    deleteUser(id, req.user.id);
    for (const c of convs) {
      stop(c.id);
      deleteConversation(c.id);
    }
    for (const p of projects) deleteProject(p.id);
    sendJson(res, 200, { ok: true, conversations: convs.length, projects: projects.length });
  }],

  ['GET', /^\/api\/admin\/usage$/, (req, res, _m, url) => {
    const summary = summarizeUsage({ ...usageRange(url), defaultOwner: defaultOwnerId() });
    const known = new Map(listUsers().map((u) => [u.id, u]));
    summary.users = summary.users.map((u) => ({
      ...u,
      username: known.get(u.userId)?.username ?? u.username,
      displayName: known.get(u.userId)?.displayName ?? null,
      deleted: !known.has(u.userId),
    }));
    sendJson(res, 200, summary);
  }],

  ['GET', /^\/api\/admin\/usage\/([\w-]+)$/, (req, res, [id], url) =>
    sendJson(res, 200, userTurns(id, { ...usageRange(url), defaultOwner: defaultOwnerId() }))],

  // ---------- giao diện ----------
  ['GET', /^\/api\/config$/, async (req, res) =>
    sendJson(res, 200, { models: await getModels(), defaultModel: config.defaultModel, auth: authStatus(), projectRoot: paths.projectRoot, resultsDir: flyerResultsDir, claudePath: claudePath || '(bản đóng gói trong SDK)' })],

  // Chức năng có sẵn: chỉ tên, không có đường dẫn / câu lệnh prompt (người dùng 2026-11-13).
  ['GET', /^\/api\/prompts$/, (req, res) => sendJson(res, 200, publicPrompts())],

  ['GET', /^\/api\/conversations$/, (req, res) => sendJson(res, 200, mine(req.user, listConversations()))],

  ['POST', /^\/api\/conversations$/, async (req, res) => {
    const { projectId, kind } = await readJson(req);
    // Màn hình riêng (修正リストチェック = 'shusei') có lịch sử riêng; giá trị lạ → 'flyer'.
    const k = CONV_KINDS.includes(kind) ? kind : 'flyer';
    // Project chỉ nhận hội thoại cùng màn hình (kind).
    const proj = projectOf(req, projectId);
    const conv = createConversation({ projectId: proj && kindOf(proj) === k ? projectId : null, ownerId: req.user?.id ?? null, kind: k });
    sendJson(res, 201, { id: conv.id, title: conv.title, projectId: conv.projectId, kind: conv.kind ?? 'flyer', createdAt: conv.createdAt, updatedAt: conv.updatedAt });
  }],

  // ---------- projects ----------
  ['GET', /^\/api\/projects$/, (req, res) => sendJson(res, 200, mine(req.user, listProjects()))],

  ['POST', /^\/api\/projects$/, async (req, res) => {
    const { name, description, kind } = await readJson(req);
    if (!String(name ?? '').trim()) return sendJson(res, 400, { error: 'Thiếu tên project' });
    sendJson(res, 201, createProject({ name, description, ownerId: req.user?.id ?? null, kind: CONV_KINDS.includes(kind) ? kind : 'flyer' }));
  }],

  ['GET', /^\/api\/projects\/([\w-]+)$/, (req, res, [id]) => {
    const p = projectOf(req, id);
    if (!p) return sendJson(res, 404, { error: 'Không tìm thấy project' });
    sendJson(res, 200, { ...projectDetail(p), conversations: mine(req.user, listConversations()).filter((c) => c.projectId === id) });
  }],

  // Lịch sử List đã nạp (list-db): kho chung mọi tài khoản, ai đăng nhập cũng xem được (không cần project).
  ['GET', /^\/api\/list-history$/, (req, res) => sendJson(res, 200, listIssues())],
  ['GET', /^\/api\/list-history\/(\d{3,5})$/, (req, res, [issue]) => sendJson(res, 200, listHistory(issue))],
  // Lịch sử List của hệ 万代 (shusei-check): kho chia theo tuần (2026-36w…), chung mọi tài khoản.
  ['GET', /^\/api\/shusei\/list-history$/, (req, res) => sendJson(res, 200, shuseiListWeeks())],
  ['GET', /^\/api\/shusei\/list-history\/(\d{4}-\d{1,2}w)$/, (req, res, [key]) => sendJson(res, 200, shuseiListHistory(key))],

  // Thư mục kết quả cũ trên máy (để thêm vào project): Desktop\チラシ点検結果, output\pdf, ket-qua.
  // ?kind=shusei: thư mục kết quả của hệ 修正リスト (`resultDirs` trong config.json, vd D:\shusei-check\結果).
  ['GET', /^\/api\/result-folders$/, (req, res, _m, url) => {
    const roots = url.searchParams.get('kind') === 'shusei'
      ? extraResultDirs.map((dir) => ({ dir, source: path.basename(dir) }))
      : [
        { dir: flyerResultsDir, source: 'チラシ点検結果' },
        { dir: path.join(paths.projectRoot, 'output', 'pdf'), source: 'output/pdf' },
        { dir: path.join(paths.projectRoot, 'ket-qua'), source: 'ket-qua' },
      ];
    const allowed = userRoots(req.user);
    const out = [];
    for (const { dir, source } of roots) {
      let entries = [];
      try {
        entries = fs.readdirSync(dir, { withFileTypes: true });
      } catch {}
      for (const e of entries) {
        if (!e.isDirectory()) continue;
        const full = path.join(dir, e.name);
        if (allowed && !isServablePath(full, allowed)) continue;
        try {
          out.push({ name: e.name, path: full, source, mtime: fs.statSync(full).mtime.toISOString() });
        } catch {}
      }
    }
    sendJson(res, 200, out.sort((a, b) => b.mtime.localeCompare(a.mtime)));
  }],

  ['POST', /^\/api\/projects\/([\w-]+)\/jobs$/, async (req, res, [id]) => {
    const p = projectOf(req, id);
    if (!p) return sendJson(res, 404, { error: 'Không tìm thấy project' });
    const { path: dir } = await readJson(req);
    if (!dir || !isServablePath(dir, userRoots(req.user)) || !fs.existsSync(dir) || !fs.statSync(dir).isDirectory()) return sendJson(res, 400, { error: 'Thư mục không hợp lệ' });
    const job = addJobDir(p, dir);
    saveProject(p);
    sendJson(res, 201, job);
  }],

  ['DELETE', /^\/api\/projects\/([\w-]+)\/jobs\/([\w-]+)$/, (req, res, [id, jid]) => {
    const p = projectOf(req, id);
    if (!p) return sendJson(res, 404, { error: 'Không tìm thấy project' });
    sendJson(res, 200, { ok: removeJob(p, jid) });
  }],

  ['PATCH', /^\/api\/projects\/([\w-]+)$/, async (req, res, [id]) => {
    const p = projectOf(req, id);
    if (!p) return sendJson(res, 404, { error: 'Không tìm thấy project' });
    const { name, description } = await readJson(req);
    if (typeof name === 'string' && name.trim()) p.name = name.trim().slice(0, 100);
    if (typeof description === 'string') p.description = description.slice(0, 4000);
    saveProject(p);
    sendJson(res, 200, { ok: true });
  }],

  ['DELETE', /^\/api\/projects\/([\w-]+)$/, (req, res, [id]) => {
    if (!projectOf(req, id)) return sendJson(res, 404, { error: 'Không tìm thấy project' });
    // Hội thoại vẫn giữ, chỉ bỏ liên kết với project.
    for (const c of listConversations().filter((c) => c.projectId === id)) {
      const conv = getConversation(c.id);
      conv.projectId = null;
      saveConversation(conv);
    }
    deleteProject(id);
    sendJson(res, 200, { ok: true });
  }],

  // Thêm báo cáo .md thủ công: body là nội dung file, tên qua ?name=
  ['PUT', /^\/api\/projects\/([\w-]+)\/reports$/, async (req, res, [id], url) => {
    const p = projectOf(req, id);
    if (!p) return sendJson(res, 404, { error: 'Không tìm thấy project' });
    const name = path.basename(url.searchParams.get('name') || 'bao-cao.md');
    const content = await readBody(req, 50 << 20);
    const entry = addReportFile(p, { name, content, jobName: '' });
    saveProject(p);
    sendJson(res, 201, entry);
  }],

  ['DELETE', /^\/api\/projects\/([\w-]+)\/reports\/([\w-]+)$/, (req, res, [id, rid]) => {
    const p = projectOf(req, id);
    if (!p) return sendJson(res, 404, { error: 'Không tìm thấy project' });
    sendJson(res, 200, { ok: removeReport(p, rid) });
  }],

  ['GET', /^\/api\/conversations\/([\w-]+)$/, (req, res, [id]) => {
    const conv = convOf(req, id);
    if (!conv) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    sendJson(res, 200, { ...conv, run: runState(id) });
  }],

  ['PATCH', /^\/api\/conversations\/([\w-]+)$/, async (req, res, [id]) => {
    const conv = convOf(req, id);
    if (!conv) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    const { title, projectId } = await readJson(req);
    if (typeof title === 'string' && title.trim()) conv.title = title.trim().slice(0, 100);
    // Project chỉ nhận hội thoại cùng màn hình (kind).
    const target = projectId ? projectOf(req, projectId) : null;
    if (projectId !== undefined && (projectId === null || (target && kindOf(target) === kindOf(conv))) && projectId !== conv.projectId) {
      conv.projectId = projectId;
      // Chuyển vào project: lưu luôn các báo cáo đã có của hội thoại.
      if (projectId) for (const m of conv.messages) if (m.outputs) addReportsFromOutputs(projectId, conv.id, m.outputs);
    }
    saveConversation(conv);
    sendJson(res, 200, { ok: true });
  }],

  ['DELETE', /^\/api\/conversations\/([\w-]+)$/, (req, res, [id]) => {
    if (!convOf(req, id)) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    stop(id);
    deleteConversation(id);
    sendJson(res, 200, { ok: true });
  }],

  // Upload: body là nội dung file thô, tên file gốc qua query ?name=
  // ?enc=b64: body là base64 của file — tường lửa của zrok đôi khi chặn nhầm (403) dữ liệu PDF thô.
  ['PUT', /^\/api\/conversations\/([\w-]+)\/uploads$/, async (req, res, [id], url) => {
    if (!convOf(req, id)) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    const name = url.searchParams.get('name') || '';
    const dest = uploadPath(id, name);
    const raw = await readBody(req, 700 << 20);
    const buf = url.searchParams.get('enc') === 'b64' ? Buffer.from(raw.toString('latin1'), 'base64') : raw;
    if (buf.length > 500 << 20) throw Object.assign(new Error('Body quá lớn'), { status: 413 });
    fs.writeFileSync(dest, buf);
    sendJson(res, 201, { name: path.basename(dest), path: dest, size: buf.length });
  }],

  ['POST', /^\/api\/conversations\/([\w-]+)\/messages$/, async (req, res, [id]) => {
    if (!convOf(req, id)) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    const { text = '', attachments = [], model: wantModel, effort: wantEffort, lang, autoApprove = true, feature: featureId = null } = await readJson(req);
    // 「Chọn chức năng」: mã chức năng (tên file prompt) phải có và thuộc màn hình của hội thoại.
    const feature = featureId ? findFeature(featureId) : null;
    if (featureId && (!feature || (feature.screen ?? 'flyer') !== (convOf(req, id).kind ?? 'flyer'))) return sendJson(res, 400, { error: 'Chức năng không hợp lệ' });
    const models = await getModels();
    const m = models.find((x) => x.id === wantModel) ?? models.find((x) => x.id === config.defaultModel) ?? models[0];
    const effort = m.efforts.includes(wantEffort) ? wantEffort : m.defaultEffort;
    const allowed = userRoots(req.user);
    const files = attachments.filter((a) => a?.path && isServablePath(a.path, allowed) && fs.existsSync(a.path)).map(({ name, path: p, size }) => ({ name, path: p, size }));
    if (!String(text).trim() && !files.length && !feature) return sendJson(res, 400, { error: 'Tin nhắn trống' });
    startTurn(id, { text: String(text), feature, attachments: files, model: m.id, effort, lang: feature ? feature.lang : textLanguage(text), autoApprove: autoApprove !== false });
    sendJson(res, 202, { ok: true });
  }],

  ['GET', /^\/api\/conversations\/([\w-]+)\/events$/, (req, res, [id]) => {
    const conv = convOf(req, id);
    if (!conv) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    res.writeHead(200, { 'Content-Type': 'text/event-stream; charset=utf-8', 'Cache-Control': 'no-store', Connection: 'keep-alive' });
    // Gửi toàn bộ trạng thái trước rồi mới đăng ký: sự kiện sau thời điểm này áp thêm lên trên, không trùng.
    res.write(`data: ${JSON.stringify({ type: 'state', conversation: conv, run: runState(id) })}\n\n`);
    subscribe(id, res);
    const ping = setInterval(() => res.write(': ping\n\n'), 15000);
    res.on('close', () => clearInterval(ping));
  }],

  ['POST', /^\/api\/conversations\/([\w-]+)\/stop$/, async (req, res, [id]) => {
    await readJson(req);
    if (!convOf(req, id)) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    sendJson(res, 200, { ok: stop(id) });
  }],

  ['POST', /^\/api\/conversations\/([\w-]+)\/auto-approve$/, async (req, res, [id]) => {
    const { on } = await readJson(req);
    if (!convOf(req, id)) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    sendJson(res, 200, { ok: setAutoApprove(id, !!on) });
  }],

  ['POST', /^\/api\/conversations\/([\w-]+)\/permissions\/([\w-]+)$/, async (req, res, [id, reqId]) => {
    const body = await readJson(req);
    if (!convOf(req, id)) return sendJson(res, 404, { error: 'Không tìm thấy hội thoại' });
    sendJson(res, 200, { ok: answerPermission(id, reqId, body) });
  }],

  ['GET', /^\/api\/files$/, (req, res, _m, url) => {
    const p = url.searchParams.get('path') || '';
    if (!isServablePath(p, userRoots(req.user))) return sendJson(res, 403, { error: 'Không được phép đọc file này' });
    serveFile(res, path.resolve(p), { download: url.searchParams.has('download') });
  }],

  // Mở thư mục kết quả bằng Explorer (máy local).
  ['POST', /^\/api\/open-folder$/, async (req, res) => {
    const { path: p } = await readJson(req);
    if (!p || !isServablePath(p, userRoots(req.user)) || !fs.existsSync(p)) return sendJson(res, 403, { error: 'Không mở được thư mục này' });
    const target = fs.statSync(p).isDirectory() ? p : path.dirname(p);
    spawn(process.platform === 'win32' ? 'explorer.exe' : 'xdg-open', [target], { detached: true, stdio: 'ignore' }).unref();
    sendJson(res, 200, { ok: true });
  }],

  // ---------- 掲載商品リスト: chia List theo bản và theo ngày (mọi tài khoản) ----------
  ...listAllocRoutes({ sendJson, readJson, serveFile }),
];

const PUBLIC_API = new Set(['/api/auth/login', '/api/auth/logout', '/api/auth/me']);

async function handle(req, res) {
  // Chặn DNS rebinding: chỉ nhận request gửi tới localhost.
  const host = String(req.headers.host || '').replace(/:\d+$/, '');
  if (!['localhost', '127.0.0.1'].includes(host)) {
    res.writeHead(403);
    return res.end();
  }
  const url = new URL(req.url, `http://${req.headers.host}`);
  try {
    // Hook của Codex (codex-hook.mjs, cùng máy) — không qua phiên đăng nhập mà qua token bí mật của tiến trình
    // server; server còn mở ra ngoài qua zrok nên thiếu / sai token là 403.
    if (url.pathname === '/internal/codex-hook' && req.method === 'POST') {
      const got = Buffer.from(String(req.headers['x-marker-hook-token'] ?? ''));
      const want = Buffer.from(hookToken);
      if (got.length !== want.length || !timingSafeEqual(got, want)) return sendJson(res, 403, { error: 'forbidden' });
      const { conv, input } = await readJson(req);
      return sendJson(res, 200, await handleCodexHook(String(conv ?? ''), input ?? {}));
    }
    // Hook của agy (agy-hook.mjs, job Gemini) — cùng token bí mật như hook của Codex.
    if (url.pathname === '/internal/agy-hook' && req.method === 'POST') {
      const got = Buffer.from(String(req.headers['x-marker-hook-token'] ?? ''));
      const want = Buffer.from(hookToken);
      if (got.length !== want.length || !timingSafeEqual(got, want)) return sendJson(res, 403, { error: 'forbidden' });
      const { conv, event, input } = await readJson(req);
      return sendJson(res, 200, await handleAgyHook(String(conv ?? ''), String(event ?? ''), input ?? {}));
    }
    if (url.pathname.startsWith('/api/')) {
      // Chế độ nhiều người dùng: mọi API (trừ đăng nhập / kiểm tra phiên) cần phiên hợp lệ.
      req.user = null;
      if (auth.enabled && !PUBLIC_API.has(url.pathname)) {
        migrateOwners();
        req.user = sessionUser(req);
        if (!req.user) return sendJson(res, 401, { error: 'Chưa đăng nhập', code: 'auth' });
        if (req.user.mustChangePassword && !url.pathname.startsWith('/api/auth/')) return sendJson(res, 403, { error: 'Cần đổi mật khẩu trước', code: 'password' });
        if (url.pathname.startsWith('/api/admin/') && req.user.role !== 'admin') return sendJson(res, 403, { error: 'Chỉ admin được dùng chức năng này' });
      }
      for (const [method, re, handler] of routes) {
        const m = url.pathname.match(re);
        if (m && req.method === method) return await handler(req, res, m.slice(1), url);
      }
      return sendJson(res, 404, { error: 'Không có API này' });
    }
    serveClient(res, url.pathname);
  } catch (err) {
    if (!err.status || err.status >= 500) console.error(err);
    if (!res.headersSent) sendJson(res, err.status || 500, { error: err.message || String(err) });
    else res.end();
  }
}

// Chạy HTTP server (chỉ 127.0.0.1). port = 0: để hệ điều hành chọn cổng trống.
// enableAuth: chế độ trình duyệt nhiều người dùng (cli.mjs); ứng dụng desktop không bật.
export function startServer({ port = 0, host = '127.0.0.1', auth: enableAuth = false } = {}) {
  auth.enabled = !!enableAuth;
  if (auth.enabled) {
    const n = migrateOwners();
    if (n) console.log(`Đã gán ${n} hội thoại / project cũ cho admin đầu tiên.`);
    if (!defaultOwnerId()) console.log('Chưa có tài khoản admin: chạy "env\\node\\node.exe web-ui\\server\\src\\users-cli.mjs add-admin <tên>".');
    const legacy = importLegacyUsage(listConversations().map((c) => getConversation(c.id)));
    if (legacy) console.log(`Đã nhập ${legacy} lượt cũ (chỉ có chi phí ước tính) vào sổ token.`);
  }
  try {
    const n = backfillProjects();
    if (n) console.log(`Đã đưa ${n} hội thoại có kết quả kiểm tra vào project theo kỳ.`);
  } catch (err) {
    console.error('Không gắn được project theo kỳ:', err?.message || err);
  }
  return new Promise((resolve, reject) => {
    const server = http.createServer(handle);
    server.once('error', reject);
    server.listen(port, host, () => {
      setHookPort(server.address().port);
      setAgyHookPort(server.address().port);
      resolve({ server, port: server.address().port });
    });
  });
}
