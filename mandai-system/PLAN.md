# Chức năng mới 「修正リストチェック」: kiểm tờ rơi 万代 với 修正リスト (SIMA)

Trạng thái: **giai đoạn 1 đã code và chạy trên 38ｗA**, chờ người dùng review. Chưa nối vào web. Ngày: 2026-11-11.

**Nguyên tắc:**
1. **Hệ riêng, thư mục riêng** `D:\mandai-system` (người dùng chốt 2026-11-11): exe riêng, kết quả riêng. Chỉ
   **đọc** `D:\flyer-check` (thư viện Rust qua `path`, vendor, Java, JAR ODL); không sửa file nào ở đó.
2. **Không lấy luật nghiệp vụ của hệ kiểm tờ rơi hiện tại** (広告実施店, `store-editions.json`, lưới cửa hàng,
   登録ポジ, 日目 của 販促商品リスト). Luật chỉ từ 3 nguồn:
   1. chính 修正リスト (cột, chú thích chân trang);
   2. `万代チラシマニュアル 1.pdf`, qua `D:\Mandai\mandai-flyer-ai\rules\*.yaml` có ghi trang;
   3. các điểm người dùng chốt.
   Chỗ không nguồn nào nói thì đọc theo nghĩa đơn giản nhất, ghi là "cách đọc".
3. Không gọi Python: web chỉ chạy exe, máy khách không có Python.

## 1. Kết quả đo trên bộ 38ｗA

Bộ mẫu `D:\Mandai\38ｗA\`: List `38w_A_ラフリスト_1020.pdf` (66 trang, 831 dòng), tờ rơi `A_38w_A_AA_o.pdf` (表),
`A_38w_A_AA_u.pdf` (ウラ). Bản AA là **bản ラフ giữa chừng** (còn nhiều ô 「未」), không phải đáp án đã duyệt.

| Hạng mục | Kết quả |
|---|---|
| Đọc List bằng ODL | 66/66 trang, mỗi trang 1 bảng 33 cột. 831/831 dòng trùng parser đối chứng của `mandai-flyer-ai` ở mọi trường dùng tới |
| Phạm vi 大型 | 表 55 dòng, ウラ 155 dòng, 非掲載 621 |
| **Chạy thuận** (表 + ウラ) | 表: khớp 52/55, 3 dòng mã 23 (10%引) báo 🟡 lệch mặt (List ghi 表, tờ rơi in ở ウラ, khung `11日・12日 2日間`). ウラ: khớp 154/155, 1 dòng 🟡 cần xem (`除菌ジョイコンパクト緑茶の香り`). **Không có 🔴** |
| **Thử ngược 1** (tờ rơi ウラ khai là 表) | 38 dòng 🔴 thiếu, 96 lệch mặt; khớp phụ không khớp nhầm dòng nào |
| **Thử ngược 2** (tờ rơi 表 khai là ウラ) | 146 dòng 🔴 thiếu, **2 dòng 🔴 sai giá** (アーモンドチョコレート 198 vs ô 238); khớp phụ không khớp nhầm dòng nào |
| Thời gian | khoảng 25 giây cho List + 2 mặt (lần đầu; ODL có cache) |

Ba điều đo được quyết định cách khớp:
- **Giá 本体 cỡ lớn không có trong lớp chữ PDF** (là nét vẽ): `798`, `399` không đọc được; chỉ giá 税込 có số lẻ
  (`861.84円`) là chữ.
- Ô 「各」 in tên chung một lần: `X(A・B・C)` (có khi X và danh sách vị ở **hai khối chữ khác nhau**), dạng liệt kê
  không ngoặc (`豚肉 ・ローススライス ・ローステキ・カツ用`), hoặc chỉ phần đầu tên + `(各種)`
  (`ホワイトバスサイズ（各種）`, `クラシエ いち髪（つめかえ用）（各種）`).
- Grouping ID **không** xác định ô: 3 vị 職人の珈琲 có 3 Grouping ID khác nhau mà in chung một ô. まとめ表示名 trống.

## 2. Người dùng dùng thế nào

Hiện tại: chạy exe (xem `README.md`). Khi nối web (mục 5): chọn prompt "Kiểm tờ rơi với 修正リスト" trong chat,
đính kèm List + tờ rơi, AI chạy exe và giải thích kết quả.

## 3. Luật

| # | Luật | Nguồn |
|---|---|---|
| S1 | Chỉ dòng **非掲載 ≠ 1** phải đăng | List; manual tr.1 |
| S2 | Dòng **×** (削除) không phải đăng | Chú thích chân trang List |
| S3 | Mã kỳ bán **08** không đăng | Manual tr.1 |
| S4 | Bản 大型 dùng cột 大型, 小型 dùng cột 小型. Ô 販売期間 của bản đó trống / gạch chéo → không thuộc bản | Header List; cách đọc |
| S5 | Mặt theo cột **表裏** của bản: 1 = 表, 2 = ウラ | Đo 143 dòng (mandai-flyer-ai) |
| S6 | Ô 「各」: khớp khi (a) tên đầy đủ nằm liền trong chữ trang sau khi tách `X(A・B)` (X lấy 1 hoặc 2 từ trước ngoặc), hoặc (b) một dòng của ô là phần đầu tên (≥ 60% phần đầu, sau khi bỏ hãng đứng trước) và ô là 各種 (có `各種` trong khối / khối cùng hàng sát cạnh) hoặc 6 ký tự tiếp theo của tên nằm ở khối ngay cạnh. Cả hai đều cần giá ngay cạnh ô. Khung giảm giá chỉ khớp bằng (a) | Manual tr.3, 5–6; **cách đọc** (đo trên 38ｗA, ngưỡng chỉnh theo hai phép thử ngược) |
| S6b | Bằng chứng tên của reconcile phải chứa phần đầu ≥ 60% tên, một vị, hoặc phần đầu + phần sau của tên; **không tính** khi tên chỉ nằm trong ghi chú `※…を除く` | **Cách đọc** (38ｗA: `※ファンタグレープ1.5Lを除く` dưới ô ファンタオレンジ) |
| S7 | Giá xác nhận khi thấy **đúng giá 税込 của List** (so theo giá trị, kể cả số lẻ: `1080.00` = `1,080`) hoặc `<本体>円` trong vùng ±150pt quanh ô. Reconcile báo kiểm chéo giá thất bại mà không thấy cả hai → 🔴 sai giá | **Cách đọc** (本体 là nét vẽ, mục 1) |
| S8 | Phải đăng ở mặt này mà không thấy → 🔴 thiếu | Đối chiếu 2 chiều |
| S9 | Dòng 非掲載 / × / 08 / không thuộc bản xuất hiện trên tờ rơi → 🔴; trùng tên với dòng phải đăng và ô đã thuộc dòng đó → bỏ qua, không thì 🟡 | Đối chiếu 2 chiều; ca むぎ茶 2L / 1ケース |
| S10 | Có trên tờ rơi nhưng ở mặt khác với 表裏 → 🟡 lệch mặt, không tính thiếu. Cần đưa cả 2 mặt | Người dùng chốt: cảnh báo |
| S11 | Ô 「未」 (`農産 未`, `<tên> 未`) liệt kê riêng 🔵. Dòng thiếu mà khớp tên với ô `<tên> 未`, hoặc ô 未 chung của đúng ngành (`日配 未` ↔ 部門 日配) → 🔵 chưa đặt hàng | Bản ラフ 38W; cách đọc |
| S11b | Khung tên gộp còn 「未」: khung chỉ in tên gộp (まとめ表示名, `おいしく果実ヨーグルト（各種）`), không in tên riêng của mã, và trong khung còn nhãn 「未」 (ngay trên tên, hoặc bên phải tên cùng hàng) → mọi mã phải đăng của cùng Grouping vào ① kèm `Có ô 「未」 giữ chỗ … (khung 「…」 chỉ in tên gộp…)`; không ② / ⑤. Khung tên gộp không có 「未」 khớp như thường (`check.rs`: `collective_only`, `holder_above`) | Người dùng chốt 2026-11-18 (36ｗA: ヨーグルト, 消臭力, マスク, ピザガーデン) |
| S11c | Nhiều List: mọi dòng ① ghi ở cột mặt mã đó ở từng List — đăng ở mặt nào / không đăng (lý do; `merge` bỏ dòng không đăng và ghi `ShuseiRow.split`) / đăng ở dòng khác / không có mã: `表, ウラ（リストA：表に掲載／リストB：非掲載=1）`, `…（リストA：記載なし／リストB：ウラに掲載）` (`business.rs`: `list_presence` → `expected.list_presence`, `note_lists` gọi sau cùng trong `main.rs`). List chỉ là bản 「差分のみ」 chưa dựng đủ thì không kết luận "không có". Chỉ hiển thị: không đổi mục, không đổi số đếm; dòng ②–⑤ và job một List không ghi chú | Người dùng 2026-11-18 (36ｗ A+B: ダブルワイヤーマスク 0003103820 / 0003103860; "ghi rõ có ở mặt nào và không đưa lên tờ rơi ở mặt nào") |
| S16 | **Nghiệp vụ từng mục ưu tiên cao nhất**: ① = List có, tờ rơi không có; ⑤ = List có **và** tờ rơi có (đúng giá). Luật phụ (セールスコピー, 「未」, khung tên gộp) không được đi ngược | Người dùng chốt 2026-11-25 |
| S17 | **セールスコピー**: báo cáo in `セールスコピー:` cho mọi dòng có dữ liệu. Dòng còn ở ① sau AI mà List có セールスコピー → ② (`hint.moved_by=sales_copy`); AI kết luận chưa có trên tờ rơi (`agree`/`unsure`) → tình trạng cố định 「Cùng セールスコピー 「X」 với …, nhưng sản phẩm này chưa được đưa vào tờ rơi」 (tính theo đúng chữ セールスコピー), chi tiết AI ở dòng `AI kiểm chứng`; kết luận khác → tình trạng = câu AI. Ô giá dùng chung (菓子パン厳選8品) có ảnh bao bì của chính sản phẩm + đúng giá → `verified_match` → ⑤, cột AI giữ tên ô. Bảng chat ① giữ 6 cột cũ (không cột AI / セールスコピー); cột セールスコピー chỉ ở ②–⑤ | Người dùng chốt 2026-11-25 (`src\business.rs`, `src\sales_copy.rs`) |
| S11d | Ngoại lệ S11b: セールスコピー chứa 「まとめ」 (`※チラシ紙面<各種＞まとめる`) → khung tên gộp đúng tên + đúng giá là **khớp (⑤)** dù còn 「商品 未」 (`check.rs` `copy_says_collective`). Khung tên gộp không có セールスコピー này vẫn theo S11b (①) | Người dùng chốt 2026-11-25 |
| S11e | Khung tên gộp còn 「未」 (S11b) mà **tên khung đúng まとめ表示名/チラシ của List** (vd ピザガーデン（各種）) → dòng còn ở ① sau AI chuyển **②** cho người kiểm xác nhận (`hint.moved_by=matome_frame`, tình trạng cố định 「Tờ rơi chỉ in khung 「…」 (đúng まとめ表示名 「…」 của List), chưa in tên riêng sản phẩm này; khung còn ô 「商品 未」」); không ⑤, không ①. Nhóm chỉ còn một mã phải đăng (khớp tên không ra khung): tìm thẳng khối chứa まとめ表示名 + giá của dòng + 「未」 (`check.rs` `matome_frame`) | Người dùng chốt 2026-11-25 ("mục 2 để người check xác nhận lại"; `src\business.rs` `matome_frame_to_review`) |
| S11f | Ngoại lệ của S11e (chỉ ở prompt, không đổi chương trình): khung tên gộp còn 「未」 mà trong khung có **ảnh bao bì của chính mã đó** và giá 本体 đúng List (vd 36ｗ 表 khung 「おいしく果実ヨーグルト（各種）」 có ảnh vị マスカット＆アロエ = 0001996080) → AI ghi `disagree` + `verified_match` + `flyer_prices` + `found_faces` → chương trình đưa lên **⑤**. Mỗi ảnh chỉ xác nhận một mã; khung không có ảnh của mã / ảnh mờ → AI `unsure` → ở ② như S11e | Người dùng chốt 2026-11-25 ("List có và tờ rơi có thì ⑤"; `prompts\PROMPT-shusei-check.md` + `PROMPT-修正リストチェック.md` Stage 4, Bước 3 mục 2, Bước 4, Bước 5) |
| S7b | AI đọc giá **trong chính ô của sản phẩm**, không lấy giá ô bên cạnh dù trùng giá List (36w ウラ 国産若鶏モモ角切り 128円 cạnh 純吟鶏モモ肉 118円); `text` ghi giá kèm tên ô. Chỉ prompt — chương trình vẫn tìm giá ±150pt (S7) | Người dùng chốt 2026-11-25 (cách 2) |
| S12 | Giá 0 và tên có 全品 / %引 / 割引 → khung giảm giá, không kiểm giá | List 38W |
| S12b | Sản phẩm thường (không phải khung giảm giá S12) mà List ghi giá 本体 0 / trống: khớp tên trên tờ rơi → luôn ② `List ghi giá 0円 nên không đối chiếu được giá` (không ⑤; AI không chuyển được sang ⑤ vì không có giá List). `business.rs`: `list_price_zero` | Người dùng 2026-11-18 (36ｗA: モナ王クランキー 0001663560, List 0円, tờ rơi 98円均一; AI lúc ⑤ lúc ②) |
| — | Chữ hiển thị: dòng Claude chuyển về ⑤ (`moved_to_clean`) ghi câu AI là `AI xác nhận: …` / `AI確認：…`, **không** ghi mục chương trình xếp ban đầu (người dùng 2026-11-25 bỏ ghi chú 「(chương trình ban đầu xếp …)」 ở mọi bảng) | Người dùng 2026-11-18 (đọc 「不同意」 ở ⑤ thành "có lỗi", hỏi hai lần; nói "sửa") |
| — | Kho List theo tuần: bản sửa 「差分のみ」 có 比較SP ≠ SP hiện hành (thiếu / chồng bản ở giữa) **vẫn áp** theo thứ tự 今回 SP, trạng thái `applied` + `status_note` khoảng SP thiếu, cảnh báo đầu báo cáo 「⚠ 間の修正リストがないまま適用」 (giữ cả sau lần chạy lại `--ai-review`); nạp bản ở giữa sau thì chuỗi tự xếp lại. Chỉ còn chờ khi chưa có ラフリスト (`list_db.rs`: `Status::Gap`, `gap_note`) | Người dùng 2026-11-19 (34ｗB: ラフ SP4 + 修正リスト01 SP8→12, thiếu SP4→8, 01 bị chờ; nói "bỏ quy tắc, cho phép nạp không thứ tự sp") |
| — | Chức năng kiểm thường (`--attached-only`) mà chỉ đính kèm bản sửa 「差分のみ」 của một List (không có ラフリスト): **lấy ラフリスト của List đó từ kho tuần** (cùng các bản sửa đã áp có SP mới ≤ 比較 SP nhỏ nhất của bản đính kèm) làm nền rồi áp các bản sửa đính kèm; báo cáo ghi 「リスト A: … 週別保存リストの … を土台に使用」 (`stats.list_db.borrowed`), không phải cảnh báo. Kho cũng không có ラフリスト → vẫn `INVALID_INPUT` (`list_db.rs` `borrow_base`) | Người dùng 2026-11-26 (36w: đính kèm A/B ラフ戻し_修正リスト_1013 bị `INVALID_INPUT`; "các bản list này vẫn được check chứ, tôi có ràng buộc gì đâu") |
| — | Ghi chú nhiều List ở cột mặt của ① (`expected.list_presence`, `business.rs` `list_presence`): List đòi đăng ghi **giá trị cột 非掲載** — 「リストA：非掲載=空欄」 / "List A: 非掲載 trống" — thay cho 「リストA：ウラに掲載」 / "đăng ở ウラ". Chỉ đổi câu chữ: không đổi mục, không đổi số đếm; 2 prompt kiểm thường đổi ví dụ theo | Người dùng 2026-11-26 ("in ở mặt sau là sao"; "không sửa thay đổi kết quả, chỉ thay lời kết luận đó"; "báo cáo sẽ ra 非掲載 trống với 非掲載 = 1 chứ không có đăng ở mặt sau") |
| — | Ghi chú nhiều List (tiếp): List đòi đăng (cột 非掲載 trống) ghi **「掲載」 / "có đăng"** thay cho 「非掲載=空欄」; List ghi 非掲載=1 → **「掲載・非掲載=1」 / "có đăng, 非掲載=1"** (×削除, 08, ngoài bản giữ nguyên); 記載なし giữ nguyên. Chỉ đổi câu chữ (job 10: 59 dòng đổi chữ, số mục giữ nguyên); 2 prompt kiểm thường đổi ví dụ theo | Người dùng 2026-11-26 ("khi nào có 非掲載=1 thì mới hiển thị"; "Nếu một List ghi 1: リストA：thêm có đưa lên và 非掲載=1") |
| — | Mặt tờ rơi từ tên file: thêm chữ `omo` = 表, `ura` = ウラ (cả chữ, tách bằng `_`/`-`/khoảng trắng; có cả hai thì không đoán) — `scope.rs` `Side::from_file_name`; 2 prompt kiểm thường: tên như vậy thì không hỏi, không `--side`, không chép/đổi tên. Kết quả đối chiếu giữ nguyên (1c91fa2f, 03a35e62, 87b21ad6 so với chạy `--side`/đổi tên: báo cáo giống hệt) | Người dùng 2026-12-01 ("lấy theo câu trả lời của người dùng trong đoạn chat này": 「omo」 = 表 ở chat 87b21ad6) |
| — | **②-1 「各」表記の確認** (`kaku.rs`), theo tờ 「バラ組注意点」 (「各」の修正): ô in chung ≥2 dòng List (cùng GroupingID, cùng giá, chung chữ giá trong cùng khung ô `build_cells`): dòng 「お1人様…限り」 phải có 各 (「…複数の場合は必ず「各」イレル」); dung tích in gộp phải có 各 (「容量をまとめた場合 必ず「各」イレル」); **ô có dấu bó** (よりどり N本 + giá 1本 in nhỏ) thì giá bó **không được có 各** (「このマークが入る場合 必ず「各」トル」) → báo thừa; ô nhóm thường thì giá 本体 / 税込 phải có 各. `1玉`/`1コ`… là đơn vị giá, không phải dung tích. Ô một sản phẩm, ô không tìm được khung thì không xét. Chỉ báo (bảng riêng sau ②, JSON `kaku_warnings`, tóm tắt `kaku_warnings`), không đổi mục ①–⑤. Bản đầu (sáng 2026-12-01) làm ngược ở ô bó, sửa chiều; kiểm bằng ảnh 128 ô nhóm của 5 bộ tờ rơi: chương trình khớp cả 128 | Người dùng 2026-12-01 ("các cảnh báo sẽ vào mục 2.2"; "đọc lại yêu cầu này cả ảnh lẫn chữ") 2026-12-02: không lấy giá nằm hẳn bên trái tên (36w B C/D ウラ: アクロン 「本体398円」 sát trái tên ハミング → báo nhầm), 113 ô cũ không đổi. |
| — | Đọc 修正リスト từ mẩu chữ (`chunk_rows`): toạ độ x của cột lấy từ **cùng bảng với nhãn header** (`parse.rs` `table_cols`), không lấy của trang đầu. Trang ODL tách ô giá thành 2 cột (34 cột thay vì 33: 36w_A_ラフ戻し_修正リスト_1013 trang 9; 34w_B_初版(案)戻し_修正リスト01_1005 trang 14, 15) trước đây lệch một cột từ 税区分 trở đi: 非掲載=1 bị đọc thành 税区分=1 → dòng không đăng thành "phải đăng" → ① sai. Hai cột kề nhau cùng trường gộp thành một khoảng x | Người dùng 2026-11-26 (job 1027 表ウラ 大型 `…20261126_06`: "tại sao mấy sản phẩm này cột đánh 1 có nghĩa là bỏ mà vẫn xuất hiện trên báo cáo" → đồng ý áp bản sửa) |
| S13 | (Giai đoạn 2) Kỳ bán ↔ khối ngày trên tờ rơi (01/02/03/13/23/09) | Manual tr.1, 11–12; `rules/period_codes.yaml` |
| S14 | (Giai đoạn 2) Còn sót chữ nội bộ: `《…》`, `（…CP）`, `・初日・初日`, `KEY nnnnnn`, `【商品名変更】`… | Manual tr.6–7; `rules/text_rules.yaml` |
| S15 | (Giai đoạn 2) Khung 10%引 mã 23 không được có `本体価格よりレジにて` | Manual tr.12 |

## 3b. Nghiệp vụ giống hệ kiểm tờ rơi (người dùng chốt 2026-11-11)

"Nghiệp vụ kiểm tra phải giống như nghiệp vụ hệ thống check tờ rơi":
- Báo cáo theo đúng bố cục `render_text` của flyer-check: đầu báo cáo (Kết luận / Mức độ đã kiểm / Thời gian chạy),
  Tóm tắt cho người phụ trách, bảng Hạng mục / Số lượng, Chú thích màu, Manifest, **① 掲載漏れ 🟠 / ② 要確認 🟡 /
  ③ 画像未配置 🖼️ / ④ 誤掲載・重複掲載 🔴 / ⑤ 問題なし 🟢**, dòng tổng hợp AI cuối ①④⑤, mục tham khảo. Nhãn dùng chung
  lấy thẳng từ bảng nhãn của flyer-check.
- Dòng là `flyer_check::models::Finding` (mã `not_on_flyer`, `uncertain_match`, `gray_block`, `not_applicable_to_job`,
  `not_in_active_list`, `matched_on_flyer`), `finding_id` ổn định `<O|R|M|E|C>-<10 hex>`.
- **Vòng AI kiểm chứng giống hệt:** `ai-review.json` → chạy lại `--ai-review` (ghi vào lại thư mục của file), chuyển mục bằng
  chính `flyer_check::report::apply_ai_review`; stdout có `ai_review.missing` / `unknown_finding_ids`.
- Kết luận cũ → mục: thiếu → ①; giá sai / chưa xác nhận giá / tên chưa chắc / lệch mặt / trùng tên dòng không đăng → ②;
  khối xám trong ô đã khớp → ③; dòng không đăng có trên tờ rơi / hàng giống sản phẩm không có trong List → ④; khớp → ⑤;
  ô 「未」, khối chữ không phải sản phẩm, dòng không đăng → tham khảo. Dòng thiếu có ô 「未」 khớp vẫn ở ① kèm
  `Phân loại`, AI phải trả `unsure`.
- ③: chỉ khối xám dạng ảnh (gần vuông, ≥ 25pt), lộ ra trên ảnh trang (≥ 60% điểm ảnh xám) và tâm nằm trong ô đã khớp.
  38ｗA: bóng đổ / viền banner `mandai pay` từng bị nhận nhầm.
- Mã thoát như `check`: 0 OK, 1 FAIL, 2 REVIEW_REQUIRED / PARTIAL, 3 INVALID_INPUT.
- Prompt vi/ja viết lại theo khung §1–§10, Stage 0–7, Bước AI 1–6 và mục E của `PROMPT-flyer-business-check.md`.

## 3c. Màn hình riêng (người dùng chốt 2026-11-11)

"Nên tạo 1 màn hình khác không dùng chung với màn hình nghiệp vụ hệ thống check tờ rơi": mục riêng trên thanh bên
(`#/shusei`, `#/shusei/c/<id>`), lịch sử hội thoại riêng (hội thoại `kind: 'shusei'`), chỉ hiện prompt có `screen: 'shusei'`;
màn hình chat cũ không thấy hội thoại / prompt 修正リスト. Hội thoại `shusei` không tự gắn project theo 号. Đã làm trên bản
sao 3940 (`tmp\webui-test\web-ui`), chưa áp production.

## 4. Cách làm (đã code)

- Đọc List: ODL (`-f json --export-text-chunks`), lấy bảng theo nhãn header của trang; header trang
  (折込 → `1110`, SP, kỳ) từ text chunks phía trên bảng.
- Đọc tờ rơi và đối chiếu: `parse_proof`, `inventory_from_text_blocks`, `reconcile` của flyer-check (chỉ gọi).
  `records` là các dòng phải đăng ở mặt đó, `all_records` là cả List, nên chiều ngược phân loại được 非掲載 / mặt kia.
  Không dùng cửa hàng, ngày, nhóm giá.
- Khớp phụ S6 / S6b / S7 và phân loại S8–S12 trong `src\check.rs`. Hai mặt cùng chạy thì dòng thiếu ở mặt này
  được tìm ở mặt kia (S10).
- Báo cáo riêng (`src\report.rs`): Markdown vi/ja, JSON, ảnh cắt. Không dùng báo cáo của hệ kiểm tờ rơi
  (gắn chặt với 販促商品リスト).
- AI kiểm chứng chạy song song (người dùng chốt 2026-11-25, sau job 37 phút): sau lượt chạy đầu, AI chính chạy
  `tools\ai_tools.py prepare` (chia ⑤ thành 3 phần theo vị trí, giữ nhóm Grouping / セールスコピー chung một phần; ảnh ghép 6 ô
  có nhãn List + mũi tên chỉ ô; `other-1` = dòng `not_on_flyer`, `other-2` = ② ④ còn lại), gọi 5 AI phụ trong một lượt
  (`prompts\AGENT-shusei-clean.md`, `AGENT-shusei-other.md`; AI phụ đọc prompt chính nên luật giống hệt), rồi
  `ai_tools.py merge` → `ai-review.json` và chạy lại exe. Cần python + PyMuPDF + Pillow trên máy chủ. Luật kiểm không đổi.

## 5. Còn lại / cần chốt

1. **Review kết quả 38ｗA** (`D:\mandai-system\結果\…`), đặc biệt các cách đọc S6, S6b, S7, S11.
2. **Nối vào web chat** (người dùng chọn 2026-11-11): **đã làm và thử trên server thử 3940**, chưa áp production 3939.
   - Prompt nằm ở `D:\mandai-system\prompts\` (vi + ja), web đọc qua khoá cấu hình mới `promptDirs`; cặp vi↔ja qua
     `promptPairs`; preset như các prompt khác.
   - Kết quả ở `D:\mandai-system\結果\修正リスト_<折込>_…` (không bắt đầu bằng `<số>号` để web không tự gắn vào
     project 号 của IY); web phục vụ qua khoá `resultDirs` và dòng `出力先:`.
   - Sửa `web-ui/server/src`: `paths.mjs` (promptDirs / resultDirs, phục vụ file), `prompts.mjs` (đọc thêm thư mục,
     `@` đường dẫn tuyệt đối, promptPairs), `access.mjs` (prompt mở được ở chế độ nhiều người dùng), `jobs.mjs`
     (`shusei-check.exe` xếp chung khoá exe, cấm chạy nền), `runner.mjs` (tự cho phép lệnh `shusei-check`, ghi trong
     resultDirs); test mới trong `server/test/jobs.test.mjs`.
   - Thử end-to-end trên 3940 (tài khoản thử `shusei-test`, Opus 5.5 effort medium, bộ 38ｗA): vi 81 giây,
     ja 50 giây; AI nhận đúng file, chạy exe, mở ảnh cắt, trả lời đúng bố cục A–D; xác nhận 3 dòng lệch mặt, nhận
     định ⑦ `除菌ジョイ…緑茶の香り` là báo nhầm của chương trình (đúng).
   - Còn lại: chép 5 file server + `config.json` sang `D:\flyer-check\web-ui` và khởi động lại server 3939.
3. **Bộ mẫu thêm**: ít nhất 1 bộ **校了** (hoặc AA vòng cuối) kèm List đúng SP; bản 小型 nếu có.
4. Giai đoạn 2: S13–S15.
