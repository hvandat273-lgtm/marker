# Kế hoạch: Codex CLI (`gpt-6-luna`) thay phần phán đoán của máy trong flyer-check

> Lập ngày 2026-10-03 · Trạng thái: **GĐ0–GĐ2 + chế độ so sánh đã làm (2026-10-03), mặc định `mode: off`;
> GĐ3 `async` chưa làm** · Phạm vi: `rust/flyer-check`
>
> **Đã làm (2026-10-03):** `src/machine_judge.rs`, `apply_machine_judge` trong `report.rs` (dùng chung hàm chuyển
> mục với AI kiểm chứng), cấu hình `machine-judge.json` ở gốc repo, test `tests/machine_judge_parallel.rs` với Codex giả
> `examples/fake_codex.rs`. Khác kế hoạch: luật gửi Codex cắt nguyên văn từ `PROMPT-flyer-business-check.md` nhúng lúc
> build (không chép ra `judge/rules.vi.md`, nên không thể trôi); có thêm "cầu dao" dừng gọi model khi gặp lỗi không tự
> hết (hết credit, model không hỗ trợ). `gpt-6.1-sol` không dùng được với tài khoản ChatGPT qua Codex CLI → model so
> sánh đo bằng `gpt-6-astra`. Kết quả chạy thật kỳ 1031: `Desktop\チラシ点検結果\_比較_Codex機械判定_20261003\so-sanh-codex.md`.
>
> Người dùng đã chốt 2026-10-03: (1) đồng ý gửi chữ và crop tờ rơi/List lên OpenAI; (2) làm chế độ chạy
> hai model để so sánh (§4.1); (3) hỏi đa luồng chạy thế nào khi gửi ảnh, câu trả lời ở §5.3.

## 0. Tóm tắt

| | Nội dung |
|---|---|
| **Thay** | Các điểm **phán đoán heuristic** bên trong `flyer-check.exe`: nhãn `Phân loại` của ②, quyết định "ô này có đúng là sản phẩm của mã List không", "mã này có mặt trên tờ rơi không". Codex CLI `codex exec -m gpt-6-luna` trả lời các câu đó. |
| **Giữ nguyên** | Bước **Claude kiểm chứng** (Stage 6 Bước 2–6, `ai-review.json`, Marker/VSCode), 6 section, 5 màu, mã code, luật chuyển ④/①, `finding_id`, định dạng báo cáo/PDF, kho `store`, các file `PROMPT-*.md`, **lệnh chạy chuẩn** trong prompt. |
| **Không thay** | Đọc PDF (ODL), parse List, hợp nhất 枝番, lọc cửa hàng, đếm số, render. Phần này deterministic, là căn cứ truy vết bằng chứng. |
| **Song song** | (1) Nhiều tiến trình Codex chạy cùng lúc trong máy: luôn an toàn vì chia lô cố định. (2) Codex (máy) chạy chồng với Claude (AI kiểm chứng): chỉ bật khi chứng minh được là không lệch kết quả, có cơ chế buộc kiểm lại những dòng bị đổi. |
| **So sánh hai model** | `compare_model` (ví dụ `gpt-6.1-sol`) chạy cùng lúc với model chính trên **đúng cùng lô và cùng ảnh**. Báo cáo chỉ lấy kết quả của model chính; model so sánh chỉ ghi ra bảng so sánh trong `内部データ`. Đổi vai hai model chỉ cần sửa cấu hình (§4.1). |

## 1. Hiện trạng (đã đọc code)

Luồng một lần kiểm:

1. Claude (Marker [runner.mjs](web-ui/server/src/runner.mjs) hoặc VSCode) đọc prompt, chạy `flyer-check.exe check --combined-report …`.
2. Máy: parse → so khớp ([reconcile.rs](rust/flyer-check/src/reconcile.rs)) → findings → gán ID ([report.rs:362](rust/flyer-check/src/report.rs#L362)) → gắn nhãn ② bằng `classify_unlisted` ([unlisted_hints.rs:250](rust/flyer-check/src/unlisted_hints.rs#L250), gọi ở [report.rs:610](rust/flyer-check/src/report.rs#L610)) → báo cáo.
3. Claude xem báo cáo và crop, ghi `ai-review.json` cho mọi dòng thuộc `requires_ai_review` ([report.rs:2063](rust/flyer-check/src/report.rs#L2063)).
4. Claude chạy lại với `--ai-review`. `apply_ai_review` ([report.rs:2071](rust/flyer-check/src/report.rs#L2071)) phủ kết luận AI lên kết luận máy và giữ `finding_id`. Kết luận máy được cất ở `Finding.machine` ([models.rs:444](rust/flyer-check/src/models.rs#L444)), nên áp lặp lại không cộng/trừ số liệu hai lần.

Những điểm ràng buộc thiết kế:

- **`finding_id` băm cả `code` và tiền tố theo section** ([report.rs:362-390](rust/flyer-check/src/report.rs#L362-L390)). Nếu Codex đổi kết luận *trước* khi gán ID thì ID đổi theo, và `ai-review.json` của Claude mất khớp. ⇒ Codex phải áp **sau** khi gán ID, dưới dạng lớp phủ giống `apply_ai_review`.
- **Không thêm crate được** (thư viện vendor, build `--offline`). Dùng `std::thread::scope` và `std::process::Command`. Mẫu sẵn có: [main.rs:804](rust/flyer-check/src/main.rs#L804) (ghi PDF song song), [reconcile.rs:1007](rust/flyer-check/src/reconcile.rs#L1007), taskkill `/T /F` khi quá hạn ở [odl/runner.rs:280-289](rust/flyer-check/src/odl/runner.rs#L280-L289), ẩn cửa sổ bằng `hidden()` ở [odl/runner.rs:154](rust/flyer-check/src/odl/runner.rs#L154).
- **Hai mặt A/B chạy tuần tự** trong `cmd_check_combined` ([main.rs:741](rust/flyer-check/src/main.rs#L741)). Prompt cấm chạy song song hai mặt trên cùng một snapshot store ([PROMPT dòng 118](PROMPT-flyer-business-check.md#L118)). Giữ nguyên.
- **Prompt cấm đổi tham số lệnh chuẩn** ([PROMPT dòng 121](PROMPT-flyer-business-check.md#L121)). ⇒ Bật/tắt Codex **không** đi qua cờ trong lệnh chuẩn mà qua biến môi trường hoặc file cấu hình (xem §4).
- **Codex trên máy:** `codex-cli 0.155.1`, `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin\codex.exe`. `~/.codex/config.toml` đang mặc định `gpt-6.1-sol`. `gpt-6-luna` có trong danh sách model: nhận text và ảnh, effort từ `low` đến `max`, context 272k.
- **⚠ Về model:** chính Codex mô tả `gpt-6-luna` là *"Fast and affordable model for easier tasks"* (dòng nhanh, rẻ). `gpt-6.1-sol` (*"workhorse"*) và `gpt-6-astra` là các dòng mạnh hơn. Chưa thể coi "phán đoán tốt hơn" là chắc chắn, phải đo ở GĐ0 và GĐ4. Model là một tham số cấu hình, đổi được mà không cần build lại.
- **Dữ liệu thật để so:** trong `Desktop\チラシ点検結果` có `1017号_AB面_毎日来店型版_20261002_01…06`, `1031号_AB面_日常型版_20261002_01`, `1031号_AB面_毎日来店型版_20261002_01…02`. Mỗi thư mục có `ai-review.json` của Claude (ví dụ 1031 日常型版: 160 dòng, gồm 141 agree, 16 disagree, 3 unsure). Repo **không có** `output/golden/*_review.xlsx`.

## 2. Các điểm phán đoán Codex thay

| Mã | Phán đoán heuristic hiện nay | Dòng áp dụng | Codex trả lời |
|---|---|---|---|
| **J1** | `classify_unlisted`: regex và từ khoá | ② `not_in_active_list` | `label` thuộc 6 nhãn của bảng Bước 1 (cộng luật nhãn ô chờ ¥000), `list_code` khi là `list_fragment`, `reason` |
| **J2** | So tên mờ (`fuzzy-match` / `spatial-fuzzy-match`) và đối chiếu giá | ⑤ `matched_on_flyer` / `matched_on_other_face`, ④ `uncertain_match` phía List, ② `not_applicable_to_job`, ②c `outside_flyer_stores` | `same_product` (yes/no/unsure), `price_on_flyer`, `price_matches` (yes/no/unknown), `checked_faces`, `reason` |
| **J3** | "Không tìm thấy" sau khi quét | ① `not_on_flyer` | `found_cell` (ID một ô ứng viên) hoặc `not_found`, `checked_faces`, `reason` |
| J4 *(ngoài đợt này)* | Đọc ô 広告実施店 ([store_box.rs](rust/flyer-check/src/flyer/store_box.rs)) | — | Claude vẫn tự kiểm theo Stage 3 rồi dùng `--flyer-stores`. Ô cửa hàng đổi thì cả tập `required` đổi theo, nên không chạy chồng được. |

Heuristic **vẫn giữ**, với hai vai trò: (a) bộ sinh ứng viên, để không sót; (b) phương án dự phòng khi Codex lỗi, quá hạn, trả sai schema hoặc máy không có Codex (máy khách cài bộ FlyerCheck).

## 3. Luật áp kết luận Codex (giữ nguyên nghiệp vụ)

Codex chỉ cung cấp **sự kiện**. Rust ánh xạ sự kiện sang kết luận theo đúng luật đang có: bảng "Luật chuyển ④" ([PROMPT dòng 710-722](PROMPT-flyer-business-check.md#L710-L722)) và định nghĩa từng section. Nguyên tắc bảo thủ:

1. Codex **không tạo được dòng xanh ⑤** và **không xoá dòng nào**. Muốn xanh vẫn cần bằng chứng tên + giá deterministic.
2. Khi Codex khác heuristic, kết luận chỉ đi theo đúng các hướng mà bảng hiện có cho phép:

| Dòng heuristic | Codex | Kết luận máy mới |
|---|---|---|
| ② `not_in_active_list` | `list_fragment` + `list_code` có thật trong snapshot | ④ 🟡 |
| ② `not_in_active_list` | nhãn khác | giữ ② 🔴, chỉ thay dòng `Phân loại` |
| ① `not_on_flyer` | `found_cell` là ô sản phẩm thật (không phải ô chờ ¥000) | ④ 🟡 |
| ⑤ khớp | `same_product=no` + `checked_faces` đủ mọi mặt của job | ① 🟠 |
| ⑤ khớp | `same_product=no` nhưng thiếu mặt, hoặc `price_matches=no` | ④ 🟡 |
| ④ `uncertain_match` phía List | `same_product=no` + đủ mặt | ① 🟠 |
| ② `not_applicable_to_job` / ②c | `same_product=no` | ghi chú, giữ mục (như Bước 6) |
| mọi dòng | `unsure`, hoặc lỗi/không trả lời | giữ heuristic |

3. Các luật cứng **chép nguyên văn từ prompt** vào gói luật gửi Codex, không viết lại: bỏ nhãn `7PF` khi so tên; khác quy cách/đơn vị/giá/đóng gói là hai sản phẩm khác nhau; ô chờ ¥000 không phải sản phẩm; xuất xứ và giá chỉ là bằng chứng bổ trợ; ô `owned_by_other_code` không dùng làm căn cứ `on_flyer`; luật thứ tự của Bước 3 và luật nhãn ô chờ.

**Ba lớp kết luận:** heuristic → (Codex) = **kết luận máy** → (Claude) = báo cáo cuối.
- Thêm `Finding.heuristic: Option<MachineConclusion>`. `apply_machine_judge` luôn khôi phục từ heuristic rồi mới áp, nên áp lặp lại không cộng/trừ hai lần (dùng lại kỹ thuật `stats_delta`).
- `apply_ai_review` vẫn khôi phục về `Finding.machine`, lúc này là kết luận **sau** Codex. Luật Claude giữ nguyên.
- Báo cáo: khi Codex đổi kết luận heuristic thì in thêm dòng `Máy (Codex gpt-6-luna): <lý do>` kèm kết luận heuristic gốc để truy vết (nhãn vi/ja trong [report_labels.rs](rust/flyer-check/src/report_labels.rs)).
- JSON nội bộ: `stats.machine_judge = {model, effort, codex_version, rules_sha256, asked, answered, changed, fallback, cache_hits, duration_ms}`.

## 4. Gọi Codex CLI

Mỗi lô một tiến trình:

```
codex.exe exec --skip-git-repo-check --ephemeral --ignore-user-config ^
  --sandbox read-only -C "<job>\内部データ\machine-judge\<lô>" ^
  -m gpt-6-luna -c model_reasoning_effort="high" ^
  --output-schema "<schema>" -o "<job>\内部データ\machine-judge\<lô>\answer.json" ^
  -i <crop1.png> -i <crop2.png> … -
```

Prompt đi qua stdin, gồm gói luật và dữ liệu của lô.

- `--skip-git-repo-check`: thư mục không phải git repo.
- `--ignore-user-config`: không bị model mặc định `gpt-6.1-sol` và hook `notify` (codex-computer-use.exe) trong config người dùng chi phối. Đăng nhập vẫn lấy từ `CODEX_HOME`. Cần xác minh ở GĐ0.
- Codex không cần tool hay shell vì mọi dữ liệu đã nằm trong prompt và ảnh. Chạy `read-only` và **tắt web search** (prompt §2 cấm dùng Internet). Khoá cấu hình chính xác cần xác minh ở GĐ0.
- **Gói dữ liệu cho một dòng:** `finding_id`, mã và section của heuristic, bản ghi List (tên, xuất xứ, giá, đơn vị, `日付`, các tên biến thể 複数売価), chữ trên ô + bbox + mặt/trang, crop của ô và crop rộng (dùng `crop_region`, [crops.rs:15](rust/flyer-check/src/flyer/crops.rs#L15)), top-K mã List gần tên (`symmetric_name_similarity`). Riêng J3 thêm chỉ mục khối chữ của mọi mặt (ID, mặt, trang, chữ) và danh sách ô ¥000.
- **Schema đầu ra** (enum chặt): `{"answers":[{"finding_id","label?","list_code?","same_product?","price_on_flyer?","price_matches?","found_cell?","checked_faces?","reason"}]}`. Rust kiểm lại: `finding_id` lạ, thiếu dòng, enum sai, `list_code` không có trong snapshot, `found_cell` không có trong chỉ mục ⇒ dòng đó dùng heuristic (dự phòng).
- **Tìm codex:** `FLYER_CHECK_CODEX`, rồi `PATH`, rồi `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin\codex.exe`. Không tìm thấy hoặc chưa đăng nhập thì tự về `off` và in một dòng stderr; máy khách chạy y như hiện nay.
- **Cấu hình** (không đi qua lệnh chuẩn): biến môi trường `FLYER_CHECK_MACHINE_JUDGE*`, hoặc file `machine-judge.json` tìm giống `store-editions.json` (cạnh exe, các thư mục cha, thư mục hiện tại):

```json
{ "mode": "sync", "model": "gpt-6-luna", "effort": "high",
  "compare_model": "gpt-6.1-sol", "compare_effort": "high",
  "scope": ["labels", "identity"], "workers": 4, "batch": 8, "timeout_s": 180,
  "image_max_px": 1600 }
```

`mode`: `off` | `sync` | `async`. Mặc định là `off` cho tới khi qua cổng GĐ4. `compare_model` để trống hoặc `null` thì không chạy so sánh.

### 4.1 Chế độ so sánh hai model

Có hai cách so, dùng chung một bộ code:

| Cách | Làm gì | Dùng khi |
|---|---|---|
| **A. So trong một lần chạy** (`compare_model`) | Mỗi lô được gửi cho cả hai model **cùng lúc**, cùng gói dữ liệu và cùng ảnh. Báo cáo, PDF và số đếm chỉ lấy theo `model`. Kết quả của `compare_model` không bao giờ chạm vào báo cáo. | Đo nhanh chất lượng hai model trên cùng câu hỏi, giữ nguyên báo cáo nghiệp vụ |
| **B. Hai lần chạy đầy đủ** | Chạy job hai lần vào **hai thư mục kết quả mới**, mỗi lần một bản sao store riêng, lần lượt đặt `model` là `gpt-6-luna` rồi `gpt-6.1-sol`. Claude kiểm chứng cả hai như bình thường. | So trọn quy trình, gồm cả việc Claude còn phải `disagree` bao nhiêu dòng sau mỗi model |

Đầu ra của cách A nằm ở `<job>\内部データ\machine-judge\compare.md` và `compare.json`. Mỗi dòng của mỗi `finding_id` có các cột: kết luận heuristic, kết luận `model`, kết luận `compare_model`, lý do của từng model, và `AI kiểm chứng` của Claude (điền thêm sau lần chạy `--ai-review`). Đầu bảng có các số tổng: hai model trùng nhau, khác nhau, mỗi model khác heuristic, mỗi model trùng Claude, thời gian và số lô lỗi của từng model.

- Bộ nhớ đệm tách theo model (khoá có tên model), nên chạy lại `--ai-review` không gọi lại model nào.
- Cách A gần như không tăng thời gian chờ vì hai model chạy song song, nhưng **tốn gấp đôi quota**. Ở `sync`, exe chờ cả hai model xong (có hạn `timeout_s`); `compare_model` quá hạn thì chỉ ghi `timeout` vào bảng so sánh, báo cáo không bị ảnh hưởng.
- Cách B dùng cho cổng GĐ4. Cách A dùng hằng ngày khi muốn theo dõi chất lượng.

## 5. Chạy song song

### 5.1 Trong máy: nhiều tiến trình Codex cùng lúc

- **Chia lô cố định:** sắp dòng theo `finding_id` rồi cắt theo `batch`. Nội dung từng lô không phụ thuộc số luồng; `workers` chỉ đổi *thứ tự chạy*. Ghép kết quả theo `finding_id` ⇒ đầu ra giống hệt chạy tuần tự với cùng câu trả lời.
- Dùng `std::thread::scope` với một hàng đợi lô, mỗi lô một `codex.exe`. Quá hạn thì `taskkill /T /F` và thử lại 1 lần. Vẫn lỗi thì lô đó dùng heuristic và được ghi vào `stats.machine_judge.fallback`.
- **Bộ nhớ đệm** `<job>\内部データ\machine-judge\cache.json`, khoá = `sha256(gói lô + model + effort + rules_sha256)`. Các lần chạy lại trong cùng thư mục job (`--ai-review`, `--flyer-stores`) dùng lại đáp án đã có ⇒ **kết luận máy không đổi giữa lúc Claude xem báo cáo và lúc áp `ai-review.json`**. Đây là điều kiện bắt buộc để không lệch kết quả, vì LLM không deterministic.
- Hai mặt A/B vẫn tuần tự như cũ. Codex chạy sau `combine_reports` và trước `apply_ai_review_arg` ([main.rs:778](rust/flyer-check/src/main.rs#L778), bản một mặt ở [main.rs:1358](rust/flyer-check/src/main.rs#L1358)).

### 5.2 Giữa hai model: Codex (máy) chạy chồng với Claude (AI kiểm chứng)

**Phụ thuộc:** Claude kiểm chứng *kết luận máy*. Nếu Codex đổi kết luận sau khi Claude đã xem thì câu của Claude không còn nói về đúng kết luận đang in. Còn một phụ thuộc chéo: luật nhãn ô chờ ¥000 (Bước 2, mục 1) dựa vào tập ①, nên khi ① đổi thì các dòng ② là nhãn ô chờ cũng phải xem lại.

**`sync`** (chế độ bật đầu tiên): exe chờ Codex xong rồi mới ghi báo cáo, nên Claude chỉ thấy báo cáo cuối và không thể lệch. Nhược điểm: thời gian Codex cộng thẳng vào lần chạy đầu. Cần lưu ý timeout lệnh Bash của Claude Code (mặc định 2 phút, tối đa 10 phút); đo ở GĐ0.

**`async`** (chạy chồng, chỉ bật khi qua cổng ở §7):

1. **Lần chạy đầu:** exe ghi báo cáo v1 (heuristic) như hiện nay, ghi `内部データ\review-basis.json` (chữ ký kết luận của từng `finding_id` mà v1 đang in), khởi động tiến trình nền `flyer-check machine-judge --job <dir>` rồi thoát. Tiến trình nền phải tách rời (`DETACHED_PROCESS`) và có stdin/stdout/stderr = null, nếu không lệnh Bash của Claude sẽ treo vì chờ pipe đóng. Claude bắt đầu kiểm chứng v1 ngay, **song song với Codex**.
2. **Lần chạy `--ai-review`:** exe chờ Codex xong (có hạn; quá hạn thì phần chưa xong dùng heuristic và ghi vào stats), áp Codex, rồi so chữ ký với `review-basis.json`. Dòng nào đổi kết luận máy (mã, mục, nhãn, mặt), cộng các dòng phụ thuộc chéo (② ô chờ khi tập ① đổi), thì **bỏ kết luận Claude cũ của dòng đó** và đưa vào `stats.ai_review.missing`, đồng thời ghi riêng vào `stale` để kiểm toán. Sau đó ghi báo cáo v2 và basis mới.
3. Prompt hiện có đã buộc Claude: `missing` phải rỗng mới được báo hoàn tất. Vì vậy Claude sẽ tự kiểm lại đúng những dòng đó trên v2 rồi chạy lại. **Không cần sửa prompt.** Có thể thêm một câu giải thích về dòng `stale` nếu người dùng đồng ý.
4. **Bất biến** (kiểm bằng test và stats): mọi câu AI trong báo cáo cuối đều được viết trên đúng kết luận máy đang in (`stats.machine_judge.basis_mismatch = 0`). Khi giữ được bất biến này, kết quả tương đương chế độ `sync`.

Thời gian tiết kiệm ≈ `min(T_Codex, T_Claude) − thời gian Claude kiểm lại các dòng stale`. Nếu Codex đổi nhiều dòng thì lợi ích nhỏ, khi đó giữ `sync`.

### 5.3 Ảnh đi qua các luồng như thế nào

Cách máy cắt ảnh hiện nay: ODL (Java) render **mỗi trang đúng một lần** ra PNG. Mọi crop được cắt ngay trong Rust từ ảnh trang đó (`render_clip`, [render.rs:211](rust/flyer-check/src/flyer/render.rs#L211)) rồi co về DPI cần dùng. Ảnh trang đã giải mã nằm trong bộ nhớ đệm dùng chung, có khoá (`PAGE_PIXELS`), nên nhiều luồng cùng cắt crop được mà không phải render lại trang.

Các bước khi chạy đa luồng:

1. **Chia lô (một luồng, cố định):** sắp các dòng cần hỏi theo `finding_id`, mỗi lô `batch` dòng (mặc định 8). Mỗi dòng có 2 ảnh: crop ô (bbox + lề 24pt, 200 DPI) và crop rộng (ô cùng vùng xung quanh, để thấy ô bên cạnh, khung ngày, nhãn ô chờ). Một lô vì vậy có khoảng 16 ảnh. Chiều dài nhất của ảnh được giới hạn bởi `image_max_px`. Riêng J3 thêm ảnh thu nhỏ của cả trang (cũng giới hạn kích thước) để model tìm được trên mọi mặt.
2. **Chuẩn bị lô (nhiều luồng):** mỗi luồng nhận một lô, cắt crop vào `<job>\内部データ\machine-judge\<lô>\img\` và ghi `packet.json` (chữ, bản ghi List, bbox, đường dẫn ảnh). Ghi xong thì ảnh **không bị sửa nữa**, nên không có tranh chấp file.
3. **Gửi lô (nhiều tiến trình):** lô chuẩn bị xong được đưa ngay vào hàng đợi gửi, **không chờ các lô khác cắt ảnh xong** (kiểu dây chuyền: lô 1 đang được model phân tích thì lô 2, 3 vẫn đang cắt ảnh). Mỗi lô chạy một `codex.exe exec … -i ảnh1 -i ảnh2 …`. Codex tải ảnh và câu hỏi của lô đó lên OpenAI trong cùng một yêu cầu, model đọc ảnh và trả JSON đúng schema. Lúc này luồng của exe chỉ ngồi chờ tiến trình con, nên CPU không phải giới hạn; giới hạn thật là quota và tốc độ API, vì vậy `workers` mặc định là 4.
4. **Chạy so sánh hai model:** cùng một lô (cùng `packet.json`, cùng ảnh) được tạo thành **hai việc trong hàng đợi**, mỗi việc cho một model. Việc của model chính được ưu tiên lấy trước. Ảnh chỉ cắt một lần cho cả hai model.
5. **Gom kết quả (một luồng):** chờ mọi lô xong (hoặc quá hạn), kiểm schema từng lô, ghép theo `finding_id`, rồi mới áp vào báo cáo. Lô nào xong trước hay sau không ảnh hưởng gì, vì việc áp chỉ bắt đầu khi đã gom đủ và luôn đi theo thứ tự `finding_id`.

```
luồng chuẩn bị:   [cắt ảnh L1][cắt ảnh L2][cắt ảnh L3][cắt ảnh L4] …
codex (4 tiến trình):      [L1 luna ──────][L1 sol ──────]
                                   [L2 luna ──────][L2 sol ──────]
                                           [L3 luna ──────] …
gom + áp:                                                      [ghép theo finding_id → báo cáo]
```

Vì sao đa luồng không làm lệch kết quả:

- Nội dung lô (dòng nào, chữ gì, ảnh nào) được quyết định **trước khi** chạy song song và không phụ thuộc số luồng. Mỗi tiến trình `codex exec` là một phiên riêng (`--ephemeral`), không thấy câu hỏi hay câu trả lời của lô khác.
- Báo cáo chỉ được dựng sau khi đã gom đủ, theo thứ tự `finding_id`.
- Đáp án được lưu vào bộ nhớ đệm, nên các lần chạy lại dùng đúng đáp án cũ.
- Test bắt buộc: `workers=1` và `workers=4` (có và không có `compare_model`) dùng cùng bộ nhớ đệm phải cho `machine-judge.json` và báo cáo **giống hệt từng byte**. Với bộ nhớ đệm trống, chênh lệch giữa hai lần chạy chỉ đến từ việc model trả lời khác nhau, không đến từ đa luồng; con số này được đo riêng ở cổng "độ ổn định".

Ở chế độ `async`, Claude đọc crop của mình trong `切り抜き画像` còn Codex đọc ảnh trong `内部データ\machine-judge`. Hai bên không ghi vào file của nhau.

Cần đo ở GĐ0: kích thước ảnh nhỏ nhất mà model vẫn đọc đúng chữ giá và xuất xứ cỡ nhỏ; số ảnh mỗi lô trước khi model bắt đầu đọc kém; số tiến trình song song trước khi bị giới hạn tốc độ.

## 6. File dự kiến sửa

| File | Thay đổi |
|---|---|
| `rust/flyer-check/src/machine_judge.rs` *(mới)* | Dựng gói, chia lô, dây chuyền cắt ảnh → gửi (§5.3), pool luồng, gọi codex, cache theo model, kiểm schema, lớp phủ, bảng so sánh hai model (`compare.md` / `compare.json`), subcommand `machine-judge` cho `async` |
| `rust/flyer-check/judge/rules.vi.md`, `answer.schema.json` *(mới)* | Đoạn luật chép nguyên văn từ PROMPT, nhúng bằng `include_str!`. Có test so khớp với file PROMPT để luật không bị trôi |
| [report.rs](rust/flyer-check/src/report.rs) | `apply_machine_judge`, lớp heuristic trong `restore_machine`, dòng stale → `missing`, dòng báo cáo `Máy (Codex …)` |
| [models.rs](rust/flyer-check/src/models.rs) | `Finding.heuristic`, `Finding.machine_judge` (model, nhãn, lý do) |
| [report_labels.rs](rust/flyer-check/src/report_labels.rs) | Nhãn vi/ja |
| [main.rs](rust/flyer-check/src/main.rs), [lib.rs](rust/flyer-check/src/lib.rs) | Đọc cấu hình, gọi trước `apply_ai_review_arg`, đăng ký subcommand |
| `rust/flyer-check/tests/machine_judge.rs` *(mới)* | Codex giả (`FLYER_CHECK_CODEX` trỏ tới chương trình trả JSON cố định, có độ trễ ngẫu nhiên để xáo thứ tự xong): workers=1 và 4, có và không có `compare_model`, cho báo cáo giống hệt từng byte; `compare_model` không chạm báo cáo; quá hạn → dự phòng, áp lặp idempotent, `finding_id` không đổi, stale → `missing`, `off` giống hệt exe cũ |

**Không sửa:** `reconcile.rs`, `unlisted_hints.rs` (giữ làm dự phòng), `store_box.rs`, `annotation.rs` (màu đi theo mục), `web-ui/`, `PROMPT-*.md`. `CLAUDE.md` có thể thêm một dòng về yêu cầu Codex, nhưng sẽ hỏi trước.

## 7. Giai đoạn và cổng kiểm

| GĐ | Việc | Cổng để đi tiếp |
|---|---|---|
| **0. Thử nghiệm** (không sửa repo; script đặt trong `tmp/`) | Chạy lệnh §4 trên Windows: schema, ảnh, `--ignore-user-config` + đăng nhập, `read-only`, tắt web search, 4 và 8 tiến trình cùng lúc (SQLite trong `~/.codex` có bị khoá không), thời gian mỗi lô, kích thước ảnh và số ảnh mỗi lô (§5.3). Đo baseline: thời gian exe, thời gian Claude kiểm chứng, số dòng Claude `disagree`. Cho `gpt-6-luna` và `gpt-6.1-sol` trả lời **song song** đúng các dòng Claude từng `disagree` (ví dụ 16 dòng của 1031 日常型版) và một mẫu dòng Claude `agree`. | Lệnh chạy ổn định. Có bảng so sánh hai model để người dùng chọn `model` / `compare_model` **trước khi** viết code. |
| **1. J1, `sync`** | Nhãn ② | Các cổng chung bên dưới |
| **2. J2 + J3, `sync`** | Quyết định danh tính/giá và có mặt | Các cổng chung. Mọi dòng bị đổi mục đều được soát tay. |
| **3. `async`** *(tuỳ chọn)* | Chạy chồng với Claude, cơ chế stale | `basis_mismatch = 0` trên cả 3 bộ dữ liệu, và tổng thời gian giảm thật |
| **4. Bật mặc định** | So hai model bằng cách B (§4.1) trên 3 bộ dữ liệu; chọn `model`; đặt `mode` = `sync` (hoặc `async`) | Người dùng duyệt bảng so sánh |

**Cổng chung cho mỗi GĐ** (theo quy trình sửa Flyer Check đã chốt):

- Sao lưu trước khi sửa (xem §8).
- `call env\setup-env.cmd`, `cargo build --release --offline`, `cargo test` xanh (test mới và toàn bộ test cũ).
- Chạy PDF thật bằng exe cũ và exe mới vào **thư mục kết quả mới**, mỗi bên dùng **một bản sao `.flyer-check/store` riêng** (vì `finding_id` phụ thuộc store). So theo từng mã List: mục, màu, số đếm. `stats.ai_review.missing` và `unknown_finding_ids` phải rỗng.
- `mode=off` phải cho kết quả giống hệt exe cũ (trừ `checked_at`). Đây là bằng chứng hoàn tác được.
- Độ ổn định: chạy hai lần với cache trống, tỷ lệ trùng kết luận ≥ 95% (ngưỡng đề xuất). `workers=1` và `workers=4` với cùng cache phải cho kết quả giống hệt.
- Chất lượng: số dòng Claude phải `disagree` giảm so với heuristic, và không dòng ① thiếu thật nào bị Codex đẩy khỏi ① sai. Khuyến nghị người phụ trách đánh dấu một bảng `golden-export` cho một kỳ để có đáp án thật (repo hiện chưa có).

## 8. Sao lưu và hoàn tác

- Trước khi sửa: `backup\<YYYYMMDD>_codex-machine-judge\` chứa các file sẽ sửa, `flyer-check.exe` đang chạy kèm `libunwind.dll`, `SHA256SUMS-before/after.txt`, `README-HOAN-TAC.txt`. Ghi đường dẫn launcher: `start-web-ui.cmd` → `env\node\node.exe web-ui\server\src\cli.mjs` → `rust\flyer-check\target\release\flyer-check.exe`.
- **Hoàn tác nhanh, không cần build:** đặt `mode: "off"` (hoặc `FLYER_CHECK_MACHINE_JUDGE=off`).
- **Hoàn tác hẳn:** chép lại các file và exe từ thư mục backup.
- Không đụng PDF nguồn, store gốc, báo cáo cũ.

## 9. Rủi ro và câu hỏi cần người dùng chốt

| Rủi ro | Xử lý |
|---|---|
| `gpt-6-luna` là dòng nhanh/rẻ, có thể không phán đoán tốt hơn | Quyết bằng số liệu GĐ0/GĐ4; model đổi được qua cấu hình |
| Dữ liệu tờ rơi và List (chữ, crop) được gửi lên OpenAI, ngoài Anthropic (Claude) như hiện nay | **Người dùng đã đồng ý 2026-10-03.** Ghi model và nơi nhận dữ liệu vào `stats.machine_judge` |
| Quota hoặc giới hạn tốc độ khi 4 tiến trình chạy cùng lúc; chế độ so sánh tốn gấp đôi | Backoff, giảm `workers`, chỉ bật `compare_model` khi cần đo |
| Codex CLI đổi định dạng giữa các phiên bản | Ghi `codex --version` vào stats; yêu cầu tối thiểu 0.155 |
| Lệnh Bash của Claude quá hạn khi `sync` chạy lâu | Đo ở GĐ0; quá lâu thì dùng `async` hoặc giảm phạm vi |
| Máy khách không có Codex hoặc chưa đăng nhập | Tự về `off`, chạy như hiện nay |
| Comment ở [report.rs:2062](rust/flyer-check/src/report.rs#L2062) nhắc `web-ui/server/src/report-preview.mjs`, nhưng file này không còn | Chỉ ghi nhận, không sửa trong đợt này |

**Đã chốt (2026-10-03):**

1. Gửi chữ và crop tờ rơi/List lên OpenAI (Codex): **đồng ý**.
2. Model: làm chế độ chạy hai model để so sánh (§4.1). `gpt-6-luna` là `model`, `gpt-6.1-sol` là `compare_model` trong lúc đo; chọn model chính sau GĐ0/GĐ4.
3. Đa luồng khi gửi ảnh: xem §5.3.

**Còn mở:** ở chế độ `async`, có thêm một câu giải thích về dòng `stale` vào prompt không? Không thêm thì prompt vẫn đúng. Chỉ cần chốt khi tới GĐ3.
