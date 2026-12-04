//! Đọc 修正リスト (SIMA) từ JSON của ODL: mỗi trang một bảng 33 cột, 2 dòng đầu là header.
//!
//! Cột lấy theo **nhãn header của trang** (`販売期間/大型`, `表裏/小型`…), không theo số thứ tự cột.
//! Trang mà ODL không tách được header thì dùng bảng cột của trang trước. Chữ xuống dòng trong ô bị
//! ODL nối bằng dấu cách: các trường mã/số bỏ hết khoảng trắng; tên bỏ khoảng trắng giữa hai chữ
//! không phải ASCII (`ライトツナフレーク か つお油漬` → `ライトツナフレークかつお油漬`).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use flyer_check::normalize::nfkc;
use flyer_check::odl::{convert, OdlOptions};

static SIMA_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{10}$").unwrap());
static PRICE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([\d,]+)\s*(?:[(（]\s*([\d,]+(?:\.\d+)?)\s*[)）])?").unwrap());
static ORIKOMI_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{4})年([0-9]+W-?[A-Z0-9]*?)(\d{1,2})[/／](\d{1,2})折込").unwrap());
static SP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"今回SP:(\d+)(?:\((\d{4}/\d{2}/\d{2})(\d{2}:\d{2})\))?").unwrap());
/// List không có 折込 ở đầu trang (`2026年36W-a5店合同(差替版)`): chỉ lấy năm + tuần + nhãn.
static WEEK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{4})年([0-9]+)W-?([A-Za-z])").unwrap());
static COMPARE_SP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"比較SP:(\d+)").unwrap());
static DEPT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"部門:(\d+)-([^デ]+?)(?:ディビジョン:(\d+)-(.+?))?$").unwrap());
static PERIOD_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"期間:(\d{4}/\d{2}/\d{2})[^~～]*[~～](\d{4}/\d{2}/\d{2})").unwrap());
static TITLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"タイトル:(.+?)(?:サイズ|色数|期間:|$)").unwrap());

/// Một dòng của 修正リスト (một mã SIMA).
#[derive(Clone, Debug, Default)]
pub struct ShuseiRow {
    /// Thứ tự dòng trong cả List (0-based), dùng làm khoá duy nhất.
    pub index: usize,
    pub page: i64,
    pub mark: String,
    pub grouping_id: String,
    pub sima: String,
    pub atsukai: String,
    pub maker: String,
    pub name: String,
    pub size: String,
    pub price_ex: Option<i64>,
    /// Giá có thuế đúng như in trong ngoặc (`321.84`).
    pub price_in_raw: String,
    pub tax_class: String,
    pub hikeisai: bool,
    pub sales_copy: String,
    pub purchase_cond: String,
    pub limit_info: String,
    pub period_large: String,
    pub period_small: String,
    pub matome_chirashi: String,
    pub matome_kind: String,
    pub priority: String,
    pub biko1: String,
    pub biko2: String,
    pub side_large: String,
    pub side_small: String,
    pub dept: String,
    pub dept_name: String,
    pub division: String,
    pub division_name: String,
    /// File 修正リスト của dòng và nhãn List (`A`, `B`; `A+B` khi hai List cùng yêu cầu, xem `merge`).
    pub source_file: String,
    pub list_tag: String,
    /// Nhãn List gốc của dòng (không đổi khi `merge` gộp thành `A+B`): Grouping ID chỉ so trong cùng List gốc.
    pub origin: String,
    /// Nhiều List: các List khác có **cùng mã là dòng không đăng** (nhãn List, lý do) trong khi dòng này phải đăng; `merge`
    /// đã bỏ dòng không đăng đó. Báo cáo ghi chú ở cột mặt của ① (người dùng 2026-11-18).
    pub split: Vec<(String, crate::scope::Scope)>,
    /// 「差分のみ」: giá 本体 cũ của ô `cũ ⇒ mới` và các trường có `⇒` (đối chiếu khi áp lên List đã lưu).
    pub old_price_ex: Option<i64>,
    pub changed: Vec<String>,
}

impl ShuseiRow {
    pub fn price_in(&self) -> Option<f64> {
        self.price_in_raw.parse::<f64>().ok()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ShuseiHeader {
    pub list_title: String,
    pub title: String,
    pub sp_now: Option<i64>,
    pub sp_compare: Option<i64>,
    /// Giờ của 今回 SP (`2026/10/13 16:40`).
    pub sp_time: String,
    /// Đầu trang có 「（差分のみ）」: file chỉ gồm dòng thay đổi (○ thêm, △ sửa, × xoá) so với 比較 SP.
    pub diff_only: bool,
    pub year: String,
    /// Tuần kèm nhãn List (`36W-A`); `week_no` là số tuần (`36`).
    pub week: String,
    pub week_no: String,
    /// Ngày 折込 dạng `MMDD` (`11／10折込` → `1110`), dùng làm 号 của thư mục kết quả.
    pub orikomi: String,
    pub period_start: String,
    pub period_end: String,
}

/// Một bước của List đã lưu theo tuần (xem `list_db`): ラフリスト đầy đủ, hoặc một 修正リスト 「差分のみ」 đã áp.
#[derive(Clone, Debug, Default)]
pub struct ChainItem {
    pub name: String,
    pub sp_now: i64,
    pub sp_compare: i64,
    pub sp_time: String,
    /// `true` = bản sửa 「差分のみ」.
    pub diff: bool,
    /// Số dòng của file (List đầy đủ: số dòng; bản sửa: số dòng sửa).
    pub rows: usize,
    pub add: usize,
    pub chg: usize,
    pub del: usize,
}

/// Một file 修正リスト đã đọc (List gộp có nhiều, xem `merge`).
#[derive(Clone, Debug, Default)]
pub struct ListSource {
    pub tag: String,
    pub file: String,
    pub sha256: String,
    pub pages: i64,
    pub header: ShuseiHeader,
    pub rows: usize,
    /// Các bước dựng List này từ kho theo tuần (rỗng khi không dùng kho).
    pub chain: Vec<ChainItem>,
}

#[derive(Clone, Debug, Default)]
pub struct ShuseiList {
    /// Các file 修正リスト tạo nên List này (một phần tử khi chỉ có một List).
    pub sources: Vec<ListSource>,
    pub source_file: String,
    pub sha256: String,
    pub pages: i64,
    pub header: ShuseiHeader,
    pub rows: Vec<ShuseiRow>,
    pub warnings: Vec<String>,
}

/// Các tuỳ chọn ODL đã đo trên 38ｗA (831/831 dòng khớp parser đối chứng).
pub fn odl_options() -> OdlOptions {
    OdlOptions { text_chunks: true, vector_paths: false, render_dpi: None, include_header_footer: false }
}

pub fn parse_list(path: &Path) -> Result<ShuseiList, String> {
    let resolved = flyer_check::hashing::resolve(path);
    let outputs = convert(std::slice::from_ref(&resolved), &odl_options()).map_err(|e| e.to_string())?;
    let output = outputs.get(&resolved).ok_or_else(|| format!("ODL không trả kết quả cho {}", path.display()))?;
    let bytes = std::fs::read(&output.json_path).map_err(|e| format!("{}: {e}", output.json_path.display()))?;
    let raw: Value = serde_json::from_slice(&bytes).map_err(|e| format!("JSON ODL hỏng: {e}"))?;
    let mut list = parse_value(&raw)?;
    list.source_file = flyer_check::models::file_name(&path.to_string_lossy());
    list.sha256 = output.sha256.clone();
    let tag = crate::merge::list_tag(&list.header.week, &list.source_file, 0);
    for row in &mut list.rows {
        row.source_file = list.source_file.clone();
        row.list_tag = tag.clone();
        row.origin = tag.clone();
    }
    list.sources = vec![ListSource { tag, file: list.source_file.clone(), sha256: list.sha256.clone(), pages: list.pages, header: list.header.clone(), rows: list.rows.len(), chain: Vec::new() }];
    Ok(list)
}

fn text_of(node: &Value, out: &mut Vec<String>) {
    if let Some(content) = node.get("content").and_then(Value::as_str) {
        let t = content.trim();
        if !t.is_empty() {
            out.push(t.to_string());
        }
    }
    for key in ["kids", "list items"] {
        if let Some(items) = node.get(key).and_then(Value::as_array) {
            for item in items {
                text_of(item, out);
            }
        }
    }
    if let Some(rows) = node.get("rows").and_then(Value::as_array) {
        for row in rows {
            for cell in row.get("cells").and_then(Value::as_array).into_iter().flatten() {
                text_of(cell, out);
            }
        }
    }
}

fn cell_text(cell: &Value) -> String {
    let mut parts = Vec::new();
    text_of(cell, &mut parts);
    parts.join(" ")
}

/// Mã/số: NFKC rồi bỏ mọi khoảng trắng.
fn code(text: &str) -> String {
    nfkc(text).chars().filter(|c| !c.is_whitespace()).collect()
}

/// Chữ thường (tên, dung lượng, ghi chú): bỏ khoảng trắng do ODL chèn giữa hai chữ không phải ASCII.
pub fn join_wrapped(text: &str) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            let prev = out.chars().last();
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            let wide = |c: Option<&char>| c.is_some_and(|c| !c.is_ascii());
            if wide(prev.as_ref()) && wide(next) {
                continue;
            }
            if prev.is_some_and(|p| p == ' ') {
                continue;
            }
            out.push(' ');
        } else {
            out.push(*c);
        }
    }
    out
}

fn num(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

/// Nhãn từng cột lấy từ các dòng header (dòng không có mã SIMA ở cột `SIMA管理コード`).
fn header_labels(header_rows: &[&Value]) -> BTreeMap<i64, String> {
    let mut top: BTreeMap<i64, String> = BTreeMap::new();
    let mut sub: BTreeMap<i64, String> = BTreeMap::new();
    for (i, row) in header_rows.iter().enumerate() {
        for cell in row.get("cells").and_then(Value::as_array).into_iter().flatten() {
            let col = num(cell, "column number");
            let span = num(cell, "column span").max(1);
            let label = code(&cell_text(cell));
            for c in col..col + span {
                if i == 0 {
                    top.insert(c, label.clone());
                } else if !label.is_empty() {
                    sub.insert(c, label.clone());
                }
            }
        }
    }
    top.into_iter()
        .map(|(col, label)| match sub.get(&col) {
            Some(s) if !label.is_empty() => (col, format!("{label}/{s}")),
            _ => (col, label),
        })
        .collect()
}

fn page_header_text(raw: &Value, page: i64, table_top: f64) -> String {
    let mut chunks: Vec<(f64, f64, String)> = raw
        .get("text chunks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| num(c, "page number") == page)
        .filter_map(|c| {
            let bbox = c.get("bounding box")?.as_array()?;
            let bottom = bbox.get(1)?.as_f64()?;
            let left = bbox.first()?.as_f64()?;
            let content = c.get("content")?.as_str()?.to_string();
            (bottom >= table_top - 1.0).then(|| (-(bbox.get(3).and_then(Value::as_f64).unwrap_or(bottom)), left, content))
        })
        .collect();
    chunks.sort_by(|a, b| (a.0.round(), a.1).partial_cmp(&(b.0.round(), b.1)).unwrap_or(std::cmp::Ordering::Equal));
    code(&chunks.into_iter().map(|c| c.2).collect::<Vec<_>>().join(""))
}

type Fields = BTreeMap<&'static str, String>;

/// Một mẩu chữ của ODL (`text chunks`): toạ độ PDF (gốc dưới trái).
struct Chunk {
    x0: f64,
    x1: f64,
    top: f64,
    text: String,
}

fn page_chunks(raw: &Value, page: i64) -> Vec<Chunk> {
    raw.get("text chunks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| num(c, "page number") == page)
        .filter_map(|c| {
            let b = c.get("bounding box")?.as_array()?;
            Some(Chunk { x0: b.first()?.as_f64()?, x1: b.get(2)?.as_f64()?, top: b.get(3)?.as_f64()?, text: c.get("content")?.as_str()?.to_string() })
        })
        .collect()
}

/// Chữ của một ô từ các mẩu chữ: gom theo dòng (top lệch ≤ 2.5pt), trong dòng xếp trái → phải và nối liền
/// (ODL có mẩu dấu cách riêng), các dòng nối bằng dấu cách như `cell_text`.
fn chunks_text(mut items: Vec<&Chunk>) -> String {
    items.sort_by(|a, b| b.top.partial_cmp(&a.top).unwrap_or(std::cmp::Ordering::Equal));
    let mut lines: Vec<(f64, Vec<&Chunk>)> = Vec::new();
    for c in items {
        match lines.last_mut() {
            Some((top, line)) if (*top - c.top).abs() <= 2.5 => line.push(c),
            _ => lines.push((c.top, vec![c])),
        }
    }
    lines
        .into_iter()
        .map(|(_, mut line)| {
            line.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
            line.iter().map(|c| c.text.as_str()).collect::<String>().trim().to_string()
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Toạ độ x từng cột của **một** bảng ODL, theo đúng số thứ tự cột của chính bảng đó (đi cùng nhãn header của bảng ấy).
/// Có trang ODL tách thêm một cột mỏng (36w_A_ラフ戻し_修正リスト_1013 trang 9: 34 cột, ô giá thành 2 cột) nên số thứ tự
/// cột lệch một so với trang khác: ghép nhãn của trang này với toạ độ của trang khác thì 非掲載 bị đọc thành 税区分 và
/// mọi cột bên phải lệch một ô (2026-11-26). Cột kề nhau cùng một trường (ô giá bị tách) gộp lại thành một khoảng x.
fn table_cols(rows: &[&Value], labels: &BTreeMap<i64, String>) -> BTreeMap<i64, (f64, f64)> {
    let x_of = |cell: &Value| -> Option<(f64, f64)> {
        let b = cell.get("bounding box")?.as_array()?;
        Some((b.first()?.as_f64()?, b.get(2)?.as_f64()?))
    };
    let mut cols: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
    // Ô một cột trước (dòng header đứng đầu nên được ưu tiên), rồi ô gộp nhiều cột cho cột còn thiếu.
    for single in [true, false] {
        for row in rows {
            for cell in row.get("cells").and_then(Value::as_array).into_iter().flatten() {
                let (col, span) = (num(cell, "column number"), num(cell, "column span").max(1));
                if (span == 1) != single {
                    continue;
                }
                if let Some(x) = x_of(cell) {
                    for c in col..col + span {
                        cols.entry(c).or_insert(x);
                    }
                }
            }
        }
    }
    let mut out: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
    let mut last: Option<(i64, i64, &'static str)> = None; // (cột giữ lại, cột vừa xét, trường)
    for (col, (x0, x1)) in cols {
        let key = label_key(labels.get(&col).map(String::as_str).unwrap_or(""));
        match last {
            Some((keep, prev, k)) if !key.is_empty() && k == key && col == prev + 1 => {
                if let Some(e) = out.get_mut(&keep) {
                    *e = (e.0.min(x0), e.1.max(x1));
                }
                last = Some((keep, col, k));
            }
            _ => {
                out.insert(col, (x0, x1));
                last = Some((col, col, key));
            }
        }
    }
    out
}

/// Dựng lại các dòng của một trang từ mẩu chữ (không dựa vào bảng của ODL): mỗi mã SIMA (10 số, trong cột SIMA) là
/// dòng chữ **đầu** của một hàng (ô canh trên; riêng dấu ○△× canh giữa hàng), nên hàng i gồm mọi mẩu chữ có top trong
/// (top SIMA kế + 3, top SIMA i + 3]; cột theo toạ độ x của header. Dùng cho 修正リスト 「差分のみ」 và trang mà ODL
/// ghép dòng dữ liệu vào header / lệch dòng (36w_A_ラフ戻し_修正リスト_1013 trang 4, 6 — 2026-11-17).
fn chunk_rows(chunks: &[Chunk], cols: &BTreeMap<i64, (f64, f64)>, sima_col: i64, table_top: f64, bottom: f64) -> Vec<BTreeMap<i64, String>> {
    let Some(&(sx0, sx1)) = cols.get(&sima_col) else { return Vec::new() };
    let center = |c: &Chunk| (c.x0 + c.x1) / 2.0;
    let mut anchors: Vec<f64> = chunks
        .iter()
        .filter(|c| c.top < table_top + 1.0 && c.top > bottom && center(c) >= sx0 && center(c) < sx1 && SIMA_RE.is_match(&code(&c.text)))
        .map(|c| c.top)
        .collect();
    anchors.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    anchors.dedup_by(|a, b| (*a - *b).abs() <= 2.5);
    let mut out = Vec::new();
    for (i, top) in anchors.iter().enumerate() {
        let hi = top + 3.0;
        let lo = anchors.get(i + 1).map(|n| n + 3.0).unwrap_or(bottom);
        let mut row: BTreeMap<i64, String> = BTreeMap::new();
        for (col, (x0, x1)) in cols {
            let items: Vec<&Chunk> = chunks.iter().filter(|c| c.top > lo && c.top <= hi && center(c) >= *x0 && center(c) < *x1 && !c.text.trim().is_empty()).collect();
            if !items.is_empty() {
                row.insert(*col, chunks_text(items));
            }
        }
        out.push(row);
    }
    out
}

/// Mép dưới vùng dữ liệu: ngay trên dòng chú thích cuối trang (`↑ ○：追加 △：変更 ×：削除 …`).
fn data_bottom(chunks: &[Chunk]) -> f64 {
    chunks.iter().filter(|c| c.top < 120.0 && (c.text.contains("追加") || c.text.contains('↑'))).map(|c| c.top + 2.0).fold(20.0, f64::max)
}

/// `cũ ⇒ mới` của 修正リスト 「差分のみ」: giá trị hiện hành là vế phải; không có ⇒ thì cả ô là giá trị hiện hành.
pub fn split_change(text: &str) -> (String, Option<String>) {
    match text.rsplit_once('⇒') {
        Some((old, new)) => (new.trim().to_string(), Some(old.rsplit('⇒').next().unwrap_or(old).trim().to_string())),
        None => (text.to_string(), None),
    }
}

fn mark_of(text: &str) -> String {
    nfkc(text).chars().find(|c| matches!(c, '○' | '〇' | '◯' | '△' | '×' | '✕' | '☓')).map(|c| match c {
        '〇' | '◯' => '○',
        '✕' | '☓' => '×',
        c => c,
    }).map(String::from).unwrap_or_default()
}

fn push_row(list: &mut ShuseiList, page: i64, raw_fields: &Fields, dept: &(String, String, String, String)) {
    // Ô `cũ ⇒ mới`: dùng giá trị mới, giữ giá trị cũ để đối chiếu khi áp lên List đã lưu (`list_db`).
    let mut fields: Fields = BTreeMap::new();
    let mut old: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in raw_fields {
        let (new, was) = split_change(v);
        if let Some(was) = was {
            old.insert((*k).to_string(), was);
        }
        fields.insert(*k, new);
    }
    let get = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
    let parse_price = |text: &str| {
        PRICE_RE
            .captures(&code(text))
            .map(|m| (m[1].replace(',', "").parse::<i64>().ok(), m.get(2).map(|x| x.as_str().replace(',', "")).unwrap_or_default()))
            .unwrap_or((None, String::new()))
    };
    let (price_ex, price_in_raw) = parse_price(get("price"));
    let old_price_ex = old.get("price").and_then(|p| parse_price(p).0);
    list.rows.push(ShuseiRow {
        index: list.rows.len(),
        page,
        mark: mark_of(raw_fields.get("mark").map(String::as_str).unwrap_or("")),
        grouping_id: code(get("grouping_id")),
        sima: code(get("sima")),
        atsukai: code(get("atsukai")),
        maker: join_wrapped(get("maker")),
        name: join_wrapped(get("name")),
        size: join_wrapped(get("size")),
        price_ex,
        price_in_raw,
        tax_class: code(get("tax_class")),
        hikeisai: code(get("hikeisai")) == "1",
        sales_copy: join_wrapped(get("sales_copy")),
        purchase_cond: join_wrapped(get("purchase_cond")),
        limit_info: join_wrapped(get("limit_info")),
        period_large: code(get("period_large")),
        period_small: code(get("period_small")),
        matome_chirashi: join_wrapped(get("matome_chirashi")),
        matome_kind: code(get("matome_kind")),
        priority: code(get("priority")),
        biko1: join_wrapped(get("biko1")),
        biko2: join_wrapped(get("biko2")),
        side_large: code(get("side_large")),
        side_small: code(get("side_small")),
        dept: dept.0.clone(),
        dept_name: dept.1.clone(),
        division: dept.2.clone(),
        division_name: dept.3.clone(),
        // Gán ở `parse_list` (file) và `main` (nhãn List).
        source_file: String::new(),
        list_tag: String::new(),
        origin: String::new(),
        split: Vec::new(),
        old_price_ex,
        changed: old.keys().cloned().collect(),
    });
}

pub fn parse_value(raw: &Value) -> Result<ShuseiList, String> {
    let mut list = ShuseiList { pages: num(raw, "number of pages"), ..Default::default() };
    let tables: Vec<&Value> = raw.get("kids").and_then(Value::as_array).into_iter().flatten().filter(|k| k.get("type").and_then(Value::as_str) == Some("table")).collect();
    if tables.is_empty() {
        return Err("Không thấy bảng nào trong 修正リスト (ODL không tách được bảng)".into());
    }
    let is_data = |row: &Value| row.get("cells").and_then(Value::as_array).into_iter().flatten().any(|c| SIMA_RE.is_match(&code(&cell_text(c))));
    let bbox_of = |v: &Value, i: usize| v.get("bounding box").and_then(Value::as_array).and_then(|b| b.get(i)).and_then(Value::as_f64);

    // Lượt 1 — khuôn bảng của file: nhãn cột (trang có header sạch), toạ độ x từng cột, mép trên bảng.
    // Nhãn cột và toạ độ x luôn lấy từ **cùng một bảng** (xem `table_cols`).
    let mut file_labels: Option<(BTreeMap<i64, String>, BTreeMap<i64, (f64, f64)>)> = None;
    let mut file_top = 0.0_f64;
    for table in &tables {
        let rows: Vec<&Value> = table.get("rows").and_then(Value::as_array).into_iter().flatten().collect();
        file_top = file_top.max(bbox_of(table, 3).unwrap_or(0.0));
        if file_labels.is_none() {
            let header_rows: Vec<&Value> = rows.iter().copied().take_while(|r| !is_data(r)).collect();
            if !header_rows.is_empty() {
                let found = header_labels(&header_rows);
                if clean_labels(&found) {
                    let cols = table_cols(&rows, &found);
                    file_labels = Some((found, cols));
                }
            }
        }
    }
    let first_head = page_header_text(raw, tables.first().map(|t| num(t, "page number")).unwrap_or(1), file_top);
    read_list_header(&first_head, &mut list.header);
    let diff_only = list.header.diff_only;

    // Lượt 2 — từng trang: bảng của ODL (như trước) hoặc dựng lại từ mẩu chữ.
    let mut labels: Option<(BTreeMap<i64, String>, BTreeMap<i64, (f64, f64)>)> = None;
    for page in 1..=list.pages.max(tables.iter().map(|t| num(t, "page number")).max().unwrap_or(1)) {
        let page_tables: Vec<&&Value> = tables.iter().filter(|t| num(t, "page number") == page).collect();
        let top = page_tables.iter().filter_map(|t| bbox_of(t, 3)).fold(0.0, f64::max);
        let top = if top > 0.0 { top } else { file_top };
        let head = page_header_text(raw, page, top);
        read_list_header(&head, &mut list.header);
        let dept = DEPT_RE
            .captures(&head_dept_part(&head))
            .map(|m| {
                let g = |i: usize| m.get(i).map(|x| x.as_str().to_string()).unwrap_or_default();
                (g(1), g(2), g(3), g(4))
            })
            .unwrap_or_default();

        // Bảng của ODL.
        let mut table_rows: Vec<Fields> = Vec::new();
        let mut table_warnings: Vec<String> = Vec::new();
        let mut broken = page_tables.is_empty();
        for table in &page_tables {
            let rows: Vec<&Value> = table.get("rows").and_then(Value::as_array).into_iter().flatten().collect();
            let header_rows: Vec<&Value> = rows.iter().copied().take_while(|r| !is_data(r)).collect();
            if !header_rows.is_empty() {
                let found = header_labels(&header_rows);
                if clean_labels(&found) {
                    let cols = table_cols(&rows, &found);
                    labels = Some((found, cols));
                } else {
                    // Header lẫn dữ liệu (`0001848950SIMA管理コード`: ODL ghép dòng đầu vào header, 36w_A 1013 trang 4, 6, 7):
                    // giữ nhãn của trang trước / của file, dựng lại trang từ mẩu chữ.
                    broken = true;
                }
            } else {
                // Dòng dữ liệu đầu bị ghép vào header: các dòng sau thường lệch theo.
                broken = true;
            }
            let Some((labels, _)) = labels.as_ref().or(file_labels.as_ref()) else {
                table_warnings.push(format!("Trang {page}: chưa đọc được header cột, bỏ qua bảng"));
                broken = true;
                continue;
            };
            for row in rows.iter().skip(header_rows.len()) {
                let mut fields: Fields = BTreeMap::new();
                for cell in row.get("cells").and_then(Value::as_array).into_iter().flatten() {
                    let col = num(cell, "column number");
                    let label = labels.get(&col).map(String::as_str).unwrap_or("");
                    let label = if label.is_empty() && col == 1 { "mark" } else { label };
                    fields.insert(label_key(label), cell_text(cell));
                }
                let sima = code(&split_change(fields.get("sima").map(String::as_str).unwrap_or("")).0);
                if !SIMA_RE.is_match(&sima) {
                    if fields.values().any(|v| !v.trim().is_empty()) {
                        table_warnings.push(format!("Trang {page}: dòng không có mã SIMA, bỏ qua: {}", shorten(&fields.values().cloned().collect::<Vec<_>>().join(" | "))));
                        broken = true;
                    }
                    continue;
                }
                table_rows.push(fields);
            }
        }

        // Dựng lại từ mẩu chữ.
        let use_labels = labels.as_ref().or(file_labels.as_ref());
        let chunks = page_chunks(raw, page);
        let bottom = data_bottom(&chunks);
        let sima_col = use_labels.and_then(|(l, _)| l.iter().find(|(_, v)| label_key(v) == "sima").map(|(c, _)| *c)).unwrap_or(3);
        let chunk_fields: Vec<Fields> = match use_labels {
            Some((labels, cols)) => chunk_rows(&chunks, cols, sima_col, top, bottom)
                .into_iter()
                .map(|row| {
                    row.into_iter()
                        .map(|(col, text)| {
                            let label = labels.get(&col).map(String::as_str).unwrap_or("");
                            (label_key(if label.is_empty() && col == 1 { "mark" } else { label }), text)
                        })
                        .collect()
                })
                .collect(),
            None => Vec::new(),
        };

        let use_chunks = !chunk_fields.is_empty() && (diff_only || broken || chunk_fields.len() != table_rows.len());
        if use_chunks {
            if diff_only {
                // 「差分のみ」: mỗi dòng có đúng một dấu ○△×; số dấu ở cột đầu khác số dòng đọc được → đọc thiếu.
                let (mx0, mx1) = use_labels.and_then(|(_, c)| c.get(&1).copied()).unwrap_or((0.0, 0.0));
                let marks = chunks.iter().filter(|c| c.top < top && c.top > bottom && (c.x0 + c.x1) / 2.0 >= mx0 && (c.x0 + c.x1) / 2.0 < mx1 && !mark_of(&c.text).is_empty()).count();
                let marked = chunk_fields.iter().filter(|f| !mark_of(f.get("mark").map(String::as_str).unwrap_or("")).is_empty()).count();
                if marks != chunk_fields.len() || marked != chunk_fields.len() {
                    list.warnings.push(format!("Trang {page}: 「差分のみ」 có {marks} dấu ○△× nhưng đọc được {} dòng ({marked} dòng có dấu)", chunk_fields.len()));
                }
            }
            for fields in &chunk_fields {
                push_row(&mut list, page, fields, &dept);
                if !SIMA_RE.is_match(&list.rows.last().map(|r| r.sima.clone()).unwrap_or_default()) {
                    list.warnings.push(format!("Trang {page}: dòng {} không đọc được mã SIMA 10 số", list.rows.len()));
                }
            }
        } else {
            list.warnings.extend(table_warnings);
            for fields in &table_rows {
                push_row(&mut list, page, fields, &dept);
            }
        }
    }
    if list.rows.is_empty() {
        return Err("修正リスト không có dòng nào có mã SIMA 10 số".into());
    }
    Ok(list)
}

fn head_dept_part(head: &str) -> String {
    head.find("部門:").map(|i| head[i..].to_string()).unwrap_or_default()
}

fn read_list_header(head: &str, header: &mut ShuseiHeader) {
    if header.list_title.is_empty() {
        if let Some(m) = ORIKOMI_RE.captures(head) {
            header.list_title = m[0].to_string();
            header.year = m[1].to_string();
            header.week = m[2].to_string();
            let month: u32 = m[3].parse().unwrap_or(0);
            let day: u32 = m[4].parse().unwrap_or(0);
            header.orikomi = format!("{month:02}{day:02}");
        }
    }
    if header.week.is_empty() {
        if let Some(m) = WEEK_RE.captures(head) {
            header.year = m[1].to_string();
            header.week = format!("{}W-{}", &m[2], &m[3]);
            if header.list_title.is_empty() {
                header.list_title = m[0].to_string();
            }
        }
    }
    if header.week_no.is_empty() {
        header.week_no = header.week.chars().take_while(char::is_ascii_digit).collect();
    }
    if head.contains("差分のみ") {
        header.diff_only = true;
    }
    if header.title.is_empty() {
        if let Some(m) = TITLE_RE.captures(head) {
            header.title = m[1].to_string();
        }
    }
    if header.sp_now.is_none() {
        if let Some(m) = SP_RE.captures(head) {
            header.sp_now = m[1].parse().ok();
            header.sp_time = match (m.get(2), m.get(3)) {
                (Some(d), Some(t)) => format!("{} {}", d.as_str(), t.as_str()),
                _ => String::new(),
            };
        }
        header.sp_compare = COMPARE_SP_RE.captures(head).and_then(|m| m[1].parse().ok());
    }
    if header.period_start.is_empty() {
        if let Some(m) = PERIOD_RE.captures(head) {
            header.period_start = m[1].to_string();
            header.period_end = m[2].to_string();
        }
    }
}

/// Header dùng được làm nhãn cột: có đúng ô 「SIMA管理コード」 và 「商品名」 (không lẫn chữ của dòng dữ liệu).
fn clean_labels(labels: &BTreeMap<i64, String>) -> bool {
    let has = |key: &str| labels.values().any(|l| label_key(l) == key);
    has("sima") && has("name")
}

/// Nhãn header (đã NFKC, bỏ khoảng trắng) → khoá trường.
fn label_key(label: &str) -> &'static str {
    match label {
        "mark" => "mark",
        "GroupingID" => "grouping_id",
        "SIMA管理コード" => "sima",
        "扱い" => "atsukai",
        "産地メーカー名" => "maker",
        "商品名" => "name",
        "容量" => "size",
        "税抜価格(税込価格)" => "price",
        "税区分" => "tax_class",
        "非掲載" => "hikeisai",
        "セールスコピー" => "sales_copy",
        "購入条件" => "purchase_cond",
        "限定情報" => "limit_info",
        "販売期間/大型" => "period_large",
        "販売期間/小型" => "period_small",
        "まとめ表示名/チラシ" => "matome_chirashi",
        "まとめ/種別" => "matome_kind",
        "優先順位" => "priority",
        "備考1" => "biko1",
        "備考2" => "biko2",
        "表裏/大型" => "side_large",
        "表裏/小型" => "side_small",
        _ => "",
    }
}

fn shorten(text: &str) -> String {
    let t: String = text.chars().take(80).collect();
    if text.chars().count() > 80 { format!("{t}…") } else { t }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wrapped_text_joins_wide_chars_only() {
        assert_eq!(join_wrapped("ライトツナフレーク か つお油漬"), "ライトツナフレークかつお油漬");
        assert_eq!(join_wrapped("スプーン印 上白糖"), "スプーン印上白糖");
        assert_eq!(join_wrapped("GREEN DAKARA"), "GREEN DAKARA");
        assert_eq!(code("32655 5"), "326555");
    }

    #[test]
    fn header_reads_orikomi_and_sp() {
        let mut h = ShuseiHeader::default();
        read_list_header(&code("今回 ＳＰ：4 (2026/10/20 11:58) 比較 ＳＰ：4 修正リスト 2026年38W-A11／10折込（共通・大型のみ・小型のみ） 期間： 2026/11/10（火） ～ 2026/11/12（木）"), &mut h);
        assert_eq!(h.orikomi, "1110");
        assert_eq!(h.week, "38W-A");
        assert_eq!(h.sp_now, Some(4));
        assert_eq!(h.period_start, "2026/11/10");
    }

    /// Trang ODL tách ô giá thành 2 cột (36w_A 1013 trang 9): toạ độ theo số cột của chính trang đó, 2 cột giá gộp lại.
    #[test]
    fn table_cols_follow_own_numbering_and_merge_split_price() {
        let cell = |col: i64, span: i64, x0: f64, x1: f64, text: &str| json!({"column number": col, "column span": span, "bounding box": [x0, 0.0, x1, 10.0], "kids": [{"content": text}]});
        let header = json!({"cells": [cell(3, 1, 57.3, 100.5, "SIMA管理コード"), cell(6, 1, 150.6, 213.4, "商品名"), cell(8, 2, 246.2, 280.0, "税抜価格(税込価格)"), cell(10, 1, 280.0, 292.2, "税区分"), cell(11, 1, 292.2, 304.7, "非掲載")]});
        let data = json!({"cells": [cell(8, 1, 246.2, 276.6, "178"), cell(9, 1, 276.6, 280.0, "")]});
        let labels = header_labels(&[&header]);
        let cols = table_cols(&[&header, &data], &labels);
        assert_eq!(cols.get(&8), Some(&(246.2, 280.0)));
        assert_eq!(cols.get(&9), None);
        assert_eq!(cols.get(&10), Some(&(280.0, 292.2)));
        assert_eq!(cols.get(&11), Some(&(292.2, 304.7)));
        assert_eq!(label_key(&labels[&11]), "hikeisai");
    }

    #[test]
    fn price_cell() {
        let m = PRICE_RE.captures("1,180(1,274.40)").unwrap();
        assert_eq!(&m[1], "1,180");
        assert_eq!(&m[2], "1,274.40");
    }
}
