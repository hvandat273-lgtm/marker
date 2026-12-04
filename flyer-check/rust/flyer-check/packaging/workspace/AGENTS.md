# Thư mục kiểm tra tờ rơi (bản chạy thẳng, không cài đặt)

> File này dành cho ChatGPT/Codex. Nội dung giống hệt CLAUDE.md.

Thư mục này **vừa là chương trình vừa là chỗ làm việc**. Máy này **không có repo mã
nguồn** và **không cần cài gì**: `flyer-check.cmd` nằm ngay trong thư mục đang mở, đã
kèm sẵn chương trình Flyer Check (Rust) và Java.

## Lệnh chạy chuẩn

Chạy `flyer-check.cmd` **ngay trong thư mục gốc đang mở**, không đi tìm ở chỗ khác:

```
.\flyer-check.cmd --output-dir "ket-qua\<kỳ>-AB-<YYYYMMDD>-<NN>" ^
  check --combined-report --face A --edition "<版>" --issue <kỳ> ^
  --proof-file "du-lieu\<kỳ>_A_....pdf" ^
  --companion-proof "du-lieu\<kỳ>_B_....pdf" ^
  --list-file "du-lieu\<kỳ>号YO....pdf" ^
  --list-file "du-lieu\<kỳ>号YO....pdf" ^
  --provided-list-required --debug-json --lang vi
```

Nếu `flyer-check.cmd` không có trong thư mục gốc thì thư mục đã bị chép thiếu: dừng
lại và báo người dùng giải nén lại nguyên vẹn, **không** đi tìm bản khác trên máy.

Chỉ có một mặt thì bỏ `--combined-report` và `--companion-proof`.

## Quy tắc bắt buộc

- **Đọc hết file prompt trước khi chạy**: `prompts\PROMPT-flyer-business-check.md`
  (tiếng Nhật: `prompts\PROMPT-チラシ業務総合チェック.md`). Làm đủ mọi bước trong đó, kể cả AI kiểm chứng ④ (Bước 2),
  ① (Bước 3) và ② giữ lại vì giá (Bước 4).
- **Lặp `--list-file` cho TỪNG file List** của kỳ đó. Thiếu một file List sẽ khiến sản
  phẩm trong đó bị báo nhầm thành đăng thừa.
- **Không tự đặt `FLYER_CHECK_STORE`.** `flyer-check.cmd` đã trỏ sẵn kho
  `%LOCALAPPDATA%\FlyerCheck\store`. Kho nằm ngoài thư mục này nên xoá hoặc chép lại
  thư mục không làm mất dữ liệu List của kỳ trước.
- **Không sửa `flyer-check.cmd` và các thư mục `app\`, `lib\`, `runtime\`** — đó là
  chương trình. Chỉ làm việc trong `du-lieu\` và `ket-qua\`.
- **Mỗi lần chạy một thư mục kết quả mới** trong `ket-qua\`, không ghi đè lần trước.
- **Không sửa file trong `prompts\`** và không sửa file PDF gốc trong `du-lieu\`.
- **Không chép file người dùng vào thư mục cài.**
- Câu hỏi về giá hoặc hạn hiệu lực của một sản phẩm thì trả lời từ **kho List đã lưu**
  (`product-price`, `product-status`), không đọc từ tờ rơi.

## Cách người dùng thường yêu cầu

> kiểm tra tờ rơi theo nghiệp vụ @prompts/PROMPT-flyer-business-check.md

Khi đó tự suy cấu hình theo mục “Chế độ tối giản” trong prompt: lấy mọi PDF trong
`du-lieu\`, phân loại List và tờ rơi theo tên file, lấy kỳ và 版 từ tên, rồi chạy.

Lần chạy đầu tiên trên một máy mới: chạy `.\check-environment.cmd` trước, phải thấy ba
dòng `[OK]`. Nếu không, báo người dùng giải nén lại toàn bộ thư mục.
