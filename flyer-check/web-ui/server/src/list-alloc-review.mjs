// Claude review cho trang 掲載商品リスト (người dùng 2026-10-28: "thêm claude review để lấy kết quả chuẩn xác hơn";
// review mọi dòng, tự chạy mỗi lượt). Sau khi exe lập bảng, Claude đối chiếu dòng chương trình ghi với dữ liệu chương
// trình đọc từ List (review-input.json: mọi số 枝番 của mã) và trả về các thao tác sửa. Server áp các thao tác lên
// result.json, ghi giá trị cũ vào `ai` của dòng, rồi gọi exe dựng lại file Excel. Review lỗi thì giữ kết quả của chương trình.
//
// v2 — 差分リスト (DPT分類付き), người dùng 2026-11-02 (hợp đồng tmp/list_alloc_impl/diff_v2/CONTRACT-v2.md §6): một bảng
// chung cho cả 号, mỗi mã đúng một dòng ở mục ngày / 削除 / 枝番のみ更新. Claude chỉ được đổi ô 商品名 / 金額 / 変更内容 và
// chuyển dòng giữa các mục NGÀY. Không thêm / bỏ dòng, không đổi 追加/変更/削除, không chuyển vào / ra 削除 hay 枝番のみ更新:
// chương trình quyết định theo màu ô cửa hàng và dấu ×印 đọc từ PDF, Claude không thấy được. Review chỉ chạy ngay sau exe
// nên chỉ gặp kết quả v2; kết quả v1 (3 bản) không review.
// v2b (người dùng 2026-11-02 "giữ lại check 【日常版（IY3店舗含む）】, 【郊外小型版】, 【毎日来店型版】 như cũ", hợp đồng
// tmp/list_alloc_impl/diff_v2/CONTRACT-v2b-editions.md): result.json có thêm `editions` (3 bản bên cạnh bảng chung, cùng
// dạng mục / dòng). Claude vẫn chỉ review bảng chung; thao tác đã áp lan sang dòng cùng mã của từng bản (`spreadTo`).
// v3 — đầu vào Excel (người dùng 2026-11-02, hợp đồng tmp/list_alloc_impl/diff_v2/CONTRACT-v3-excel.md): số của mã có thể
// đến từ file Excel .xlsx (một dòng Excel = một số; list 「<file>.xlsx・<n>行」). Câu hỏi nói rõ dữ liệu của số Excel
// (page_text = chữ của dòng 「tên cột: giá trị」, change_box = tên các cột tô 変更 / 対象外データ…) và luật 変更内容 / 金額
// riêng của Excel (§2.1, §2.2); phần áp thao tác không đổi.
// v4 — chỉ Excel, không còn 号 (người dùng 2026-11-02, hợp đồng tmp/list_alloc_impl/diff_v2/CONTRACT-v4-excel-only.md): 号
// của result.json là 号 nội bộ exe lấy từ ngày 日替 sớm nhất của các file Excel (có thể rỗng); câu hỏi nói rõ điều đó.
// Phần luật PDF trong câu hỏi giữ nguyên (không còn gặp, không hại).
// v5 — so trực tiếp các file Excel (người dùng 2026-11-02, bản thiết kế phía Nhật; hợp đồng
// tmp/list_alloc_impl/diff_v2/CONTRACT-v5-excel-compare.md §5): result.json `mode` = 'compare' khi có nhóm ≥ 2 file Excel cùng
// 実施店パターン (`compare`: pattern, files theo 作成日時). Dòng của nhóm đó do chương trình so GIÁ TRỊ từng ô giữa các file
// (không theo màu ô); câu hỏi nói rõ điều đó (`compareNote`): Claude chỉ sửa khi sai rõ ràng so với dữ liệu, không viết lại
// 変更内容 theo kiểu PDF / màu ô. Phần áp thao tác không đổi.
//
// Cách của hệ thống kiểm tờ rơi (người dùng 2026-10-28 "lấy cách xử lý list pdf ở hệ thống cũ"): chương trình đọc PDF —
// kể cả ô cửa hàng tô xám theo màu tô trong file —, Claude chỉ đọc chữ / dữ liệu đã trích, KHÔNG mở ảnh trang (bản đầu mở
// từng trang PDF: một lượt 164 mã tốn ~20% hạn mức phiên 5 giờ). Mỗi nhóm mã một phiên Claude (Agent SDK, chạy song
// song), không có công cụ nào, một lượt hỏi đáp; kết quả trả bằng structured output (REVIEW_SCHEMA).
import { query } from '@anthropic-ai/claude-agent-sdk';
import os from 'node:os';
import { claudePath, config } from './paths.mjs';

const cfg = config.listAllocReview ?? {};
export const reviewSettings = {
  enabled: cfg.enabled !== false,
  model: cfg.model || config.defaultModel || undefined,
  effort: cfg.effort || 'medium',
  // Số mã mỗi phiên Claude và số phiên chạy cùng lúc.
  chunkSize: cfg.chunkSize || 40,
  concurrency: cfg.concurrency || 4,
  // Một phiên quá hạn này thì dừng (các mã của phiên đó giữ kết quả chương trình).
  chunkTimeoutMs: (cfg.chunkTimeoutMinutes || 20) * 60 * 1000,
};

// Ô Claude được đổi: 商品名, 金額, 変更内容 (mọi dòng) và mục ngày (chỉ dòng đang ở mục ngày).
const FIELDS = ['name', 'price', 'change', 'day'];
// 変更内容 nhiều số (mỗi số một dòng 【MM/DD HH:MM】…) có thể dài.
const TEXT_MAX = 2000;

const REVIEW_SCHEMA = {
  type: 'object',
  properties: {
    checked: { type: 'array', items: { type: 'string' }, description: 'key của mọi mã đã xem xong (kể cả mã không sửa gì)' },
    ops: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          key: { type: 'string' },
          op: { type: 'string', enum: ['set'] },
          field: { type: 'string', enum: FIELDS },
          value: { type: 'string' },
          reason: { type: 'string' },
        },
        required: ['key', 'op', 'field', 'value', 'reason'],
      },
    },
  },
  required: ['checked', 'ops'],
};

const keyOf = (no, list) => `${no}｜${list}`;
// Khoá của dòng = khoá của review-input.json (exe ghi `key`); thiếu thì dựng lại từ số + trang List của số mới nhất (dòng
// cuối của ô リスト khi mã có nhiều số).
const rowKey = (r) => (typeof r?.key === 'string' && r.key ? r.key : keyOf(r?.no, String(r?.list ?? '').split('\n').at(-1)));

// Kết quả v2 (差分リスト, một bảng chung).
const isV2 = (r) => !!r && typeof r === 'object' && Number(r.schema) >= 2 && Array.isArray(r.sections);

// Mỗi dòng của result là một mã: where = 'day' (mục ngày `day`) / 'deleted' (削除) / 'branch_only' (枝番のみ更新), kèm
// các ô chương trình ghi.
export function codesOf(result) {
  const codes = new Map();
  const add = (where, day, r) => {
    const key = rowKey(r);
    if (codes.has(key)) return;
    const row = { kind: r.kind, dpt: r.dpt, cls: r.cls, name: r.name, price: r.price, change: r.change, list: r.list };
    codes.set(key, { key, no: r.no, where, ...(day ? { day } : {}), row });
  };
  for (const s of result.sections ?? []) for (const r of s.rows ?? []) add('day', s.label, r);
  for (const r of result.deleted ?? []) add('deleted', null, r);
  for (const r of result.branch_only ?? []) add('branch_only', null, r);
  return [...codes.values()];
}

// Dữ liệu List của một mã cho câu hỏi: chỉ `versions` để không gửi trùng chữ trang; exe cũ chưa ghi `versions` thì gửi
// nguyên mục. Theo màu ô / trang PDF: `versions` = mọi số, cũ → mới (số cuối = latest, số áp cuối = previous). So trực tiếp
// các file Excel (v5, CONTRACT-v5 §4–§5): `versions` = các số dùng trong 変更内容 (như cột リスト) — khi các file sau không
// đổi ô nào (cùng 枝番) thì số cuối là số của file trước số mới nhất (giá trị ô như nhau), không phải `latest`.
function listData(input, key) {
  const c = input?.codes?.[key];
  if (!c) return null;
  return Array.isArray(c.versions) && c.versions.length ? { versions: c.versions } : c;
}

// Nhóm file Excel so trực tiếp của result (v5): [{ pattern, files }] có ≥ 2 file; result cũ / mode 'color' → [].
function compareGroups(result) {
  if (result?.mode !== 'compare' || !Array.isArray(result.compare)) return [];
  return result.compare.filter((g) => Array.isArray(g?.files) && g.files.length >= 2);
}

// Đoạn câu hỏi cho lượt có nhóm file Excel so trực tiếp (v5, CONTRACT-v5 §3–§5); không có nhóm nào → ''.
function compareNote(result) {
  const groups = compareGroups(result);
  if (!groups.length) return '';
  const list = groups.map((g) => `- 実施店パターン ${g.pattern || '—'}: ${g.files.join(' → ')}`).join('\n');
  return `

SO TRỰC TIẾP CÁC FILE EXCEL (lượt này: mode = compare). Các nhóm file Excel cùng 実施店パターン, xếp theo 作成日時 (file đầu = gốc
so sánh, file cuối = mới nhất):
${list}
Mã của các file trên (list 「<file>.xlsx・<n>行」 thuộc một nhóm) KHÔNG tính theo màu ô và KHÔNG theo luật 5 ở trên: mỗi file Excel
là bản đầy đủ của List, chương trình so GIÁ TRỊ từng ô của mã giữa các file (mọi cột trừ 行番号 / 商提リストNo. / 枝番 / 更新 /
実施G数 — 実施G数 đổi KHÔNG ghi vào 変更内容 và không làm mã lên bảng; gồm
cả dòng phụ BM1 / 複1…; chỉ khác khoảng trắng / xuống dòng = bằng; cửa hàng theo ô 「○」, cột / ô thiếu ≡ ×):
- kind / mục (chương trình quyết định, KHÔNG đổi): có ở file mới nhất mà không có ở file gốc → 追加 (số mới nhất tô 対象外 → 削除);
  có ở file gốc mà không còn ở file mới nhất → 削除; số của file mới nhất tô 対象外 mà file trước có số không 対象外 → 削除; lưới cửa hàng của file mới nhất có
  ô mà không còn ô 「○」 nào, file trước có → 削除 (lưới trống hết = không đọc được lưới: không 削除, chương trình cảnh báo riêng);
  có ô khác giá trị → 変更 — riêng khi lưới của MỌI file trước có ô mà không ô 「○」 nào, còn file mới nhất có 「○」 (không 対象外)
  → 追加 (× hết → có ○, ngược với luật 削除 trên); chỉ 枝番 khác → mục 枝番のみ更新. Ngoài các luật 削除 đó màu 対象外 không đổi kind.
  「Lưới」 ở đây chỉ gồm các cửa hàng ĐƯỢC ĐỌC của lượt (gray / stores_on_grid).
- 変更内容 do chương trình so từng ô: 追加 (mã mới) → trống; 追加 vì × hết → có ○ → ghi các bước như 変更 (vd 「枝番 00→00：実施店：追加
  202下板橋」) — KHÔNG xoá, KHÔNG đổi kind; 削除 → 「枝番 {số cuối}：最新のリスト（MM/DD HH:MM）に記載なし」,
  「枝番 {b}：対象外データ」 (mã mới đã 対象外), 「枝番 {a}→{b}：対象外データ」, 「枝番 {a}→{b}：（全店舗×）」 hoặc — khi còn cửa hàng KHÔNG ĐỌC
  vẫn ○ trong file (dòng 「未使用店○」 của số mới nhất) — 「枝番 {a}→{b}：（読込店舗すべて×）」; 変更 / 枝番のみ → mỗi bước giữa hai file liền nhau có mã một dòng
  「枝番 {cũ}→{mới}：{mục}／{mục}…」, mục = 「{tên cột} {cũ}→{mới}」 theo thứ tự cột (giá trị rỗng 「（空欄）」, dài thì cắt 80 ký
  tự + 「…」), các cột giá + dòng phụ gộp thành 「金額 {cũ}→{mới}」 khi chuỗi 金額 khác, cửa hàng → 「実施店：追加 …、削除 …」 (quá
  10 cửa hàng → 「N店舗」), số mới chuyển sang 対象外 → mục đầu 「対象外データ」, không mục nào → 「内容変更なし」; nhiều bước →
  mỗi dòng thêm 【MM/DD HH:MM】 (作成日時 của file mới hơn). リスト = các số dùng trong 変更内容, cũ trước.
- Với các mã này, change_box / prev_edaban và các dòng 「状態」「変更箇所」 trong page_text là MÀU ô của từng file so với lần xuất
  trước CỦA FILE ĐÓ (không phải giữa các file của lượt): KHÔNG dùng để sửa 変更内容. list.versions = các số dùng trong 変更内容
  (page_text = giá trị ô; như cột リスト — khi các file sau không đổi ô nào, số cuối là số của file trước file mới nhất, giá trị
  như nhau: không phải lỗi). Chỉ sửa 変更内容 / 商品名 / 金額 / mục ngày khi SAI RÕ RÀNG so với giá trị ô trong page_text; không viết
  lại 変更内容 theo kiểu PDF hay theo màu ô.`;
}

function prompt(result, chunk, input) {
  const codes = chunk.map(({ key, where, day, row }) => ({ key, where, ...(day ? { day } : {}), row, list: listData(input, key) }));
  return `Bạn là người kiểm tra kết quả của chức năng 掲載商品リスト — 差分リスト (DPT分類付き): MỘT bảng chung cho cả 号, mỗi
mã List (リスト番号) đúng MỘT dòng. Chương trình đã đọc các file List (PDF và / hoặc Excel .xlsx) và lập bảng. Với mỗi mã
dưới đây bạn có: dòng chương trình ghi (row; where = mục của dòng: "day" = mục ngày \`day\`, "deleted" = 削除, "branch_only" =
枝番のみ更新) và dữ liệu chương trình trích từ trang List / dòng Excel (list.versions = mọi số 枝番 của mã trong các List được dùng, cũ → mới; số cuối là số mới
nhất). Nhiệm vụ: đối chiếu từng ô với dữ liệu List và sửa ô sai. Chỉ sửa khi dữ liệu List cho thấy chương trình sai; đúng
thì để nguyên.

Kỳ: ${result.issue ? `${result.issue}号` : '— (không có ngày 日替)'} (${result.period || ''}) — ${result.title || ''}
Dữ liệu List của mỗi số (list.versions[i]):
- no (リスト番号-枝番), list (file・trang), name, dpt (DPT), cls (分類), dept, price_ex (売価 chưa thuế), price_in, unit,
  multi_prices (複数売価: qty, ex, inc, unit), group_prices (差替え価格 theo nhóm ①…: group, ex, inc), group_price,
  discount_pct, day_spec / section (日替 → mục ngày), dept_theme, maker_or_origin.
- cancelled: số có dấu ×印 lớn gạch chéo cả trang (= 内容変更なし: chỉ đổi 枝番) — chương trình đọc từ hình vẽ trong PDF, TIN ĐƯỢC.
- gray / stores_on_grid: ô cửa hàng tô xám / số cửa hàng trên lưới — đọc từ màu tô trong PDF, TIN ĐƯỢC.
- change_box: chữ của ô 「変更 内容」 in trên trang ("" = ô trống); prev_edaban: chữ số in ở 「前回出力枝番 = NN」 ("" nếu
  không có); print_time: giờ lượt in 「MM/DD HH:MM」 theo dấu YO trong tên file ("" nếu không có).
- page_text: chữ trích từ trang (đã bỏ lưới cửa hàng). Chữ theo thứ tự trích nên có thể rời rạc / xuống dòng giữa từ;
  trường đã tách (name, price…) có thể sai do trích nhầm: page_text là căn cứ cuối. Ô 「変更 内容」 trong page_text là dòng
  chữ ngay TRƯỚC hai dòng 「変更」「内容」 (không nhầm với nhãn 「日 程 変 更」).

Số đến từ file Excel (.xlsx — bản xuất CEMGCSVXLS của một 実施店パターン, chụp cả List tại 作成日時; nhận ra bằng list
「<file>.xlsx・<n>行」, vd 「３６土6510102213 1.xlsx・121行」 = dòng 121 của file): mỗi số là MỘT dòng Excel, không có trang PDF,
không có ô 「変更 内容」 hay 「前回出力枝番」. Các trường trên có cùng nghĩa, riêng:
- page_text: chữ của dòng Excel — trước hết là các dòng chương trình ghi (vd 「[Excel] <file> 行<n>」, 「作成日時 …」,
  「前回作成日時 …」, 「状態 追加|変更|対象外|なし」, 「変更箇所 …」, 「更新 …」, 「金額 …」), rồi mỗi ô có chữ một dòng
  「tên cột: giá trị」 (vd 「チラシ商品名: 味の素 ほんだし(450g)」, 「日替: 11/7（土）・8（日）」, 「販売売価（本体価格）: 1,480」,
  「売価差替（本体価格）: 1,280」). Bậc 複数売価 là các dòng phụ 「BM1」「複1」… của mã (商品説明 = nhãn bậc, 販売売価（本体価格） = giá).
- change_box: chương trình dựng từ MÀU ô (bạn không thấy màu — TIN ĐƯỢC): tên các cột tô màu 変更データ ngoài 枝番 (theo thứ tự
  cột, nối 「、」; cột 売込み情報撮影方法 ghi 「撮影方法」, mọi cột cửa hàng gộp là 「実施店」), hoặc 「対象外データ」 (dòng tô hồng
  対象外), hoặc 「追加データ」 (dòng 追加 tô xanh mà 枝番 ≥ 01); "" = chỉ ô 枝番 đổi.
- cancelled: dòng 対象外データ (tô hồng) — đứng ở chỗ dấu ×印 của PDF; gray / stores_on_grid: cửa hàng ghi 「×」 / mọi cột cửa
  hàng có 「○」「×」 — đọc từ ô Excel, TIN ĐƯỢC.
- Dòng 「[Excel] 未使用店○: <mã>・<mã>…」 trong page_text: các cửa hàng KHÔNG ĐỌC ở lượt này (người dùng bỏ tích trên trang, hoặc
  cửa hàng chưa hoạt động) mà ô vẫn là ○. Ô ○ / × của các cửa hàng này không tính: chúng đã bị bỏ khỏi gray / stores_on_grid
  và khỏi hai dòng 「実施店: ○ N店舗／× M店舗」「実施店（×）: …」 của page_text (hai dòng này CHỈ đếm cửa hàng được đọc); riêng ô
  「実施店舗数」 là giá trị cột của file nên vẫn đếm cả chúng. Mục 「実施店：追加 …、削除 …」 của 変更内容 CHỈ được có cửa hàng được
  đọc: tuyệt đối KHÔNG thêm cửa hàng nằm trong 「未使用店○」 hay cửa hàng không có trong dữ liệu của lượt, kể cả khi 実施店舗数 hoặc
  danh sách 「未使用店○」 của hai file khác nhau. Khi 実施店舗数 hay 実施店 chỉ đổi vì các cửa hàng này thì KHÔNG thêm mục
  実施店舗数 / 実施店 vào 変更内容 (chương trình đã cố ý bỏ); không nói cửa hàng đó 「bị bỏ」 hay 「không dùng」.
- prev_edaban: 枝番 của mã trong file Excel xuất lần trước (cùng 実施店パターン, 作成日時 đúng 前回作成日時 của file này) khi file
  đó có trong lượt; "" nếu không. print_time: 作成日時 của file 「MM/DD HH:MM」.

Luật của chức năng (giữ đúng các luật này khi sửa):
1. Mỗi mã một dòng, hiện số mới nhất. key = 「<số mới nhất>｜<file・trang của số đó>」.
   kind: lưới cửa hàng của số mới nhất xám hết → 削除; số ĐẦU TIÊN của mã trong các List là 枝番 00 → 追加; còn lại → 変更
   (kể cả khi số đầu là 01 trở lên). Mục: 削除 → 「削除」; 変更 mà MỌI số đều cancelled → 「枝番のみ更新」; còn lại → mục ngày.
   (kind và mục 削除 / 枝番のみ更新 do chương trình quyết định từ màu ô và dấu × — Excel: ô 「○」「×」 và màu dòng: KHÔNG đổi.)
2. Mục ngày = ô 日替 của số mới nhất, ghi như List: 「1日目」「1,2日目」「2日目」「3,4日目」…; trống → 「通し」.
   Excel: cột 日替 ghi ngày (「11/7（土）・8（日）」, 「11/9（月）・10（火）」); ngày của 号 là 1日目 (号 = ngày 日替 sớm nhất trong
   mọi dòng của các file Excel của lượt; 1107 → 11/7 = 1日目, 11/8 = 2日目…), nên 「11/7（土）・8（日）」 → 「1,2日目」; trống →
   「通し」; 日替差替 không đổi mục.
3. 商品名 ghi như tên in trên List (tên chiến dịch / チラシ商品名) của số mới nhất, nối các dòng bị xuống dòng. Excel: cột
   チラシ商品名 (chữ chuẩn hoá NFKC, khoảng trắng liền nhau gộp một dấu cách).
4. 金額 = giá chưa thuế của số mới nhất, dấu phẩy hàng nghìn, 「円」:
   - có 複数売価: mọi mức cùng giá với 売価 → 「{unit} {giá}円」 (vd 「1パック 241円」); còn lại ghi mọi mức nối 「／」
     (vd 「1パック 1人前 999円／1パック 2人前 1,990円」, 「5巻 1パック 500円／10巻 1パック 980円」).
   - có 売価: 「398円」; ô 売価 in 「プロパー」 → 「プロパー {unit} {giá}円」 (vd 「プロパー 1パック 899円」); có 差替え価格
     theo nhóm thì thêm 「（①店のみ 98円／②店のみ 108円）」 theo thứ tự bảng (giá nhóm bằng 売価 vẫn ghi).
   - không 売価: giảm giá in trong ô giá 「20%引」「2割引」 (bỏ 「.0」); giảm giá kèm dòng 「①店のみ」 là của nhóm đó →
     「20%引（①店のみ 30%引）」; không có giảm giá: giá theo nhóm 「①店のみ 298円／②店のみ 318円」, hoặc 「レジにて」, hoặc trống.
   Số từ Excel — KHÁC PDF: KHÔNG chọn / ghi giá theo nhóm cửa hàng (Excel không cho biết cửa hàng nào nhận giá 差替); ghi 売価 +
   giá 差替 như Excel ghi (dòng 「金額 …」 trong page_text là giá chương trình tính), số tiền lấy cột 「…（本体価格）」:
   - có bậc 複数売価: mọi bậc cùng giá với 売価 → 「{販売単位} {売価}円」 (vd 「1パック 241円」); còn lại các bậc
     「{商品説明} {giá}円」 nối 「／」 (vd 「1パック 1人前 999円／1パック 2人前 1,990円」; có 売価 mà không bậc nào cùng giá
     → thêm 「{販売単位} {売価}円」 làm bậc đầu).
   - có 売価 (販売売価（本体価格）): 「{売価}円」; セール = プロパー → 「プロパー {販売単位} {売価}円」; 売価差替（本体価格） có giá →
     thêm 「（差替 1,280円）」, ghi 差替複数あり → thêm 「（差替複数あり）」. Vd 「1,480円（差替 1,280円）」, 「108円（差替複数あり）」.
   - không 売価: 割引 + 割引単位区分 (「％引」 → 「20%引」, 「割引」 → 「2割引」, bỏ 「.0」); 割引差替 có số → thêm 「（差替 30%引）」;
     không 割引 mà 割引区分 = レジにて → 「レジにて」; không có gì → trống.
5. 変更内容: mỗi số của mã một dòng, cũ → mới:
   - 枝番 00 → 「新規（枝番00）」;
   - số khác → 「枝番 {from}→{to}：{nội dung}」: to = 枝番 của số đó (2 chữ số); from = prev_edaban (giữ đúng chữ số in), không
     có thì 枝番 của số liền trước, không có nữa thì 「00」;
   - nội dung: cancelled → 「内容変更なし（×印）」; change_box có chữ → đúng chữ đó (vd 「部門テーマ、価格差替」); không →
     「（変更箇所の記載なし）」; riêng số cuối của dòng 削除 thêm 「（全店舗グレー）」 vào cuối.
   - Mã chỉ một số: 追加 (chỉ số 00) → để trống; còn lại → đúng một dòng. Mã nhiều số: mỗi dòng có tiền tố 「【MM/DD HH:MM】」 =
     print_time của số đó (print_time trống thì không tiền tố), các dòng nối bằng xuống dòng (\\n).
     Vd 「【10/21 14:00】新規（枝番00）\\n【10/22 14:00】枝番 00→01：内容変更なし（×印）」.
   - Số từ Excel: nội dung: cancelled (対象外) → 「対象外データ」 (KHÔNG phải 「内容変更なし（×印）」); change_box có chữ → đúng
     chữ đó (vd 「チラシ商品名」, 「メーカー／ブランド／産地、チラシ商品名」, 「日替」, 「追加データ」); không → 「（変更箇所の記載なし）」.
     from = prev_edaban, không có thì 枝番 của số liền trước; không có nữa thì KHÔNG ghi from: 「枝番 07：チラシ商品名」 (không
     thêm 「00→」). Tiền tố 【MM/DD HH:MM】 = print_time (作成日時 của file).${compareNote(result)}

Các mã cần xem (JSON; row = các ô chương trình ghi, list = dữ liệu List):
${JSON.stringify(codes)}

Trả lời bằng structured output:
- checked: key của MỌI mã đã xem xong.
- ops: các thao tác sửa (không sửa gì thì mảng rỗng). Mỗi thao tác: { key (đúng key ở trên), op: "set", field, value, reason
  (ngắn, tiếng Việt, nêu chỗ thấy trong dữ liệu List) }:
  • field "name" / "price" / "change": value = giá trị mới của cả ô (change nhiều dòng nối bằng \\n);
  • field "day": chuyển dòng sang mục ngày khác — chỉ dòng where = "day"; value = 「N日目」「N,M日目」 hoặc 「通し」.
  KHÔNG được thêm / bỏ dòng, đổi kind (追加 / 変更 / 削除), hay chuyển dòng vào / ra 削除 / 枝番のみ更新: thao tác như vậy bị bỏ.`;
}

// Một phiên Claude cho một nhóm mã: trả { checked, ops } hoặc ném lỗi.
async function claudeChunk({ result, chunk, input, signal }) {
  const abort = new AbortController();
  const stop = () => abort.abort();
  signal?.addEventListener('abort', stop, { once: true });
  const timer = setTimeout(stop, reviewSettings.chunkTimeoutMs);
  try {
    const q = query({
      prompt: prompt(result, chunk, input),
      options: {
        cwd: os.tmpdir(),
        model: reviewSettings.model,
        effort: reviewSettings.effort,
        // Không công cụ nào: mọi dữ liệu nằm trong câu hỏi (không mở PDF / file).
        tools: [],
        settingSources: [],
        permissionMode: 'default',
        canUseTool: async () => ({ behavior: 'deny', message: 'Review không dùng công cụ' }),
        outputFormat: { type: 'json_schema', schema: REVIEW_SCHEMA },
        abortController: abort,
        pathToClaudeCodeExecutable: claudePath,
        env: { ...process.env, CLAUDE_AGENT_SDK_CLIENT_APP: 'marker-ui/list-alloc-review' },
        stderr: (d) => process.stderr.write(`[list-alloc review] ${d}`),
      },
    });
    let final = null;
    for await (const m of q) if (m.type === 'result') final = m;
    if (!final || final.is_error || final.subtype !== 'success') throw new Error(`Claude review lỗi (${final?.subtype ?? 'không có kết quả'})`);
    const out = final.structured_output ?? JSON.parse(String(final.result ?? ''));
    if (!out || !Array.isArray(out.ops)) throw new Error('Claude review không trả về ops');
    return { checked: Array.isArray(out.checked) ? out.checked : [], ops: out.ops, cost: final.total_cost_usd ?? 0, usage: final.usage ?? null };
  } finally {
    clearTimeout(timer);
    signal?.removeEventListener('abort', stop);
  }
}

// Người chạy review có thể thay trong test.
let reviewer = claudeChunk;
export function setReviewer(fn) {
  reviewer = fn ?? claudeChunk;
}

const clip = (v) => String(v ?? '').slice(0, TEXT_MAX);
const DAY_RE = /^(通し|[1-9](,[1-9])*日目)$/;

// Ngày của nhãn mục: 「1,2日目」 → [1, 2]; 「通し」 → null.
const daysOf = (label) => (label === '通し' ? null : String(label).replace(/日目$/, '').split(',').map(Number));
// Nhãn chuẩn (ngày tăng dần, không trùng) như chương trình ghi: 「2,1日目」 → 「1,2日目」.
function dayLabel(value) {
  const days = daysOf(value);
  return days ? `${[...new Set(days)].sort((a, b) => a - b).join(',')}日目` : '通し';
}
// Thứ tự mục ngày như chương trình (day_key, người dùng 2026-11-11): số ngày ít trước, cùng số ngày theo ngày — 1日目,
// 2日目, 3日目, 1,2日目, 2,3日目, 3,4日目, 1,2,3日目…; 通し cuối.
function dayCompare(a, b) {
  const x = daysOf(a);
  const y = daysOf(b);
  if (!x || !y) return (x ? 0 : 1) - (y ? 0 : 1);
  if (x.length !== y.length) return x.length - y.length;
  for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return x[i] - y[i];
  return 0;
}
// Dòng trong mục xếp theo リスト番号 (phần trước 「-」 của số); cùng số giữ thứ tự chương trình (sort ổn định).
const listNo = (r) => String(r?.no ?? '').split('-')[0];

// khoá → chỗ của dòng trong một bảng (bảng chung hoặc một bản của `editions`, cùng dạng sections / deleted / branch_only):
// mục ngày (kèm section) hoặc 削除 / 枝番のみ更新.
function locateIn(table, key) {
  for (const s of Array.isArray(table.sections) ? table.sections : []) {
    const row = (Array.isArray(s?.rows) ? s.rows : []).find((r) => rowKey(r) === key);
    if (row) return { where: 'day', section: s, row };
  }
  for (const [where, rows] of [['deleted', table.deleted], ['branch_only', table.branch_only]]) {
    const row = (Array.isArray(rows) ? rows : []).find((r) => rowKey(r) === key);
    if (row) return { where, row };
  }
  return null;
}

// Mục ngày `label` của một bảng: có thì dùng; chưa có thì thêm đúng thứ tự (không đụng thứ tự các mục đang có).
function sectionFor(table, label) {
  let s = table.sections.find((x) => x.label === label);
  if (!s) {
    s = { label, rows: [] };
    const at = table.sections.findIndex((x) => dayCompare(label, x.label) < 0);
    table.sections.splice(at >= 0 ? at : table.sections.length, 0, s);
  }
  return s;
}

// Chuyển dòng (đang ở mục ngày `from`) sang mục ngày `label` của cùng bảng; mục nhận dòng ghi vào `moved` để xếp lại.
function moveRow(table, from, row, label, moved) {
  from.rows.splice(from.rows.indexOf(row), 1);
  if ('section' in row) row.section = label;
  const target = sectionFor(table, label);
  target.rows.push(row);
  moved.add(target);
}

// Mục nhận dòng: xếp lại theo リスト番号 (như chương trình); bỏ mục ngày trống (chỉ hiện mục ngày có dòng).
function tidySections(table, moved) {
  for (const s of moved) s.rows.sort((a, b) => listNo(a).localeCompare(listNo(b)));
  table.sections = table.sections.filter((s) => (s.rows ?? []).length);
}

const mark = (row, field, old, reason) => {
  row.ai = row.ai ?? { reasons: [], old: {} };
  if (!(field in row.ai.old)) row.ai.old[field] = old;
  if (reason && !row.ai.reasons.includes(reason)) row.ai.reasons.push(reason);
};

// Mục 「実施店：…」 ở cuối một dòng 変更内容 (CONTRACT-v5 §4: mục 実施店 của bảng chung xét mọi cửa hàng, của bản chỉ xét
// cửa hàng của bản; chữ mục không có 「／」) → [phần trước (bỏ 「／」 nối), mục]; không có → [dòng, ''].
const STORE_ITEM = /(^|[：／])(実施店：[^／\n]*)$/;
// Mô tả của dòng một bản khi chỉ cửa hàng của bản khác đổi (exe, CONTRACT-v5 §4).
const OTHER_STORES_ONLY = '他の版の実施店のみ変更';
function splitStores(line) {
  const m = STORE_ITEM.exec(line);
  if (!m) return [line, ''];
  return [line.slice(0, m.index) + (m[1] === '：' ? '：' : ''), m[2]];
}
// Nối lại phần trước + mục 実施店 (rỗng → chỉ phần trước); phần trước kết thúc bằng 「：」 (mục duy nhất) thì không thêm 「／」.
const joinStores = (head, item) => (item ? head + (head && !head.endsWith('：') ? '／' : '') + item : head);

// Một dòng 変更内容 của bản (`c`) khi dòng tương ứng của bảng chung đổi `o` → `v`: bằng `o` → `v`; bắt đầu bằng `o` (v2b:
// 「／実施店：…」 của bản thêm vào cuối) → `v` + phần sau; v5 (so trực tiếp các file Excel): `o` có mục 実施店 ở cuối mà `c` =
// cùng phần trước + mục 実施店 của bản (hoặc không có mục — bản không đổi cửa hàng) → phần trước của `v` + mục của bản; `c`
// = phần trước + 「他の版の実施店のみ変更」 (mục 実施店 là mục duy nhất của `o`) → giữ chữ đó nếu `v` vẫn chỉ có mục 実施店, không
// thì phần trước của `v`. Không khớp → null.
function spreadLine(c, o, v) {
  if (c === o) return v;
  if (o && c.startsWith(o)) return v + c.slice(o.length);
  const [headO, itemO] = splitStores(o);
  if (!itemO) return null;
  const headV = splitStores(v)[0];
  if (headO.endsWith('：') && c === headO + OTHER_STORES_ONLY) return headV.endsWith('：') ? headV + OTHER_STORES_ONLY : headV;
  const [headC, itemC] = splitStores(c);
  return headC === headO ? joinStores(headV, itemC) : null;
}

// 変更内容 của dòng một bản sau khi ô của bảng chung đổi `old` → `value` (CONTRACT-v2b: ô của bản = 変更内容 chung + phần
// 「／実施店：…」 của bản ở dòng của số có đổi cửa hàng; CONTRACT-v5 §4: mục 実施店 của bản thay mục của bảng chung, bỏ khi
// bản không đổi cửa hàng, 「他の版の実施店のみ変更」 khi chỉ còn mục đó): bằng `old` → `value`; bắt đầu bằng `old` (phần 実施店
// theo sau) → thay phần đầu; còn lại, cùng số dòng (số) với `old` / `value` → từng dòng theo `spreadLine` (phần 実施店 ở một
// số giữa / mục 実施店 của bản), giữ phần của bản. Không khớp kiểu nào → null (giữ ô của bản).
function spreadChange(cell, old, value) {
  if (cell === old) return value;
  if (old && cell.startsWith(old)) return value + cell.slice(old.length);
  const [c, o, v] = [cell, old, value].map((s) => s.split('\n'));
  if (c.length !== o.length || v.length !== o.length) return null;
  const lines = c.map((line, i) => spreadLine(line, o[i], v[i]));
  return lines.every((line) => line != null) ? lines.join('\n') : null;
}

// Lan một thao tác đã áp ở bảng chung (`change` = { key, field, old, value, reason }) sang dòng cùng khoá của một bản
// (CONTRACT-v2b-editions.md "Server"): 商品名 / 金額 bằng giá trị cũ → giá trị mới (giá của bản khác giá chung — giá nhóm
// cửa hàng của bản — thì giữ); 変更内容 theo `spreadChange`; mục ngày: dòng đang ở mục ngày có nhãn bằng mục cũ → chuyển
// sang mục mới. Dòng bị đổi mang `ai` như dòng chung (giá trị cũ là ô của bản). Trả true khi có đổi.
function spreadTo(edition, change, moved) {
  const hit = locateIn(edition, change.key);
  if (!hit) return false;
  const { row } = hit;
  if (change.field === 'day') {
    if (hit.where !== 'day' || hit.section.label !== change.old) return false;
    mark(row, 'day', hit.section.label, change.reason);
    moveRow(edition, hit.section, row, change.value, moved);
    return true;
  }
  const cell = String(row[change.field] ?? '');
  const next = change.field === 'change' ? spreadChange(cell, change.old, change.value) : cell === change.old ? change.value : null;
  if (next == null || next === cell) return false;
  mark(row, change.field, row[change.field] ?? '', change.reason);
  row[change.field] = next;
  return true;
}

// Áp các thao tác của Claude lên bản sao của result (v2). Thao tác không hợp lệ thì bỏ qua (ghi vào `rejected` kèm `why`).
// Dòng bị sửa mang `ai` = { reasons, old: {field: giá trị cũ} }. Không thêm / bỏ dòng nên `removed` luôn rỗng và `counts` /
// `dpt_summary` không đổi (kind không đổi; chuyển giữa các mục ngày vẫn là 追加 / 変更 của mục ngày).
// v2b (`editions` = 3 bản bên cạnh bảng chung): thao tác chỉ nhắm bảng chung; mỗi thao tác đã áp lan sang dòng cùng khoá
// của từng bản (`spreadTo`); `spread` = số ô của các bản đã đổi theo.
export function applyOps(result, ops) {
  const out = structuredClone(result);
  const applied = [];
  const rejected = [];
  const changes = []; // thao tác đã áp kèm giá trị cũ của bảng chung: lan sang các bản
  out.sections = Array.isArray(out.sections) ? out.sections : [];
  const reject = (op, why) => rejected.push({ ...(op && typeof op === 'object' ? op : { op }), why });
  const locate = (key) => locateIn(out, key);
  const moved = new Set(); // mục ngày nhận dòng chuyển tới: xếp lại dòng

  for (const op of Array.isArray(ops) ? ops : []) {
    if (!op || typeof op !== 'object') {
      reject(op, 'thao tác không hợp lệ');
      continue;
    }
    const hit = typeof op.key === 'string' ? locate(op.key) : null;
    if (!hit) {
      reject(op, 'key không có trong kết quả');
      continue;
    }
    if (op.op !== 'set') {
      reject(op, 'chỉ được đổi ô (op "set"), không thêm / bỏ dòng');
      continue;
    }
    if (!FIELDS.includes(op.field)) {
      reject(op, op.field === 'kind' ? 'không được đổi 追加/変更/削除 (chương trình quyết định)' : `không được đổi ô "${op.field}"`);
      continue;
    }
    if (typeof op.value !== 'string') {
      reject(op, 'value không phải chuỗi');
      continue;
    }
    const reason = clip(op.reason);
    const value = clip(op.value);
    if (op.field === 'day') {
      if (hit.where !== 'day') {
        reject(op, 'dòng 削除 / 枝番のみ更新 không chuyển mục được');
        continue;
      }
      if (!DAY_RE.test(value)) {
        reject(op, 'mục ngày không hợp lệ (chỉ 「N日目」「N,M日目」「通し」; không chuyển vào 削除 / 枝番のみ更新)');
        continue;
      }
      const label = dayLabel(value);
      if (label === hit.section.label) {
        reject(op, 'không đổi gì');
        continue;
      }
      mark(hit.row, 'day', hit.section.label, reason);
      changes.push({ key: op.key, field: 'day', old: hit.section.label, value: label, reason });
      moveRow(out, hit.section, hit.row, label, moved);
    } else {
      const old = String(hit.row[op.field] ?? '');
      if (old === value) {
        reject(op, 'không đổi gì');
        continue;
      }
      mark(hit.row, op.field, hit.row[op.field] ?? '', reason);
      changes.push({ key: op.key, field: op.field, old, value, reason });
      hit.row[op.field] = value;
    }
    applied.push(op);
  }
  tidySections(out, moved);

  // Lan sang 3 bản (theo thứ tự thao tác đã áp: thao tác sau thấy giá trị thao tác trước đã ghi). Bản không có dòng nào
  // đổi giữ nguyên.
  let spread = 0;
  for (const e of Array.isArray(out.editions) ? out.editions : []) {
    if (!e || typeof e !== 'object' || !Array.isArray(e.sections)) continue;
    const movedHere = new Set();
    for (const c of changes) if (spreadTo(e, c, movedHere)) spread++;
    if (movedHere.size) tidySections(e, movedHere);
  }
  return { result: out, applied, rejected, removed: [], spread };
}

async function pool(items, n, fn) {
  const results = new Array(items.length);
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(n, items.length) }, async () => {
    while (next < items.length) {
      const i = next++;
      results[i] = await fn(items[i], i);
    }
  }));
  return results;
}

// Dòng 変更 có 変更内容 trống (thường không có: exe luôn ghi 枝番 + nội dung) — màn hình nhắc.
function emptyChangeOf(result) {
  const rows = [...(result.sections ?? []).flatMap((s) => s.rows ?? []), ...(result.branch_only ?? [])];
  return [...new Set(rows.filter((r) => r?.kind === '変更' && !String(r.change ?? '').trim()).map((r) => r.no))];
}

// Review cả lượt: chia mã thành nhóm, chạy các phiên Claude song song, gộp thao tác rồi áp. `onProgress(done, total)`.
// Trả { result, review } — review = { status, model, effort, codes, chunks, failedChunks, failedCodes, checked, edits, ops,
// rejected, removed, cost, tokens, error, emptyChange }.
// `input` = review-input.json của exe (dữ liệu List theo mã); thiếu thì báo lỗi, giữ kết quả chương trình.
export async function reviewResult({ result, input, signal, onProgress }) {
  const empty = { failedCodes: [], checked: 0, edits: 0, ops: [], rejected: [], removed: [], cost: 0, tokens: 0 };
  if (!isV2(result)) {
    const base = { model: reviewSettings.model ?? null, effort: reviewSettings.effort, codes: 0, chunks: 0 };
    return { result, review: { ...base, ...empty, status: 'error', failedChunks: 0, error: 'Kết quả không phải dạng 差分リスト (schema 2): không review', emptyChange: [] } };
  }
  const codes = codesOf(result);
  const chunks = [];
  for (let i = 0; i < codes.length; i += reviewSettings.chunkSize) chunks.push(codes.slice(i, i + reviewSettings.chunkSize));
  const base = { model: reviewSettings.model ?? null, effort: reviewSettings.effort, codes: codes.length, chunks: chunks.length };
  if (!chunks.length) return { result, review: { ...base, ...empty, status: 'done', failedChunks: 0, error: null, emptyChange: [] } };
  if (!input?.codes || typeof input.codes !== 'object') {
    return {
      result,
      review: {
        ...base, ...empty, status: 'error', failedChunks: chunks.length, error: 'Không có review-input.json (dữ liệu List cho Claude review)',
        emptyChange: emptyChangeOf(result),
      },
    };
  }
  let done = 0;
  onProgress?.(0, chunks.length);
  const outs = await pool(chunks, reviewSettings.concurrency, async (chunk) => {
    try {
      if (signal?.aborted) throw new Error('Đã dừng');
      return await reviewer({ result, chunk, input, signal });
    } catch (err) {
      return { error: String(err?.message || err), keys: chunk.map((c) => c.key) };
    } finally {
      onProgress?.(++done, chunks.length);
    }
  });
  const failed = outs.filter((o) => o?.error);
  const ops = outs.filter((o) => !o?.error).flatMap((o) => (Array.isArray(o?.ops) ? o.ops : []));
  const checked = outs.filter((o) => !o?.error).reduce((n, o) => n + new Set(o?.checked ?? []).size, 0);
  const applied = applyOps(result, ops);
  const review = {
    ...base,
    status: failed.length === chunks.length ? 'error' : 'done',
    failedChunks: failed.length,
    failedCodes: failed.flatMap((f) => f.keys).map((k) => k.split('｜')[0]),
    checked,
    edits: applied.applied.length,
    // Số ô của 3 bản (v2b `editions`) đã đổi theo các thao tác trên (0 khi kết quả không có bản).
    spread: applied.spread,
    ops: applied.applied,
    rejected: applied.rejected,
    removed: applied.removed,
    cost: outs.reduce((n, o) => n + (o?.cost || 0), 0),
    tokens: outs.reduce((n, o) => n + (o?.usage ? (o.usage.input_tokens || 0) + (o.usage.cache_read_input_tokens || 0) + (o.usage.cache_creation_input_tokens || 0) + (o.usage.output_tokens || 0) : 0), 0),
    error: failed.length ? failed[0].error : null,
  };
  const final = review.status === 'error' ? result : applied.result;
  review.emptyChange = emptyChangeOf(final);
  return { result: final, review };
}

// reviewPrompt: câu hỏi gửi Claude (test kiểm phần luật Excel có trong câu hỏi).
export { keyOf, prompt as reviewPrompt };
