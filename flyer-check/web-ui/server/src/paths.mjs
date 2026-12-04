import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

// Thư mục chứa mã giao diện (server/, shared/, client/dist, config.json).
export const webRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
export const clientDist = path.join(webRoot, 'client', 'dist');
export const config = JSON.parse(fs.readFileSync(path.join(webRoot, 'config.json'), 'utf8'));

// Được gán một lần lúc khởi động bằng configure(): thư mục hệ thống flyer-check (cwd của Claude)
// và thư mục dữ liệu giao diện (lịch sử hội thoại, file tải lên).
export const paths = { projectRoot: '', dataDir: '', conversationsDir: '', uploadsDir: '', projectsDir: '' };

// Tên riêng để quy tắc quyền nhận ra lệnh đụng tới file người dùng đã tải lên.
export const UPLOADS_DIR_NAME = 'flyer-check-ui-uploads';

export function configure({ projectRoot, dataDir }) {
  paths.projectRoot = path.resolve(projectRoot);
  paths.dataDir = path.resolve(dataDir);
  paths.conversationsDir = path.join(paths.dataDir, 'conversations');
  paths.uploadsDir = path.join(paths.dataDir, UPLOADS_DIR_NAME);
  paths.projectsDir = path.join(paths.dataDir, 'projects');
  fs.mkdirSync(paths.conversationsDir, { recursive: true });
  fs.mkdirSync(paths.projectsDir, { recursive: true });
  fs.mkdirSync(paths.uploadsDir, { recursive: true });
}

// Thư mục flyer-check hợp lệ: có CLAUDE.md và chương trình (bản repo hoặc bản client).
export function checkProjectRoot(dir) {
  if (!dir || !fs.existsSync(dir)) return 'Thư mục không tồn tại';
  if (!fs.existsSync(path.join(dir, 'CLAUDE.md'))) return 'Không thấy CLAUDE.md trong thư mục';
  const exe = [path.join(dir, 'rust', 'flyer-check', 'target', 'release', 'flyer-check.exe'), path.join(dir, 'flyer-check.cmd')];
  if (!exe.some((p) => fs.existsSync(p))) return 'Không thấy flyer-check.exe hoặc flyer-check.cmd';
  return null;
}

// Desktop thật của Windows (OneDrive có thể chuyển chỗ), giống cách flyer-check.exe tìm.
function realDesktop() {
  if (process.platform === 'win32') {
    try {
      const out = execFileSync('powershell.exe', ['-NoProfile', '-Command', "[Environment]::GetFolderPath('Desktop')"], { encoding: 'utf8', windowsHide: true }).trim();
      if (out && fs.existsSync(out)) return out;
    } catch {}
  }
  return path.join(os.homedir(), 'Desktop');
}

export const desktopDir = realDesktop();
// Thư mục flyer-check.exe ghi kết quả khi không có --output-dir (datapaths.rs: DESKTOP_RESULTS_DIR).
export const flyerResultsDir = path.join(desktopDir, 'チラシ点検結果');

// Hệ riêng dùng chung web (修正リストチェック, D:\shusei-check): thư mục prompt và thư mục kết quả của nó, khai báo
// trong config.json (`promptDirs`, `resultDirs`). Prompt trong `promptDirs` hiện cùng danh sách prompt; file trong cả
// hai được phục vụ và (kết quả) được ghi như thư mục dự án / チラシ点検結果.
export const extraPromptDirs = (config.promptDirs ?? []).map((d) => path.resolve(d));
export const extraResultDirs = (config.resultDirs ?? []).map((d) => path.resolve(d));

// Binary Claude Code: CLAUDE_PATH nếu đặt, không thì claude.exe đóng gói theo SDK (cùng phiên bản).
// Chỉ đường dẫn tường minh để chạy được cả khi đóng gói trong ứng dụng cài đặt.
// Cả hai dùng chung đăng nhập trong ~/.claude.
function bundledClaude() {
  try {
    const require = createRequire(import.meta.url);
    const pkg = require.resolve(`@anthropic-ai/claude-agent-sdk-${process.platform}-${process.arch}/package.json`);
    const exe = path.join(path.dirname(pkg), process.platform === 'win32' ? 'claude.exe' : 'claude');
    return fs.existsSync(exe) ? exe : undefined;
  } catch {
    return undefined;
  }
}
export const claudePath = process.env.CLAUDE_PATH || bundledClaude();

export function authStatus() {
  if (process.env.ANTHROPIC_API_KEY) return { ok: true, via: 'ANTHROPIC_API_KEY' };
  const cred = path.join(process.env.CLAUDE_CONFIG_DIR || path.join(os.homedir(), '.claude'), '.credentials.json');
  if (fs.existsSync(cred)) return { ok: true, via: 'claude login' };
  return { ok: false, via: null };
}

// Chỉ phục vụ file nằm trong các thư mục này. `roots` (chế độ nhiều người dùng, access.userRoots):
// thư mục / file được phép của người gọi; null = danh sách mặc định như ứng dụng desktop.
export function isServablePath(p, roots = null) {
  const abs = path.resolve(p).toLowerCase();
  return (roots ?? [paths.projectRoot, paths.uploadsDir, paths.projectsDir, flyerResultsDir, ...extraPromptDirs, ...extraResultDirs]).some((root) => {
    const r = path.resolve(root).toLowerCase();
    return abs === r || abs.startsWith(r + path.sep);
  });
}
