# Kế hoạch: mỗi tài khoản chạy job riêng, nhiều tài khoản chạy song song (store dùng chung)

Trạng thái: **đã triển khai 2026-10-06** (web-ui 0.6.0, `maxParallelJobs: 3`). Người dùng duyệt 2026-10-05,
thử thật bằng Sonnet 5.5. Kết quả và hoàn tác: `backup\20261005_job-theo-tai-khoan\README-HOAN-TAC.txt`.
Ngày: 2026-10-05.
Người dùng chốt 2026-10-05: job chạy theo tài khoản; **tạm thời chưa chia `store` theo tài khoản**. Số tài
khoản chưa rõ, có thể khoảng 5.
Phạm vi: chỉ `web-ui/`. Không đụng Rust (`flyer-check.exe`), prompt nghiệp vụ, `.flyer-check/store`, ứng dụng
desktop.

## 0. Tóm tắt

- **Mỗi tài khoản một hàng đợi riêng**, tối đa 1 job một lúc cho mỗi tài khoản. Các tài khoản khác nhau chạy
  **song song**.
- **Giới hạn toàn máy** `maxParallelJobs` trong `config.json`, đề xuất 3. Máy chủ có i5-12400F (6 nhân / 12
  luồng) và 32 GB RAM. 5 job Opus cùng lúc tiêu hạn mức Claude gấp 5 lần và tải nặng.
- **Store dùng chung, nên riêng bước `flyer-check.exe` vẫn xếp hàng toàn máy.** Một khoá bọc mọi lệnh gọi
  `flyer-check.exe` / `flyer-check.cmd`. Phần Claude đọc PDF, đối chiếu, viết báo cáo (chiếm phần lớn thời gian
  của job) chạy song song.
- **Thiết kế tương thích khi chia store sau này:** chia xong thì có thể bỏ khoá, hoặc chuyển sang khoá theo
  từng store.

## 1. Hiện trạng (đã đọc code + dữ liệu thật)

| Chỗ | Hiện tại | Hệ quả nếu chạy song song mà không khoá |
|---|---|---|
| `runner.mjs` `queueTail` | Một chuỗi Promise cho cả máy, 1 job một lúc | Đây là giới hạn người dùng thấy ("Đang chờ lượt: một job khác đang chạy") |
| `snapshots.rs` `issue_lock` | Khoá theo kỳ bằng file `locks/<kỳ>.lock`; đang bận thì **báo lỗi ngay**, không chờ | Hai người kiểm cùng kỳ: job thứ hai lỗi "đang được ingest bởi tiến trình khác" |
| `snapshots.rs` ghi `catalog/issues.json`, `main.rs` ghi `catalog/products.json` | Đọc rồi ghi lại, không khoá | Hai kỳ khác nhau ghi cùng lúc có thể làm mất bản ghi của một kỳ |
| `datapaths.rs` `new_check_output_dir` | Số thư mục `_NN` = số lớn nhất + 1, tạo bằng `create_dir_all` | Hai job cùng kỳ / mặt / bản / ngày có thể chọn trùng thư mục |
| `runner.mjs` `collectOutputs` | Ngoài dòng `出力先:`, còn lấy **mọi thư mục mới** trong `チラシ点検結果` tạo sau lúc bắt đầu lượt | Thư mục kết quả của người B bị gắn vào hội thoại của người A (lộ dữ liệu) |
| Cách Claude gọi exe (dữ liệu thật 10/05) | Chạy thẳng (foreground), `timeout: 1800000` (30 phút), gọi 1–3 lần mỗi job | Khoá theo lượt gọi tool dùng được: khoá khi bắt đầu, mở khi tool trả kết quả |
| Cache ODL `%TEMP%\flyer-check-odl` | Theo hash, dùng chung | Không ghi đè nhau khi exe đã xếp hàng |

## 2. Thiết kế

### 2.1 Hàng đợi theo tài khoản
- `runner.mjs` thay `queueTail` bằng một bộ lập lịch nhỏ (module mới `jobs.mjs`):
  - mỗi chủ hội thoại (`ownerOf(conv)`) có hàng chờ riêng;
  - một job được chạy khi tài khoản đó **không có job đang chạy** và số job đang chạy toàn máy **<
    `maxParallelJobs`**;
  - chọn theo thứ tự gửi (FIFO) giữa các tài khoản, để không ai bị bỏ đói.
- **Ứng dụng desktop / chế độ không đăng nhập:** mọi hội thoại cùng một chủ, nên vẫn chạy 1 job một lúc như cũ.
- **Nút dừng:** job đang chờ trong hàng thì bỏ khỏi hàng như hiện nay.

### 2.2 Khoá `flyer-check.exe` toàn máy (vì store dùng chung)
- Hook `PreToolUse` cho `Bash` / `PowerShell`:
  - **Nhận diện lệnh:** khi lệnh gọi `flyer-check.exe` hoặc `flyer-check.cmd` (regex
    `/flyer-check\.(exe|cmd)\b/i`), trừ `--help` / `--version`.
  - **Chờ khoá:** hook **chờ** khoá toàn máy (FIFO), xong mới cho lệnh chạy. Thời hạn của hook đặt dài
    (`timeout: 3600` giây).
  - **Nhả khoá:** khi `PostToolUse` / `PostToolUseFailure` của đúng `tool_use_id` đó chạy, hoặc khi lượt chat
    kết thúc / bị dừng (an toàn), hoặc quá 60 phút (chống kẹt).
  - **Lệnh chạy nền:** nếu Claude gọi exe với `run_in_background: true`, hook từ chối, kèm lý do "chạy trực
    tiếp để xếp lượt". Chạy nền thì tool trả kết quả ngay trong khi exe vẫn chạy, khoá sẽ nhả quá sớm.
- **Phạm vi khoá:** mọi lệnh con gọi exe (`check`, `snapshot-ingest`, `product-status`…), cho đơn giản và an
  toàn. Đọc file store bằng `Read` / `Grep` thì không khoá.
- **Trạng thái gửi về giao diện** (sự kiện SSE mới):
  - `exe_wait` (có số lượt chờ trước mình);
  - `exe_run`;
  - `exe_done`.

### 2.3 Gắn thư mục kết quả đúng người
- Nguồn chính vẫn là dòng `出力先:` do exe in ra.
- **Cách dự phòng chỉ lấy thư mục được tạo trong lúc chính hội thoại này giữ khoá exe.** Exe đã xếp hàng toàn
  máy, nên thư mục tạo trong khoảng đó chắc chắn là của mình. Bỏ cách lấy "mọi thư mục mới từ đầu lượt".

### 2.4 Giao diện
- Chữ ở trạng thái chờ:
  - "Đang chờ lượt: bạn đang có một job khác chạy" (cùng tài khoản);
  - "Đang chờ lượt: máy chủ đang chạy N/N job" (đầy giới hạn toàn máy);
  - "Đang chờ chạy flyer-check.exe (còn K lượt trước)" (đang chạy nhưng chờ khoá exe).
- Có đủ chuỗi VI / JA. Không hiện tên người khác.

## 3. File dự kiến sửa / thêm

| File | Việc |
|---|---|
| `web-ui/server/src/jobs.mjs` (mới) | Bộ lập lịch theo tài khoản + giới hạn toàn máy; khoá exe FIFO có hết hạn |
| `web-ui/server/src/runner.mjs` | Dùng `jobs.mjs` thay `queueTail`; hook Pre/PostToolUse cho khoá exe; sự kiện `exe_*`; `collectOutputs` theo khoảng giữ khoá |
| `web-ui/config.json` | `"maxParallelJobs": 3` |
| `web-ui/client/src/components/ChatView.jsx`, `i18n.js` (và `shared/reducer.js` nếu cần lưu trạng thái `exe_*`) | Chữ trạng thái chờ |
| `web-ui/server/test/jobs.test.mjs` (mới) | Test bộ lập lịch và khoá exe |
| `web-ui/package.json` | 0.5.0 → 0.6.0 |

**Không sửa:** `rust/`, `PROMPT-*.md`, `.flyer-check/store`, `desktop/`.

## 4. Giai đoạn và cổng kiểm

| GĐ | Việc | Cổng kiểm |
|---|---|---|
| 0 | Sao lưu `backup/<ngày>_job-theo-tai-khoan/` (file ở mục 3 + `client/dist`), SHA256, README-HOAN-TAC | Có bản sao lưu |
| 1 | `jobs.mjs` + test với job giả | Cùng tài khoản: tuần tự. Khác tài khoản: song song. Không vượt `maxParallelJobs`. FIFO. Dừng job đang chờ thì không kẹt hàng |
| 2 | Khoá exe trong `runner.mjs` + test hook giả | Hai lệnh exe không bao giờ chồng nhau. Khoá nhả khi lỗi / dừng / hết hạn. `run_in_background` bị từ chối |
| 2b | Thử thật với Claude, chi phí thấp | 2 tài khoản thử, mỗi người nhờ Claude chạy `flyer-check.exe snapshot-list` kèm lệnh chờ ~60 giây. Mốc thời gian cho thấy 2 lượt chat chạy song song, hai lệnh exe xếp nối nhau. Kiểm chứng hook chờ quá 60 giây không bị SDK huỷ |
| 3 | Giao diện + build client | Chữ trạng thái đúng ở cả 3 trường hợp, VI / JA |
| 4 | Thử thật trên PDF thật (tốn 2 job Opus + Codex) | 2 tài khoản chạy **cùng lúc** kiểm tra nghiệp vụ hai kỳ khác nhau (vd 1031 毎日来店型版 và 1107 郊外小型版), rồi một lần **cùng kỳ**. Đạt khi: cả hai xong; mỗi người chỉ thấy kết quả của mình; `catalog/issues.json` có đủ cả hai kỳ; thư mục kết quả không trùng; báo cáo so với lần chạy tuần tự trước đó giống nhau theo từng mã List (trừ phần Claude diễn đạt) |
| 5 | Triển khai: khởi động lại khi không có job, theo dõi một ngày làm việc | Không có lỗi "đang được ingest", không lẫn kết quả |

## 5. Sao lưu và hoàn tác

- Như lần trước: bản sao các file ở mục 3, SHA256 trước / sau, README-HOAN-TAC.
- **Hoàn tác nhanh không cần chép file:** đặt `"maxParallelJobs": 1` trong `config.json` rồi khởi động lại.
  Như vậy quay về đúng 1 job toàn máy như hiện nay.

## 6. Rủi ro còn lại

- **Hạn mức Claude** của tài khoản máy chủ tiêu nhanh gấp N lần khi N job chạy cùng lúc. Codex machine-judge
  dùng chung hạn mức OpenAI, nhưng exe đã xếp hàng nên Codex vẫn chạy từng job một.
- **Khoá chỉ bắt được lệnh có chữ `flyer-check.exe` / `.cmd`.** Nếu Claude gọi exe theo cách lạ (qua Python
  `subprocess`, đổi tên file) thì lọt khoá. Prompt hiện luôn gọi thẳng exe nên rủi ro thấp; GĐ4 sẽ kiểm tra lại.
- **Khoá chỉ có trong Web UI.** Chạy `flyer-check.exe` từ VSCode hoặc ứng dụng desktop trên **cùng máy chủ** dùng
  chung store mà không xếp hàng với Web UI. Tránh chạy các cách đó khi Web UI đang có job. Muốn chặn hẳn thì cần
  khoá ngay trong Rust (để sau, hoặc làm cùng lúc chia store).
- **Ổ C:** job 1107 ngày 10/05 lỗi vì ổ C còn 0 GB ("There is not enough space on the disk"). Nhiều job song song
  dùng thêm file tạm của Java / Claude trên ổ C.
- **Chờ khoá exe lâu:** mỗi job gọi exe 1–3 lần, mỗi lần vài phút. Với 3 job song song cùng lúc tới bước exe,
  người cuối chờ thêm vài phút đến khoảng 10 phút. Vẫn nhanh hơn nhiều so với chờ cả job 10–16 phút / người như
  hiện nay.

## 7. Khi chia store theo tài khoản (để sau)

- Exe đã có sẵn `FLYER_CHECK_STORE` / `--store-dir`, nhưng prompt nghiệp vụ tự đặt
  `FLYER_CHECK_STORE=<repo>/.flyer-check/store` ngay trong lệnh. Vì vậy cần một biến "ép" ưu tiên hơn trong Rust,
  hoặc sửa prompt.
- Thư mục kết quả cũng cần biến mới, vì đặt `FLYER_CHECK_OUTPUT` sẽ tắt việc tự tạo thư mục `_NN`.
- Chia xong thì khoá exe có thể chuyển thành khoá theo từng store.

## 8. Câu hỏi cần người dùng chốt

1. **`maxParallelJobs`:** đề xuất **3**. Muốn 5 (đúng số tài khoản dự kiến) thì máy và hạn mức Claude chịu tải
   nặng hơn.
2. **GĐ4 thử thật** tốn khoảng 2–3 lần kiểm tra Opus và Codex. Đồng ý chạy không, hay để lần dùng thật đầu tiên
   của mọi người làm phép thử (theo dõi sát)?
3. **Có cần thêm cảnh báo khi ổ C sắp đầy** (ví dụ < 5 GB thì không cho bắt đầu job mới và báo trên giao diện)
   không? Không bắt buộc cho kế hoạch này.
