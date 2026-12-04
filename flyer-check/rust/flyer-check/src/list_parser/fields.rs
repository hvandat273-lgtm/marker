//! Stage 1 — bóc tách trường nghiệp vụ từ text một trang 販促商品リスト (bản Rust của
//! `list_parser/fields.py`). Mọi trường đều tùy chọn trừ `list_no`/`edaban`/`printed_at`.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::Value;

use crate::normalize::{nfkc, normalize_dept, squeeze_spaces, to_int};
use crate::pystr;
use crate::pytime::PyDateTime;
use crate::pyvalue::object;

pub const TITLE: &str = "販促商品リスト";

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

static ID_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?P<no>\d{4})-(?P<eda>\d{2})\s+(?P<stamp>\d{12})"));
static PATTERN_RE: LazyLock<FancyRegex> =
    LazyLock::new(|| FancyRegex::new(r"\d{4}-\d{2}\s+\d{12}\s*\n\s*(?P<pattern>\d{3,6})(?![\p{L}\p{N}_])").unwrap());
static DEPT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\n(?P<name>[^\n]{1,12}部)\n(?P<code>\d{3})\n(?P<sub>[^\n]*)"));
static PERIOD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(\d{2}/\d{2}\([^)]\)～\d{2}/\d{2}\([^)]\))"));
static UPDATED_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(\d{2}/\d{2}/\d{2} \d{2}:\d{2})(?!:)").unwrap());
static REPORT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"印刷日時:\s*(\d{2}/\d{2}/\d{2} \d{2}:\d{2}:\d{2})"));
static TIMESTAMP_LINE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{2}/\d{2}/\d{2}\s+\d{2}:\d{2}(?::\d{2})?$"));
static PAGE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?P<no>\d+) of (?P<total>\d+)"));
static THEME_RE: LazyLock<Regex> = LazyLock::new(|| re(r"部門テーマ\n(?P<theme>[^\n]*)"));
static DAY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\n(?P<spec>[^\n]{1,24}日目)\n登録ポジ"));
static IMAGE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"登録ポジ：\n(?P<block>(?:[^\n]*\n){0,4})"));
static IMAGE_ID_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(PY_IMAGE_ID).unwrap());
static PRICE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\n(?P<ex>\d[\d,]*)\n\(税込：(?P<inc>[\d,]+)円\)\n(?P<unit>[^\n]*)"));
static GROUP_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\((?P<inc>[\d,]+)円\)\n(?P<group>[①-⑳])店のみ\n(?P<ex>[\d,]+)円"));
static DISCOUNT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"レジにて[\s\S]{0,100}?(?P<pct>[\d.]+)\s*[%％]引"));
/// `メーカー希望小売価格より 30.0%引` (0165-00 ハーゲンダッツ アイス各種, kỳ 1107; người dùng chốt 2026-10-06):
/// giảm theo giá bán lẻ đề xuất của hãng, không có `レジにて`. Chỉ dùng khi không có `レジにて … %引`.
/// Kỳ 1031 (0075-00, cùng sản phẩm) in không có `より`: `メーカー希望小売価格` xuống dòng `30.0%引`.
static MSRP_DISCOUNT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"メーカー希望小売価格\s*(?:より)?\s*(?P<pct>[\d.]+)\s*[%％]引"));
static VALUE_COMBINATION_RE: LazyLock<Regex> = LazyLock::new(|| re(r"値\s*組\s*み\s*有"));
static PERIOD_LINE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\d{2}/\d{2}\([^)]\)[～~]\d{2}/\d{2}\([^)]\)"));
static MULTI_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?P<qty>\d+)\s*(?P<unit>個|コ|本|袋|パック|点|ケース)\s*(?P<ex>[\d,]+)円\s*\(税込：(?P<inc>[\d,]+)円\)")
});
static MULTI_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^複\s*数\s*売\s*価$"));
static STACKED_INC_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\(([\d,]+)(?:円)?\)(?:円)?$"));
static STACKED_EX_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^[\d,]+$"));
static STACKED_QTY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:よりどり)?\s*(\d+)\s*(個|コ|本|袋|パック|点|ケース)$"));
/// Nhãn hàng của bảng 複数売価 mở đầu bằng số lượng: `4個 1パック` → (4, `個 1パック`), `1パック 2人前`, `1切`.
static ROW_LEADING_QTY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d+)\s*(\S.*)$"));
/// Chữ của mẫu List quanh ô giá, không phải nhãn hàng của bảng 複数売価.
const PRICE_FORM_WORDS: [&str; 7] = ["ポイント", "プロパー", "日替", "売価", "複数売価", "差替え価格", "差替えポイント"];
/// Số tiền chiếm trọn một dòng của vùng giá List: `1,380`, `(1,490)`, `(税込:645円)`, `248円` (sau NFKC).
static AMOUNT_LINE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\(?(?:税込:?)?\s*(?:\d{1,3}(?:,\d{3})+|\d{2,})\s*円?\s*\)?\s*円?$"));
/// Số tiền trong ngoặc dính với chữ khác: `(税込1,490)`, `(2,970) 複 数 売 価 差`.
static AMOUNT_PAREN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\((?:税込:?)?\s*(?:\d{1,3}(?:,\d{3})+|\d{2,})\s*円?\)"));
/// Số tiền có `円` dính với chữ khác (`100g当たり215円`); không lấy phần lẻ của số thập phân (`176.86円`).
static AMOUNT_YEN_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?<![\d.,])(?:\d{1,3}(?:,\d{3})+|\d{2,})\s*円").unwrap());
static VARIANT_LINE_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?P<name>.*[ぁ-ゟ゠-ヿ一-鿿].*?)\s+(?:[\d.]+\s*(?:kg|g|ml|l|㎖|cc)\s+)?\d+\s*(?:個|コ|本|袋|パック|点|ケース|枚|食|尾|切|缶|箱|入)$")
});

/// `\b([a-z]{2}\d{4,6})\b` với ranh giới từ theo `\w` của Python (chữ, mọi loại số, `_`).
const PY_IMAGE_ID: &str = r"(?<![\p{L}\p{N}_])([a-z]{2}\d{4,6})(?![\p{L}\p{N}_])";

const FORM_LABELS: [&str; 6] = ["値組み", "値組み有", "対象期間・売出期間", "部門テーマ", "一例として", "販促商品リスト(チラシ)"];

/// `int()` của Python cho chuỗi chữ số (chấp nhận chữ số toàn giác).
pub fn py_int(text: &str) -> Option<i64> {
    let ascii: String = nfkc(pystr::strip(text));
    ascii.parse::<i64>().ok()
}

/// Các trường đã bóc từ một trang.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    pub list_no: String,
    pub edaban: i64,
    pub printed_at: Option<PyDateTime>,
    pub store_pattern_no: Option<String>,
    pub dept_name: Option<String>,
    pub dept_code: Option<String>,
    pub dept_sub: Option<String>,
    pub period: Option<String>,
    pub updated_at: Option<PyDateTime>,
    pub report_printed_at: Option<PyDateTime>,
    pub page_no: Option<i64>,
    pub page_total: Option<i64>,
    pub dept_theme: Option<String>,
    pub day_spec: Option<String>,
    pub image_ids: Option<Vec<String>>,
    pub maker_or_origin: String,
    pub name: String,
    pub days: BTreeSet<i64>,
    pub price_ex: Option<Option<i64>>,
    pub price_in: Option<Option<i64>>,
    pub unit: Option<String>,
    pub group_price: Option<Value>,
    pub discount_pct: Option<f64>,
    pub value_combination: bool,
    pub multi_prices: Option<Vec<(i64, i64, i64)>>,
    pub multi_price_units: Option<Vec<String>>,
    pub variant_names: Option<Vec<String>>,
}

fn lines_nfkc_strip(text: &str) -> Vec<String> {
    pystr::splitlines(text).into_iter().map(|line| pystr::strip(&nfkc(line)).to_string()).collect()
}

/// Dòng của bảng giá nhóm cửa hàng (`①店のみ`, `■店のみ`, `①Ａ`): xét trên chữ gốc vì NFKC đổi `①` thành `1`.
fn is_group_row(raw_line: &str) -> bool {
    raw_line.contains("店のみ") || raw_line.chars().any(|ch| ('①'..='⑳').contains(&ch))
}

/// Ô `円` của cột đơn vị bên phải bảng 複数売価 mà ODL đặt ngay trước nhãn `複 数 売 価` (1114 0248-00 天然水:
/// `(645) / (1,188) / 円 / 円 / 複 数 売 価`). Trả vị trí dòng ngay trước các ô đó và số ô.
fn skip_yen_cells(lines: &[String], mut pos: i64) -> (i64, usize) {
    let mut cells = 0;
    while pos >= 0 && lines[pos as usize] == "円" {
        cells += 1;
        pos -= 1;
    }
    (pos, cells)
}

/// Nhãn hàng (cột đầu) của `count` dòng bảng 複数売価: đúng `count` dòng ngay trước cột giá chưa thuế, dòng cuối ở
/// `pos`. Nhãn chỉ để hiển thị nên giữ nguyên chữ List: số lượng đầu nhãn tách riêng (`4個 1パック` → 4,
/// `個 1パック`); nhãn không mở đầu bằng số (`S 1パック`, tên biến thể `… 5kg 1袋`) → số lượng 0 và cả nhãn.
/// None khi một dòng không giống nhãn hàng (số tiền, chữ mẫu List, một ký tự lẻ như `り`, dòng giá nhóm `①店のみ`).
fn table_row_labels(lines: &[String], raw: &[String], pos: i64, count: usize) -> Option<Vec<(i64, String)>> {
    let first = pos + 1 - count as i64;
    if count == 0 || first < 0 {
        return None;
    }
    let mut rows = Vec::with_capacity(count);
    for index in first as usize..=pos as usize {
        let label = squeeze_spaces(&lines[index]);
        let compact: String = label.chars().filter(|ch| !ch.is_whitespace()).collect();
        if compact.chars().count() < 2
            || STACKED_EX_RE.is_match(&label)
            || STACKED_INC_RE.is_match(&label)
            || PRICE_FORM_WORDS.contains(&compact.as_str())
            || raw.get(index).is_none_or(|line| is_group_row(line))
        {
            return None;
        }
        rows.push(match ROW_LEADING_QTY_RE.captures(&label) {
            Some(captures) => (py_int(&captures[1]).unwrap_or(0), captures[2].to_string()),
            None => (0, label.clone()),
        });
    }
    Some(rows)
}

/// Bảng 複数売価 xếp dọc: `1パック / 2パック / 399 / 780 / (430) / (842) / 複 数 売 価`.
///
/// Giá lấy từ hai cột số (gồm thuế `(…)` ngay trước nhãn, chưa thuế ngay trước đó, cùng số dòng). Nhãn hàng ở dạng
/// `N単位` gọn thì lấy như cũ; nhãn khác (`4個 1パック`, `1人前 1パック`, `S 1パック`, `1切`, tên biến thể) không
/// được làm rơi giá (kỳ 1114 0073-01 / 0092-01 bị coi là List không có giá). Hàng của bảng giá nhóm cửa hàng
/// (`①店のみ`) không bao giờ là bậc 複数売価: giá nhóm có luật riêng (①Ａ/②Ａ/③Ａ). Cờ thứ ba: bảng chỉ đọc được nhờ
/// cách đọc mới (nhãn bậc dạng khác, cột `円`), trước kỳ sửa 2026-10-11 bị bỏ cả bảng.
fn stacked_multi_table(text: &str) -> (Vec<(i64, i64, i64)>, Vec<String>, bool) {
    let raw: Vec<String> = pystr::splitlines(text).into_iter().map(|line| pystr::strip(line).to_string()).collect();
    let lines = lines_nfkc_strip(text);
    let Some(label_index) = lines.iter().position(|line| MULTI_LABEL_RE.is_match(line)) else {
        return (Vec::new(), Vec::new(), false);
    };
    let (mut pos, yen_cells) = skip_yen_cells(&lines, label_index as i64 - 1);
    let mut inc_rev = Vec::new();
    while pos >= 0 {
        let Some(captures) = STACKED_INC_RE.captures(&lines[pos as usize]) else { break };
        inc_rev.push(to_int(Some(&captures[1])).unwrap_or(0));
        pos -= 1;
    }
    // Ô `円` chỉ thuộc bảng khi mỗi dòng giá có đúng một ô.
    if inc_rev.is_empty() || (yen_cells > 0 && yen_cells != inc_rev.len()) {
        return (Vec::new(), Vec::new(), false);
    }
    let inc_values: Vec<i64> = inc_rev.into_iter().rev().collect();
    let mut ex_rev = Vec::new();
    while pos >= 0 && ex_rev.len() < inc_values.len() {
        if !STACKED_EX_RE.is_match(&lines[pos as usize]) {
            break;
        }
        ex_rev.push(to_int(Some(&lines[pos as usize])).unwrap_or(0));
        pos -= 1;
    }
    let ex_values: Vec<i64> = ex_rev.into_iter().rev().collect();
    if ex_values.len() != inc_values.len() {
        return (Vec::new(), Vec::new(), false);
    }
    let first_row = (pos + 1 - inc_values.len() as i64).max(0);
    if (first_row..=pos).any(|index| raw.get(index as usize).is_some_and(|line| is_group_row(line))) {
        return (Vec::new(), Vec::new(), false);
    }
    let start = (pos - 12).max(0) as usize;
    let end = (pos + 1).max(0) as usize;
    let mut quantities: Vec<(i64, String)> = Vec::new();
    for line in &lines[start.min(lines.len())..end.min(lines.len())] {
        if let Some(captures) = STACKED_QTY_RE.captures(line) {
            quantities.push((py_int(&captures[1]).unwrap_or(0), captures[2].to_string()));
        }
    }
    if quantities.len() < inc_values.len() {
        let Some(rows) = table_row_labels(&lines, &raw, pos, inc_values.len()) else {
            return (Vec::new(), Vec::new(), false);
        };
        let prices = rows.iter().zip(ex_values.iter().zip(&inc_values)).map(|((quantity, _), (ex, inc))| (*quantity, *ex, *inc)).collect();
        return (prices, rows.into_iter().map(|(_, unit)| unit).collect(), true);
    }
    let quantities = quantities[quantities.len() - inc_values.len()..].to_vec();
    let prices = quantities
        .iter()
        .zip(ex_values.iter().zip(&inc_values))
        .map(|((quantity, _), (ex, inc))| (*quantity, *ex, *inc))
        .collect();
    (prices, quantities.into_iter().map(|(_, unit)| unit).collect(), yen_cells > 0)
}

/// Bảng 複数売価 xếp dọc (giá + nhãn bậc), bỏ cờ dạng bảng.
#[cfg(test)]
fn stacked_multi_prices(text: &str) -> (Vec<(i64, i64, i64)>, Vec<String>) {
    let (prices, units, _) = stacked_multi_table(text);
    (prices, units)
}

/// Vùng giá của trang List có số tiền: trang có nhãn 複数売価 (tìm kiếm, chấp nhận dính chữ `複 数 売 価 差`) và
/// giữa ô 売価 (chữ dọc `売`/`価`) với chữ 差替え có một số tiền (`1,380`, `(1,490)`, `(税込1,490)`, `248円`,
/// `100g当たり215円`). Bảng 複数売価 dạng mới, chữ dính, thứ tự chữ ODL khác (nhãn đứng trước cột số) đều nằm trong
/// vùng này. Dùng để không cho ⑤ im lặng khi bản ghi không mang giá nào dù trang List có in.
pub fn price_area_has_amounts(text: &str) -> bool {
    let compact: Vec<String> = lines_nfkc_strip(text).iter().map(|line| line.chars().filter(|ch| !ch.is_whitespace()).collect()).collect();
    if !compact.iter().any(|line| line.contains("複数売価")) {
        return false;
    }
    let at = |index: usize, value: &str| compact.get(index).is_some_and(|line| line == value);
    let Some(start) = (0..compact.len()).find(|&i| at(i, "売価") || (at(i, "売") && at(i + 1, "価"))) else {
        return false;
    };
    // Chữ 差替え dọc (`差`/`替`/`え`), kể cả khi `差` dính vào dòng nhãn 複数売価 phía trước.
    let end = (start..compact.len())
        .find(|&i| compact[i].starts_with("差替え") || (compact[i].ends_with('差') && at(i + 1, "替") && at(i + 2, "え")))
        .unwrap_or(compact.len().saturating_sub(1));
    compact[start..=end.min(compact.len().saturating_sub(1))].iter().any(|line| {
        AMOUNT_LINE_RE.is_match(line) || AMOUNT_PAREN_RE.is_match(line) || AMOUNT_YEN_RE.is_match(line).unwrap_or(false)
    })
}

/// Tên biến thể đứng ngay trước cột giá của bảng 複数売価 xếp dọc.
fn stacked_variant_names(text: &str) -> Vec<String> {
    let lines = lines_nfkc_strip(text);
    let Some(label_index) = lines.iter().position(|line| MULTI_LABEL_RE.is_match(line)) else {
        return Vec::new();
    };
    let mut pos = label_index as i64 - 1;
    let mut count = 0i64;
    while pos >= 0 && STACKED_INC_RE.is_match(&lines[pos as usize]) {
        count += 1;
        pos -= 1;
    }
    let mut ex_count = 0;
    while pos >= 0 && ex_count < count && STACKED_EX_RE.is_match(&lines[pos as usize]) {
        ex_count += 1;
        pos -= 1;
    }
    if count == 0 || ex_count != count || pos + 1 < count {
        return Vec::new();
    }
    let mut names = Vec::new();
    for line in &lines[(pos - count + 1) as usize..(pos + 1) as usize] {
        let squeezed = squeeze_spaces(line);
        let Some(captures) = VARIANT_LINE_RE.captures(&squeezed) else {
            return Vec::new();
        };
        names.push(pystr::strip(&captures["name"]).to_string());
    }
    names
}

/// '202607081800' → datetime. Đây là mốc so sánh phiên bản của Stage 2.
fn parse_stamp(stamp: &str) -> Option<PyDateTime> {
    PyDateTime::strptime(&nfkc(stamp), "%Y%m%d%H%M")
}

fn parse_short_dt(text: &str, with_seconds: bool) -> Option<PyDateTime> {
    let fmt = if with_seconds { "%y/%m/%d %H:%M:%S" } else { "%y/%m/%d %H:%M" };
    PyDateTime::strptime(text, fmt)
}

/// Tên sản phẩm nằm ngay sau tiêu đề, có thể nhiều dòng.
fn extract_name(text: &str) -> String {
    let Some((_, rest)) = text.split_once(TITLE) else { return String::new() };
    let mut parts: Vec<String> = Vec::new();
    for line in pystr::splitlines(rest) {
        let mut stripped = pystr::strip(line).to_string();
        if stripped.is_empty() {
            if !parts.is_empty() {
                break;
            }
            continue;
        }
        if let Some(after) = stripped.strip_prefix("(チラシ)") {
            stripped = pystr::strip(after).to_string();
            if stripped.is_empty() {
                continue;
            }
        }
        if stripped == "更新されてません"
            || stripped == "日 程 変 更"
            || UPDATED_RE.find(&stripped).ok().flatten().is_some_and(|m| m.start() == 0)
            || TIMESTAMP_LINE_RE.is_match(&stripped)
        {
            break;
        }
        if stripped.starts_with('＜') || stripped.contains("商提リスト") {
            break;
        }
        if ID_RE.find(&stripped).is_some_and(|m| m.start() == 0) {
            break;
        }
        parts.push(stripped);
        if parts.len() >= 3 {
            break;
        }
    }
    squeeze_spaces(&parts.join(" "))
}

/// '1,2日目' → {1, 2}. Trống → set rỗng ⇒ 🟡 cần xác nhận.
pub fn extract_days(day_spec: &str) -> BTreeSet<i64> {
    if day_spec.is_empty() {
        return BTreeSet::new();
    }
    let normalized = nfkc(day_spec);
    let body = normalized.split("日目").next().unwrap_or("");
    body.chars().filter(|ch| pystr::isdecimal(*ch)).filter_map(|ch| py_int(&ch.to_string())).collect()
}

/// Suy mặt tờ rơi từ 日付. None khi không đủ tín hiệu.
pub fn face_from_days(days: &BTreeSet<i64>) -> Option<&'static str> {
    if days.is_empty() {
        return None;
    }
    let has_a = days.contains(&1) || days.contains(&2);
    let has_b = days.contains(&3) || days.contains(&4);
    match (has_a, has_b) {
        (true, true) => Some("AB"),
        (true, false) => Some("A"),
        (false, true) => Some("B"),
        _ => None,
    }
}

/// Tín hiệu phụ từ 部門テーマ.
pub fn face_from_theme(theme: &str) -> Option<&'static str> {
    if theme.is_empty() {
        None
    } else if theme.contains("土日") {
        Some("A")
    } else if theme.contains("月火") {
        Some("B")
    } else {
        None
    }
}

/// Nhãn cột của bảng giá (`■店のみ`, `①店のみ`) mà ODL có thể đặt giữa ô メーカー・産地 và dòng ngày.
static STORE_ONLY_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^[■□◆●①-⑳Ａ-ＺA-Z]店のみ$"));

/// Ô メーカー・産地 nằm ngay trên tên sản phẩm, định vị bằng dòng `対象期間・売出期間`.
///
/// Thứ tự chữ ODL có thể chen giữa ô đó và dòng ngày (người dùng chốt 2026-10-09, kỳ 1114 0009-00 ネスレ日本 bị
/// đọc thành `■店のみ`, kỳ 1031 0029-03 thành `内容`): nhãn `■店のみ` của bảng giá, và ô 変更内容 gồm dòng mô tả
/// thay đổi + `変更` + `内容`. Bỏ qua các dòng đó rồi mới lấy ô hãng.
fn extract_maker_or_origin(text: &str, fields: &Fields) -> String {
    let lines: Vec<&str> = pystr::splitlines(text).into_iter().map(pystr::strip).collect();
    let Some(anchor) = lines.iter().position(|line| PERIOD_LINE_RE.is_match(line)) else {
        return String::new();
    };
    let mut blocked: Vec<String> = [&fields.dept_name, &fields.dept_code, &fields.dept_sub]
        .iter()
        .map(|value| pystr::strip(value.as_deref().unwrap_or("")).to_string())
        .collect();
    blocked.retain(|value| !value.is_empty());
    let mut index = anchor;
    while index > 0 {
        index -= 1;
        let value = lines[index];
        if value.is_empty() || STORE_ONLY_LABEL_RE.is_match(value) {
            continue;
        }
        if value == "内容" && index >= 2 && lines[index - 1] == "変更" {
            index -= 2;
            continue;
        }
        if FORM_LABELS.contains(&value) || blocked.iter().any(|b| b == value) {
            return String::new();
        }
        return value.to_string();
    }
    String::new()
}

#[cfg(test)]
mod maker_tests {
    use super::*;

    fn maker(text: &str) -> String {
        parse_fields(text).unwrap().maker_or_origin
    }

    /// 1114号YO202610051200.pdf trang 75 (0009-00 キットカット): nhãn `■店のみ` nằm giữa ô hãng và dòng ngày.
    #[test]
    fn store_only_label_is_not_the_maker() {
        let text = "0009-00 202610042359\n6524\n１１／１４号土曜セール食\n加工食品部\n514\n菓子\nネスレ日本\n■店のみ\n11/14(土)～11/17(火)\n対象期間・売出期間\n";
        assert_eq!(maker(text), "ネスレ日本");
        // Không có ô hãng: nhãn bỏ qua, gặp DPT thì dừng.
        let none = "0010-00 202610042359\n6524\n加工食品部\n514\n菓子\n■店のみ\n11/14(土)～11/17(火)\n";
        assert_eq!(maker(none), "");
    }

    /// 1031 0029-03 (北海道加工): ô 変更内容 (mô tả + `変更` + `内容`) nằm giữa ô hãng và dòng ngày.
    #[test]
    fn change_box_is_not_the_maker() {
        let text = "0029-03 202610011200\n6460\n鮮魚部\n575\n生食加工品\n北海道加工\n日替、限定数変更\n変更\n内容\n10/31(土)～11/03(火)\n";
        assert_eq!(maker(text), "北海道加工");
        let none = "0114-04 202610011200\n6460\n惣菜部\n583\n温惣菜\n日程変更\n変更\n内容\n10/31(土)～11/03(火)\n";
        assert_eq!(maker(none), "");
        // Trang thường giữ nguyên.
        let plain = "0331-00 202610011200\n6460\n精肉部\n553\n鶏肉\n国産\n10/31(土)～11/03(火)\n";
        assert_eq!(maker(plain), "国産");
    }
}

/// Bóc mọi trường nghiệp vụ của một trang. None khi trang không mang mã 商提リスト№.
pub fn parse_fields(text: &str) -> Option<Fields> {
    let ident = ID_RE.captures(text)?;
    let mut out = Fields {
        list_no: ident["no"].to_string(),
        edaban: py_int(&ident["eda"])?,
        printed_at: parse_stamp(&ident["stamp"]),
        ..Default::default()
    };
    if out.printed_at.is_none() {
        return None;
    }
    if let Ok(Some(m)) = PATTERN_RE.captures(text) {
        out.store_pattern_no = Some(m.name("pattern").unwrap().as_str().to_string());
    }
    if let Some(m) = DEPT_RE.captures(text) {
        out.dept_name = Some(normalize_dept(&m["name"]));
        out.dept_code = Some(m["code"].to_string());
        out.dept_sub = Some(pystr::strip(&m["sub"]).to_string());
    }
    if let Some(m) = PERIOD_RE.captures(text) {
        out.period = Some(m[1].to_string());
    }
    if let Ok(Some(m)) = UPDATED_RE.captures(text) {
        out.updated_at = parse_short_dt(m.get(1).unwrap().as_str(), false);
    }
    if let Some(m) = REPORT_RE.captures(text) {
        out.report_printed_at = parse_short_dt(&m[1], true);
    }
    if let Some(m) = PAGE_RE.captures(text) {
        out.page_no = py_int(&m["no"]);
        out.page_total = py_int(&m["total"]);
    }
    if let Some(m) = THEME_RE.captures(text) {
        out.dept_theme = Some(pystr::strip(&m["theme"]).to_string());
    }
    if let Some(m) = DAY_RE.captures(text) {
        out.day_spec = Some(pystr::strip(&m["spec"]).to_string());
    }
    if let Some(m) = IMAGE_RE.captures(text) {
        let block = m["block"].to_string();
        out.image_ids = Some(
            IMAGE_ID_RE.captures_iter(&block).filter_map(Result::ok).map(|c| c.get(1).unwrap().as_str().to_string()).collect(),
        );
    }
    out.maker_or_origin = extract_maker_or_origin(text, &out);
    out.name = extract_name(text);
    out.days = extract_days(out.day_spec.as_deref().unwrap_or(""));
    if let Some(m) = PRICE_RE.captures(text) {
        out.price_ex = Some(to_int(Some(&m["ex"])));
        out.price_in = Some(to_int(Some(&m["inc"])));
        out.unit = Some(pystr::strip(&m["unit"]).to_string());
    }
    if let Some(m) = GROUP_RE.captures(text) {
        let int_value = |v: Option<i64>| v.map(Value::from).unwrap_or(Value::Null);
        out.group_price = Some(object([
            ("group", Value::from(m["group"].to_string())),
            ("ex", int_value(to_int(Some(&m["ex"])))),
            ("in", int_value(to_int(Some(&m["inc"])))),
        ]));
    }
    if let Some(m) = DISCOUNT_RE.captures(text).or_else(|| MSRP_DISCOUNT_RE.captures(text)) {
        out.discount_pct = m["pct"].parse::<f64>().ok();
    }
    out.value_combination = VALUE_COMBINATION_RE.is_match(text);

    let mut multi: Vec<(i64, i64, i64)> = Vec::new();
    let mut multi_units: Vec<String> = Vec::new();
    for m in MULTI_RE.captures_iter(text) {
        multi.push((py_int(&m["qty"]).unwrap_or(0), to_int(Some(&m["ex"])).unwrap_or(0), to_int(Some(&m["inc"])).unwrap_or(0)));
        multi_units.push(m["unit"].to_string());
    }
    if multi.is_empty() {
        let (stacked, units, _new_form) = stacked_multi_table(text);
        multi = stacked;
        multi_units = units;
    }
    // 売価 đơn của ô 売価 khác mọi bậc của bảng 複数売価 (1031 0342-00 とまと: 1コ 148円 + 3コ 398円; 1010 0258-00
    // 早生ふじりんご: 1コ 178円 + よりどり3コ 498円): tờ rơi phải in mọi giá List nên giữ nó làm bậc đầu, không để bảng
    // che mất (người dùng nhắc 2026-10-12: "2 giá tùy thuộc 1コ hoặc 3コ"). Áp cho mọi dạng bảng.
    if let (Some(Some(ex)), Some(Some(inc)), false) = (out.price_ex, out.price_in, multi.is_empty()) {
        if !multi.iter().any(|(_, e, i)| (*e, *i) == (ex, inc)) {
            let unit = squeeze_spaces(&nfkc(out.unit.as_deref().unwrap_or("")));
            let (quantity, unit) = match ROW_LEADING_QTY_RE.captures(&unit) {
                Some(captures) => (py_int(&captures[1]).unwrap_or(0), captures[2].to_string()),
                None if unit.is_empty() => (0, "売価".to_string()),
                None => (0, unit.clone()),
            };
            multi.insert(0, (quantity, ex, inc));
            multi_units.insert(0, unit);
        }
    }
    if !multi.is_empty() {
        out.multi_prices = Some(multi);
        out.multi_price_units = Some(multi_units);
    }
    let variants = stacked_variant_names(text);
    if !variants.is_empty() {
        out.variant_names = Some(variants);
    }
    Some(out)
}

/// Cụm chữ đứng trước `N%引` trong nhãn giá giảm: đúng như List ghi (`レジにて` hoặc `メーカー希望小売価格より`).
pub fn discount_prefix(raw_text: &str) -> &'static str {
    if !DISCOUNT_RE.is_match(raw_text) && MSRP_DISCOUNT_RE.is_match(raw_text) {
        "メーカー希望小売価格より"
    } else {
        "レジにて"
    }
}

#[cfg(test)]
mod discount_tests {
    use super::*;

    /// Đoạn chữ thật của 0165-00 ハーゲンダッツ アイス各種 (1107号YO202609291400.pdf trang 12).
    const HAAGEN: &str = "0165-00 202609291200\n6510\nアイス各種\nメーカー希望小売価格\nより\n30.0%引\n複 数 売 価\n";

    #[test]
    fn msrp_discount_is_parsed_with_its_own_wording() {
        let fields = parse_fields(HAAGEN).unwrap();
        assert_eq!(fields.discount_pct, Some(30.0));
        assert_eq!(discount_prefix(HAAGEN), "メーカー希望小売価格より");
        // Kỳ 1031 (0075-00): không có `より`.
        let no_yori = "0075-00 202609202359\n6460\nアイス各種\nメーカー希望小売価格\n30.0%引\n複 数 売 価\n";
        assert_eq!(parse_fields(no_yori).unwrap().discount_pct, Some(30.0));
        assert_eq!(discount_prefix(no_yori), "メーカー希望小売価格より");
    }

    /// `レジにて … %引` vẫn ưu tiên (trang List nào cũng in nhãn ô `メーカー希望小売価格`).
    #[test]
    fn register_discount_keeps_priority() {
        let text = "0163-00 202609281800\nミツカン 鍋つゆ\nメーカー希望小売価格\nレジにて\n20%引\n";
        let fields = parse_fields(text).unwrap();
        assert_eq!(fields.discount_pct, Some(20.0));
        assert_eq!(discount_prefix(text), "レジにて");
        // Chỉ có nhãn ô, không có số giảm → không có giảm giá.
        let plain = "0006-00 202609281200\n大葉香る!五目天重\nメーカー希望小売価格\nポイント\n";
        assert_eq!(parse_fields(plain).unwrap().discount_pct, None);
    }
}

#[cfg(test)]
mod multi_price_tests {
    use super::*;

    fn multi(text: &str) -> (Vec<(i64, i64, i64)>, Vec<String>) {
        stacked_multi_prices(text)
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    /// Khung ô giá của trang List quanh bảng: `ポイント / 売 / 価 / 日 / 替 / り` … `複 数 売 価 / 差 / 替 / え`.
    fn page(body: &str) -> String {
        format!("0073-01 202610042359\n6524\nポイント\n売\n価\n日\n替\nり\n{body}\n複 数 売 価\n差\n替\nえ\n価\n格\n")
    }

    /// 1031号YO202609291800.pdf trang 8 (0342-00 とまと): ô 売価 `148 (税込：159円) 1コ` + bảng gọn `３コ 398 (429)円`
    /// → tờ rơi phải có cả giá 1コ lẫn 3コ (người dùng nhắc 2026-10-12: "2 giá tùy thuộc 1コ hoặc 3コ").
    #[test]
    fn single_price_is_kept_as_first_tier_of_compact_table() {
        let tomato = page("148\n(税込：159円)\n1コ\n円\n３コ\n398\n(429)円");
        let fields = parse_fields(&tomato).unwrap();
        assert_eq!(fields.multi_prices, Some(vec![(1, 148, 159), (3, 398, 429)]));
        assert_eq!(fields.multi_price_units, Some(strings(&["コ", "コ"])));
    }

    /// 1114号YO202610051200.pdf trang 44 (0073-01 北海道いももち): nhãn hàng toàn giác `４個　１パック`.
    #[test]
    fn row_labels_with_pack_suffix_keep_prices() {
        let imomochi = page("４個　１パック\n２個　１パック\n430\n220\n(464)\n(237)");
        assert_eq!(multi(&imomochi), (vec![(4, 430, 464), (2, 220, 237)], strings(&["個 1パック", "個 1パック"])));
        // Trang 50 (0092-01 北海極み握り): ô 売価 chỉ in `1パック`, bảng có hai bậc `N人前 1パック`.
        let gokumi = page("1パック\n１人前　１パック\n２人前　１パック\n1,380\n2,750\n(1,490)\n(2,970)");
        let fields = parse_fields(&gokumi).unwrap();
        assert_eq!(fields.multi_prices, Some(vec![(1, 1380, 1490), (2, 2750, 2970)]));
        assert_eq!(fields.multi_price_units, Some(strings(&["人前 1パック", "人前 1パック"])));
        assert!(fields.price_ex.is_none());
        // 1031 0126-01: số lượng đứng sau.
        let reversed = page("1パック\n1パック 1人前\n1パック 2人前\n1,380\n2,750\n(1,490)\n(2,970)");
        assert_eq!(multi(&reversed), (vec![(1, 1380, 1490), (1, 2750, 2970)], strings(&["パック 1人前", "パック 2人前"])));
    }

    /// Nhãn không mở đầu bằng số: cỡ S/L (1003 0112-00), tên biến thể (1114 0033-01), đơn vị `切` (1114 0260-00).
    #[test]
    fn size_variant_and_slice_rows() {
        let sizes = page("S 1パック\nL 1パック\n399\n780\n(430)\n(842)");
        assert_eq!(multi(&sizes), (vec![(0, 399, 430), (0, 780, 842)], strings(&["S 1パック", "L 1パック"])));
        let rice = page("1袋\n令和8年産 あたたか 新潟コシヒカリ 5kg 1袋\n令和8年産 あたたか 無洗米新潟コシヒカリ 5kg 1袋\n3,198\n3,348\n(3,453)\n(3,615)");
        assert_eq!(multi(&rice).0, vec![(0, 3198, 3453), (0, 3348, 3615)]);
        assert_eq!(multi(&rice).1[1], "令和8年産 あたたか 無洗米新潟コシヒカリ 5kg 1袋");
        let slices = page("1切\n7切\n158\n1,000\n(170)\n(1,080)");
        assert_eq!(multi(&slices), (vec![(1, 158, 170), (7, 1000, 1080)], strings(&["切", "切"])));
    }

    /// 1114号YO202610071400.pdf trang 11 (0248-00 天然水): cột `円` bên phải bảng, ODL đặt ngay trước nhãn.
    #[test]
    fn yen_column_after_tax_included_prices() {
        let water = "0248-00 202610071200\n6524\nポイント\n売\n価\n598\n(税込：645円)\n1箱\n円\n1ケース\n2ケース\n598\n1,100\n(645)\n(1,188)\n円\n円\n複 数 売 価\n差\n替\nえ\n";
        let fields = parse_fields(water).unwrap();
        assert_eq!(fields.multi_prices, Some(vec![(1, 598, 645), (2, 1100, 1188)]));
        assert_eq!(fields.price_ex, Some(Some(598)));
        // Số ô `円` khác số dòng giá: không đoán, nhưng vùng giá vẫn có số tiền.
        let odd = page("1ケース\n2ケース\n598\n1,100\n(645)\n(1,188)\n円");
        assert!(multi(&odd).0.is_empty());
        assert!(price_area_has_amounts(&odd));
    }

    /// 売価 đơn khác mọi bậc của bảng xếp dọc thành bậc đầu (Q3); trùng bậc (天然水 598) thì không lặp.
    #[test]
    fn single_price_beside_a_stacked_table_is_a_tier() {
        let apple = "0258-00 202609021800\n6510\nポイント\n売\n価\n日\n替\nり\n178\n(税込：192円)\n1コ\n円\n早生ふじりんご　よりどり３コ\n秋映りんご　よりどり３コ\n498\n498\n(537)\n(537)\n円\n円\n複 数 売 価\n差\n";
        let fields = parse_fields(apple).unwrap();
        assert_eq!(fields.multi_prices, Some(vec![(1, 178, 192), (0, 498, 537), (0, 498, 537)]));
        assert_eq!(fields.multi_price_units, Some(strings(&["コ", "早生ふじりんご よりどり3コ", "秋映りんご よりどり3コ"])));
        assert_eq!(fields.price_ex, Some(Some(178)));
    }

    /// Dạng đã đọc được trước đây giữ nguyên kết quả.
    #[test]
    fn compact_quantity_rows_unchanged() {
        let plain = page("1パック\n2パック\n399\n780\n(430)\n(842)");
        assert_eq!(multi(&plain), (vec![(1, 399, 430), (2, 780, 842)], strings(&["パック", "パック"])));
        let water = page("よりどり2ケース\n1ケース\n2ケース\n598\n1,100\n(645)\n(1,188)");
        assert_eq!(multi(&water).0, vec![(1, 598, 645), (2, 1100, 1188)]);
        let apple = "(税込:150円)\n1コ\n円\n3コ\n399\n(430)\n複 数 売 価\n";
        assert_eq!(multi(apple), (vec![(3, 399, 430)], strings(&["コ"])));
    }

    /// Bảng giá nhóm cửa hàng không bao giờ thành 複数売価, kể cả khi in số không kèm `円` (luật ①Ａ/②Ａ/③Ａ).
    #[test]
    fn store_group_rows_are_never_tiers() {
        let group = page("1コ\n②店のみ\n①店のみ\n248\n258\n(267)\n(278)");
        assert!(multi(&group).0.is_empty());
        assert_eq!(parse_fields(&group).unwrap().multi_prices, None);
        let squares = page("1コ\n■店のみ\n□店のみ\n248\n258\n(267)\n(278)");
        assert!(multi(&squares).0.is_empty());
        let with_yen = page("1コ\n(278円)\n(267円)\n②店のみ\n①店のみ\n248円\n258円");
        assert!(multi(&with_yen).0.is_empty());
    }

    /// Không bịa bậc giá: bảng trống, nhãn hàng là chữ mẫu List / ký tự lẻ.
    #[test]
    fn no_table_or_unlabelled_rows() {
        let empty = page("1パック\n円");
        assert!(multi(&empty).0.is_empty());
        assert!(!price_area_has_amounts(&empty));
        let unlabelled = "ポイント\n売\n価\n日\n替\nり\n399\n780\n(430)\n(842)\n複 数 売 価\n差\n替\nえ\n";
        assert!(multi(unlabelled).0.is_empty());
        assert!(price_area_has_amounts(unlabelled));
        let form = "ポイント\n売\n価\nポイント\n399\n(430)\n複 数 売 価\n差\n替\nえ\n";
        assert!(multi(form).0.is_empty());
        assert!(price_area_has_amounts(form));
    }

    /// Bảng dạng mới máy chưa đọc được: vẫn nhận ra vùng giá có số tiền (chặn "List có giá nhưng máy chưa đọc được").
    #[test]
    fn unreadable_new_layouts_still_show_amounts() {
        // Nhãn dính chữ `差`, giá gồm thuế `(税込1,490)`.
        let glued = "ポイント\n売\n価\n日\n替\nり\n1人前 1パック\n2人前 1パック\n1,380\n2,750\n(税込1,490)\n(税込2,970)\n複 数 売 価 差\n替\nえ\n";
        assert!(parse_fields(&format!("0092-01 202610042359\n6524\n{glued}")).unwrap().multi_prices.is_none());
        assert!(price_area_has_amounts(glued));
        // Nhãn 複数売価 đứng trước cột số.
        let label_first = page("1人前 1パック\n2人前 1パック").replace("複 数 売 価\n差", "複 数 売 価\n1,380\n2,750\n(1,490)\n(2,970)\n差");
        assert!(multi(&label_first).0.is_empty());
        assert!(price_area_has_amounts(&label_first));
        // Số tiền dính chữ khác: `100g当たり215円`; số thập phân `176.86円` không tính phần lẻ.
        assert!(price_area_has_amounts(&page("100g当たり215円")));
        assert!(!price_area_has_amounts(&page("1.5円")));
        // Không có ô 売価 hay nhãn 複数売価 thì không xét.
        assert!(!price_area_has_amounts("1,380\n(1,490)\n"));
    }
}
