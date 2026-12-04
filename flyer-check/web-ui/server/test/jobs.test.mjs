// Lập lịch theo tài khoản, khoá flyer-check.exe toàn máy, nhận diện lệnh chạy exe.
import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { createMutex, createScheduler, isFlyerCheckRun } from '../src/jobs.mjs';

const tick = (ms = 5) => new Promise((r) => setTimeout(r, ms));

// Job giả: chạy tới khi gọi finish(); ghi lại thứ tự bắt đầu.
function fakeJobs() {
  const started = [];
  const finishers = new Map();
  const job = (name) => () => new Promise((resolve) => {
    started.push(name);
    finishers.set(name, resolve);
  });
  const finish = async (name) => {
    finishers.get(name)();
    await tick();
  };
  return { started, job, finish };
}

describe('lập lịch theo tài khoản', () => {
  test('cùng tài khoản chạy lần lượt, khác tài khoản chạy song song', async () => {
    const s = createScheduler(() => 3);
    const { started, job, finish } = fakeJobs();
    s.enqueue('a', job('a1'));
    s.enqueue('a', job('a2'));
    s.enqueue('b', job('b1'));
    await tick();
    assert.deepEqual(started, ['a1', 'b1']);
    await finish('a1');
    assert.deepEqual(started, ['a1', 'b1', 'a2']);
  });

  test('không vượt giới hạn toàn máy; FIFO giữa các tài khoản', async () => {
    const s = createScheduler(() => 2);
    const { started, job, finish } = fakeJobs();
    for (const o of ['a', 'b', 'c', 'd']) s.enqueue(o, job(o));
    await tick();
    assert.deepEqual(started, ['a', 'b']);
    assert.equal(s.stats().running, 2);
    await finish('b');
    assert.deepEqual(started, ['a', 'b', 'c']);
    await finish('a');
    assert.deepEqual(started, ['a', 'b', 'c', 'd']);
  });

  test('job bận của chính mình không chặn người khác phía sau', async () => {
    const s = createScheduler(() => 2);
    const { started, job } = fakeJobs();
    s.enqueue('a', job('a1'));
    s.enqueue('a', job('a2'));
    s.enqueue('b', job('b1'));
    await tick();
    assert.deepEqual(started, ['a1', 'b1']);
  });

  test('báo lý do chờ: own / full; huỷ job đang chờ không kẹt hàng', async () => {
    const s = createScheduler(() => 1);
    const { started, job, finish } = fakeJobs();
    const reasons = [];
    s.enqueue('a', job('a1'));
    s.enqueue('a', job('a2'), (w) => reasons.push(['a2', w.reason]));
    const cancelB = s.enqueue('b', job('b1'), (w) => reasons.push(['b1', w.reason]));
    await tick();
    assert.deepEqual(reasons, [['a2', 'own'], ['b1', 'full']]);
    assert.equal(cancelB(), true);
    assert.equal(cancelB(), false);
    await finish('a1');
    assert.deepEqual(started, ['a1', 'a2']);
  });

  test('job lỗi vẫn trả chỗ; giới hạn 1 = như cũ (1 job toàn máy)', async () => {
    const s = createScheduler(() => 1);
    const started = [];
    s.enqueue('a', async () => { started.push('x'); throw new Error('boom'); });
    s.enqueue('b', async () => { started.push('y'); });
    await tick(20);
    assert.deepEqual(started, ['x', 'y']);
    assert.equal(s.stats().running, 0);
  });
});

describe('khoá flyer-check.exe', () => {
  test('hai lượt không bao giờ chồng nhau; FIFO; báo vị trí chờ', async () => {
    const m = createMutex();
    const order = [];
    const pos = [];
    const r1 = await m.acquire('t1');
    const p2 = m.acquire('t2', { onWait: (n) => pos.push(['t2', n]) }).then((rel) => { order.push('t2'); return rel; });
    const p3 = m.acquire('t3', { onWait: (n) => pos.push(['t3', n]) }).then((rel) => { order.push('t3'); return rel; });
    await tick();
    assert.equal(m.holderKey(), 't1');
    assert.deepEqual(order, []);
    r1();
    const r2 = await p2;
    assert.equal(m.holderKey(), 't2');
    r2();
    r2(); // nhả hai lần không ảnh hưởng người sau
    const r3 = await p3;
    assert.deepEqual(order, ['t2', 't3']);
    assert.ok(pos.some(([k, n]) => k === 't3' && n === 2));
    r3();
    assert.equal(m.holderKey(), null);
  });

  test('huỷ khi đang chờ (dừng job) thì rời hàng; quá hạn giữ thì tự nhả', async () => {
    const m = createMutex({ maxHoldMs: 30 });
    await m.acquire('t1');
    const ac = new AbortController();
    const p = m.acquire('t2', { signal: ac.signal });
    ac.abort();
    await assert.rejects(p, /aborted/);
    assert.equal(m.waiting(), 0);
    const r3 = await m.acquire('t3'); // t1 không nhả: tự hết hạn sau 30 ms
    assert.equal(m.holderKey(), 't3');
    r3();
  });
});

describe('nhận diện lệnh chạy exe', () => {
  test('các lệnh thật trong job (10/05) và biến thể', () => {
    const yes = [
      'D=/d/x && FLYER_CHECK_STORE=/d/flyer-check/.flyer-check/store rust/flyer-check/target/release/flyer-check.exe check --combined-report --face A',
      'cd /d/flyer-check && ./rust/flyer-check/target/release/flyer-check.exe check --ai-review x.json',
      '"D:\\flyer-check\\rust\\flyer-check\\target\\release\\flyer-check.exe" snapshot-list',
      'flyer-check.exe --store-dir D:/s product-status --issue 1031',
      'flyer-check.cmd check --issue 1107',
    ];
    const no = [
      'ls -la rust/flyer-check/target/release/flyer-check.exe && find rust/flyer-check/src -newer rust/flyer-check/target/release/flyer-check.exe -print -quit',
      'rust/flyer-check/target/release/flyer-check.exe --help',
      'flyer-check.exe check --help',
      'cd "/d/flyer-check/output/チラシ点検結果/1107号_AB面_郊外小型版_20261005_01" && cat *.md',
      'python -c "print(1)"',
    ];
    for (const c of yes) assert.equal(isFlyerCheckRun(c), true, c);
    for (const c of no) assert.equal(isFlyerCheckRun(c), false, c);
  });

  test('lệnh list-alloc (掲載商品リスト) cũng xếp hàng', () => {
    const yes = [
      'rust/flyer-check/target/release/flyer-check.exe list-alloc --issue 1121 --json',
      '"D:\\flyer-check\\rust\\flyer-check\\target\\release\\flyer-check.exe" --output-dir D:/x/out list-alloc --issue 1121 --list-file "D:/x/1121号YO202610221400.pdf"',
      'flyer-check.exe --store-dir D:/s list-alloc --issue 1123',
    ];
    const no = ['flyer-check.exe list-alloc --help', 'cat D:/x/list-alloc/result.json'];
    for (const c of yes) assert.equal(isFlyerCheckRun(c), true, c);
    for (const c of no) assert.equal(isFlyerCheckRun(c), false, c);
  });
});
