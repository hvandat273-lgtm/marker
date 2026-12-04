//! File Excel của 掲載商品リスト bản 2 「差分リスト（DPT分類付き）」 (người dùng chốt 2026-11-02, CONTRACT-v2 §3) — viết
//! tay OOXML (SpreadsheetML) bằng crate `zip` có sẵn, không thêm thư viện.
//!
//! Bố cục theo đúng file mẫu của khách `1107号_差分リスト_DPT分類付き 1.xlsx`, cộng 3 sheet bản (CONTRACT-v2b), 5 sheet
//! theo thứ tự `出力_<tên>`, `出力_日常版`, `出力_郊外小型版`, `出力_毎日来店型版`, `DPT分類まとめ` — tên của lượt =
//! セール指定コード của List Excel (`３６土`, CONTRACT-v4), không có thì `<号>号`:
//! - `出力_<tên>` (bảng chung): dòng 1 tiêu đề, dòng 2 chú thích màu (凡例) + thông tin lần xuất (tên / List đầu ～ cuối /
//!   giờ xuất), cố định khung ở A4; mỗi mục 「■ 1日目」… là thanh màu + dòng tên cột (10 cột: リスト番号 | DPT | 分類 |
//!   追加/変更 | 部門テーマ | メーカー／ブランド／産地 | 商品名 | 金額 | 変更内容 | リスト（ファイル・ページ）) + các dòng, giữa hai mục một dòng trống. Sau các mục
//!   ngày là 「■ 削除」 (luôn có; trống thì một dòng 「該当なし」) và 「■ 枝番のみ更新（内容変更なし／参考）」 (chỉ khi
//!   có). Dòng tô theo kind như 凡例 (mẫu để trắng nhưng có 凡例); dòng của mục 枝番のみ để trắng vì chỉ để tham khảo.
//! - `出力_日常版` / `出力_郊外小型版` / `出力_毎日来店型版`: y như sheet bảng chung, A1 = tiêu đề bản (【日常版（IY3店舗含む）】…).
//! - `DPT分類まとめ`: đếm 追加 / 変更 / 枝番のみ (/ 削除 khi có) theo DPT của bảng chung, dòng 合計 cuối.
//!
//! Dòng có chữ dài / nhiều dòng (`\n`) thì dòng cao lên theo số dòng ước lượng. Bản in các sheet bảng như bản 1: giấy A4
//! ngang, vừa 1 trang ngang; tự ngắt trang theo chiều cao dòng để thanh mục 「■ …」 không nằm trơ ở cuối trang (thanh +
//! dòng tên cột + dòng đầu của mục luôn cùng trang); dòng 1–2 lặp lại ở đầu mỗi trang; chân trang ghi số trang 「1 / 14」.

use std::io::Write;
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::list_alloc::{DiffList, DptRow, Edition, Row, Section, BRANCH_ONLY, BRANCH_ONLY_SECTION, KIND_ADDED, KIND_CHANGED, KIND_DELETED, KIND_NONE, TOTAL};

/// Màu dòng và chú thích (R19): 追加 xanh lá nhạt, 変更 vàng nhạt, 削除 xám nhạt — màn hình dùng cùng màu.
pub const COLOR_ADDED: &str = "E2EFDA";
pub const COLOR_CHANGED: &str = "FFF2CC";
pub const COLOR_DELETED: &str = "F2F2F2";

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const XML_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Tên cột của sheet 1 (như mẫu, thêm 部門テーマ / メーカー／ブランド／産地 trước 商品名 — người dùng 2026-11-09).
const HEADERS: [&str; COLUMNS] = ["リスト番号", "DPT", "分類", "追加/変更", "部門テーマ", "メーカー／ブランド／産地", "商品名", "金額", "変更内容", "リスト（ファイル・ページ）"];
/// Tên cột của リスト分析: 状態 của file thay 追加/変更, 変更箇所 (file ghi) thay 変更内容.
const ANALYSIS_HEADERS: [&str; COLUMNS] = ["リスト番号", "DPT", "分類", "状態", "部門テーマ", "メーカー／ブランド／産地", "商品名", "金額", "変更箇所", "リスト（ファイル・ページ）"];
/// Số cột của sheet 1 (A–J): thanh mục phủ hết các cột này.
const COLUMNS: usize = 10;
/// Độ rộng cột A–J (cột của mẫu + 部門テーマ 14, メーカー／ブランド／産地 22).
const WIDTHS: [f64; COLUMNS] = [12.0, 7.0, 12.0, 10.0, 14.0, 22.0, 40.0, 30.0, 52.0, 40.0];
/// Mục 削除 không có dòng nào: một dòng ghi chữ này ở cột G (商品名).
const NONE_TEXT: &str = "該当なし";
const NONE_COLUMN: usize = 6;
/// Tên sheet 2.
const SUMMARY_SHEET: &str = "DPT分類まとめ";
/// Độ rộng cột của sheet 2: DPT | 分類 | 部門 | 追加 | 変更 | 枝番のみ | (削除) | 合計 — cột 削除 (khi có) rộng 8.
const SUMMARY_WIDTHS: [f64; 3] = [8.0, 14.0, 13.0];
const SUMMARY_COUNT_WIDTH: f64 = 8.0;
const SUMMARY_BRANCH_WIDTH: f64 = 10.0;

/// Chiều cao dòng (pt).
const HEIGHT_TITLE: f64 = 18.95;
const HEIGHT_LEGEND: f64 = 15.0;
const HEIGHT_BAR: f64 = 18.0;
const HEIGHT_HEADER: f64 = 15.0;
const HEIGHT_ROW: f64 = 18.0;
/// Dòng trống giữa hai mục: chiều cao mặc định của sheet (`defaultRowHeight`).
const HEIGHT_BLANK: f64 = 14.1;

/// Chiều cao dòng (tổng `ht`) in được trên một trang A4 ngang với lề của mẫu. Đo bằng Excel thật (2026-10-26, xuất
/// PDF, bản 1): trang đầy ở ≈ 497; lấy 480 để còn dư khi máy in / bản Excel khác ngắt sớm hơn một chút. Sheet bản 2
/// rộng hơn (10 cột), in vừa 1 trang ngang (fitToWidth) nên Excel thu nhỏ thêm và trang thật chứa được nhiều hơn; giữ
/// 480 (ngắt sớm hơn cần thiết, không bao giờ để Excel tự chèn thêm ngắt trang).
const PAGE_CAPACITY: f64 = 480.0;
/// Dòng 1–2 lặp lại ở đầu mỗi trang in (`_xlnm.Print_Titles`): chiếm chỗ trên mọi trang từ trang 2.
const PRINT_TITLE_ROWS: &str = "$1:$2";
const HEIGHT_PRINT_TITLES: f64 = HEIGHT_TITLE + HEIGHT_LEGEND;
/// Chân trang: số trang / tổng số trang của sheet.
const FOOTER: &str = "&amp;C&amp;P / &amp;N";

/// Chỉ số kiểu ô trong `cellXfs` của `STYLES`.
mod style {
    pub const TITLE: u32 = 1;
    pub const BAR: u32 = 2;
    pub const BAR_FILL: u32 = 3;
    pub const HEADER: u32 = 4;
    pub const LEGEND_LABEL: u32 = 5;
    pub const LEGEND_ADDED: u32 = 6;
    pub const LEGEND_CHANGED: u32 = 7;
    pub const LEGEND_DELETED: u32 = 8;
    pub const INFO: u32 = 9;
    pub const ROW_ADDED: u32 = 10;
    pub const ROW_CHANGED: u32 = 11;
    pub const ROW_DELETED: u32 = 12;
    pub const ROW_PLAIN: u32 = 13;
}

/// Font: 0 mặc định (Yu Gothic 11), 1 tiêu đề (13 đậm), 2 thanh mục (11 đậm trắng), 3 thân (10), 4 tên cột (10 đậm),
/// 5 ghi chú (9 xám 7F7F7F), 6 ô chú thích (9). Nền: 2 thanh 1F4E78, 3 tên cột / 合計 DDEBF7, 4 追加, 5 変更, 6 削除.
/// Viền mảnh BFBFBF như mẫu.
const STYLES: &str = concat!(
    "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
    "<fonts count=\"7\">",
    "<font><sz val=\"11\"/><name val=\"Yu Gothic\"/><family val=\"3\"/><charset val=\"128\"/></font>",
    "<font><b/><sz val=\"13\"/><color rgb=\"FF000000\"/><name val=\"Yu Gothic\"/><family val=\"3\"/><charset val=\"128\"/></font>",
    "<font><b/><sz val=\"11\"/><color rgb=\"FFFFFFFF\"/><name val=\"Yu Gothic\"/><family val=\"3\"/><charset val=\"128\"/></font>",
    "<font><sz val=\"10\"/><color rgb=\"FF000000\"/><name val=\"Yu Gothic\"/><family val=\"3\"/><charset val=\"128\"/></font>",
    "<font><b/><sz val=\"10\"/><color rgb=\"FF000000\"/><name val=\"Yu Gothic\"/><family val=\"3\"/><charset val=\"128\"/></font>",
    "<font><sz val=\"9\"/><color rgb=\"FF7F7F7F\"/><name val=\"Yu Gothic\"/><family val=\"3\"/><charset val=\"128\"/></font>",
    "<font><sz val=\"9\"/><name val=\"Yu Gothic\"/><family val=\"3\"/><charset val=\"128\"/></font>",
    "</fonts>",
    "<fills count=\"7\">",
    "<fill><patternFill patternType=\"none\"/></fill>",
    "<fill><patternFill patternType=\"gray125\"/></fill>",
    "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF1F4E78\"/><bgColor indexed=\"64\"/></patternFill></fill>",
    "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFDDEBF7\"/><bgColor indexed=\"64\"/></patternFill></fill>",
    "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFE2EFDA\"/><bgColor indexed=\"64\"/></patternFill></fill>",
    "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFFFF2CC\"/><bgColor indexed=\"64\"/></patternFill></fill>",
    "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFF2F2F2\"/><bgColor indexed=\"64\"/></patternFill></fill>",
    "</fills>",
    "<borders count=\"2\">",
    "<border><left/><right/><top/><bottom/><diagonal/></border>",
    "<border><left style=\"thin\"><color rgb=\"FFBFBFBF\"/></left><right style=\"thin\"><color rgb=\"FFBFBFBF\"/></right>",
    "<top style=\"thin\"><color rgb=\"FFBFBFBF\"/></top><bottom style=\"thin\"><color rgb=\"FFBFBFBF\"/></bottom><diagonal/></border>",
    "</borders>",
    "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
    "<cellXfs count=\"14\">",
    "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>",
    "<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/>",
    "<xf numFmtId=\"0\" fontId=\"2\" fillId=\"2\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\"/>",
    "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"2\" borderId=\"0\" xfId=\"0\" applyFill=\"1\"/>",
    "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"3\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"/>",
    "<xf numFmtId=\"0\" fontId=\"5\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"right\" vertical=\"center\"/></xf>",
    "<xf numFmtId=\"0\" fontId=\"6\" fillId=\"4\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
    "<xf numFmtId=\"0\" fontId=\"6\" fillId=\"5\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
    "<xf numFmtId=\"0\" fontId=\"6\" fillId=\"6\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>",
    "<xf numFmtId=\"0\" fontId=\"5\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/>",
    "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"4\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"top\" wrapText=\"1\"/></xf>",
    "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"5\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"top\" wrapText=\"1\"/></xf>",
    "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"6\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"top\" wrapText=\"1\"/></xf>",
    "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment vertical=\"top\" wrapText=\"1\"/></xf>",
    "</cellXfs>",
    "<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>",
    "</styleSheet>"
);

/// Tiêu đề và thông tin chung của file: tên của lượt (`３６土` / `1107号`, `list_alloc::Meta::label`; tiêu đề sheet
/// DPT分類まとめ), tiêu đề A1, tên sheet 1, ô G2.
pub struct Heading<'a> {
    pub label: &'a str,
    pub title: &'a str,
    pub sheet: &'a str,
    pub info: &'a str,
    /// Báo cáo リスト分析 (`list_alloc::FORMAT_ANALYSIS`): tên cột / cột bảng DPT riêng.
    pub analysis: bool,
}

/// Số ký tự tối đa của một ô Excel; dài hơn thì Excel báo file hỏng.
const CELL_MAX_CHARS: usize = 32_767;
/// Chiều cao dòng tối đa của Excel (pt).
const ROW_MAX_HEIGHT: f64 = 409.0;

/// Thoát ký tự XML; bỏ ký tự điều khiển XML 1.0 không cho phép; cắt ở `CELL_MAX_CHARS` ký tự.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().take(CELL_MAX_CHARS) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Độ rộng ước lượng theo đơn vị độ rộng cột Excel: chữ toàn角 ≈ 2, ASCII / 半角カナ ≈ 1.
fn char_width(c: char) -> f64 {
    if c.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&c) { 1.0 } else { 2.0 }
}

fn text_width(text: &str) -> f64 {
    text.chars().map(char_width).sum()
}

/// Số dòng khi chữ xuống dòng trong cột rộng `width` (đo trên Excel: cột 22 chứa đúng 11 chữ toàn角 Yu Gothic 10).
/// Mô phỏng cách Excel ngắt: chữ nối liền sau khoảng trắng không đủ chỗ ở cuối dòng thì sang dòng mới, dài hơn một
/// dòng thì ngắt giữa chữ.
fn line_count(text: &str, width: f64) -> u32 {
    let usable = width.max(1.0);
    let mut total = 0;
    for part in text.split('\n') {
        let (mut lines, mut used) = (1u32, 0.0);
        for (index, word) in part.split(' ').enumerate() {
            let space = if index > 0 { 1.0 } else { 0.0 };
            if used + space + text_width(word) <= usable {
                used += space + text_width(word);
                continue;
            }
            if used > 0.0 {
                lines += 1;
                used = 0.0;
            }
            for c in word.chars() {
                if used + char_width(c) > usable {
                    lines += 1;
                    used = 0.0;
                }
                used += char_width(c);
            }
        }
        total += lines;
    }
    total
}

/// Một dòng thì giữ chiều cao của mẫu; nhiều dòng thì 18pt mỗi dòng + 3pt (Yu Gothic 10 khi Excel in ra PDF cần
/// ≈ 18pt/dòng; chiều cao Excel tự tính cắt mất dòng cuối nên ghi cố định).
fn row_height(lines: u32, single: f64) -> f64 {
    if lines <= 1 { single } else { (3.0 + 18.0 * f64::from(lines)).min(ROW_MAX_HEIGHT) }
}

/// Chiều cao của một dòng có các chữ `texts` trong các cột rộng `widths`.
fn fitted_height(texts: &[&str], widths: &[f64]) -> f64 {
    row_height(texts.iter().zip(widths).map(|(text, width)| line_count(text, *width)).max().unwrap_or(1), HEIGHT_ROW)
}

fn column(index: usize) -> char {
    (b'A' + index as u8) as char
}

/// Một ô: chữ (rỗng = ô chỉ mang kiểu: nền / viền), số, hoặc bỏ trống hẳn (không ghi `<c>`).
#[derive(Clone, Copy)]
enum Cell<'a> {
    Text(&'a str, u32),
    Number(usize, u32),
    Skip,
}

/// Phần `<sheetData>` đang dựng; `last` = số dòng đã dùng. Chia trang in luôn khi dựng: `page_used` = chiều cao đã
/// dùng của trang đang dựng, `breaks` = dòng cuối của mỗi trang (trừ trang cuối).
#[derive(Default)]
struct SheetRows {
    xml: String,
    last: u32,
    page_used: f64,
    breaks: Vec<u32>,
}

impl SheetRows {
    /// Sang trang mới trước dòng kế tiếp khi trang đang dựng không còn đủ `needed` (trang chưa có dòng nào ngoài dòng
    /// lặp lại thì thôi, kể cả khi một dòng cao hơn cả trang). Trang mới bắt đầu với dòng 1–2 lặp lại.
    fn keep(&mut self, needed: f64) {
        if self.page_used + needed > PAGE_CAPACITY && self.page_used > HEIGHT_PRINT_TITLES {
            self.breaks.push(self.last);
            self.page_used = HEIGHT_PRINT_TITLES;
        }
    }

    /// Một dòng có chiều cao cố định; ô bắt đầu từ cột A.
    fn row(&mut self, height: f64, cells: &[Cell]) {
        self.keep(height);
        self.page_used += height;
        self.last += 1;
        let r = self.last;
        self.xml.push_str(&format!("<row r=\"{r}\" ht=\"{height}\" customHeight=\"1\">"));
        for (index, cell) in cells.iter().enumerate() {
            let at = format!("{}{r}", column(index));
            match *cell {
                Cell::Text("", xf) => self.xml.push_str(&format!("<c r=\"{at}\" s=\"{xf}\"/>")),
                Cell::Text(text, xf) => {
                    self.xml.push_str(&format!("<c r=\"{at}\" s=\"{xf}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", escape(text)))
                }
                Cell::Number(value, xf) => self.xml.push_str(&format!("<c r=\"{at}\" s=\"{xf}\"><v>{value}</v></c>")),
                Cell::Skip => {}
            }
        }
        self.xml.push_str("</row>");
    }

    /// Dòng trống giữa hai mục.
    fn blank(&mut self) {
        self.keep(HEIGHT_BLANK);
        self.page_used += HEIGHT_BLANK;
        self.last += 1;
    }

    /// Thanh mục 「■ …」 + dòng tên cột, cùng trang với dòng đầu của mục (`first` = chiều cao dòng đó).
    fn section_head(&mut self, label: &str, first: f64, headers: &[&str; COLUMNS]) {
        self.keep(HEIGHT_BAR + HEIGHT_HEADER + first);
        let text = format!("■ {label}");
        let mut cells = vec![Cell::Text(&text, style::BAR)];
        cells.extend(std::iter::repeat_n(Cell::Text("", style::BAR_FILL), COLUMNS - 1));
        self.row(HEIGHT_BAR, &cells);
        self.row(HEIGHT_HEADER, &headers.map(|h| Cell::Text(h, style::HEADER)));
    }

    /// `<rowBreaks>`: ngắt trang thủ công sau dòng cuối của mỗi trang.
    fn breaks_xml(&self) -> String {
        if self.breaks.is_empty() {
            return String::new();
        }
        let items: String = self.breaks.iter().map(|r| format!("<brk id=\"{r}\" max=\"16383\" man=\"1\"/>")).collect();
        format!("<rowBreaks count=\"{n}\" manualBreakCount=\"{n}\">{items}</rowBreaks>", n = self.breaks.len())
    }
}

/// Kiểu dòng theo kind (như 凡例); dòng của mục 枝番のみ更新 để trắng (`plain`).
fn row_style(row: &Row, plain: bool) -> u32 {
    match row.kind {
        _ if plain => style::ROW_PLAIN,
        KIND_ADDED => style::ROW_ADDED,
        KIND_DELETED => style::ROW_DELETED,
        KIND_NONE => style::ROW_PLAIN,
        _ => style::ROW_CHANGED,
    }
}

/// Một mục của sheet 1: thanh + tên cột + các dòng; `empty_note` = mục không có dòng thì ghi một dòng 「該当なし」.
fn write_section(rows_xml: &mut SheetRows, label: &str, rows: &[Row], plain: bool, empty_note: bool, headers: &[&str; COLUMNS]) {
    let lines: Vec<([&str; COLUMNS], f64)> = rows
        .iter()
        .map(|row| {
            let texts = [
                row.no.as_str(),
                row.dpt.as_str(),
                row.cls.as_str(),
                row.kind,
                row.theme.as_str(),
                row.maker.as_str(),
                row.name.as_str(),
                row.price.as_str(),
                row.change.as_str(),
                row.list.as_str(),
            ];
            (texts, fitted_height(&texts, &WIDTHS))
        })
        .collect();
    rows_xml.section_head(label, lines.first().map_or(HEIGHT_ROW, |(_, h)| *h), headers);
    for ((texts, height), row) in lines.into_iter().zip(rows) {
        let xf = row_style(row, plain);
        rows_xml.row(height, &texts.map(|text| Cell::Text(text, xf)));
    }
    if rows.is_empty() && empty_note {
        let mut cells = [Cell::Text("", style::ROW_PLAIN); COLUMNS];
        cells[NONE_COLUMN] = Cell::Text(NONE_TEXT, style::ROW_PLAIN);
        rows_xml.row(HEIGHT_ROW, &cells);
    }
}

/// XML của sheet 1 `出力_<tên>` (bảng chung) theo mẫu.
fn sheet_xml(heading: &Heading, diff: &DiffList) -> String {
    table_xml(heading, &diff.sections, &diff.deleted, &diff.branch_only, true)
}

/// XML của một sheet bảng (bảng chung hoặc một bản, cùng bố cục): A1 = `heading.title`; `selected` = sheet đang mở khi
/// mở file (chỉ sheet 1).
fn table_xml(heading: &Heading, sections: &[Section], deleted: &[Row], branch_only: &[Row], selected: bool) -> String {
    // リスト分析: cột 状態 / 変更箇所.
    let headers = if heading.analysis { &ANALYSIS_HEADERS } else { &HEADERS };
    let mut rows = SheetRows::default();
    rows.row(HEIGHT_TITLE, &[Cell::Text(heading.title, style::TITLE)]);
    rows.row(
        HEIGHT_LEGEND,
        &[
            Cell::Text("凡例：", style::LEGEND_LABEL),
            Cell::Skip,
            Cell::Skip,
            Cell::Text(KIND_ADDED, style::LEGEND_ADDED),
            Cell::Text(KIND_CHANGED, style::LEGEND_CHANGED),
            Cell::Text(KIND_DELETED, style::LEGEND_DELETED),
            Cell::Text(heading.info, style::INFO),
        ],
    );
    rows.blank();
    for section in sections {
        write_section(&mut rows, &section.label, &section.rows, false, false, headers);
        rows.blank();
    }
    write_section(&mut rows, KIND_DELETED, deleted, false, true, headers);
    if !branch_only.is_empty() {
        rows.blank();
        write_section(&mut rows, BRANCH_ONLY_SECTION, branch_only, true, false, headers);
    }
    let cols: String = WIDTHS.iter().enumerate().map(|(i, w)| format!("<col min=\"{n}\" max=\"{n}\" width=\"{w}\" customWidth=\"1\"/>", n = i + 1)).collect();
    format!(
        "{XML_HEAD}<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr><dimension ref=\"A1:{end}{last}\"/>\
         <sheetViews><sheetView{tab} workbookViewId=\"0\"><pane ySplit=\"3\" topLeftCell=\"A4\" activePane=\"bottomLeft\" state=\"frozen\"/>\
         <selection pane=\"bottomLeft\" activeCell=\"A4\" sqref=\"A4\"/></sheetView></sheetViews>\
         <sheetFormatPr baseColWidth=\"8\" defaultColWidth=\"8.85546875\" defaultRowHeight=\"14.1\"/><cols>{cols}</cols><sheetData>{data}</sheetData>\
         <pageMargins left=\"0.75\" right=\"0.75\" top=\"1\" bottom=\"1\" header=\"0.5\" footer=\"0.5\"/>\
         <pageSetup paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"0\"/>\
         <headerFooter><oddFooter>{FOOTER}</oddFooter></headerFooter>{breaks}</worksheet>",
        tab = if selected { " tabSelected=\"1\"" } else { "" },
        end = column(COLUMNS - 1),
        last = rows.last,
        data = rows.xml,
        breaks = rows.breaks_xml(),
    )
}

/// XML của sheet 2 `DPT分類まとめ`: tiêu đề A1 (「【３６土 DPT・分類別まとめ】」, không có tên → 「【DPT・分類別まとめ】」), tên cột
/// ở dòng 3, mỗi DPT một dòng (số đếm là SỐ), dòng 合計 cuối. Có dòng 削除 thì thêm cột 削除 giữa 枝番のみ và 合計.
fn summary_xml(heading: &Heading, diff: &DiffList) -> String {
    // リスト分析: cột 追加 / 変更 / なし / 削除 / 合計 (không có 枝番のみ).
    let analysis = heading.analysis;
    let with_deleted = !analysis && diff.dpt.total().deleted > 0;
    let mut headers = if analysis { vec!["DPT", "分類", "部門", KIND_ADDED, KIND_CHANGED, KIND_NONE, KIND_DELETED] } else { vec!["DPT", "分類", "部門", KIND_ADDED, KIND_CHANGED, BRANCH_ONLY] };
    let mut widths: Vec<f64> = SUMMARY_WIDTHS.to_vec();
    if analysis {
        widths.extend([SUMMARY_COUNT_WIDTH; 4]);
    } else {
        widths.extend([SUMMARY_COUNT_WIDTH, SUMMARY_COUNT_WIDTH, SUMMARY_BRANCH_WIDTH]);
    }
    if with_deleted {
        headers.push(KIND_DELETED);
        widths.push(SUMMARY_COUNT_WIDTH);
    }
    headers.push(TOTAL);
    widths.push(SUMMARY_COUNT_WIDTH);
    let counts = |r: &DptRow| {
        let mut values = if analysis { vec![r.added, r.changed, r.unchanged, r.deleted] } else { vec![r.added, r.changed, r.branch_only] };
        if with_deleted {
            values.push(r.deleted);
        }
        values.push(r.total());
        values
    };
    let mut rows = SheetRows::default();
    let title = if heading.label.is_empty() { "【DPT・分類別まとめ】".to_string() } else { format!("【{} DPT・分類別まとめ】", heading.label) };
    rows.row(HEIGHT_TITLE, &[Cell::Text(&title, style::TITLE)]);
    rows.blank();
    rows.row(HEIGHT_HEADER, &headers.iter().map(|h| Cell::Text(h, style::HEADER)).collect::<Vec<_>>());
    for r in &diff.dpt.rows {
        let texts = [r.dpt.as_str(), r.cls.as_str(), r.dept.as_str()];
        let mut cells: Vec<Cell> = texts.iter().map(|t| Cell::Text(t, style::ROW_PLAIN)).collect();
        cells.extend(counts(r).into_iter().map(|n| Cell::Number(n, style::ROW_PLAIN)));
        rows.row(fitted_height(&texts, &widths), &cells);
    }
    let total = diff.dpt.total();
    let mut cells = vec![Cell::Text(TOTAL, style::HEADER), Cell::Text("", style::HEADER), Cell::Text("", style::HEADER)];
    cells.extend(counts(&total).into_iter().map(|n| Cell::Number(n, style::HEADER)));
    rows.row(HEIGHT_ROW, &cells);
    let cols: String = widths.iter().enumerate().map(|(i, w)| format!("<col min=\"{n}\" max=\"{n}\" width=\"{w}\" customWidth=\"1\"/>", n = i + 1)).collect();
    format!(
        "{XML_HEAD}<worksheet xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><dimension ref=\"A1:{end}{last}\"/>\
         <sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>\
         <sheetFormatPr baseColWidth=\"8\" defaultColWidth=\"8.85546875\" defaultRowHeight=\"14.1\"/><cols>{cols}</cols><sheetData>{data}</sheetData>\
         <pageMargins left=\"0.75\" right=\"0.75\" top=\"1\" bottom=\"1\" header=\"0.5\" footer=\"0.5\"/></worksheet>",
        end = column(widths.len() - 1),
        last = rows.last,
        data = rows.xml,
    )
}

/// Các phần của gói xlsx: (đường dẫn trong zip, nội dung). Sheet theo thứ tự: bảng chung, các bản (`editions`, thứ tự
/// `PATTERNS`), DPT分類まとめ.
fn workbook_parts(heading: &Heading, diff: &DiffList, editions: &[Edition]) -> Vec<(String, String)> {
    let mut sheets: Vec<&str> = vec![heading.sheet];
    sheets.extend(editions.iter().map(|e| e.sheet.as_str()));
    sheets.push(SUMMARY_SHEET);
    // Sheet bảng (bảng chung + các bản): dòng 1–2 lặp lại ở đầu mỗi trang in.
    let tables = 1 + editions.len();
    let sheet_types: String = (1..=sheets.len())
        .map(|n| format!("<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"))
        .collect();
    let content_types = format!(
        "{XML_HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>{sheet_types}</Types>"
    );
    let root_rels = format!(
        "{XML_HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
    );
    let sheet_list: String = sheets.iter().enumerate().map(|(i, name)| format!("<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>", escape(name), n = i + 1)).collect();
    let titles: String = sheets[..tables]
        .iter()
        .enumerate()
        .map(|(i, name)| format!("<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{i}\">'{}'!{PRINT_TITLE_ROWS}</definedName>", escape(&name.replace('\'', "''"))))
        .collect();
    let workbook = format!(
        "{XML_HEAD}<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><workbookPr/><bookViews><workbookView activeTab=\"0\"/></bookViews><sheets>{sheet_list}</sheets>\
         <definedNames>{titles}</definedNames></workbook>"
    );
    let sheet_rels: String = (1..=sheets.len()).map(|n| format!("<Relationship Id=\"rId{n}\" Type=\"{REL_NS}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>")).collect();
    let workbook_rels = format!(
        "{XML_HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{sheet_rels}\
         <Relationship Id=\"rId{styles}\" Type=\"{REL_NS}/styles\" Target=\"styles.xml\"/></Relationships>",
        styles = sheets.len() + 1
    );
    let mut parts = vec![
        ("[Content_Types].xml".to_string(), content_types),
        ("_rels/.rels".to_string(), root_rels),
        ("xl/workbook.xml".to_string(), workbook),
        ("xl/_rels/workbook.xml.rels".to_string(), workbook_rels),
        ("xl/styles.xml".to_string(), format!("{XML_HEAD}{STYLES}")),
        ("xl/worksheets/sheet1.xml".to_string(), sheet_xml(heading, diff)),
    ];
    for (index, edition) in editions.iter().enumerate() {
        // Sheet bản: tiêu đề bản ở A1, cùng dòng 2 (凡例 + thông tin lần xuất) như sheet bảng chung.
        let own = Heading { title: &edition.title, sheet: &edition.sheet, ..*heading };
        parts.push((format!("xl/worksheets/sheet{}.xml", index + 2), table_xml(&own, &edition.sections, &edition.deleted, &edition.branch_only, false)));
    }
    parts.push((format!("xl/worksheets/sheet{}.xml", sheets.len()), summary_xml(heading, diff)));
    parts
}

/// Ghi file Excel (ghi ra file tạm rồi đổi tên, không để lại file dở khi lỗi): bảng chung, các bản (`editions`; rỗng
/// thì không có sheet bản), DPT分類まとめ.
pub fn write_workbook(path: &Path, heading: &Heading, diff: &DiffList, editions: &[Edition]) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = path.with_file_name(format!("{name}.tmp-{}", std::process::id()));
    let written = (|| -> zip::result::ZipResult<()> {
        let mut zip = ZipWriter::new(std::fs::File::create(&temporary)?);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (part, body) in workbook_parts(heading, diff, editions) {
            zip.start_file(part, options)?;
            zip.write_all(body.as_bytes())?;
        }
        zip.finish()?;
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("{}: {e}", path.display()));
    }
    std::fs::rename(&temporary, path).map_err(|e| {
        let _ = std::fs::remove_file(&temporary);
        format!("{}: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    use crate::list_alloc::{diff_list, editions, patterns_from, Section};
    use crate::models::ListRecord;

    const INFO: &str = "1107号｜リスト YO202610211400 ～ YO202610231200（4 ファイル）｜出力 2026/11/02 15:04";

    /// Giới hạn của Excel: ô tối đa 32.767 ký tự, dòng cao tối đa 409pt (chữ bất thường, vd sau Claude review).
    #[test]
    fn caps_cell_text_and_row_height() {
        assert_eq!(escape(&"あ".repeat(40_000)).chars().count(), CELL_MAX_CHARS);
        assert_eq!(escape("a&b"), "a&amp;b");
        assert_eq!(row_height(1000, HEIGHT_ROW), ROW_MAX_HEIGHT);
        assert_eq!(row_height(2, HEIGHT_ROW), 39.0);
        assert_eq!(row_height(1, HEIGHT_ROW), HEIGHT_ROW);
    }

    fn heading() -> Heading<'static> {
        Heading { label: "1107号", title: "【1107号 差分リスト（実施店パターン6510）】", sheet: "出力_1107号", info: INFO, analysis: false }
    }

    /// 差分リスト mẫu: 0001-00 追加 (1日目), 0002-01 (×, số đầu tiên ≥ 01) = 枝番のみ, 0003-02 変更 tên dài + nhiều mức giá (通し),
    /// `gone` thì thêm 0004 00 → 01 xám hết (削除).
    fn sample(gone: bool) -> DiffList {
        diff_list(&sample_records(gone))
    }

    fn sample_records(gone: bool) -> Vec<ListRecord> {
        let record = |list_no: &str, edaban: i64, name: &str, days: &[i64], file: &str| {
            let mut r = ListRecord::new(list_no.into(), edaban, name.into());
            r.store_pattern_no = "6510".into();
            (r.dept_code, r.dept_sub, r.dept_name) = ("561".into(), "果実".into(), "青果部".into());
            (r.dept_theme, r.maker_or_origin) = ("秋の味覚".into(), "青森県産".into());
            r.price_ex = Some(398);
            r.days = days.iter().copied().collect();
            r.stores_all = vec!["202".into(), "203".into()];
            r.source_file = file.into();
            r.page_index = list_no.parse::<i64>().unwrap() + 40;
            r
        };
        let mut crossed = record("0002", 1, "サンふじりんご", &[1], "1107号YO202610221400.pdf");
        crossed.cancelled = true;
        let mut long = record("0003", 2, "とても長い商品名の例 & <特売> 国産若鶏もも肉からあげ用", &[], "1107号YO202610211400.pdf");
        long.dept_code = "332".into();
        long.multi_prices = vec![(1, 148, 159), (3, 398, 429)];
        long.multi_price_units = vec!["パック".into(), "パック".into()];
        let mut records = vec![record("0001", 0, "まぐろたたき", &[1], "1107号YO202610211400.pdf"), crossed, long];
        if gone {
            let mut gray = record("0004", 1, "ブロッコリー", &[2], "1107号YO202610231200.pdf");
            gray.stores_excluded = gray.stores_all.iter().cloned().collect();
            records.push(record("0004", 0, "ブロッコリー", &[2], "1107号YO202610211400.pdf"));
            records.push(gray);
        }
        records
    }

    /// 3 bản của `sample_records`: lưới 202 / 203 → 日常版 (202) và 郊外小型版 (203); 毎日来店型版 trống.
    fn sample_editions(gone: bool) -> Vec<Edition> {
        let table = r#"{"editions": {"日常型版": {"stores": {"202": "下板橋"}}, "郊外小型版": {"stores": {"203": "習志野台"}}, "毎日来店型版": {"stores": {"275": "妙蓮寺"}}}}"#;
        let patterns = patterns_from(&crate::store_editions::StoreEditions::parse(table).unwrap()).unwrap();
        editions(&sample_records(gone), &patterns)
    }

    fn entry(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> String {
        let mut text = String::new();
        archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
        text
    }

    /// Ghi ra thư mục tạm rồi đọc lại: đủ phần của gói, 2 sheet đúng tên / thứ tự; sheet 1 theo mẫu (tiêu đề, 凡例, ô G2,
    /// 10 cột, mục ngày → 削除 「該当なし」 → 枝番のみ更新 dòng trắng, màu dòng theo kind, độ rộng cột, cố định A4, bản in);
    /// sheet 2 DPT分類まとめ (số đếm là số, dòng 合計, không có cột 削除 khi không có dòng 削除).
    #[test]
    fn writes_workbook_with_two_sheets() {
        let dir = std::env::temp_dir().join(format!("flyer-check-alloc-xlsx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("1107号_差分リスト_YO202610231200.xlsx");
        write_workbook(&path, &heading(), &sample(false), &[]).unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut names: Vec<String> = archive.file_names().map(str::to_string).collect();
        names.sort();
        assert_eq!(
            names,
            ["[Content_Types].xml", "_rels/.rels", "xl/_rels/workbook.xml.rels", "xl/styles.xml", "xl/workbook.xml", "xl/worksheets/sheet1.xml", "xl/worksheets/sheet2.xml"]
        );
        let workbook = entry(&mut archive, "xl/workbook.xml");
        let first = workbook.find("name=\"出力_1107号\"").unwrap();
        assert!(first < workbook.find("name=\"DPT分類まとめ\"").unwrap(), "{workbook}");
        assert!(workbook.contains("<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"0\">'出力_1107号'!$1:$2</definedName>"), "{workbook}");
        let sheet1 = entry(&mut archive, "xl/worksheets/sheet1.xml");
        let text = |at: &str, value: &str, xf: u32| format!("<c r=\"{at}\" s=\"{xf}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{value}</t></is></c>");
        for needle in [
            text("A1", "【1107号 差分リスト（実施店パターン6510）】", style::TITLE),
            text("A2", "凡例：", style::LEGEND_LABEL),
            text("D2", "追加", style::LEGEND_ADDED),
            text("E2", "変更", style::LEGEND_CHANGED),
            text("F2", "削除", style::LEGEND_DELETED),
            text("G2", INFO, style::INFO),
            text("A4", "■ 1日目", style::BAR),
            format!("<c r=\"J4\" s=\"{}\"/>", style::BAR_FILL),
            text("B5", "DPT", style::HEADER),
            text("E5", "部門テーマ", style::HEADER),
            text("F5", "メーカー／ブランド／産地", style::HEADER),
            text("G5", "商品名", style::HEADER),
            text("J5", "リスト（ファイル・ページ）", style::HEADER),
            text("A6", "0001-00", style::ROW_ADDED),
            text("B6", "561", style::ROW_ADDED),
            text("C6", "果実", style::ROW_ADDED),
            text("E6", "秋の味覚", style::ROW_ADDED),
            text("F6", "青森県産", style::ROW_ADDED),
            text("G6", "まぐろたたき", style::ROW_ADDED),
            text("J6", "1107号YO202610211400.pdf・41ページ", style::ROW_ADDED),
        ] {
            assert!(sheet1.contains(&needle), "{needle}\n{sheet1}");
        }
        assert!(!sheet1.contains("r=\"B2\"") && !sheet1.contains("r=\"C2\""), "B2 / C2 trống");
        for needle in [
            "■ 通し",
            "&amp; &lt;特売&gt;",
            "1パック 148円／3パック 398円",
            "topLeftCell=\"A4\"",
            "<pageSetup paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"0\"/>",
            "<oddFooter>&amp;C&amp;P / &amp;N</oddFooter>",
            "<col min=\"9\" max=\"9\" width=\"52\" customWidth=\"1\"/>",
            "<col min=\"6\" max=\"6\" width=\"22\" customWidth=\"1\"/>",
            "<col min=\"2\" max=\"2\" width=\"7\" customWidth=\"1\"/>",
            "<dimension ref=\"A1:J",
        ] {
            assert!(sheet1.contains(needle), "{needle}");
        }
        // Mục 削除 luôn có: không có dòng → một dòng 「該当なし」 ở cột G (商品名), các ô khác trống có viền.
        let deleted_at = sheet1.find("■ 削除").unwrap();
        let after = &sheet1[deleted_at..];
        let none_row = after.split("<row ").nth(2).unwrap();
        assert!(none_row.contains(&text(&format!("G{}", none_row.split('"').nth(1).unwrap()), NONE_TEXT, style::ROW_PLAIN)) && none_row.contains(&format!("s=\"{}\"/>", style::ROW_PLAIN)), "{none_row}");
        // Mục 枝番のみ sau 削除, dòng trắng (ROW_PLAIN) dù kind 変更.
        let branch_at = sheet1.find(&format!("■ {BRANCH_ONLY_SECTION}")).unwrap();
        assert_eq!(BRANCH_ONLY_SECTION, "枝番のみ更新（内容変更なし／参考）");
        assert!(branch_at > deleted_at);
        let branch_row = sheet1[branch_at..].split("<row ").find(|row| row.contains(">0002-01<")).unwrap();
        assert!(branch_row.contains(&format!("s=\"{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">変更<", style::ROW_PLAIN)), "{branch_row}");
        assert!(branch_row.contains("枝番 01：内容変更なし（×印）"), "{branch_row}");
        // 変更 tên dài (cột G rộng 40) → dòng cao 2 dòng.
        let long_row = sheet1.split("<row ").find(|row| row.contains(">0003-02<")).unwrap();
        assert!(long_row.contains("ht=\"39\"") && long_row.contains(&format!("s=\"{}\"", style::ROW_CHANGED)), "{long_row}");
        assert!(!sheet1.contains("<rowBreaks"));
        let sheet2 = entry(&mut archive, "xl/worksheets/sheet2.xml");
        for needle in [
            text("A1", "【1107号 DPT・分類別まとめ】", style::TITLE),
            text("A3", "DPT", style::HEADER),
            text("F3", "枝番のみ", style::HEADER),
            text("G3", "合計", style::HEADER),
            text("A4", "332", style::ROW_PLAIN),
            format!("<c r=\"E4\" s=\"{}\"><v>1</v></c>", style::ROW_PLAIN),
            text("A5", "561", style::ROW_PLAIN),
            format!("<c r=\"D5\" s=\"{}\"><v>1</v></c>", style::ROW_PLAIN),
            format!("<c r=\"F5\" s=\"{}\"><v>1</v></c>", style::ROW_PLAIN),
            format!("<c r=\"G5\" s=\"{}\"><v>2</v></c>", style::ROW_PLAIN),
            text("A6", "合計", style::HEADER),
            format!("<c r=\"G6\" s=\"{}\"><v>3</v></c>", style::HEADER),
            "<dimension ref=\"A1:G6\"/>".to_string(),
            "<col min=\"3\" max=\"3\" width=\"13\" customWidth=\"1\"/>".to_string(),
        ] {
            assert!(sheet2.contains(&needle), "{needle}\n{sheet2}");
        }
        assert!(!sheet2.contains(">削除<") && !sheet2.contains("r=\"A2\""));
        let styles = entry(&mut archive, "xl/styles.xml");
        for color in [COLOR_ADDED, COLOR_CHANGED, COLOR_DELETED, "1F4E78", "DDEBF7", "7F7F7F"] {
            assert!(styles.contains(&format!("FF{color}")), "{color}");
        }
        assert!(styles.starts_with(&format!("{XML_HEAD}<styleSheet")) && styles.contains("<font><sz val=\"11\"/><name val=\"Yu Gothic\"/>"));
        drop(archive);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Có 3 bản (CONTRACT-v2b): 5 sheet theo thứ tự bảng chung, 日常版, 郊外小型版, 毎日来店型版, DPT分類まとめ; sheet bản y
    /// như sheet bảng chung (A1 = tiêu đề bản, dòng 2 凡例 + thông tin lần xuất, cố định A4, 10 cột, màu dòng, 削除 「該当なし」,
    /// lặp dòng 1–2 khi in), chỉ sheet 1 được chọn; DPT分類まとめ vẫn tính trên bảng chung.
    #[test]
    fn writes_workbook_with_edition_sheets() {
        let dir = std::env::temp_dir().join(format!("flyer-check-alloc-xlsx-editions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("1107号_差分リスト_YO202610231200.xlsx");
        let editions = sample_editions(true);
        write_workbook(&path, &heading(), &sample(true), &editions).unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let workbook = entry(&mut archive, "xl/workbook.xml");
        let sheets: Vec<&str> = workbook.split("<sheet name=\"").skip(1).map(|p| p.split('"').next().unwrap()).collect();
        assert_eq!(sheets, ["出力_1107号", "出力_日常版", "出力_郊外小型版", "出力_毎日来店型版", "DPT分類まとめ"]);
        for (i, name) in sheets[..4].iter().enumerate() {
            assert!(workbook.contains(&format!("<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{i}\">'{name}'!$1:$2</definedName>")), "{workbook}");
        }
        assert!(!workbook.contains("localSheetId=\"4\""));
        let types = entry(&mut archive, "[Content_Types].xml");
        assert_eq!(types.matches("/xl/worksheets/sheet").count(), 5);
        let rels = entry(&mut archive, "xl/_rels/workbook.xml.rels");
        assert!(rels.contains("Id=\"rId5\"") && rels.contains("Target=\"worksheets/sheet5.xml\"") && rels.contains("<Relationship Id=\"rId6\""), "{rels}");
        let text = |at: &str, value: &str, xf: u32| format!("<c r=\"{at}\" s=\"{xf}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{value}</t></is></c>");
        let daily = entry(&mut archive, "xl/worksheets/sheet2.xml");
        for needle in [
            text("A1", "【日常版（IY3店舗含む）】", style::TITLE),
            text("D2", "追加", style::LEGEND_ADDED),
            text("G2", INFO, style::INFO),
            text("A4", "■ 1日目", style::BAR),
            text("J5", "リスト（ファイル・ページ）", style::HEADER),
            text("A6", "0001-00", style::ROW_ADDED),
            "topLeftCell=\"A4\"".to_string(),
            "<col min=\"9\" max=\"9\" width=\"52\" customWidth=\"1\"/>".to_string(),
        ] {
            assert!(daily.contains(&needle), "{needle}\n{daily}");
        }
        assert!(daily.contains("■ 削除") && daily.contains(">0004-01<") && daily.contains("■ 枝番のみ更新"));
        assert!(!daily.contains("tabSelected"));
        assert!(entry(&mut archive, "xl/worksheets/sheet1.xml").contains("tabSelected=\"1\""));
        assert!(entry(&mut archive, "xl/worksheets/sheet3.xml").contains(&text("A1", "【郊外小型版】", style::TITLE)));
        // Bản không có dòng nào: chỉ mục 削除 「該当なし」.
        let every_day = entry(&mut archive, "xl/worksheets/sheet4.xml");
        assert!(every_day.contains(&text("A1", "【毎日来店型版】", style::TITLE)) && every_day.contains(&text("A4", "■ 削除", style::BAR)), "{every_day}");
        assert!(every_day.contains(">該当なし<") && !every_day.contains("■ 1日目") && !every_day.contains("■ 枝番のみ"));
        let summary = entry(&mut archive, "xl/worksheets/sheet5.xml");
        assert_eq!(summary, summary_xml(&heading(), &sample(true)));
        drop(archive);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Có dòng 削除: mục 削除 tô xám, không còn 「該当なし」; sheet 2 thêm cột 削除 giữa 枝番のみ và 合計.
    #[test]
    fn deleted_rows_and_summary_column() {
        let diff = sample(true);
        let sheet1 = sheet_xml(&heading(), &diff);
        assert!(!sheet1.contains("該当なし"));
        let row = sheet1.split("<row ").find(|row| row.contains(">0004-01<")).unwrap();
        assert!(row.contains(&format!("s=\"{}\"", style::ROW_DELETED)) && row.contains("（全店舗グレー）"), "{row}");
        let sheet2 = summary_xml(&heading(), &diff);
        let header: Vec<&str> = sheet2.split("<row r=\"3\"").nth(1).unwrap().split("</row>").next().unwrap().split("preserve\">").skip(1).map(|p| p.split('<').next().unwrap()).collect();
        assert_eq!(header, ["DPT", "分類", "部門", "追加", "変更", "枝番のみ", "削除", "合計"]);
        assert!(sheet2.contains("<col min=\"8\" max=\"8\" width=\"8\" customWidth=\"1\"/>") && sheet2.contains("<dimension ref=\"A1:H6\"/>"), "{sheet2}");
    }

    /// Chiều cao từng dòng `1..=last` của sheet (dòng không có `<row>` = dòng trống 14.1) và kiểu ô đầu của dòng.
    fn sheet_rows(xml: &str) -> Vec<(f64, u32)> {
        let last: usize = xml.split("<dimension ref=\"A1:J").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
        let mut rows = vec![(HEIGHT_BLANK, 0u32); last];
        for part in xml.split("<row r=\"").skip(1) {
            let r: usize = part.split('"').next().unwrap().parse().unwrap();
            let ht: f64 = part.split("ht=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
            let s: u32 = part.split(" s=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
            rows[r - 1] = (ht, s);
        }
        rows
    }

    /// Ngắt trang: mỗi trang không vượt `PAGE_CAPACITY` (trang 2 trở đi tính cả dòng 1–2 lặp lại); trang không bao giờ kết
    /// thúc bằng thanh mục hay dòng tên cột.
    #[test]
    fn page_breaks_keep_section_heads_with_rows() {
        let row = |no: usize, kind: &'static str| Row::for_test(&format!("{no:04}-00"), kind, "商品", "398円", "");
        let mut diff = sample(false);
        diff.sections = vec![
            Section { label: "1日目".into(), rows: (0..30).map(|i| row(i, KIND_ADDED)).collect() },
            Section { label: "1,2日目".into(), rows: (30..55).map(|i| row(i, KIND_CHANGED)).collect() },
        ];
        let xml = sheet_xml(&heading(), &diff);
        let rows = sheet_rows(&xml);
        let breaks: Vec<usize> = xml.split("<brk id=\"").skip(1).map(|p| p.split('"').next().unwrap().parse().unwrap()).collect();
        assert!(xml.contains(&format!("<rowBreaks count=\"{n}\" manualBreakCount=\"{n}\">", n = breaks.len())));
        assert!(breaks.len() >= 2, "{breaks:?}");
        let mut start = 0;
        for (page, end) in breaks.iter().copied().chain([rows.len()]).enumerate() {
            let used: f64 = rows[start..end].iter().map(|(h, _)| h).sum::<f64>() + if page > 0 { HEIGHT_PRINT_TITLES } else { 0.0 };
            assert!(used <= PAGE_CAPACITY, "trang {page}: {used}");
            if end < rows.len() {
                let (_, last_style) = rows[end - 1];
                assert!(![style::BAR, style::HEADER].contains(&last_style), "trang {page} kết thúc bằng thanh / tên cột");
            }
            start = end;
        }
    }

    #[test]
    fn line_estimate() {
        assert_eq!(line_count("398円", 12.0), 1);
        assert_eq!(line_count("国産若鶏もも肉からあげ用", 22.0), 2);
        assert_eq!(row_height(1, HEIGHT_ROW), 18.0);
        assert_eq!(row_height(2, HEIGHT_ROW), 39.0);
        assert_eq!(line_count("生食用ボイルずわいがに", 22.0), 1);
        // Excel thật (1121 0179-00): chữ sau khoảng trắng không đủ chỗ thì sang dòng mới → 6 dòng.
        assert_eq!(line_count("●ブルガリアヨーグルトLB81プレーン( 400g)●ブルガリアヨーグルトアロエ( 70g×4)●北海道十勝ミルクきわだつヨ ー", 22.0), 6);
        assert_eq!(line_count("a\nb", 22.0), 2);
        assert_eq!(fitted_height(&["【10/21 14:00】新規（枝番00）\n【10/22 14:00】枝番 00→01：内容変更なし（×印）"], &[52.0]), 39.0);
        assert_eq!(escape("a\u{1}b\"c"), "ab&quot;c");
    }
}
