// Chạy một lượt chat bằng Codex CLI (model GPT, thử nghiệm — người dùng chốt 2026-10-06: thêm GPT-6.1 Sol,
// giữ Opus / Sonnet). Codex chạy `codex exec --json`: mỗi dòng stdout là một sự kiện JSONL, đổi sang đúng các
// sự kiện giao diện đã có (text, tool_start / tool_result). Luật an toàn đi qua hook của Codex (codex-hook.mjs)
// gọi về server: chặn dữ liệu người khác và khoá flyer-check.exe toàn máy, y như hook của Claude.
import { spawn, execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';
import { fileURLToPath } from 'node:url';
import { config, paths } from './paths.mjs';

// Token bí mật của tiến trình server: chỉ hook do chính server khởi chạy mới gọi được /internal/codex-hook
// (server còn mở ra ngoài qua zrok, Host đã viết lại thành localhost).
export const hookToken = randomUUID();
let hookPort = null;
export const setHookPort = (port) => (hookPort = port);

const HOOK_SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), 'codex-hook.mjs');

export const isCodexModel = (model) => config.models?.find((m) => m.id === model)?.provider === 'codex';

export function codexPath() {
  const p = config.codexPath;
  return p && fs.existsSync(p) ? p : null;
}

// Chuỗi TOML (chuỗi JSON hợp lệ cũng là chuỗi cơ bản TOML hợp lệ).
const toml = (s) => JSON.stringify(s);
const slash = (p) => p.split(path.sep).join('/');

// Claude Code tự mở `@file`; Codex thì không: đổi `@PROMPT-…md` thành đường dẫn đầy đủ để Codex tự đọc.
export function expandMentions(text, root) {
  return String(text).replace(/(^|\s)@([^\s@]+\.(?:md|txt|json))/g, (m, sp, rel) => {
    const full = path.resolve(root, rel);
    return fs.existsSync(full) ? `${sp}\`${full}\` (đọc toàn bộ file này trước rồi làm đúng theo nó)` : m;
  });
}

// Codex chạy lệnh hook qua PowerShell: `"C:\Program Files\nodejs\node.exe" "…"` là lỗi cú pháp, và hook lỗi thì
// Codex CHO lệnh chạy tiếp (thử thật 2026-10-06). Nên hook là một file .cmd (đường dẫn không dấu cách, dùng tên
// ngắn 8.3 nếu cần) gọi node bằng đường dẫn đầy đủ trong ngoặc — cmd hiểu đúng.
let hookCommand = null;
function shortPath(p) {
  if (!/\s/.test(p) || process.platform !== 'win32') return p;
  try {
    const out = execFileSync('cmd', ['/d', '/c', `for %I in ("${p}") do @echo %~sI`], { encoding: 'utf8', windowsHide: true }).trim();
    return out && !/\s/.test(out) ? out : p;
  } catch {
    return p;
  }
}
function hookCmd() {
  if (hookCommand) return hookCommand;
  const file = HOOK_SCRIPT.replace(/\.mjs$/, '.cmd');
  fs.writeFileSync(file, `@"${process.execPath}" "${HOOK_SCRIPT}"\r\n`);
  hookCommand = slash(shortPath(file));
  return hookCommand;
}

function codexArgs({ model, effort, threadId, root }) {
  const hook = (timeout) => `[{matcher="*", hooks=[{type="command", command=${toml(hookCmd())}, timeout=${timeout}}]}]`;
  const options = [
    '--json',
    '--skip-git-repo-check',
    // Không nạp ~/.codex/config.toml của máy (plugin, MCP, computer use…): chỉ đúng cấu hình dưới đây.
    '--ignore-user-config',
    // Hook do chính server sinh ra (không phải hook lạ) — xem đầu file.
    '--dangerously-bypass-hook-trust',
    // Như Claude ở chế độ "tự động cho phép": không hỏi quyền; hook là lớp kiểm soát.
    '--dangerously-bypass-approvals-and-sandbox',
    '-m', model,
    '-c', `model_reasoning_effort=${toml(effort || 'high')}`,
    // Hướng dẫn dự án nằm trong CLAUDE.md (Codex mặc định chỉ đọc AGENTS.md).
    '-c', 'project_doc_fallback_filenames=["CLAUDE.md"]',
    // Chờ khoá exe có thể lâu (người trước đang chạy flyer-check.exe): cho tối đa 1 giờ như hook của Claude.
    '-c', `hooks.PreToolUse=${hook(3600)}`,
    '-c', `hooks.PostToolUse=${hook(60)}`,
  ];
  return threadId ? ['exec', 'resume', ...options, threadId, '-'] : ['exec', ...options, '-C', root, '-'];
}

function killTree(child) {
  if (!child?.pid || child.exitCode !== null) return;
  try {
    if (process.platform === 'win32') execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
    else child.kill('SIGKILL');
  } catch {}
}

// Dòng lệnh Codex đưa ra có dạng `"…powershell.exe" -Command '…'` hoặc `-Command "…"`: hiện phần lệnh bên trong.
export function innerCommand(command) {
  const text = String(command ?? '');
  const single = text.match(/-Command\s+'([\s\S]*)'\s*$/);
  if (single) return single[1].replace(/''/g, "'");
  const double = text.match(/-Command\s+"([\s\S]*)"\s*$/);
  return double ? double[1].replace(/\\"/g, '"').replace(/\\\\/g, '\\') : text;
}

// So lệnh của hook với lệnh Codex thực chạy, bỏ qua khác biệt thoát ký tự (ngoặc, \, khoảng trắng).
const loose = (s) => String(s ?? '').replace(/["'`\\\s]/g, '').toLowerCase();
export const sameCommand = (hooked, ran) => {
  const a = loose(hooked);
  return !!a && (loose(innerCommand(ran)) === a || loose(ran).includes(a));
};

/**
 * Chạy một lượt. `on` nhận các sự kiện đã đổi: text(text), tool(id, name, input), toolResult(id, text, isError),
 * thread(threadId). Trả về { threadId, usage, error }.
 */
export function runCodexTurn({ prompt, model, effort, threadId, convId, signal, on }) {
  const exe = codexPath();
  if (!exe) return Promise.resolve({ error: 'Chưa cấu hình Codex CLI (config.json → codexPath).' });
  const root = paths.projectRoot;
  const child = spawn(exe, codexArgs({ model, effort, threadId, root }), {
    cwd: root,
    windowsHide: true,
    env: {
      ...process.env,
      MARKER_HOOK_URL: `http://127.0.0.1:${hookPort}/internal/codex-hook`,
      MARKER_HOOK_TOKEN: hookToken,
      MARKER_HOOK_CONV: convId,
    },
  });
  const onAbort = () => killTree(child);
  signal.addEventListener('abort', onAbort, { once: true });
  child.stdin.end(prompt);

  let stderr = '';
  child.stderr.on('data', (d) => {
    stderr = (stderr + d).slice(-4000);
    process.stderr.write(`[codex] ${d}`);
  });
  const started = new Set();
  const state = { threadId: threadId ?? null, usage: null, error: null };
  // Lưới an toàn: hook lỗi thì Codex vẫn chạy lệnh. Mỗi lệnh shell phải khớp một lần PreToolUse server đã duyệt
  // (`on.hooked(command)` lấy ra); không khớp → dừng ngay, không chạy tiếp mà không có luật chặn / khoá exe.
  const guard = (raw) => {
    if (on.hooked?.(raw)) return true;
    state.error = 'Hook an toàn của Codex không chạy cho lệnh này — đã dừng job để không chạy lệnh ngoài luật chặn dữ liệu / khoá exe.';
    killTree(child);
    return false;
  };
  const startTool = (id, name, input, raw) => {
    if (started.has(id)) return;
    started.add(id);
    if (name === 'Bash' && !guard(raw)) return;
    on.tool(id, name, input);
  };
  const handle = (ev) => {
    const item = ev.item;
    switch (ev.type) {
      case 'thread.started':
        state.threadId = ev.thread_id;
        on.thread(ev.thread_id);
        break;
      case 'turn.completed':
        state.usage = ev.usage ?? null;
        break;
      case 'turn.failed':
        state.error = ev.error?.message || 'Codex báo lỗi lượt chạy';
        break;
      case 'error':
        state.error = ev.message || 'Codex báo lỗi';
        break;
      case 'item.started':
      case 'item.updated':
        if (item?.type === 'command_execution') startTool(item.id, 'Bash', { command: innerCommand(item.command) }, item.command);
        break;
      case 'item.completed':
        if (!item) break;
        if (item.type === 'agent_message' && item.text) on.text(item.text);
        else if (item.type === 'command_execution') {
          startTool(item.id, 'Bash', { command: innerCommand(item.command) }, item.command);
          if (started.has(item.id)) on.toolResult(item.id, item.aggregated_output ?? '', item.status === 'failed' || (item.exit_code ?? 0) !== 0);
        } else if (item.type === 'file_change') {
          const files = (item.changes ?? []).map((c) => c.path);
          startTool(item.id, 'Edit', { file_path: files.join(', '), files });
          on.toolResult(item.id, (item.changes ?? []).map((c) => `${c.kind ?? 'update'}: ${c.path}`).join('\n'), item.status === 'failed');
        } else if (item.type === 'mcp_tool_call' || item.type === 'web_search') {
          startTool(item.id, item.type === 'web_search' ? 'WebSearch' : `${item.server ?? 'mcp'}:${item.tool ?? ''}`, item.arguments ?? { query: item.query });
          on.toolResult(item.id, JSON.stringify(item.result ?? item.error ?? '').slice(0, 20000), !!item.error);
        } else if (item.type === 'error' && !/dangerously-bypass-hook-trust/.test(item.message ?? '')) {
          on.text(`⚠ ${item.message}`);
        }
        break;
    }
  };

  const lines = readline.createInterface({ input: child.stdout });
  lines.on('line', (line) => {
    try {
      handle(JSON.parse(line));
    } catch {}
  });
  return new Promise((resolve) => {
    child.on('error', (err) => resolve({ ...state, error: `Không chạy được Codex CLI: ${err.message}` }));
    child.on('close', (code) => {
      signal.removeEventListener('abort', onAbort);
      if (!state.error && code !== 0 && !signal.aborted) state.error = `Codex thoát mã ${code}${stderr.trim() ? `: ${stderr.trim().split('\n').pop()}` : ''}`;
      resolve(state);
    });
  });
}

// usage của Codex (turn.completed) -> dạng sổ token. `input_tokens` của OpenAI đã gồm phần cache.
export function codexUsage(model, usage) {
  if (!usage) return {};
  const cached = usage.cached_input_tokens ?? 0;
  return {
    [model]: {
      inputTokens: Math.max(0, (usage.input_tokens ?? 0) - cached),
      outputTokens: usage.output_tokens ?? 0,
      cacheReadTokens: cached,
      cacheWriteTokens: usage.cache_write_input_tokens ?? 0,
      costUsd: 0,
    },
  };
}
