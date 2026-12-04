# Kế hoạch: sửa lỗi đọc nhầm sản phẩm và kết luận sai (chỉ mặt A + B)

Trạng thái: **kế hoạch, CHƯA sửa code**, chờ người dùng duyệt.
Ngày: 2026-10-11.

Ghi chú 2026-10-26: lệnh `golden-export` / `golden-check` của exe đã bỏ (cùng PDF đánh dấu lỗi). Bộ đáp án và cổng hồi quy ở bước 0 là công cụ Python riêng, không dùng hai lệnh này.

Phạm vi:
- Chỉ mặt A và mặt B.
- Trang `欄外` là kết quả khách hàng đưa. Không đọc, không đưa vào chương trình, không dùng trong bản sửa nào (người dùng chốt 2026-10-11).

Dữ liệu kiểm: `C:\Users\Admin\Downloads\1114\1114`, 4 lần chạy thật: 日常型 検01, 日常型 検02, 毎日来店型, 郊外小型.

Hồ sơ điều tra: `D:\flyer-check\tmp\audit_1114\`:
- kết quả chấm từng dòng;
- bản sửa thử trong `exp\<cụm>\`;
- phản biện trong `exp\phanbien-<cụm>\`.

## 0. Trả lời ngắn

### Bản sửa ネスレ日本 ngày 2026-10-09 đã triệt để chưa?

**Chưa.**

- Bản sửa chữa đúng gốc của chính lỗi đó. Máy đọc ô メーカー của List thành chữ của form (「■店のみ」, 「内容」), nên không biết 「ネスレ日本」 trên tờ rơi là hãng của mã đã khớp. 6 dòng lỗi đó đã hết.
- Cùng triệu chứng vẫn có thể quay lại theo hai đường:
  1. List dạng mới đặt một chữ khác của form vào chỗ ô メーカー. Máy lại đọc sai mà không có cảnh báo nào (sửa ở bước 4, A-MAKER).
  2. Luật "Codex nói là mảnh chữ của List nhưng khác ý máy thì đẩy sang ②" vẫn còn. Dòng hãng nào không được gộp vì một lý do khác vẫn thành ② vô ích (sửa ở bước 2D).
- Đó mới là 6 trong 48 dòng sai của kỳ 1114.

### Có đảm bảo lỗi không quay lại không?

Không ai hứa được 100%, vì mỗi kỳ tờ rơi và List lại có kiểu in mới. Kế hoạch này đảm bảo bốn điều:

1. **Sửa tận gốc kèm test lỗi giả.** Mỗi kiểu lỗi đã biết được sửa tận gốc. Test dùng các lỗi giả: giá sai, mất ô, thiếu biến thể, ô bên cạnh trùng giá. Kết quả phải là ② hoặc ①, không bao giờ ⑤.
2. **Cổng kiểm trước khi cài.** Có bộ đáp án chuẩn và cổng kiểm hồi quy chạy trên 25 bộ dữ liệu thật (kỳ 0815–1114). Exe mới làm sai một kết luận đang đúng, hoặc làm mất một cảnh báo, thì không được cài.
3. **Cảnh báo thay vì im lặng.** Khi máy đọc không chắc (List đọc lệch ô, tầng chữ hỏng, giá chưa kiểm được), đầu báo cáo hiện cảnh báo.
4. **Đáp án lớn dần.** Mỗi kỳ mới chỉ rà các dòng thay đổi rồi nạp vào bộ đáp án.

## 1. Kết quả kiểm toán kỳ 1114 (A + B)

Có 606 dòng kết luận trong 4 lần chạy. Mỗi dòng được chấm bằng cách đối chiếu PDF thật. Mỗi dòng "sai" được hai người kiểm độc lập xem lại: một người xem tài liệu, một người xem luật.
- 31/48 dòng sai: cả hai người kiểm đều đồng ý.
- 17 dòng: một người không đồng ý. Gồm 15 dòng tranh chấp luật, N139 và S073.

| Kết quả | Số dòng |
|---|---|
| Không sai: đúng, hoặc nhiễu theo thiết kế (87 dòng: ghi chú, tiêu đề, nhãn ô ¥000…). Gồm cả 36 dòng ① của hàng chỉ in trên 欄外, đúng theo phạm vi A + B | 558 |
| **Sai** | **48** |

48 dòng sai chia thành ba nhóm:

| Nhóm | Số dòng | Dòng |
|---|---|---|
| Đã hết nhờ bản sửa 2026-10-09 (dòng hãng) | 6 | N014, N015, M012, M013, S021, S022 |
| **Lỗi code** | **27** | 8 cơ chế, xem bảng dưới |
| Tranh chấp luật: nhãn ô chờ ¥000 có tên hàng cụ thể. Đúng theo luật đã chốt 2026-09-23; đổi hay không do người dùng quyết (Q1) | 15 | N048, N049, N050, N052, N060, N077, N078, N080, S028, S048, S050, S053, S056, S057, S059 |

Ghi chú: lúc đầu S073 bị xếp vào nhóm tranh chấp luật. Điều tra cho thấy đó là lỗi code (mục 1C), nên đã chuyển sang nhóm lỗi code.

**Lỗi nằm ở lớp nào.**
- 22 trong 27 dòng sai từ bước chương trình đọc chữ và ghép tên/giá, trước khi AI xem.
- 5 dòng do Codex ghép mờ hoặc gắn nhãn sai.
- Ít nhất 14 dòng Claude (AI kiểm chứng) đã nói đúng nhưng ý kiến không được dùng: N016, M014, N053, N057, N059, M050, N082, S051, S024, S025, N025, N026, M018, M016.

### 8 cơ chế lỗi (27 dòng)

| # | Cơ chế (nói dễ hiểu) | Dòng | Bước sửa |
|---|---|---|---|
| 1 | Máy đọc sót bảng 複数売価 của List, coi như "List không có giá", nên không kiểm giá. **Đã bỏ sót một lỗi thật:** tờ rơi 郊外 thiếu giá 2人前 mà vẫn ⑤ | S101 (N020, M018 cũng dính phần này) | 1A |
| 2 | Chữ giá trên tờ rơi đọc vỡ: chữ viền kép (¥690 thành 「¥¥6 69 90 0」) và huy hiệu 20%引 tách khối | S024, S025, N025, N026 | 1B |
| 3 | Giá chờ ¥000 gán sai ô: bỏ qua ¥000 của chính sản phẩm vì giá thật của ô bên cạnh "gần hơn" (S073), hoặc ngược lại lấy ¥000 của nhãn chờ bên cạnh (N020, M018) | S073, N020, M018 | 1C |
| 4 | Chữ in ở lề trên trang (版名, 色校, ngày…) bị kiểm như nội dung | N053 | 1D |
| 5 | Tên in tách "tiền tố chung + ●biến thể" (北海道加工 太っ腹 / ●たらこ ●明太子) không ghép được | N018, M016, N064, M022, M054 | 2A |
| 6 | Khớp chỉ theo phần đầu tên (サッポロ = bia サッポロ クラシック) cộng giá của ô bên cạnh; mặt khớp sai che mặt khớp đúng | N021, N139 | 2B |
| 7 | Khối xám ③ gán theo một đường viền trang trí nên mang tên sản phẩm của ô bên dưới | N087, M071 | 2C |
| 8 | Lớp Codex/AI: ghép mờ một mảnh chữ với mã đã có ô riêng hoặc đã bị loại; nhãn đúng của AI không được dùng; số liệu ① bị trừ hai lần | N016, M014, N059, M050, N082, M066, S058, N057, S051 (*) | 2D |

(*) M066 và S058 gồm hai phần:
- Phần lỗi code là gợi ý nhầm mã 0029-00, sửa ở 2D.
- Nhãn cuối phụ thuộc Q1. Người chấm muốn dummy_text, còn luật hiện hành cho unknown_product. Hai dòng này chỉ tính là "đã sửa" nếu Q1 giữ luật hiện hành.

Khi đo các bản sửa thử trên 15 job của 5 kỳ, còn thấy cùng loại lỗi ở kỳ khác:
- 1107 郊外 0177-00 柿: chữ viền kép. Đây là điểm N3 khách hàng báo ngày 2026-10-05.
- 1031 日常 0291-00: ① sai, do tên tách tiền tố.
- 1107 郊外 0144-00: ① sai, do tên tách tiền tố.
- 1024 郊外: một khối xám không tên. Một khối xám khác (中村屋 肉まん) đang mang nhầm mã 0108-00, đúng ra là 0107-00.

### Gốc chung của nhiều cơ chế

Giá, huy hiệu % và ô ¥000 được tìm trong một **vùng rộng quanh chữ tên**:
- vùng cơ bản rộng 100–160pt sang ngang, −125/+135pt theo chiều dọc;
- khi chưa đủ giá, vùng còn nới thêm ±140/±70pt;
- dòng kiểm chéo "±30pt" đo quanh chính vùng đã nới đó, nên gần như luôn "pass". Lớp kiểm này không độc lập.

Hậu quả: chỉ cần ô bên cạnh in trùng giá List là lỗi bị che. Cơ chế 1, 2, 3, 5, 6 đều dính gốc này (bước 3).

## 2. Lỗi ẩn: máy ra ⑤ (xanh) trong khi tờ rơi có lỗi

Đây là phần nguy hiểm nhất: báo cáo nói "đúng" nên không ai xem. Các trường hợp đã tái hiện bằng dữ liệu chỉnh sửa (bản sao, không đụng PDF gốc), hoặc đã gặp thật:

| # | Tình huống | Hiện nay | Bằng chứng | Bước đóng lỗ |
|---|---|---|---|---|
| H1 | Ô sản phẩm in sai giá, ô bên cạnh in đúng giá List | ⑤ | サッポロ: mặt B in sai 389/420, exe hiện hành vẫn ⑤ vì lấy giá ô 玉ねぎ ở mặt A. 太っ腹: ô in ¥1,100, ô cạnh ¥1,000; exe hiện hành ra ① (vì tên tách), nhưng bản thử 2A chưa có chốt ra ⑤. Vì vậy 2A bắt buộc kiểm giá vùng hẹp | 3 (gốc), 2A, 2B |
| H2 | Tờ rơi chỉ còn phần đầu tên (サッポロ…, カリフォルニア産…), ô thật bị xoá | ⑤ (98 điểm) | サッポロ: xoá ô mặt B, exe hiện hành vẫn ⑤ | 2B (đường "khớp phần đầu tên" và đường "nâng khớp yếu dưới 80 điểm"); 3 |
| H3 | Sản phẩm in ở cả hai mặt, mỗi mặt có giá riêng trong ô, một mặt sai giá | ⑤ (mặt đúng che mặt sai) | Suy từ code gộp hai mặt (apply_companion), chưa tái hiện riêng | Chỉ đóng nếu Q8 chọn ②. Cần thêm luật gộp mặt mới ở 2B |
| H4 | Máy đọc sót giá 複数売価 của List nên coi là không có giá, không kiểm | ⑤ | **S101, lỗi thật kỳ 1114** | 1A, 4 |
| H5 | Ô của sản phẩm còn ¥000 (List chưa có giá) nhưng bị bỏ qua vì giá ô bên cạnh gần hơn | ⑤ | **S073, lỗi thật kỳ 1114** | 1C, 3 |
| H6 | Kiểm chéo giá ghi "pass quanh ô (±30pt)" nhưng đo quanh vùng đã nới, nên luôn pass | ghi "pass" sai | mọi dòng ⑤ | 3 |
| H7 | Tầng chữ PDF hỏng: 88 dòng ① sai mà báo cáo vẫn ghi 全項目を確認済み | không cảnh báo | 1104 高解像度 (⑤ chỉ 2/104) | 4 |

## 3. Nguyên tắc chung cho mọi bản sửa

1. **Nghi ngờ thì ②, không ⑤.** Bản sửa chỉ được đưa một dòng lên ⑤ khi tên VÀ giá nằm trong đúng ô của sản phẩm đó.
2. **Mỗi bước là một lần sửa riêng.** Sao lưu, build, so cũ/mới, người dùng duyệt, rồi mới cài, theo luật phạm vi chặt. Hoàn tác được từng bước.
3. **So toàn bộ trường của mỗi dòng.** Gồm mục, mã, giá, kiểm chéo, bằng chứng (ô, chữ), finding_id; không chỉ so mục. Mọi thay đổi ngoài dự kiến phải liệt kê để người dùng duyệt.
4. **Test lỗi giả trên dữ liệu thật.** Chỉnh bản sao: đổi giá, xoá ô, xoá biến thể, đổi mức %. Kết quả phải ra ② hoặc ①.
5. **Không đọc, không dùng 欄外.**
6. **Lệnh chạy so sánh.** Store đặt bằng `FLYER_CHECK_STORE=<bản sao>`, hoặc `--store-dir <bản sao>` đặt TRƯỚC `check`. Không dùng `--store` sau `check`, vì đó là mã cửa hàng.
7. **Sửa PROMPT.** Sửa cả bản vi lẫn ja. Sau đó phải build lại exe, vì Codex đọc PROMPT nhúng sẵn trong exe. Chạy lại có Codex trên 4 job 1114 (kiểm credit trước).

Lưu ý số liệu: vài thử nghiệm cũ chạy nhầm cờ `--store`:
- 1C: biến thể "and";
- 2D: bản đầu;
- 2C: lần 1;
- 2B: thư mục `out\`.

Phép so cũ/mới vẫn dùng được vì hai bên cùng tham số. Tuy vậy, mỗi bước phải đo lại bằng công cụ của bước 0 trước khi cài.

Store thật đã kiểm ngày 2026-10-11:
- không còn file tạm;
- không file nào trong snapshots/objects/cache đổi sau 2026-10-09 09:00;
- catalog (chỉ để ghi ra, không dùng để kết luận) đã dựng lại, sao lưu ở `backup\20261011a_khoi-phuc-catalog`.

## 4. Các bước

### Bước 0. Lưới an toàn (làm trước, không đổi kết luận nào)

**0.1 Bộ đáp án chuẩn v3.** Nguyên mẫu ở `exp\chong-tai-phat\lan2\golden_v3\`: 863 mục cho 4 lần chạy (n01 240, n02 237, m01 221, s01 165).

Mỗi mục gồm:
- khoá (mã List; hoặc vị trí trên tờ rơi: mặt, trang, ô ±25pt, chữ);
- các kết luận chấp nhận được;
- cờ tranh chấp;
- kết quả máy lúc khoá đáp án;
- SHA của tờ rơi/List;
- phiên bản luật.

Phải làm thêm:
- **Theo phán quyết A + B:** 45 mục đánh dấu "cần 欄外" đổi đáp án thành ①. Xoá hẳn trường `requires_input`.
- **Khoá đáp án không phụ thuộc snapshot:** dùng SHA của PDF tờ rơi/List cộng mã List. Không dùng `snapshot_id`, vì bước 1A và A-MAKER bắt buộc đổi `PARSER_CACHE_VERSION`, làm `snapshot_id` đổi theo. Nếu khoá theo snapshot, cổng sẽ vô hiệu đúng lúc rủi ro nhất.
- **So đủ thuộc tính:** kết quả của mỗi mục phải gồm kiểm chéo giá, nhãn giá và **ô đã khớp** (mặt, trang, ô ±25pt). Khớp sang ô khác thì tính là sai. Hiện nay đáp án ⑤ chỉ ghi "⑤", nên lỗi khớp nhầm ô (kiểu サッポロ) không bị bắt.
- **Thêm bộ ngoài 1114:** 1104 高解像度 (tầng chữ hỏng) và 0815 (một mặt).

**0.2 Cổng hồi quy.** Luật R1–R5, kèm các sửa sau phản biện:

| Luật | Điều kiện | Kết quả |
|---|---|---|
| R1 | đúng → sai | CHẶN |
| R2 | đáp án là mục cảnh báo (①②③④) mà mới ra ⑤ hoặc mất dòng | CHẶN |
| R3 | sai → đúng | chỉ cho qua nếu nằm trong phạm vi đã duyệt |
| R4 | sai → sai kiểu khác | CẢNH BÁO, phải ghi lý do |
| R5 | MỌI khoá (kể cả khoá đã có đáp án) đổi bất kỳ thuộc tính nào: ①②③④ → ⑤, mất dòng, kiểm chéo pass → unchecked/fail | CHẶN nếu ngoài phạm vi |

- R5 dùng khoá khớp mềm ±25pt, không dùng lưới 20pt. Lưới 20pt báo động nhầm khi khung dịch nhẹ.
- Phạm vi khai theo từng dòng (khoá → kết luận mới mong đợi). Dòng nào đi ①②③④ → ⑤ phải được người dùng xác nhận từng dòng.
- Bộ nào bắt buộc có đáp án thì phải khai báo. Thiếu đáp án, hoặc lệch SHA PDF / danh sách cửa hàng: cổng báo **KHÔNG ĐẠT** kèm lý do. Không được lặng lẽ bỏ qua, cũng không được dừng giữa chừng.
- **Bước đổi parser List** (1A, A-MAKER): chạy thêm bảng so bản ghi List cũ/mới trên toàn bộ kho bản ghi (như phép so 2212 bản ghi đã làm), để người dùng duyệt từng trường đổi. Sau đó cổng chạy với snapshot mới, vẫn giữ đáp án cũ.
- Bộ đột biến kiểm chính cái cổng (M1–M9, P1–P4) phải đúng kỳ vọng: P1–P3 bị chặn trên cả bộ có và không có đáp án; P4 đạt.

**0.3 Công cụ chạy hồi quy.** `exp\chong-tai-phat\tools\regress.py` + `manifest.py`, chạy 25 bộ dữ liệu thật (0815–1114):
- Codex tắt, chạy tuần tự.
- Store bản sao qua `FLYER_CHECK_STORE`. Dừng cứng nếu catalog ghi ra ngoài bản sao.
- Sửa lỗi xoá thư mục chỉ-đọc; tự lấy `flyer-stores.json` của job thật.
- So toàn bộ trường: bằng chứng, chữ trích, finding_id, lời báo, mismatched_fields, hint.
- **Gỡ mọi phần dính 欄外 khỏi công cụ chính thức** (theo phán quyết A + B):
  - `manifest.py` không gom, không băm, không lưu đường dẫn file có 「欄外」.
  - `regress.py` bỏ mọi đường truyền 欄外.
  - Không đưa vào bản chính thức: kiểm F2 của `anomaly_flyer.py`, `ranngai_probe.py`, phần OVERRIDE của `golden_v2.py`.
  - Kiểm cứng: dòng lệnh exe hoặc danh sách bộ có đường dẫn chứa 「欄外」 thì dừng kèm lý do. Có test cho kiểm này.

Công: khoảng 2,5–3 ngày. Cần chốt Q12.

### Bước 1A. Bảng 複数売価 của List bị đọc sót [ưu tiên cao nhất: đã bỏ sót một lỗi thật]

**Dòng sửa được:**
- S101 (郊外 0092-01): tờ rơi thiếu giá 2人前 2,750/2,970 mà máy vẫn ⑤.
- N020, M018 (0073-01): ② sai.

**Vì sao sai:**
- Bảng 複数売価 trong List có nhãn dòng dạng 「４個　１パック」, 「１人前　１パック」, 「S 1パック」, 「1切」.
- Máy chỉ nhận nhãn đứng một mình kiểu 「4個」. Đếm thấy ít nhãn hơn số giá thì máy bỏ cả bảng.
- Bản ghi vì thế thành "List không có giá", không kiểm giá nữa, chỉ khớp tên là ⑤.
- Quét 2212 bản ghi List (kỳ 1003–1114): 30 bản ghi / 23 mã bị như vậy.

**Gốc trong code:**
- `list_parser/fields.rs:50`: STACKED_QTY_RE neo trọn dòng.
- `fields.rs:139`: bỏ cả bảng.
- `reconcile.rs:2474`: price_crosscheck "unchecked".
- `reconcile.rs:2614`: điều kiện giữ ② chỉ bật khi List có giá.

**Bản thử:** `exp\fukusu_baika\fukusu_baika-new2.patch`.
- Đọc nhãn dòng là đúng `count` dòng trước cột giá.
- Bỏ qua ô 円 khi số ô bằng số bậc giá.
- Nhãn hiển thị cho bậc không có số lượng.
- Chặn "List có giá mà máy chưa đọc được" thì ②.
- Đổi PARSER_CACHE_VERSION.

**Chốt an toàn bắt buộc (sau phản biện):**
- Nhãn dòng chứa 「店のみ」 hoặc ①–⑳ thì không bao giờ đọc thành 複数売価. Nếu không, trang giá nhóm sẽ đè lên luật giá theo nhóm cửa hàng ①Ａ/②Ａ/③Ａ.
- Chặn "chưa đọc được" phải tổng quát. Điều kiện: List không có giá kiểm được, trang có nhãn 複数売価 (tìm kiếm, cho phép dính chữ), và có số tiền bất kỳ giữa ô 売価 và chữ 差替え. Khi đó ra ② "List có giá nhưng máy chưa đọc được". Đo lại trên 2212 bản ghi, giải thích từng ca mới.
- Kiểm chéo của giá nhiều bậc chỉ ghi "pass" khi MỌI bậc đều thấy số. Lý do ② chỉ liệt kê bậc thật sự thiếu (hiện liệt kê cả 1,490 đã thấy).
- **Dò ¥000 của chính ô phải chạy với mọi bản ghi, kể cả khi List đã có giá.** Hiện hàm dò ¥000 chỉ chạy khi List "không có giá". Sau 1A, 23 mã 複数売価 có giá, nên sẽ thoát khỏi bước dò này. Khi đó một bậc in ¥000 trong ô có thể bị che bởi cặp giá trùng của ô bên cạnh, và ra ⑤ im lặng. Quy định: ô của chính sản phẩm có ¥000 thì ②. Làm cùng đợt với 1C(a).
- **Luật cứu "bậc 2人前 in ở ô nhỏ riêng" mặc định KHÔNG làm** (Q5). Luật này lấy cặp giá NGOÀI ô, trái nguyên tắc 1.
  - Đo trên tờ rơi thật: 26% cặp giá ≥500円 có cặp trùng của sản phẩm khác trong vùng 200pt. Ví dụ 1114 郊外 0260-00 có 縞ほっけ cùng giá 1,000/1,080.
  - Không cứu thì 3 mã kỳ cũ (1024 郊外 0046-01, 1031 0126-02, 1107 0009-00) ra ② cho người xem. Chờ bước 3 gán đúng "chủ của giá" rồi mới cứu qua cặp nhãn bậc ↔ giá.
  - Nếu người dùng vẫn muốn cứu ngay, thì phải siết đủ các điều kiện sau:
    - ít nhất một bậc có đủ giá ngay trong ô;
    - cặp giá ngoài ô có nhãn bậc (2人前, 4個, 7切) cách ≤40–60pt;
    - cặp nằm ngoài vùng 140×70pt thì ô nhỏ chứa cặp phải có mảnh tên sản phẩm;
    - bậc không có số lượng không được cứu;
    - vùng tìm khoảng 160×90pt, kẹp trong biên trang.
- Lý do thật làm N020/M018 ra ②: hàm dò ¥000 lấy ¥000 của nhãn chờ 豚丼/天重 bên cạnh. Đọc được giá 複数売価 chưa đủ để hai dòng này lên ⑤. Phần sửa nằm ở 1C(b) hoặc bước 3.

**Test bắt buộc:**
- 1114 郊外 0092-01 ra ②.
- 0260-00 với cặp giá 縞ほっけ ra ②.
- Bậc 1 in sai trong ô, ô bên cạnh có món cùng giá: ra ②.
- Một bậc in ¥000, ô bên cạnh có cặp giá trùng: ra ②.
- Trang giá nhóm ①店のみ không có 円 thì không thành 複数売価.
- Bảng dạng mới mà máy không đọc được (nhãn dính chữ, '(税込1,490)') thì ra ②.
- Nếu Q5 chọn cứu: 1024s, 1031s, 1107n (2人前 in ô riêng) ra ⑤.
- Chạy so trước/sau thêm một lần có Codex bật, vì dữ liệu gửi Codex (multi_prices) đổi.

**Kết quả dự kiến (đo lại sau khi thêm chốt):**
- S101: ⑤ → ②.
- N020, M018: vẫn ② cho tới khi làm 1C(b) hoặc bước 3.
- Mã có 複数売価 ở kỳ khác: nhãn giá và kiểm chéo đổi, từ unchecked thành pass hoặc ②.
- Nếu Q5 = không cứu: 3 mã kỳ cũ nêu trên từ ⑤ thành ②.

Công: khoảng 1 ngày. Cần chốt Q3, Q4, Q5.

### Bước 1B. Chữ giá viền kép và huy hiệu %引 tách khối

**Dòng sửa được:**
- S024 (柿 ¥690);
- N025, N026, S025 (20%引);
- ngoài 1114: 1107 郊外 0177-00 柿 (điểm N3 khách hàng báo 2026-10-05).

**Vì sao sai:**
- Chữ viền kép được vẽ chồng nhiều lớp lệch nhau vài pt, nên máy đọc ra 「¥¥6 69 90 0」, không thấy 690.
- Huy hiệu 20%引 có số 「20」 rất to, còn 「%」 và 「引」 là khối nhỏ riêng nằm lệch ra ngoài vùng ô, nên máy không thấy 「20%」.

**Gốc trong code:**
- `odl/document.rs:160`: chỉ bỏ glyph trùng trong cùng một khối.
- `reconcile.rs:58–59`: PERCENT_RE.
- `reconcile.rs:719`: chỉ lấy chữ có tâm trong vùng.
- `reconcile.rs:751`: chữ khác chen giữa 「20」 và 「%」.

**Bản thử:** `exp\price_split_outline\final.patch`.
- Ghép lớp viền kép, chỉ cho tờ rơi; List không bị ảnh hưởng.
- Nhận huy hiệu % dính sát mép phải của số.

**Chốt an toàn bắt buộc (sau phản biện):**
- Chặn điểm tên ≥80 cho CẢ đường "huy hiệu trong vùng". Không chặn thì một khớp tên yếu (<80) có huy hiệu 20% sẽ bị đẩy lên ⑤.
- Kiểm mâu thuẫn: vùng có huy hiệu % khác giá trị (ô mình 10%引, ô bên 20%) thì không nhận.
- Bắt buộc có 「引」. Không nhận %OFF, %還元, %増量.
- "Chạm vào ô" phải tính bằng hộp chữ tên hoặc ô thật, không bằng vùng đã nới ±100–160pt.
- Khối đã ghép phải cập nhật cả chữ gốc (raw_text).
- Bản thử còn đổi thêm bằng chứng của 1031 郊外 0266-00 và chữ ngày của 1107 (0207/0208/0231). Người dùng duyệt các đổi này, hoặc không cho huy hiệu tham gia xếp hạng ngữ cảnh.

**Test bắt buộc (dữ liệu thật đã chỉnh):** cả ba ca sau phải ra ②:
- huy hiệu 20 đổi thành 30;
- xoá huy hiệu khỏi ●肩;
- ¥690 đổi thành ¥680 (hai lớp lệch số không được ghép thành số sai).

**Test đơn vị bắt buộc:**
- Khớp tên ngược chỉ 40 điểm + huy hiệu 20% trong vùng: không được đưa ① lên ⑤.
- Ô mình in 10%引, ô bên in 20%: ra ②.
- 「%OFF」, 「%還元」, 「%増量」: không nhận.
- Huy hiệu của ô kế bên cách tên khoảng 200pt: không nhận.
- Khoảng trắng được chèn đúng sau khi ghép lớp.
- Các khối lệch số (「¥」, 「¥6」, 「69」, 「80」, 「0」): không ghép ra số sai.

**Kết quả dự kiến (đo lại sau khi thêm chốt):** tối đa 7 dòng ② → ⑤:
- 1114 日常 0278-00, 0279-00 (×2 bản);
- 1114 郊外 0130-00, 0279-00;
- 1107 郊外 0177-00.

Riêng 1114 日常 0279-00 (N026) hiện chỉ được nhận qua vùng lân cận. Khi đã áp chốt "chạm hộp tên/ô thật", dòng này có thể vẫn ở ②. Lý do: huy hiệu in chung cho ●肩 và ●もも, nên chưa đủ chứng cứ thuộc ô ●肩. Nếu vậy thì ghi rõ lý do và cập nhật bảng tổng.

Công: khoảng 1 ngày. Cần chốt Q6.

### Bước 1C. Giá chờ ¥000 của chính sản phẩm bị bỏ qua hoặc lấy nhầm của ô bên cạnh

Bước này tách làm hai phần riêng, mỗi phần cài riêng:
- **1C(a)** chỉ có thể đẩy dòng về ②.
- **1C(b)** có thể đưa dòng lên ⑤, nên mỗi dòng đổi phải được người dùng duyệt (Q17).

**Dòng sửa được:**
- 1C(a): S073 (郊外 0027-01 真がき ¥000 ra ⑤). Đúng ra là ② theo luật 2026-10-03.
- 1C(b): N020, M018 (0073-01 ra ② vì lấy ¥000 của nhãn chờ 豚丼/天重 bên cạnh). Hai dòng này cần cả bước 1A.

**Vì sao sai:**
- Hàm dò ¥000 gom mọi giá thật trong vùng rộng.
- Ở S073, ¥198 của ô ぶり bên trái cách tên 67pt, gần hơn ô ¥000 của chính sản phẩm (108pt), nên ô ¥000 bị bỏ.
- Ở N020/M018 thì ngược lại: lấy ¥000 của nhãn chờ 豚丼/天重 bên cạnh.

**Gốc trong code:** `reconcile.rs:2566` own_price_placeholder (gom giá ở :2573, điều kiện "gần hơn" ở :2590); `reconcile.rs:2604` hold_unconfirmed_prices.

**1C(a): bản thử** `exp\tranh_chap_luat`, biến thể "and". Bỏ một giá thật khi nó nằm hẳn bên trái hoặc phía trên tên VÀ gần tên một sản phẩm khác hơn.

**1C(a): chốt an toàn bắt buộc (sau phản biện):**
- Tập "tên sản phẩm khác" phải gồm cả dòng ②, dòng ④, khối sản phẩm chưa khớp và tên không có điểm neo. Bản thử chỉ lấy dòng đã khớp, nên ô bên cạnh ở ②/④ vẫn che được ¥000 của mình.
- Bỏ test đang "khoá" lỗ hổng này thành hành vi đúng. Thêm test: ô bên cạnh ở ②, ô bên cạnh không có điểm neo.
- Chạy cả biến thể "dir" trên 17 job thật trước khi chọn.
- Đo lại bằng lệnh đúng.
- Cùng đợt với 1A: dò ¥000 của chính ô chạy cả khi List đã có giá (xem 1A).
- Phần (a) chỉ có thể đẩy dòng về ②, không bao giờ lên ⑤.
- Thêm vào PROMPT (dòng ~1011, bản vi + ja) câu ngoại lệ 2026-10-03: ô khớp tên còn ¥000 và List chưa có giá thì ②. Sau đó build lại và chạy lại có Codex.

**1C(b): ¥000 của ô bên cạnh không được tính là của mình.**
- Chốt "ô ¥000 gần tên sản phẩm khác hơn" (closer_other) phải xét MỌI tên sản phẩm trên trang (⑤, ②, ④, chưa khớp), kể cả nhãn chờ như 豚丼/天重. Hiện chốt chỉ xét tên đã khớp.
- Test: ô ¥000 thuộc nhãn chờ bên cạnh không được nhận là ¥000 của mình.
- Phần này có thể đưa dòng ② lên ⑤ (N020, M018). Mỗi dòng đổi phải liệt kê kèm ảnh để người dùng duyệt (Q17). Nếu không duyệt, việc này chờ bước 3.

**Kết quả dự kiến:**
- 1C(a): S073 ⑤ → ②; các job khác không đổi (sẽ đo lại).
- 1C(b), cùng với 1A: N020, M018 ② → ⑤ (đo lại, duyệt từng dòng).

Công: khoảng 0,5–1 ngày. Cần chốt Q17.

### Bước 1D. Chữ in ở lề trên trang bị kiểm như nội dung

**Dòng sửa được:** N053 「共通 日常型」.

**Cách sửa:** chỉ loại khối chữ khi đủ hai điều kiện:
- chạm mép trên trang (y0 ≤ 6pt, y1 ≤ 26pt);
- **và TOÀN BỘ** chữ của khối là token slug: 号, 色校, 再校, 初校, カンプ, tên 版 (日常型版…), A面/B面, 販売金額, cỡ giấy (B3/B4), ngày đúng dạng `2026.10.12`. Không nhận ngày dạng 「11/14(金)」.

Tốt hơn nữa: chỉ loại khi trang có vùng in ngoài trimbox (dải slug nằm ngoài khung cắt).

Các điểm kèm theo:
- Luật ghi lại là `page_margin:top_slug`.
- Báo cáo in chữ của từng khối đã loại để có dấu vết.
- Khối đã loại không đưa vào danh sách hộp lân cận (near_boxes, `inventory.rs:602`). Nếu vẫn đưa vào thì phải đo và nêu thay đổi cách gắn cụm ảnh ở dải trên cùng.

**Vì sao điều kiện chữ phải chặt:**
- Ở 1114 mặt A, nội dung thật bắt đầu ở y = 20pt, chỉ cách đáy slug 2,6pt.
- PDF xuất theo trimbox có thể đặt băng tiêu đề 「本日限り 11/14(金)」 ngay sát mép trên.

**Test:** khối sát mép trên có chữ thường (「本日限り 11/14(金)」 ở y 3–22pt) vẫn được kiểm.

**Gốc trong code:** `flyer/inventory.rs:562`.

Công: 0,25–0,5 ngày. Cần chốt Q16.

### Bước 2A. Tên in tách "tiền tố chung + ●biến thể"

**Dòng sửa được:**
- 1114: N018, M016 (0029-00); N064, M022, M054 (mảnh chữ thành ④ đỏ).
- Ngoài 1114: 1031 日常 0291-00 ① → ⑤; 1107 郊外 0144-00 ① → ②.

**Vì sao sai:**
- Bộ gom chữ mở khối mới ở mỗi dòng bắt đầu bằng ●. 「北海道加工 太っ腹」 và 「●たらこ ●明太子」 vì thế thành hai khối.
- Không ngữ cảnh nào chứa liền 「太っ腹たらこ」, nên điểm tên chỉ 40–50 và mã ra ①.
- Hai khối chữ thì ra ④ "mảnh chữ của 0029-00".

**Gốc trong code:**
- `odl/text.rs:152` (`joined = !bullet && …`);
- `normalize.rs:307` (bí danh tên mở đầu bằng ・);
- `reconcile.rs:84`, `:1170`, `:2021`.

**Bản thử:** `exp\tien-to-chung-futtobara\fix-reconcile.patch` (v3). Chỉ dùng khối ghép làm phương án dự phòng cho mã còn ① sau cả hai chiều, và mọi cụm chữ phải do chính mã giải thích.

**Chốt an toàn bắt buộc (sau phản biện):**
- **Kiểm giá trong vùng hẹp quanh khối ghép** (hộp chữ tên ±40pt), không dùng vùng rộng. Thử phản biện: ô in ¥1,100, ô cạnh in ¥1,000, bản thử vẫn cho ⑤. Thiếu giá trong vùng hẹp thì ②.
- **Chỉ gộp các khối ④ nằm trong hộp chữ của khối ghép.** Không dùng vùng rộng 259×287pt, vì vùng đó hút cả chữ in nhầm ở ô bên cạnh (đã tái hiện).
- **Đủ MỌI biến thể của tên List** (たらこ VÀ 明太子). Thiếu biến thể thì ② "thiếu biến thể X". Đã tái hiện: thiếu ●明太子 mà vẫn ⑤.
- Mã đang chờ ghép cặp 差替え thì bỏ qua, hoặc chạy sau bước ghép cặp.
- **Lý do tên cũ.** Mã đang mang lý do tên cũ (name_decision, rejected_candidate, ví dụ "ô thuộc mã khác") thì khớp qua khối ghép chỉ ra ②, không ⑤. Lý do cũ giữ lại làm ghi chú, không xoá.
- **Kiểm biến thể bằng khớp chính xác** sau chuẩn hoá, không dùng ngưỡng mờ 0,9. Ngưỡng 0,9 cho biến thể dài sai 1 ký tự lọt qua.

**Test bắt buộc:**
- thiếu biến thể;
- biến thể dài sai 1 ký tự: ra ②;
- mã có lý do tên cũ: ra ②;
- ô bên cạnh in nhầm 「明太子」 vẫn ④;
- ô mình sai giá + ô cạnh đúng giá thì không ⑤;
- mã chờ 差替え vẫn được ghép cặp.

Mỗi khối ④ đổi trạng thái phải liệt kê kèm toạ độ.

**Kết quả dự kiến:**
- 0029-00 ① → ⑤ (日常 ×2, 毎日);
- N064, M022, M054 biến mất (gộp đúng chỗ);
- 1031 0291-00 ① → ⑤; 1107 0144-00 ① → ②.

Công: khoảng 1 ngày. Cần chốt Q7.

### Bước 2B. Khớp theo phần đầu tên cộng giá ô bên cạnh (サッポロ)

**Dòng sửa được:** N021, N139 (0081-00).

**Lỗ ẩn được đóng:**
- H2 (cả hai đường).
- H3 chỉ khi Q8 chọn ②. Khi đó cần thêm luật gộp mặt mới: dòng bị giữ vì giá ở mặt có ô và giá riêng thì không bị dòng "đã khớp" của mặt kia đè.

**Vì sao sai:**
- Ở mặt A, chữ 「サッポロ」 (bia サッポロ クラシック) được 98 điểm so với 「サッポロ一番」, đủ ngưỡng ⑤.
- Giá 398/429 lấy từ ô 玉ねぎ bên cạnh, sau khi nới vùng.
- Khi gộp hai mặt, dòng "đã khớp" ở mặt A đè dòng bị giữ vì giá ở mặt B mà không so độ mạnh.
- Bằng chứng trỏ vào ô bia.

**Gốc trong code:**
- `reconcile.rs:91–98`: phần đầu tên phủ ≥65% được 98 điểm; nhánh partial_ratio cũng vậy.
- `reconcile.rs:336`: chỉ hạ điểm khi chữ dính thêm tên khác, không hạ khi thiếu đuôi tên.
- `reconcile.rs:1135–1146`: nới vùng.
- `reconcile.rs:2476`: kiểm chéo quanh vùng đã nới.
- `reconcile.rs:2650–2659` apply_companion và `report.rs:1744` combine_reports: gộp hai mặt.

**Bản thử:** `exp\khop-tien-to-hang` (R1, R1C, X1, X2).
- R1: chỉ khớp phần đầu tên thì tối đa 90 điểm (②).
- R1C: nối dòng kế tiếp khi tên bị ngắt dòng.
- X1: chọn bằng chứng của mặt khớp mạnh hơn.
- X2: dòng giữ vì giá của mặt khớp mạnh hơn không bị dòng "đã khớp" yếu hơn đè.

**Chốt an toàn bắt buộc (sau phản biện):**
- **R1 chỉ áp ở bước dò List → tờ rơi**, không đặt trong hàm chấm tên dùng chung. Hàm chung còn dùng để gán khối lỗi về mã và cho chiều tờ rơi → List.
- **Đuôi tên thiếu chỉ 1 chữ Hán** (水, 茶, 酒, 油, 麺, 乳…) cũng phải hạ điểm (đo trước khi áp).
- **R1C chỉ nối dòng cùng khối/ô.** Không nối dòng có giá hoặc tên của mã khác.
- **X2 so độ mạnh bằng chứng, không chỉ điểm tên.** Dòng "đã khớp" mà giá chỉ có ở vùng nới, hoặc được nâng từ điểm <95, không được đè dòng bị giữ khi điểm dòng bị giữ ≥ (không phải >). Thử phản biện: hai mặt cùng 100 điểm, bản thử vẫn ⑤.
- **Đường "nâng khớp yếu":** dòng điểm dưới 95 được nâng thành "đã khớp" nhờ chiều tờ rơi → List (khoảng `reconcile.rs:2378`, ví dụ 0044-00 mặt A 76,9 điểm) mà giá chỉ có ở vùng nới thì ra ②, không ⑤. R1 và X2 không chặn được đường này khi ô thật ở mặt kia bị xoá hẳn.
- **X1 chỉ thay khi mã, mức và mục giống nhau,** và giữ lại lý do giá của dòng bị bỏ.
- **Đổi nhãn kiểm chéo:** giá thấy ngoài ô thì ghi "vùng rộng", không ghi "pass quanh ô (±30pt)".
- **Báo người dùng về 0044-00:** sau X1, ô chờ ¥000 「ほっけ開き」 ở mặt A không còn hiện trong báo cáo. Đề xuất giữ nó làm bằng chứng phụ.
- **Sửa PROMPT** (bản vi + ja), mục "Luật giá của 🟢" và ngưỡng tên.

**Test bắt buộc:**
- mặt B in sai giá ra ②;
- mặt B mất ô ra ②;
- tên đủ ở chỗ sai + mặt B sai giá (cùng 100 điểm) ra ②;
- dòng được nâng từ 76,9 điểm có giá vùng nới + mặt kia bị giữ 100 điểm: ra ②;
- dòng được nâng có giá vùng nới, mặt kia mất ô: ra ②;
- hai mặt đều có giá trong ô, một mặt sai giá: theo Q8;
- 「からだ巡」 so với 「からだ巡茶」;
- hai ô xếp chồng không bị nối;
- X1 không thay dòng khi mức hoặc mục khác nhau, và giữ lý do giá của dòng bị bỏ.

Bộ chạy lại cố định của bước này: `exp\khop-tien-to-hang\out2\` (ca wp, rm) và `exp\phanbien-anchor\out\fullA-wp-*`.

**Kết quả dự kiến trên dữ liệu thật:**
- Không mục nào đổi.
- 0081-00 vẫn ⑤ nhưng bằng chứng trỏ đúng ô mặt B.
- Bằng chứng của 0197-01 (1031) và 0044-00 chuyển về đúng ô.

Công: 1–1,5 ngày. Cần chốt Q8.

### Bước 2C. Khối xám ③ mang tên sai sản phẩm

**Dòng sửa được:** N087, M071. Khối 後送 thuộc 0034-00 新米 nhưng đang mang tên 0036-00 きゅうり.

**Vì sao sai:**
- Máy chọn "ô nhỏ nhất chứa tâm khối".
- Ô đó thực ra là đường viền trang trí của giá ¥0,000, tràn xuống ô きゅうり.

**Gốc trong code:** `reconcile.rs:1318–1379` (direction_1); `flyer/cells.rs:264`.

**Bản thử:** `exp\o3_gray_assign`, luật sib_ovA.
- (A) Ô dùng để gán phải bao trọn khối, hoặc là khối xám anh em.
- (B) Chỉ khi ô cũ tràn ra ngoài khối mới đọc chữ chồng lên khối.

**Chốt an toàn bắt buộc (sau phản biện):**
- **Chặn hãng/xuất xứ ngay từ đầu.** Hai điều kiện:
  - Chữ chồng lên khối có hãng/xuất xứ (ví dụ 中村屋) không thuộc mã được chọn thì không gán.
  - Tên ngắn một mảnh (≤4 ký tự) chỉ nhận khi không có mã List khác chứa mảnh đó. Ví dụ 0107-00 chứa 「肉まん」.
- **Chặn vị trí.** Nếu mã đã khớp ⑤ trên cùng trang mà tâm khối không nằm trong ô khớp đó, thì không gán.
- **Chỉ nhận chữ có ≥25–30% diện tích nằm trong khối.**
- **(A) không đoán khi ô thay thế chứa giá của ≥2 sản phẩm, hoặc có ≥2 mã đạt 80 điểm.** Khi đó để ③ không tên.
- **Nhiều khối xám cùng trang gán cùng một mã ở hai chỗ khác nhau:** giữ cả hai dòng ③, ghi chú "nhiều khối cùng mã, kiểm từng khối". Hoặc bỏ mã của khối nằm ngoài ô khớp ⑤ của mã đó. Ca 1024 郊外 0108-00 ×2 đã xảy ra; người kiểm dễ tưởng là trùng rồi đóng.
- Dòng ③ không bao giờ bị mất. Rủi ro duy nhất là tên sai khiến người kiểm nhìn sai chỗ.
- finding_id của các dòng ③ này đổi.

**Test bắt buộc:**
- hai khối cùng mã;
- hãng lạ (中村屋) trong chữ chồng lên khối;
- ô thay thế có ≥2 mã đạt 80 điểm: ③ không tên;
- test N087: kết quả nội bộ là mức YELLOW kèm 0034-00 (báo cáo vẫn in ③).

**Lỗi còn lại cùng cụm (báo riêng):** 1024 郊外 「3点 後送 中村屋 肉まん」 đang gán 0108-00 (紀文), đúng ra là 0107-00. Có chặn vị trí thì dòng này thành ③ không tên (Q9).

**Kết quả dự kiến:**
- N087, M071 → 0034-00.
- 1114 日常 検01: khối 新米 không tên → 0034-00.
- 1024 郊外: khối không tên → 0108-00 紀文 (đúng theo ảnh).

Công: 0,5–1 ngày. Cần chốt Q9.

### Bước 2D. Lớp Codex/AI

**Dòng sửa được:**
- N016, M014: Codex ghép 「鮮魚 塩たら」 với 0258-00 たら甘塩味切身, đẩy sang ② nên mất màu đỏ ④.
- N059, M050: tiêu đề 「北海の握り」 bị coi là mảnh chữ của 0092-01/0093-00.
- N082, M066, S058: nhãn chờ 「鮮魚 明太子」 bị coi là mảnh chữ của 0029-00. Mã này đã có ô riêng ở mặt A, và bị loại ở mọi cửa hàng 郊外.
- N057, S051: AI nói nhãn đúng nhưng nhãn cuối vẫn của Codex.

**Gốc trong code:**
- `unlisted_hints.rs:223`: lấy mã khớp chữ, không xét vị trí, ô đã khớp, mã bị loại.
- `report.rs:638`: chỉ truyền tên.
- `machine_judge.rs:857–866`: Codex chỉ bị kiểm "mã có tồn tại".
- `report.rs:2039–2045` và `:2375`: Codex ghép mờ thì đẩy ②.
- `report.rs:2312–2330`: nhãn AI không được ghi vào nhãn cuối.
- `report.rs:2276` và `:2242`: trừ số liệu hai lần.

**Bản thử:** `exp\codex_ai_layer` (`diff_src.patch`, cờ FLYER_CHECK_EXP_FIX).

**Cách sửa và chốt an toàn:**
1. **Phạm vi mảnh chữ (FragmentScope).**
   - Loại mã không áp dụng (X hủy, bị loại ở mọi cửa hàng). Dùng MỘT định nghĩa chung cho máy và Codex, lấy từ RequiredList.
   - Loại mã đã có ô riêng mà khối nằm ngoài ô đó. "Mã đã có ô" chỉ tính khi tên khớp thật.
   - Codex bị kiểm thêm phạm vi và độ phủ chữ ≥60%. Trượt thì về "không chắc", giữ nhãn máy, không bao giờ đẩy ②.
2. **Nhãn AI là nhãn cuối của ④, có chặn hạ.** Máy/Codex nói unknown_product (sản phẩm lạ, ưu tiên) mà AI nói "chú thích" hay "tiêu đề": giữ unknown_product, in kèm ý AI. Chỉ hạ khi Codex độc lập cũng nói vậy. AI được nâng lên unknown_product và được đổi ngang giữa các nhãn không phải sản phẩm.
3. **Số liệu.**
   - Sửa trừ hai lần ở CẢ hai nhánh.
   - Thêm kiểm bất biến: số ①/④/⑤ khớp đúng số dòng của mục, với mọi tổ hợp Codex × AI.
   - Áp lại ai-review hai lần phải ra cùng kết quả.

**Kết quả dự kiến:**
- N016, M014: ② → ④ đỏ unknown_product.
- N059, M050, S051 → tiêu đề.
- N082, M066, S058 → unknown_product.
- N057 → chú thích.
- Bảng ① (n01, m01): 10 → 11, khớp số dòng.
- Vài dòng ④ đổi nhãn ngang, mục và màu giữ nguyên: N040, N061, N069, M049, M061, S047, S055.

Công: 1–1,5 ngày. Cần chốt Q10.

### Bước 2E. Luật "Codex + AI cùng thấy có trên tờ rơi": chỉ ghi chú, không tự lên ⑤

**Đề xuất cũ:** ② → ⑤ khi Codex và AI cùng nói có, kèm kiểm tên + giá trong vùng ±60pt.

**Lý do không làm:**
- Vùng ±60pt quanh 0029-00 chứa cả ¥000 và ¥399 của ô khác, tức không gắn với ô của mã.
- Codex/AI chỉ được hỏi "có trên tờ rơi không", không hỏi "giá đúng không".
- Đường này bỏ qua các kiểm của ⑤ thường: ô đã thuộc mã khác, quy cách, trùng.

**Khuyến nghị:** giữ ②, thêm ghi chú "Codex + AI + kiểm máy xác nhận có trên tờ rơi" để người xem duyệt nhanh. N018/M016 đã được bước 2A sửa tận gốc. Xem lại sau bước 3 nếu cần.

Công: 0,25 ngày. Cần chốt Q11.

### Bước 3. Gốc chung: kiểm giá gắn với ô sản phẩm

**Vì sao cần:** các chốt riêng ở 1A, 1B, 2A, 2B chỉ vá từng chỗ. Gốc vẫn là "giá được tìm trong vùng rộng" (mục 1). Còn gốc này thì mọi tên khớp ≥95 ở ô sai cộng ô bên cạnh trùng giá vẫn ra ⑤, kèm nhãn "pass" (lỗ H1, H6).

**Thiết kế:**
1. **Chủ của từng giá.** Trên mỗi trang, mỗi giá (本体, 税込, huy hiệu %引, ¥000, nhãn bậc + giá) được gán cho tên sản phẩm sở hữu nó:
   - cùng ô vector nếu có;
   - nếu không, tên gần nhất theo hướng đọc (giá nằm dưới hoặc bên phải tên).
   - Hai tên gần ngang nhau thì đánh dấu "tranh chấp".
   - Xét MỌI tên sản phẩm trên trang (⑤, ②, ④, chưa khớp), không chỉ tên đã khớp.
2. **Chỉ dùng giá của mình.** Kiểm giá chỉ dùng giá thuộc về sản phẩm đó. Giá nhiều bậc phải đúng cặp nhãn bậc ↔ giá (4個 ↔ 430).
3. **Kiểm chéo độc lập.** Kiểm chéo đo trên hộp chữ tên (trước khi nới), ghi rõ "trong ô", "ô bên cạnh" hay "vùng rộng".
4. **Điều kiện ⑤.** Chỉ ⑤ khi mọi giá List thuộc ô của chính sản phẩm. Giá chỉ thấy ở ô bên cạnh thì ② "giá chỉ thấy ở ô bên cạnh".
5. **Chạy song song trước.** Tính kết quả mới bên cạnh kết quả cũ trên 25 bộ, liệt kê mọi khác biệt, xem tay. Người dùng duyệt xong mới bật.
   - Mô phỏng sơ bộ: khoảng 15 trong 41 dòng ⑤ đang chỉ đủ giá nhờ vùng nới sẽ thành ②.
   - Đây chỉ là **cận dưới**. Giá của ô bên cạnh lọt vào cả vùng ngữ cảnh thường (±100–160pt), không riêng vùng nới, nên số dòng đổi thật sẽ lớn hơn. Số thật chỉ biết khi chạy song song.
6. **Test:** dòng được nâng từ khớp yếu, giá chỉ có ở vùng nới, mặt kia mất ô: ra ②.

**Hệ quả:** thêm một số dòng ② cần xem, đổi lại không còn ⑤ nhờ trùng giá. Bước này cũng thay thế được nhiều chốt riêng ở 1A, 1B, 2A, 2B, 2E.

Công: 4–6 ngày, gồm đo song song và xem tay. Cần chốt Q2.

### Bước 4. Cảnh báo bất thường (không im lặng khi máy đọc không chắc)

| Kiểm | Bắt cái gì | Cách hiện |
|---|---|---|
| **A-MAKER** | Ô メーカー của List trùng một dòng mẫu của form (dòng in trên ≥10% số trang List) hoặc mẫu 「■店のみ」. **Đây là cảnh báo chặn lỗi kiểu ネスレ日本 quay lại.** Test: dữ liệu parser cũ phải bị bắt 148 bản ghi. | Khối "Bất thường khi đọc List" ở đầu báo cáo |
| **A-TEXT** | Tính theo TỪNG MẶT: tỉ lệ ⑤ dưới 10%. Có thể do tầng chữ hỏng, hoặc nhầm bộ tờ rơi/List. Không dựa vào cờ glyph_suspect, vì 1114 không bật cờ này. Bộ một mặt có ngưỡng riêng, không tắt. | "!!" ở đầu báo cáo, trạng thái PARTIAL. **Không bao giờ dừng xuất ①/④.** |
| **A-UNCHECKED** | Dòng ⑤ có kiểm chéo unchecked, fail, hoặc không có toạ độ (mỗi lần chạy 1114 có 7 dòng) | Danh sách riêng, đánh dấu "mới so với lần trước" |
| **A-DOUBLE** | Ô có cụm chữ số lặp (viền kép) mà kiểm chéo không qua | Chú thích trên dòng ②/① |
| **A-DAY** | 日付 trống trong khi trang List có 「…日目」 | Gắn cờ |
| **A-PRICE** (chỉ chiều hạ) | Bản ghi List không đọc được giá nào, nhưng chữ thô của trang có số tiền dạng giá (「(464)」, 「(税込：…円)」). Chặn ở 1A chỉ phủ trang có nhãn 複数売価; kiểm này phủ cả kiểu List mới bị đọc sót giá đơn. Đo phạm vi trên 2212 bản ghi trước khi bật | Dòng ⑤ của mã đó chuyển ② "List có giá nhưng máy chưa đọc được". **Không bao giờ nâng lên ⑤** |

Không làm cảnh báo 欄外: theo phán quyết A + B, 欄外 nằm ngoài phạm vi kiểm.

Công: khoảng 3 ngày. Cần chốt Q13.

### Bước 5. Quy trình bắt buộc mỗi lần cài exe mới

1. Sao lưu, ghi SHA exe đang chạy.
2. Build và chạy toàn bộ test với `CARGO_TARGET_DIR` riêng, để không đè exe đang chạy.
3. Chạy 25 bộ dữ liệu thật bằng exe cũ và exe mới: Codex tắt, store bản sao.
4. Cổng v3 với phạm vi người dùng đã duyệt phải ĐẠT. Mọi cảnh báo R4 có lý do.
5. Báo cáo bất thường không có mục MỚI so với exe cũ.
6. Người dùng duyệt danh sách từng dòng đổi, kèm ảnh.
7. Chép exe, kiểm launcher, ghi SHA.
8. Sau job thật đầu tiên của kỳ mới: rà các dòng R5 và nạp vào đáp án.

Thêm:
- **Bước đổi parser List:** trước bước 3 ở trên, chạy bảng so bản ghi List cũ/mới trên toàn kho bản ghi. Người dùng duyệt từng trường đổi.
- **Nghiệm thu riêng cho thay đổi ở lớp Codex/AI hoặc PROMPT** (cổng ở bước 3 chạy Codex tắt nên không thấy các thay đổi này):
  - chạy có Codex + Claude trên 4 job 1114 và ít nhất 1–2 kỳ khác (kiểm credit trước);
  - so theo từng mã List;
  - liệt kê mọi dòng đổi mục và mọi dòng bị hạ nhãn từ unknown_product;
  - kiểm số liệu ①/④/⑤ khớp số dòng;
  - người dùng duyệt từng dòng.
- Khi đổi luật, chỉ cập nhật đáp án của các mục mang luật đó (rebase theo `rule_ref`).
- Sửa PROMPT bước 5 và bước 10 (golden-check) cho trỏ tới công cụ mới.
- Cập nhật ghi chú quy trình.

Công: khoảng 0,5 ngày. Cần chốt Q14.

## 5. Thứ tự làm và công (ước tính)

| Bước | Nội dung | Dòng 1114 sửa được | Công (ngày) |
|---|---|---|---|
| 0 | Lưới an toàn (đáp án + cổng + công cụ) | (chống tái phát) | 2,5–3 |
| 1A | 複数売価 (+ dò ¥000 với mọi bản ghi) | S101 | 1 |
| 1B | viền kép + %引 | S024, S025, N025, N026 | 1 |
| 1C | ¥000 của chính ô (a) + ¥000 của ô bên cạnh (b) | S073; N020, M018 (cần cả 1A) | 0,5–1 |
| 1D | slug lề trên | N053 | 0,25–0,5 |
| 2A | tên tách tiền tố | N018, M016, N064, M022, M054 | 1 |
| 2B | khớp phần đầu tên | N021, N139 | 1–1,5 |
| 2C | khối xám ③ | N087, M071 | 0,5–1 |
| 2D | lớp Codex/AI | N016, M014, N059, M050, N082, M066, S058, N057, S051 | 1–1,5 |
| 2E | đồng thuận Codex + AI (chỉ ghi chú) | — | 0,25 |
| 3 | kiểm giá gắn với ô | đóng H1, H6 | 4–6 |
| 4 | cảnh báo bất thường (gồm A-PRICE) | đóng H7, chặn lỗi kiểu ネスレ日本 | 3 |
| 5 | quy trình | — | 0,5 |
| | **Tổng** | **27/27 dòng lỗi code (*)** | **khoảng 17–21 ngày** |

(*) Điều kiện để đủ 27/27:
- M066 và S058 tính là đã sửa khi Q1 giữ luật hiện hành.
- N026 tính là đã sửa nếu vẫn qua được chốt mới của 1B.
- N020 và M018 tính là đã sửa khi 1C(b) được duyệt (Q17).

Mốc kiểm tra:
- **Mốc 1 (bước 0 + 1, khoảng 1 tuần):** có cổng kiểm. Sửa 9 dòng, gồm 2 lỗi bị bỏ sót (S101, S073).
- **Mốc 2 (bước 2, khoảng 1 tuần):** sửa thêm 18 dòng. Đóng H2; đóng H3 nếu Q8 chọn ②.
- **Mốc 3 (bước 3 + 4 + 5, khoảng 1,5 tuần):** đóng gốc "giá ô bên cạnh" và có cảnh báo bất thường.

## 6. Quyết định cần người dùng chốt

### Cần chốt trước khi bắt đầu

- **Q0.** Duyệt kế hoạch, thứ tự các bước và nguyên tắc "nghi ngờ thì ②, không ⑤".
- **Q1. Luật nhãn ô chờ ¥000 có tên hàng cụ thể (15 dòng).** Ví dụ: ハウス スープカリーの匠, 青果 鍋 えのき.
  - (1) **Giữ unknown_product "ưu tiên xử lý" như luật 2026-09-23.** Khuyến nghị lúc này, vì không bỏ sót.
  - (2) Đổi hết sang dummy_text. Rủi ro: hạ cả sản phẩm thật dự kiến đăng mà List chưa có (ví dụ ハラミ焼肉用, 大学いも).
  - (3) Chỉ đổi sang dummy_text khi khung chưa có giá thật. Khung có giá thật mà không có mã List vẫn giữ ưu tiên (ví dụ よりどり2パック ¥1,000均).
    - Nếu chọn (3), phải làm bằng code, không chỉ sửa PROMPT. Lý do: Codex chỉ xem ảnh cắt khoảng 110pt, còn giá khung cách nhãn 125–150pt.
  - Mọi phương án: dòng vẫn ở ④ đỏ, chỉ đổi nhãn phân loại.
  - **Phạm vi ảnh hưởng:**
    - 15 dòng đã xác nhận;
    - 9 dòng 毎日 cùng kiểu mà người chấm đã cho là đúng (M023, M028, M033, M060, M062–M065, M067);
    - 60 mục "tranh chấp" trong bộ đáp án;
    - M066 và S058 (xem mục 1).
  - **Nếu chọn (2) hoặc (3), bắt buộc thêm:**
    - câu khuyến nghị riêng cho nhãn có tên hàng dự kiến ("ô chờ có tên dự kiến X không có trong List — xác nhận List/bổ sung trước khi điền"), không dùng câu "thay chữ mẫu" chung;
    - bộ đếm riêng ở dòng tóm tắt ④, để không mất số "sản phẩm thật";
    - test đáp án: 4 nhãn khung よりどり phải là unknown_product cả khi Codex bật lẫn tắt, chạy lặp ít nhất 2 lần;
    - ghi rõ rủi ro: nhãn dummy_text đang được coi là "nhiễu", nên có thể bị ẩn ở các đợt giảm nhiễu sau.
- **Q2.** Duyệt làm bước 3 (kiểm giá gắn với ô). Sẽ có thêm dòng ② cần xem; số chính xác đo ở chế độ chạy song song trước khi bật.

### Chốt khi tới từng bước (kèm số đo thật lúc đó)

- **Q3 (1A).** Bản ghi có cả 売価 đơn và bảng 複数売価 (1114 0248-00 天然水 598 / よりどり2ケース): tờ rơi có bắt buộc in mọi bậc không?
- **Q4 (1A).** Có kiểm nhãn bậc trên tờ rơi (2人前, 4個) không, hay chấp nhận kiểm "đủ các số" và ghi rõ giới hạn trong báo cáo? Bước 3 làm được việc kiểm nhãn bậc.
- **Q5 (1A).** Bậc 2人前 in ở ô nhỏ riêng (kỳ cũ 1024/1031/1107): giữ luật cứu đã siết, hay để ② cho người xem? **Khuyến nghị: để ②** cho tới khi bước 3 xong, vì luật cứu lấy giá ngoài ô, trái nguyên tắc 1.
- **Q6 (1B).** Ngưỡng điểm tên cho huy hiệu % là ≥80 hay ≥95? Duyệt các đổi phụ: bằng chứng 1031 郊外 0266-00, chữ ngày 1107.
- **Q7 (2A).** Đồng ý 1107 郊外 0144-00 chuyển ① → ②? Sản phẩm có trên tờ rơi, nhưng số 20% nằm trong hình ngôi sao nên máy không đọc được.
- **Q8 (2B).** Sản phẩm in ở cả hai mặt, mỗi mặt có giá riêng trong ô, mà một mặt sai giá: báo ② hay giữ ⑤ theo mặt đúng?
  - Khuyến nghị: báo ②, vì PROMPT yêu cầu giữ lỗi của cả hai mặt.
  - Chọn ② thì cần luật gộp mặt mới.
  - Trước khi chốt sẽ đo trên 15 job: bao nhiêu mã "đã khớp" ở mặt này mà "bị giữ vì giá" ở mặt kia với điểm tên bằng nhau.
  - Kèm câu hỏi: mặt B mất hẳn ô thì ② hay ①?
- **Q9 (2C).** Ba câu hỏi:
  - (a) Làm (A) riêng (N087/M071 thành ③ không tên) hay (A) + (B) hẹp (thành ③ 0034-00)? Khuyến nghị (A) + (B). Lưu ý: (A) riêng cũng đổi khối 紀文 肉まん ở 1024 郊外.
  - (b) Khối 中村屋 肉まん (1024 郊外) đang mang nhầm 0108-00: để ③ không tên (khuyến nghị), hay làm tiếp phần nhận diện hãng?
  - (c) Có mở việc riêng đặt tên cho khoảng 40 khối ③ đang không tên không? Nếu làm thì bắt buộc chặn hãng trước.
- **Q10 (2D).** Nhãn AI làm nhãn cuối của ④, có chặn hạ unknown_product. Thêm: Codex nói "mảnh chữ" cho mã đã ⑤ mà khối nằm trong chính ô đó thì giữ ④ nhiễu, không đẩy ②. Điểm này chặn triệu chứng ネスレ日本 quay lại qua đường Codex.
- **Q11 (2E).** Luật đồng thuận Codex + AI: chỉ ghi chú, giữ ② (khuyến nghị)?
- **Q12 (0).** Đặt bộ đáp án ở `output\golden\` (đường PROMPT đang dùng) hay thư mục test riêng? Chỉ dùng công cụ Python, hay sau này đưa vào `golden-check` của exe (thêm 1,5–2 ngày)?
- **Q13 (4).** A-TEXT chỉ cảnh báo (khuyến nghị), không dừng xuất.
- **Q14 (5).** Có định kỳ chạy lại tầng Codex/AI trên bộ đáp án không? Việc này tốn credit và kết quả không lặp lại tuyệt đối, nhưng bắt được lỗi kiểu Codex chuyển ① → ⑤ bằng khối của mã khác.
- **Q15.** Khung よりどり2パック ¥1,000均 (税込¥1,080) có giá bán thật nhưng không có mã List nào, ở cả 3 bản. Người phụ trách nên hỏi bộ phận 鮮魚: List bổ sung chưa phát hành, hay khung phải bỏ/thay?
- **Q16 (1D).** Duyệt loại dải slug lề trên khỏi phần kiểm.
- **Q17 (1C(b)).** Cho phép sửa luật "¥000 thuộc ô nào": ¥000 gần tên sản phẩm khác hơn (kể cả nhãn chờ) thì không phải của mình. Việc này đưa N020, M018 từ ② lên ⑤; mỗi dòng đổi duyệt kèm ảnh. Không duyệt thì chờ bước 3.

## 7. Phụ lục: bản thử, phản biện, công cụ

| Bước | Bản thử | Phản biện (thử nghiệm phản bác) |
|---|---|---|
| 0 | `exp\chong-tai-phat\lan2\golden_v3.py`, `golden_v3\*.golden.json`, `layer_baseline.py`, `sim_l2_fallback.py`; `exp\chong-tai-phat\tools\regress.py`, `manifest.py` | `exp\phanbien-regression\` (`mut_pb.py`, `gate_*.md`) |
| 1A | `exp\fukusu_baika\fukusu_baika-new2.patch`, `KET-QUA.txt`, `runs2\` | `exp\phanbien-list_multi_price\` (`collide.py`, `blind.py`, `near.py`, `box.py`) |
| 1B | `exp\price_split_outline\final.patch`, `cmp\cmp-old-final.txt` | `exp\phanbien-price_tokens\` (`fulldiff.py`, `badges.py`) |
| 1C | `exp\tranh_chap_luat\` (reconcile.rs với FC_EXP_FIX) | `exp\phanbien-rules\` |
| 1D, 2D | `exp\codex_ai_layer\diff_src.patch`, `out\v2-*` | `exp\phanbien-codex_ai\` (`lf.py`) |
| 2A | `exp\tien-to-chung-futtobara\fix-reconcile.patch` (v3), `runs\diff-old-v3.txt` | `exp\phanbien-name_split\` (`probe.log`, test `pb_probe_split_name_risks`) |
| 2B | `exp\khop-tien-to-hang\diff-reconcile-exp.patch`, `diff-report-exp.patch`, `out2\` | `exp\phanbien-anchor\out\fullA-wp-*` |
| 2C | `exp\o3_gray_assign\patch_reconcile_exp_full.diff` (luật sib_ovA), `runs2\diff-b-ovA.txt` | `exp\phanbien-gray_block\` |

Mọi đường dẫn tính từ `D:\flyer-check\tmp\audit_1114\`.

Kết quả chấm từng dòng:
- `audit_result.json`;
- 48 dòng sai trong phạm vi: `confirmed_non_input.txt`;
- phân tích từng cụm: `rc_<cụm>.txt`.

Bản thử đều dựng trên bản sao mã nguồn. Mã nguồn thật chưa đổi kể từ bản sửa 2026-10-09 (exe đang chạy sha `7ee3198c…`).
