// セール指定コード của file List Excel (bản xuất CEMGCSVXLS, ô F1 vd 「３６土」; người dùng 2026-11-02: "file excel k có kì nên
// bỏ chức năng lưu kì, tắt chức năng đọc theo kì và file pdf đầu vào. chỉ dùng file excel"): đọc ngay trên trình duyệt lúc
// đính kèm để chip file hiện mã, gửi làm nhãn của lượt và cảnh báo khi các file thuộc nhiều mã (exe báo lỗi cả lượt). Mã =
// ô có chữ đầu tiên bên phải ô 「セール指定コード」 cùng dòng, giữ đúng như ô (chữ toàn góc), như exe đọc thông tin đầu file
// (list_xlsx, CONTRACT-v3 §1). Chỉ đọc mục lục zip + sharedStrings + sheet đầu, giải nén bằng DecompressionStream có sẵn của
// trình duyệt (không thêm thư viện). Không đọc được (file hỏng, không phải bản xuất List, trình duyệt cũ…) → null: vẫn gửi
// được, exe tự đọc file.

const u16 = (b, o) => b[o] | (b[o + 1] << 8);
const u32 = (b, o) => (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (b[o + 3] << 24)) >>> 0;

// Mục lục zip (End of Central Directory → Central Directory): tên phần → { method, size, offset }.
function zipEntries(b) {
  let eocd = -1;
  for (let i = b.length - 22; i >= Math.max(0, b.length - 65557); i--) {
    if (u32(b, i) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) return null;
  const entries = new Map();
  let p = u32(b, eocd + 16);
  const count = u16(b, eocd + 10);
  const dec = new TextDecoder();
  for (let n = 0; n < count && u32(b, p) === 0x02014b50; n++) {
    const nameLen = u16(b, p + 28);
    const name = dec.decode(b.subarray(p + 46, p + 46 + nameLen));
    entries.set(name, { method: u16(b, p + 10), size: u32(b, p + 20), offset: u32(b, p + 42) });
    p += 46 + nameLen + u16(b, p + 30) + u16(b, p + 32);
  }
  return entries;
}

// Nội dung một phần của zip (chữ UTF-8): lưu thẳng (0) hoặc deflate (8).
async function readEntry(b, e) {
  if (!e || u32(b, e.offset) !== 0x04034b50) return null;
  const start = e.offset + 30 + u16(b, e.offset + 26) + u16(b, e.offset + 28);
  const data = b.subarray(start, start + e.size);
  if (e.method === 0) return new TextDecoder().decode(data);
  if (e.method !== 8 || typeof DecompressionStream === 'undefined') return null;
  const stream = new Blob([data]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
  return new Response(stream).text();
}

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
const unescape = (s) => s.replace(/&(#x[0-9a-f]+|#\d+|\w+);/gi, (m, k) => {
  if (k[0] === '#') return String.fromCodePoint(k[1].toLowerCase() === 'x' ? parseInt(k.slice(2), 16) : parseInt(k.slice(1), 10));
  return ENTITIES[k] ?? m;
});
// Chữ của một <si> / <is>: nối các <t>, bỏ phiên âm <rPh>.
const textOf = (xml) => unescape(xml.replace(/<rPh\b[\s\S]*?<\/rPh>/g, '').match(/<t\b[^>]*>[\s\S]*?<\/t>/g)?.map((t) => t.replace(/<[^>]+>/g, '')).join('') ?? '');
// Cột chữ cái → số (A = 1, AK = 37).
const colIndex = (letters) => [...letters].reduce((n, ch) => n * 26 + ch.charCodeAt(0) - 64, 0);
// So nhãn như exe (list_xlsx key_of): NFKC, bỏ mọi khoảng trắng.
const keyOf = (text) => text.normalize('NFKC').replace(/\s+/g, '');
const LABEL = 'セール指定コード';

// Phần sheet cần đọc, như exe (list_xlsx Book::open): sheet tên 「CEMGCSVXLS」 theo workbook.xml + rels, không có thì sheet
// đầu theo thứ tự trong workbook; workbook không đọc được thì `xl/worksheets/sheet1.xml`… nhỏ nhất.
async function sheetPath(b, entries) {
  const workbook = (await readEntry(b, entries.get('xl/workbook.xml'))) ?? '';
  const rels = (await readEntry(b, entries.get('xl/_rels/workbook.xml.rels'))) ?? '';
  const sheets = [...workbook.matchAll(/<sheet\b[^>]*>/g)].map((m) => ({
    name: unescape(m[0].match(/\bname="([^"]*)"/)?.[1] ?? ''),
    rid: m[0].match(/\br:id="([^"]*)"/)?.[1] ?? '',
  }));
  const pick = sheets.find((s) => s.name === 'CEMGCSVXLS') ?? sheets[0];
  const target = pick && [...rels.matchAll(/<Relationship\b[^>]*>/g)].map((m) => m[0]).find((r) => r.match(/\bId="([^"]*)"/)?.[1] === pick.rid)?.match(/\bTarget="([^"]*)"/)?.[1];
  if (target) {
    const path = target.startsWith('/') ? target.slice(1) : `xl/${target.replace(/^\.\//, '')}`;
    if (entries.has(path)) return path;
  }
  return [...entries.keys()].filter((n) => /^xl\/worksheets\/sheet\d+\.xml$/.test(n)).sort((a, c) => a.length - c.length || a.localeCompare(c))[0];
}

// セール指定コード (vd 「３６土」) của file Excel, hoặc null.
export async function saleCodeOfXlsx(file) {
  try {
    const b = new Uint8Array(await file.arrayBuffer());
    const entries = zipEntries(b);
    if (!entries) return null;
    const sheet = await readEntry(b, entries.get(await sheetPath(b, entries)));
    if (!sheet) return null;
    const sstXml = (await readEntry(b, entries.get('xl/sharedStrings.xml'))) ?? '';
    const sst = sstXml.match(/<si\b[\s\S]*?<\/si>/g)?.map(textOf) ?? [];
    // Ô nhãn ở phần đầu sheet: duyệt các ô theo thứ tự trong file (dòng tăng dần) tới hết dòng có nhãn, khỏi đọc cả bảng.
    let label = null; // [dòng, cột] của ô 「セール指定コード」
    const right = []; // [cột, chữ] các ô có chữ cùng dòng, bên phải nhãn
    for (const m of sheet.matchAll(/<c\b([^>]*?)(?:\/>|>([\s\S]*?)<\/c>)/g)) {
      const ref = m[1].match(/\br="([A-Z]+)(\d+)"/);
      if (!ref) continue;
      const [col, row] = [colIndex(ref[1]), Number(ref[2])];
      if (label && row > label[0]) break;
      if (!m[2]) continue;
      const type = m[1].match(/\bt="(\w+)"/)?.[1];
      const v = m[2].match(/<v>([\s\S]*?)<\/v>/)?.[1];
      const text = (type === 's' ? sst[Number(v)] : type === 'inlineStr' ? textOf(m[2]) : v != null ? unescape(v) : '')?.trim();
      if (!text) continue;
      if (!label && keyOf(text) === LABEL) label = [row, col];
      else if (label && row === label[0] && col > label[1]) right.push([col, text]);
    }
    if (!right.length) return null;
    return right.reduce((a, c) => (c[0] < a[0] ? c : a))[1];
  } catch {
    return null;
  }
}
