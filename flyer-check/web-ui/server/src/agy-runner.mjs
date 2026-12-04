// Chạy một lượt chat bằng Antigravity CLI (`agy`, model Gemini — người dùng chốt 2026-10-07: thêm Gemini 3.8
// Flash (High) vào web-ui cạnh Opus 5.5 / Sonnet 5.5 / GPT-6.1 Sol). agy chạy chế độ print, prompt vào stdin
// (NDJSON `--input-format stream-json`, tránh giới hạn độ dài dòng lệnh Windows), mỗi dòng stdout là một sự kiện
// JSON (`init`, `step_update`, `result`), đổi sang đúng các sự kiện giao diện đã có. Luật an toàn đi qua hook của
// agy (`.agents/hooks.json` ở gốc dự án → agy-hook.cmd → agy-hook.mjs) gọi về server: chặn dữ liệu người khác và
// khoá flyer-check.exe toàn máy, y như hook của Claude / Codex.
//
// Hành vi của agy 1.3.0 đã thử thật (2026-10-07):
// - hook trong `<cwd>/.agents/hooks.json` chạy cả khi `--dangerously-skip-permissions`, thư mục chưa "trust";
// - hook PreToolUse lỗi / in JSON hỏng / quá giờ → lệnh KHÔNG chạy (khác Codex); in rỗng → lệnh chạy, nên hook
//   luôn in quyết định rõ ràng;
// - lệnh dài bị agy đưa ra nền sau `WaitMsBeforeAsync`, nhưng PostToolUse và bước DONE chỉ đến khi lệnh xong thật
//   → nhả khoá exe ở PostToolUse là đúng lúc;
// - `result.usage` khi resume (`--conversation`) là số cộng dồn cả hội thoại → sổ token cộng usage từng bước.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';
import { fileURLToPath } from 'node:url';
import { config, paths } from './paths.mjs';
import { hookToken } from './codex-runner.mjs';

let hookPort = null;
export const setAgyHookPort = (port) => (hookPort = port);

const HOOK_SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), 'agy-hook.mjs');
const HOOK_NAME = 'marker-web-ui';

export const isAgyModel = (model) => config.models?.find((m) => m.id === model)?.provider === 'agy';

export function agyPath() {
  const p = config.agyPath;
  return p && fs.existsSync(p) ? p : null;
}

// Tool của agy không cho dùng trong job: subagent / quy trình / lịch chạy nằm ngoài luồng sự kiện mà runner kiểm
// tra, trình duyệt / gửi tin / hộp thư không thuộc quy trình kiểm tra tờ rơi.
const DENIED_TOOL = /^(browser_.*|.*_browser_.*|click_browser_pixel|open_browser_url|list_browser_pages|read_browser_page|invoke_subagent|define_subagent|manage_subagents|run_workflow|schedule|send_message|manage_inbox|delete_knowledge|search_marketplace|list_plugin_accounts)$/;
export const deniedTool = (name) => DENIED_TOOL.test(String(name ?? ''));

// File hook: agy chạy lệnh hook qua `cmd /c`, thư mục làm việc là thư mục chứa hooks.json. Đối số (pre / post /
// invocation) cho hook biết sự kiện, vì JSON agy gửi vào không ghi tên sự kiện.
function hookCmd() {
  const file = HOOK_SCRIPT.replace(/\.mjs$/, '.cmd');
  const body = `@"${process.execPath}" "${HOOK_SCRIPT}" %*\r\n`;
  if (!fs.existsSync(file) || fs.readFileSync(file, 'utf8') !== body) fs.writeFileSync(file, body);
  return /\s/.test(file) ? `"${file}"` : file;
}

export function hooksConfig() {
  const cmd = hookCmd();
  return {
    [HOOK_NAME]: {
      PreInvocation: [{ type: 'command', command: `${cmd} invocation`, timeout: 60 }],
      // Chờ khoá exe có thể lâu (người trước đang chạy flyer-check.exe): cho tối đa 1 giờ như hook của Claude.
      PreToolUse: [{ matcher: '*', hooks: [{ type: 'command', command: `${cmd} pre`, timeout: 3600 }] }],
      PostToolUse: [{ matcher: '*', hooks: [{ type: 'command', command: `${cmd} post`, timeout: 60 }] }],
    },
  };
}

// `<gốc dự án>/.agents/hooks.json`: agy chỉ đọc hook từ file. Ghi lại khi nội dung khác (đổi đường dẫn node...).
// Ngoài job của Marker (không có biến môi trường MARKER_AGY_*) hook không ý kiến gì, nên người mở agy / Antigravity
// thủ công trong thư mục dự án không bị ảnh hưởng.
export function ensureHooksFile(root = paths.projectRoot) {
  const file = path.join(root, '.agents', 'hooks.json');
  let current = null;
  try {
    current = fs.readFileSync(file, 'utf8');
  } catch {}
  let other = {};
  try {
    other = current ? JSON.parse(current) : {};
  } catch {
    throw new Error(`${file} không phải JSON hợp lệ — sửa tay trước khi chạy Gemini.`);
  }
  // Giữ hook khác (nếu ai đó thêm), chỉ thay mục của Marker.
  const text = `${JSON.stringify({ ...other, ...hooksConfig() }, null, 2)}\n`;
  if (current === text) return file;
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
  return file;
}

function agyArgs({ model, conversationId }) {
  return [
    '--input-format', 'stream-json',
    '--output-format', 'stream-json',
    '--model', model,
    // Như Claude ở chế độ "tự động cho phép": không hỏi quyền; hook là lớp kiểm soát.
    '--dangerously-skip-permissions',
    ...(conversationId ? ['--conversation', conversationId] : []),
    // Prompt đi vào stdin; `--print=` (dính dấu =) để agy không lấy cờ kế tiếp làm prompt.
    '--print=',
  ];
}

function killTree(child) {
  if (!child?.pid || child.exitCode !== null) return;
  try {
    if (process.platform === 'win32') execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
    else child.kill('SIGKILL');
  } catch {}
}

// Id tool cho giao diện / khoá exe: duy nhất theo hội thoại agy + số bước (hook và luồng sự kiện cùng có hai số này).
export const stepId = (conversationId, stepIdx) => `agy:${conversationId}:${stepIdx}`;

// Tool của agy → tên / input kiểu Claude để giao diện hiện như các model khác.
export function toolView(name, params = {}) {
  const p = params ?? {};
  switch (name) {
    case 'run_command':
      return { name: 'Bash', input: { command: p.CommandLine ?? '', ...(p.Cwd ? { cwd: p.Cwd } : {}) } };
    case 'view_file':
      return { name: 'Read', input: { file_path: p.AbsolutePath ?? '' } };
    case 'write_to_file':
      return { name: 'Write', input: { file_path: p.TargetFile ?? '', files: p.TargetFile ? [p.TargetFile] : [] } };
    case 'replace_file_content':
    case 'multi_replace_file_content':
    case 'sed_file':
      return { name: 'Edit', input: { file_path: p.TargetFile ?? p.AbsolutePath ?? '', files: [p.TargetFile ?? p.AbsolutePath].filter(Boolean) } };
    case 'list_dir':
      return { name: 'LS', input: { path: p.DirectoryPath ?? '' } };
    case 'grep_search':
      return { name: 'Grep', input: { pattern: p.Query ?? '', path: p.SearchPath ?? '' } };
    case 'find_by_name':
      return { name: 'Glob', input: { pattern: p.Pattern ?? '', path: p.SearchDirectory ?? '' } };
    default:
      return { name, input: p };
  }
}

const sumUsage = (a, u) => ({
  input_tokens: (a.input_tokens ?? 0) + (u?.input_tokens ?? 0),
  output_tokens: (a.output_tokens ?? 0) + (u?.output_tokens ?? 0),
  cache_read_tokens: (a.cache_read_tokens ?? 0) + (u?.cache_read_tokens ?? 0),
});

/**
 * Chạy một lượt. `on` nhận: text_block(), text(delta), tool(id, name, input), toolResult(id, text, isError),
 * toolDone(id), thread(conversationId), alive() → đã có hook nào gọi về chưa, approved(id) → bước đã qua
 * PreToolUse của server chưa. Trả về { conversationId, usage, error }.
 */
export function runAgyTurn({ prompt, model, conversationId, convId, signal, on }) {
  const exe = agyPath();
  if (!exe) return Promise.resolve({ error: 'Chưa cấu hình Antigravity CLI (config.json → agyPath).' });
  const root = paths.projectRoot;
  try {
    ensureHooksFile(root);
  } catch (err) {
    return Promise.resolve({ error: err.message });
  }
  const child = spawn(exe, agyArgs({ model, conversationId }), {
    cwd: root,
    windowsHide: true,
    env: {
      ...process.env,
      MARKER_AGY_HOOK_URL: `http://127.0.0.1:${hookPort}/internal/agy-hook`,
      MARKER_AGY_HOOK_TOKEN: hookToken,
      MARKER_AGY_HOOK_CONV: convId,
    },
  });
  const onAbort = () => killTree(child);
  signal.addEventListener('abort', onAbort, { once: true });
  child.stdin.end(`${JSON.stringify({ event: 'user', message: { role: 'user', content: prompt } })}\n`);

  let stderr = '';
  child.stderr.on('data', (d) => {
    stderr = (stderr + d).slice(-4000);
    process.stderr.write(`[agy] ${d}`);
  });
  const state = { conversationId: conversationId ?? null, usage: null, error: null };
  const stop = (why) => {
    if (!state.error) state.error = why;
    killTree(child);
  };
  const started = new Set();
  let textStep = null;
  const handle = (ev) => {
    if (ev.event === 'init' && ev.conversation_id) {
      state.conversationId = ev.conversation_id;
      on.thread(ev.conversation_id);
      return;
    }
    if (ev.event === 'result') {
      const r = ev.result ?? {};
      if (r.conversation_id) state.conversationId = r.conversation_id;
      if (r.status && r.status !== 'SUCCESS' && !state.error) state.error = r.error || `Gemini báo lỗi (${r.status})`;
      return;
    }
    const s = ev.step_update;
    if (ev.event !== 'step_update' || !s) return;
    if (s.conversation_id && !state.conversationId) {
      state.conversationId = s.conversation_id;
      on.thread(s.conversation_id);
    }
    if (s.step_type === 'agent_response') {
      if (s.text_delta) {
        if (textStep !== s.step_index) {
          textStep = s.step_index;
          on.text_block();
        }
        on.text(s.text_delta);
      }
      if (s.state === 'DONE' && s.usage) state.usage = sumUsage(state.usage ?? {}, s.usage);
      return;
    }
    if (s.step_type !== 'tool') return;
    const id = stepId(s.conversation_id ?? state.conversationId, s.step_index);
    const info = s.tool_info ?? {};
    // Lưới an toàn: hook không nạp (vd hooks.json hỏng / bị xoá) thì agy chạy tool mà không qua luật chặn dữ liệu /
    // khoá exe. Tool đầu tiên mà chưa có hook nào gọi về → dừng ngay; tool chạy xong mà chưa qua PreToolUse → dừng.
    if (!started.has(id)) {
      started.add(id);
      if (!on.alive()) return stop('Hook an toàn của Gemini (agy) không chạy — đã dừng job để không chạy tool ngoài luật chặn dữ liệu / khoá exe.');
      const view = toolView(s.tool_name ?? info.name, info.parameters);
      on.tool(id, view.name, view.input);
    }
    if (s.state === 'DONE' || s.state === 'ERROR') {
      if (s.state === 'DONE' && !on.approved(id)) return stop('Gemini (agy) chạy một tool chưa qua hook an toàn — đã dừng job.');
      const out = s.state === 'ERROR' ? info.error?.message ?? 'Lỗi tool' : typeof info.output === 'string' ? info.output : JSON.stringify(info.output ?? '');
      on.toolResult(id, out, s.state === 'ERROR');
      on.toolDone(id);
    }
  };

  // stdout còn có dòng chữ thường (vd "root agent idle; waiting…"): bỏ qua dòng không phải JSON.
  const lines = readline.createInterface({ input: child.stdout });
  lines.on('line', (line) => {
    if (!line.startsWith('{')) return;
    try {
      handle(JSON.parse(line));
    } catch {}
  });
  return new Promise((resolve) => {
    child.on('error', (err) => resolve({ ...state, error: `Không chạy được Antigravity CLI: ${err.message}` }));
    child.on('close', (code) => {
      signal.removeEventListener('abort', onAbort);
      if (!state.error && code !== 0 && !signal.aborted) state.error = `agy thoát mã ${code}${stderr.trim() ? `: ${stderr.trim().split('\n').pop()}` : ''}`;
      resolve(state);
    });
  });
}

// usage cộng từ các bước của lượt này -> dạng sổ token. input_tokens của agy KHÔNG gồm phần đọc cache (job 1031
// thật 2026-10-07: tổng cache_read 10,4 triệu > tổng input — trừ đi thì input thành 0). output_tokens đã gồm
// thinking_tokens.
export function agyUsage(model, usage) {
  if (!usage) return {};
  return {
    [model]: {
      inputTokens: usage.input_tokens ?? 0,
      outputTokens: usage.output_tokens ?? 0,
      cacheReadTokens: usage.cache_read_tokens ?? 0,
      cacheWriteTokens: 0,
      costUsd: 0,
    },
  };
}
