// flyer-check.exe giả cho test list-alloc (đặt qua FLYER_CHECK_EXE): ghi lại tham số + cwd, ghi result.json (schema 2 —
// 差分リスト, tmp/list_alloc_impl/diff_v2/CONTRACT-v2.md §4, kèm 3 bản `editions` của CONTRACT-v2b-editions.md) và file
// Excel vào --output-dir, cùng review-input.json cho Claude review. result.json có `inputs` (file đã dùng / bỏ qua).
// v4 — chỉ Excel, không 号 (CONTRACT-v4-excel-only.md): chỉ nhận `--list-file` .xlsx; server truyền `--issue`, `--store-dir`
// hay `--list-db` thì lỗi. 号 nội bộ = 1107 (ngày 日替 sớm nhất của dòng giả); result.json có `sale_code` = phần tên file
// trước 10 chữ số 実施店パターン + ngày giờ (「３６土6510102213 1.xlsx」 → 「３６土」; tên không có dạng đó → 「３６土」); các
// file thuộc nhiều セール指定コード → lỗi như exe thật. Tiêu đề / sheet / tên file Excel theo セール指定コード. Lượt xuất của
// file (作成日時 yyyymmddHHMM) = 「2026」 + 6 chữ số sau 実施店パターン + 「00」 (102213 → 202610221300).
// Hành vi theo dấu 「@NNNN」 trong tên một file đính kèm:
// @9999 = không có file nào dùng được (thoát 2, JSON lỗi); @8888 = lỗi chỉ có stderr; @7777 = thoát 0 nhưng không có kết
// quả; @6666 = lỗi có đường dẫn tuyệt đối của file đính kèm (server phải rút gọn); @5557 = kèm dòng 「Lưu ý … không hiện ở
// đâu」 trên stderr (server không được đọc cho v2); @4444 = exe cũ chưa ghi `sale_code` (tên theo 号 như trước); @0000 =
// không dòng nào có ngày 日替 (号 nội bộ rỗng).
// File đính kèm (theo thứ tự nhận): nội dung không bắt đầu bằng 「PK」 → bỏ (unreadable); cùng nội dung với file đã dùng →
// bỏ (duplicate_in_batch).
// args.json ghi cả FLYER_CHECK_STORE mà exe nhận được (server phải bỏ biến này) và bảng cửa hàng của lượt (storesEnv =
// FLYER_CHECK_LIST_ALLOC_STORES, list-alloc-stores.mjs). Nhận được biến đó thì ghi một file
// đánh dấu vào kho đó (như exe thật đọc / ghi kho): test cuối kiểm tra kho của hệ thống kiểm tờ rơi không đổi.
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const opt = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : null);
// Dựng lại Excel từ result.json đã sửa (Claude review): ghi file Excel 「PK rebuilt」 kèm số dòng của các mục ngày và số
// sheet (bảng chung + mỗi bản của `editions` một sheet + DPT分類まとめ, CONTRACT-v2b-editions.md).
if (args[0] === 'list-alloc-xlsx') {
  const resultFile = opt('--result');
  const r = JSON.parse(fs.readFileSync(resultFile, 'utf8'));
  if (!(r.schema >= 2)) {
    console.log(`${resultFile}: result.json schema ${r.schema ?? 1} (3 bản) không dựng lại được bằng bản này`);
    process.exit(2);
  }
  const n = r.sections.reduce((k, s) => k + s.rows.length, 0);
  fs.writeFileSync(path.join(path.dirname(resultFile), r.xlsx), `PK rebuilt ${n} (${2 + (r.editions?.length ?? 0)} sheet)`);
  console.log(`Excel: ${r.xlsx}`);
  process.exit(0);
}
const outDir = opt('--output-dir');
const files = args.flatMap((a, i) => (a === '--list-file' ? [args[i + 1]] : []));
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'args.json'), JSON.stringify({ args, cwd: process.cwd(), envStore: process.env.FLYER_CHECK_STORE ?? null, storesEnv: process.env.FLYER_CHECK_LIST_ALLOC_STORES ?? null }));
if (process.env.FLYER_CHECK_STORE) {
  fs.mkdirSync(process.env.FLYER_CHECK_STORE, { recursive: true });
  fs.writeFileSync(path.join(process.env.FLYER_CHECK_STORE, 'list-alloc-da-dung-kho.txt'), 'list-alloc\n');
}

const fail = (error) => {
  if (args.includes('--json')) console.log(JSON.stringify({ error }));
  process.exit(2);
};
for (const flag of ['--issue', '--store-dir', '--list-db']) if (args.includes(flag)) fail(`server không được truyền ${flag} (v4: chỉ file Excel, không 号)`);
if (!files.length) fail('Hãy đính kèm file List Excel (.xlsx)');
if (files.some((f) => !/\.xlsx$/i.test(f))) fail('Chỉ nhận file List Excel (.xlsx)');

const mode = files.map((f) => path.basename(f).match(/@(\d{4})/)?.[1]).find(Boolean) ?? '';
if (mode === '9999') fail('Không có file List Excel nào dùng được');
if (mode === '8888') {
  console.error('thread main panicked\nlỗi giả: hỏng file List');
  process.exit(101);
}
if (mode === '7777') process.exit(0);
if (mode === '6666') fail(`Không đọc được ${files[0]}`);

const used = [];
const skipped = [];
const seen = new Map(); // nội dung → tên file đã dùng
for (const f of files) {
  const name = path.basename(f);
  const body = fs.readFileSync(f, 'latin1');
  if (!body.startsWith('PK')) {
    skipped.push({ name, reason: 'không đọc được file Excel', code: 'unreadable', params: {} });
    continue;
  }
  if (seen.has(body)) {
    skipped.push({ name, reason: `trùng nội dung với ${seen.get(body)} trong lượt này`, code: 'duplicate_in_batch', params: { same: seen.get(body) } });
    continue;
  }
  seen.set(body, name);
  used.push(name);
}
if (!used.length) fail('Không có file List Excel nào dùng được');

// セール指定コード và lượt xuất (作成日時) của từng file, theo tên (file thật đọc từ ô F1 / AM7).
const saleOf = (n) => n.match(/^(.+?)\d{10}/)?.[1] ?? '３６土';
const stampOf = (n) => n.match(/\d{4}(\d{6})/)?.[1] ?? '';
const sales = [...new Set(used.map(saleOf))];
if (sales.length > 1) fail(`Các file Excel thuộc nhiều セール指定コード (${sales.join('、')}): mỗi lượt chỉ tính một mã`);
const sale = mode === '4444' ? '' : sales[0];
const issue = mode === '0000' ? '' : '1107';
const stamps = used.map(stampOf).filter(Boolean).map((s) => `2026${s}00`).sort();
const first = stamps[0] ?? '';
const latest = stamps.at(-1) ?? '';

// Một dòng (§2.3): key = 「<số>｜<dòng Excel của số mới nhất>」 (dòng cuối của ô リスト).
const [f1, f2] = [used[0], used.at(-1)];
const ref = (file, line) => `${file}・${line}行`;
const row = (no, kind, [dpt, cls, dept], name, price, change, refs, section) => ({
  no, key: `${no}｜${refs.at(-1)}`, kind, dpt, cls, dept, name, price, change, list: refs.join('\n'), prev_list: refs.length > 1 ? refs.at(-2) : '', section,
});
const MEAT = ['553', '鶏肉', '精肉部'];
const FISH = ['573', '切身', '鮮魚部'];
const DAIRY = ['522', '飲料・乳製品', 'デイリー食品部'];
const FRUIT = ['561', '果実', '青果部'];
const SEASONING = ['511', '調味料', '加工食品部'];
const tuna = row('0012-00', '追加', FISH, 'まぐろたたき', '398円', '', [ref(f1, 12)], issue ? '1日目' : '通し');
const pork = row('0015-01', '変更', MEAT, '国産豚こま', '198円', '枝番 01：日替', [ref(f1, 15)], issue ? '1日目' : '通し');
const dashi = row('0305-07', '変更', SEASONING, '味の素 ほんだし(450g)', '1,480円（差替 1,280円）', '枝番 07：チラシ商品名', [ref(f1, 121)], issue ? '1日目' : '通し');
const milk = row('0040-01', '追加', DAIRY, '牛乳1000ml', '188円', '【10/21 14:40】新規（枝番00）\n【10/22 13:04】枝番 00→01：対象外データ', [ref(f1, 40), ref(f2, 41)], '通し');
const broccoli = row('0018-01', '削除', FRUIT, 'ブロッコリー', '148円', '枝番 01：実施店（全店舗グレー）', [ref(f1, 18)], issue ? '2日目' : '通し');
const apple = row('0222-01', '変更', FRUIT, 'りんご', '298円', '枝番 01：対象外データ', [ref(f1, 22)], '通し');
const sections = issue
  ? [{ label: '1日目', rows: [tuna, pork, dashi] }, { label: '通し', rows: [milk] }]
  : [{ label: '通し', rows: [tuna, pork, dashi, milk] }];
const dptRow = ([dpt, cls, dept], c) => ({ dpt, cls, dept, 追加: 0, 変更: 0, 削除: 0, 枝番のみ: 0, ...c, 合計: Object.values(c).reduce((a, b) => a + b, 0) });
// Tên theo セール指定コード (v4); exe cũ chưa có `sale_code` (@4444) đặt theo 号 như trước.
const name = sale || `${issue}号`;
const xlsx = latest ? `${name}_差分リスト_${latest}.xlsx` : `${name}_差分リスト.xlsx`;
let result = {
  schema: 2,
  format: 'diff',
  issue,
  ...(sale ? { sale_code: sale } : {}),
  period: issue ? '11/07(土)～11/10(火)' : '',
  generated_at: '2026/11/02 17:30',
  title: `【${name} 差分リスト（実施店パターン6510）】`,
  sheet: `出力_${name}`,
  store_patterns: ['6510'],
  lists: { sources: used.length, first, latest, files: used },
  inputs: { used, skipped, page_warnings: [] },
  list_db: null,
  counts: { 追加: 2, 変更: 2, 削除: 1, 枝番のみ: 1 },
  sections,
  deleted: [broccoli],
  branch_only: [apple],
  dpt_summary: {
    rows: [dptRow(SEASONING, { 変更: 1 }), dptRow(DAIRY, { 追加: 1 }), dptRow(MEAT, { 変更: 1 }), dptRow(FRUIT, { 削除: 1, 枝番のみ: 1 }), dptRow(FISH, { 追加: 1 })],
    total: { 追加: 2, 変更: 2, 削除: 1, 枝番のみ: 1, 合計: 6 },
  },
  unread_grid: [],
  xlsx,
};
const allRows = [tuna, pork, dashi, milk, broccoli, apple];

// 3 bản bên cạnh bảng chung (v2b, CONTRACT-v2b-editions.md): mỗi bản chỉ các mã có cửa hàng của bản, cùng khoá / cột như
// dòng chung trừ 金額 (giá của nhóm cửa hàng của bản) và 変更内容 (thêm 「／実施店：…」 ở dòng của số có đổi cửa hàng).
const ed = (r, extra = {}) => ({ ...r, ...extra });
// Các mục cùng nhãn gộp làm một (không có ngày 日替 thì mọi dòng ở 通し).
const merged = (secs) => secs.reduce((out, s) => {
  const hit = out.find((x) => x.label === s.label);
  if (hit) hit.rows.push(...s.rows);
  else out.push({ label: s.label, rows: [...s.rows] });
  return out;
}, []);
const edition = (key, title, stores, sections, deleted, branchOnly) => {
  const dayRows = sections.flatMap((s) => s.rows);
  return {
    key, title, sheet: `出力_${key}`, stores: stores.map(([code, name]) => ({ code, name })),
    counts: { 追加: dayRows.filter((r) => r.kind === '追加').length, 変更: dayRows.filter((r) => r.kind === '変更').length, 削除: deleted.length, 枝番のみ: branchOnly.length },
    sections, deleted, branch_only: branchOnly,
  };
};
result.editions = [
  edition('日常版', '【日常版（IY3店舗含む）】', [['202', '下板橋'], ['505', '洋光台'], ['508', '桂台'], ['588', '新田']], merged([
    { label: tuna.section, rows: [ed(tuna), ed(pork)] },
    { label: '通し', rows: [ed(milk, { change: `${milk.change}／実施店：追加 505洋光台・508桂台・588新田` })] },
  ]), [ed(broccoli)], [ed(apple)]),
  edition('郊外小型版', '【郊外小型版】', [['202', '下板橋'], ['203', '習志野台']], merged([
    { label: pork.section, rows: [ed(pork, { price: '348円（①店のみ）' })] },
    { label: '通し', rows: [ed(milk, { change: `${milk.change}／実施店：削除 202下板橋` })] },
  ]), [ed(broccoli)], []),
  edition('毎日来店型版', '【毎日来店型版】', [['301', '本店']], [{ label: tuna.section, rows: [ed(tuna)] }], [], []),
];
if (mode === '5557') {
  console.error('Lưu ý: 2 mã từng thuộc một bản nhưng số mới nhất không còn cửa hàng nào của 3 bản (không X, lưới chưa xám hết) nên không hiện ở đâu và không vào 削除: 6510/0037-01, 6510/0128-02');
}
fs.writeFileSync(path.join(outDir, 'result.json'), JSON.stringify(result, null, 2));
fs.writeFileSync(path.join(outDir, result.xlsx), 'PK fake xlsx');
// Dữ liệu List cho Claude review (§4): mỗi mã (khoá của dòng) một mục; mọi số ở `versions`. Số Excel: chữ của dòng Excel
// (dòng đánh dấu + 「tên cột: giá trị」), change_box = tên cột tô 変更.
const view = (r) => {
  const at = r.list.split('\n').at(-1);
  const [, file, line] = at.match(/^(.*)・(\d+)行$/);
  return {
    no: r.no, name: r.name, dpt: r.dpt, cls: r.cls, list: at, change_box: r.change.split('：').at(-1) ?? '', prev_edaban: '', print_time: '10/22 13:04', cancelled: r.change.endsWith('対象外データ'),
    page_text: `[Excel] ${file} 行${line}\n作成日時 2026-10-22 13:04\n状態 ${r.kind}\n金額 ${r.price}\nチラシ商品名: ${r.name}`,
  };
};
const codes = Object.fromEntries(allRows.map((r) => [r.key, { latest: view(r), previous: null, versions: [view(r)] }]));
fs.writeFileSync(path.join(outDir, 'review-input.json'), JSON.stringify({ codes }));
if (args.includes('--json')) process.stdout.write(JSON.stringify(result));
