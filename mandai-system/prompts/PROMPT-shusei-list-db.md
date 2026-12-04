# Kiểm tờ rơi 万代 với List đã lưu theo tuần

Bản tiếng Nhật: [PROMPT-修正リスト蓄積チェック.md](PROMPT-修正リスト蓄積チェック.md)

Prompt này dùng khi 修正リスト của một tuần **không về đủ một lần**: lần đầu có ラフリスト, các lần sau chỉ có bản sửa mới
(ラフ戻し, 初版(案)戻し, 校了戻し…), hoặc người dùng **chỉ gửi tờ rơi**. Chương trình đã lưu mọi 修正リスト của tuần từ các
lần kiểm trước (kho List theo tuần, xem **Lịch sử List** ở thanh bên, nhóm 万代); lần kiểm này dùng **List đã lưu + 修正リスト
mới đính kèm** (người dùng 2026-11-17, như "Kiểm tờ rơi với List đã lưu theo kỳ" của hệ York).

**Mọi luật kiểm tra còn lại làm đúng như `PROMPT-shusei-check.md`** (bản tiếng Nhật: `PROMPT-修正リストチェック.md`):
phân loại file, mặt, bản, ngôn ngữ, Stage 0–7, AI kiểm chứng Stage 6, `ai-review.json`, báo cáo chat. Đọc prompt đó trước.
Prompt này chỉ thay **nguồn List** và thêm các luật dưới đây.

## Cách sử dụng

Mở màn hình **"Kiểm tra tờ rơi 万代"**, đính kèm tờ rơi 表 / ウラ và 修正リスト **mới** (nếu có), chọn chức năng
**"Kiểm tờ rơi với List đã lưu theo tuần"** rồi gửi.

## 1. Tuần và List đã lưu

- **Tuần** lấy từ đầu 修正リスト đính kèm (`2026年36W-A` → `2026-36w`) hoặc, khi không đính kèm 修正リスト, từ tên tờ rơi
  (`A_36w_AB_AA_o.pdf` → tuần 36, năm mới nhất trong kho có tuần đó). Các 修正リスト đính kèm phải cùng tuần; lệch tuần →
  `INVALID_INPUT`, dừng.
- **List cần kiểm**: List ghi trên tên tờ rơi (`_AB_` → List A và B) cộng List của các 修正リスト đính kèm. Không cần đính kèm
  lại List đã lưu.
- Chương trình chỉ đọc kho của **đúng** tuần đó, không bao giờ dùng List của tuần khác.

## 2. Luật dựng List hiện hành

| Trường hợp | Xử lý |
|---|---|
| ラフリスト (List đầy đủ, không có 「（差分のみ）」) | Là **gốc** của List; có nhiều ラフリスト cùng List thì bản SP lớn nhất là gốc, bản cũ "đã bị thay" |
| 修正リスト 「差分のみ」 có 比較SP = SP hiện hành | **Áp** theo mã SIMA: ○ thêm dòng, △ thay dòng bằng vế **mới** của ô `cũ⇒mới`, × xoá dòng. SP hiện hành lên SP của file |
| 比較SP ≠ SP hiện hành (thiếu bản sửa ở giữa) | **Vẫn áp** theo thứ tự SP (người dùng chốt 2026-11-19), trạng thái "Đã áp" kèm ghi chú khoảng SP thiếu. Báo cáo ghi "⚠ … 間の修正リストがないまま適用". Nạp bản ở giữa sau thì tự xếp lại, hết cảnh báo |
| Chưa có ラフリスト của List | Bản sửa **chờ** (không có gốc để áp) |
| Bản sửa có SP ≤ SP của gốc | Hết hiệu lực ("đã bị thay") |
| Cùng List + cùng SP, file khác | File **nạp sau thay** file trước (mục "File bị file nạp sau thay") |
| File trùng file đã lưu (cùng sha256) | Bỏ qua, không lưu lại |
| File đã gỡ được đính kèm lại | **Không tự lưu lại**; báo cáo ghi "đã được gỡ khỏi kho" |

Chương trình tự áp các luật này; **AI không tự áp tay, không tự sửa kho** (`D:\mandai-system\store`).

**List chỉ đến từ chương trình** (kho theo tuần + 修正リスト đính kèm lượt này). Không dùng List, mã, giá, số dòng hay kết luận nhớ
từ lượt trước trong hội thoại, từ bộ nhớ (memory) của Claude, hay từ báo cáo cũ trong project / thư mục `結果`; không tự mở PDF
trong kho. Không ghi ghi chú về List / tuần vào bộ nhớ.

## 3. Lệnh chạy chuẩn

Giống lệnh chuẩn của `PROMPT-shusei-check.md` nhưng **không có `--attached-only`**:

```
"D:/mandai-system/target/release/shusei-check.exe" --list-file "<修正リスト mới 1.pdf>" --list-file "<修正リスト mới 2.pdf>" --proof-file "<tờ rơi 表.pdf>" --proof-file "<tờ rơi ウラ.pdf>" --edition <大型|小型> --lang <vi|ja> --json
```

- **Chỉ có tờ rơi, không có 修正リスト mới:** bỏ mọi `--list-file`.
- Mỗi 修正リスト đính kèm một `--list-file`, không bỏ bớt file nào. Không tự thêm `--attached-only`, `--no-list-db`, `--week`.
- **Kho chưa có List của tuần** và không đính kèm 修正リスト → `INVALID_INPUT` ("Chưa có List đã lưu cho tuần …"). Báo người
  dùng gửi ラフリスト của tuần; không tự lấy List tuần khác.
- **Kho chưa có ラフリスト của một List** mà tờ rơi dùng (vd List B) → vẫn chạy với các List có đủ; báo cáo ghi "⚠ Chưa có List B
  trong kho" (`list_db.missing_tags`), `run_status` = `PARTIAL`. Nói rõ ngay đầu câu trả lời: hàng của List B chưa được đối
  chiếu, cần gửi ラフリスト B một lần.
- Lần chạy lại `--ai-review` dùng **đúng lệnh lần đầu**; chương trình tự dựng lại đúng các List của lần đầu (ghi trong
  `内部データ\list-db-used.json`), nên `finding_id` không đổi. Nếu List đã lưu đã đổi (có file bị gỡ giữa hai lần chạy), báo cáo
  ghi "List đã lưu của tuần đã đổi so với lần chạy đầu" → chạy lại Stage 6 trên báo cáo mới, không ghép kết luận cũ.

## 4. Đọc và báo kết quả

- Đầu báo cáo có từng List với các bước đã áp (`ラフ SP4 (776 dòng) → SP8 (○16 △79 ×2) → … → hiện hành 793 dòng`) và dòng
  **"List lưu theo tuần 36w (2026-36w): lưu mới …, thay …, đã có sẵn …"**. JSON nội bộ: `stats.list_db`. Có ⚠ thì nêu nguyên văn
  trong câu trả lời chat.
- Trong câu trả lời chat, ngay trước mục ①, ghi một dòng nguồn List, ví dụ:
  `List: 1 file mới (36w_A_校了戻し_修正リスト_1020) + 9 file đã lưu → A SP19 793 dòng, B SP18 660 dòng`.
  Có file chờ, bị thay, đã gỡ hoặc áp khi thiếu bản ở giữa (`gaps`) → nêu rõ tên file và lý do / khoảng SP thiếu.
- `COMPLETE` nghĩa là đã đối chiếu hết hai chiều với List hiện hành đã dựng; không có nghĩa tuần đó đã về đủ mọi bản sửa.

## 5. Quản lý List đã lưu (chỉ khi người dùng yêu cầu)

```
"D:/mandai-system/target/release/shusei-check.exe" --list-db-show --week 36w                              # xem các file đã lưu (JSON)
"D:/mandai-system/target/release/shusei-check.exe" --list-db-remove "<tên file|sha256>" --week 36w        # gỡ file nạp nhầm
```

Chỉ gỡ file khi người dùng yêu cầu rõ (vd nạp nhầm file tuần khác, file lỗi); file đã gỡ không tự lưu lại khi được đính kèm lần
sau. Không xoá file trong `D:\mandai-system\store`.

## 6. Liên quan

- Chức năng **"Kiểm tờ rơi với 修正リスト"** (`PROMPT-shusei-check.md`) **chỉ dùng 修正リスト đính kèm** (`--attached-only`),
  nhưng cũng lưu chúng vào kho để prompt này dùng sau.
