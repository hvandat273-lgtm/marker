# Kiểm tra tờ rơi với List đã lưu theo kỳ (List tích lũy)

Prompt này dùng khi List của một kỳ **không về đủ một lần**: mỗi lần chỉ có 2–3 file List mới (bản sửa / bổ
sung), hoặc người dùng **chỉ gửi tờ rơi**. Chương trình đã lưu mọi file List của kỳ từ các lần kiểm trước vào
`<FLYER_CHECK_STORE>/catalog/list-db/<kỳ>.json`; lần kiểm này dùng **List đã lưu + List mới đính kèm** (người dùng
chốt 2026-10-14).

**Mọi luật kiểm tra còn lại làm đúng như `PROMPT-flyer-business-check.md`** (bản tiếng Nhật:
`PROMPT-チラシ業務総合チェック.md`): phân loại file, chọn 版 và mặt, báo cáo chung hai mặt, AI kiểm chứng
Stage 6, `ai-review.json`, ngôn ngữ báo cáo, báo cáo chat, và mục 「Tự quyết, không hỏi người dùng」. Đọc prompt đó trước. Prompt này chỉ thay **nguồn List**
và thêm các luật dưới đây.

## 1. Kỳ và file List đã lưu

- **Kỳ** lấy từ tên file List mới (`1104号YO….pdf` → `1104`) hoặc, khi không có List mới, từ tên tờ rơi
  (`1104_A_日常型版_….pdf` → `1104`). Mọi List và tờ rơi phải cùng kỳ; lệch kỳ → `INVALID_INPUT`, dừng.
- Chương trình chỉ đọc **đúng** file `list-db/<kỳ>.json` của kỳ đó (List 1104 → `1104.json`), không bao giờ dùng List
  của kỳ khác.
- File List đã lưu là bản PDF gốc của các lần kiểm trước (lưu trong kho theo sha256); chương trình đọc lại chúng
  như khi người dùng đính kèm đủ mọi file. Kết quả **giống hệt** kiểm với đủ mọi file List của kỳ (đã thử thật
  kỳ 1104: 1 file mới + 5 file đã lưu = đính kèm đủ 6 file, 0 dòng khác).

## 2. Luật gộp List cũ + List mới

| Trường hợp | Xử lý |
|---|---|
| Cùng một mã List (`実施店パターン№/mã List`) có ở List cũ và List mới | Bản có **枝番 lớn hơn** thắng; cùng 枝番 thì bản **in muộn hơn** thắng. Bản thắng thay **toàn bộ** bản cũ (giá, 日付, lưới cửa hàng…), không cộng gộp lưới cửa hàng |
| List mới **gạch chéo (X)** cả trang, hoặc gạch hết các cửa hàng 201–304 | Mã bị **loại** (vào danh sách "List loại do dấu X hủy"); tờ rơi vẫn đăng → ④ đăng nhầm |
| List mới gạch **một vài** cửa hàng | Mã vẫn hiệu lực, dùng lưới cửa hàng của trang mới để so với ô 広告実施店 của tờ rơi (luật Stage 3 như thường) |
| Mã có trong List cũ mà List mới **không nhắc tới** (không X hủy) | **Giữ** mã cũ |
| Hai file **cùng một lượt in** (cùng dấu `YO<yyyymmddHHMM>` trong tên), file nạp sau **đủ trang** | **File nạp sau thay file trước**; báo cáo ghi rõ file bị thay |
| File nạp sau cùng lượt in nhưng **thiếu trang** và là phần con của file đủ trang đã lưu (vd 1010 `…1800済.pdf` 119/212 trang ⊂ `…1800_IY不要分.pdf` 212 trang) | **Giữ file đủ trang đã lưu, bỏ file thiếu** (cùng luật "file con" Stage 0 mục 7 của prompt chính); báo cáo ghi rõ |
| File List **thiếu trang** không thuộc lượt in nào đã lưu (vd file ghép tay `まとめ`) | **Không lưu**; ghi vào mục `rejected` của `<kỳ>.json`; lần `--list-db` sau báo cáo cảnh báo "kỳ này từng có file List thiếu trang không lưu được". Lần kiểm hiện tại vẫn báo thiếu trang như prompt chính |
| File List **trùng** file đã lưu (cùng sha256) | Bỏ qua, không lưu lại |
| File đã gỡ bằng `list-db --remove` được đính kèm lại | **Không tự lưu lại** (mục `removed`); báo cáo ghi "đã gỡ theo yêu cầu" |

Chương trình tự áp các luật này; **AI không tự sửa, không tự ghi file `list-db/<kỳ>.json`**.

## 3. Lệnh chạy chuẩn

Giống lệnh chuẩn của prompt chính, **thêm `--list-db`**:

```
FLYER_CHECK_STORE=<repo>/.flyer-check/store \
  <repo>/rust/flyer-check/target/release/flyer-check.exe check --combined-report \
  --face A --edition <版> --issue <kỳ> \
  --proof-file <mặt A> --companion-proof <mặt B> \
  --list-file <List mới 1> --list-file <List mới 2> … \
  --provided-list-required --list-db --debug-json --lang <vi|ja>
```

- **Chỉ có tờ rơi, không có List mới:** bỏ mọi `--list-file`, giữ `--list-db` và `--issue <kỳ>`.
- Chỉ có một mặt: `check` thường cho mặt đó (không `--combined-report`, không `--companion-proof`), vẫn thêm
  `--list-db`. Riêng bản `最終` và `印刷用` (người dùng chốt 2026-10-20/21, `印刷用` từ 2026-10-27): 版 chỉ có một mặt mà có
  file mặt kia của 版 khác cùng kỳ, cùng giai đoạn (`最終` với `最終`, `印刷用` với `印刷用`) → kiểm như một cặp A+B thường: **một** lần `--combined-report`, mặt A là `--proof-file`
  (`--face A`, `--edition` là 版 mặt A), mặt B là `--companion-proof`; báo cáo mang tên ghép `版A・版B`, không chạy
  chiều ngược, không kiểm riêng 版 đã vào cặp; chọn mặt ghép như mục “Mặt và 版” của
  PROMPT-flyer-business-check.md; không cảnh báo, không ghi chú.
- **Chưa có List đã lưu của kỳ** và không đính kèm List nào → chương trình dừng với `INVALID_INPUT` ("Chưa có List đã
  lưu cho kỳ …"). Báo người dùng gửi List của kỳ; không tự lấy List kỳ khác.
- **Chưa có List đã lưu của kỳ** nhưng có List đính kèm → chương trình vẫn chạy với **chỉ** các file đính kèm và lưu chúng;
  dòng 「List đã lưu theo kỳ」 có cảnh báo ⚠ "kỳ này CHƯA có List đã lưu". Khi đó **bắt buộc** nói rõ với người dùng ngay
  đầu câu trả lời: kết quả chỉ dựa trên các file vừa gửi; nếu đó chỉ là bản sửa/bổ sung thì ① / ④ không đáng tin — cần
  gửi đủ List của kỳ một lần (lần sau chỉ cần file mới). Không tự dựng lại List đã lưu từ kho (`--import-store`) khi
  người dùng không yêu cầu.
- Mọi tham số khác (`--ai-review`, `--flyer-stores`, thư mục job, ngôn ngữ) giữ nguyên như prompt chính. Lần chạy lại
  với `--ai-review` cũng phải có `--list-db` và cùng các `--list-file` như lần đầu. Nếu `ai-review.json` báo
  `finding_id` không có trong báo cáo (List đã lưu của kỳ vừa được job khác bổ sung giữa hai lần chạy) → chạy lại
  Stage 6 trên báo cáo mới, không ghép kết luận cũ.

## 4. Đọc và báo kết quả

- Đầu báo cáo Markdown có dòng **「List đã lưu theo kỳ (list-db)」**: số file và số sản phẩm đã lưu trước lần này
  (không tính file đính kèm), các file lấy từ List đã lưu, file bị file mới cùng lượt in thay, file đính kèm thiếu trang
  bị bỏ vì đã có file đủ trang, file không lưu, và các cảnh báo ⚠ (kỳ chưa có List đã lưu; kỳ từng có file thiếu trang
  không lưu được). JSON nội bộ có `stats.list_db` (đủ chi tiết, gồm `empty_db`, `kept_over_partial`, `rejected_before`,
  kết quả lưu `saved.added` / `saved.replaced` / `saved.skipped`). Có ⚠ thì nêu nguyên văn trong câu trả lời chat.
- Dòng `List đối chiếu` liệt kê **mọi** file List đã dùng (đã lưu + mới).
- Trong câu trả lời chat, ngay trước mục ①, ghi một dòng nguồn List, ví dụ:
  `List: 1 file mới (1104号YO202610131200) + 5 file đã lưu (YO202609281200…YO202610011200) → 122 SP`.
  Có file bị thay hoặc không lưu → nêu rõ tên file và lý do.
- `COMPLETE` nghĩa là đã đối chiếu hết hai chiều với **tập List đã gộp**; không có nghĩa kỳ đó đã về đủ mọi lượt in.

## 5. Quản lý List đã lưu (chỉ khi người dùng yêu cầu)

```
FLYER_CHECK_STORE=<repo>/.flyer-check/store <repo>/rust/flyer-check/target/release/flyer-check.exe list-db --issue <kỳ>          # xem các file đã lưu
FLYER_CHECK_STORE=<repo>/.flyer-check/store <repo>/rust/flyer-check/target/release/flyer-check.exe list-db --issue <kỳ> --json   # xem dạng JSON
FLYER_CHECK_STORE=<repo>/.flyer-check/store <repo>/rust/flyer-check/target/release/flyer-check.exe list-db --issue <kỳ> --remove <tên file|sha256>   # gỡ file nạp nhầm
```

Kho (`FLYER_CHECK_STORE`) phải là đúng kho của lệnh `check`. Chỉ gỡ file khi người dùng yêu cầu rõ (ví dụ đã nạp nhầm
file kỳ khác, file in lỗi); file đã gỡ không tự lưu lại khi được đính kèm lần sau. Không xóa cả file `<kỳ>.json`.
`list-db --issue <kỳ> --import-store` (dựng List đã lưu từ mọi List đã nạp vào kho) chỉ chạy khi người dùng yêu cầu rõ.

## 6. Liên quan

- Prompt kiểm tra thường (`PROMPT-flyer-business-check.md`) **vẫn chỉ dùng List đính kèm**, nhưng mỗi lần kiểm có
  List thì chương trình cũng lưu các file List đủ trang vào `list-db/<kỳ>.json` để prompt này dùng sau.
- Muốn kiểm **chỉ với List đính kèm**, không gộp List đã lưu → dùng prompt thường (không có `--list-db`).
