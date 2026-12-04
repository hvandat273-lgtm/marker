// Lựa chọn model Gemini 3.8 Flash (High) chạy qua Antigravity CLI (2026-10-07): endpoint hook có token, hook của
// job không còn chạy bị chặn, file hooks.json, script hook ngoài / trong job Marker, đổi tool sang dạng Claude,
// chặn tool ngoài quy trình, quy đổi token, chặn thư mục .gemini trừ artifact của chính phiên.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { after, before, describe, test } from 'node:test';
import { startTestServer } from './helpers.mjs';

let srv;
before(async () => {
  srv = await startTestServer({ auth: true });
});
after(() => srv.close());

const HOOK = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', 'src', 'agy-hook.mjs');
const hookCall = (token, body) =>
  fetch(`${srv.base}/internal/agy-hook`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', ...(token ? { 'x-marker-hook-token': token } : {}) },
    body: JSON.stringify(body),
  });
// Chạy agy-hook.mjs như agy gọi: JSON vào stdin, đối số là sự kiện. Không dùng execFileSync vì cần env riêng.
const runHook = (event, env, input = {}) => {
  const out = spawnSync(process.execPath, [HOOK, event], { input: JSON.stringify(input), env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, ...env }, encoding: 'utf8' });
  return JSON.parse(out.stdout || 'null');
};
const preInput = { conversationId: 'abc', stepIdx: 2, toolCall: { name: 'run_command', args: { CommandLine: 'dir' } } };

describe('hook của agy', () => {
  test('thiếu hoặc sai token → 403', async () => {
    assert.equal((await hookCall(null, { conv: 'x', event: 'pre', input: {} })).status, 403);
    assert.equal((await hookCall('sai-token', { conv: 'x', event: 'pre', input: {} })).status, 403);
  });

  test('đúng token, hội thoại không có job → pre bị từ chối, post / invocation không làm gì', async () => {
    const { hookToken } = await import('../src/codex-runner.mjs');
    assert.deepEqual(await (await hookCall(hookToken, { conv: 'khong-co', event: 'pre', input: preInput })).json(), { decision: 'deny', reason: 'Job không còn chạy.' });
    assert.deepEqual(await (await hookCall(hookToken, { conv: 'khong-co', event: 'post', input: preInput })).json(), {});
    assert.deepEqual(await (await hookCall(hookToken, { conv: 'khong-co', event: 'invocation', input: {} })).json(), {});
  });

  test('script hook: ngoài job Marker → {} (agy chạy bình thường); job Marker mà không tới được server → deny', () => {
    assert.deepEqual(runHook('pre', {}, preInput), {});
    const env = { MARKER_AGY_HOOK_URL: 'http://127.0.0.1:9/internal/agy-hook', MARKER_AGY_HOOK_TOKEN: 't', MARKER_AGY_HOOK_CONV: 'c' };
    assert.equal(runHook('pre', env, preInput).decision, 'deny');
    assert.deepEqual(runHook('post', env, preInput), {});
    // Thiếu một biến (cấu hình hỏng) → deny, không cho qua mù.
    assert.equal(runHook('pre', { MARKER_AGY_HOOK_CONV: 'c' }, preInput).decision, 'deny');
  });

  test('script hook qua server thật: sai token → deny; đúng token, job không chạy → deny', async () => {
    const { hookToken } = await import('../src/codex-runner.mjs');
    const url = `${srv.base.replace('localhost', '127.0.0.1')}/internal/agy-hook`;
    // spawnSync chặn vòng lặp sự kiện của chính process này (server test chạy chung) → chạy hook bất đồng bộ.
    const call = (token) =>
      new Promise((resolve) => {
        const child = spawn(process.execPath, [HOOK, 'pre'], { env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, MARKER_AGY_HOOK_URL: url, MARKER_AGY_HOOK_TOKEN: token, MARKER_AGY_HOOK_CONV: 'khong-co' } });
        let out = '';
        child.stdout.on('data', (d) => (out += d));
        child.on('close', () => resolve(JSON.parse(out)));
        child.stdin.end(JSON.stringify(preInput));
      });
    // Host 127.0.0.1 được server nhận (chống DNS rebinding chỉ cho localhost / 127.0.0.1).
    assert.equal((await call('sai')).decision, 'deny');
    assert.deepEqual(await call(hookToken), { decision: 'deny', reason: 'Job không còn chạy.' });
  });

  test('danh sách model có Gemini 3.8 Flash High (provider agy), không có lựa chọn effort', async () => {
    const { getModels } = await import('../src/models.mjs');
    const g = (await getModels()).find((m) => m.id === 'gemini-3.8-flash-high');
    assert.ok(g, 'có model gemini-3.8-flash-high');
    assert.equal(g.provider, 'agy');
    assert.deepEqual(g.efforts, []);
    assert.equal(g.defaultEffort, null);
  });
});

describe('tiện ích agy', () => {
  test('hooks.json: ghi mục của Marker, giữ hook khác, ghi lại không đổi gì', async () => {
    const { ensureHooksFile } = await import('../src/agy-runner.mjs');
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-agy-'));
    try {
      fs.mkdirSync(path.join(root, '.agents'));
      fs.writeFileSync(path.join(root, '.agents', 'hooks.json'), JSON.stringify({ khac: { PreInvocation: [{ command: 'x' }] } }));
      const file = ensureHooksFile(root);
      const cfg = JSON.parse(fs.readFileSync(file, 'utf8'));
      assert.ok(cfg.khac, 'giữ hook khác');
      const m = cfg['marker-web-ui'];
      assert.match(m.PreToolUse[0].hooks[0].command, /agy-hook\.cmd"? pre$/);
      assert.equal(m.PreToolUse[0].matcher, '*');
      assert.equal(m.PreToolUse[0].hooks[0].timeout, 3600);
      assert.match(m.PostToolUse[0].hooks[0].command, / post$/);
      assert.match(m.PreInvocation[0].command, / invocation$/);
      const before = fs.statSync(file).mtimeMs;
      ensureHooksFile(root);
      assert.equal(fs.statSync(file).mtimeMs, before);
      // .cmd gọi đúng node đang chạy server với đúng script hook.
      const cmd = fs.readFileSync(m.PreToolUse[0].hooks[0].command.replace(/"/g, '').replace(/ pre$/, ''), 'utf8');
      assert.ok(cmd.includes(process.execPath) && cmd.includes('agy-hook.mjs') && cmd.includes('%*'), cmd);
      fs.writeFileSync(file, '{hỏng');
      assert.throws(() => ensureHooksFile(root), /không phải JSON hợp lệ/);
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  });

  test('tool agy → tên / input kiểu Claude', async () => {
    const { toolView } = await import('../src/agy-runner.mjs');
    assert.deepEqual(toolView('run_command', { CommandLine: 'dir', Cwd: 'D:\\x' }), { name: 'Bash', input: { command: 'dir', cwd: 'D:\\x' } });
    assert.deepEqual(toolView('view_file', { AbsolutePath: 'D:\\a.md' }), { name: 'Read', input: { file_path: 'D:\\a.md' } });
    assert.deepEqual(toolView('write_to_file', { TargetFile: 'D:\\b.json', CodeContent: '{}' }), { name: 'Write', input: { file_path: 'D:\\b.json', files: ['D:\\b.json'] } });
    assert.equal(toolView('replace_file_content', { TargetFile: 'D:\\c' }).name, 'Edit');
    assert.deepEqual(toolView('command_status', { CommandId: '1' }), { name: 'command_status', input: { CommandId: '1' } });
  });

  test('tool ngoài quy trình bị chặn, tool của quy trình thì không', async () => {
    const { deniedTool } = await import('../src/agy-runner.mjs');
    for (const t of ['invoke_subagent', 'browser_subagent', 'browser_click_element', 'open_browser_url', 'schedule', 'send_message', 'run_workflow', 'capture_browser_screenshot']) assert.ok(deniedTool(t), t);
    for (const t of ['run_command', 'view_file', 'write_to_file', 'replace_file_content', 'grep_search', 'list_dir', 'command_status', 'search_web']) assert.ok(!deniedTool(t), t);
  });

  test('usage: input của agy không gồm cache (giữ nguyên), output đã gồm thinking', async () => {
    const { agyUsage, stepId } = await import('../src/agy-runner.mjs');
    // Số thật kiểu job 1031: cache_read lớn hơn nhiều so với input → input không được về 0.
    assert.deepEqual(agyUsage('gemini-3.8-flash-high', { input_tokens: 100, output_tokens: 7, cache_read_tokens: 6000 }), {
      'gemini-3.8-flash-high': { inputTokens: 100, outputTokens: 7, cacheReadTokens: 6000, cacheWriteTokens: 0, costUsd: 0 },
    });
    assert.deepEqual(agyUsage('x', null), {});
    assert.equal(stepId('abc', 4), 'agy:abc:4');
  });

  test('chặn .gemini (khoá đăng nhập, phiên khác); cho artifact của chính phiên agy', async () => {
    const { blockedReason } = await import('../src/access.mjs');
    const id = '24e51c08-275d-4560-a370-2cfaa85de10a';
    const conv = { id: 'c1', ownerId: 'u1', agyConversationId: id };
    for (const p of [
      'C:\\Users\\Admin\\.gemini\\oauth_creds.json',
      'C:/Users/Admin/.gemini/antigravity-cli/conversations/x.pb',
      'C:/Users/Admin/.gemini/antigravity-cli/brain/11111111-2222-3333-4444-555555555555/task.md',
      `C:/Users/Admin/.gemini/antigravity-cli/brain/${id}/../11111111-2222-3333-4444-555555555555/task.md`,
    ]) {
      assert.ok(blockedReason({ AbsolutePath: p }, conv), p);
    }
    assert.equal(blockedReason({ TargetFile: `C:\\Users\\Admin\\.gemini\\antigravity-cli\\brain\\${id}\\task.md` }, conv), null);
    assert.equal(blockedReason({ DirectoryPath: `C:\\Users\\Admin\\.gemini\\antigravity-cli\\brain\\${id}` }, conv), null);
    // Hội thoại khác (không có phiên agy này) → bị chặn.
    assert.ok(blockedReason({ TargetFile: `C:\\Users\\Admin\\.gemini\\antigravity-cli\\brain\\${id}\\task.md` }, { id: 'c2', ownerId: 'u1' }));
    assert.equal(blockedReason({ CommandLine: 'dir D:\\flyer-check\\rust' }, conv), null);
  });
});

