import { query } from '@anthropic-ai/claude-agent-sdk';
import { randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { applyEvent } from '../../shared/reducer.js';
import { claudePath, config, extraResultDirs, flyerResultsDir, paths, UPLOADS_DIR_NAME } from './paths.mjs';
import { autoAssignProject } from './autoproject.mjs';
import { projectContext } from './projects.mjs';
import { getConversation, saveConversation } from './store.mjs';
import { autoTitle } from './conv-title.mjs';
import { featurePrompt } from './feature.mjs';
import { auth, getUser } from './auth.mjs';
import { blockedReason, ownerOf } from './access.mjs';
import { createMutex, createScheduler, isFlyerCheckRun, pipeHeadHang } from './jobs.mjs';
import { normalizeModelUsage, recordUsage, sumMessageUsage, usageDelta } from './usage.mjs';
import { codexUsage, expandMentions, isCodexModel, runCodexTurn, sameCommand } from './codex-runner.mjs';
import { agyUsage, deniedTool, isAgyModel, runAgyTurn, stepId } from './agy-runner.mjs';

// convId -> Set<ServerResponse> đang nghe SSE
const subscribers = new Map();
// convId -> { abort, state: 'queued'|'running', permission, cancelQueue, exeHolds, exeWindows }
const active = new Map();
// Mỗi tài khoản 1 job, toàn máy tối đa config.maxParallelJobs (thiếu = 1: như trước). Ứng dụng desktop không
// đăng nhập nên mọi hội thoại cùng một chủ: vẫn 1 job một lúc.
const scheduler = createScheduler(() => config.maxParallelJobs ?? 1);
// Store .flyer-check/store dùng chung (chưa chia theo tài khoản): mọi lệnh flyer-check.exe xếp hàng toàn máy.
// Trang 掲載商品リスト (list-alloc.mjs) gọi exe ngoài chat và xếp chung hàng khoá này.
export const exeLock = createMutex();

const saveTimers = new Map();
function scheduleSave(conv) {
  if (saveTimers.has(conv.id)) return;
  saveTimers.set(conv.id, setTimeout(() => {
    saveTimers.delete(conv.id);
    saveConversation(conv);
  }, 1000));
}
function saveNow(conv) {
  clearTimeout(saveTimers.get(conv.id));
  saveTimers.delete(conv.id);
  saveConversation(conv);
}

function broadcast(convId, ev) {
  const data = `data: ${JSON.stringify(ev)}\n\n`;
  for (const res of subscribers.get(convId) ?? []) res.write(data);
}

function emit(conv, ev) {
  applyEvent(conv, ev);
  broadcast(conv.id, ev);
  scheduleSave(conv);
}

export function runState(convId) {
  const r = active.get(convId);
  return r ? { state: r.state, permission: r.permission ?? null, autoApprove: r.autoApprove } : null;
}

export function subscribe(convId, res) {
  if (!subscribers.has(convId)) subscribers.set(convId, new Set());
  subscribers.get(convId).add(res);
  res.on('close', () => subscribers.get(convId)?.delete(res));
}

export function stop(convId) {
  const r = active.get(convId);
  if (!r) return false;
  r.abort.abort();
  r.permission?.resolve({ decision: 'deny' });
  // Còn trong hàng chờ: bỏ ra luôn, không giữ chỗ tới lượt.
  if (r.state === 'queued' && r.cancelQueue?.()) {
    const conv = getConversation(convId);
    active.delete(convId);
    if (conv) {
      emit(conv, { type: 'done', status: 'stopped' });
      saveNow(conv);
    }
  }
  return true;
}

// Bật/tắt "tự động cho phép" cho job đang chạy. Bật thì cho phép luôn yêu cầu đang chờ (không áp cho câu hỏi).
export function setAutoApprove(convId, on) {
  const r = active.get(convId);
  if (!r) return false;
  r.autoApprove = !!on;
  if (on && r.permission?.kind === 'permission') r.permission.resolve({ decision: 'allow' });
  return true;
}

export function answerPermission(convId, reqId, answer) {
  const r = active.get(convId);
  if (!r?.permission || r.permission.reqId !== reqId) return false;
  r.permission.resolve(answer);
  return true;
}

// ---------- quyền dùng tool ----------

const READ_ONLY_TOOLS = new Set(['Read', 'Glob', 'Grep', 'LS', 'TodoWrite', 'TaskCreate', 'TaskUpdate', 'TaskList', 'TaskGet', 'Skill', 'ToolSearch']);
const DANGEROUS = /\b(rm|rmdir|del|erase|format|Remove-Item|shutdown|git\s+push|curl|wget|Invoke-WebRequest)\b/i;

function underDir(file, dir) {
  const a = path.resolve(file).toLowerCase();
  const d = path.resolve(dir).toLowerCase();
  return a.startsWith(d + path.sep);
}

// Các bước mà prompt nghiệp vụ luôn cần → cho chạy luôn, không hỏi.
function autoAllowed(toolName, input) {
  if (READ_ONLY_TOOLS.has(toolName)) return true;
  if (toolName === 'Bash' || toolName === 'PowerShell') {
    const cmd = String(input.command ?? '');
    if (DANGEROUS.test(cmd)) return false;
    // Lệnh của quy trình, hoặc lệnh đọc/xử lý file trong thư mục kết quả và file đã tải lên.
    // `shusei-check`: hệ 修正リストチェック (thư mục riêng, config.resultDirs).
    return /(?:flyer|shusei)-check(\.exe|\.cmd)?\b/i.test(cmd) || /\bcargo\s+(build|--version)\b/.test(cmd) || /setup-env\.cmd/i.test(cmd)
      || cmd.includes('チラシ点検結果') || cmd.includes(UPLOADS_DIR_NAME);
  }
  if (toolName === 'Write' || toolName === 'Edit') {
    const file = String(input.file_path ?? '');
    return underDir(file, flyerResultsDir) || extraResultDirs.some((d) => underDir(file, d)) || ['ai-review.json', 'flyer-stores.json'].includes(path.basename(file));
  }
  return false;
}

function makeCanUseTool(conv, run) {
  return async (toolName, input, { signal, toolUseID }) => {
    const result = await decideTool(conv, run, toolName, input, signal);
    // Lệnh exe đã lấy khoá ở PreToolUse mà bị từ chối thì không chạy: nhả khoá ngay.
    if (result.behavior === 'deny' && toolUseID) releaseExe(conv, run, toolUseID);
    return result;
  };
}

async function decideTool(conv, run, toolName, input, signal) {
  const allow = (updatedInput = input) => ({ behavior: 'allow', updatedInput });
  if (toolName !== 'AskUserQuestion' && (run.autoApprove || autoAllowed(toolName, input) || conv.alwaysAllow?.includes(toolName))) return allow();

  const reqId = randomUUID();
  const kind = toolName === 'AskUserQuestion' ? 'question' : 'permission';
  const answer = await new Promise((resolve) => {
    run.permission = { reqId, kind, toolName, input: trimInput(input), resolve };
    broadcast(conv.id, { type: 'permission', reqId, kind, toolName, input: trimInput(input) });
    signal.addEventListener('abort', () => resolve({ decision: 'deny' }), { once: true });
  });
  run.permission = null;
  broadcast(conv.id, { type: 'permission_resolved', reqId });

  if (kind === 'question') {
    if (answer.decision === 'deny' || !answer.answers) return { behavior: 'deny', message: 'Người dùng bỏ qua câu hỏi.' };
    return allow({ ...input, answers: answer.answers });
  }
  if (answer.decision === 'always') conv.alwaysAllow = [...new Set([...(conv.alwaysAllow ?? []), toolName])];
  if (answer.decision === 'allow' || answer.decision === 'always') return allow();
  return { behavior: 'deny', message: answer.message || 'Người dùng từ chối trên giao diện web.' };
}

// Chế độ nhiều người dùng, hook PreToolUse (chạy cả khi "tự động cho phép" / bypassPermissions, khác canUseTool):
// 1) không cho Claude đụng tới dữ liệu của người khác; 2) lệnh flyer-check.exe chờ khoá toàn máy (store dùng
// chung). Gộp một hook: hai hook chạy song song thì lệnh bị chặn ở (1) vẫn có thể giữ khoá ở (2) mà không nhả.
function preToolHook(conv, run) {
  const deny = (reason) => ({ hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'deny', permissionDecisionReason: reason } });
  return async (input) => {
    const reason = blockedReason(input.tool_input, conv);
    if (reason) return deny(reason);
    if (input.tool_name === 'Bash' && pipeHeadHang(input.tool_input?.command)) {
      return deny('Trên Git Bash máy này, vòng lặp / nhóm lệnh dẫn sang `| head` sẽ treo mãi khi head thoát. Ghi kết quả ra file tạm (vd `> /tmp/x.txt`) rồi đọc một phần (`head -60 /tmp/x.txt`), hoặc giới hạn ngay trong vòng lặp.');
    }
    if (!['Bash', 'PowerShell'].includes(input.tool_name) || !isFlyerCheckRun(input.tool_input?.command)) return {};
    if (input.tool_input?.run_in_background) {
      return deny('Chạy flyer-check.exe trực tiếp, không chạy nền: các job dùng chung kho dữ liệu nên phải xếp lượt chạy exe.');
    }
    try {
      const release = await exeLock.acquire(input.tool_use_id, {
        signal: run.abort.signal,
        onWait: (ahead) => emit(conv, { type: 'exe', state: 'wait', ahead }),
      });
      const window = { start: Date.now(), end: null };
      run.exeWindows.push(window);
      run.exeHolds.set(input.tool_use_id, () => {
        window.end = Date.now();
        release();
      });
      emit(conv, { type: 'exe', state: 'run' });
      return {};
    } catch {
      return deny('Job đã dừng.');
    }
  };
}

const releaseHook = (conv, run) => async (input) => {
  releaseExe(conv, run, input.tool_use_id);
  return {};
};

// Hook của Codex (codex-hook.mjs) gọi về qua /internal/codex-hook: cùng luật với hook của Claude. Input của
// Codex cùng dạng (tool_name `Bash`, tool_input.command, tool_use_id). Chế độ một người (desktop) như Claude:
// không chặn, không khoá.
export async function handleCodexHook(convId, input) {
  const run = active.get(convId);
  const conv = getConversation(convId);
  const pre = input?.hook_event_name === 'PreToolUse';
  if (!run || !conv) {
    return pre ? { hookSpecificOutput: { hookEventName: 'PreToolUse', permissionDecision: 'deny', permissionDecisionReason: 'Job không còn chạy.' } } : {};
  }
  const out = !auth.enabled ? {} : pre ? await preToolHook(conv, run)(input) : await releaseHook(conv, run)(input);
  // Lệnh đã duyệt: runCodex đối chiếu với lệnh Codex thực chạy (lưới an toàn khi hook không chạy).
  if (pre && out?.hookSpecificOutput?.permissionDecision !== 'deny' && input.tool_input?.command) run.codexHooked.push(String(input.tool_input.command));
  return out;
}

// Hook của agy (agy-hook.mjs) gọi về qua /internal/agy-hook. JSON của agy khác Claude (toolCall.name / args,
// conversationId + stepIdx, không có tên sự kiện) → đổi sang dạng Claude rồi dùng đúng preToolHook / releaseExe.
// `run_command` là PowerShell (không phải Git Bash) nên đổi thành 'PowerShell': vẫn khoá exe, không áp luật `| head`
// của Git Bash. Tool ngoài quy trình (subagent, trình duyệt, lịch chạy…) luôn bị chặn, cả ở chế độ một người.
export async function handleAgyHook(convId, event, input) {
  const run = active.get(convId);
  const conv = getConversation(convId);
  const pre = event === 'pre';
  const deny = (reason) => ({ decision: 'deny', reason });
  if (!run || !conv) return pre ? deny('Job không còn chạy.') : {};
  run.agyAlive = true;
  if (event === 'invocation') return {};
  const name = input?.toolCall?.name;
  const args = input?.toolCall?.args ?? {};
  const id = stepId(input?.conversationId, input?.stepIdx);
  if (!pre) {
    releaseExe(conv, run, id);
    return {};
  }
  if (deniedTool(name)) return deny(`Tool ${name} không dùng trong job kiểm tra tờ rơi.`);
  const claudeInput = {
    hook_event_name: 'PreToolUse',
    tool_name: name === 'run_command' ? 'PowerShell' : name,
    tool_input: name === 'run_command' ? { command: String(args.CommandLine ?? ''), ...args } : args,
    tool_use_id: id,
  };
  const out = auth.enabled ? await preToolHook(conv, run)(claudeInput) : {};
  if (out?.hookSpecificOutput?.permissionDecision === 'deny') return deny(out.hookSpecificOutput.permissionDecisionReason);
  run.agyApproved.add(id);
  return { decision: 'allow' };
}

// Nhả khoá exe của một lượt gọi tool (PostToolUse / PostToolUseFailure / PermissionDenied / bị từ chối / hết lượt).
function releaseExe(conv, run, toolUseId) {
  const release = run.exeHolds.get(toolUseId);
  if (!release) return;
  run.exeHolds.delete(toolUseId);
  release();
  emit(conv, { type: 'exe', state: 'idle' });
}

// Ghi token của lượt vào sổ (chỉ chế độ nhiều người dùng). Có `result`: hiệu số modelUsage so với lần chụp
// trước của hội thoại (số của session resume có thể cộng dồn). Không có (dừng / lỗi): cộng usage từng message.
function recordTurnUsage(conv, { result, msgUsage, effort, status, durationMs }) {
  if (!auth.enabled) return;
  let perModel;
  let partial = false;
  // Session resume chưa từng chụp (hội thoại có trước khi có sổ): số đầu tiên gồm cả các lượt cũ.
  const includesEarlier = !conv.usageSnapshot && (conv.messages ?? []).filter((m) => m.role === 'assistant').length > 1;
  if (result?.modelUsage && Object.keys(result.modelUsage).length) {
    const current = normalizeModelUsage(result.modelUsage);
    perModel = usageDelta(current, conv.usageSnapshot);
    conv.usageSnapshot = current;
    if (process.env.FLYER_USAGE_DEBUG) console.log('[usage]', JSON.stringify({ conv: conv.id, delta: perModel, messages: sumMessageUsage(msgUsage) }));
  } else {
    perModel = sumMessageUsage(msgUsage);
    partial = true;
  }
  const owner = ownerOf(conv);
  try {
    recordUsage({ userId: owner, username: getUser(owner)?.username ?? null, convId: conv.id, effort, durationMs, status, partial, includesEarlier: includesEarlier && !partial, perModel });
  } catch (err) {
    console.error('Không ghi được sổ token:', err?.message || err);
  }
}

// ---------- tiện ích ----------

function trimInput(input) {
  const out = {};
  for (const [k, v] of Object.entries(input ?? {})) {
    out[k] = typeof v === 'string' && v.length > 4000 ? `${v.slice(0, 4000)}…(${v.length} ký tự)` : v;
  }
  return out;
}

function toolResultText(content) {
  if (typeof content === 'string') return content;
  if (Array.isArray(content)) return content.map((c) => (c.type === 'text' ? c.text : c.type === 'image' ? '[ảnh]' : '')).join('\n');
  return '';
}

function listFiles(dir, base = dir, out = [], depth = 0) {
  if (depth > 3 || out.length > 800) return out;
  let entries = [];
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  for (const e of entries) {
    const full = path.join(dir, e.name);
    if (e.isDirectory()) listFiles(full, base, out, depth + 1);
    else {
      try {
        out.push({ rel: path.relative(base, full).split(path.sep).join('/'), path: full, size: fs.statSync(full).size });
      } catch {}
    }
  }
  return out;
}

// Thư mục job: lấy từ dòng `出力先:` (stderr của flyer-check.exe), từ file Claude ghi,
// và dự phòng là thư mục mới trong Desktop\チラシ点検結果. Dự phòng:
// - ứng dụng desktop (1 job một lúc): thư mục tạo sau lúc bắt đầu lượt;
// - nhiều người dùng (job song song): chỉ thư mục tạo trong lúc chính lượt này giữ khoá exe (exeWindows). Exe
//   xếp hàng toàn máy nên thư mục đó chắc chắn của lượt này, không gắn nhầm kết quả của người khác.
//   KHÔNG nới khoảng: người kế tiếp lấy khoá ngay khi mình nhả và tạo thư mục trong vài trăm ms (thử thật
//   2026-10-05: nới ±2 s đã gắn thư mục 1107 của người B vào hội thoại 1031 của người A).
function collectOutputs(jobDirs, startedAt, exeWindows = null) {
  try {
    for (const e of fs.readdirSync(flyerResultsDir, { withFileTypes: true })) {
      const full = path.join(flyerResultsDir, e.name);
      if (!e.isDirectory()) continue;
      const born = fs.statSync(full).birthtimeMs;
      const mine = exeWindows ? exeWindows.some((w) => born >= w.start && born <= (w.end ?? Date.now())) : born >= startedAt - 5000;
      if (mine) jobDirs.add(full);
    }
  } catch {}
  return [...jobDirs]
    .filter((d) => fs.existsSync(d))
    .map((d) => ({ dir: d, name: path.basename(d), files: listFiles(d) }));
}

// ---------- chạy một lượt ----------

// Ngôn ngữ báo cáo do prompt nghiệp vụ quyết định (theo câu yêu cầu của người dùng), Marker không
// gửi kèm chỉ thị ngôn ngữ nào. `lang` ở đây chỉ là ngôn ngữ của câu yêu cầu, dùng để viết các
// ghi chú kèm theo (danh sách file, báo cáo của project) cùng ngôn ngữ, không làm lệch quy tắc của prompt.
// feature: chức năng đã chọn (findFeature) → câu lệnh của nó ghép trước câu người dùng gõ khi gửi AI; tin nhắn chỉ lưu
// tên chức năng.
export function startTurn(convId, { text, feature = null, attachments = [], model, effort, lang = null, autoApprove = true }) {
  const conv = getConversation(convId);
  if (!conv) throw Object.assign(new Error('Không tìm thấy hội thoại'), { status: 404 });
  if (active.has(convId)) throw Object.assign(new Error('Hội thoại đang chạy'), { status: 409 });

  const run = { abort: new AbortController(), state: 'queued', permission: null, autoApprove: !!autoApprove, exeHolds: new Map(), exeWindows: [], codexHooked: [], agyApproved: new Set(), agyAlive: false };
  active.set(convId, run);

  const userMsg = { id: randomUUID(), role: 'user', text, attachments, lang, createdAt: new Date().toISOString() };
  if (feature) userMsg.feature = { file: feature.file, label: feature.label };
  emit(conv, { type: 'message_add', message: userMsg });
  emit(conv, { type: 'message_add', message: { id: randomUUID(), role: 'assistant', model, effort, blocks: [], status: 'queued', createdAt: new Date().toISOString() } });
  if (conv.messages.length === 2) emit(conv, { type: 'meta', title: autoTitle(String(text).trim() || feature?.label || '', attachments, conv.kind) });

  const owner = auth.enabled ? ownerOf(conv) ?? '' : 'local';
  run.cancelQueue = scheduler.enqueue(
    owner,
    () => runTurn(conv, run, { text: featurePrompt(feature, text), attachments, model, effort, lang }),
    // Lý do còn chờ: 'own' = tài khoản này đang chạy job khác; 'full' = toàn máy đủ job.
    (w) => emit(conv, { type: 'status', status: 'queued', wait: w.reason, running: w.running, limit: w.limit }),
  );
}

async function runTurn(conv, run, { text, attachments, model, effort, lang }) {
  if (run.abort.signal.aborted) {
    emit(conv, { type: 'done', status: 'stopped' });
    active.delete(conv.id);
    saveNow(conv);
    return;
  }
  run.state = 'running';
  emit(conv, { type: 'status', status: 'running' });

  const startedAt = Date.now();
  const jobDirs = new Set();
  const msgUsage = new Map(); // message.id -> { model, usage } của mọi lần gọi API trong lượt (kể cả subagent)
  let prompt = text;
  if (attachments.length) {
    const label = lang === 'ja' ? '添付ファイル（フルパス）' : lang === 'vi' ? 'File đính kèm (đường dẫn đầy đủ)' : 'Attached files / 添付ファイル';
    prompt += `\n\n${label}:\n${attachments.map((a) => `- ${a.path}`).join('\n')}`;
  }
  // Ghi chú ẩn (không hiện trong khung chat): báo cáo đã lưu của project.
  if (conv.projectId) prompt += projectContext(conv.projectId, lang);

  const runQuery = async (resume) => {
    const q = query({
      prompt,
      options: {
        cwd: paths.projectRoot,
        model,
        effort: effort || undefined,
        resume: resume || undefined,
        systemPrompt: { type: 'preset', preset: 'claude_code' },
        settingSources: ['user', 'project', 'local'],
        includePartialMessages: true,
        // Tự động cho phép = chế độ bypassPermissions của Claude CLI (như --dangerously-skip-permissions):
        // không hỏi quyền. Câu hỏi AskUserQuestion vẫn hiện trên giao diện qua canUseTool.
        permissionMode: run.autoApprove ? 'bypassPermissions' : 'default',
        allowDangerouslySkipPermissions: run.autoApprove || undefined,
        abortController: run.abort,
        canUseTool: makeCanUseTool(conv, run),
        // Hook chờ khoá exe có thể lâu (người trước đang chạy flyer-check.exe): cho tối đa 1 giờ.
        hooks: auth.enabled ? {
          PreToolUse: [{ hooks: [preToolHook(conv, run)], timeout: 3600 }],
          PostToolUse: [{ hooks: [releaseHook(conv, run)] }],
          PostToolUseFailure: [{ hooks: [releaseHook(conv, run)] }],
          PermissionDenied: [{ hooks: [releaseHook(conv, run)] }],
        } : undefined,
        pathToClaudeCodeExecutable: claudePath,
        // Hội thoại 万代 (修正リスト): tắt bộ nhớ tự động của Claude (người dùng 2026-11-17) — không đọc / ghi ghi chú về
        // List cũ; List chỉ lấy từ file đính kèm hoặc kho List theo tuần qua shusei-check.exe. Hội thoại York giữ nguyên.
        env: { ...process.env, CLAUDE_AGENT_SDK_CLIENT_APP: 'marker-ui/0.3', ...(conv.kind === 'shusei' ? { CLAUDE_CODE_DISABLE_AUTO_MEMORY: '1' } : {}) },
        stderr: (d) => process.stderr.write(`[claude] ${d}`),
      },
    });
    let result = null;
    for await (const m of q) {
      if (m.type === 'assistant' && m.message?.id) msgUsage.set(m.message.id, { model: m.message.model, usage: m.message.usage });
      if (m.type === 'system' && m.subtype === 'init') {
        if (m.session_id !== conv.sessionId) emit(conv, { type: 'meta', sessionId: m.session_id });
      } else if (m.type === 'stream_event' && !m.parent_tool_use_id) {
        const e = m.event;
        if (e.type === 'content_block_start' && e.content_block?.type === 'text') emit(conv, { type: 'text_block' });
        else if (e.type === 'content_block_delta' && e.delta?.type === 'text_delta') emit(conv, { type: 'text', delta: e.delta.text });
      } else if (m.type === 'assistant' && !m.parent_tool_use_id) {
        for (const b of m.message.content ?? []) {
          if (b.type !== 'tool_use') continue;
          emit(conv, { type: 'tool_start', id: b.id, name: b.name, input: trimInput(b.input) });
          const file = b.input?.file_path;
          if ((b.name === 'Write' || b.name === 'Edit') && file && underDir(file, flyerResultsDir)) jobDirs.add(path.dirname(path.resolve(file)));
        }
      } else if (m.type === 'user' && !m.parent_tool_use_id && Array.isArray(m.message?.content)) {
        for (const b of m.message.content) {
          if (b.type !== 'tool_result') continue;
          const out = toolResultText(b.content);
          for (const match of out.matchAll(/出力先:\s*(.+)/g)) jobDirs.add(match[1].trim());
          emit(conv, { type: 'tool_result', id: b.tool_use_id, text: out.length > 20000 ? `${out.slice(0, 20000)}\n…(đã cắt, ${out.length} ký tự)` : out, isError: !!b.is_error });
        }
      } else if (m.type === 'result') {
        result = m;
      }
    }
    return result;
  };

  let result = null;
  try {
    if (isCodexModel(model)) {
      await runCodex(conv, run, { prompt, model, effort, startedAt, jobDirs });
      return;
    }
    if (isAgyModel(model)) {
      await runAgy(conv, run, { prompt, model, effort, lang, startedAt, jobDirs });
      return;
    }
    try {
      result = await runQuery(conv.sessionId);
    } catch (err) {
      // Hội thoại copy từ máy khác: session cũ không có trong ~/.claude của máy này → chạy session mới.
      if (conv.sessionId && !run.abort.signal.aborted && /no conversation found|session/i.test(String(err?.message))) {
        emit(conv, { type: 'meta', sessionId: null });
        conv.usageSnapshot = null;
        result = await runQuery(null);
      } else throw err;
    }
    const outputs = collectOutputs(jobDirs, startedAt, auth.enabled ? run.exeWindows : null);
    if (outputs.length) emit(conv, { type: 'outputs', outputs });
    if (outputs.length) {
      const before = conv.projectId ?? null;
      const pid = autoAssignProject(conv, outputs);
      if (pid !== before) emit(conv, { type: 'meta', projectId: pid });
    }
    const isError = !result || result.is_error;
    recordTurnUsage(conv, { result, msgUsage, effort, status: isError ? 'error' : 'done', durationMs: result?.duration_ms ?? Date.now() - startedAt });
    emit(conv, {
      type: 'done',
      status: isError ? 'error' : 'done',
      costUsd: result?.total_cost_usd,
      durationMs: result?.duration_ms,
      error: isError ? String(result?.result || result?.errors?.join('\n') || result?.subtype || 'Không có kết quả') : undefined,
    });
  } catch (err) {
    const outputs = collectOutputs(jobDirs, startedAt, auth.enabled ? run.exeWindows : null);
    if (outputs.length) emit(conv, { type: 'outputs', outputs });
    if (outputs.length) {
      const before = conv.projectId ?? null;
      const pid = autoAssignProject(conv, outputs);
      if (pid !== before) emit(conv, { type: 'meta', projectId: pid });
    }
    recordTurnUsage(conv, { result, msgUsage, effort, status: run.abort.signal.aborted ? 'stopped' : 'error', durationMs: Date.now() - startedAt });
    if (run.abort.signal.aborted) emit(conv, { type: 'done', status: 'stopped' });
    else emit(conv, { type: 'done', status: 'error', error: String(err?.message || err) });
  } finally {
    // Lượt kết thúc / bị dừng giữa chừng: không để khoá exe treo lại cho người khác.
    for (const id of [...run.exeHolds.keys()]) releaseExe(conv, run, id);
    active.delete(conv.id);
    saveNow(conv);
  }
}

// Một lượt chạy bằng Codex (GPT). Phiên Codex riêng (`conv.codexThreadId`), không trộn với session Claude.
async function runCodex(conv, run, { prompt, model, effort, startedAt, jobDirs }) {
  const result = await runCodexTurn({
    prompt: expandMentions(prompt, paths.projectRoot),
    model,
    effort,
    threadId: conv.codexThreadId,
    convId: conv.id,
    signal: run.abort.signal,
    on: {
      hooked: (raw) => {
        const i = run.codexHooked.findIndex((c) => sameCommand(c, raw));
        if (i < 0) return false;
        run.codexHooked.splice(i, 1);
        return true;
      },
      thread: (id) => {
        conv.codexThreadId = id;
        scheduleSave(conv);
      },
      text: (text) => {
        emit(conv, { type: 'text_block' });
        emit(conv, { type: 'text', delta: text });
      },
      tool: (id, name, input) => {
        emit(conv, { type: 'tool_start', id, name, input: trimInput(input) });
        for (const f of input.files ?? []) if (underDir(f, flyerResultsDir)) jobDirs.add(path.dirname(path.resolve(f)));
      },
      toolResult: (id, out, isError) => {
        for (const match of out.matchAll(/出力先:\s*(.+)/g)) jobDirs.add(match[1].trim());
        emit(conv, { type: 'tool_result', id, text: out.length > 20000 ? `${out.slice(0, 20000)}\n…(đã cắt, ${out.length} ký tự)` : out, isError });
      },
    },
  });
  const outputs = collectOutputs(jobDirs, startedAt, auth.enabled ? run.exeWindows : null);
  if (outputs.length) {
    emit(conv, { type: 'outputs', outputs });
    const before = conv.projectId ?? null;
    const pid = autoAssignProject(conv, outputs);
    if (pid !== before) emit(conv, { type: 'meta', projectId: pid });
  }
  const aborted = run.abort.signal.aborted;
  const status = aborted ? 'stopped' : result.error ? 'error' : 'done';
  const durationMs = Date.now() - startedAt;
  if (auth.enabled) {
    const owner = ownerOf(conv);
    try {
      recordUsage({ userId: owner, username: getUser(owner)?.username ?? null, convId: conv.id, effort, durationMs, status, partial: !result.usage, perModel: codexUsage(model, result.usage) });
    } catch (err) {
      console.error('Không ghi được sổ token:', err?.message || err);
    }
  }
  emit(conv, { type: 'done', status, durationMs, error: status === 'error' ? result.error : undefined });
}

// Một lượt chạy bằng Gemini qua Antigravity CLI. Phiên agy riêng (`conv.agyConversationId`), không trộn với session
// Claude / thread Codex. Model đã gồm mức suy nghĩ (vd gemini-3.8-flash-high) nên không có lựa chọn effort.
async function runAgy(conv, run, { prompt, model, effort, lang, startedAt, jobDirs }) {
  // agy đọc GEMINI.md / AGENTS.md, không đọc CLAUDE.md: chỉ cho nó file hướng dẫn chung của dự án.
  const guide = path.join(paths.projectRoot, 'CLAUDE.md');
  const note = !fs.existsSync(guide)
    ? ''
    : lang === 'ja'
      ? `\n\n(プロジェクト共通の指示: \`${guide}\` を最初に読んで従ってください。)`
      : `\n\n(Hướng dẫn chung của dự án: đọc \`${guide}\` trước rồi làm theo.)`;
  const result = await runAgyTurn({
    prompt: expandMentions(prompt, paths.projectRoot) + note,
    model,
    conversationId: conv.agyConversationId,
    convId: conv.id,
    signal: run.abort.signal,
    on: {
      alive: () => run.agyAlive,
      approved: (id) => run.agyApproved.has(id),
      thread: (id) => {
        conv.agyConversationId = id;
        scheduleSave(conv);
      },
      text_block: () => emit(conv, { type: 'text_block' }),
      text: (delta) => emit(conv, { type: 'text', delta }),
      tool: (id, name, input) => {
        emit(conv, { type: 'tool_start', id, name, input: trimInput(input) });
        for (const f of input.files ?? []) if (underDir(f, flyerResultsDir)) jobDirs.add(path.dirname(path.resolve(f)));
      },
      toolResult: (id, out, isError) => {
        for (const match of out.matchAll(/出力先:\s*(.+)/g)) jobDirs.add(match[1].trim());
        emit(conv, { type: 'tool_result', id, text: out.length > 20000 ? `${out.slice(0, 20000)}\n…(đã cắt, ${out.length} ký tự)` : out, isError });
      },
      // Dự phòng khi PostToolUse không về: bước đã xong thì nhả khoá exe (gọi lại cũng không sao).
      toolDone: (id) => releaseExe(conv, run, id),
    },
  });
  const outputs = collectOutputs(jobDirs, startedAt, auth.enabled ? run.exeWindows : null);
  if (outputs.length) {
    emit(conv, { type: 'outputs', outputs });
    const before = conv.projectId ?? null;
    const pid = autoAssignProject(conv, outputs);
    if (pid !== before) emit(conv, { type: 'meta', projectId: pid });
  }
  const aborted = run.abort.signal.aborted;
  const status = aborted ? 'stopped' : result.error ? 'error' : 'done';
  const durationMs = Date.now() - startedAt;
  if (auth.enabled) {
    const owner = ownerOf(conv);
    try {
      recordUsage({ userId: owner, username: getUser(owner)?.username ?? null, convId: conv.id, effort, durationMs, status, partial: !result.usage, perModel: agyUsage(model, result.usage) });
    } catch (err) {
      console.error('Không ghi được sổ token:', err?.message || err);
    }
  }
  emit(conv, { type: 'done', status, durationMs, error: status === 'error' ? result.error : undefined });
}

// Cho test (server/test/runner-lock.test.mjs).
export const _internal = { preToolHook, releaseHook, collectOutputs, exeLock };

// Số hội thoại đang chạy hoặc chờ lượt (ứng dụng desktop hỏi trước khi đóng cửa sổ).
export function activeCount() {
  return active.size;
}
