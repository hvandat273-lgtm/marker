//! 掲載商品リスト — đọc List dạng Excel (bản xuất 「CEMGCSVXLS」 của một 実施店パターン, `.xlsx`) thành `ListRecord` cho
//! lệnh `list-alloc` (người dùng 2026-11-02: 「thay đổi file đầu vào, sẽ sử dụng file excel…」; hợp đồng
//! `tmp\list_alloc_impl\diff_v2\CONTRACT-v3-excel.md` §1–§2). Nhận cả Excel lẫn List PDF; một lượt có thể trộn.
//!
//! Mỗi file là bản chụp TOÀN BỘ List của 実施店パターン tại 「作成日時」; màu ô cho biết đổi gì so với lần xuất trước
//! (「前回作成日時」): ô 商提リストNo. tô màu 「追加データ」 → dòng 追加, tô 「対象外データ」 → dòng 対象外 (như ×印 của List
//! PDF: `cancelled`), ô nào tô 「変更データ」 → ô đó đổi. Màu so theo danh tính (indexed / rgb / theme+tint) với 4 ô chú
//! thích của chính file, không mã hoá cứng số màu. Một dòng chính (ô 行番号 trống) = một bản ghi; các dòng phụ `BM1` /
//! `複1`… ngay sau là các bậc 複数売価 của dòng đó. Cột tìm THEO TÊN (dòng 行番号 và 2 dòng dưới), không theo chữ cái.
//!
//! Đọc bằng crate `zip` có sẵn + bộ đọc XML nhỏ ở đây (không thêm crate): chuỗi dùng chung (bỏ phiên âm `<rPh>`), thực
//! thể XML, màu nền của style, hệ ngày 1900 / 1904. Không dùng bộ đọc List PDF (`list_parser`): đổi bộ đọc đó làm hệ
//! thống kiểm phải đọc lại mọi List đã lưu.
//!
//! Bản ghi Excel nhận ra theo đuôi `.xlsx` của `source_file` (`is_excel`). Những gì `list_alloc` cần mà `ListRecord`
//! không có trường (trạng thái dòng, các ô đổi, 更新, 金額 đã tính, 前回作成日時, ngày 日替, 枝番 của lần xuất trước) ghi
//! thành dòng đánh dấu 「[Excel] tên: giá trị」 ở đầu `raw_text` (`mark`); sau đó là chữ của mọi ô 「tên cột: giá trị」
//! cho Claude review.
//!
//! Chỉ dùng Excel, không theo 号 (người dùng 2026-11-02: 「file excel k có kì nên bỏ chức năng lưu kì…」,
//! `CONTRACT-v4-excel-only.md` §A): đọc file không cần 号 — ngày 日替 đọc thô (năm theo 作成日時), `days` / `day_spec`
//! tính sau khi biết ngày 1 (`set_days`: ngày của `--issue`, không có thì ngày 日替 sớm nhất của các file); セール指定コード
//! của file (`[Excel] セール指定コード`, `sale_codes`) đặt tên kết quả thay cho 号.
//!
//! So trực tiếp các file Excel (người dùng 2026-11-02, bản thiết kế phía Nhật: 「mỗi file Excel là bản đầy đủ; so 2 file
//! cũ/mới theo từng cột」, `CONTRACT-v5-excel-compare.md` §2, §4): `read_cells` đọc lại GIÁ TRỊ ô của từng mã (dòng chính +
//! dòng phụ, mọi cột trừ 行番号 / 商提リストNo. / 枝番 / 更新 và cột cửa hàng) — `ListRecord` không có chỗ (không sửa
//! models.rs) và chữ dòng trong `raw_text` đã gộp xuống dòng nên không so chính xác được; `compare_items` so hai số của một
//! mã (không xét màu) thành các mục 変更内容 (「{tên cột} {cũ}→{mới}」, 「金額 …」, chỗ của 「実施店」).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use regex::Regex;

use crate::models::{file_name, ListRecord};
use crate::normalize::nfkc;
use crate::pyfmt::{format_g, thousands};
use crate::pytime::PyDateTime;

/// Tiền tố của dòng đánh dấu trong `raw_text` của bản ghi Excel (chữ trích của List PDF không có).
pub const MARK: &str = "[Excel]";
/// Trạng thái dòng (`[Excel] 状態`): 追加 (ô 商提リストNo. tô 追加データ), 対象外 (tô 対象外データ), 変更 (có ô tô
/// 変更データ), なし.
pub const STATE_ADDED: &str = "追加";
pub const STATE_CHANGED: &str = "変更";
pub const STATE_EXCLUDED: &str = "対象外";
pub const STATE_NONE: &str = "なし";
const K_FILE: &str = "ファイル";
const K_CREATED: &str = "作成日時";
const K_PREVIOUS: &str = "前回作成日時";
const K_STATE: &str = "状態";
const K_CHANGED: &str = "変更箇所";
const K_UPDATED: &str = "更新";
const K_PRICE: &str = "金額";
const K_DATES: &str = "日替日付";
const K_PREV_EDABAN: &str = "前回枝番";
const K_SALE_CODE: &str = "セール指定コード";
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";
/// Lần xuất trước của một file: file Excel cùng 実施店パターン có 作成日時 cách 前回作成日時 của file này không quá chừng
/// này (CONTRACT-v3 §2.1).
const PREVIOUS_SLACK_SECONDS: i64 = 120;

/// Tên cột (CONTRACT-v3 §1) — so theo `key_of` (NFKC, bỏ khoảng trắng / xuống dòng).
const COL_ROW: &str = "行番号";
const COL_LIST: &str = "商提リストNo.";
const COL_EDABAN: &str = "枝番";
const COL_DPT: &str = "DPT";
const COL_THEME: &str = "部門テーマ";
const COL_DAYS: &str = "日替";
const COL_SALE: &str = "セール";
const COL_MAKER: &str = "メーカー／ブランド／産地";
const COL_NAME: &str = "チラシ商品名";
const COL_NOTE: &str = "商品説明";
const COL_OFF_KIND: &str = "割引区分";
const COL_OFF: &str = "割引";
const COL_OFF_UNIT: &str = "割引単位区分";
const COL_OFF_SWAP: &str = "割引差替";
const COL_UNIT: &str = "販売単位";
const COL_PRICE_IN: &str = "販売売価";
const COL_PRICE: &str = "販売売価（本体価格）";
const COL_SWAP: &str = "売価差替（本体価格）";
const COL_PHOTO: &str = "売込み情報撮影方法";
const COL_UPDATED: &str = "更新";
/// Tên ghi trong 変更内容 thay cho tên cột dài / nhóm cột (CONTRACT-v3 §2.1).
const PHOTO_LABEL: &str = "撮影方法";
const STORES_LABEL: &str = "実施店";

/// File List Excel theo đuôi (bộ đọc của lượt chọn theo đuôi: `.xlsx` → đây, còn lại → bộ đọc PDF).
pub fn is_xlsx_name(name: &str) -> bool {
    name.trim().to_lowercase().ends_with(".xlsx")
}

/// Bản ghi đọc từ List Excel (`source_file` đuôi `.xlsx`).
pub fn is_excel(record: &ListRecord) -> bool {
    is_xlsx_name(&record.source_file)
}

fn mark_line(key: &str, value: &str) -> String {
    format!("{MARK} {key}: {value}")
}

/// Giá trị của dòng đánh dấu 「[Excel] {key}: …」 trong `raw_text` (đã trim).
pub fn mark<'a>(raw: &'a str, key: &str) -> Option<&'a str> {
    raw.lines().find_map(|line| line.strip_prefix(MARK)?.trim_start().strip_prefix(key)?.strip_prefix(':').map(str::trim))
}

/// Hai dòng cửa hàng của `raw_text` (「実施店: ○ N店舗／× M店舗」, 「実施店（×）: …」 — `record_of` đếm mọi cột cửa hàng của
/// file) ghi lại theo lưới hiện tại của bản ghi, sau khi `list_alloc` bỏ các cửa hàng không đọc (`unused`) khỏi lưới (người
/// dùng 2026-11-30: người kiểm tra thấy ○ / × của cửa hàng không đọc rồi ghi nhầm vào 変更内容). Lưới không còn cửa hàng nào
/// → bỏ dòng đếm; không còn cửa hàng × nào → bỏ dòng 「実施店（×）」. Bản ghi không phải Excel: để nguyên.
pub fn recount_stores(record: &mut ListRecord, unused: &[String]) {
    if !is_excel(record) {
        return;
    }
    let (count, gray) = (format!("{STORES_LABEL}: ○ "), format!("{STORES_LABEL}（×）: "));
    let lines: Vec<String> = record
        .raw_text
        .lines()
        .filter_map(|line| {
            if line.starts_with(&count) {
                let (all, off) = (record.stores_all.len(), record.stores_excluded.len());
                (all > 0).then(|| format!("{count}{}店舗／× {off}店舗", all - off))
            } else if let Some(names) = line.strip_prefix(&gray) {
                let kept: Vec<&str> = names.split('・').filter(|name| !unused.iter().any(|code| name.starts_with(code.as_str()))).collect();
                (!kept.is_empty()).then(|| format!("{gray}{}", kept.join("・")))
            } else {
                Some(line.to_string())
            }
        })
        .collect();
    record.raw_text = lines.join("\n");
}

fn mark_time(raw: &str, key: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(mark(raw, key)?, TIME_FORMAT).ok()
}

/// 金額 của dòng Excel, tính lúc đọc (CONTRACT-v3 §2.2; `price_of`).
pub fn price(record: &ListRecord) -> String {
    mark(&record.raw_text, K_PRICE).unwrap_or("").to_string()
}

/// 状態 của dòng (ô 「状態」 ghi vào bản ghi: 追加 / 変更 / 対象外 / なし); không có → rỗng.
pub fn state_of(record: &ListRecord) -> &str {
    mark(&record.raw_text, K_STATE).unwrap_or("")
}

/// Mô tả khi dòng không ghi 変更箇所 (`change_desc`).
pub const NO_CHANGE_NOTE: &str = "（変更箇所の記載なし）";

/// Mô tả 変更内容 của một số đến từ Excel (CONTRACT-v3 §2.1, thay ô 「変更 内容」 của PDF): dòng 対象外 → 「対象外データ」;
/// có ô tô 変更 ngoài 枝番 → tên các cột đó theo thứ tự cột nối 「、」 (撮影方法, 実施店 như lúc đọc); dòng 追加 mà 枝番 ≥ 01
/// → 「追加データ」; chỉ ô 枝番 (hoặc không ô nào) → 「（変更箇所の記載なし）」 như PDF không có chữ trong ô.
pub fn change_desc(record: &ListRecord) -> String {
    change_desc_with(record, changed_cells(record))
}

/// `change_desc` với danh sách cột tô 変更 cho sẵn (リスト分析 bỏ 実施G数).
pub fn change_desc_with(record: &ListRecord, cells: Vec<&str>) -> String {
    let state = mark(&record.raw_text, K_STATE).unwrap_or("");
    if record.cancelled || state == STATE_EXCLUDED {
        return "対象外データ".to_string();
    }
    if !cells.is_empty() {
        return cells.join("、");
    }
    if state == STATE_ADDED && record.edaban >= 1 {
        return "追加データ".to_string();
    }
    NO_CHANGE_NOTE.to_string()
}

/// Tên các cột tô 変更 của dòng (ô 「変更箇所」 ghi vào bản ghi) theo thứ tự cột, bỏ 枝番.
pub fn changed_cells(record: &ListRecord) -> Vec<&str> {
    mark(&record.raw_text, K_CHANGED).unwrap_or("").split('、').map(str::trim).filter(|c| !c.is_empty() && key_of(c) != key_of(COL_EDABAN)).collect()
}

/// Cột 実施G数: 振り分け không so (người dùng 2026-11-05), リスト分析 không đọc ở 変更箇所 (người dùng 2026-11-06).
pub const COL_G_COUNT: &str = "実施G数";

/// Tên cột là 実施G数 (`COL_G_COUNT`, so sau NFKC, bỏ khoảng trắng).
pub fn is_g_count(column: &str) -> bool {
    key_of(column) == key_of(COL_G_COUNT)
}

/// 枝番 của mã ở lần xuất trước (file Excel của lượt có 作成日時 ≈ 前回作成日時, `link_previous`), dạng `06`.
pub fn previous_edaban(record: &ListRecord) -> Option<String> {
    mark(&record.raw_text, K_PREV_EDABAN).filter(|v| !v.is_empty()).map(str::to_string)
}

/// Các ngày 日替 của dòng (`[Excel] 日替日付`), để kiểm file thuộc 号.
pub fn day_dates(record: &ListRecord) -> Vec<NaiveDate> {
    mark(&record.raw_text, K_DATES).into_iter().flat_map(|v| v.split('・')).filter_map(|d| NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok()).collect()
}

/// 作成日時 của từng file Excel trong các bản ghi (tên file → giờ): lượt in để hiện / đặt tên của file Excel.
pub fn created_times(records: &[ListRecord]) -> BTreeMap<String, PyDateTime> {
    records.iter().filter(|r| is_excel(r)).filter_map(|r| r.printed_at.map(|t| (r.source_file.clone(), t))).collect()
}

/// 枝番 của lần xuất trước (CONTRACT-v3 §2.1): file Excel không in 「前回出力枝番」. Với mỗi dòng Excel, nếu trong các bản
/// ghi của lượt (đính kèm + List đã lưu, TRƯỚC khi lọc dòng) có file Excel khác cùng 実施店パターン mà 作成日時 cách
/// 前回作成日時 của file này ≤ 2 phút (đúng lần xuất trước; nhiều file thì gần nhất) và có mã đó → ghi 枝番 của mã trong
/// file đó (`[Excel] 前回枝番`). Không có thì để như cũ (số liền trước trong lịch sử, hoặc không có).
pub fn link_previous(records: &mut [ListRecord]) {
    let mut files: BTreeMap<String, (String, NaiveDateTime)> = BTreeMap::new();
    let mut codes: BTreeMap<(String, String), i64> = BTreeMap::new();
    for r in records.iter().filter(|r| is_excel(r)) {
        if let Some(created) = r.printed_at {
            files.entry(r.source_file.clone()).or_insert((r.store_pattern_no.clone(), created.naive));
        }
        codes.entry((r.source_file.clone(), r.list_no.clone())).or_insert(r.edaban);
    }
    for r in records.iter_mut().filter(|r| is_excel(r)) {
        let Some(previous) = mark_time(&r.raw_text, K_PREVIOUS) else { continue };
        let before = files
            .iter()
            .filter(|(name, (pattern, _))| **name != r.source_file && *pattern == r.store_pattern_no)
            .map(|(name, (_, created))| (name, (*created - previous).num_seconds().abs()))
            .filter(|(_, gap)| *gap <= PREVIOUS_SLACK_SECONDS)
            .min_by_key(|(_, gap)| *gap);
        let Some(edaban) = before.and_then(|(name, _)| codes.get(&(name.clone(), r.list_no.clone()))) else { continue };
        let line = mark_line(K_PREV_EDABAN, &format!("{edaban:02}"));
        // Ngay sau dòng đầu (cùng khối đánh dấu, không bị cắt khi chữ dòng dài).
        r.raw_text = match r.raw_text.split_once('\n') {
            Some((first, rest)) => format!("{first}\n{line}\n{rest}"),
            None => format!("{}\n{line}", r.raw_text),
        };
    }
}

/// Dòng Excel đổi trong lần xuất của file (CONTRACT-v3 §3): 追加, có ô tô 変更 (kể cả chỉ 枝番), hoặc 更新 trong
/// (前回作成日時, 作成日時]. File không ghi 前回作成日時 → mọi dòng coi như đổi.
fn changed_in_export(record: &ListRecord) -> bool {
    let raw = &record.raw_text;
    let Some(previous) = mark_time(raw, K_PREVIOUS) else { return true };
    if mark(raw, K_STATE) == Some(STATE_ADDED) || !mark(raw, K_CHANGED).unwrap_or("").is_empty() {
        return true;
    }
    let created = mark_time(raw, K_CREATED);
    mark_time(raw, K_UPDATED).is_some_and(|updated| updated > previous && created.is_none_or(|created| updated <= created))
}

/// Bỏ các dòng Excel không đổi trong lần xuất của file (`changed_in_export`); bản ghi PDF giữ nguyên. Gọi sau khi gộp mọi
/// file của lượt: mỗi dòng còn lại ≡ một trang của một lượt in PDF, các luật 差分リスト áp như cũ. Cùng mã + 枝番 có cả trang
/// PDF trong lượt (trộn PDF và Excel, hoặc kho có cả hai): giữ trang PDF (có 前回出力枝番, giá theo nhóm cửa hàng), bỏ dòng
/// Excel trùng — cùng 枝番 là cùng nội dung.
pub fn keep_changed(records: Vec<ListRecord>) -> Vec<ListRecord> {
    let pdf: BTreeSet<(String, i64)> = records.iter().filter(|r| !is_excel(r)).map(|r| (r.group_id(), r.edaban)).collect();
    records.into_iter().filter(|r| !is_excel(r) || (changed_in_export(r) && !pdf.contains(&(r.group_id(), r.edaban)))).collect()
}

/// Ngày đầu của 日替 sớm nhất trong các dòng (để kiểm file thuộc 号, CONTRACT-v3 §3); không dòng nào có 日替 → None.
pub fn first_day<'a>(records: impl Iterator<Item = &'a ListRecord>) -> Option<NaiveDate> {
    records.flat_map(day_dates).min()
}

/// `days` / `day_spec` của các bản ghi Excel từ ngày 日替 đã đọc (CONTRACT-v4 §A.1; bản ghi PDF giữ nguyên). Ngày 1 =
/// ngày của 号 `issue` (`1107` → 11/07, năm theo 作成日時 của file); không có 号 → ngày 日替 sớm nhất của mọi dòng Excel
/// trong `records` (`first_day`). days = {ngày − ngày 1 + 1}, ngày trước ngày 1 bỏ; không có ngày 1 / không có 日替 →
/// trống (通し). Trả ngày 1 tìm được khi không có 号 (号 nội bộ của lượt), có 号 thì None.
pub fn set_days(records: &mut [ListRecord], issue: Option<&str>) -> Option<NaiveDate> {
    let first = if issue.is_none() { first_day(records.iter().filter(|r| is_excel(r))) } else { None };
    for r in records.iter_mut().filter(|r| is_excel(r)) {
        let day1 = match issue {
            Some(issue) => issue_day(issue, r.printed_at.map(|t| t.naive)),
            None => first,
        };
        r.days = match day1 {
            Some(day1) => day_dates(r).iter().map(|d| (*d - day1).num_days() + 1).filter(|d| *d >= 1).collect(),
            None => BTreeSet::new(),
        };
        r.day_spec = if r.days.is_empty() { String::new() } else { crate::list_alloc::section_of(&r.days) };
    }
    first
}

/// セール指定コード của file của bản ghi Excel (`[Excel] セール指定コード`, chữ đúng như ô); không ghi → rỗng.
pub fn sale_code(record: &ListRecord) -> &str {
    mark(&record.raw_text, K_SALE_CODE).unwrap_or("")
}

/// Các セール指定コード khác nhau của các bản ghi Excel (`[Excel] セール指定コード`, chữ đúng như ô), theo thứ tự gặp; file
/// không ghi mã thì bỏ qua.
pub fn sale_codes(records: &[ListRecord]) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();
    for code in records.iter().filter(|r| is_excel(r)).map(sale_code) {
        if !code.is_empty() && !codes.iter().any(|c| c == code) {
            codes.push(code.to_string());
        }
    }
    codes
}

// ---------------------------------------------------------------------------------------------------------------------
// Đọc file

/// Đọc List Excel `path` thành bản ghi (mỗi dòng chính một bản ghi, theo thứ tự dòng). Không cần 号: ngày 日替 ghi ở
/// `[Excel] 日替日付`, `days` / `day_spec` để trống cho tới `set_days`. Lỗi (không phải zip / thiếu phần / không có dòng
/// 行番号) → Err kèm tên file.
pub fn read_list_xlsx(path: &Path) -> Result<Vec<ListRecord>, String> {
    let name = file_name(&path.to_string_lossy());
    let fail = |e: String| format!("{name}: {e}");
    let book = Book::open(path).map_err(fail)?;
    records_of(&book, &name).map_err(fail)
}

/// Một mẩu XML: thẻ mở (tên không tiền tố namespace, chuỗi thuộc tính, tự đóng), thẻ đóng, chữ (đã giải thực thể).
#[derive(Debug, PartialEq)]
enum Tag<'a> {
    Open { name: &'a str, attrs: &'a str, empty: bool },
    Close(&'a str),
    Text(String),
}

/// Bộ đọc XML tối giản cho các phần của file xlsx: bỏ khai báo `<?…?>`, chú thích, `<!DOCTYPE …>`; `<![CDATA[…]]>` là chữ
/// nguyên văn; `>` trong giá trị thuộc tính (giữa dấu nháy) không kết thúc thẻ.
struct Xml<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Xml<'a> {
    fn new(text: &'a str) -> Self {
        Xml { text, at: 0 }
    }

    /// Bỏ qua tới sau `end` (không thấy → hết văn bản).
    fn skip_past(&mut self, end: &str) {
        self.at = match self.text[self.at..].find(end) {
            Some(i) => self.at + i + end.len(),
            None => self.text.len(),
        };
    }
}

/// Vị trí `>` kết thúc thẻ (ngoài dấu nháy).
fn tag_end(text: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (i, b) in text.bytes().enumerate() {
        match (quote, b) {
            (Some(q), _) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// Tên không tiền tố namespace (`x:c` → `c`).
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

impl<'a> Iterator for Xml<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Tag<'a>> {
        loop {
            let rest = &self.text[self.at..];
            if rest.is_empty() {
                return None;
            }
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.at += end;
                return Some(Tag::Text(unescape(&rest[..end])));
            }
            if let Some(body) = rest.strip_prefix("<![CDATA[") {
                let end = body.find("]]>").unwrap_or(body.len());
                let text = body[..end].to_string();
                self.at += "<![CDATA[".len() + end;
                self.skip_past("]]>");
                return Some(Tag::Text(text));
            }
            if rest.starts_with("<!--") {
                self.skip_past("-->");
                continue;
            }
            if rest.starts_with("<?") {
                self.skip_past("?>");
                continue;
            }
            if rest.starts_with("<!") {
                self.skip_past(">");
                continue;
            }
            let Some(end) = tag_end(rest) else {
                self.at = self.text.len();
                return None;
            };
            let inner = &rest[1..end];
            self.at += end + 1;
            if let Some(name) = inner.strip_prefix('/') {
                return Some(Tag::Close(local(name.trim())));
            }
            let (inner, empty) = match inner.strip_suffix('/') {
                Some(inner) => (inner, true),
                None => (inner, false),
            };
            let split = inner.find(char::is_whitespace).unwrap_or(inner.len());
            return Some(Tag::Open { name: local(&inner[..split]), attrs: &inner[split..], empty });
        }
    }
}

/// Giá trị thuộc tính `key` (so cả tên đầy đủ lẫn tên không tiền tố: `r:id` ↔ `id`), đã giải thực thể.
fn attr(attrs: &str, key: &str) -> Option<String> {
    let mut rest = attrs;
    loop {
        rest = rest.trim_start();
        let eq = rest.find('=')?;
        let name = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let close = after[1..].find(quote)?;
        let value = &after[1..1 + close];
        if name == key || local(name) == key {
            return Some(unescape(value));
        }
        rest = &after[close + 2..];
    }
}

/// Giải thực thể XML: `&amp;` `&lt;` `&gt;` `&quot;` `&apos;` `&#10;` `&#x41;`; thực thể lạ giữ nguyên.
fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|end| *end <= 12).and_then(|end| {
            let entity = &rest[1..end];
            let ch = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => match entity.strip_prefix('#') {
                    Some(num) => match num.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => num.parse::<u32>().ok(),
                    }
                    .and_then(char::from_u32),
                    None => None,
                },
            };
            ch.map(|c| (c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Mã thoát của Excel trong chuỗi: `_x000D_` → ký tự U+000D.
fn ooxml_unescape(text: &str) -> String {
    if !text.contains("_x") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let code = rest.get(2..6).filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()) && rest.get(6..7) == Some("_"));
        match code.and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
            Some(c) => {
                out.push(c);
                rest = &rest[7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Chuỗi dùng chung: chữ trong `<si>` = nối các `<t>` (trực tiếp hoặc trong `<r>`), BỎ chữ trong `<rPh>` (phiên âm).
fn shared_strings(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let (mut in_si, mut in_t, mut phonetic) = (false, false, 0usize);
    for tag in Xml::new(xml) {
        match tag {
            Tag::Open { name: "si", empty, .. } => {
                if empty {
                    out.push(String::new());
                } else {
                    in_si = true;
                    current.clear();
                }
            }
            Tag::Close("si") => {
                out.push(ooxml_unescape(&current));
                in_si = false;
            }
            Tag::Open { name: "rPh", empty: false, .. } => phonetic += 1,
            Tag::Close("rPh") => phonetic = phonetic.saturating_sub(1),
            Tag::Open { name: "t", empty: false, .. } => in_t = true,
            Tag::Close("t") => in_t = false,
            Tag::Text(text) if in_si && in_t && phonetic == 0 => current.push_str(&text),
            _ => {}
        }
    }
    out
}

/// Phần định dạng ô cần dùng: (numFmtId, fillId) của `cellXfs`, màu nền của `fills`, mã định dạng số tự đặt.
#[derive(Debug, Default)]
struct Styles {
    xfs: Vec<(u32, usize)>,
    fills: Vec<Option<String>>,
    formats: BTreeMap<u32, String>,
}

/// Danh tính màu của `<fgColor>` (CONTRACT-v3 §1: so theo indexed / rgb / theme+tint, không mã hoá cứng số).
fn color_key(attrs: &str) -> Option<String> {
    let parts: Vec<String> = ["indexed", "rgb", "theme", "tint", "auto"].iter().filter_map(|key| attr(attrs, key).map(|v| format!("{key}={}", v.to_uppercase()))).collect();
    (!parts.is_empty()).then(|| parts.join(";"))
}

fn read_styles(xml: &str) -> Styles {
    let mut styles = Styles::default();
    let mut section = "";
    let mut solid = false;
    for tag in Xml::new(xml) {
        match tag {
            Tag::Open { name: name @ ("fills" | "cellXfs" | "numFmts"), empty: false, .. } => section = name,
            Tag::Close("fills" | "cellXfs" | "numFmts") => section = "",
            Tag::Open { name: "fill", .. } if section == "fills" => styles.fills.push(None),
            Tag::Open { name: "patternFill", attrs, .. } if section == "fills" => {
                solid = attr(attrs, "patternType").is_some_and(|p| !p.is_empty() && p != "none");
            }
            Tag::Open { name: "fgColor", attrs, .. } if section == "fills" && solid => {
                if let Some(last) = styles.fills.last_mut() {
                    *last = color_key(attrs);
                }
            }
            Tag::Open { name: "xf", attrs, .. } if section == "cellXfs" => {
                let number = |key: &str| attr(attrs, key).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                styles.xfs.push((number("numFmtId"), number("fillId") as usize));
            }
            Tag::Open { name: "numFmt", attrs, .. } if section == "numFmts" => {
                if let (Some(id), Some(code)) = (attr(attrs, "numFmtId").and_then(|v| v.parse().ok()), attr(attrs, "formatCode")) {
                    styles.formats.insert(id, code);
                }
            }
            _ => {}
        }
    }
    styles
}

/// Định dạng số là ngày / giờ: mã dựng sẵn của Excel (14–22, 27–36, 45–47, 50–58) hoặc mã tự đặt có y / m / d / h / s
/// ngoài chữ trong nháy, `[…]` và ký tự thoát `\x`.
fn is_date_format(id: u32, code: Option<&str>) -> bool {
    if matches!(id, 14..=22 | 27..=36 | 45..=47 | 50..=58) {
        return true;
    }
    let Some(code) = code else { return false };
    let (mut plain, mut quoted, mut bracket) = (String::new(), false, false);
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '\\' => {
                chars.next();
            }
            '[' => bracket = true,
            ']' => bracket = false,
            _ if bracket => {}
            _ => plain.push(c.to_ascii_lowercase()),
        }
    }
    plain.contains(['y', 'm', 'd', 'h', 's'])
}

/// Giá trị một ô: chữ (chuỗi dùng chung / inline / kết quả công thức) hoặc số.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Text(String),
    Number(f64),
}

#[derive(Clone, Debug)]
struct Cell {
    value: Option<Value>,
    style: usize,
}

/// `B12` → (dòng 12, cột 2).
fn cell_ref(text: &str) -> Option<(u32, u32)> {
    let letters = text.chars().take_while(char::is_ascii_alphabetic).count();
    if letters == 0 {
        return None;
    }
    let col = text[..letters].chars().fold(0u32, |n, c| n * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1));
    Some((text[letters..].parse().ok()?, col))
}

/// Cột 2 → `B` (tên cột khi tiêu đề trống).
fn col_letters(mut col: u32) -> String {
    let mut out = Vec::new();
    while col > 0 {
        let rem = (col - 1) % 26;
        out.push((b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    out.iter().rev().collect()
}

type Rows = BTreeMap<u32, BTreeMap<u32, Cell>>;

/// Các ô của sheet theo (dòng, cột). Ô không có `r` thì nối tiếp ô / dòng trước.
fn read_sheet(xml: &str, strings: &[String]) -> Rows {
    let mut rows: Rows = BTreeMap::new();
    let (mut row, mut col) = (0u32, 0u32);
    let mut open: Option<(u32, u32, String, usize)> = None;
    let (mut value, mut inline) = (String::new(), String::new());
    let (mut in_v, mut in_t, mut phonetic) = (false, false, 0usize);
    for tag in Xml::new(xml) {
        match tag {
            Tag::Open { name: "row", attrs, .. } => {
                row = attr(attrs, "r").and_then(|r| r.parse().ok()).unwrap_or(row + 1);
                col = 0;
            }
            Tag::Open { name: "c", attrs, empty } => {
                (row, col) = attr(attrs, "r").and_then(|r| cell_ref(&r)).unwrap_or((row, col + 1));
                let kind = attr(attrs, "t").unwrap_or_default();
                let style = attr(attrs, "s").and_then(|s| s.parse().ok()).unwrap_or(0);
                if empty {
                    rows.entry(row).or_default().insert(col, Cell { value: None, style });
                } else {
                    open = Some((row, col, kind, style));
                    value.clear();
                    inline.clear();
                }
            }
            Tag::Open { name: "v", empty: false, .. } => in_v = true,
            Tag::Close("v") => in_v = false,
            Tag::Open { name: "rPh", empty: false, .. } => phonetic += 1,
            Tag::Close("rPh") => phonetic = phonetic.saturating_sub(1),
            Tag::Open { name: "t", empty: false, .. } => in_t = true,
            Tag::Close("t") => in_t = false,
            Tag::Text(text) if in_v => value.push_str(&text),
            Tag::Text(text) if in_t && phonetic == 0 && open.is_some() => inline.push_str(&text),
            Tag::Close("c") => {
                let Some((r, c, kind, style)) = open.take() else { continue };
                let parsed = match kind.as_str() {
                    "s" => value.trim().parse::<usize>().ok().and_then(|i| strings.get(i)).map(|s| Value::Text(s.clone())),
                    "inlineStr" => Some(Value::Text(ooxml_unescape(&inline))),
                    "str" | "e" | "d" => Some(Value::Text(ooxml_unescape(&value))),
                    "b" => Some(Value::Text(if value.trim() == "1" { "TRUE".into() } else { "FALSE".into() })),
                    _ if value.trim().is_empty() => None,
                    _ => Some(value.trim().parse::<f64>().map(Value::Number).unwrap_or_else(|_| Value::Text(value.clone()))),
                };
                rows.entry(r).or_default().insert(c, Cell { value: parsed, style });
            }
            _ => {}
        }
    }
    rows
}

/// Một file xlsx đã đọc: hệ ngày (1904 hay 1900), định dạng, các ô của sheet List.
struct Book {
    date1904: bool,
    styles: Styles,
    rows: Rows,
}

/// Một phần của file zip (không có → None).
fn part(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Result<Option<String>, String> {
    let mut entry = match zip.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(format!("{name}: {e}")),
    };
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(|e| format!("{name}: {e}"))?;
    Ok(Some(text.trim_start_matches('\u{feff}').to_string()))
}

/// Đường dẫn phần trong zip từ `Target` của quan hệ (tương đối với `xl/`, hoặc tuyệt đối `/xl/...`).
fn part_path(target: &str) -> String {
    match target.strip_prefix('/') {
        Some(absolute) => absolute.to_string(),
        None => format!("xl/{}", target.trim_start_matches("./")),
    }
}

impl Book {
    fn open(path: &Path) -> Result<Book, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("không phải file Excel .xlsx (zip): {e}"))?;
        let workbook = part(&mut zip, "xl/workbook.xml")?.ok_or("thiếu xl/workbook.xml (không phải file Excel .xlsx)")?;
        let rels = part(&mut zip, "xl/_rels/workbook.xml.rels")?.unwrap_or_default();
        let mut targets: BTreeMap<String, (String, String)> = BTreeMap::new();
        for tag in Xml::new(&rels) {
            if let Tag::Open { name: "Relationship", attrs, .. } = tag
                && let (Some(id), Some(target)) = (attr(attrs, "Id"), attr(attrs, "Target"))
            {
                targets.insert(id, (attr(attrs, "Type").unwrap_or_default(), target));
            }
        }
        let mut date1904 = false;
        let mut sheets: Vec<(String, String)> = Vec::new();
        for tag in Xml::new(&workbook) {
            match tag {
                // Chỉ khi thẻ có thuộc tính date1904: phần mở rộng `<x15:workbookPr chartTrackingRefBase="1"/>` ở cuối
                // workbook.xml (file mẫu 10/22) cùng tên thẻ không được xoá giá trị đã đọc.
                Tag::Open { name: "workbookPr", attrs, .. } if attr(attrs, "date1904").is_some() => {
                    date1904 = attr(attrs, "date1904").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                }
                Tag::Open { name: "sheet", attrs, .. } => sheets.push((attr(attrs, "name").unwrap_or_default(), attr(attrs, "id").unwrap_or_default())),
                _ => {}
            }
        }
        // Sheet 「CEMGCSVXLS」 nếu có, không thì sheet đầu.
        let sheet = sheets.iter().find(|(name, _)| name == "CEMGCSVXLS").or(sheets.first());
        let sheet_path = sheet.and_then(|(_, id)| targets.get(id)).map(|(_, target)| part_path(target)).unwrap_or_else(|| "xl/worksheets/sheet1.xml".into());
        let typed = |kind: &str, fallback: &str| {
            targets.values().find(|(t, _)| t.ends_with(kind)).map(|(_, target)| part_path(target)).unwrap_or_else(|| fallback.to_string())
        };
        let strings = part(&mut zip, &typed("/sharedStrings", "xl/sharedStrings.xml"))?.map(|xml| shared_strings(&xml)).unwrap_or_default();
        let styles = part(&mut zip, &typed("/styles", "xl/styles.xml"))?.map(|xml| read_styles(&xml)).unwrap_or_default();
        let sheet_xml = part(&mut zip, &sheet_path)?.ok_or_else(|| format!("thiếu {sheet_path}"))?;
        Ok(Book { date1904, styles, rows: read_sheet(&sheet_xml, &strings) })
    }

    fn cell(&self, row: u32, col: u32) -> Option<&Cell> {
        self.rows.get(&row)?.get(&col)
    }

    /// Danh tính màu nền của ô (không tô → None).
    fn color<'a>(&'a self, cell: &Cell) -> Option<&'a str> {
        let (_, fill) = self.styles.xfs.get(cell.style)?;
        self.styles.fills.get(*fill)?.as_deref()
    }

    /// (numFmtId, mã định dạng tự đặt) của ô.
    fn format(&self, cell: &Cell) -> (u32, Option<&str>) {
        let id = self.styles.xfs.get(cell.style).map_or(0, |(id, _)| *id);
        (id, self.styles.formats.get(&id).map(String::as_str))
    }

    /// Số ngày (serial) → giờ, theo hệ ngày của file (1904: từ 1904-01-01; 1900: từ 1899-12-30, như Excel).
    fn time_of(&self, serial: f64) -> Option<NaiveDateTime> {
        serial_time(serial, self.date1904)
    }

    /// Ô ngày giờ: ô số (serial) theo hệ ngày của file; ô chữ dạng `2026/10/22 13:04:27` / `2026-10-22 13:04` cũng nhận.
    /// Ô trống / chữ khác (cột 更新 ghi 「 」) → None.
    fn time(&self, cell: Option<&Cell>) -> Option<NaiveDateTime> {
        match cell?.value.as_ref()? {
            Value::Number(n) => self.time_of(*n),
            Value::Text(text) => {
                let text = nfkc(text.trim()).replace('-', "/");
                ["%Y/%m/%d %H:%M:%S", "%Y/%m/%d %H:%M"].iter().find_map(|f| NaiveDateTime::parse_from_str(&text, f).ok())
            }
        }
    }

    /// Chữ hiển thị của ô (trim): ô số định dạng ngày → `11/8` (có năm khi định dạng có năm, giờ khi khác 0).
    fn shown(&self, cell: Option<&Cell>) -> String {
        let Some(cell) = cell else { return String::new() };
        match &cell.value {
            None => String::new(),
            Some(Value::Text(text)) => text.trim().to_string(),
            Some(Value::Number(n)) => {
                let (id, code) = self.format(cell);
                match self.time_of(*n).filter(|_| is_date_format(id, code)) {
                    Some(time) => date_text(time, code.is_none_or(|c| c.to_lowercase().contains('y'))),
                    None => number_text(*n),
                }
            }
        }
    }
}

fn serial_time(serial: f64, date1904: bool) -> Option<NaiveDateTime> {
    if !serial.is_finite() || serial < 0.0 || serial > 2_958_466.0 {
        return None;
    }
    let base = match (date1904, serial < 60.0) {
        (true, _) => NaiveDate::from_ymd_opt(1904, 1, 1)?,
        (false, true) => NaiveDate::from_ymd_opt(1899, 12, 31)?,
        (false, false) => NaiveDate::from_ymd_opt(1899, 12, 30)?,
    };
    Some(base.and_hms_opt(0, 0, 0)? + Duration::seconds((serial * 86400.0).round() as i64))
}

fn date_text(time: NaiveDateTime, with_year: bool) -> String {
    let date = if with_year { format!("{}/{}/{}", time.year(), time.month(), time.day()) } else { format!("{}/{}", time.month(), time.day()) };
    if time.num_seconds_from_midnight() == 0 { date } else { format!("{date} {}", time.format("%H:%M:%S")) }
}

/// `20.0` → `20`, `7.5` → `7.5`.
fn number_text(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") }
}

/// Khoá so tên (cột, nhãn): NFKC, bỏ mọi khoảng trắng / xuống dòng.
fn key_of(text: &str) -> String {
    nfkc(text).chars().filter(|c| !c.is_whitespace()).collect()
}

/// Chữ cho tên / nhãn / đơn vị: NFKC, khoảng trắng (cả `　`, xuống dòng) liên tiếp → một dấu cách, trim.
fn clean(text: &str) -> String {
    nfkc(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Số tiền của ô (`1,990`, `990円`, số) → 1990; không phải số tiền → None.
fn amount_of(text: &str) -> Option<i64> {
    let digits: String = nfkc(text).chars().filter(|c| !c.is_whitespace() && *c != ',' && *c != '円').collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().or_else(|| digits.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.round() as i64))
}

/// Số của ô (`20`, `20.0`, `２０`).
fn number_of(text: &str) -> Option<f64> {
    let text: String = nfkc(text).chars().filter(|c| !c.is_whitespace()).collect();
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Ô chú thích màu (CONTRACT-v3 §1: 4 ô có chữ 対象外データ / 追加データ / 変更データ / 対象店舗, AK1–AK4 ở file mẫu).
#[derive(Debug, Default)]
struct Legend {
    excluded: Option<String>,
    added: Option<String>,
    changed: Option<String>,
    stores: Option<String>,
}

impl Legend {
    fn find(book: &Book, before: u32) -> Legend {
        let mut legend = Legend::default();
        for cell in book.rows.range(..before).flat_map(|(_, cells)| cells.values()) {
            let slot = match key_of(&book.shown(Some(cell))).as_str() {
                "対象外データ" => &mut legend.excluded,
                "追加データ" => &mut legend.added,
                "変更データ" => &mut legend.changed,
                "対象店舗" => &mut legend.stores,
                _ => continue,
            };
            if slot.is_none() {
                *slot = book.color(cell).map(str::to_string);
            }
        }
        legend
    }
}

/// Ô có màu `legend` (chú thích không có màu → không ô nào khớp).
fn painted(color: Option<&str>, legend: &Option<String>) -> bool {
    legend.as_deref().is_some_and(|l| color == Some(l))
}

/// Thông tin đầu file (CONTRACT-v3 §1): ô chữ nhãn → giá trị là ô có chữ đầu tiên bên phải cùng dòng; 前回作成日時 /
/// 作成日時 → ô số (ngày) đầu tiên bên phải. セール指定コード giữ đúng chữ của ô (`３６土`, toàn角), chỉ trim.
#[derive(Debug, Default)]
struct Info {
    sale_code: String,
    pattern: String,
    previous: Option<NaiveDateTime>,
    created: Option<NaiveDateTime>,
}

impl Info {
    fn find(book: &Book, before: u32) -> Info {
        let mut info = Info::default();
        for (_, cells) in book.rows.range(..before) {
            for (col, cell) in cells {
                let label = key_of(&book.shown(Some(cell)));
                let right = || cells.range(col + 1..).map(|(_, c)| c);
                match label.as_str() {
                    "前回作成日時" => info.previous = info.previous.or_else(|| right().find_map(|c| book.time(Some(c)))),
                    "作成日時" => info.created = info.created.or_else(|| right().find_map(|c| book.time(Some(c)))),
                    "セール指定コード" if info.sale_code.is_empty() => {
                        info.sale_code = right().map(|c| book.shown(Some(c))).find(|t| !t.is_empty()).unwrap_or_default();
                    }
                    _ if label.starts_with("実施店パターン") && info.pattern.is_empty() => {
                        info.pattern = right().map(|c| key_of(&book.shown(Some(c)))).find(|t| !t.is_empty()).unwrap_or_default();
                    }
                    _ => {}
                }
            }
        }
        info
    }
}

/// Các cột của sheet (dòng 行番号 và 2 dòng dưới): tên → cột, tên hiển thị, cột cửa hàng (`S09\n下板橋\n202`).
#[derive(Debug, Default)]
struct Columns {
    keys: BTreeMap<String, u32>,
    names: BTreeMap<u32, String>,
    /// (cột, mã cửa hàng, tên cửa hàng).
    stores: Vec<(u32, String, String)>,
}

impl Columns {
    /// Tên cột = chữ của cột ở dòng tiêu đề, trống thì dòng dưới, rồi dòng dưới nữa (ô gộp). Cột có tiêu đề nhiều dòng mà
    /// dòng cuối là mã số (`S09\n下板橋\n202`) là cột cửa hàng.
    fn read(book: &Book, header: u32) -> Columns {
        let mut columns = Columns::default();
        let cols: BTreeSet<u32> = (header..=header + 2).filter_map(|r| book.rows.get(&r)).flat_map(|cells| cells.keys().copied()).collect();
        for col in cols {
            let Some(raw) = (header..=header + 2).map(|r| book.shown(book.cell(r, col))).find(|t| !t.is_empty()) else { continue };
            let lines: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            let code = lines.last().map(|l| nfkc(l)).filter(|c| c.len() >= 3 && c.chars().all(|ch| ch.is_ascii_digit()));
            match code {
                Some(code) if lines.len() >= 2 => {
                    let name = if lines.len() > 2 { lines[1..lines.len() - 1].concat() } else { String::new() };
                    columns.stores.push((col, code, clean(&name)));
                }
                _ => {
                    let name = lines.concat();
                    columns.keys.entry(key_of(&name)).or_insert(col);
                    columns.names.insert(col, name);
                }
            }
        }
        columns
    }

    fn col(&self, name: &str) -> Option<u32> {
        self.keys.get(&key_of(name)).copied()
    }

    fn is_store(&self, col: u32) -> bool {
        self.stores.iter().any(|(c, _, _)| *c == col)
    }

    /// Tên cột cho chữ dòng (tiêu đề bỏ xuống dòng; không có tiêu đề → chữ cái cột).
    fn name(&self, col: u32) -> String {
        self.names.get(&col).cloned().unwrap_or_else(|| col_letters(col))
    }

    /// Tên cột trong 変更内容 (CONTRACT-v3 §2.1): 売込み情報撮影方法 → 撮影方法, mọi cột cửa hàng → 実施店.
    fn change_label(&self, col: u32) -> String {
        if self.is_store(col) {
            return STORES_LABEL.to_string();
        }
        let name = self.name(col);
        if key_of(&name) == key_of(COL_PHOTO) { PHOTO_LABEL.to_string() } else { name }
    }
}

/// Năm của tháng `month` gần ngày `near` nhất (cách quá 6 tháng → năm kề).
fn near_year(near: NaiveDate, month: u32) -> i32 {
    match (month as i32) - (near.month() as i32) {
        gap if gap < -6 => near.year() + 1,
        gap if gap > 6 => near.year() - 1,
        _ => near.year(),
    }
}

/// Ngày 1 của 号 (`1107` → 11/07); năm theo 作成日時 (号 có tháng nhỏ hơn tháng tạo quá 6 tháng → năm sau; `set_days`).
fn issue_day(issue: &str, created: Option<NaiveDateTime>) -> Option<NaiveDate> {
    let split = issue.len().checked_sub(2)?;
    let (month, day): (u32, u32) = (issue.get(..split)?.parse().ok()?, issue.get(split..)?.parse().ok()?);
    let near = created.map(|t| t.date()).unwrap_or_else(|| chrono::Local::now().date_naive());
    NaiveDate::from_ymd_opt(near_year(near, month), month, day)
}

static DAY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?P<m>\d{1,2})/)?(?P<d>\d{1,2})").unwrap());

/// Các ngày của ô 日替 (sau NFKC: `11/7(土)・8(日)`, `11/9(月)・10(火)`, `11/8(日)`): phần đầu `M/D`, các phần sau `・D`
/// cùng tháng hoặc `・M/D`; năm gần ngày `near` nhất.
fn day_dates_of(text: &str, near: NaiveDate) -> Vec<NaiveDate> {
    let mut month: Option<u32> = None;
    let mut out = Vec::new();
    for part in nfkc(text).split(['・', '、', ',']) {
        let Some(m) = DAY_RE.captures(part.trim()) else { continue };
        let Some(mo) = m.name("m").and_then(|v| v.as_str().parse::<u32>().ok()).or(month) else { continue };
        month = Some(mo);
        if let Some(date) = m["d"].parse::<u32>().ok().and_then(|d| NaiveDate::from_ymd_opt(near_year(near, mo), mo, d)) {
            out.push(date);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Các ô của một dòng dùng cho 金額 (CONTRACT-v3 §2.2).
#[derive(Clone, Debug, Default, PartialEq)]
struct PriceCells {
    /// `セール` = 「プロパー」.
    proper: bool,
    /// 販売単位 (`1パック`).
    unit: String,
    /// 販売売価（本体価格）.
    price: Option<i64>,
    /// 売価差替（本体価格） như Excel ghi (`990円`, `差替複数あり`).
    swap: String,
    /// 割引 + 割引単位区分 (`20` + `%引`) + 割引差替 + 割引区分 (`レジにて`).
    off: Option<f64>,
    off_unit: String,
    off_swap: String,
    off_kind: String,
    /// Các bậc 複数売価 của dòng phụ: (商品説明, 販売売価（本体価格）).
    tiers: Vec<(String, i64)>,
}

/// Phần 差替 trong ngoặc: `差替複数あり` → 「（差替複数あり）」; số → 「（差替 {số}）」; chữ khác → 「（差替 {chữ}）」.
fn swap_note(text: &str, shown: impl Fn(&str) -> Option<String>) -> String {
    let text = clean(text);
    if text.is_empty() {
        return String::new();
    }
    if key_of(&text) == "差替複数あり" {
        return "（差替複数あり）".to_string();
    }
    format!("（差替 {}）", shown(&text).unwrap_or(text))
}

/// 金額 của dòng Excel (CONTRACT-v3 §2.2; giá chưa thuế, dấu phẩy hàng nghìn, `円`):
/// 1. Có bậc 複数売価: mọi bậc cùng giá với 売価 → 「{販売単位} {売価}円」; còn lại các bậc 「{商品説明} {giá}円」 nối 「／」
///    (có 売価 mà không bậc nào cùng giá → 「{販売単位} {売価}円」 làm bậc đầu).
/// 2. Có 売価: 「{売価}円」 (セール = プロパー → 「プロパー {販売単位} {売価}円」) + 売価差替 「（差替 1,280円）」 /
///    「（差替複数あり）」.
/// 3. Không 売価: 割引 「20%引」 / 「2割引」 + 割引差替 「（差替 30%引）」; không 割引 mà 割引区分 = レジにて → 「レジにて」.
/// 4. Không gì → rỗng.
///
/// プロパー cũng ghi trước các bậc 複数売価 như List PDF (`list_alloc::price_text`).
fn price_of(p: &PriceCells) -> String {
    let yen = |value: i64| format!("{}円", thousands(value));
    let with_unit = |text: String| if p.unit.is_empty() { text } else { format!("{} {text}", p.unit) };
    let proper = |text: String| if p.proper { format!("プロパー {text}") } else { text };
    if !p.tiers.is_empty() {
        if let Some(price) = p.price.filter(|price| p.tiers.iter().all(|(_, ex)| ex == price)) {
            return proper(with_unit(yen(price)));
        }
        let mut parts: Vec<String> = Vec::new();
        if let Some(price) = p.price.filter(|price| !p.tiers.iter().any(|(_, ex)| ex == price)) {
            parts.push(with_unit(yen(price)));
        }
        parts.extend(p.tiers.iter().map(|(label, ex)| if label.is_empty() { yen(*ex) } else { format!("{label} {}", yen(*ex)) }));
        return proper(parts.join("／"));
    }
    if let Some(price) = p.price {
        let base = if p.proper { proper(with_unit(yen(price))) } else { yen(price) };
        return format!("{base}{}", swap_note(&p.swap, |text| amount_of(text).map(yen)));
    }
    if let Some(off) = p.off {
        let shown = |value: f64| format!("{}{}", format_g(value), p.off_unit);
        return format!("{}{}", shown(off), swap_note(&p.off_swap, |text| number_of(text).map(shown)));
    }
    if key_of(&p.off_kind) == "レジにて" {
        return "レジにて".to_string();
    }
    String::new()
}

/// Một dòng của sheet, đọc ô theo tên cột.
#[derive(Clone, Copy)]
struct Line<'a> {
    book: &'a Book,
    columns: &'a Columns,
    cells: &'a BTreeMap<u32, Cell>,
}

impl Line<'_> {
    fn cell(&self, name: &str) -> Option<&Cell> {
        self.cells.get(&self.columns.col(name)?)
    }

    fn text(&self, name: &str) -> String {
        self.book.shown(self.cell(name))
    }

    fn amount(&self, name: &str) -> Option<i64> {
        match self.cell(name)?.value.as_ref()? {
            Value::Number(n) => Some(n.round() as i64),
            Value::Text(text) => amount_of(text),
        }
    }

    fn number(&self, name: &str) -> Option<f64> {
        match self.cell(name)?.value.as_ref()? {
            Value::Number(n) => Some(*n),
            Value::Text(text) => number_of(text),
        }
    }
}

/// `0145` (số `145` → `0145`).
fn list_no_of(line: &Line) -> String {
    match line.cell(COL_LIST).and_then(|c| c.value.as_ref()) {
        Some(Value::Number(n)) => format!("{:04}", *n as i64),
        _ => key_of(&line.text(COL_LIST)),
    }
}

fn edaban_of(line: &Line) -> Option<i64> {
    match line.cell(COL_EDABAN)?.value.as_ref()? {
        Value::Number(n) => Some(*n as i64),
        Value::Text(text) => key_of(text).parse().ok(),
    }
}

/// Phần bảng của sheet: dòng tiêu đề (dòng có ô 「行番号」), các cột, cột 行番号.
struct Table {
    header: u32,
    columns: Columns,
    first_col: u32,
}

/// Tìm dòng tiêu đề và các cột (CONTRACT-v3 §1); thiếu dòng 行番号 / cột 商提リストNo. / 枝番 → Err.
fn table_of(book: &Book) -> Result<Table, String> {
    let header = book
        .rows
        .iter()
        .find(|(_, cells)| cells.values().any(|c| key_of(&book.shown(Some(c))) == COL_ROW))
        .map(|(row, _)| *row)
        .ok_or("không thấy dòng tiêu đề 「行番号」 (không phải List Excel CEMGCSVXLS)")?;
    let columns = Columns::read(book, header);
    for required in [COL_LIST, COL_EDABAN] {
        if columns.col(required).is_none() {
            return Err(format!("không thấy cột 「{required}」"));
        }
    }
    let first_col = columns.col(COL_ROW).unwrap_or(1);
    Ok(Table { header, columns, first_col })
}

/// Một dòng chính (dòng của sheet, 商提リストNo., 枝番) và các dòng phụ ngay sau nó (nhãn `BM1` / `複1`…, dòng).
struct Entry<'a> {
    row: u32,
    list_no: String,
    edaban: i64,
    main: Line<'a>,
    subs: Vec<(String, Line<'a>)>,
}

/// Mọi dòng chính của bảng theo thứ tự dòng, mỗi dòng kèm các dòng phụ của nó (CONTRACT-v3 §1).
fn entries<'a>(book: &'a Book, table: &'a Table) -> Vec<Entry<'a>> {
    let first_col = table.first_col;
    let rows: Vec<(u32, Line)> = book.rows.range(table.header + 3..).map(|(row, cells)| (*row, Line { book, columns: &table.columns, cells })).collect();
    // Nhãn dòng phụ ở cột 行番号 (`BM1`, `複1`); ô trống hoặc chỉ là số dòng → dòng chính.
    let label_of = |line: &Line| Some(key_of(&book.shown(line.cells.get(&first_col)))).filter(|l| !l.chars().all(|c| c.is_ascii_digit())).unwrap_or_default();
    let mut out = Vec::new();
    let mut index = 0;
    while index < rows.len() {
        let (row, main) = rows[index];
        index += 1;
        // Dòng chính: ô 行番号 trống, có 商提リストNo. và 枝番. Dòng phụ lạc (không ngay sau dòng chính của nó) bỏ.
        let list_no = list_no_of(&main);
        let (true, false, Some(edaban)) = (label_of(&main).is_empty(), list_no.is_empty(), edaban_of(&main)) else { continue };
        let mut subs: Vec<(String, Line)> = Vec::new();
        while let Some((_, sub)) = rows.get(index) {
            let label = label_of(sub);
            let own = list_no_of(sub);
            if label.is_empty() || !(own.is_empty() || own == list_no) {
                break;
            }
            subs.push((label, *sub));
            index += 1;
        }
        out.push(Entry { row, list_no, edaban, main, subs });
    }
    out
}

/// Bản ghi của mọi dòng chính (CONTRACT-v3 §2).
fn records_of(book: &Book, name: &str) -> Result<Vec<ListRecord>, String> {
    let table = table_of(book)?;
    let legend = Legend::find(book, table.header);
    let info = Info::find(book, table.header);
    Ok(entries(book, &table).iter().map(|entry| record_of(name, entry, &legend, &info, table.first_col)).collect())
}

fn record_of(name: &str, entry: &Entry, legend: &Legend, info: &Info, first_col: u32) -> ListRecord {
    let (row, main, subs) = (entry.row, &entry.main, &entry.subs);
    let (book, columns) = (main.book, main.columns);
    let mut r = ListRecord::new(entry.list_no.clone(), entry.edaban, clean(&main.text(COL_NAME)));
    r.source_file = name.to_string();
    r.store_pattern_no = info.pattern.clone();
    r.dept_code = key_of(&main.text(COL_DPT));
    if let Some((cls, dept)) = crate::list_alloc::dpt_class(&r.dept_code) {
        (r.dept_sub, r.dept_name) = (cls.to_string(), dept.to_string());
    }
    r.dept_theme = clean(&main.text(COL_THEME));
    r.maker_or_origin = clean(&main.text(COL_MAKER));
    // 日替 → ngày, năm theo 作成日時 (không có thì hôm nay); `days` / `day_spec` tính sau khi biết ngày 1 (`set_days`).
    let near = info.created.map(|t| t.date()).unwrap_or_else(|| chrono::Local::now().date_naive());
    let dates = day_dates_of(&main.text(COL_DAYS), near);
    // Cửa hàng: ○ = bán, × = không bán (xám) — theo chữ trong ô, không theo màu (dòng 追加 tô xanh cả ô cửa hàng).
    let mut excluded_names: Vec<String> = Vec::new();
    for (col, code, store) in &columns.stores {
        let sign = key_of(&book.shown(main.cells.get(col)));
        let sold = matches!(sign.as_str(), "○" | "〇" | "◯");
        let gray = matches!(sign.as_str(), "×" | "✕" | "x" | "X");
        if (sold || gray) && !r.stores_all.contains(code) {
            r.stores_all.push(code.clone());
            if gray {
                r.stores_excluded.insert(code.clone());
                excluded_names.push(format!("{code}{store}"));
            }
        }
    }
    // Trạng thái dòng theo màu ô 商提リストNo.; ô đổi = ô tô màu 変更データ của dòng chính và các dòng phụ.
    let state_cell = main.cell(COL_LIST).and_then(|c| book.color(c));
    let stores_unclear = legend.changed.is_some() && legend.changed == legend.stores;
    let mut changed_cols: BTreeSet<u32> = BTreeSet::new();
    for cells in std::iter::once(main.cells).chain(subs.iter().map(|(_, sub)| sub.cells)) {
        for (col, cell) in cells {
            if painted(book.color(cell), &legend.changed) && !(stores_unclear && columns.is_store(*col)) {
                changed_cols.insert(*col);
            }
        }
    }
    let mut changed: Vec<String> = Vec::new();
    for col in changed_cols {
        let label = columns.change_label(col);
        if !changed.contains(&label) {
            changed.push(label);
        }
    }
    let state = if painted(state_cell, &legend.excluded) {
        STATE_EXCLUDED
    } else if painted(state_cell, &legend.added) {
        STATE_ADDED
    } else if !changed.is_empty() {
        STATE_CHANGED
    } else {
        STATE_NONE
    };
    r.cancelled = state == STATE_EXCLUDED;
    // 金額 và các trường giá (cho Claude review).
    let mut cells = PriceCells {
        proper: key_of(&main.text(COL_SALE)) == "プロパー",
        unit: clean(&main.text(COL_UNIT)),
        price: main.amount(COL_PRICE),
        swap: main.text(COL_SWAP),
        off: main.number(COL_OFF),
        off_unit: clean(&main.text(COL_OFF_UNIT)).replace(' ', ""),
        off_swap: main.text(COL_OFF_SWAP),
        off_kind: main.text(COL_OFF_KIND),
        tiers: Vec::new(),
    };
    for (_, sub) in subs {
        if let Some(ex) = sub.amount(COL_PRICE) {
            let label = clean(&sub.text(COL_NOTE));
            r.multi_prices.push((0, ex, sub.amount(COL_PRICE_IN).unwrap_or(0)));
            r.multi_price_units.push(label.clone());
            cells.tiers.push((label, ex));
        }
    }
    let price = price_of(&cells);
    (r.price_ex, r.price_in, r.unit) = (cells.price, main.amount(COL_PRICE_IN), cells.unit.clone());
    if cells.off_unit.contains('%') {
        r.discount_pct = cells.off;
    }
    let created = info.created.map(PyDateTime::naive);
    (r.printed_at, r.updated_at) = (created, created);
    (r.page_no, r.page_total, r.page_index) = (row as i64, 0, row as i64);
    // Chữ dòng: đánh dấu cho list_alloc, rồi chữ của mọi ô.
    let time = |t: NaiveDateTime| t.format(TIME_FORMAT).to_string();
    let mut lines = vec![mark_line(K_FILE, &format!("{name} 行{row}"))];
    lines.extend(info.created.map(|t| mark_line(K_CREATED, &time(t))));
    lines.extend(info.previous.map(|t| mark_line(K_PREVIOUS, &time(t))));
    if !info.sale_code.is_empty() {
        lines.push(mark_line(K_SALE_CODE, &info.sale_code));
    }
    lines.push(mark_line(K_STATE, state));
    lines.push(mark_line(K_CHANGED, &changed.join("、")));
    lines.extend(book.time(main.cell(COL_UPDATED)).map(|t| mark_line(K_UPDATED, &time(t))));
    lines.push(mark_line(K_PRICE, &price));
    if !dates.is_empty() {
        lines.push(mark_line(K_DATES, &dates.iter().map(|d| d.format("%Y-%m-%d").to_string()).collect::<Vec<_>>().join("・")));
    }
    let one_line = |text: String| text.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    for (col, cell) in main.cells {
        let value = one_line(book.shown(Some(cell)));
        if *col != first_col && !columns.is_store(*col) && !value.is_empty() {
            lines.push(format!("{}: {value}", columns.name(*col)));
        }
    }
    let skip: BTreeSet<Option<u32>> = [Some(first_col), columns.col(COL_LIST), columns.col(COL_EDABAN)].into_iter().collect();
    for (label, sub) in subs {
        let parts: Vec<String> = sub
            .cells
            .iter()
            .filter(|(col, _)| !skip.contains(&Some(**col)) && !columns.is_store(**col))
            .filter_map(|(col, cell)| Some(one_line(book.shown(Some(cell)))).filter(|v| !v.is_empty()).map(|v| format!("{} {v}", columns.name(*col))))
            .collect();
        lines.push(format!("{label}: {}", parts.join("／")));
    }
    if !r.stores_all.is_empty() {
        lines.push(format!("{STORES_LABEL}: ○ {}店舗／× {}店舗", r.stores_all.len() - r.stores_excluded.len(), r.stores_excluded.len()));
    }
    if !excluded_names.is_empty() {
        lines.push(format!("{STORES_LABEL}（×）: {}", excluded_names.join("・")));
    }
    r.raw_text = lines.join("\n");
    r.reader_rules(crate::models::raw_list_reading())
}

// ---------------------------------------------------------------------------------------------------------------------
// So trực tiếp hai file (CONTRACT-v5 §2, §4)

/// Nhóm cột giá (CONTRACT-v5 §4): chuỗi 金額 (`price`) khác → một mục 「金額 {cũ}→{mới}」 thay cho các cột này và các dòng
/// phụ; chuỗi 金額 giống mà cột giá khác → ghi từng cột như mục thường.
const PRICE_COLUMNS: [&str; 20] = [
    "本体価格不要区分",
    "前値区分",
    "前値",
    "前値（本体価格）",
    "割引区分",
    "割引",
    "割引単位区分",
    "割引差替",
    "各区分",
    "販売単位",
    "販売売価",
    "販売売価（本体価格）",
    "販売売価区分",
    "売価差替",
    "売価差替（本体価格）",
    "ポイント",
    "ポイント差替",
    "ユニット単位",
    "ユニット単価",
    "ユニット単価（本体価格）",
];
/// Cột đếm cửa hàng: đi cùng mục 実施店 khi cửa hàng đổi; cửa hàng không đổi mà số đổi → mục thường.
const STORE_COUNT_COLUMNS: [&str; 1] = ["実施店舗数"];
/// Cột không so: số dòng, khoá (mã), phiên bản (枝番), giờ cập nhật dòng và 実施G数 (người dùng 2026-11-05: số G đổi không
/// ảnh hưởng báo cáo, bỏ hẳn cột này khi so).
const NOT_COMPARED: [&str; 5] = [COL_ROW, COL_LIST, COL_EDABAN, COL_UPDATED, COL_G_COUNT];
/// Tên mục khi số dòng phụ (bậc 複数売価) khác nhau mà chuỗi 金額 giống.
const TIERS_LABEL: &str = "複数売価";
/// Giá trị dài hơn chừng này ký tự thì cắt trong 変更内容.
const VALUE_MAX: usize = 80;

/// Một ô có chữ của một dòng: cột (thứ tự), khoá tên cột (`key_of`, cột trùng tên thêm `#2`…), tên cột trong 変更内容
/// (tiêu đề bỏ xuống dòng / khoảng trắng; 売込み情報撮影方法 → 撮影方法), chữ hiển thị (`Book::shown`) và giá trị so (khoảng
/// trắng gộp, ô ngày giờ chuẩn hoá một dạng, `Book::value`).
#[derive(Clone, Debug, PartialEq)]
pub struct CellText {
    pub col: u32,
    pub key: String,
    pub label: String,
    pub shown: String,
    pub value: String,
}

/// Giá trị ô của một mã trong một file (dòng chính + các dòng phụ theo thứ tự, nhãn `BM1` / `複1`…): mọi cột có chữ trừ
/// 行番号 / 商提リストNo. / 枝番 / 更新 và cột cửa hàng (cửa hàng so theo ○ của bản ghi: `stores_all` − `stores_excluded`).
/// `stores_at` = chỗ của mục 実施店 trong thứ tự cột (cột 実施店舗数, không có thì cột cửa hàng đầu).
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    pub main: Vec<CellText>,
    pub subs: Vec<(String, Vec<CellText>)>,
    pub stores_at: u32,
}

/// Mã không tìm thấy ô (không xảy ra với bản ghi của chính file): so như dòng trống.
pub static NO_CELLS: Cells = Cells { main: Vec::new(), subs: Vec::new(), stores_at: u32::MAX };

/// Ô của một file: dòng chính (số dòng của sheet = `page_index` của bản ghi) → ô; cửa hàng theo tiêu đề cột (mã → tên,
/// cho 「実施店：追加 202下板橋」 của bảng chung).
#[derive(Clone, Debug, Default)]
pub struct SheetCells {
    pub rows: BTreeMap<u32, Cells>,
    pub stores: BTreeMap<String, String>,
}

impl Book {
    /// Giá trị so của ô (CONTRACT-v5 §2): chữ hiển thị đã trim, khoảng trắng / xuống dòng liên tiếp gộp một dấu cách (`squash`,
    /// như giá trị ghi trong 変更内容 — chỉ khác chỗ xuống dòng / khoảng trắng thì không phải khác trường, không ra 「X→X」);
    /// riêng ô số định dạng ngày giờ → `YYYY-MM-DD HH:MM:SS` (cùng ngày mà định dạng khác — có / không năm — vẫn bằng nhau).
    fn value(&self, cell: Option<&Cell>) -> String {
        if let Some(cell) = cell
            && let Some(Value::Number(n)) = &cell.value
        {
            let (id, code) = self.format(cell);
            if let Some(time) = self.time_of(*n).filter(|_| is_date_format(id, code)) {
                return time.format(TIME_FORMAT).to_string();
            }
        }
        squash(&self.shown(cell))
    }
}

/// Khoảng trắng (cả `　`, xuống dòng) liên tiếp → một dấu cách, trim; KHÔNG NFKC (giá trị so / giá trị ghi trong 変更内容).
fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Đọc lại giá trị ô của mọi mã trong file List Excel `path` (CONTRACT-v5 §2; cùng cách tìm dòng tiêu đề / cột / dòng phụ
/// như `read_list_xlsx`). Lỗi → Err kèm tên file.
pub fn read_cells(path: &Path) -> Result<SheetCells, String> {
    let name = file_name(&path.to_string_lossy());
    let fail = |e: String| format!("{name}: {e}");
    let book = Book::open(path).map_err(fail)?;
    let table = table_of(&book).map_err(fail)?;
    let columns = &table.columns;
    // Khoá so của từng cột có tiêu đề (không phải cửa hàng); cột trùng tên → `#2`, `#3`… theo thứ tự cột.
    let skip: BTreeSet<String> = NOT_COMPARED.iter().map(|c| key_of(c)).collect();
    let mut keys: BTreeMap<u32, String> = BTreeMap::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (col, name) in &columns.names {
        let key = key_of(name);
        let count = seen.entry(key.clone()).or_default();
        *count += 1;
        if *count == 1 && skip.contains(&key) {
            continue;
        }
        keys.insert(*col, if *count == 1 { key } else { format!("{key}#{count}") });
    }
    let texts = |line: &Line| -> Vec<CellText> {
        line.cells
            .iter()
            .filter(|(col, _)| **col != table.first_col)
            .filter_map(|(col, cell)| {
                let key = keys.get(col)?;
                let value = book.value(Some(cell));
                (!value.is_empty()).then(|| CellText { col: *col, key: key.clone(), label: item_label(columns, *col), shown: book.shown(Some(cell)), value })
            })
            .collect()
    };
    let stores_at = columns.col(STORE_COUNT_COLUMNS[0]).or(columns.stores.first().map(|(col, _, _)| *col)).unwrap_or(u32::MAX);
    let rows = entries(&book, &table).iter().map(|e| (e.row, Cells { main: texts(&e.main), subs: e.subs.iter().map(|(label, sub)| (label.clone(), texts(sub))).collect(), stores_at })).collect();
    Ok(SheetCells { rows, stores: columns.stores.iter().map(|(_, code, store)| (code.clone(), store.clone())).collect() })
}

/// Cột B–AL của List Excel (商提リストNo. … 添付資料商品機能) hiện thêm trên màn hình 掲載商品リスト (người dùng 2026-11-11).
pub const FIELD_COLUMNS: std::ops::RangeInclusive<u32> = 2..=38;

/// Cột B–AL của một file (`row_fields`): tên cột theo tiêu đề của file và ô của mỗi dòng chính, thẳng hàng với `labels`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldTable {
    /// Tiêu đề bỏ xuống dòng / khoảng trắng (không có tiêu đề → chữ cái cột), đủ mọi cột B–AL trừ cột cửa hàng.
    pub labels: Vec<String>,
    /// Dòng chính (số dòng của sheet = `page_index` của bản ghi) → chữ của từng cột (rỗng nếu ô trống).
    pub rows: BTreeMap<u32, Vec<String>>,
}

/// Ô cột B–AL (`FIELD_COLUMNS`) của mọi dòng chính, hiện thành cột trên màn hình (người dùng 2026-11-11: hiện đủ 37 cột,
/// kể cả cột trống / trùng). Chữ hiển thị gộp khoảng trắng; dòng phụ (複1 / BM1…) có chữ ở cột đó → thêm một dòng
/// 「{nhãn} {chữ}」 trong cùng ô (trừ 商提リストNo. / 枝番, lặp lại của dòng chính).
pub fn row_fields(path: &Path) -> Result<FieldTable, String> {
    let name = file_name(&path.to_string_lossy());
    let fail = |e: String| format!("{name}: {e}");
    let book = Book::open(path).map_err(fail)?;
    let table = table_of(&book).map_err(fail)?;
    let columns = &table.columns;
    let cols: Vec<u32> = FIELD_COLUMNS.filter(|col| !columns.is_store(*col)).collect();
    let labels = cols.iter().map(|col| columns.name(*col).chars().filter(|c| !c.is_whitespace()).collect()).collect();
    let repeated = [columns.col(COL_LIST), columns.col(COL_EDABAN)];
    let text = |line: &Line, col: u32| squash(&book.shown(line.cells.get(&col)));
    let rows = entries(&book, &table)
        .iter()
        .map(|e| {
            let cells = cols
                .iter()
                .map(|col| {
                    let mut lines: Vec<String> = Some(text(&e.main, *col)).filter(|t| !t.is_empty()).into_iter().collect();
                    if !repeated.contains(&Some(*col)) {
                        lines.extend(e.subs.iter().map(|(label, sub)| (label, text(sub, *col))).filter(|(_, t)| !t.is_empty()).map(|(label, t)| format!("{label} {t}")));
                    }
                    lines.join("\n")
                })
                .collect();
            (e.row, cells)
        })
        .collect();
    Ok(FieldTable { labels, rows })
}

/// Tên cột trong 変更内容 (CONTRACT-v5 §4): tiêu đề bỏ xuống dòng / khoảng trắng; 売込み情報撮影方法 → 撮影方法 như v3.
fn item_label(columns: &Columns, col: u32) -> String {
    let name: String = columns.name(col).chars().filter(|c| !c.is_whitespace()).collect();
    if key_of(&name) == key_of(COL_PHOTO) { PHOTO_LABEL.to_string() } else { name }
}

/// Một giá trị trong 変更内容: gộp khoảng trắng, rỗng → 「（空欄）」, dài quá `VALUE_MAX` ký tự → phần đầu + 「…」.
fn shown_value(text: &str) -> String {
    let text = squash(text);
    if text.is_empty() {
        return "（空欄）".to_string();
    }
    if text.chars().count() > VALUE_MAX { format!("{}…", text.chars().take(VALUE_MAX).collect::<String>()) } else { text }
}

/// Các ô khác giá trị giữa hai dòng (ghép theo khoá cột; ô thiếu ≡ trống): (cột, khoá, tên cột, chữ cũ, chữ mới), theo thứ
/// tự cột của dòng mới rồi các cột chỉ có ở dòng cũ.
fn differing<'a>(old: &'a [CellText], new: &'a [CellText]) -> Vec<(u32, &'a str, &'a str, &'a str, &'a str)> {
    let find = |cells: &'a [CellText], key: &str| cells.iter().find(|c| c.key == key);
    let mut out = Vec::new();
    for cell in new.iter().chain(old.iter().filter(|c| find(new, &c.key).is_none())) {
        let (a, b) = (find(old, &cell.key), find(new, &cell.key));
        if a.map(|c| &c.value) != b.map(|c| &c.value) {
            out.push((cell.col, cell.key.as_str(), cell.label.as_str(), a.map_or("", |c| c.shown.as_str()), b.map_or("", |c| c.shown.as_str())));
        }
    }
    out
}

/// Một mục của 変更内容 khi so hai số của một mã (CONTRACT-v5 §4): chữ sẵn 「{tên cột} {cũ}→{mới}」 / 「金額 {cũ}→{mới}」, hoặc
/// chỗ của mục 「実施店」 (cửa hàng ○ đổi) — `list_alloc` ghi theo cửa hàng của bảng chung / của từng bản.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Text(String),
    Stores,
}

/// So hai số của một mã ở hai file (CONTRACT-v5 §2, §4): giá trị ô (`Cells`, KHÔNG xét màu) của mọi cột trừ 行番号 /
/// 商提リストNo. / 枝番 / 更新, các dòng phụ theo thứ tự (số dòng phụ khác = khác), cửa hàng theo ○ (cột thiếu / ô trống ≡ ×).
/// Không khác gì → rỗng (枝番 không xét ở đây). Các mục theo thứ tự cột (dòng chính rồi dòng phụ):
/// - nhóm cột giá + dòng phụ khác: chuỗi 金額 (`price`) khác → một mục 「金額 {cũ}→{mới}」; giống → từng cột 「販売売価 192→193」,
///   dòng phụ 「BM1 販売売価 192→193」, số dòng phụ 「複数売価 2段→3段」;
/// - cửa hàng ○ đổi → `Item::Stores` (gộp cả 実施店舗数); không đổi mà 実施店舗数 đổi → mục thường; 実施G数 không so (lưới
///   trống hết ở số mới — mọi ô ≡ × — vẫn ra 「実施店：削除 …」; `list_alloc` không coi là 「全店舗×」 mà báo `unread_grid`);
/// - cột khác → 「{tên cột} {cũ}→{mới}」 (giá trị gộp khoảng trắng, rỗng 「（空欄）」, dài quá 80 ký tự thì cắt).
pub fn compare_items(old: &ListRecord, old_cells: &Cells, new: &ListRecord, new_cells: &Cells) -> Vec<Item> {
    // Chỗ trong thứ tự cột: (0 = dòng chính / i + 1 = dòng phụ thứ i, cột).
    type At = (usize, u32);
    let price_keys: BTreeSet<String> = PRICE_COLUMNS.iter().map(|c| key_of(c)).collect();
    let count_keys: BTreeSet<String> = STORE_COUNT_COLUMNS.iter().map(|c| key_of(c)).collect();
    let (mut items, mut prices, mut counts): (Vec<(At, Item)>, Vec<(At, String)>, Vec<(At, String)>) = (Vec::new(), Vec::new(), Vec::new());
    for (col, key, label, from, to) in differing(&old_cells.main, &new_cells.main) {
        let text = format!("{label} {}→{}", shown_value(from), shown_value(to));
        if price_keys.contains(key) {
            prices.push(((0, col), text));
        } else if count_keys.contains(key) {
            counts.push(((0, col), text));
        } else {
            items.push(((0, col), Item::Text(text)));
        }
    }
    if old_cells.subs.len() != new_cells.subs.len() {
        prices.push(((1, 0), format!("{TIERS_LABEL} {}段→{}段", old_cells.subs.len(), new_cells.subs.len())));
    } else {
        for (index, ((_, a), (label, b))) in old_cells.subs.iter().zip(&new_cells.subs).enumerate() {
            for (col, _, name, from, to) in differing(a, b) {
                prices.push(((index + 1, col), format!("{label} {name} {}→{}", shown_value(from), shown_value(to))));
            }
        }
    }
    if let Some(at) = prices.iter().map(|(at, _)| *at).min() {
        let (from, to) = (price(old), price(new));
        if from != to {
            items.push((at, Item::Text(format!("金額 {}→{}", shown_value(&from), shown_value(&to)))));
        } else {
            items.extend(prices.into_iter().map(|(at, text)| (at, Item::Text(text))));
        }
    }
    let sold = |r: &ListRecord| r.stores_all.iter().filter(|s| !r.stores_excluded.contains(*s)).cloned().collect::<BTreeSet<String>>();
    if sold(old) != sold(new) {
        let at = counts.iter().map(|(at, _)| *at).chain([(0, new_cells.stores_at)]).min().unwrap_or((0, u32::MAX));
        items.push((at, Item::Stores));
    } else {
        items.extend(counts.into_iter().map(|(at, text)| (at, Item::Text(text))));
    }
    items.sort_by_key(|(at, _)| *at);
    items.into_iter().map(|(_, item)| item).collect()
}

// ---------------------------------------------------------------------------------------------------------------------
// File List Excel nhỏ dựng trong test (zip tự ghi), dùng chung cho test của module này và của `list_alloc`.

#[cfg(test)]
pub(crate) mod sample {
    use std::io::Write;
    use std::path::Path;

    use chrono::{NaiveDate, NaiveDateTime};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    /// Style của ô trong file thử (thứ tự `cellXfs` của `STYLES`).
    pub const PLAIN: u32 = 0;
    pub const EXCLUDED: u32 = 1;
    pub const ADDED: u32 = 2;
    pub const CHANGED: u32 = 3;
    pub const STORE: u32 = 4;
    pub const WHITE: u32 = 5;
    pub const DATE_TIME: u32 = 6;
    pub const MONTH_DAY: u32 = 7;
    pub const RED: u32 = 8;
    pub const THEME_40: u32 = 9;
    pub const THEME_60: u32 = 10;

    /// Fills: 0 none, 1 gray125, 2 indexed 45, 3 indexed 11, 4 indexed 52, 5 indexed 44, 6 indexed 9, 7 rgb đỏ, 8–9 theme 5
    /// tint khác nhau. `cellStyleXfs` có xf tô màu để chắc bộ đọc chỉ lấy `cellXfs`.
    const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="m/d\(aaa\)"/></numFmts>
<fills count="10"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>
<fill><patternFill patternType="solid"><fgColor indexed="45"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor indexed="11"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor indexed="52"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor indexed="44"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor indexed="9"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor rgb="FFFF0000"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor theme="5" tint="0.39997558519241921"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor theme="5" tint="0.59999389629810485"/><bgColor indexed="64"/></patternFill></fill></fills>
<cellStyleXfs count="2"><xf numFmtId="0" fillId="4"/><xf numFmtId="0" fillId="2"/></cellStyleXfs>
<cellXfs count="11"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fillId="2" applyFill="1"><alignment horizontal="left"/></xf>
<xf numFmtId="0" fillId="3" applyFill="1"/><xf numFmtId="49" fillId="4" applyFill="1"/><xf numFmtId="0" fillId="5"/><xf numFmtId="0" fillId="6"/>
<xf numFmtId="22" fillId="0"/><xf numFmtId="164" fillId="0"/><xf numFmtId="0" fillId="7"/><xf numFmtId="0" fillId="8"/><xf numFmtId="0" fillId="9"/></cellXfs>
</styleSheet>"#;

    /// Giá trị một ô: chữ dùng chung, chữ dùng chung có phiên âm `<rPh>`, chữ nhiều đoạn `<r>`, chữ inline, kết quả công thức
    /// (`t="str"`), số, ngày giờ (ghi thành số ngày theo hệ ngày của file).
    #[derive(Clone, Debug)]
    pub enum V {
        S(String),
        Ruby(String, String),
        Rich(Vec<String>),
        Inline(String),
        Formula(String),
        N(f64),
        T(NaiveDateTime),
    }

    pub fn s(text: &str) -> V {
        V::S(text.to_string())
    }

    pub fn t(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    /// Sheet thử: các ô (tham chiếu `B12`, giá trị, style).
    #[derive(Clone, Debug, Default)]
    pub struct Sheet {
        pub date1904: bool,
        pub cells: Vec<(String, V, u32)>,
    }

    impl Sheet {
        pub fn put(&mut self, at: &str, value: V, style: u32) -> &mut Self {
            self.cells.retain(|(r, _, _)| r != at);
            self.cells.push((at.to_string(), value, style));
            self
        }

        /// Ô chữ dùng chung.
        pub fn text(&mut self, at: &str, value: &str, style: u32) -> &mut Self {
            self.put(at, s(value), style)
        }
    }

    fn esc(text: &str) -> String {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\n', "&#10;")
    }

    fn serial(time: NaiveDateTime, date1904: bool) -> f64 {
        let base = if date1904 { NaiveDate::from_ymd_opt(1904, 1, 1) } else { NaiveDate::from_ymd_opt(1899, 12, 30) }.unwrap().and_hms_opt(0, 0, 0).unwrap();
        (time - base).num_seconds() as f64 / 86400.0
    }

    /// Ghi file xlsx của `sheet` (1 sheet tên CEMGCSVXLS, chuỗi dùng chung, style `STYLES`).
    pub fn write(path: &Path, sheet: &Sheet) {
        let mut strings: Vec<String> = Vec::new();
        let mut index = |si: String| -> usize {
            match strings.iter().position(|s| *s == si) {
                Some(i) => i,
                None => {
                    strings.push(si);
                    strings.len() - 1
                }
            }
        };
        let mut rows: std::collections::BTreeMap<u32, Vec<(u32, String)>> = Default::default();
        for (at, value, style) in &sheet.cells {
            let (row, col) = super::cell_ref(at).unwrap();
            let body = match value {
                V::S(text) => format!(r#"<c r="{at}" s="{style}" t="s"><v>{}</v></c>"#, index(format!("<si><t xml:space=\"preserve\">{}</t></si>", esc(text)))),
                V::Ruby(text, ruby) => {
                    let si = format!(r#"<si><t>{}</t><rPh sb="0" eb="2"><t>{}</t></rPh><phoneticPr fontId="1"/></si>"#, esc(text), esc(ruby));
                    format!(r#"<c r="{at}" s="{style}" t="s"><v>{}</v></c>"#, index(si))
                }
                V::Rich(parts) => {
                    let runs: String = parts.iter().map(|p| format!("<r><rPr><sz val=\"9\"/></rPr><t>{}</t></r>", esc(p))).collect();
                    format!(r#"<c r="{at}" s="{style}" t="s"><v>{}</v></c>"#, index(format!("<si>{runs}</si>")))
                }
                V::Inline(text) => format!(r#"<c r="{at}" s="{style}" t="inlineStr"><is><t>{}</t></is></c>"#, esc(text)),
                V::Formula(text) => format!(r#"<c r="{at}" s="{style}" t="str"><f>"x"&amp;"y"</f><v>{}</v></c>"#, esc(text)),
                V::N(n) => format!(r#"<c r="{at}" s="{style}"><v>{n}</v></c>"#),
                V::T(time) => format!(r#"<c r="{at}" s="{style}"><v>{}</v></c>"#, serial(*time, sheet.date1904)),
            };
            rows.entry(row).or_default().push((col, body));
        }
        let mut data = String::new();
        for (row, mut cells) in rows {
            cells.sort_by_key(|(col, _)| *col);
            data.push_str(&format!(r#"<row r="{row}" spans="1:30">"#));
            for (_, body) in cells {
                data.push_str(&body);
            }
            data.push_str("</row>");
        }
        let sheet_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetPr codeName="Sheet1"/><sheetData>{data}</sheetData><!-- <c r="A1" t="s"><v>0</v></c> --></worksheet>"#
        );
        let sst = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{0}" uniqueCount="{0}">{1}</sst>"#,
            strings.len(),
            strings.concat()
        );
        let workbook = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr{}/><sheets><sheet name="CEMGCSVXLS" sheetId="1" r:id="rId1"/></sheets><extLst><ext uri="{{140A7094-0E35-4892-8432-C4D2E57EDEB5}}" xmlns:x15="http://schemas.microsoft.com/office/spreadsheetml/2010/11/main"><x15:workbookPr chartTrackingRefBase="1"/></ext></extLst></workbook>"#,
            if sheet.date1904 { r#" date1904="1""# } else { "" }
        );
        let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#;
        let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, body) in [
            ("xl/workbook.xml", workbook.as_str()),
            ("xl/_rels/workbook.xml.rels", rels),
            ("xl/styles.xml", STYLES),
            ("xl/sharedStrings.xml", sst.as_str()),
            ("xl/worksheets/sheet1.xml", sheet_xml.as_str()),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    /// Cột của bố cục thử (dòng tiêu đề 9, như file mẫu nhưng ít cột): tên → chữ cái cột.
    pub const LAYOUT: [(&str, &str); 25] = [
        ("A", "行番号"),
        ("B", "商提リストNo."),
        ("C", "枝番"),
        ("D", "DPT"),
        ("E", "部門テーマ"),
        ("F", "日替"),
        ("G", "日替差替"),
        ("H", "セール"),
        ("I", "メーカー／ブランド／産地"),
        ("J", "チラシ商品名"),
        ("K", "商品説明"),
        ("L", "割引区分"),
        ("M", "割引"),
        ("N", "割引単位区分"),
        ("O", "割引差替"),
        ("P", "販売単位"),
        ("Q", "販売売価"),
        ("R", "販売売価（本体価格）\u{3000}"),
        ("S", "売価差替"),
        ("T", "売価差替（本体価格）"),
        ("U", "売込み情報\n撮影方法"),
        ("V", "更新"),
        ("W", "S09\n下板橋\n202"),
        ("X", "S09\n磯子\n204"),
        ("Y", "S11\n習志野台\n203"),
    ];

    /// Chữ cái cột của tên trong `LAYOUT` (tên so như tiêu đề, không xuống dòng / khoảng trắng cuối).
    pub fn col(name: &str) -> &'static str {
        let key = |t: &str| t.replace(['\n', '\u{3000}'], "");
        LAYOUT.iter().find(|(_, n)| key(n) == key(name)).map(|(c, _)| *c).unwrap_or_else(|| panic!("không có cột {name}"))
    }

    /// Sheet có phần đầu như file mẫu: 4 ô chú thích màu (AA1–AA4), 実施店パターンNo (C2, inline), 前回作成日時 (có phiên
    /// âm) / 作成日時 ở AA6 / AA7 (giá trị ở AC, AB trống), tiêu đề dòng 9 (チラシ商品名 / 商品説明 / 割引 ở dòng 10 như ô
    /// gộp; セール dòng 10 「／」, dòng 11 「プロパー区分」).
    pub fn layout(pattern: &str, created: NaiveDateTime, previous: Option<NaiveDateTime>) -> Sheet {
        let mut sheet = Sheet { date1904: true, ..Default::default() };
        sheet.text("A1", "セール指定コード", WHITE).text("C1", "３６土", PLAIN);
        sheet.put("A2", V::Ruby("実施店パターンNo".into(), "ジッシ".into()), WHITE).put("C2", V::Inline(pattern.into()), PLAIN);
        sheet.text("A3", "ファイル名", WHITE).put("C3", V::Formula(format!("３６土{pattern}")), PLAIN);
        sheet.text("AA1", "対象外データ", EXCLUDED).text("AA2", "追加データ", ADDED).text("AA3", "変更データ", CHANGED).text("AA4", "対象店舗", STORE);
        if let Some(previous) = previous {
            sheet.put("AA6", V::Ruby("前回作成日時".into(), "ゼンカイサクセイニチジ".into()), WHITE).text("AB6", "", PLAIN).put("AC6", V::T(previous), PLAIN);
        }
        sheet.text("AA7", "作成日時", WHITE).put("AC7", V::T(created), PLAIN);
        for (letter, name) in LAYOUT {
            let row = if matches!(name, "チラシ商品名" | "商品説明" | "割引") { 10 } else { 9 };
            sheet.text(&format!("{letter}{row}"), name, WHITE);
        }
        sheet.text("H10", "／", WHITE).text("H11", "プロパー区分", WHITE);
        sheet
    }

    /// Một dòng dữ liệu: các ô (tên cột trong `LAYOUT`, giá trị, style).
    pub fn row(sheet: &mut Sheet, row: u32, cells: &[(&str, V, u32)]) {
        for (name, value, style) in cells {
            sheet.put(&format!("{}{row}", col(name)), value.clone(), *style);
        }
    }
    /// File thử 10/22 (như file mẫu 「３６土6510102213 1.xlsx」): 作成 2026-10-22 13:04:27, 前回 10-21 14:40.
    pub fn sheet_1022() -> Sheet {
        let mut sh = layout("6510", t("2026-10-22 13:04:27"), Some(t("2026-10-21 14:40:00")));
        let in_range = V::T(t("2026-10-22 11:47:51"));
        let stores = |sold: u32, gray: u32| -> Vec<(&'static str, V, u32)> {
            vec![("S09下板橋202", s("○"), sold), ("S09磯子204", s("×"), gray), ("S11習志野台203", s("○"), sold)]
        };
        let mut cells = vec![
            ("商提リストNo.", s("0305"), WHITE),
            ("枝番", s("07"), CHANGED),
            ("DPT", s("585"), WHITE),
            ("部門テーマ", V::T(t("2026-11-08 00:00:00")), MONTH_DAY),
            ("日替", s("11/7（土）・8（日）"), WHITE),
            ("セール", s("セール"), WHITE),
            ("チラシ商品名", s("青森サーモン入り\u{3000}サーモンづくし寿司"), CHANGED),
            ("販売単位", s("1パック"), WHITE),
            ("販売売価", s("1,078"), WHITE),
            ("販売売価（本体価格）", s("999"), WHITE),
            ("売価差替", s("1,069円"), WHITE),
            ("売価差替（本体価格）", s("990円"), WHITE),
            ("売込み情報撮影方法", s("(撮)10／13（火）撮影"), WHITE),
            ("更新", in_range.clone(), DATE_TIME),
        ];
        cells.extend(stores(STORE, PLAIN));
        row(&mut sh, 12, &cells);
        // Chỉ ô 枝番 tô 変更; 売価 là ô số; không 日替.
        row(&mut sh, 13, &[("行番号", s(""), WHITE), ("商提リストNo.", s("0063"), WHITE), ("枝番", s("02"), CHANGED), ("DPT", s("510"), WHITE), ("チラシ商品名", s("●チキンラーメン●出前一丁"), WHITE), ("販売単位", s("1袋"), WHITE), ("販売売価（本体価格）", V::N(398.0), WHITE), ("更新", in_range.clone(), DATE_TIME)]);
        // 対象外 (cả dòng hồng): cũ → không đổi trong lần xuất; mới → đổi.
        row(&mut sh, 14, &[("商提リストNo.", s("0148"), EXCLUDED), ("枝番", s("01"), EXCLUDED), ("DPT", s("551"), EXCLUDED), ("チラシ商品名", s("牛味付"), EXCLUDED), ("更新", V::T(t("2026-10-05 11:50:55")), EXCLUDED)]);
        row(&mut sh, 15, &[("商提リストNo.", s("0177"), EXCLUDED), ("枝番", s("02"), EXCLUDED), ("DPT", s("561"), EXCLUDED), ("チラシ商品名", s("柿大袋"), EXCLUDED), ("販売売価（本体価格）", s("398"), EXCLUDED), ("更新", V::T(t("2026-10-22 10:00:00")), EXCLUDED)]);
        // 追加 (cả dòng xanh, ô cửa hàng cũng xanh): 枝番 00 và 01; 更新 trắng (' ').
        let mut added = vec![("商提リストNo.", s("0497"), ADDED), ("枝番", s("00"), ADDED), ("DPT", s("563"), ADDED), ("日替", s("11/7（土）"), ADDED), ("チラシ商品名", s("嬬恋高原きゃべつ"), ADDED), ("販売売価（本体価格）", s("108"), ADDED), ("更新", s(" "), ADDED)];
        added.extend(stores(ADDED, ADDED));
        row(&mut sh, 16, &added);
        row(&mut sh, 17, &[("商提リストNo.", s("0498"), ADDED), ("枝番", s("01"), ADDED), ("DPT", s("563"), ADDED), ("日替", s("11/8（日）"), ADDED), ("チラシ商品名", s("ピーマン"), ADDED)]);
        // 0451-02: 枝番 + メーカー + チラシ商品名; 2 bậc 複 cùng 241 (ô 枝番 của dòng phụ cũng tô).
        row(&mut sh, 18, &[("商提リストNo.", s("0451"), WHITE), ("枝番", s("02"), CHANGED), ("DPT", s("584"), WHITE), ("メーカー／ブランド／産地", s("ポッポ"), CHANGED), ("チラシ商品名", s("●ポッポのたい焼き（粒あん）\u{3000}●ポッポの今川焼（粒あん）"), CHANGED), ("販売単位", s("1パック"), WHITE), ("販売売価", s("260"), WHITE), ("販売売価（本体価格）", s("241"), WHITE), ("更新", V::T(t("2026-10-22 11:13:00")), DATE_TIME)]);
        row(&mut sh, 19, &[("行番号", s("複1"), WHITE), ("商提リストNo.", s("0451"), WHITE), ("枝番", s("02"), CHANGED), ("商品説明", s("たい焼\u{3000}1パック"), WHITE), ("販売売価", s("260"), WHITE), ("販売売価（本体価格）", s("241"), WHITE)]);
        row(&mut sh, 20, &[("行番号", s("複2"), WHITE), ("商提リストNo.", s("0451"), WHITE), ("枝番", s("02"), CHANGED), ("商品説明", s("今川焼\u{3000}1パック"), WHITE), ("販売売価", s("260"), WHITE), ("販売売価（本体価格）", s("241"), WHITE)]);
        // 0009-07: không ô đổi nhưng 更新 trong lần xuất; không 売価, 2 bậc khác giá.
        row(&mut sh, 21, &[("商提リストNo.", s("0009"), WHITE), ("枝番", s("07"), WHITE), ("DPT", s("585"), WHITE), ("日替", s("11/7（土）・8（日）"), WHITE), ("チラシ商品名", s("ご馳走握り"), WHITE), ("販売売価（本体価格）", s(""), WHITE), ("更新", V::T(t("2026-10-22 09:00:00")), DATE_TIME)]);
        row(&mut sh, 22, &[("行番号", s("複1"), WHITE), ("商提リストNo.", s("0009"), WHITE), ("枝番", s("07"), WHITE), ("商品説明", s("1パック\u{3000}1人前"), WHITE), ("販売売価", s("1,078"), WHITE), ("販売売価（本体価格）", s("999"), WHITE)]);
        row(&mut sh, 23, &[("行番号", s("複2"), WHITE), ("商提リストNo.", s("0009"), WHITE), ("枝番", s("07"), WHITE), ("商品説明", s("1パック\u{3000}2人前"), WHITE), ("販売売価", s("2,149"), WHITE), ("販売売価（本体価格）", s("1,990"), WHITE)]);
        // Không đổi (更新 trước 前回作成日時): các nhánh 金額.
        let old = V::T(t("2026-10-21 13:49:13"));
        row(&mut sh, 24, &[("商提リストNo.", s("0071"), WHITE), ("枝番", s("01"), WHITE), ("DPT", s("510"), WHITE), ("割引区分", s("レジにて"), WHITE), ("割引", V::N(20.0), WHITE), ("割引単位区分", s("％引"), WHITE), ("割引差替", V::N(30.0), WHITE), ("更新", old.clone(), DATE_TIME)]);
        row(&mut sh, 25, &[("商提リストNo.", s("0232"), WHITE), ("枝番", s("01"), WHITE), ("DPT", s("528"), WHITE), ("セール", s("プロパー"), WHITE), ("販売単位", s("1パック"), WHITE), ("販売売価（本体価格）", s("899"), WHITE), ("更新", s(" "), WHITE)]);
        row(&mut sh, 26, &[("商提リストNo.", s("0304"), WHITE), ("枝番", s("03"), WHITE), ("DPT", s("585"), WHITE), ("販売売価（本体価格）", s("999"), WHITE), ("売価差替（本体価格）", s("差替複数あり"), WHITE), ("更新", old.clone(), DATE_TIME)]);
        row(&mut sh, 27, &[("商提リストNo.", s("0211"), WHITE), ("枝番", s("01"), WHITE), ("DPT", s("521"), WHITE), ("割引区分", s("レジにて"), WHITE)]);
        row(&mut sh, 28, &[("商提リストNo.", s("0004"), WHITE), ("枝番", s("02"), WHITE), ("DPT", s("584"), WHITE), ("割引", s("2.0"), WHITE), ("割引単位区分", s("割引"), WHITE)]);
        row(&mut sh, 29, &[("商提リストNo.", s("0228"), WHITE), ("枝番", s("00"), WHITE), ("DPT", s("552"), WHITE), ("販売単位", s("1パック"), WHITE), ("販売売価（本体価格）", s("598"), WHITE)]);
        row(&mut sh, 30, &[("行番号", s("BM1"), WHITE), ("商提リストNo.", s("0228"), WHITE), ("枝番", s("00"), WHITE), ("商品説明", s("よりどり2パック"), WHITE), ("販売売価（本体価格）", s("1,000"), WHITE)]);
        // 撮影方法 + cửa hàng đổi; mọi cửa hàng × (削除); DPT ngoài bảng.
        row(&mut sh, 31, &[("商提リストNo.", s("0500"), WHITE), ("枝番", s("03"), WHITE), ("DPT", s("999"), WHITE), ("売込み情報撮影方法", s("(撮)画像送付"), CHANGED), ("S09下板橋202", s("×"), CHANGED), ("S09磯子204", s("×"), CHANGED), ("S11習志野台203", s("×"), PLAIN)]);
        row(&mut sh, 32, &[("商提リストNo.", s("0600"), WHITE), ("枝番", V::N(0.0), WHITE), ("DPT", V::N(330.0), WHITE)]);
        sh
    }
}


#[cfg(test)]
mod tests {
    use super::sample::*;
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("flyer-check-list-xlsx-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn by_no<'a>(records: &'a [ListRecord], key: &str) -> &'a ListRecord {
        records.iter().find(|r| r.key() == key).unwrap_or_else(|| panic!("không có {key}"))
    }

    /// Bộ đọc XML: thực thể, CDATA, chú thích, `>` trong thuộc tính, tiền tố namespace; thuộc tính theo tên không tiền tố.
    #[test]
    fn xml_reader_basics() {
        let xml = r#"<?xml version="1.0"?><!-- <c> --><x:a k="1 > 0" r:id='rId&amp;2'>A &amp; B &#10;&#x41;<![CDATA[<raw>&amp;]]></x:a><b/>"#;
        let tags: Vec<Tag> = Xml::new(xml).collect();
        assert_eq!(
            tags,
            [
                Tag::Open { name: "a", attrs: r#" k="1 > 0" r:id='rId&amp;2'"#, empty: false },
                Tag::Text("A & B \nA".into()),
                Tag::Text("<raw>&amp;".into()),
                Tag::Close("a"),
                Tag::Open { name: "b", attrs: "", empty: true },
            ]
        );
        let Tag::Open { attrs, .. } = &tags[0] else { unreachable!() };
        assert_eq!((attr(attrs, "k").as_deref(), attr(attrs, "id").as_deref(), attr(attrs, "r:id").as_deref(), attr(attrs, "x")), (Some("1 > 0"), Some("rId&2"), Some("rId&2"), None));
        assert_eq!(unescape("&unknown; &amp &#xZZ; &lt;"), "&unknown; &amp &#xZZ; <");
        assert_eq!(ooxml_unescape("a_x000D_b_x00zz_"), "a\rb_x00zz_");
        let sst = r#"<sst><si><t>前回作成日時</t><rPh sb="0" eb="2"><t>ゼンカイ</t></rPh><phoneticPr fontId="2"/></si><si><r><t>チラシ</t></r><r><rPr/><t xml:space="preserve">商品名 </t></r></si><si/><si><t>a&amp;b&#10;c</t></si></sst>"#;
        assert_eq!(shared_strings(sst), ["前回作成日時", "チラシ商品名 ", "", "a&b\nc"]);
        assert_eq!((cell_ref("AQ133"), cell_ref("B12"), cell_ref("12")), (Some((133, 43)), Some((12, 2)), None));
        assert_eq!((col_letters(43), col_letters(2), col_letters(145)), ("AQ".to_string(), "B".to_string(), "EO".to_string()));
        assert!(is_date_format(14, None) && is_date_format(164, Some(r"m/d\(aaa\)")) && !is_date_format(165, Some("0_ ")) && !is_date_format(0, None));
        assert!(!is_date_format(170, Some("\"年\"#,##0")) && !is_date_format(171, Some("[Red]0")));
        // Hệ ngày: 1904 (AM6 của file mẫu = 44854.6111 = 2026-10-21 14:40) và 1900.
        assert_eq!(serial_time(44854.611111111109, true), Some(t("2026-10-21 14:40:00")));
        assert_eq!(serial_time(46316.611111111109, false), Some(t("2026-10-21 14:40:00")));
        assert_eq!(serial_time(1.0, false), Some(t("1900-01-01 00:00:00")));
    }

    /// Đọc file thử 10/22: dòng chính / phụ, chuỗi dùng chung có phiên âm, số, ngày 1904 (更新, 部門テーマ m/d), cột theo
    /// tên, cửa hàng ○/×, 日替 → ngày (`set_days`: theo 号 và không 号 cho cùng kết quả), セール指定コード, trạng thái dòng
    /// theo màu chú thích, ô đổi, 金額 mọi nhánh, chữ dòng.
    #[test]
    fn reads_rows_states_prices_and_text() {
        let dir = scratch("read");
        let path = dir.join("３６土6510102213 1.xlsx");
        write(&path, &sheet_1022());
        let mut records = read_list_xlsx(&path).unwrap();
        assert!(records.iter().all(|r| r.days.is_empty() && r.day_spec.is_empty()));
        assert_eq!(set_days(&mut records, Some("1107")), None);
        // Không có 号: ngày 1 = ngày 日替 sớm nhất của các dòng (11/7) → cùng days / day_spec như 号 1107.
        let mut without = read_list_xlsx(&path).unwrap();
        assert_eq!(set_days(&mut without, None), NaiveDate::from_ymd_opt(2026, 11, 7));
        let days = |records: &[ListRecord]| records.iter().map(|r| (r.key(), r.days.clone(), r.day_spec.clone())).collect::<Vec<_>>();
        assert_eq!(days(&without), days(&records));
        assert_eq!(sale_codes(&records), ["３６土"]);
        assert_eq!(
            records.iter().map(|r| r.key()).collect::<Vec<_>>(),
            ["0305-07", "0063-02", "0148-01", "0177-02", "0497-00", "0498-01", "0451-02", "0009-07", "0071-01", "0232-01", "0304-03", "0211-01", "0004-02", "0228-00", "0500-03", "0600-00"]
        );
        let salmon = by_no(&records, "0305-07");
        assert_eq!((salmon.source_file.as_str(), salmon.store_pattern_no.as_str(), salmon.name.as_str()), ("３６土6510102213 1.xlsx", "6510", "青森サーモン入り サーモンづくし寿司"));
        assert_eq!((salmon.dept_code.as_str(), salmon.dept_sub.as_str(), salmon.dept_name.as_str(), salmon.dept_theme.as_str()), ("585", "寿司", "惣菜部", "11/8"));
        assert_eq!((salmon.days.iter().copied().collect::<Vec<_>>(), salmon.day_spec.as_str()), (vec![1, 2], "1,2日目"));
        assert_eq!((salmon.stores_all.clone(), salmon.stores_excluded.iter().cloned().collect::<Vec<_>>()), (vec!["202".to_string(), "204".into(), "203".into()], vec!["204".to_string()]));
        assert_eq!((salmon.page_no, salmon.page_total, salmon.page_index, salmon.cancelled), (12, 0, 12, false));
        assert_eq!((salmon.price_ex, salmon.price_in, salmon.unit.as_str()), (Some(999), Some(1078), "1パック"));
        assert_eq!(salmon.printed_at.map(|p| p.isoformat()).as_deref(), Some("2026-10-22T13:04:27"));
        assert_eq!(salmon.updated_at, salmon.printed_at);
        let raw = &salmon.raw_text;
        assert_eq!(raw.lines().next(), Some("[Excel] ファイル: ３６土6510102213 1.xlsx 行12"));
        assert_eq!(
            [K_CREATED, K_PREVIOUS, K_SALE_CODE, K_STATE, K_CHANGED, K_UPDATED, K_PRICE, K_DATES].map(|k| mark(raw, k).unwrap_or("-")),
            ["2026-10-22 13:04:27", "2026-10-21 14:40:00", "３６土", "変更", "枝番、チラシ商品名", "2026-10-22 11:47:51", "999円（差替 990円）", "2026-11-07・2026-11-08"]
        );
        assert!(raw.contains("\n日替: 11/7（土）・8（日）\n") && raw.contains("\n売込み情報撮影方法: (撮)10／13（火）撮影\n") && raw.contains("\n部門テーマ: 11/8\n"), "{raw}");
        assert!(raw.contains("\n販売売価（本体価格）: 999\n") && raw.ends_with("実施店: ○ 2店舗／× 1店舗\n実施店（×）: 204磯子"), "{raw}");
        assert_eq!(day_dates(salmon), [NaiveDate::from_ymd_opt(2026, 11, 7).unwrap(), NaiveDate::from_ymd_opt(2026, 11, 8).unwrap()]);
        // Trạng thái dòng, 変更内容 (§2.1).
        let state = |key: &str| mark(&by_no(&records, key).raw_text, K_STATE).unwrap().to_string();
        let desc = |key: &str| change_desc(by_no(&records, key));
        assert_eq!(["0305-07", "0063-02", "0148-01", "0497-00", "0451-02", "0009-07"].map(state), ["変更", "変更", "対象外", "追加", "変更", "なし"]);
        assert!(by_no(&records, "0177-02").cancelled && by_no(&records, "0148-01").cancelled && !by_no(&records, "0497-00").cancelled);
        assert_eq!(desc("0305-07"), "チラシ商品名");
        assert_eq!(desc("0063-02"), "（変更箇所の記載なし）");
        assert_eq!(desc("0177-02"), "対象外データ");
        assert_eq!(desc("0498-01"), "追加データ");
        assert_eq!(desc("0451-02"), "メーカー／ブランド／産地、チラシ商品名");
        assert_eq!(desc("0500-03"), "撮影方法、実施店");
        assert_eq!(desc("0009-07"), "（変更箇所の記載なし）");
        // Ô cửa hàng của dòng 追加 tô xanh: vẫn theo chữ ○ / ×.
        let added = by_no(&records, "0497-00");
        assert_eq!((added.stores_all.len(), added.stores_excluded.len(), added.days.iter().copied().collect::<Vec<_>>()), (3, 1, vec![1]));
        assert!(by_no(&records, "0500-03").stores_all.iter().all(|s| by_no(&records, "0500-03").stores_excluded.contains(s)));
        // 金額 (§2.2) mọi nhánh.
        let prices: Vec<(String, String)> = records.iter().map(|r| (r.key(), price(r))).collect();
        let expected = [
            ("0305-07", "999円（差替 990円）"),
            ("0063-02", "398円"),
            ("0148-01", ""),
            ("0177-02", "398円"),
            ("0497-00", "108円"),
            ("0498-01", ""),
            ("0451-02", "1パック 241円"),
            ("0009-07", "1パック 1人前 999円／1パック 2人前 1,990円"),
            ("0071-01", "20%引（差替 30%引）"),
            ("0232-01", "プロパー 1パック 899円"),
            ("0304-03", "999円（差替複数あり）"),
            ("0211-01", "レジにて"),
            ("0004-02", "2割引"),
            ("0228-00", "1パック 598円／よりどり2パック 1,000円"),
            ("0500-03", ""),
            ("0600-00", ""),
        ];
        assert_eq!(prices, expected.map(|(k, p)| (k.to_string(), p.to_string())));
        let tiers = by_no(&records, "0009-07");
        assert_eq!((tiers.multi_prices.clone(), tiers.multi_price_units.clone()), (vec![(0, 999, 1078), (0, 1990, 2149)], vec!["1パック 1人前".to_string(), "1パック 2人前".into()]));
        assert!(tiers.raw_text.ends_with("\n複1: 商品説明 1パック\u{3000}1人前／販売売価 1,078／販売売価（本体価格） 999\n複2: 商品説明 1パック\u{3000}2人前／販売売価 2,149／販売売価（本体価格） 1,990"), "{}", tiers.raw_text);
        assert_eq!(by_no(&records, "0071-01").discount_pct, Some(20.0));
        // DPT số (330) → bảng DPT; DPT ngoài bảng → trống; 枝番 số 0.
        let plain = by_no(&records, "0600-00");
        assert_eq!((plain.dept_code.as_str(), plain.dept_sub.as_str(), plain.dept_name.as_str()), ("330", "家事用品", "生活雑貨部"));
        assert_eq!((by_no(&records, "0500-03").dept_sub.as_str(), plain.days.len(), plain.day_spec.as_str()), ("", 0, ""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Màu so theo danh tính của chính file: chú thích rgb / theme+tint (theme cùng số khác tint → không khớp); hệ ngày
    /// 1900; ô inline / công thức; chuỗi có thực thể; tiêu đề cửa hàng có xuống dòng bằng `&#10;`; 号 tháng 1 tạo tháng 12
    /// (không 号 → ngày 1 = 12/31, ngày 日替 sớm nhất); セール指定コード bỏ khoảng trắng hai đầu.
    #[test]
    fn legend_by_identity_and_1900_dates() {
        let dir = scratch("legend");
        let mut sh = layout("6511", t("2026-12-20 09:30:00"), Some(t("2026-12-19 18:00:00")));
        sh.date1904 = false;
        sh.text("C1", "\u{3000}３７土 ", PLAIN);
        sh.text("AA2", "追加データ", THEME_40).text("AA3", "変更データ", RED).text("AA1", "対象外データ", PLAIN);
        // 作成日時 ghi bằng chữ; cột 行番号 của dòng chính ghi số dòng (vẫn là dòng chính).
        sh.text("AC7", "2026/12/20 09:30:00", PLAIN);
        row(&mut sh, 12, &[("行番号", V::N(1.0), PLAIN), ("商提リストNo.", V::Inline("0010".into()), THEME_40), ("枝番", s("00"), THEME_40), ("DPT", V::Formula("572".into()), PLAIN), ("日替", s("1/2（土）・1/3（日）"), PLAIN), ("チラシ商品名", V::Rich(vec!["A&B".into(), " ＆ 鍋".into()]), PLAIN)]);
        row(&mut sh, 13, &[("商提リストNo.", s("0011"), THEME_60), ("枝番", s("01"), RED), ("日替", s("12/31（木）・1/2（土）"), PLAIN), ("チラシ商品名", s("鮭"), CHANGED)]);
        let path = dir.join("excel-6511.XLSX");
        write(&path, &sh);
        let mut records = read_list_xlsx(&path).unwrap();
        set_days(&mut records, Some("0102"));
        let (a, b) = (&records[0], &records[1]);
        assert_eq!((a.list_no.as_str(), a.dept_code.as_str(), a.dept_sub.as_str(), a.name.as_str(), a.store_pattern_no.as_str()), ("0010", "572", "丸物", "A&B & 鍋", "6511"));
        assert_eq!((mark(&a.raw_text, K_STATE), mark(&b.raw_text, K_STATE), mark(&b.raw_text, K_CHANGED)), (Some("追加"), Some("変更"), Some("枝番")));
        // 号 0102 tạo 2026-12-20 → ngày 1 = 2027-01-02; 12/31 trước ngày 1 → không tính ngày.
        assert_eq!((a.days.iter().copied().collect::<Vec<_>>(), b.days.iter().copied().collect::<Vec<_>>()), (vec![1, 2], vec![1]));
        assert_eq!(first_day(records.iter()), NaiveDate::from_ymd_opt(2026, 12, 31));
        let mut without = records.clone();
        assert_eq!(set_days(&mut without, None), NaiveDate::from_ymd_opt(2026, 12, 31));
        let shown = |r: &ListRecord| (r.days.iter().copied().collect::<Vec<_>>(), r.day_spec.clone());
        assert_eq!((shown(&without[0]), shown(&without[1])), ((vec![3, 4], "3,4日目".to_string()), (vec![1, 3], "1,3日目".to_string())));
        assert_eq!(sale_codes(&records), ["３７土"]);
        assert_eq!(mark(&a.raw_text, K_CREATED), Some("2026-12-20 09:30:00"));
        assert!(is_excel(a) && is_xlsx_name("x.Xlsx") && !is_xlsx_name("a.pdf"));
        // Không phải file Excel / không có dòng 行番号 → lỗi kèm tên file.
        let broken = dir.join("broken.xlsx");
        std::fs::write(&broken, "%PDF-1.4").unwrap();
        let err = read_list_xlsx(&broken).unwrap_err();
        assert!(err.starts_with("broken.xlsx: không phải file Excel"), "{err}");
        let mut empty = Sheet::default();
        empty.text("A1", "x", PLAIN);
        let blank = dir.join("blank.xlsx");
        write(&blank, &empty);
        assert!(read_list_xlsx(&blank).unwrap_err().contains("行番号"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 金額 trực tiếp từ các ô: mọi bậc cùng 売価; bậc khác giá có 売価 cùng một bậc (không thêm bậc 売価); không 単位;
    /// プロパー với bậc; 差替 chữ lạ; 割引 không 差替; không gì.
    #[test]
    fn price_of_branches() {
        let cells = |price: Option<i64>, tiers: &[(&str, i64)]| PriceCells { unit: "1パック".into(), price, tiers: tiers.iter().map(|(l, e)| (l.to_string(), *e)).collect(), ..Default::default() };
        assert_eq!(price_of(&cells(Some(241), &[("たい焼 1パック", 241), ("今川焼 1パック", 241)])), "1パック 241円");
        assert_eq!(price_of(&cells(Some(598), &[("1パック", 598), ("2パック", 1000)])), "1パック 598円／2パック 1,000円");
        assert_eq!(price_of(&cells(Some(598), &[("よりどり2パック", 1000)])), "1パック 598円／よりどり2パック 1,000円");
        assert_eq!(price_of(&cells(None, &[("1ケース", 598), ("", 1100)])), "1ケース 598円／1,100円");
        assert_eq!(price_of(&PriceCells { proper: true, ..cells(Some(241), &[("a", 241)]) }), "プロパー 1パック 241円");
        assert_eq!(price_of(&PriceCells { swap: "1,280円".into(), ..cells(Some(1480), &[]) }), "1,480円（差替 1,280円）");
        assert_eq!(price_of(&PriceCells { swap: "要確認".into(), ..cells(Some(1480), &[]) }), "1,480円（差替 要確認）");
        assert_eq!(price_of(&PriceCells { proper: true, unit: String::new(), ..cells(Some(899), &[]) }), "プロパー 899円");
        let off = |off: f64, unit: &str, swap: &str| PriceCells { off: Some(off), off_unit: unit.into(), off_swap: swap.into(), off_kind: "レジにて".into(), ..Default::default() };
        assert_eq!(price_of(&off(20.0, "%引", "30")), "20%引（差替 30%引）");
        assert_eq!(price_of(&off(7.5, "%引", "")), "7.5%引");
        assert_eq!(price_of(&off(2.0, "割引", "差替複数あり")), "2割引（差替複数あり）");
        assert_eq!(price_of(&PriceCells { off_kind: "レジにて".into(), ..Default::default() }), "レジにて");
        assert_eq!(price_of(&PriceCells::default()), "");
        assert_eq!((amount_of("１，９９０円"), amount_of("差替複数あり"), amount_of(" "), number_of("２０．０")), (Some(1990), None, None, Some(20.0)));
    }

    /// So trực tiếp (CONTRACT-v5 §2, §4): giá trị ô (không xét màu; cùng ngày khác định dạng là bằng), cột thiếu ≡ trống, cửa
    /// hàng theo ○ (cột cửa hàng thiếu ≡ ×); nhóm giá: chuỗi 金額 khác → một mục 「金額」 ở chỗ cột giá, giống → từng cột / số
    /// dòng phụ; cửa hàng đổi → `Item::Stores` ở cột 実施店舗数 (gộp 実施店舗数), không đổi mà số đổi → mục thường; 実施G数 không so; giá
    /// trị so / ghi gộp khoảng trắng (chỉ khác khoảng trắng = bằng), rỗng 「（空欄）」, dài thì cắt 80 ký tự; tên cột bỏ xuống
    /// dòng, 撮影方法; tên cửa hàng theo tiêu đề.
    #[test]
    fn compare_items_by_value() {
        let dir = scratch("compare");
        let counts = |sh: &mut Sheet, row: u32, stores: f64, groups: f64| {
            sh.put(&format!("Z{row}"), V::N(stores), WHITE).put(&format!("AA{row}"), V::N(groups), WHITE);
        };
        let stores = |a: &str, b: &str, c: &str| -> Vec<(&'static str, V, u32)> { vec![("S09下板橋202", s(a), STORE), ("S09磯子204", s(b), PLAIN), ("S11習志野台203", s(c), STORE)] };
        let mut old = layout("6510", t("2026-10-22 13:04:27"), None);
        let mut new = layout("6510", t("2026-10-30 12:20:01"), None);
        for sh in [&mut old, &mut new] {
            sh.text("Z9", "実施\n店舗数", WHITE).text("AA9", "実施\nG数", WHITE);
        }
        // Tệp mới thiếu cột メーカー và cột cửa hàng 203 (ô dữ liệu của cột không tiêu đề bị bỏ qua).
        new.cells.retain(|(at, _, _)| at != "I9" && at != "Y9");
        // 0001: chỉ đổi màu + 部門テーマ cùng ngày khác định dạng + 実施G数 5→4 (không so) → không mục nào.
        row(&mut old, 12, &[("商提リストNo.", s("0001"), WHITE), ("枝番", s("01"), WHITE), ("部門テーマ", V::T(t("2026-11-08 00:00:00")), MONTH_DAY), ("チラシ商品名", s("A"), WHITE)]);
        row(&mut new, 12, &[("商提リストNo.", s("0001"), CHANGED), ("枝番", s("01"), CHANGED), ("部門テーマ", V::T(t("2026-11-08 00:00:00")), DATE_TIME), ("チラシ商品名", s("A"), CHANGED)]);
        counts(&mut old, 12, 5.0, 5.0);
        counts(&mut new, 12, 5.0, 4.0);
        // 0002: 日替 + giá → 「日替 …」 rồi một mục 「金額」 (cột giá không ghi riêng).
        row(&mut old, 13, &[("商提リストNo.", s("0002"), WHITE), ("枝番", s("01"), WHITE), ("日替", s("11/7（土）"), WHITE), ("販売売価", s("213"), WHITE), ("販売売価（本体価格）", s("198"), WHITE)]);
        row(&mut new, 13, &[("商提リストNo.", s("0002"), WHITE), ("枝番", s("03"), WHITE), ("日替", s("11/7（土）・8（日）"), WHITE), ("販売売価", s("192"), WHITE), ("販売売価（本体価格）", V::N(178.0), WHITE)]);
        // 0003: chỉ 販売売価 (gồm thuế) đổi, chuỗi 金額 giống → mục thường.
        row(&mut old, 14, &[("商提リストNo.", s("0003"), WHITE), ("枝番", s("00"), WHITE), ("販売売価", s("1,078"), WHITE), ("販売売価（本体価格）", s("999"), WHITE)]);
        row(&mut new, 14, &[("商提リストNo.", s("0003"), WHITE), ("枝番", s("01"), WHITE), ("販売売価", s("1,080"), WHITE), ("販売売価（本体価格）", s("999"), WHITE)]);
        // 0004: 2 bậc → 1 bậc cùng giá với 売価 (chuỗi 金額 giống) → 「複数売価 2段→1段」.
        let main4 = [("商提リストNo.", s("0004"), WHITE), ("枝番", s("02"), WHITE), ("販売単位", s("1パック"), WHITE), ("販売売価（本体価格）", s("241"), WHITE)];
        row(&mut old, 15, &main4);
        row(&mut new, 15, &main4);
        let tier = |label: &str| vec![("行番号", s(label), WHITE), ("商提リストNo.", s("0004"), WHITE), ("枝番", s("02"), WHITE), ("商品説明", s(label), WHITE), ("販売売価（本体価格）", s("241"), WHITE)];
        row(&mut old, 16, &tier("複1"));
        row(&mut old, 17, &tier("複2"));
        row(&mut new, 16, &tier("複1"));
        // 0005: 撮影方法 + cửa hàng đổi (204 thôi bán; 店舗数 đi cùng 実施店, G数 không so).
        let mut five = vec![("商提リストNo.", s("0005"), WHITE), ("枝番", s("00"), WHITE)];
        row(&mut old, 18, &[five.clone(), stores("○", "○", "×")].concat());
        five.push(("売込み情報撮影方法", s("(撮)画像送付"), CHANGED));
        row(&mut new, 18, &[five, stores("○", "×", "○")].concat());
        counts(&mut old, 18, 2.0, 1.0);
        counts(&mut new, 18, 1.0, 2.0);
        // 0006: cửa hàng không đổi (cột 203 thiếu ở file mới ≡ ×), chỉ 実施店舗数 đổi → mục thường.
        row(&mut old, 19, &[vec![("商提リストNo.", s("0006"), WHITE), ("枝番", s("00"), WHITE)], stores("○", "○", "×")].concat());
        row(&mut new, 19, &[vec![("商提リストNo.", s("0006"), WHITE), ("枝番", s("00"), WHITE)], stores("○", "○", "○")].concat());
        counts(&mut old, 19, 3.0, 1.0);
        counts(&mut new, 19, 2.0, 1.0);
        // 0007: chữ dài (cắt 80 ký tự), khoảng trắng / xuống dòng gộp, rỗng 「（空欄）」; cột メーカー thiếu ở file mới ≡ trống;
        // 203 ○ → cột thiếu (≡ ×) → 実施店.
        let long = "あ".repeat(90);
        row(&mut old, 20, &[vec![("商提リストNo.", s("0007"), WHITE), ("枝番", s("00"), WHITE), ("メーカー／ブランド／産地", s("X"), WHITE), ("チラシ商品名", s("鮭\u{3000}切身"), WHITE)], stores("×", "×", "○")].concat());
        row(&mut new, 20, &[vec![("商提リストNo.", s("0007"), WHITE), ("枝番", s("00"), WHITE), ("メーカー／ブランド／産地", s("Y"), WHITE), ("チラシ商品名", s("鮭  切身\n大"), WHITE), ("商品説明", s(&long), WHITE)], stores("×", "×", "○")].concat());
        // 0008: chỉ khác chỗ xuống dòng / khoảng trắng (cả 「　」) → không phải khác trường (không ra 「X→X」).
        row(&mut old, 21, &[("商提リストNo.", s("0008"), WHITE), ("枝番", s("00"), WHITE), ("チラシ商品名", s("青森サーモン 寿司"), WHITE), ("商品説明", s("1パック\u{3000}1人前"), WHITE)]);
        row(&mut new, 21, &[("商提リストNo.", s("0008"), WHITE), ("枝番", s("01"), WHITE), ("チラシ商品名", s("青森サーモン\n寿司"), WHITE), ("商品説明", s("1パック 1人前 "), WHITE)]);
        // 0009: lưới file mới trống hết (không ô ○ / × nào; ô trống ≡ ×) → 実施店 (list_alloc báo unread_grid, không 削除).
        row(&mut old, 22, &[vec![("商提リストNo.", s("0009"), WHITE), ("枝番", s("00"), WHITE)], stores("○", "○", "×")].concat());
        row(&mut new, 22, &[("商提リストNo.", s("0009"), WHITE), ("枝番", s("00"), WHITE)]);
        let (old_path, new_path) = (dir.join("old.xlsx"), dir.join("new.xlsx"));
        write(&old_path, &old);
        write(&new_path, &new);
        let (old_records, new_records) = (read_list_xlsx(&old_path).unwrap(), read_list_xlsx(&new_path).unwrap());
        let (old_cells, new_cells) = (read_cells(&old_path).unwrap(), read_cells(&new_path).unwrap());
        assert_eq!(old_cells.stores, BTreeMap::from([("202".into(), "下板橋".into()), ("203".into(), "習志野台".into()), ("204".into(), "磯子".into())]));
        assert_eq!(new_cells.stores.len(), 2);
        let cells_of = |cells: &SheetCells, records: &[ListRecord], no: &str| cells.rows[&(records.iter().find(|r| r.list_no == no).unwrap().page_index as u32)].clone();
        let items = |no: &str| {
            let (a, b) = (old_records.iter().find(|r| r.list_no == no).unwrap(), new_records.iter().find(|r| r.list_no == no).unwrap());
            compare_items(a, &cells_of(&old_cells, &old_records, no), b, &cells_of(&new_cells, &new_records, no))
        };
        let text = |t: &str| Item::Text(t.to_string());
        // Giá trị so / chữ hiển thị: ngày chuẩn hoá; không gồm 行番号 / 商提リストNo. / 枝番 / 実施G数 / cột cửa hàng.
        let first = cells_of(&old_cells, &old_records, "0001");
        assert_eq!(first.main.iter().map(|c| (c.label.as_str(), c.shown.as_str(), c.value.as_str())).collect::<Vec<_>>(), [("部門テーマ", "11/8", "2026-11-08 00:00:00"), ("チラシ商品名", "A", "A"), ("実施店舗数", "5", "5")]);
        assert_eq!((first.stores_at, cells_of(&new_cells, &new_records, "0001").main[0].shown.as_str()), (26, "2026/11/8"));
        assert_eq!(items("0001"), []);
        assert_eq!(items("0002"), [text("日替 11/7（土）→11/7（土）・8（日）"), text("金額 198円→178円")]);
        assert_eq!(items("0003"), [text("販売売価 1,078→1,080")]);
        assert_eq!((cells_of(&old_cells, &old_records, "0004").subs.len(), items("0004")), (2, vec![text("複数売価 2段→1段")]));
        assert_eq!(items("0005"), [text("撮影方法 （空欄）→(撮)画像送付"), Item::Stores]);
        assert_eq!(items("0006"), [text("実施店舗数 3→2")]);
        assert_eq!(
            items("0007"),
            [text("メーカー／ブランド／産地 X→（空欄）"), text("チラシ商品名 鮭 切身→鮭 切身 大"), text(&format!("商品説明 （空欄）→{}…", "あ".repeat(80))), Item::Stores]
        );
        assert_eq!((items("0008"), items("0009")), (vec![], vec![Item::Stores]));
        // Mã không tìm thấy ô: so như dòng trống.
        let r1 = old_records.iter().find(|r| r.list_no == "0001").unwrap();
        assert_eq!(compare_items(r1, &NO_CELLS, r1, &NO_CELLS), []);
        assert_eq!(compare_items(r1, &first, r1, &NO_CELLS), [text("部門テーマ 11/8→（空欄）"), text("チラシ商品名 A→（空欄）"), text("実施店舗数 5→（空欄）")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 枝番 của lần xuất trước (file cùng 実施店パターン có 作成日時 cách 前回作成日時 ≤ 2 phút, gần nhất) và lọc dòng không
    /// đổi trong lần xuất; file không có 前回作成日時 giữ mọi dòng.
    #[test]
    fn previous_export_and_filter() {
        let dir = scratch("previous");
        let main = dir.join("３６土6510102213 1.xlsx");
        write(&main, &sheet_1022());
        // File trước đúng lần xuất (14:41:30, cách 前回 90 giây) có 0305-06; file 14:45 (5 phút) có 0305-05; file 6511 14:40.
        let previous = |pattern: &str, created: &str, edaban: &str| {
            let mut sh = layout(pattern, t(created), None);
            row(&mut sh, 12, &[("商提リストNo.", s("0305"), WHITE), ("枝番", s(edaban), WHITE), ("チラシ商品名", s("サーモン"), WHITE), ("更新", V::T(t("2026-10-01 00:00:00")), DATE_TIME)]);
            sh
        };
        let (near, far, other) = (dir.join("near.xlsx"), dir.join("far.xlsx"), dir.join("other.xlsx"));
        write(&near, &previous("6510", "2026-10-21 14:41:30", "06"));
        write(&far, &previous("6510", "2026-10-21 14:45:00", "05"));
        write(&other, &previous("6511", "2026-10-21 14:40:00", "04"));
        let read = |paths: &[&std::path::PathBuf]| paths.iter().flat_map(|p| read_list_xlsx(p).unwrap()).collect::<Vec<_>>();
        let mut records = read(&[&main, &near, &far, &other]);
        link_previous(&mut records);
        let salmon = records.iter().find(|r| r.key() == "0305-07").unwrap();
        assert_eq!(previous_edaban(salmon).as_deref(), Some("06"));
        assert_eq!(salmon.raw_text.lines().nth(1), Some("[Excel] 前回枝番: 06"));
        assert_eq!(previous_edaban(records.iter().find(|r| r.key() == "0063-02").unwrap()), None);
        // Chỉ file xa / khác pattern → không có.
        let mut records = read(&[&main, &far, &other]);
        link_previous(&mut records);
        assert_eq!(previous_edaban(records.iter().find(|r| r.key() == "0305-07").unwrap()), None);
        // Lọc: 追加, có ô 変更 (kể cả chỉ 枝番), 更新 trong (前回, 作成]; file không có 前回作成日時 → giữ hết.
        let kept = keep_changed(records);
        let keys: Vec<String> = kept.iter().map(|r| format!("{}:{}", r.source_file, r.key())).collect();
        assert_eq!(
            keys,
            [
                "３６土6510102213 1.xlsx:0305-07",
                "３６土6510102213 1.xlsx:0063-02",
                "３６土6510102213 1.xlsx:0177-02",
                "３６土6510102213 1.xlsx:0497-00",
                "３６土6510102213 1.xlsx:0498-01",
                "３６土6510102213 1.xlsx:0451-02",
                "３６土6510102213 1.xlsx:0009-07",
                "３６土6510102213 1.xlsx:0500-03",
                "far.xlsx:0305-05",
                "other.xlsx:0305-04",
            ]
        );
        // Bản ghi PDF không bị lọc.
        let pdf = ListRecord { source_file: "1107号YO202610221200.pdf".into(), ..ListRecord::new("0001".into(), 0, "x".into()) };
        assert_eq!(keep_changed(vec![pdf]).len(), 1);
        // Cùng mã + 枝番 có trang PDF: bỏ dòng Excel trùng, giữ trang PDF; 枝番 khác thì giữ cả hai.
        let excel = kept.iter().find(|r| r.key() == "0305-07").unwrap().clone();
        let same = ListRecord { source_file: "1107号YO202610221200.pdf".into(), store_pattern_no: excel.store_pattern_no.clone(), ..ListRecord::new("0305".into(), 7, "x".into()) };
        let older = ListRecord { edaban: 6, ..same.clone() };
        let both: Vec<String> = keep_changed(vec![excel.clone(), same]).iter().map(|r| r.source_file.clone()).collect();
        assert_eq!(both, ["1107号YO202610221200.pdf"]);
        assert_eq!(keep_changed(vec![excel, older]).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
