# shusei-check — kiểm tờ rơi 万代 với 修正リスト (SIMA)

Hệ riêng, tách khỏi flyer-check: thư mục riêng, exe riêng, kết quả riêng. Chỉ **đọc** code và runtime
của `D:\flyer-check` (thư viện Rust, Java, JAR ODL); không sửa file nào ở đó.

## Chạy

```
D:\mandai-system\target\release\shusei-check.exe ^
  [--list-file <修正リスト.pdf> …] ^
  --proof-file <tờ rơi 表.pdf> [--proof-file <tờ rơi ウラ.pdf>] ^
  [--side 表|ウラ] [--edition 大型|小型] [--lang vi|ja] [--ai-review <ai-review.json>] [--output-dir <thư mục>] [--json] ^
  [--week 36w|2026-36w] [--no-list-db]

shusei-check.exe --list-db-show [--week 36w]                      (in danh mục kho List theo tuần, JSON)
shusei-check.exe --list-db-remove <tên file|sha256> [--week 36w]  (gỡ file khỏi kho; không tự lưu lại)
shusei-check.exe --list-info --list-file <修正リスト.pdf> …        (chỉ đọc List, in JSON để soát bộ đọc)
```

Nghiệp vụ như `flyer-check.exe check`: mục ① 掲載漏れ / ② 要確認 / ③ 画像未配置 / ④ 誤掲載・重複掲載 / ⑤ 問題なし, 5 màu,
AI kiểm chứng bằng `ai-review.json` rồi chạy lại cùng lệnh thêm `--ai-review` (ghi vào lại thư mục của file đó).

- Mặt của tờ rơi lấy từ tên file (`…_o.pdf` = 表, `…_u.pdf` = ウラ, hoặc có chữ 表 / ウラ / 裏). Chỉ 1 file
  thì có thể chỉ định bằng `--side`.
- Đưa **cả hai mặt** để phân biệt được "thiếu" với "in nhầm sang mặt kia" (S10).
- Nhiều 修正リスト cùng 折込 (tờ rơi dùng chung, vd `A_36w_AB_…` cho 36W-A + 36W-B): mỗi file một `--list-file`.
  Chương trình gộp (`src\merge.rs`): cùng mã, cùng mặt, cùng giá → một dòng `A+B`; dòng không đăng của List này bị bỏ nếu
  List kia phải đăng mã đó; khác giá / mặt → giữ cả hai. Khác 折込 hoặc cùng file hai lần → đầu vào sai.
- **List lưu theo tuần** (`src\list_db.rs`, người dùng 2026-11-17): mỗi `--list-file` được lưu vào
  `<kho>\list-db\<năm>-<tuần>w.json` (danh mục) + `<kho>\objects\<2 ký tự>\<sha256>.pdf` (PDF gốc). Kho mặc định
  `D:\mandai-system\store`, đổi bằng `SHUSEI_STORE`. Chỉ ラフリスト là List đầy đủ; các 修正リスト sau là 「差分のみ」 (○ thêm,
  △ sửa `cũ⇒mới`, × xoá) và được áp lần lượt theo SP (比較SP phải bằng SP hiện hành, không thì **chờ**). Bản nạp sau đè lên:
  ラフリスト có SP lớn nhất làm gốc; cùng List + cùng SP mà file khác → thay file cũ. Không có `--list-file` → lấy List đã
  lưu theo tuần + nhãn List trên tên tờ rơi (`A_36w_AB_…` → tuần 36, List A và B). Mỗi lượt ghi
  `内部データ\list-db-used.json`; chạy lại `--ai-review` dựng đúng các List đó (finding_id không đổi). Web: trang
  "Lịch sử List" của nhóm 万代 (`#/shusei/lists`) đọc cùng kho. `--no-list-db`: chỉ kiểm đúng các `--list-file`, không lưu.
- Hai chức năng trên web (như hệ York): **"Kiểm tờ rơi với 修正リスト"** (`prompts\PROMPT-shusei-check.md`, lệnh có
  `--attached-only`: chỉ dựng List từ file đính kèm, vẫn lưu vào kho) và **"Kiểm tờ rơi với List đã lưu theo tuần"**
  (`prompts\PROMPT-shusei-list-db.md`, không có `--attached-only`: List đã lưu + 修正リスト mới, hoặc chỉ tờ rơi).
- `--edition` mặc định 大型.
- Không cần nạp môi trường: exe tự tìm Java (`runtime\java`) và JAR ODL trong thư mục `flyer-check` cạnh
  nó (đổi bằng `SHUSEI_FLYER_CHECK_ROOT`). `libunwind.dll` phải nằm cạnh exe.
- Mã thoát như `check`: 0 ĐẠT, 1 CÓ LỖI (🔴🟠🖼️), 2 CẦN XÁC NHẬN / chưa kiểm hết, 3 đầu vào sai.
- Dòng `出力先: <thư mục>` in ra stderr.

## Kết quả

`D:\mandai-system\結果\修正リスト_<折込>_<面>面_<版>版_<YYYYMMDD>_<NN>\`

| Đường dẫn | Nội dung |
|---|---|
| `レポート\*.md` | Báo cáo (vi hoặc ja) |
| `内部データ\*.json` | JSON nội bộ đúng dạng `render_json` của flyer-check (`findings`, `stats.ai_review`…) |
| `切り抜き画像\<面>\<finding_id>.png` | Ảnh cắt của mọi dòng có vị trí trên tờ rơi |

## Build

```
cd /d D:\flyer-check && call env\setup-env.cmd
cd /d D:\mandai-system && cargo build --release --offline && cargo test --release --offline
copy D:\flyer-check\rust\flyer-check\target\release\libunwind.dll D:\mandai-system\target\release\
```

Build offline bằng `vendor` của flyer-check (`.cargo\config.toml`); thư viện flyer-check được build vào
`D:\mandai-system\target`, không ghi vào thư mục flyer-check.

## Mã nguồn

| File | Việc |
|---|---|
| `src\parse.rs` | Bảng ODL của 修正リスト → dòng (cột theo nhãn header) + header (折込, SP, kỳ) |
| `src\list_db.rs` | Kho List theo tuần: lưu file, chuỗi ラフ + bản sửa theo SP (gốc / đã áp / chờ / đã bị thay), dựng List hiện hành, ảnh chụp cho `--ai-review`, `stats.list_db` |
| `src\merge.rs` | Gộp nhiều 修正リスト cùng 折込 (A/B, người dùng 2026-11-17): nhãn List từng dòng (`expected.list_tag`), thống kê `stats.lists`, `stats.list_merge` |
| `src\scope.rs` | Phạm vi phải đăng S1–S5, mặt, khung giảm giá S12, chuyển sang `ListRecord` |
| `src\check.rs` | Đọc tờ rơi + reconcile của flyer-check, khớp phụ S6, xác nhận giá S7, phân loại S8–S11, khối xám ③ |
| `src\business.rs` | Đổi kết luận sang `Finding` của flyer-check (mục ①–⑤, mã, `finding_id`), dựng `Report` |
| `src\claude.rs` | Mục ② theo kết luận của Claude (chốt 2026-11-12): máy chỉ gợi ý ghép ô–mã; `verified_match` → ⑤ (dòng không đăng → ④), `unknown_product` → ④, `wrong_match` → bỏ ghép (mục tham khảo), `not_on_flyer` đủ mặt của job → ①. Sau đó gom **một mã một kết luận** (ô in thêm đúng giá, ① mâu thuẫn → mục tham khảo). Mọi dòng ② bắt buộc AI kiểm |

Mặt (S10, chốt 2026-11-12): kiểm cả hai mặt thì hàng có ở mặt nào cũng là đã đăng (như `matched_on_other_face` của
flyer-check); ô in thêm ở mặt kia chỉ báo ② **lệch giá** khi không thấy đúng giá 税込 sát ô. Lệch mặt chỉ còn khi kiểm một mặt.
| `src\report.rs` | Báo cáo Markdown vi/ja theo bố cục hệ kiểm tờ rơi, JSON nội bộ, ảnh cắt |
| `src\main.rs` | Tham số, tìm runtime, thư mục kết quả |

Luật, nguồn luật và kết quả đo: [PLAN.md](PLAN.md). Prompt chat: `prompts\PROMPT-shusei-check.md` (vi),
`prompts\PROMPT-修正リストチェック.md` (ja).

Gỡ lỗi khớp tên: đặt `SHUSEI_DEBUG_NAME=<một phần tên>` để in từng bước của khớp phụ (b) ra stderr.
