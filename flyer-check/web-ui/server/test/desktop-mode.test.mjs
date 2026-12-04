// Ứng dụng desktop (auth tắt): không hỏi đăng nhập, thấy toàn bộ dữ liệu như trước khi có tài khoản.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { client, startTestServer } from './helpers.mjs';

let srv;
before(async () => {
  srv = await startTestServer({ auth: false });
});
after(() => srv.close());

test('API chạy không cần đăng nhập, như cũ', async () => {
  const c = client(srv.base);
  assert.deepEqual((await c.get('/api/auth/me')).data, { enabled: false, user: null });
  const conv = (await c.post('/api/conversations', {})).data;
  assert.equal(conv.projectId, null);
  assert.ok((await c.get('/api/conversations')).data.some((x) => x.id === conv.id));
  const up = (await c.put(`/api/conversations/${conv.id}/uploads?name=a.pdf`, Buffer.from('x'))).data;
  assert.equal((await c.get(`/api/files?path=${encodeURIComponent(up.path)}`)).status, 200);
  const p = (await c.post('/api/projects', { name: 'P' })).data;
  assert.equal((await c.get(`/api/projects/${p.id}`)).status, 200);
  assert.equal((await c.post('/api/auth/login', { username: 'x', password: 'y' })).status, 400);
});
