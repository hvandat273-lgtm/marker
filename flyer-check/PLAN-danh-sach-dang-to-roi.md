# Chức năng mới 「掲載商品リスト」: chia List theo bản và theo ngày

Trạng thái: **đã chốt đủ, CHƯA code** — chờ lệnh bắt đầu. Ngày: 2026-10-26.

**Nguyên tắc (người dùng chốt 2026-10-26):** chức năng mới **không lấy luật của hệ thống kiểm tờ rơi**. Chỉ làm theo 3 nguồn:
1. file yêu cầu `チラシ掲載商品リスト解析機能_要件.xlsx`;
2. ghi chú bổ sung của khách;
3. các điểm người dùng đã chốt.

Chỗ yêu cầu không nói thì đọc theo nghĩa **đơn giản nhất của chữ**, ghi rõ là "cách đọc", không thêm luật mới. Chức năng chỉ đọc List, không đọc tờ rơi.

Bản phân tích trước (có luật mượn từ hệ thống kiểm) cất ở `tmp\list_alloc_analysis\PLAN-ban-cu-20261026.md`.

## 1. Người dùng dùng thế nào

- Thêm 1 mục ở thanh bên của web-ui (vi: "Danh sách đăng tờ rơi", ja: 「掲載商品リスト」), giống "Scheduled / Library" của ChatGPT. Ai cần thì bấm vào.
- Các bước:
  1. **Đính kèm các file List PDF của một 号** (sửa 2026-10-27, R8). 号 lấy từ tên file (「1121号YO….pdf」); tên file không có 号 thì gõ 号. Mỗi lượt chỉ tính trên các file đính kèm lượt đó, không dùng List đã lưu; không còn bước chọn 号 đã lưu.
  2. **Bấm Chạy.**
  3. **Xem kết quả trên màn hình.** Mỗi bản một tab; trong tab có các mục ■ 1日目 → ■ 2日目 → ■ 通し → ■ 削除. Dòng 変更 tô màu nhạt.
  4. **Tải Excel**, bố cục theo file mẫu.
- Không dùng AI. Luồng kiểm tờ rơi không đổi.

## 2. Luật (chỉ từ yêu cầu, ghi chú khách và người dùng chốt)

| # | Luật | Nguồn |
|---|---|---|
| R1 | 3 bản: 日常版 (gồm 3 cửa hàng IY), 郊外小型版, 毎日来店型版 | Yêu cầu mục 2 |
| R2 | Bản nào gồm cửa hàng nào: dùng **bảng cửa hàng đang có trong hệ thống** (`store-editions.json`): 日常版 = 68 cửa hàng 日常型版 + 3 IY (505 洋光台, 508 桂台, 588 新田); 郊外小型版 21; 毎日来店型版 11 | Ghi chú khách ③; người dùng chốt 2026-10-26 |
| R3 | Mã thuộc một bản khi cửa hàng của bản đó **còn bán** mã (ô không tô xám trên lưới List) | Cách đọc R2 |
| R4 | Nhận diện mã bằng **リスト番号**, không bằng 商品名 | Ghi chú khách ① |
| R5 | Luôn lấy **số mới nhất** (bản List mới nhất) | Yêu cầu mục 1; ghi chú ② |
| R6 | Số **xuất hiện đầu tiên** trong 原稿 của 号 là **追加**, kể cả khi bắt đầu từ 01/02. Các số sau đó là **変更** | Yêu cầu mục 5; ghi chú ② |
| R7 | Mỗi 号 tách riêng, không đọc dữ liệu 号 khác | Ghi chú khách |
| R8 | **(Sửa 2026-10-27, thay đoạn dưới)** Mỗi lượt **chỉ tính trên các file List đính kèm lượt đó**; không đọc, không ghi List đã lưu (kể cả kho riêng). 号 lấy từ tên file; file của 号 khác / trùng nội dung trong cùng lượt thì không dùng và báo. Bỏ nút 「Chọn 号」. Lịch sử giữ kết quả từng lượt. Người dùng: "k lấy kết quả cũ, chỉ lấy kết quả của file đã add vào". — *Bản cũ (bỏ):* **Kho riêng, tách hẳn hệ thống kiểm tờ rơi:** chức năng chỉ đọc dữ liệu trong các file List người dùng thêm vào và lưu vào kho riêng của nó (`<dataDir>\list-alloc\store`). Không đọc, không ghi List đã lưu của hệ thống kiểm. Cách cập nhật khi thêm List giống chức năng hiện có (cùng lượt in YO thì file sau thay file trước, file thiếu trang không lưu, file mới thì cộng thêm), nhưng trên kho riêng | Yêu cầu mục 4; người dùng chốt 2026-10-27 |
| R9 | **(Sửa 2026-10-27)** Mỗi giá trị ô 日替 là **một mục riêng**, ghi đúng như List: 1日目, 2日目, 3日目, 4日目, 1,2日目, 3,4日目, 1,2,3日目…; **trống → 通し**. Không gộp (3日目 không về 1日目). Thứ tự mục: theo ngày đầu rồi số ngày (1日目 → 1,2日目 → 1,2,3日目 → 2日目 → 3日目 → 3,4日目 → 4日目), 通し cuối, rồi 削除. Chỉ hiện mục có dòng; 通し luôn có | Yêu cầu mục 3; người dùng chốt lại 2026-10-27 (thay luật gộp 2026-10-26) |
| R10 | ~~1,2日目, 1,2,3日目, 1,2,3,4日目 → 通し~~ — bỏ, thay bằng R9 mới | Người dùng 2026-10-27 |
| R11 | 日付 trống luôn là 通し, kể cả khi 部門テーマ có ghi ngày | Người dùng chốt |
| R12 | **削除** chỉ gồm: ① số mới bị X 取消; ② lưới cửa hàng tô xám hết. Gom ở cuối mỗi bản, kèm **元の掲載日** | Yêu cầu mục 5, 7; người dùng chốt |
| R13 | Dòng 削除 lấy 商品名, 金額, 元の掲載日 của số cuối còn hiệu lực. Mã mà số đầu đã là 取消 thì không hiện (chưa từng có để "biến mất") | Cách đọc 「更新で消えた商品」 |
| R14 | 変更内容 chỉ ở dòng 変更; dòng 追加 để trống | Yêu cầu mục 6 |
| R15 | Cách ghi: 「項目：旧→新」, **chỉ mục có đổi**, nhiều mục nối bằng 「／」 | Yêu cầu mục 6 |
| R16 | Mục được so: **商品名, 金額, 掲載日**, đúng các mục có trong bảng và trong mẫu. Dòng 変更 mà 3 mục này không đổi: 変更内容 để trống, vẫn tô màu | Cách đọc yêu cầu mục 6 + mẫu |
| R17 | So với **số ngay trước** (00→01: 01 so với 00; 01→02: 02 so với 01) | Cách đọc ví dụ yêu cầu mục 5 |
| R18 | Đổi ngày: dòng nằm ở mục ngày mới, ghi 「掲載日：旧→新」, không còn ở mục cũ | Yêu cầu mục 6 |
| R19 | Màu dòng, có **chú thích màu** (凡例) ở dòng 2 mỗi sheet: **追加 = xanh lá nhạt `E2EFDA`**, **変更 = vàng nhạt `FFF2CC`** (như mẫu), **削除 = xám nhạt `F2F2F2`** (như mẫu). Màn hình dùng cùng màu và cùng chú thích | Yêu cầu mục 6; người dùng chốt 2026-10-26 |
| R20 | Mỗi bản xuất riêng. Thứ tự mục: 1日目 → 2日目 → 通し → 削除 | Yêu cầu mục 7 |
| R21 | Cột: `リスト番号 / 追加/変更 / 商品名 / 金額 / 変更内容`. Mục 削除: `リスト番号 / 商品名 / 金額 / 元の掲載日` | Yêu cầu mục 7; mẫu |
| R22b | **(2026-10-27, người dùng: 「áp dụng quy luật lấy giá ở hệ thống cũ」)** List có dấu nhóm dưới mã cửa hàng (①Ａ hoặc ①) và bảng 差替え価格 (①店のみ…): 金額 của mỗi bản = giá của nhóm có **nhiều cửa hàng của bản còn bán nhất** (không dấu = 売価), ghi 「348円（①店のみ）」; nhiều nhóm bằng số cửa hàng mà khác giá → 「価格未確定（同数グループ）：…」. 変更内容 so 金額 theo giá của bản. Mục 変更内容 thêm 「実施店：追加 …、削除 …」 (cửa hàng của bản) | Người dùng 2026-10-27 |
| R22 | 金額: ghi **売価 của List** như mẫu (「398円」). List không có một số tiền duy nhất (nhiều mức giá, %引…) thì ghi đúng chữ giá của List | Cách đọc mẫu |
| R23 | Trong một mục: xếp theo リスト番号 | Cách đọc mẫu (mẫu xếp tăng dần) |
| R24 | Kết quả ra **màn hình** và **file Excel**. Excel theo đúng template của khách, **bỏ sheet đầu 「要件」**: 3 sheet 「出力_日常版」「出力_郊外小型版」「出力_毎日来店型版」, giữ font, màu tiêu đề mục, độ rộng cột, cố định khung như mẫu. Dòng 2: chú thích màu (R19) + thông tin 号 / List mới nhất / giờ xuất (thay câu 「※出力イメージです…」 của mẫu). File mẫu đã dựng: `tmp\list_alloc_analysis\template\掲載商品リスト_テンプレート案.xlsx` | Người dùng chốt 2026-10-26 |
| R25 | **Mọi tài khoản** đều được dùng chức năng và tải List mới lên | Người dùng chốt 2026-10-26 |
| R26 | **Đọc nguyên dữ liệu List:** không áp các luật của hệ thống cũ lúc đọc (bỏ 6 cửa hàng đã xoá vĩnh viễn; tô xám 203 cho hàng 酒 513). Hệ thống kiểm tờ rơi vẫn giữ các luật này | Người dùng chốt 2026-10-27 |

**Đã bỏ** (là luật của hệ thống kiểm hoặc do mình tự thêm), không đưa vào chức năng mới:
- ngưỡng ≥2 cửa hàng;
- cửa hàng đã xoá, loại trừ, giới hạn IY3 của hệ thống kiểm;
- chọn giá theo nhóm ①Ａ/②Ａ/③Ａ;
- thêm giá có thuế;
- tiền tố 30-/31-;
- khung "Cần xem";
- cảnh báo thiếu List / 前回出力枝番;
- lọc dòng thông báo;
- so 産地 / 規格 / ô 「変更内容」 của List;
- 削除 do mất cửa hàng của riêng một bản.

Một điểm kỹ thuật bắt buộc, **không phải luật**: kỳ 1121 có 2 List (食 và 住) dùng trùng リスト番号, ví dụ 0001 ワイン / 0001 カセットガスストーブ. Hai mã này được giữ thành 2 dòng riêng, không gộp; hiển thị vẫn đúng như List.

## 3. Cách làm

```
Trình duyệt: trang 掲載商品リスト (đính kèm List PDF · 号 từ tên file · Chạy · xem · tải Excel)
   ▼
Server web-ui: list-alloc.mjs (nhận file đính kèm, gọi exe, trả kết quả / Excel; không liệt kê 号, không có kho List)
   ▼
flyer-check.exe list-alloc --issue <号> --list-file … --output-dir … --json
   ├─ chỉ đọc các file --list-file (đọc thô, R26); không đọc / ghi List đã lưu (R8, sửa 2026-10-27)
   ├─ bỏ file 号 khác / trùng nội dung / đọc lỗi / không có trang List (báo trong result.json `inputs`)
   ├─ tính theo R1–R23 trên bản ghi của các file được dùng + bảng cửa hàng theo bản
   └─ ghi kết quả (JSON cho màn hình) + file Excel
```

- **Phần dùng lại từ hệ thống hiện có** chỉ là phần yêu cầu cho phép: đọc PDF List, bảng cửa hàng theo bản (R2). Không lưu List theo kỳ (R8, sửa 2026-10-27). Phần tính toán viết mới, không dùng luật kiểm tờ rơi.
- **Excel:**
  - 1 file, mỗi bản 1 sheet như file mẫu.
  - Mỗi sheet: tiêu đề 「【日常版（IY3店舗含む）】」…, các mục ■, tên cột.
  - Màu và độ rộng cột theo mẫu; dòng 変更 màu như mẫu.
- **Màn hình:** trang mới trong web-ui, tab theo bản, bảng giống Excel, nút tải Excel.
- **An toàn:**
  - Gọi exe trực tiếp, không qua shell.
  - Lưu file tải lên bằng tên an toàn.
  - 号 chỉ nhận chữ số.

## 4. Điểm cần chốt trước khi code

Đã chốt hết (2026-10-26):
- R10: nhiều ngày → 通し;
- R2: dùng bảng cửa hàng đang có;
- R25: mọi tài khoản được tải List.

## 5. Công sức (ước tính)

| Phần | Ngày |
|---|---|
| Tính toán (exe) | 1–1,5 |
| Excel theo mẫu | 1 |
| Lệnh exe + lưu List | 0,5 |
| Server web-ui | 0,5 |
| Màn hình | 1 |
| Thử trên List thật (1114, 1121, 1123…) + đối chiếu tay | 1 |
| **Tổng** | **khoảng 5** |
