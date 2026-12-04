// Dựng server thật trên cổng trống với thư mục dữ liệu tạm (không đụng dữ liệu thật).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..');

export async function startTestServer({ auth = true } = {}) {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-test-data-'));
  const { configure } = await import('../src/paths.mjs');
  configure({ projectRoot, dataDir });
  const { startServer } = await import('../src/server.mjs');
  const { server, port } = await startServer({ port: 0, auth });
  const base = `http://localhost:${port}`;
  const close = () => {
    server.closeAllConnections?.();
    server.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  };
  return { base, dataDir, close };
}

// Client HTTP nhỏ giữ cookie phiên như trình duyệt.
export function client(base) {
  let cookie = '';
  const call = async (method, url, body, { raw = false } = {}) => {
    const headers = {};
    if (cookie) headers.cookie = cookie;
    let payload;
    if (body !== undefined) {
      if (raw) payload = body;
      else {
        headers['content-type'] = 'application/json';
        payload = JSON.stringify(body);
      }
    }
    const res = await fetch(base + url, { method, headers, body: payload });
    const set = res.headers.get('set-cookie');
    if (set) cookie = set.split(';')[0].endsWith('=') ? '' : set.split(';')[0];
    const text = await res.text();
    let data = null;
    try {
      data = JSON.parse(text);
    } catch {}
    return { status: res.status, data, text };
  };
  return {
    get: (u) => call('GET', u),
    post: (u, b = {}) => call('POST', u, b),
    patch: (u, b = {}) => call('PATCH', u, b),
    del: (u) => call('DELETE', u),
    put: (u, buf) => call('PUT', u, buf, { raw: true }),
    async login(username, password) {
      const r = await call('POST', '/api/auth/login', { username, password });
      if (r.status !== 200) throw new Error(`login ${username}: ${r.status} ${r.text}`);
      return r.data.user;
    },
  };
}

// Tạo tài khoản đã đổi mật khẩu (sẵn sàng dùng) trực tiếp qua auth.mjs.
export async function makeUser(username, role = 'user', password = 'mat-khau-123') {
  const a = await import('../src/auth.mjs');
  const { user } = a.createUser({ username, role, password });
  const u = a.getUser(user.id);
  u.mustChangePassword = false;
  return { ...user, password };
}
