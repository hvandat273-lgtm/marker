// Tài khoản và phiên đăng nhập của chế độ trình duyệt (nhiều người dùng qua link zrok).
// Ứng dụng desktop không bật: auth.enabled = false thì mọi request coi như một người dùng, thấy toàn bộ dữ liệu.
import { createHash, randomBytes, randomUUID, scryptSync, timingSafeEqual } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { paths } from './paths.mjs';

export const auth = { enabled: false };

const SESSION_MS = 14 * 24 * 3600 * 1000;
const LOCK_AFTER = 5;
const LOCK_MS = 15 * 60 * 1000;
const IP_LIMIT = 20;
const COOKIE = 'fc_session';
export const USERNAME_RE = /^[a-z0-9._-]{3,32}$/;
export const MIN_PASSWORD = 8;

const usersFile = () => path.join(paths.dataDir, 'users.json');
const sessionsFile = () => path.join(paths.dataDir, 'sessions.json');

function readJsonFile(file, fallback) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch {
    return fallback;
  }
}

function writeJsonFile(file, data) {
  const tmp = `${file}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(data, null, 1));
  try {
    fs.renameSync(tmp, file);
  } catch {
    fs.writeFileSync(file, JSON.stringify(data, null, 1));
    fs.rmSync(tmp, { force: true });
  }
}

// ---------- tài khoản ----------

// Đọc lại khi file đổi: users-cli.mjs có thể sửa file trong lúc server đang chạy.
let users = [];
let usersMtime = -1;
function loadUsers() {
  let mtime = 0;
  try {
    mtime = fs.statSync(usersFile()).mtimeMs;
  } catch {}
  if (mtime !== usersMtime) {
    users = readJsonFile(usersFile(), []);
    usersMtime = mtime;
  }
  return users;
}
function saveUsers() {
  writeJsonFile(usersFile(), users);
  usersMtime = fs.statSync(usersFile()).mtimeMs;
}

export function hashPassword(pw) {
  const salt = randomBytes(16);
  return `scrypt$${salt.toString('base64')}$${scryptSync(String(pw), salt, 64).toString('base64')}`;
}

export function verifyPassword(pw, stored) {
  const [kind, salt, hash] = String(stored ?? '').split('$');
  if (kind !== 'scrypt' || !salt || !hash) return false;
  const want = Buffer.from(hash, 'base64');
  const got = scryptSync(String(pw), Buffer.from(salt, 'base64'), want.length);
  return timingSafeEqual(want, got);
}

// Mật khẩu tạm: bỏ các ký tự dễ nhầm (0/O, 1/l/I).
export function generatePassword(len = 12) {
  const chars = 'abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789';
  const bytes = randomBytes(len);
  return Array.from(bytes, (b) => chars[b % chars.length]).join('');
}

export function publicUser(u) {
  if (!u) return null;
  const { id, username, displayName, role, mustChangePassword = false, createdAt, lastLoginAt = null, lastSeenAt = null } = u;
  return { id, username, displayName, role, mustChangePassword, createdAt, lastLoginAt, lastSeenAt };
}

export const listUsers = () => loadUsers().map(publicUser);
export const getUser = (id) => loadUsers().find((u) => u.id === id) ?? null;
export const findUser = (username) => loadUsers().find((u) => u.username === String(username ?? '').trim().toLowerCase()) ?? null;

// Chủ mặc định của dữ liệu chưa có ownerId (dữ liệu trước khi có tài khoản): admin tạo sớm nhất.
export function defaultOwnerId() {
  const admins = loadUsers().filter((u) => u.role === 'admin').sort((a, b) => a.createdAt.localeCompare(b.createdAt));
  return admins[0]?.id ?? null;
}

const fail = (status, message) => Object.assign(new Error(message), { status });

export function createUser({ username, displayName, role = 'user', password = null }) {
  const name = String(username ?? '').trim().toLowerCase();
  if (!USERNAME_RE.test(name)) throw fail(400, 'Tên đăng nhập 3–32 ký tự: chữ thường không dấu, số, dấu . _ -');
  if (findUser(name)) throw fail(409, 'Tên đăng nhập đã tồn tại');
  if (!['admin', 'user'].includes(role)) throw fail(400, 'Quyền không hợp lệ');
  const temp = password ?? generatePassword();
  const u = {
    id: randomUUID(),
    username: name,
    displayName: String(displayName ?? '').trim().slice(0, 60) || name,
    role,
    passwordHash: hashPassword(temp),
    mustChangePassword: true,
    createdAt: new Date().toISOString(),
    failedLogins: 0,
    lockedUntil: null,
  };
  loadUsers().push(u);
  saveUsers();
  return { user: publicUser(u), password: temp };
}

export function resetPassword(id) {
  const u = getUser(id);
  if (!u) throw fail(404, 'Không tìm thấy người dùng');
  const temp = generatePassword();
  Object.assign(u, { passwordHash: hashPassword(temp), mustChangePassword: true, failedLogins: 0, lockedUntil: null });
  saveUsers();
  revokeSessions(id);
  return temp;
}

export function deleteUser(id, actorId) {
  const u = getUser(id);
  if (!u) throw fail(404, 'Không tìm thấy người dùng');
  if (id === actorId) throw fail(400, 'Không xoá được chính mình');
  if (u.role === 'admin' && loadUsers().filter((x) => x.role === 'admin').length <= 1) throw fail(400, 'Không xoá được admin cuối cùng');
  users = loadUsers().filter((x) => x.id !== id);
  saveUsers();
  revokeSessions(id);
  return publicUser(u);
}

export function changePassword(user, current, next, keepTokenHash) {
  const u = getUser(user.id);
  if (!u || !verifyPassword(current, u.passwordHash)) throw fail(400, 'Mật khẩu hiện tại không đúng');
  if (String(next ?? '').length < MIN_PASSWORD) throw fail(400, `Mật khẩu mới tối thiểu ${MIN_PASSWORD} ký tự`);
  if (next === current) throw fail(400, 'Mật khẩu mới phải khác mật khẩu cũ');
  Object.assign(u, { passwordHash: hashPassword(next), mustChangePassword: false });
  saveUsers();
  revokeSessions(u.id, keepTokenHash);
}

// ---------- đăng nhập ----------

const ipFails = new Map(); // ip -> [thời điểm sai]

export function login(username, password, ip) {
  const now = Date.now();
  const recent = (ipFails.get(ip) ?? []).filter((t) => now - t < LOCK_MS);
  if (recent.length >= IP_LIMIT) throw fail(429, 'Đăng nhập sai quá nhiều lần, thử lại sau 15 phút');
  const u = findUser(username);
  if (u?.lockedUntil && Date.parse(u.lockedUntil) > now) throw fail(429, 'Tài khoản tạm khoá do đăng nhập sai nhiều lần, thử lại sau 15 phút');
  if (!u || !verifyPassword(password, u.passwordHash)) {
    ipFails.set(ip, [...recent, now]);
    if (u) {
      u.failedLogins = (u.failedLogins ?? 0) + 1;
      if (u.failedLogins >= LOCK_AFTER) Object.assign(u, { failedLogins: 0, lockedUntil: new Date(now + LOCK_MS).toISOString() });
      saveUsers();
    }
    throw fail(401, 'Sai tên đăng nhập hoặc mật khẩu');
  }
  Object.assign(u, { failedLogins: 0, lockedUntil: null, lastLoginAt: new Date(now).toISOString(), lastSeenAt: new Date(now).toISOString() });
  saveUsers();
  const token = randomBytes(32).toString('base64url');
  loadSessions().set(tokenHash(token), { userId: u.id, createdAt: now, expiresAt: now + SESSION_MS });
  saveSessions();
  return { token, user: publicUser(u) };
}

// ---------- phiên ----------

const tokenHash = (t) => createHash('sha256').update(String(t)).digest('base64url');

let sessions = null; // tokenHash -> { userId, createdAt, expiresAt }
function loadSessions() {
  if (!sessions) sessions = new Map(Object.entries(readJsonFile(sessionsFile(), {})));
  return sessions;
}
let saveTimer = null;
function saveSessions() {
  clearTimeout(saveTimer);
  saveTimer = null;
  const now = Date.now();
  for (const [h, s] of loadSessions()) if (s.expiresAt < now) sessions.delete(h);
  writeJsonFile(sessionsFile(), Object.fromEntries(sessions));
}
function saveSessionsLater() {
  if (!saveTimer) saveTimer = setTimeout(saveSessions, 60_000);
}

export function revokeSessions(userId, keepHash = null) {
  for (const [h, s] of loadSessions()) if (s.userId === userId && h !== keepHash) sessions.delete(h);
  saveSessions();
}

export function logout(req) {
  const h = requestTokenHash(req);
  if (h && loadSessions().delete(h)) saveSessions();
}

export function requestTokenHash(req) {
  const m = String(req.headers.cookie ?? '').match(new RegExp(`(?:^|;\\s*)${COOKIE}=([^;]+)`));
  return m ? tokenHash(m[1]) : null;
}

// Người dùng của request (null nếu chưa đăng nhập / phiên hết hạn / tài khoản đã xoá). Tự gia hạn phiên.
export function sessionUser(req) {
  const h = requestTokenHash(req);
  const s = h && loadSessions().get(h);
  const now = Date.now();
  if (!s || s.expiresAt < now) return null;
  const u = getUser(s.userId);
  if (!u) return null;
  if (s.expiresAt - now < SESSION_MS - 3600_000) {
    s.expiresAt = now + SESSION_MS;
    saveSessionsLater();
  }
  if (!u.lastSeenAt || now - Date.parse(u.lastSeenAt) > 300_000) {
    u.lastSeenAt = new Date(now).toISOString();
    saveUsers();
  }
  return u;
}

export const sessionCookie = (token) => `${COOKIE}=${token}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=${SESSION_MS / 1000}`;
export const clearCookie = () => `${COOKIE}=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0`;

// IP người dùng: Caddy (zrok) thêm X-Forwarded-For; gọi thẳng localhost thì lấy địa chỉ socket.
export function clientIp(req) {
  return String(req.headers['x-forwarded-for'] ?? '').split(',')[0].trim() || req.socket.remoteAddress || '';
}

export function flushSessions() {
  if (saveTimer) saveSessions();
}
