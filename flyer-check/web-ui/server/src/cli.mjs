// Chạy giao diện trong trình duyệt (start-web-ui.cmd), không cần cài ứng dụng.
// Thư mục flyer-check mặc định là thư mục cha của web-ui; dữ liệu giao diện nằm ở web-ui/data.
import { spawn } from 'node:child_process';
import path from 'node:path';
import { authStatus, checkProjectRoot, config, configure, flyerResultsDir, paths, webRoot } from './paths.mjs';

const projectRoot = process.env.FLYER_CHECK_PROJECT || path.resolve(webRoot, '..');
const problem = checkProjectRoot(projectRoot);
if (problem) {
  console.error(`Thư mục flyer-check không hợp lệ (${problem}): ${projectRoot}`);
  process.exit(1);
}
// Dữ liệu giao diện nên nằm NGOÀI thư mục flyer-check (config.dataDir): Claude chạy với cwd là thư mục đó,
// Grep/Glob không ghi đường dẫn sẽ quét được hội thoại của mọi người nếu dữ liệu nằm bên trong.
configure({ projectRoot, dataDir: process.env.FLYER_CHECK_UI_DATA || config.dataDir || path.join(webRoot, 'data') });
const { startServer } = await import('./server.mjs');

const port = Number(process.env.PORT || config.port || 3939);
const url = `http://localhost:${port}`;
const shouldOpen = process.argv.includes('--open');
function openBrowser() {
  if (process.platform === 'win32') spawn('cmd.exe', ['/c', 'start', '""', url], { detached: true, stdio: 'ignore', windowsHide: true }).unref();
  else spawn('xdg-open', [url], { detached: true, stdio: 'ignore' }).unref();
}

try {
  // Chế độ trình duyệt dùng tài khoản riêng từng người (tắt bằng "auth": false trong config.json).
  await startServer({ port, auth: config.auth !== false });
} catch (err) {
  if (err.code !== 'EADDRINUSE') throw err;
  // Đã có một server đang chạy (mở lần 2): chỉ mở trình duyệt.
  console.log(`Server đã chạy sẵn ở cổng ${port}.`);
  if (shouldOpen) openBrowser();
  setTimeout(() => process.exit(0), 500);
  await new Promise(() => {});
}
if (shouldOpen) openBrowser();
const auth = authStatus();
console.log(`Flyer Check Web UI: ${url}`);
console.log(`Thư mục dự án: ${paths.projectRoot}`);
console.log(`Kết quả flyer-check: ${flyerResultsDir}`);
console.log(auth.ok ? `Đăng nhập Claude: OK (${auth.via})` : 'CHƯA đăng nhập Claude: mở terminal chạy "claude" rồi /login');
