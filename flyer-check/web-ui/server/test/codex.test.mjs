// Lựa chọn model GPT chạy qua Codex CLI (2026-10-06): endpoint hook có token, hook của job không còn chạy bị
// chặn, đổi `@file`, đọc lệnh bên trong PowerShell, quy đổi token, chặn thư mục .codex.
import assert from 'node:assert/strict';
import path from 'node:path';
import { after, before, describe, test } from 'node:test';
import { projectRoot, startTestServer } from './helpers.mjs';

let srv;
before(async () => {
  srv = await startTestServer({ auth: true });
});
after(() => srv.close());

const hookCall = (token, body) =>
  fetch(`${srv.base}/internal/codex-hook`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', ...(token ? { 'x-marker-hook-token': token } : {}) },
    body: JSON.stringify(body),
  });

describe('hook của Codex', () => {
  test('thiếu hoặc sai token → 403 (server còn mở ra ngoài qua zrok)', async () => {
    assert.equal((await hookCall(null, { conv: 'x', input: {} })).status, 403);
    assert.equal((await hookCall('sai-token', { conv: 'x', input: {} })).status, 403);
  });

  test('đúng token, hội thoại không có job đang chạy → PreToolUse bị từ chối, PostToolUse không làm gì', async () => {
    const { hookToken } = await import('../src/codex-runner.mjs');
    const pre = await (await hookCall(hookToken, { conv: 'khong-co', input: { hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: 'dir' } } })).json();
    assert.equal(pre.hookSpecificOutput?.permissionDecision, 'deny');
    const post = await (await hookCall(hookToken, { conv: 'khong-co', input: { hook_event_name: 'PostToolUse', tool_name: 'Bash' } })).json();
    assert.deepEqual(post, {});
  });

  test('danh sách model có GPT-6.1 Sol (provider codex) kèm effort của config', async () => {
    const { getModels } = await import('../src/models.mjs');
    const gpt = (await getModels()).find((m) => m.id === 'gpt-6.1-sol');
    assert.ok(gpt, 'có model gpt-6.1-sol');
    assert.equal(gpt.provider, 'codex');
    assert.deepEqual(gpt.efforts, ['medium', 'high', 'xhigh']);
  });
});

describe('tiện ích Codex', () => {
  test('`@PROMPT-…md` có thật → đường dẫn đầy đủ; file không có / email giữ nguyên', async () => {
    const { expandMentions } = await import('../src/codex-runner.mjs');
    const out = expandMentions('kiểm tra tờ rơi theo nghiệp vụ @PROMPT-flyer-business-check.md', projectRoot);
    assert.ok(out.includes(path.join(projectRoot, 'PROMPT-flyer-business-check.md')), out);
    assert.ok(!out.includes('@PROMPT'), out);
    assert.equal(expandMentions('xem @khong-co.md và a@b.md', projectRoot), 'xem @khong-co.md và a@b.md');
  });

  test('lệnh bên trong vỏ PowerShell', async () => {
    const { innerCommand } = await import('../src/codex-runner.mjs');
    assert.equal(innerCommand(`"C:\\\\Windows\\\\powershell.exe" -Command 'echo it''s ok'`), "echo it's ok");
    assert.equal(innerCommand('dir'), 'dir');
  });

  test('đối chiếu lệnh hook ↔ lệnh Codex thực chạy (cả dạng -Command "…")', async () => {
    const { innerCommand, sameCommand } = await import('../src/codex-runner.mjs');
    // Đúng như Codex in ra trong lần thử thật: `\` trong dạng -Command "…" bị nhân đôi.
    const ran = String.raw`"C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe" -Command "type D:\\khong-ton-tai\\users.json"`;
    assert.equal(innerCommand(ran), String.raw`type D:\khong-ton-tai\users.json`);
    assert.ok(sameCommand(String.raw`type D:\khong-ton-tai\users.json`, ran));
    assert.ok(!sameCommand('dir', ran));
    assert.ok(!sameCommand('', ran));
  });

  test('usage: input_tokens của OpenAI đã gồm cache → tách phần cache', async () => {
    const { codexUsage } = await import('../src/codex-runner.mjs');
    assert.deepEqual(codexUsage('gpt-6.1-sol', { input_tokens: 100, cached_input_tokens: 70, output_tokens: 5, cache_write_input_tokens: 0 }), {
      'gpt-6.1-sol': { inputTokens: 30, outputTokens: 5, cacheReadTokens: 70, cacheWriteTokens: 0, costUsd: 0 },
    });
    assert.deepEqual(codexUsage('x', null), {});
  });

  test('chặn phiên và khoá đăng nhập của Codex', async () => {
    const { blockedReason } = await import('../src/access.mjs');
    const conv = { id: 'c1', ownerId: 'u1' };
    for (const p of ['C:\\Users\\Admin\\.codex\\sessions\\2026\\10\\06\\rollout.jsonl', 'C:/Users/Admin/.codex/auth.json']) {
      assert.ok(blockedReason({ command: `type "${p}"` }, conv), p);
    }
    assert.equal(blockedReason({ command: 'dir D:\\flyer-check\\rust' }, conv), null);
  });
});
