# Marker (giao diện Flyer Check)

Giao diện chat kiểu claude.ai, phía sau là Claude Code CLI (qua Claude Agent SDK) chạy với
`cwd` = thư mục hệ thống flyer-check, nên Claude đọc `CLAUDE.md`, prompt nghiệp vụ và chạy
`flyer-check.exe` giống hệt khi dùng trong VSCode. Thư mục flyer-check giữ nguyên chỗ cũ.

## Hai cách chạy

| Cách | Dùng khi | Dữ liệu giao diện |
|---|---|---|
| Ứng dụng cài đặt `Marker-Setup-<ver>.exe` | Người dùng cuối | `%APPDATA%\Marker\data` |
| `..\start-web-ui.cmd` (mở trình duyệt) | Chạy nhanh không cài | `web-ui\data` |

Ứng dụng cài vào `%LOCALAPPDATA%\Programs\Marker` (không cần quyền admin), tạo shortcut
Desktop/Start Menu và mục gỡ cài đặt. Lần mở đầu hỏi thư mục flyer-check (thư mục có `CLAUDE.md`
và `rust\flyer-check` hoặc `flyer-check.cmd`), lưu trong `%APPDATA%\Marker\settings.json` (bản cũ tên Flyer Check: dữ liệu được chép sang ở lần mở đầu).
Đổi thư mục: menu Tệp (Alt) → "Đổi thư mục flyer-check…" hoặc nút "Đổi" ở cuối thanh bên.

Máy dùng cần đã đăng nhập Claude (`claude` → `/login`, hoặc đăng nhập trong VSCode). Ứng dụng
kèm sẵn `claude.exe` cùng phiên bản với SDK; đặt `CLAUDE_PATH` để dùng bản khác.

## Cấu trúc

| Đường dẫn | Nội dung |
|---|---|
| `desktop/main.mjs` | Tiến trình Electron: chọn/nhớ thư mục flyer-check, chạy server trên cổng trống, mở cửa sổ, menu |
| `desktop/preload.cjs` | `window.flyerDesktop` (đổi thư mục) cho giao diện |
| `server/src/server.mjs` | HTTP server (chỉ 127.0.0.1): API, SSE, phục vụ file, mở thư mục |
| `server/src/cli.mjs` | Điểm chạy cho `start-web-ui.cmd` |
| `server/src/runner.mjs` | Gọi `query()` của SDK, map message → sự kiện SSE, hàng đợi 1 job, quyền tool |
| `server/src/store.mjs` | Lưu hội thoại và file tải lên |
| `server/src/list-alloc.mjs` | Trang 掲載商品リスト (`#/list-alloc`, `/api/list-alloc/…`): liệt kê 号 đã lưu List, nhận List PDF, gọi `flyer-check.exe list-alloc` (xếp chung khoá exe với chat), trả kết quả và Excel |
| `server/src/paths.mjs` | Cấu hình đường dẫn lúc chạy, Desktop thật, tìm `claude.exe`, kiểm tra đăng nhập |
| `shared/reducer.js` | Áp sự kiện stream vào hội thoại, dùng chung server và client |
| `client/` | React + Vite, `dist/` là bản build |
| `config.json` | Model, mức effort (lọc theo CLI qua `server/src/models.mjs`), mẫu prompt, cổng chế độ trình duyệt |

Kết quả `flyer-check.exe` vẫn ghi vào `Desktop\チラシ点検結果\...`. Server lấy thư mục job từ dòng
`出力先:` trong output lệnh và dự phòng bằng thư mục mới tạo trong lượt chạy.

Trang 掲載商品リスト (PLAN-danh-sach-dang-to-roi.md) không ghi vào Desktop: kết quả nằm ở
`<dữ liệu giao diện>\list-alloc\results\<号>\<runId>` (mỗi 号 giữ 10 lượt mới nhất và lượt xong gần nhất), file tải
lên ở `<dữ liệu giao diện>\list-alloc\uploads\<tài khoản>\<lượt>` (xoá khi chạy xong; bỏ dở quá 24 giờ thì xoá).
Mỗi tài khoản một lượt chờ / chạy; một lần tải lên tối đa 40 file, mỗi file 300 MB, tổng 1 GB. Chương trình:
`FLYER_CHECK_EXE` nếu đặt, không thì `rust\flyer-check\target\release\flyer-check.exe`; store: `FLYER_CHECK_STORE`
nếu đặt.

## Build bộ cài

```
cd web-ui
npm install
npm run dist
```

Kết quả: `dist-desktop\Marker-Setup-<version>.exe`. Tăng `version` trong `package.json`
trước khi phát hành bản mới. Bộ cài chưa ký số: Windows SmartScreen có thể cảnh báo
"Unknown publisher", bấm "More info" → "Run anyway".

Chạy thử ứng dụng không đóng gói: `npm run desktop`. Nếu chạy từ terminal của VSCode, xoá biến
`ELECTRON_RUN_AS_NODE` trước (VSCode đặt biến này, làm Electron chạy như Node thuần).

Sửa giao diện: `cd client && npm install && npm run dev` (proxy `/api` sang cổng 3939 của
`start-web-ui.cmd`), xong thì `npm run build:client`.
