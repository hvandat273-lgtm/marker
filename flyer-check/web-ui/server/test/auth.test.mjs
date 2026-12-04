// Chế độ nhiều người dùng: đăng nhập, phiên, tách dữ liệu theo người, admin.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { after, before, describe, test } from 'node:test';
import { client, makeUser, startTestServer } from './helpers.mjs';

let srv;
let admin;
let alice;
let bob;
before(async () => {
  srv = await startTestServer({ auth: true });
  admin = await makeUser('admin', 'admin');
  alice = await makeUser('alice');
  bob = await makeUser('bob');
});
after(() => srv.close());

describe('mật khẩu và đăng nhập', () => {
  test('băm scrypt, kiểm tra đúng/sai', async () => {
    const { hashPassword, verifyPassword, generatePassword } = await import('../src/auth.mjs');
    const h = hashPassword('abc12345');
    assert.match(h, /^scrypt\$/);
    assert.equal(verifyPassword('abc12345', h), true);
    assert.equal(verifyPassword('abc12346', h), false);
    assert.equal(generatePassword().length, 12);
  });

  test('chưa đăng nhập: API trả 401, trang tĩnh vẫn tải', async () => {
    const c = client(srv.base);
    assert.equal((await c.get('/api/conversations')).status, 401);
    assert.equal((await c.get('/api/auth/me')).status, 401);
    assert.equal((await c.get('/api/files?path=x')).status, 401);
    assert.notEqual((await c.get('/')).status, 401);
  });

  test('sai mật khẩu 5 lần thì khoá tạm, đúng mật khẩu cũng bị từ chối', async () => {
    await makeUser('locky', 'user', 'dung-mat-khau');
    const c = client(srv.base);
    for (let i = 0; i < 5; i++) assert.equal((await c.post('/api/auth/login', { username: 'locky', password: 'sai' })).status, 401);
    const r = await c.post('/api/auth/login', { username: 'locky', password: 'dung-mat-khau' });
    assert.equal(r.status, 429);
  });

  test('tài khoản mới phải đổi mật khẩu trước khi dùng; đổi xong các phiên khác bị đăng xuất', async () => {
    const { createUser } = await import('../src/auth.mjs');
    const { password } = createUser({ username: 'newbie' });
    const c1 = client(srv.base);
    const c2 = client(srv.base);
    await c1.login('newbie', password);
    await c2.login('newbie', password);
    const blocked = await c1.get('/api/conversations');
    assert.equal(blocked.status, 403);
    assert.equal(blocked.data.code, 'password');
    assert.equal((await c1.post('/api/auth/password', { current: password, next: 'ngan' })).status, 400);
    assert.equal((await c1.post('/api/auth/password', { current: password, next: 'mat-khau-moi-1' })).status, 200);
    assert.equal((await c1.get('/api/conversations')).status, 200);
    assert.equal((await c2.get('/api/conversations')).status, 401);
  });

  test('đăng xuất xoá phiên', async () => {
    const c = client(srv.base);
    await c.login('alice', alice.password);
    await c.post('/api/auth/logout');
    assert.equal((await c.get('/api/conversations')).status, 401);
  });
});

describe('tách dữ liệu theo người', () => {
  let a;
  let b;
  let convA;
  let uploadA;
  before(async () => {
    a = client(srv.base);
    b = client(srv.base);
    await a.login('alice', alice.password);
    await b.login('bob', bob.password);
    convA = (await a.post('/api/conversations', {})).data;
    uploadA = (await a.put(`/api/conversations/${convA.id}/uploads?name=list.pdf`, Buffer.from('%PDF-1.4 test'))).data;
  });

  test('người khác không thấy và không đụng được hội thoại', async () => {
    assert.ok((await a.get('/api/conversations')).data.some((c) => c.id === convA.id));
    assert.ok(!(await b.get('/api/conversations')).data.some((c) => c.id === convA.id));
    for (const r of [
      await b.get(`/api/conversations/${convA.id}`),
      await b.get(`/api/conversations/${convA.id}/events`),
      await b.patch(`/api/conversations/${convA.id}`, { title: 'x' }),
      await b.put(`/api/conversations/${convA.id}/uploads?name=x.pdf`, Buffer.from('x')),
      await b.post(`/api/conversations/${convA.id}/messages`, { text: 'hi' }),
      await b.post(`/api/conversations/${convA.id}/stop`),
      await b.post(`/api/conversations/${convA.id}/auto-approve`, { on: true }),
      await b.post(`/api/conversations/${convA.id}/permissions/x`, { decision: 'allow' }),
      await b.del(`/api/conversations/${convA.id}`),
    ]) assert.equal(r.status, 404, r.text);
    assert.equal((await a.get(`/api/conversations/${convA.id}`)).status, 200);
  });

  test('file tải lên chỉ chủ đọc được; thư mục dữ liệu bị chặn với mọi người', async () => {
    const q = `/api/files?path=${encodeURIComponent(uploadA.path)}`;
    assert.equal((await a.get(q)).status, 200);
    assert.equal((await b.get(q)).status, 403);
    for (const f of ['users.json', 'sessions.json', path.join('conversations', `${convA.id}.json`)]) {
      assert.equal((await a.get(`/api/files?path=${encodeURIComponent(path.join(srv.dataDir, f))}`)).status, 403, f);
    }
  });

  test('project riêng; project tự tạo theo kỳ riêng từng người', async () => {
    const pA = (await a.post('/api/projects', { name: 'Kỳ thử' })).data;
    assert.ok(!(await b.get('/api/projects')).data.some((p) => p.id === pA.id));
    assert.equal((await b.get(`/api/projects/${pA.id}`)).status, 404);
    assert.equal((await b.del(`/api/projects/${pA.id}`)).status, 404);
    // b không gắn được hội thoại của mình vào project của a
    const convB = (await b.post('/api/conversations', { projectId: pA.id })).data;
    assert.equal(convB.projectId, null);

    const { issueProject } = await import('../src/projects.mjs');
    const p1 = issueProject('9999', alice.id);
    const p2 = issueProject('9999', bob.id);
    assert.notEqual(p1.id, p2.id);
    assert.equal(issueProject('9999', alice.id).id, p1.id);
  });

  test('người dùng thường không vào được API admin', async () => {
    assert.equal((await b.get('/api/admin/users')).status, 403);
    assert.equal((await b.get('/api/admin/usage')).status, 403);
  });
});

describe('admin', () => {
  let ad;
  before(async () => {
    ad = client(srv.base);
    await ad.login('admin', admin.password);
  });

  test('cấp tài khoản và cấp lại mật khẩu (mật khẩu tạm dùng được, phải đổi)', async () => {
    const r = await ad.post('/api/admin/users', { username: 'Carol', displayName: 'Chị Carol', role: 'user' });
    assert.equal(r.status, 201);
    assert.equal(r.data.user.username, 'carol');
    assert.equal(r.data.user.mustChangePassword, true);
    assert.equal((await ad.post('/api/admin/users', { username: 'carol' })).status, 409);
    assert.equal((await ad.post('/api/admin/users', { username: 'ab' })).status, 400);
    const c = client(srv.base);
    await c.login('carol', r.data.password);
    const reset = await ad.post(`/api/admin/users/${r.data.user.id}/reset-password`);
    assert.equal(reset.status, 200);
    assert.equal((await c.get('/api/auth/me')).status, 401, 'phiên cũ bị xoá khi cấp lại mật khẩu');
    await c.login('carol', reset.data.password);
  });

  test('không xoá được chính mình hay admin cuối cùng', async () => {
    assert.equal((await ad.del(`/api/admin/users/${admin.id}`)).status, 400);
    const { deleteUser } = await import('../src/auth.mjs');
    assert.throws(() => deleteUser(admin.id, alice.id), /admin cuối/);
  });

  test('xoá người dùng xoá hội thoại + project của họ, giữ sổ token', async () => {
    const dave = await makeUser('dave');
    const d = client(srv.base);
    await d.login('dave', dave.password);
    const conv = (await d.post('/api/conversations', {})).data;
    const proj = (await d.post('/api/projects', { name: 'P dave' })).data;
    const { recordUsage, readUsage } = await import('../src/usage.mjs');
    recordUsage({ userId: dave.id, username: 'dave', convId: conv.id, status: 'done', perModel: { m: { inputTokens: 5, outputTokens: 1, cacheReadTokens: 0, cacheWriteTokens: 0, costUsd: 0.01 } } });
    const r = await ad.del(`/api/admin/users/${dave.id}`);
    assert.equal(r.status, 200);
    assert.deepEqual([r.data.conversations, r.data.projects], [1, 1]);
    assert.equal(fs.existsSync(path.join(srv.dataDir, 'conversations', `${conv.id}.json`)), false);
    assert.equal(fs.existsSync(path.join(srv.dataDir, 'projects', proj.id)), false);
    assert.ok(readUsage().some((e) => e.userId === dave.id));
    assert.equal((await d.get('/api/auth/me')).status, 401);
    const usage = (await ad.get('/api/admin/usage')).data;
    const row = usage.users.find((u) => u.userId === dave.id);
    assert.equal(row.deleted, true);
    assert.equal(row.inputTokens, 5);
  });

  test('danh sách người dùng có số hội thoại, không có mật khẩu', async () => {
    const list = (await ad.get('/api/admin/users')).data;
    const a = list.find((u) => u.username === 'alice');
    assert.ok(a.conversationCount >= 1);
    assert.ok(list.every((u) => !('passwordHash' in u)));
  });
});
