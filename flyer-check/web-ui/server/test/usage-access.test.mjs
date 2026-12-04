// Sổ token (hiệu số modelUsage, tổng hợp) và hook chặn Claude đụng dữ liệu người khác.
import assert from 'node:assert/strict';
import path from 'node:path';
import { after, before, describe, test } from 'node:test';
import { makeUser, startTestServer } from './helpers.mjs';

let srv;
before(async () => {
  srv = await startTestServer({ auth: true });
});
after(() => srv.close());

const t = (i, o, cr = 0, cw = 0, c = 0) => ({ inputTokens: i, outputTokens: o, cacheReadTokens: cr, cacheWriteTokens: cw, costUsd: c });

describe('đo token', () => {
  test('hiệu số với lần chụp trước khi số cộng dồn; session mới thì lấy nguyên', async () => {
    const { usageDelta } = await import('../src/usage.mjs');
    assert.deepEqual(usageDelta({ m: t(10, 5, 100, 20, 1) }, null), { m: t(10, 5, 100, 20, 1) });
    assert.deepEqual(usageDelta({ m: t(15, 9, 150, 20, 1.5) }, { m: t(10, 5, 100, 20, 1) }), { m: t(5, 4, 50, 0, 0.5) });
    assert.deepEqual(usageDelta({ m: t(3, 2) }, { m: t(10, 5) }), { m: t(3, 2) }, 'số giảm = session mới');
    assert.deepEqual(usageDelta({ a: t(1, 1), b: t(2, 2) }, { a: t(1, 1) }), { b: t(2, 2) }, 'model không đổi thì bỏ');
  });

  test('cộng usage từng message (khử trùng theo message.id)', async () => {
    const { sumMessageUsage } = await import('../src/usage.mjs');
    const m = new Map([
      ['x', { model: 'opus', usage: { input_tokens: 3, output_tokens: 4, cache_read_input_tokens: 10, cache_creation_input_tokens: 1 } }],
      ['y', { model: 'opus', usage: { input_tokens: 2, output_tokens: 1 } }],
      ['z', { model: 'haiku', usage: { input_tokens: 7, output_tokens: 0 } }],
    ]);
    assert.deepEqual(sumMessageUsage(m), { opus: t(5, 5, 10, 1), haiku: t(7, 0) });
  });

  test('tổng hợp theo người, theo model, theo khoảng thời gian; lượt nhiều model đếm 1 lượt', async () => {
    const { recordUsage, summarizeUsage, userTurns } = await import('../src/usage.mjs');
    recordUsage({ userId: 'u1', username: 'u1', convId: 'c1', status: 'done', perModel: { opus: t(10, 2, 0, 0, 0.2), haiku: t(1, 1, 0, 0, 0.01) } });
    await new Promise((r) => setTimeout(r, 5));
    recordUsage({ userId: 'u2', username: 'u2', convId: 'c2', status: 'stopped', partial: true, perModel: { opus: t(4, 0) } });
    const s = summarizeUsage();
    const u1 = s.users.find((u) => u.userId === 'u1');
    assert.equal(u1.turns, 1);
    assert.equal(u1.totalTokens, 14);
    assert.equal(u1.models.opus.inputTokens, 10);
    assert.equal(s.total.turns, 2);
    assert.equal(summarizeUsage({ from: new Date(Date.now() + 60_000).toISOString() }).users.length, 0);
    const turns = userTurns('u2');
    assert.equal(turns[0].partial, true);
    assert.ok(!('convId' in turns[0]), 'không lộ id hội thoại');
  });
});

describe('nhập lượt cũ', () => {
  test('chi phí cũ cộng dồn trong một hội thoại được quy về từng lượt; chỉ nhập một lần', async () => {
    const fs = await import('node:fs');
    const os = await import('node:os');
    const { paths } = await import('../src/paths.mjs');
    const { importLegacyUsage, readUsage } = await import('../src/usage.mjs');
    const saved = paths.dataDir;
    paths.dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-legacy-'));
    try {
      const conv = { id: 'c', ownerId: 'u', messages: [
        { role: 'user' }, { role: 'assistant', costUsd: 2, createdAt: '2026-10-01T00:00:00Z', model: 'm' },
        { role: 'user' }, { role: 'assistant', costUsd: 3.5, createdAt: '2026-10-02T00:00:00Z', model: 'm' },
      ] };
      assert.equal(importLegacyUsage([conv]), 2);
      assert.deepEqual(readUsage().map((e) => e.costUsd), [2, 1.5]);
      assert.ok(readUsage().every((e) => e.legacy && e.inputTokens === null));
      assert.equal(importLegacyUsage([conv]), 0);
    } finally {
      fs.rmSync(paths.dataDir, { recursive: true, force: true });
      paths.dataDir = saved;
    }
  });
});

describe('hook chặn Claude', () => {
  let alice;
  let bob;
  let convA;
  let convB;
  let projA;
  before(async () => {
    alice = await makeUser('alice2');
    bob = await makeUser('bob2');
    const { createConversation } = await import('../src/store.mjs');
    const { createProject } = await import('../src/projects.mjs');
    convA = createConversation({ ownerId: alice.id });
    convB = createConversation({ ownerId: bob.id });
    projA = createProject({ name: 'pA', ownerId: alice.id });
  });

  test('cho phép file của chính hội thoại / project, thư mục kết quả, mã nguồn', async () => {
    const { blockedReason } = await import('../src/access.mjs');
    const { paths, flyerResultsDir } = await import('../src/paths.mjs');
    const ok = [
      { file_path: path.join(paths.uploadsDir, convA.id, 'list.pdf') },
      { command: `flyer-check.exe check "${path.join(paths.uploadsDir, convA.id, 'a.pdf')}"` },
      { file_path: path.join(paths.projectsDir, projA.id, 'reports', 'x.md') },
      { file_path: path.join(flyerResultsDir, '1031号_AB面', 'レポート', 'r.md') },
      { pattern: '**/*.rs', path: 'D:\\flyer-check\\rust' },
    ];
    for (const input of ok) assert.equal(blockedReason(input, convA), null, JSON.stringify(input));
  });

  test('chặn dữ liệu người khác, tài khoản, transcript, đường dẫn tương đối và tìm đệ quy cả thư mục dữ liệu', async () => {
    const { blockedReason } = await import('../src/access.mjs');
    const { paths } = await import('../src/paths.mjs');
    const rel = path.relative('D:\\flyer-check', paths.dataDir);
    const bad = [
      { file_path: path.join(paths.uploadsDir, convB.id, 'list.pdf') },
      { file_path: path.join(paths.conversationsDir, `${convB.id}.json`) },
      { file_path: path.join(paths.dataDir, 'users.json') },
      { command: `type ${path.join(paths.dataDir, 'sessions.json')}` },
      { command: `findstr /s 1031 "${paths.dataDir}"` },
      { pattern: '1031', path: paths.dataDir },
      { command: `type ${rel}\\conversations\\${convB.id}.json` },
      { command: `cat ${rel.replace(/\\/g, '/')}/conversations/${convB.id}.json` },
      { file_path: 'C:\\Users\\Admin\\.claude\\projects\\D--flyer-check\\abc.jsonl' },
      { file_path: 'C:/Users/Admin/.claude/.credentials.json' },
      { file_path: 'D:\\flyer-check\\web-ui\\data\\conversations\\x.json' },
      { file_path: path.join(paths.uploadsDir, `${convA.id}x`, 'f.pdf') },
    ];
    for (const input of bad) assert.ok(blockedReason(input, convA), JSON.stringify(input));
  });

  test('cho đọc output dài Claude Code tự lưu của chính session; session khác vẫn bị chặn', async () => {
    const { blockedReason } = await import('../src/access.mjs');
    const conv = { ...convA, sessionId: 'd9ae69d4-3209-4992-8f21-f672de368943' };
    const own = { file_path: 'C:\\Users\\Admin\\.claude\\projects\\D--flyer-check\\d9ae69d4-3209-4992-8f21-f672de368943\\tool-results\\bq13yz3r4.txt' };
    assert.equal(blockedReason(own, conv), null);
    const other = { file_path: 'C:\\Users\\Admin\\.claude\\projects\\D--flyer-check\\aaaaaaaa-3209-4992-8f21-f672de368943\\tool-results\\x.txt' };
    assert.ok(blockedReason(other, conv));
    assert.ok(blockedReason({ file_path: 'C:\\Users\\Admin\\.claude\\projects\\D--flyer-check\\d9ae69d4-3209-4992-8f21-f672de368943.jsonl' }, conv));
    assert.ok(blockedReason(own, convA), 'không có session thì vẫn chặn');
  });

  test('cho đọc bộ nhớ dự án (lệnh thật bị chặn nhầm 2026-10-05); transcript vẫn chặn', async () => {
    const { blockedReason } = await import('../src/access.mjs');
    assert.equal(blockedReason({ file_path: 'C:\\Users\\Admin\\.claude\\projects\\D--flyer-check\\memory\\flyer-check-change-protocol.md' }, convA), null);
    assert.equal(blockedReason({ command: 'cat "C:/Users/Admin/.claude/projects/D--flyer-check/memory/codex-machine-judge.md"; ls x' }, convA), null);
    assert.ok(blockedReason({ command: 'cat C:/Users/Admin/.claude/projects/D--flyer-check/memory/../abc.jsonl' }, convA));
    assert.ok(blockedReason({ file_path: 'C:/Users/Admin/.claude/projects/D--flyer-check/e7a1ac59-8266-4442-a0f7-493818148754.jsonl' }, convA));
  });
});
