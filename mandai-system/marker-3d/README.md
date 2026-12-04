# Marker 3D — sơ đồ 3D hệ sinh thái Marker

Trang web 3D giải thích luồng chạy của 3 hệ thống trong Marker cho người không chuyên, dùng để trình chiếu / triển lãm.
Song ngữ 日本語 / Tiếng Việt. Không dùng dữ liệu thật: giấy tờ, tờ rơi và số liệu trong cảnh đều là hình vẽ minh hoạ.

Có hai kiểu hiển thị cùng một nội dung, đổi bằng nút `3D | 2D` trên thanh tiêu đề (hoặc phím `V`):

- **3D**: cảnh dây chuyền, camera tự bay tới từng trạm.
- **2D**: sơ đồ kiểu mạng nơ-ron trên nền tối. Mỗi bước là một nơ-ron, xếp theo lớp (người phụ trách → chương trình → AI → kết quả),
  mỗi hệ là một hàng. Bước đang thuyết minh sáng lên và có tín hiệu chạy vào, các bước đã qua có dấu tích.
  Các dây mờ chéo giữa các hàng chỉ để tạo hình mạng, không phải luồng dữ liệu thật. Máy không có WebGL sẽ tự dùng 2D và khoá nút 3D.

| # | Hệ thống | Luồng |
|---|---|---|
| 1 | チラシ業務チェック (kiểm tra tờ rơi theo nghiệp vụ) | Đính kèm → đọc List → đọc tờ rơi → đối chiếu hai chiều → AI kiểm chứng → báo cáo 5 màu |
| 2 | 修正リストチェック (kiểm tờ rơi với 修正リスト) | Đính kèm → kho List theo tuần → phạm vi và mặt đăng → đối chiếu hai mặt → AI kiểm chứng → báo cáo + ảnh cắt |
| 3 | 掲載商品リスト (danh sách đăng tờ rơi) | Đính kèm → đọc List → chia theo bản → theo ngày và thay đổi → màn hình + Excel |

## Xem

- Mở thẳng `public\index.html` bằng Chrome / Edge (không cần mạng, không cần máy chủ).
- Hoặc `node serve.mjs` rồi mở `http://localhost:8080/`.

## Đưa lên web server

Chép **3 file trong thư mục `public`** (`index.html`, `style.css`, `app.js`) lên máy chủ web bất kỳ (IIS, nginx, Apache,
hosting tĩnh). Không cần backend, không cần cơ sở dữ liệu, không gọi ra ngoài (không CDN, không font tải về).

## Tham số trên địa chỉ

| Tham số | Ý nghĩa |
|---|---|
| `?lang=ja` / `?lang=vi` | Ngôn ngữ lúc mở (không có thì theo lần chọn trước, rồi theo trình duyệt) |
| `?view=2d` / `?view=3d` | Kiểu hiển thị lúc mở (không có thì theo lần chọn trước, mặc định 3D) |
| `?kiosk=1` | Chế độ triển lãm: tự chạy lặp vô hạn; khách chạm vào thì dừng, 20 giây không ai chạm thì tự chạy lại; ẩn con trỏ |
| `?dur=12` | Số giây mỗi bước khi tự chạy (mặc định 11) |
| `?auto=0` | Mở ra không tự chạy |
| `?sys=2&step=3` | Mở thẳng một bước (`sys=0` là tổng quan, 1–3 là hệ thống) |
| `?names=1` | Hiện tên khách hàng (York, 万代) cạnh tên hệ thống. Mặc định **ẩn** |

Ví dụ cho màn hình ở gian hàng: `index.html?kiosk=1&lang=ja&dur=12`, rồi bấm nút toàn màn hình (hoặc phím `F`).
Muốn gian hàng chạy sơ đồ 2D thì thêm `&view=2d`.

Phím tắt: `←` `→` chuyển bước · `Space` bật/tắt tự chạy · `0` tổng quan · `1` `2` `3` chọn hệ · `L` đổi ngôn ngữ · `V` đổi 3D / 2D · `F` toàn màn hình.
Chuột / cảm ứng ở 3D: kéo để xoay, cuộn / chụm để phóng to, bấm vào một trạm để xem giải thích của trạm đó.
Ở 2D: kéo để di chuyển sơ đồ, cuộn / chụm để phóng to, bấm vào một nơ-ron để xem giải thích; mỗi lần chuyển bước sơ đồ tự căn lại
(màn hình hẹp thì tự phóng vào bước đang xem). Ba nút góc dưới trái: vừa màn hình, phóng to, thu nhỏ.

## Sửa nội dung

| File | Nội dung |
|---|---|
| `src\content.js` | **Toàn bộ chữ** (ja / vi), tên hệ thống, màu, các bước thuyết minh; `D2` là nhãn ngắn riêng của sơ đồ 2D |
| `src\diagram2d.js` | Sơ đồ 2D (mạng nơ-ron): vị trí nơ-ron, icon, dây nối, kéo / thu phóng. Số nơ-ron lấy theo `steps`, cột lấy theo `role` trong `content.js` |
| `src\world.js` | Hình khối: trạm trung tâm Marker, dây chuyền, từng loại trạm |
| `src\textures.js` | Hình vẽ giấy tờ, tờ rơi, màn hình |
| `src\main.js` | Camera, tự chạy, đổi ngôn ngữ, thao tác |
| `public\style.css`, `public\index.html` | Giao diện chữ phủ lên cảnh 3D; kiểu dáng sơ đồ 2D (các lớp `.d2-…`) và giao diện tối khi xem 2D (`body.view-2d`) |

Sau khi sửa file trong `src`, build lại `public\app.js`:

```
cd /d D:\mandai-system\marker-3d
npm install      (chỉ lần đầu)
npm run build
```

Thư viện: three.js 0.170 (đã đóng gói sẵn trong `app.js`).
