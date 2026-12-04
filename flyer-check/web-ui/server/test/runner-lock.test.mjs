// Hook PreToolUse của runner: chặn dữ liệu người khác + xếp hàng flyer-check.exe; nhả khoá đúng lượt.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { after, before, describe, test } from 'node:test';
import { makeUser, startTestServer } from './helpers.mjs';

let srv;
let R;
let convA;
let convB;
const run = () => ({ abort: new AbortController(), exeHolds: new Map(), exeWindows: [] });
const EXE = 'rust/flyer-check/target/release/flyer-check.exe check --combined-report --issue 1031';
const pre = (conv, r, id, command, extra = {}) =>
  R.preToolHook(conv, r)({ tool_name: 'Bash', tool_use_id: id, tool_input: { command, ...extra } });
const tick = (ms = 10) => new Promise((res) => setTimeout(res, ms));

before(async () => {
  srv = await startTestServer({ auth: true });
  const a = await makeUser('lock-a');
  const b = await makeUser('lock-b');
  const { createConversation } = await import('../src/store.mjs');
  convA = createConversation({ ownerId: a.id });
  convB = createConversation({ ownerId: b.id });
  R = (await import('../src/runner.mjs'))._internal;
});
// runner ghi hội thoại sau 1 s (scheduleSave): chờ xong rồi mới xoá thư mục dữ liệu tạm.
after(async () => {
  await tick(1300);
  srv.close();
});

describe('khoá flyer-check.exe trong runner', () => {
  test('hai tài khoản gọi exe: người sau chờ tới khi người trước xong (PostToolUse)', async () => {
    const ra = run();
    const rb = run();
    assert.deepEqual(await pre(convA, ra, 'tA', EXE), {});
    let bDone = false;
    const pb = pre(convB, rb, 'tB', EXE).then((r) => { bDone = true; return r; });
    await tick();
    assert.equal(bDone, false, 'B phải chờ');
    assert.equal(convB.messages.length, 0); // sự kiện exe chỉ áp khi có message assistant
    await R.releaseHook(convA, ra)({ tool_use_id: 'tA' });
    assert.deepEqual(await pb, {});
    assert.equal(R.exeLock.holderKey(), 'tB');
    assert.equal(ra.exeWindows.length, 1);
    assert.ok(ra.exeWindows[0].end >= ra.exeWindows[0].start);
    await R.releaseHook(convB, rb)({ tool_use_id: 'tB' });
    assert.equal(R.exeLock.holderKey(), null);
  });

  test('lệnh thường không lấy khoá; exe chạy nền bị từ chối; lệnh bị chặn không giữ khoá', async () => {
    const ra = run();
    const r1 = await pre(convA, ra, 'x1', 'ls -la rust/flyer-check/target/release/flyer-check.exe');
    assert.deepEqual(r1, {});
    assert.equal(R.exeLock.holderKey(), null);
    const r2 = await pre(convA, ra, 'x2', EXE, { run_in_background: true });
    assert.equal(r2.hookSpecificOutput.permissionDecision, 'deny');
    const { paths } = await import('../src/paths.mjs');
    const r3 = await pre(convA, ra, 'x3', `${EXE} --proof-file "${path.join(paths.uploadsDir, convB.id, 'x.pdf')}"`);
    assert.equal(r3.hookSpecificOutput.permissionDecision, 'deny');
    assert.equal(R.exeLock.holderKey(), null, 'lệnh bị chặn không được giữ khoá');
  });

  test('dừng job khi đang chờ khoá: rời hàng, không chặn người sau', async () => {
    const ra = run();
    const rb = run();
    await pre(convA, ra, 'h1', EXE);
    const pb = pre(convB, rb, 'h2', EXE);
    await tick();
    rb.abort.abort();
    const r = await pb;
    assert.equal(r.hookSpecificOutput.permissionDecision, 'deny');
    await R.releaseHook(convA, ra)({ tool_use_id: 'h1' });
    assert.equal(R.exeLock.holderKey(), null);
  });

  test('thư mục kết quả dự phòng: chỉ thư mục tạo trong lúc lượt này giữ khoá', async () => {
    const { flyerResultsDir } = await import('../src/paths.mjs');
    if (!fs.existsSync(flyerResultsDir)) return;
    const name = `_test_lock_${Date.now()}`;
    const dir = path.join(flyerResultsDir, name);
    const start = Date.now();
    fs.mkdirSync(dir);
    try {
      const mine = R.collectOutputs(new Set(), start, [{ start: start - 100, end: Date.now() + 100 }]);
      assert.ok(mine.some((o) => o.name === name));
      const other = R.collectOutputs(new Set(), start, [{ start: start - 60_000, end: start - 30_000 }]);
      assert.ok(!other.some((o) => o.name === name), 'tạo ngoài khoảng giữ khoá thì không phải của mình');
      // Thử thật 2026-10-05: người kế tiếp tạo thư mục ngay sau khi mình nhả khoá -> không được gắn cho mình.
      const born = fs.statSync(dir).birthtimeMs;
      const justAfter = R.collectOutputs(new Set(), start, [{ start: born - 5000, end: born - 1 }]);
      assert.ok(!justAfter.some((o) => o.name === name), 'thư mục tạo ngay sau khi nhả khoá là của người kế tiếp');
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe('reducer: trạng thái chờ', () => {
  test('lý do chờ, chờ exe, xoá khi xong', async () => {
    const { applyEvent } = await import('../../shared/reducer.js');
    const conv = { messages: [{ role: 'assistant', blocks: [], status: 'queued' }] };
    applyEvent(conv, { type: 'status', status: 'queued', wait: 'full', running: 3, limit: 3 });
    assert.deepEqual(conv.messages[0].wait, { reason: 'full', running: 3, limit: 3 });
    applyEvent(conv, { type: 'status', status: 'running' });
    assert.equal(conv.messages[0].wait, undefined);
    applyEvent(conv, { type: 'exe', state: 'wait', ahead: 2 });
    assert.deepEqual(conv.messages[0].exe, { ahead: 2 });
    applyEvent(conv, { type: 'exe', state: 'run' });
    applyEvent(conv, { type: 'done', status: 'done' });
    assert.equal(conv.messages[0].exe, undefined);
    assert.ok(!('exe' in JSON.parse(JSON.stringify(conv.messages[0]))));
  });
});
