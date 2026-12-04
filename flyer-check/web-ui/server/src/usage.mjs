// Sổ token: mỗi lượt chat một dòng trong data/usage.jsonl (chỉ ghi thêm, không có nội dung chat).
// Xoá hội thoại / người dùng không xoá sổ, để admin vẫn thấy mức đã dùng.
import fs from 'node:fs';
import path from 'node:path';
import { paths } from './paths.mjs';

const fileOf = () => path.join(paths.dataDir, 'usage.jsonl');
const TOKEN_KEYS = ['inputTokens', 'outputTokens', 'cacheReadTokens', 'cacheWriteTokens'];

// modelUsage của SDK -> { model: { inputTokens, outputTokens, cacheReadTokens, cacheWriteTokens, costUsd } }
export function normalizeModelUsage(modelUsage) {
  const out = {};
  for (const [model, u] of Object.entries(modelUsage ?? {})) {
    out[model] = {
      inputTokens: u.inputTokens ?? 0,
      outputTokens: u.outputTokens ?? 0,
      cacheReadTokens: u.cacheReadInputTokens ?? 0,
      cacheWriteTokens: u.cacheCreationInputTokens ?? 0,
      costUsd: u.costUSD ?? 0,
    };
  }
  return out;
}

// Số trong `result` của một session đã resume có thể cộng dồn cả các lượt trước: lấy hiệu số với lần chụp
// trước của hội thoại. Một model mà số mới nhỏ hơn số cũ (session mới / đã /clear) thì lấy nguyên số mới.
export function usageDelta(current, previous) {
  const out = {};
  for (const [model, cur] of Object.entries(current ?? {})) {
    const prev = previous?.[model];
    const restarted = !prev || TOKEN_KEYS.some((k) => cur[k] < prev[k]) || cur.costUsd < prev.costUsd;
    const d = {};
    for (const k of [...TOKEN_KEYS, 'costUsd']) d[k] = restarted ? cur[k] : cur[k] - prev[k];
    if (TOKEN_KEYS.some((k) => d[k] > 0) || d.costUsd > 0) out[model] = d;
  }
  return out;
}

// Tổng usage của các message `assistant` (mỗi lần gọi API một message.id; khử trùng vì một message có
// thể đến nhiều lần theo từng khối nội dung). Dùng khi lượt bị dừng / lỗi nên không có `result`.
export function sumMessageUsage(byMessageId) {
  const out = {};
  for (const { model, usage } of byMessageId.values()) {
    const t = (out[model || 'unknown'] ??= { inputTokens: 0, outputTokens: 0, cacheReadTokens: 0, cacheWriteTokens: 0, costUsd: 0 });
    t.inputTokens += usage?.input_tokens ?? 0;
    t.outputTokens += usage?.output_tokens ?? 0;
    t.cacheReadTokens += usage?.cache_read_input_tokens ?? 0;
    t.cacheWriteTokens += usage?.cache_creation_input_tokens ?? 0;
  }
  return out;
}

// Ghi một dòng cho mỗi model đã dùng trong lượt.
// includesEarlier: hội thoại có từ trước khi có sổ, lượt đầu tiên sau nâng cấp mang số cộng dồn cả các lượt cũ.
export function recordUsage({ userId = null, username = null, convId, effort = null, durationMs = null, status, partial = false, includesEarlier = false, perModel }) {
  const ts = new Date().toISOString();
  // Bỏ dòng toàn số 0 (vd message "<synthetic>" SDK tạo khi gọi API lỗi): không có gì để tính.
  const used = Object.entries(perModel ?? {}).filter(([, t]) => TOKEN_KEYS.some((k) => (t[k] ?? 0) > 0) || (t.costUsd ?? 0) > 0);
  const lines = used.map(([model, t]) =>
    JSON.stringify({ ts, userId, username, convId, model, effort, ...t, durationMs, status, partial, ...(includesEarlier ? { includesEarlier } : {}) }),
  );
  if (lines.length) fs.appendFileSync(fileOf(), `${lines.join('\n')}\n`);
  return lines.length;
}

export function readUsage() {
  let text = '';
  try {
    text = fs.readFileSync(fileOf(), 'utf8');
  } catch {
    return [];
  }
  const out = [];
  for (const line of text.split('\n')) {
    if (!line.trim()) continue;
    try {
      out.push(JSON.parse(line));
    } catch {}
  }
  return out;
}

// Lần đầu có sổ: nhập các lượt cũ (trước khi có sổ) chỉ có chi phí ước tính, không có số token.
export function importLegacyUsage(conversations) {
  if (fs.existsSync(fileOf())) return 0;
  const lines = [];
  for (const conv of conversations) {
    // costUsd cũ là total_cost_usd của SDK: cộng dồn qua các lượt của cùng session -> lấy hiệu số.
    let prev = 0;
    for (const m of conv.messages ?? []) {
      if (m.role !== 'assistant' || m.costUsd == null) continue;
      const cost = m.costUsd >= prev ? m.costUsd - prev : m.costUsd;
      prev = m.costUsd;
      lines.push(JSON.stringify({
        ts: m.createdAt, userId: conv.ownerId ?? null, username: null, convId: conv.id, model: m.model ?? 'unknown', effort: m.effort ?? null,
        inputTokens: null, outputTokens: null, cacheReadTokens: null, cacheWriteTokens: null, costUsd: cost,
        durationMs: m.durationMs ?? null, status: m.status ?? 'done', partial: false, legacy: true,
      }));
    }
  }
  fs.writeFileSync(fileOf(), lines.length ? `${lines.join('\n')}\n` : '');
  return lines.length;
}

const emptyTotals = () => ({ turns: 0, inputTokens: 0, outputTokens: 0, cacheReadTokens: 0, cacheWriteTokens: 0, totalTokens: 0, costUsd: 0, legacyTurns: 0, lastAt: null });
function add(t, e) {
  for (const k of TOKEN_KEYS) t[k] += e[k] ?? 0;
  t.totalTokens += TOKEN_KEYS.reduce((s, k) => s + (e[k] ?? 0), 0);
  t.costUsd += e.costUsd ?? 0;
  if (e.legacy) t.legacyTurns++;
  if (!t.lastAt || e.ts > t.lastAt) t.lastAt = e.ts;
}

const inRange = (e, from, to) => (!from || e.ts >= from) && (!to || e.ts < to);

// Tổng hợp theo người dùng (và theo model trong từng người). userId null (dữ liệu cũ) -> defaultOwner.
// Một lượt dùng nhiều model ghi nhiều dòng cùng (convId, ts): chỉ đếm 1 lượt.
export function summarizeUsage({ from = null, to = null, defaultOwner = null } = {}) {
  const byUser = new Map();
  const total = emptyTotals();
  const seenTurns = new Set();
  for (const e of readUsage()) {
    if (!inRange(e, from, to)) continue;
    const uid = e.userId ?? defaultOwner ?? '';
    const u = byUser.get(uid) ?? { userId: uid, username: e.username, ...emptyTotals(), models: {} };
    if (e.username) u.username = e.username;
    const turnKey = `${uid}|${e.convId}|${e.ts}`;
    const newTurn = !seenTurns.has(turnKey);
    seenTurns.add(turnKey);
    add(u, e);
    add((u.models[e.model] ??= emptyTotals()), e);
    u.models[e.model].turns++;
    add(total, e);
    if (newTurn) {
      u.turns++;
      total.turns++;
    }
    byUser.set(uid, u);
  }
  return { users: [...byUser.values()], total };
}

// Danh sách từng lượt của một người (mới nhất trước), không có nội dung chat.
export function userTurns(userId, { from = null, to = null, defaultOwner = null, limit = 500 } = {}) {
  return readUsage()
    .filter((e) => (e.userId ?? defaultOwner) === userId && inRange(e, from, to))
    .sort((a, b) => b.ts.localeCompare(a.ts))
    .slice(0, limit)
    .map(({ convId, ...e }) => e);
}
