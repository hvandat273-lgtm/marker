// Màn hình chat riêng 「修正リストチェック」: hội thoại mang `kind` ('flyer' mặc định | 'shusei') để client tách lịch sử,
// prompt mang `screen` (preset trong config.json) để mỗi màn hình chỉ đưa ra prompt của nó.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, before, test } from 'node:test';
import { client, projectRoot, startTestServer } from './helpers.mjs';

let srv;
before(async () => {
  srv = await startTestServer({ auth: false });
});
after(() => srv.close());

test('POST /api/conversations nhận kind shusei, mặc định / giá trị lạ → flyer', async () => {
  const c = client(srv.base);
  const shusei = await c.post('/api/conversations', { kind: 'shusei' });
  assert.equal(shusei.status, 201);
  assert.equal(shusei.data.kind, 'shusei');
  const plain = (await c.post('/api/conversations', {})).data;
  assert.equal(plain.kind, 'flyer');
  const bogus = (await c.post('/api/conversations', { kind: 'bogus' })).data;
  assert.equal(bogus.kind, 'flyer');

  const list = (await c.get('/api/conversations')).data;
  const kindOf = (id) => list.find((x) => x.id === id)?.kind;
  assert.equal(kindOf(shusei.data.id), 'shusei');
  assert.equal(kindOf(plain.id), 'flyer');
  assert.equal(kindOf(bogus.id), 'flyer');

  // Hội thoại flyer không ghi `kind` vào file (file cũ giữ nguyên dạng); shusei thì có.
  const file = (id) => JSON.parse(fs.readFileSync(path.join(srv.dataDir, 'conversations', `${id}.json`), 'utf8'));
  assert.equal('kind' in file(plain.id), false);
  assert.equal(file(shusei.data.id).kind, 'shusei');

  // kind không đổi được qua PATCH.
  await c.patch(`/api/conversations/${shusei.data.id}`, { title: 'x', kind: 'flyer' });
  assert.equal((await c.get('/api/conversations')).data.find((x) => x.id === shusei.data.id).kind, 'shusei');
});

test('GET /api/prompts: mỗi prompt có screen theo preset (mặc định flyer)', async () => {
  const { configure } = await import('../src/paths.mjs');
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-test-prompts-'));
  for (const n of ['PROMPT-flyer-business-check.md', 'PROMPT-shusei-check.md', 'PROMPT-khong-co-preset.md']) fs.writeFileSync(path.join(root, n), `# ${n}\n`);
  configure({ projectRoot: root, dataDir: srv.dataDir });
  try {
    const prompts = (await client(srv.base).get('/api/prompts')).data;
    const screenOf = (f) => prompts.find((p) => p.file === f)?.screen;
    assert.ok(prompts.every((p) => ['flyer', 'shusei'].includes(p.screen)));
    assert.equal(screenOf('PROMPT-flyer-business-check.md'), 'flyer');
    assert.equal(screenOf('PROMPT-shusei-check.md'), 'shusei');
    assert.equal(screenOf('PROMPT-khong-co-preset.md'), 'flyer');
  } finally {
    configure({ projectRoot, dataDir: srv.dataDir });
    fs.rmSync(root, { recursive: true, force: true });
  }
});

// Project của màn hình 修正リスト (người dùng 2026-11-13): project mang kind như hội thoại, tự gom theo 折込.
test('project kind shusei: tạo, tự gom theo 折込, chỉ nhận hội thoại cùng loại', async () => {
  const c = client(srv.base);
  const { autoAssignProject } = await import('../src/autoproject.mjs');
  const { orikomiOf, getProject } = await import('../src/projects.mjs');
  const { getConversation } = await import('../src/store.mjs');

  assert.equal(orikomiOf('修正リスト_1101_表ウラ面_大型版_20261112_01'), '1101');
  assert.equal(orikomiOf('1003号_AB面_x'), null);

  // Tạo tay: kind shusei giữ, lạ → flyer.
  const sp = (await c.post('/api/projects', { name: 'S', kind: 'shusei' })).data;
  assert.equal(sp.kind, 'shusei');
  const fp = (await c.post('/api/projects', { name: 'F', kind: 'bogus' })).data;
  assert.equal(fp.kind ?? 'flyer', 'flyer');
  const list = (await c.get('/api/projects')).data;
  assert.equal(list.find((p) => p.id === sp.id).kind, 'shusei');
  assert.equal(list.find((p) => p.id === fp.id).kind, 'flyer');

  // Hội thoại shusei có kết quả → project "1101折込" kind shusei; lượt sau cùng 折込 vào cùng project.
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-shusei-out-'));
  const jobDir = path.join(dir, '修正リスト_1101_表ウラ面_大型版_20261112_01');
  fs.mkdirSync(path.join(jobDir, 'レポート'), { recursive: true });
  fs.writeFileSync(path.join(jobDir, 'レポート', 'r.md'), '# r\n');
  try {
    const s1 = (await c.post('/api/conversations', { kind: 'shusei' })).data;
    const conv1 = getConversation(s1.id);
    const pid = autoAssignProject(conv1, [{ dir: jobDir, name: path.basename(jobDir) }]);
    const p = getProject(pid);
    assert.equal(p.name, '1101折込');
    assert.equal(p.kind, 'shusei');
    assert.equal(p.jobs.length, 1);
    const s2 = (await c.post('/api/conversations', { kind: 'shusei' })).data;
    assert.equal(autoAssignProject(getConversation(s2.id), [{ dir: jobDir, name: path.basename(jobDir) }]), pid);

    // Hội thoại tờ rơi không vào được project shusei (tạo mới hay PATCH), và ngược lại.
    const f1 = (await c.post('/api/conversations', { projectId: pid })).data;
    assert.equal(f1.projectId, null);
    await c.patch(`/api/conversations/${f1.id}`, { projectId: pid });
    assert.equal(getConversation(f1.id).projectId, null);
    const s3 = (await c.post('/api/conversations', { kind: 'shusei', projectId: fp.id })).data;
    assert.equal(s3.projectId, null);
    const s4 = (await c.post('/api/conversations', { kind: 'shusei', projectId: sp.id })).data;
    assert.equal(s4.projectId, sp.id);

    const detail = (await c.get(`/api/projects/${pid}`)).data;
    assert.equal(detail.kind, 'shusei');
    assert.deepEqual(detail.conversations.map((x) => x.id).sort(), [s1.id, s2.id].sort());
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

// 「Chọn chức năng」 (người dùng 2026-11-13): khách hàng không thấy file prompt / câu `@…PROMPT-….md`.
test('chức năng: /api/prompts không lộ đường dẫn, câu lệnh; mã sai / sai màn hình → 400', async () => {
  const c = client(srv.base);
  const prompts = (await c.get('/api/prompts')).data;
  assert.ok(prompts.length > 0);
  for (const p of prompts) {
    assert.equal('rel' in p, false);
    assert.equal('text' in p, false);
    assert.ok(p.label && p.file && p.screen);
  }
  const shuseiFeature = prompts.find((p) => p.screen === 'shusei');
  const flyerConv = (await c.post('/api/conversations', {})).data;
  const bad = await c.post(`/api/conversations/${flyerConv.id}/messages`, { text: 'x', feature: 'PROMPT-khong-co.md' });
  assert.equal(bad.status, 400);
  if (shuseiFeature) {
    const wrong = await c.post(`/api/conversations/${flyerConv.id}/messages`, { text: '', feature: shuseiFeature.file });
    assert.equal(wrong.status, 400);
  }
});

test('chức năng: câu gửi AI = câu lệnh + câu tự gõ; hội thoại cũ tách @…PROMPT thành tên chức năng', async () => {
  const { featurePrompt, hidePromptMentions } = await import('../src/feature.mjs');
  const f = { file: 'PROMPT-x.md', label: 'X', text: 'làm theo @D:/a/PROMPT-x.md' };
  assert.equal(featurePrompt(f, ''), 'làm theo @D:/a/PROMPT-x.md');
  assert.equal(featurePrompt(f, '  chỉ mặt 表 '), 'làm theo @D:/a/PROMPT-x.md\nchỉ mặt 表');
  assert.equal(featurePrompt(null, 'abc'), 'abc');

  const text = 'kiểm tờ rơi @D:/shusei-check/prompts/PROMPT-zz-khong-co.md chỉ mặt 表';
  const conv = { title: text.slice(0, 60), messages: [{ role: 'user', text, attachments: [] }, { role: 'assistant', blocks: [] }] };
  assert.equal(hidePromptMentions(conv), true);
  assert.equal(conv.messages[0].text, 'kiểm tờ rơi chỉ mặt 表');
  assert.equal(conv.messages[0].feature.file, 'PROMPT-zz-khong-co.md');
  assert.ok(!conv.title.includes('@'));
  assert.ok(!conv.title.includes('PROMPT'));
  // Đã có feature / không nhắc prompt → không đổi.
  assert.equal(hidePromptMentions({ title: 'a', messages: [{ role: 'user', text: 'xin chào' }] }), false);
});
