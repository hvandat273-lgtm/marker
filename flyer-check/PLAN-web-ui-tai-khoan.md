# Kế hoạch: tài khoản riêng, lịch sử chat riêng và trang admin cho Web UI Marker

Trạng thái: **đã triển khai 2026-10-04** (web-ui 0.5.0). Kết quả kiểm tra và cách hoàn tác:
`backup\20261003f_web-ui-tai-khoan\README-HOAN-TAC.txt`. Chưa làm: hiện vị trí trong hàng đợi (mục 3), chạy lại
kiểm tra tờ rơi đầy đủ (mục 7 "thử thật" bước 1; quy trình kiểm tra không đổi).
Ngày: 2026-10-03. Phạm vi: chỉ `web-ui/` và script mở link zrok. Không đụng `flyer-check.exe`,
prompt nghiệp vụ hay kho `.flyer-check/store`.

## 0. Tóm tắt

- **Tài khoản:** mỗi người một tài khoản (tên đăng nhập + mật khẩu). Có trang đăng nhập riêng trong
  giao diện Marker, thay cho hộp đăng nhập chung của zrok.
- **Riêng từng người:** hội thoại, file tải lên và project (kể cả project tự tạo theo kỳ) thuộc về người
  tạo ra chúng. Người khác không thấy trong danh sách, không mở được bằng link, không tải được file.
- **Trang admin (`#/admin`), chỉ ba việc người dùng yêu cầu:**
  - **cấp tài khoản**: tạo mới, và cấp lại mật khẩu tạm khi người dùng quên;
  - **xoá người dùng**;
  - **đo token tiêu tốn** của từng người (mục 3a).

  Admin không xem nội dung chat của người khác.
- **Ứng dụng cài đặt Marker (Electron) không đổi:** chỉ chế độ trình duyệt (`start-web-ui.cmd` / Task
  Scheduler) bật đăng nhập.
- **Không làm:** phân biệt người dùng ở xa với chính máy chủ để tắt "tự động cho phép" (theo yêu cầu
  2026-10-03). Hệ quả của việc này ghi ở mục 8.
- **Hộp đăng nhập của zrok** (`--basic-auth`) giữ nguyên tới khi tài khoản riêng đã thử xong. Bỏ ở bước
  cuối (GĐ5).

## 1. Hiện trạng (đã đọc code)

| Chỗ | Hiện tại | Vấn đề khi có nhiều người |
|---|---|---|
| `server.mjs` `handle()` | Chỉ kiểm tra Host = localhost, không có đăng nhập | Ai qua được zrok là dùng được hết |
| `store.mjs` `listConversations()` | Trả mọi file `data/conversations/*.json` | Ai cũng thấy lịch sử của mọi người |
| `projects.mjs` / `autoproject.mjs` | Project dùng chung. `issueProject(kỳ)` tự tạo project "<kỳ>号" | Hai người kiểm cùng kỳ sẽ bị gộp chung project |
| `paths.mjs` `isServablePath()` | Cho đọc mọi file trong `projectRoot`, uploads, projects, `チラシ点検結果` | `web-ui/data` nằm **trong** `projectRoot`, nên đọc được JSON hội thoại của người khác qua `/api/files` |
| `GET /api/result-folders` | Liệt kê mọi thư mục kết quả trên Desktop | Thấy kết quả kiểm tra của người khác |
| Các route `/api/conversations/:id/*` | Không kiểm tra ai là chủ | Biết id là đọc, gửi tin, dừng job, trả lời quyền của người khác |
| `runner.mjs` | Hàng đợi 1 job dùng chung. `Read`/`Glob`/`Grep` luôn được tự cho phép, mọi đường dẫn. `autoApprove` → `bypassPermissions` | Người dùng có thể nhờ Claude đọc file hội thoại của người khác trên đĩa |
| `cli.mjs` / `desktop/main.mjs` | Cùng gọi `startServer()` | Cần cờ để chỉ bật đăng nhập ở chế độ trình duyệt |
| Client (`App.jsx`, hash route `#/c/…`, `#/p/…`, `#/projects`) | Không có trang đăng nhập, không có tài khoản | Cần thêm màn hình đăng nhập, menu tài khoản, `#/admin` |

Dữ liệu hiện có trong `web-ui/data` (975 MB): 4 hội thoại, 2 project (1031号 có 2 job), file tải lên.

## 2. Thiết kế đăng nhập

**Bật/tắt.** `startServer({ port, auth })`:
- `cli.mjs` truyền `auth: config.auth !== false` (mặc định bật). Có thể tắt bằng `"auth": false` trong
  `config.json`.
- `desktop/main.mjs` không truyền, nên tắt. Khi tắt, server coi mọi request là một người dùng ngầm và
  thấy toàn bộ dữ liệu như hiện nay.

**Lưu tài khoản:** `data/users.json`, ghi kiểu tmp + rename như `store.mjs`. Mỗi tài khoản gồm:
- `id`, `username` (a–z, 0–9, `.`, `_`, `-`; 3–32 ký tự; không phân biệt hoa thường), `displayName`;
- `role`: `admin` | `user`;
- `passwordHash`: `scrypt` của `node:crypto`, salt 16 byte, so sánh bằng `timingSafeEqual`;
- `mustChangePassword`, `createdAt`, `lastLoginAt`, `lastSeenAt`;
- `failedLogins`, `lockedUntil`.

**Phiên đăng nhập:**
- Token ngẫu nhiên 32 byte, đặt vào cookie `fc_session` với các cờ `HttpOnly; Secure; SameSite=Lax; Path=/`.
- Server chỉ lưu **SHA-256 của token**, trong `data/sessions.json`. Khởi động lại máy không làm mọi
  người bị đăng xuất.
- Hạn 14 ngày, tự gia hạn khi còn dùng. Đổi mật khẩu, admin cấp lại mật khẩu hoặc xoá người dùng thì
  xoá phiên của người đó.
- Cờ `Secure` không chặn `http://localhost`, vì trình duyệt coi localhost là an toàn. Qua zrok thì
  trình duyệt thấy https.

**Chống dò mật khẩu:**
- Sai 5 lần liên tiếp thì khoá tài khoản 15 phút.
- Thêm giới hạn theo IP, lấy IP từ `X-Forwarded-For` do Caddy thêm vào: 20 lần sai trong 15 phút.
- Thông báo lỗi chung "Sai tên đăng nhập hoặc mật khẩu", không nói tài khoản có tồn tại hay không.

**Mật khẩu:**
- Tối thiểu 8 ký tự.
- Admin tạo tài khoản hoặc đặt lại mật khẩu thì server sinh mật khẩu tạm 12 ký tự, chỉ hiện **một lần**,
  kèm `mustChangePassword = true`. Lần đăng nhập đầu, người dùng buộc phải đổi.

**Chống CSRF:** giữ quy tắc hiện có. Mọi API ghi đều yêu cầu `application/json`, hoặc là `PUT` với body
thô; trang web khác không gửi được nếu không qua preflight CORS. Cộng thêm `SameSite=Lax`.

**Chặn ở `handle()`,** sau bước kiểm tra Host:
- Không cần đăng nhập: file tĩnh của client (trang đăng nhập nằm trong SPA), `POST /api/auth/login`,
  `GET /api/auth/me` (trả 401 nếu chưa đăng nhập).
- Mọi `/api/*` khác: không có phiên hợp lệ → 401.
- `mustChangePassword` → chỉ được gọi `/api/auth/*`.
- `/api/admin/*` → cần `role = admin`, nếu không thì 403.
- Kiểm tra Host chống DNS rebinding giữ nguyên.

**Tạo admin đầu tiên và cứu khi mất mật khẩu admin:** script `web-ui/server/src/users-cli.mjs`:

```
env\node\node.exe web-ui\server\src\users-cli.mjs add-admin <username>   # in mật khẩu tạm
env\node\node.exe web-ui\server\src\users-cli.mjs reset <username>
env\node\node.exe web-ui\server\src\users-cli.mjs list
```

Không làm trang "thiết lập lần đầu" qua web: nếu có, người ở xa có thể vào trước và chiếm quyền admin.

**API mới:**

| Method | Đường dẫn | Việc |
|---|---|---|
| POST | `/api/auth/login` | `{username, password}` → đặt cookie, trả thông tin tài khoản |
| POST | `/api/auth/logout` | Xoá phiên hiện tại |
| GET | `/api/auth/me` | Tài khoản đang đăng nhập (hoặc 401) |
| POST | `/api/auth/password` | `{current, next}`. Đổi mật khẩu, xoá các phiên khác |
| GET | `/api/admin/users` | Danh sách tài khoản: tên, tên hiển thị, quyền, ngày tạo, lần cuối hoạt động, số hội thoại |
| POST | `/api/admin/users` | `{username, displayName, role}`. Trả mật khẩu tạm (hiện một lần) |
| POST | `/api/admin/users/:id/reset-password` | Cấp lại mật khẩu tạm, xoá mọi phiên của người đó |
| DELETE | `/api/admin/users/:id` | Xoá tài khoản + hội thoại, file tải lên, project của người đó (mục 9, câu 4) |
| GET | `/api/admin/usage?from=&to=` | Token và chi phí ước tính theo từng người, từng model, theo khoảng thời gian (mục 3a) |
| GET | `/api/admin/usage/:userId?from=&to=` | Danh sách từng lượt của một người: thời điểm, model, token, chi phí, trạng thái. **Không có nội dung chat** |

**Quy tắc an toàn cho admin:** không được xoá **chính mình**, hoặc **admin cuối cùng**. Không có nút khoá,
đổi quyền hay đăng xuất mọi phiên, vì người dùng không yêu cầu. Khoá tự động 15 phút khi nhập sai mật
khẩu vẫn giữ, vì đó là lớp bảo vệ đăng nhập.

## 3. Tách dữ liệu theo người

**Chủ sở hữu:**
- Hội thoại và project có thêm trường `ownerId`.
- File tải lên nằm trong `uploads/<convId>`, nên thuộc chủ của hội thoại đó.
- Thư mục kết quả trên Desktop thuộc về người có hội thoại sinh ra nó: `messages[].outputs[].dir`.

**Danh sách:** `listConversations(ownerId)` và `listProjects(ownerId)` chỉ trả dữ liệu của người đang
đăng nhập. Admin cũng chỉ thấy dữ liệu của mình, trừ khi mục 9 câu 1 chốt khác.

**Mọi route có `:id`:** hội thoại hoặc project không thuộc người gọi thì trả **404** (không trả 403, để
không lộ id có tồn tại). Áp cho:
- xem, đổi tên, xoá, upload;
- `messages`, `events` (SSE), `stop`, `auto-approve`, `permissions`;
- jobs, reports của project.

**Project tự tạo theo kỳ:**
- `issueProject(issue, ownerId)` tìm hoặc tạo "<kỳ>号" **của riêng người đó**.
- `backfillProjects()` cũng theo chủ hội thoại.
- `PATCH conversation {projectId}` chỉ nhận project của chính người đó.

**Đọc file (`isServablePath(p, user)`):**
- **Bỏ** quyền đọc toàn bộ `projectRoot`. Chỉ còn cho đọc các file gốc của hệ thống: `PROMPT-*.md`,
  `CLAUDE.md`, `STORE-EDITIONS.md`.
- **Chặn hẳn** `web-ui/data`, trong đó có `users.json` và `sessions.json`.
- Được đọc: `uploads/<convId>` của hội thoại mình, `projects/<id>` của project mình, và thư mục kết
  quả có trong `outputs` của hội thoại mình.
- Áp cho `/api/files`, `/api/open-folder`, `attachments` khi gửi tin, và `POST /api/projects/:id/jobs`.

**`/api/result-folders`:** người dùng thường chỉ thấy thư mục kết quả từ hội thoại của mình. Admin thấy
tất cả, để thêm kết quả cũ vào project.

**Hàng đợi job:**
- Vẫn 1 job tại một thời điểm, chung cho mọi người, vì flyer-check.exe nặng và dùng chung kho
  `.flyer-check/store`.
- Giao diện hiện thêm "Đang chờ lượt (vị trí N)", không lộ tên người khác.

**Chặn ở tầng Claude.** Thêm hook `PreToolUse` vào `query()` trong `runner.mjs`. SDK 0.3.285 có
`permissionDecision: 'deny'`. Hook này:
- từ chối `Read` / `Glob` / `Grep` / `Edit` / `Write` / `Bash` / `PowerShell` khi đường dẫn hoặc lệnh trỏ
  vào `web-ui/data`, trừ `uploads/<convId hiện tại>` và `projects/<project của người này>`;
- luôn từ chối `users.json` / `sessions.json`.

Hook cũng chặn `~/.claude/projects/**`, nơi Claude Code lưu transcript của **mọi** hội thoại, và
`.credentials.json`.

**Chuyển thư mục dữ liệu ra ngoài `projectRoot`** (bổ sung khi viết code, 2026-10-03). Claude chạy với
`cwd = D:\flyer-check`, nên `Grep`/`Glob` không ghi đường dẫn vẫn quét cả `web-ui\data\conversations`.
Hook không thấy đường dẫn nào để chặn. Vì vậy:
- chế độ trình duyệt dùng `D:\flyer-check-data` (khoá `dataDir` mới trong `config.json`, đọc ở `cli.mjs`;
  biến môi trường `FLYER_CHECK_UI_DATA` vẫn được ưu tiên);
- chép dữ liệu cũ sang đó lúc nâng cấp, giữ nguyên `web-ui\data` cũ để hoàn tác;
- ứng dụng desktop không đổi (`%APPDATA%\Marker\data`).

Phải **kiểm chứng bằng test** rằng hook vẫn chặn khi `autoApprove` bật (`bypassPermissions`). Nếu không
chặn được, báo người dùng trước khi đi tiếp. Mức chặn này chỉ là "chặn đường thông thường", xem mục 8.

**Dữ liệu cũ:** lần chạy đầu sau khi nâng cấp, mọi hội thoại và project chưa có `ownerId` được gán cho
admin đầu tiên (hoặc theo mục 9 câu 3). Ghi một dòng log. Chỉ chạy khi `auth` bật.

## 3a. Đo token tiêu tốn

**Nguồn số liệu.** Message `result` của SDK 0.3.285 có:
- `modelUsage`: theo từng model, gồm `inputTokens`, `outputTokens`, `cacheReadInputTokens`,
  `cacheCreationInputTokens`, `costUSD`;
- `total_cost_usd`.

Tài liệu SDK ghi hai điều cần xử lý:
- **Số liệu cộng dồn:** khi `resume` một session, số trong `result` có thể cộng dồn cả các lượt trước.
  Runner luôn resume theo `conv.sessionId`, nên mỗi lượt sẽ tính bằng **hiệu số** so với lần chụp trước
  của hội thoại đó (lưu ở `conv.usageSnapshot`). Số mới nhỏ hơn số cũ (session mới) thì lấy nguyên số mới.
- **Chi phí chỉ là ước tính:** "An estimate, not a billing statement". Máy chủ dùng đăng nhập Claude theo
  gói, không trả theo API, nên chi phí chỉ để so sánh mức dùng giữa mọi người, không phải số tiền thật.

**Kiểm chứng trước khi tin** (GĐ2): chạy thật một hội thoại 2 lượt ngắn, cộng `message.usage` của từng
message `assistant` (khử trùng theo `message.id`, gồm cả subagent) và so với hiệu số `modelUsage`. Hai cách
lệch nhau thì báo người dùng trước khi chọn cách tính.

**Lượt bị dừng hoặc lỗi** không có `result`. Khi đó lấy tổng `message.usage` của các message `assistant`
đã nhận và đánh dấu `partial: true`.

**Sổ ghi:** `data/usage.jsonl`, mỗi lượt một dòng, chỉ ghi thêm:
`{ts, userId, username, convId, model, effort, inputTokens, outputTokens, cacheReadTokens,
cacheWriteTokens, costUsd, durationMs, status, partial}`. Không ghi nội dung chat.
- Xoá hội thoại hoặc xoá người dùng **không xoá sổ**, để admin vẫn thấy mức đã dùng. Người đã xoá hiện
  "(đã xoá)".
- 4 lượt cũ (tổng $21,44 ước tính) chỉ có chi phí, không có token. Chúng được nhập vào sổ cho admin đầu
  tiên với ghi chú "dữ liệu cũ, không có số token".

**Hiển thị ở trang admin, thẻ "Token":**
- Chọn khoảng thời gian: Hôm nay / 7 ngày / 30 ngày / Tháng này / Tất cả.
- Bảng theo người: số lượt, token vào, token ra, token cache (đọc/ghi), tổng token, chi phí ước tính
  USD, lần dùng cuối. Sắp xếp được theo cột. Dòng cuối là tổng cộng.
- Bấm vào một người: chia theo model, và danh sách từng lượt (thời điểm, model, effort, token, chi phí,
  trạng thái hoàn tất / dừng / lỗi). Không có tiêu đề hay nội dung hội thoại.

## 4. Giao diện (client React)

**Trang đăng nhập:**
- Gồm tên đăng nhập, mật khẩu, nút VI/JA (dùng `i18n.js` có sẵn).
- `App.jsx` gọi `/api/auth/me` trước. Nhận 401 thì hiện trang đăng nhập.
- `api.js` gặp 401 ở bất kỳ request nào thì quay về trang đăng nhập. `EventSource` mất phiên thì cũng vậy.

**Đổi mật khẩu bắt buộc:** khi `mustChangePassword`, giao diện chỉ hiện form đổi mật khẩu cho tới khi
đổi xong.

**Menu tài khoản** ở cuối thanh bên (`Sidebar.jsx`): tên hiển thị, "Đổi mật khẩu", "Đăng xuất", và
"Quản lý người dùng" (chỉ hiện với admin).

**Trang admin (`#/admin`, component mới `Admin.jsx`), hai thẻ:**
- **"Người dùng":**
  - Bảng: tên đăng nhập, tên hiển thị, quyền, ngày tạo, lần cuối hoạt động, số hội thoại.
  - Nút "Cấp tài khoản" mở form (tên đăng nhập, tên hiển thị, quyền user/admin). Tạo xong hiện mật khẩu
    tạm **một lần**, kèm nút chép.
  - Mỗi dòng có hai nút:
    - "Cấp lại mật khẩu": có hộp xác nhận, rồi hiện mật khẩu tạm một lần;
    - "Xoá": phải gõ lại tên đăng nhập để xác nhận.
- **"Token":** như mục 3a.

**Build:**
- `cd web-ui/client && npm install && npm run build`. `client/node_modules` hiện chưa có, cần mạng một
  lần. `npm` 11.12.1 của máy dùng được.
- Tăng `web-ui/package.json` từ `0.4.3` lên `0.5.0`.

## 5. File dự kiến sửa / thêm

| File | Việc |
|---|---|
| `web-ui/server/src/auth.mjs` (mới) | Tài khoản, scrypt, phiên, khoá khi sai mật khẩu, migrate `ownerId` |
| `web-ui/server/src/users-cli.mjs` (mới) | `add-admin` / `reset` / `list` |
| `web-ui/server/src/server.mjs` | Chặn ở `handle()`, route `/api/auth/*` và `/api/admin/*`, kiểm tra chủ ở mọi route có `:id`, lọc `result-folders` |
| `web-ui/server/src/store.mjs` | `ownerId`, `listConversations(ownerId)` |
| `web-ui/server/src/projects.mjs` | `ownerId`, `listProjects(ownerId)`, `issueProject(issue, ownerId)` |
| `web-ui/server/src/autoproject.mjs` | Truyền `ownerId` |
| `web-ui/server/src/paths.mjs` | `isServablePath(p, user)`, chặn `web-ui/data` |
| `web-ui/server/src/usage.mjs` (mới) | Ghi/đọc `data/usage.jsonl`, tính hiệu số `modelUsage`, tổng hợp theo người/model/khoảng thời gian |
| `web-ui/server/src/runner.mjs` | Hook `PreToolUse`, vị trí trong hàng đợi, ghi token mỗi lượt vào `usage.mjs` |
| `web-ui/server/src/cli.mjs` | Truyền `auth` vào `startServer()`, đọc `dataDir` từ `config.json` |
| `web-ui/config.json` | Thêm `"dataDir": "D:\\flyer-check-data"` |
| `web-ui/client/src/api.js`, `App.jsx`, `components/Sidebar.jsx`, `i18n.js` | Xử lý 401, kiểm tra đăng nhập, menu tài khoản, chuỗi VI/JA |
| `web-ui/client/src/components/Login.jsx`, `Admin.jsx` (mới) | Trang đăng nhập / đổi mật khẩu, trang admin |
| `web-ui/server/test/*.test.mjs` (mới) | Test bằng `node:test` (mục 7) |
| `web-ui/package.json` | Version 0.5.0 |
| `env/zrok/start-zrok-share.ps1` | GĐ5: bỏ `--basic-auth` |

**Không sửa:** `desktop/*`, `shared/reducer.js`, `rust/`, `java/`, `PROMPT-*.md`.

## 6. Giai đoạn và cổng kiểm

| GĐ | Việc | Cổng kiểm (đạt mới sang bước sau) |
|---|---|---|
| 0 | Sao lưu (mục 7). Người dùng chốt mục 9 | Có thư mục backup + SHA256 + README-HOAN-TAC |
| 1 | `auth.mjs`, `users-cli.mjs`, chặn ở `handle()`, `/api/auth/*`, migrate `ownerId` | Test GĐ1 đạt. Tạo admin bằng CLI. Chưa đăng nhập thì `curl` mọi API nhận 401 |
| 2 | Tách dữ liệu theo người (mục 3), hook `PreToolUse`, ghi token (mục 3a) | Test hai người dùng đạt. Hook chặn được cả khi `bypassPermissions`. Số token của 2 lượt thật khớp giữa hai cách tính |
| 3 | Client: đăng nhập, đổi mật khẩu, menu tài khoản, xử lý 401 | Build client đạt. Đăng nhập/đăng xuất trên `localhost:3939` |
| 4 | API + trang admin (cấp tài khoản, cấp lại mật khẩu, xoá, thẻ Token) | Tạo, cấp lại, xoá được. Không xoá được chính mình hay admin cuối. Thẻ Token khớp với `usage.jsonl` |
| 5 | Thử tích hợp (mục 7), bỏ `--basic-auth` của zrok, giao tài khoản | Mục 7 "Thử thật" đạt hết |

## 7. Sao lưu, test, thử thật, hoàn tác

**Sao lưu** (theo quy trình đã thống nhất). Thư mục `backup/<ngày>_web-ui-tai-khoan/` gồm:
- bản sao mọi file ở mục 5 và `web-ui/client/dist`;
- toàn bộ `web-ui/data` (khoảng 1 GB, nén zip);
- `env/zrok/start-zrok-share.ps1`;
- `SHA256SUMS.txt` và `README-HOAN-TAC.txt`. README ghi: chương trình mà Task Scheduler gọi
  (`D:\flyer-check\env\node\node.exe` + `web-ui\server\src\cli.mjs`), và các lệnh hoàn tác.

**Test tự động** (`node --test web-ui/server/test`), chạy server thật ở cổng 0 với thư mục data tạm:
- Băm và kiểm tra mật khẩu. Khoá sau 5 lần sai. Phiên hết hạn. Đổi mật khẩu xoá các phiên khác.
- Người A không thấy, không mở, không gửi tin, không nghe SSE, không tải file của người B. Tất cả trả
  404. `/api/files` chặn `web-ui/data/**`.
- Người dùng thường gọi `/api/admin/*` nhận 403. Không xoá được chính mình hay admin cuối.
- Sổ token:
  - hiệu số `modelUsage` đúng với số cộng dồn và cả khi bắt đầu session mới;
  - lượt bị dừng ghi `partial`;
  - xoá hội thoại hoặc người dùng không mất dòng trong sổ;
  - tổng theo khoảng thời gian đúng.
- `auth` tắt (chế độ desktop): mọi API chạy như cũ.
- Hook `PreToolUse` từ chối đọc `conversations/<id của B>.json` và `users.json`, cả khi `autoApprove`.

**Thử thật trên dữ liệu thật** (qua `https://marker.shares.zrok.io`, hai tài khoản thử `test-a` / `test-b`):
1. `test-a` tải PDF List + tờ rơi của kỳ có sẵn, chạy "Kiểm tra tờ rơi theo nghiệp vụ". Kết quả ra
   **thư mục mới**, không ghi đè kết quả cũ. Đối chiếu với báo cáo trước khi nâng cấp: cùng đầu vào,
   cùng số dòng và kết luận theo từng mã List. Phần kiểm tra không bị đụng, nên phải giống.
2. `test-b` đăng nhập: không thấy hội thoại hay project của `test-a`. Dán link `#/c/<id của A>` thì ra
   "không tìm thấy". Nhờ Claude đọc file hội thoại của A thì bị từ chối.
3. Hai người gửi job cùng lúc: job thứ hai hiện "Đang chờ lượt", rồi chạy sau.
4. Thẻ Token: lượt của `test-a` và `test-b` hiện đúng người, đúng model. Admin cấp lại mật khẩu cho
   `test-b`: `test-b` bị đăng xuất ở lần gọi kế tiếp, mật khẩu tạm mới đăng nhập được.
5. **Kiểm tra chỗ khởi động:**
   - Task Scheduler "Flyer Check Web UI" chạy được sau khi đăng xuất/đăng nhập Windows;
   - `start-web-ui.cmd` mở đúng trang đăng nhập;
   - ứng dụng Marker (Electron) vẫn vào thẳng, không hỏi đăng nhập;
   - link zrok vẫn chạy sau khi bỏ `--basic-auth`.
6. Xoá `test-a` / `test-b` và dữ liệu thử.

**Hoàn tác:**
1. Dừng tác vụ "Flyer Check Web UI".
2. Chép lại các file từ backup và giải nén `web-ui/data` cũ.
3. Thêm lại `--basic-auth` vào `start-zrok-share.ps1`.
4. Chạy lại hai tác vụ.

Có thể hoàn tác riêng từng giai đoạn, vì GĐ1–4 chỉ chạm vào các file đã liệt kê.

## 8. Rủi ro còn lại

- **"Tự động cho phép" giữ như hiện tại** (không làm chức năng 6). Mọi người dùng vẫn bật được chế độ
  Claude chạy lệnh không hỏi. Hook `PreToolUse` chặn được các cách đọc thông thường. Nhưng một lệnh
  Bash/PowerShell cố tình lách (ghép chuỗi, mã hoá đường dẫn) vẫn có thể đọc được dữ liệu người khác,
  hoặc làm hỏng máy chủ. Muốn tách tuyệt đối thì phải tắt chế độ này với người dùng thường, hoặc chạy
  mỗi người dưới một tài khoản Windows riêng. Không nằm trong kế hoạch này.
- **Thư mục kết quả `Desktop\チラシ点検結果` dùng chung trên đĩa.** Giao diện đã tách, nhưng Claude của
  người A vẫn có thể đọc thư mục kết quả của người B nếu được nhờ. Hook chỉ chặn `web-ui/data`.
- **Tất cả dùng chung một tài khoản Claude** của máy chủ: hạn mức, và điều khoản sử dụng của gói đang dùng.
- **Quên mật khẩu admin:** dùng `users-cli.mjs reset` ngay trên máy chủ.

## 9. Đã chốt (2026-10-03)

| # | Câu hỏi | Chốt |
|---|---|---|
| 1 | Admin xem nội dung chat người khác? | **Không.** Admin chỉ cấp tài khoản, xoá người dùng, đo token |
| 2 | Project theo kỳ riêng hay chung? | **Riêng từng người** (người dùng trả lời) |
| 3 | Dữ liệu hiện có (4 hội thoại, 2 project) gán cho ai? | Admin đầu tiên (mặc định đề xuất, người dùng không phản đối) |
| 4 | Xoá người dùng thì dữ liệu? | Xoá hội thoại, file tải lên, project của người đó, sau khi gõ lại tên. **Giữ** kết quả trên Desktop và sổ token. Không có chức năng "khoá" vì người dùng không yêu cầu |
| 5 | Tên đăng nhập admin đầu tiên | `admin` (mặc định, chưa được trả lời). Đổi được tên hiển thị. Muốn tên khác thì báo trước GĐ1 |
