# marker

Mã nguồn 3 hệ thống của Marker:

| Thư mục | Hệ thống |
|---|---|
| `flyer-check/` | チラシ業務チェック (kiểm tra tờ rơi) và 掲載商品リスト (list-alloc: リスト分析 / リスト差分出力). Rust exe trong `rust/flyer-check`, giao diện web trong `web-ui` |
| `mandai-system/` | 万代 修正リストチェック (Rust exe + prompt + `tools/ai_tools.py`) |

Repo này là bản chép từ máy chạy server. Cập nhật bằng `sync-from-live.ps1` (chỉ đọc thư mục live), rồi `git add` / `commit` / `push`.

Không có trong repo: dữ liệu khách hàng (PDF, List, kết quả), backup, tmp, bản build, `node_modules`, runtime/env (Java, Node, zrok…), dữ liệu người dùng (`flyer-check-data`).
