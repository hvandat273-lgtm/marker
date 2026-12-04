// Ứng dụng desktop: chạy server giao diện ngay trong tiến trình Electron và hiển thị trong cửa sổ riêng.
// Hệ thống flyer-check vẫn nằm nguyên chỗ cũ; ứng dụng chỉ nhớ đường dẫn tới thư mục đó.
import { app, BrowserWindow, dialog, ipcMain, Menu, nativeTheme, shell } from 'electron';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkProjectRoot, configure, flyerResultsDir, isServablePath, paths } from '../server/src/paths.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const icon = path.join(here, 'build', 'icon.png');
const APP_NAME = 'Marker';

// Dữ liệu ở %APPDATA%\Marker. Bản cũ tên "Flyer Check": chép dữ liệu cũ sang một lần (giữ nguyên bản cũ).
app.setName(APP_NAME);
app.setPath('userData', path.join(app.getPath('appData'), APP_NAME));
const legacyDir = path.join(app.getPath('appData'), 'Flyer Check');
const userDir = app.getPath('userData');
if (!fs.existsSync(path.join(userDir, 'settings.json')) && fs.existsSync(legacyDir)) {
  try {
    fs.mkdirSync(userDir, { recursive: true });
    for (const name of ['settings.json', 'data']) {
      const src = path.join(legacyDir, name);
      if (fs.existsSync(src)) fs.cpSync(src, path.join(userDir, name), { recursive: true, errorOnExist: false, force: false });
    }
  } catch (err) {
    console.error('Không chép được dữ liệu từ Flyer Check:', err);
  }
}

if (!app.requestSingleInstanceLock()) {
  app.quit();
  process.exit(0);
}

const settingsFile = () => path.join(app.getPath('userData'), 'settings.json');
function loadSettings() {
  try {
    return JSON.parse(fs.readFileSync(settingsFile(), 'utf8'));
  } catch {
    return {};
  }
}
function saveSettings(settings) {
  fs.mkdirSync(app.getPath('userData'), { recursive: true });
  fs.writeFileSync(settingsFile(), JSON.stringify(settings, null, 2));
}

async function pickProject(parent, defaultPath) {
  for (;;) {
    const r = await dialog.showOpenDialog(parent, {
      title: 'Chọn thư mục hệ thống flyer-check',
      buttonLabel: 'Chọn thư mục này',
      properties: ['openDirectory'],
      defaultPath,
    });
    if (r.canceled || !r.filePaths[0]) return null;
    const dir = r.filePaths[0];
    const problem = checkProjectRoot(dir);
    if (!problem) return dir;
    const { response } = await dialog.showMessageBox(parent, {
      type: 'warning',
      title: APP_NAME,
      message: 'Thư mục này không phải hệ thống flyer-check',
      detail: `${problem}.\n${dir}\n\nHãy chọn thư mục bạn vẫn mở bằng VSCode (có CLAUDE.md và rust\\flyer-check).`,
      buttons: ['Chọn lại', 'Huỷ'],
    });
    if (response === 1) return null;
  }
}

async function resolveProject() {
  const settings = loadSettings();
  const saved = process.env.FLYER_CHECK_PROJECT || settings.projectRoot;
  if (saved && !checkProjectRoot(saved)) return saved;
  await dialog.showMessageBox({
    type: 'info',
    title: APP_NAME,
    message: saved ? 'Không tìm thấy thư mục flyer-check đã chọn trước đây' : 'Chọn thư mục hệ thống flyer-check',
    detail: `${saved ? `${saved}\n\n` : ''}Đó là thư mục bạn vẫn mở bằng VSCode để kiểm tra tờ rơi (có CLAUDE.md, các file PROMPT-*.md và rust\\flyer-check). Ứng dụng chạy Claude trong thư mục đó, không sao chép hay thay đổi nó.`,
    buttons: ['Chọn thư mục…'],
  });
  const dir = await pickProject(null, saved);
  if (dir) saveSettings({ ...settings, projectRoot: dir });
  return dir;
}

let win = null;
let runner = null;

async function changeProject() {
  const busy = runner?.activeCount() ?? 0;
  const dir = await pickProject(win, paths.projectRoot);
  if (!dir || path.resolve(dir) === paths.projectRoot) return;
  const { response } = await dialog.showMessageBox(win, {
    type: 'question',
    title: APP_NAME,
    message: 'Khởi động lại ứng dụng với thư mục mới?',
    detail: `${dir}${busy ? `\n\nĐang có ${busy} job chạy, job sẽ bị dừng.` : ''}`,
    buttons: ['Khởi động lại', 'Huỷ'],
  });
  if (response !== 0) return;
  saveSettings({ ...loadSettings(), projectRoot: dir });
  app.relaunch();
  app.exit(0);
}

function buildMenu() {
  Menu.setApplicationMenu(Menu.buildFromTemplate([
    {
      label: 'Tệp',
      submenu: [
        { label: 'Đổi thư mục flyer-check…', click: changeProject },
        { label: 'Mở thư mục flyer-check', click: () => shell.openPath(paths.projectRoot) },
        { label: 'Mở thư mục kết quả (チラシ点検結果)', click: () => shell.openPath(fs.existsSync(flyerResultsDir) ? flyerResultsDir : path.dirname(flyerResultsDir)) },
        { label: 'Mở thư mục dữ liệu giao diện', click: () => shell.openPath(paths.dataDir) },
        { type: 'separator' },
        { role: 'quit', label: 'Thoát' },
      ],
    },
    {
      label: 'Xem',
      submenu: [
        { role: 'reload', label: 'Tải lại' },
        { role: 'toggleDevTools', label: 'Công cụ nhà phát triển' },
        { type: 'separator' },
        { role: 'resetZoom', label: 'Cỡ chữ mặc định' },
        { role: 'zoomIn', label: 'Phóng to' },
        { role: 'zoomOut', label: 'Thu nhỏ' },
        { type: 'separator' },
        { role: 'togglefullscreen', label: 'Toàn màn hình' },
      ],
    },
  ]));
}

function createWindow(port) {
  const origin = `http://127.0.0.1:${port}`;
  win = new BrowserWindow({
    width: 1280,
    height: 860,
    minWidth: 720,
    minHeight: 520,
    title: APP_NAME,
    icon,
    autoHideMenuBar: true,
    backgroundColor: nativeTheme.shouldUseDarkColors ? '#262624' : '#faf9f5',
    webPreferences: {
      preload: path.join(here, 'preload.cjs'),
      contextIsolation: true,
      sandbox: true,
    },
  });

  // Link mở tab mới (PDF, ảnh, file kết quả) → mở bằng ứng dụng mặc định của Windows.
  win.webContents.setWindowOpenHandler(({ url }) => {
    try {
      const u = new URL(url);
      if (u.origin === origin && u.pathname === '/api/files') {
        const p = u.searchParams.get('path');
        if (p && isServablePath(p)) shell.openPath(p);
      } else if (u.protocol === 'https:' || u.protocol === 'http:') {
        shell.openExternal(url);
      }
    } catch {}
    return { action: 'deny' };
  });
  win.webContents.on('will-navigate', (e, url) => {
    if (!url.startsWith(origin)) {
      e.preventDefault();
      if (/^https?:/.test(url)) shell.openExternal(url);
    }
  });

  win.on('close', (e) => {
    const busy = runner?.activeCount() ?? 0;
    if (!busy) return;
    const response = dialog.showMessageBoxSync(win, {
      type: 'warning',
      title: APP_NAME,
      message: 'Claude đang chạy kiểm tra',
      detail: `Có ${busy} job đang chạy hoặc chờ lượt. Đóng ứng dụng sẽ dừng các job này.`,
      buttons: ['Vẫn đóng', 'Huỷ'],
      defaultId: 1,
      cancelId: 1,
    });
    if (response === 1) e.preventDefault();
  });

  win.loadURL(`${origin}/`);
}

app.on('second-instance', () => {
  if (!win) return;
  if (win.isMinimized()) win.restore();
  win.focus();
});
app.on('window-all-closed', () => app.quit());

ipcMain.handle('change-project', () => changeProject());
ipcMain.handle('open-path', (_e, p) => (typeof p === 'string' && isServablePath(p) ? shell.openPath(p) : 'not allowed'));

app.whenReady().then(async () => {
  const projectRoot = await resolveProject();
  if (!projectRoot) return app.quit();
  configure({ projectRoot, dataDir: path.join(app.getPath('userData'), 'data') });
  buildMenu();
  const { startServer } = await import('../server/src/server.mjs');
  runner = await import('../server/src/runner.mjs');
  try {
    const { port } = await startServer({ port: Number(process.env.PORT) || 0 });
    createWindow(port);
  } catch (err) {
    dialog.showErrorBox(APP_NAME, `Không khởi động được server giao diện:\n${err?.message || err}`);
    app.quit();
  }
});
