// Quản lý tài khoản ngay trên máy chủ (tạo admin đầu tiên, cứu khi quên mật khẩu admin):
//   env\node\node.exe web-ui\server\src\users-cli.mjs add-admin <tên> [tên hiển thị]
//   env\node\node.exe web-ui\server\src\users-cli.mjs reset <tên>
//   env\node\node.exe web-ui\server\src\users-cli.mjs list
// Dùng cùng thư mục dữ liệu với cli.mjs (FLYER_CHECK_UI_DATA, config.dataDir, hoặc web-ui/data).
import path from 'node:path';
import { config, configure, webRoot } from './paths.mjs';

configure({
  projectRoot: process.env.FLYER_CHECK_PROJECT || path.resolve(webRoot, '..'),
  dataDir: process.env.FLYER_CHECK_UI_DATA || config.dataDir || path.join(webRoot, 'data'),
});
const { createUser, findUser, listUsers, resetPassword } = await import('./auth.mjs');
const { paths } = await import('./paths.mjs');

const [cmd, name, ...rest] = process.argv.slice(2);
try {
  if (cmd === 'add-admin' && name) {
    const { user, password } = createUser({ username: name, displayName: rest.join(' ') || name, role: 'admin' });
    console.log(`Đã tạo admin "${user.username}". Mật khẩu tạm (đổi ở lần đăng nhập đầu): ${password}`);
  } else if (cmd === 'reset' && name) {
    const u = findUser(name);
    if (!u) throw new Error(`Không có tài khoản "${name}"`);
    console.log(`Mật khẩu tạm mới của "${u.username}" (đổi ở lần đăng nhập đầu): ${resetPassword(u.id)}`);
  } else if (cmd === 'list') {
    for (const u of listUsers()) console.log(`${u.role.padEnd(5)}  ${u.username.padEnd(20)}  ${u.displayName}  (tạo ${u.createdAt.slice(0, 10)})`);
  } else {
    console.log('Dùng: users-cli.mjs add-admin <tên> [tên hiển thị] | reset <tên> | list');
    process.exitCode = 1;
  }
  console.log(`Thư mục dữ liệu: ${paths.dataDir}`);
} catch (err) {
  console.error(`Lỗi: ${err.message}`);
  process.exitCode = 1;
}
