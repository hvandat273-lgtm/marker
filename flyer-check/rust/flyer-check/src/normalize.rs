//! Chuẩn hóa tiếng Nhật — PLAN Stage 1 (bản Rust của `normalize.py`).
//!
//! Nguyên tắc: luôn giữ **cả bản gốc lẫn bản chuẩn hóa**. Báo cáo in chữ gốc,
//! so khớp chạy trên bản chuẩn hóa.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::pystr;
use crate::pyvalue::{int_or_float, object, py_eq};

/// Khoảng trắng full-width + các ký tự vô hình hay gặp trong PDF chế bản.
const SPACES: &str = "\u{3000}\u{a0}\u{200b}\u{2002}\u{2003}\u{2009}";

static SPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("[{SPACES} \\t]+")).unwrap());
static LABEL_NOISE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("[{SPACES} \\t\\r\\n]+")).unwrap());
static TRAILING_TIMESTAMP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+\d{2}/\d{2}/\d{2}\s+\d{2}:\d{2}(?::\d{2})?\s*$").unwrap());
/// Nhãn `7PF` trong tên sản phẩm của List (`7PF とまと`, `7PFアボカド`, `７ＰＦ`, sau NFKC): đứng riêng,
/// không dính chữ/số Latin phía trước, không dính chữ Latin phía sau (`7PF4種のリーフレタス` vẫn là nhãn).
static NAME_LABEL_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?i)(?<![0-9a-z])7pf(?![a-z])").unwrap());
pub const NAME_BULLETS: &str = "●○◆■□▲△★☆";

const NOT_PRICE_BASIS: &str = r"(?!\s*(?:当たり|あたり|当り))";
static VOLUME_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(&format!(r"(?i)(?P<value>\d+(?:[.,]\d+)?)\s*(?P<unit>ml|m[lℓ]|l|リットル){NOT_PRICE_BASIS}")).unwrap()
});
static MASS_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(&format!(r"(?i)(?P<value>\d+(?:[.,]\d+)?)\s*(?P<unit>kg|g|グラム|キログラム){NOT_PRICE_BASIS}")).unwrap()
});
static PER_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r"(?i)(?P<value>\d+(?:[.,]\d+)?)\s*(?P<unit>kg|g|ml|l)\s*(?:当たり|あたり|当り)").unwrap()
});
static PACKAGE_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r"(?i)(?<![\d.,])(?P<value>\d+(?:[.,]\d+)?)\s*(?P<unit>パック|pack|p|個|本|袋|枚|組)(?=入り?|[\s/・,、]|$)")
        .unwrap()
});

/// 部門 đổi tên: tài liệu nghiệp vụ ghi 農産部, file thật ghi 青果部 (cùng 13 mã).
pub fn dept_alias(name: &str) -> Option<&'static str> {
    match name {
        "農産部" => Some("青果部"),
        _ => None,
    }
}

pub const DEFAULT_PACKAGE_ALIASES: [(&str, &str); 8] = [
    ("p", "pack"),
    ("pack", "pack"),
    ("パック", "pack"),
    ("個", "piece"),
    ("本", "bottle_or_piece"),
    ("袋", "bag"),
    ("枚", "sheet"),
    ("組", "set"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Parsed,
    Unknown,
    Conflict,
}

impl Status {
    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Parsed => "parsed",
            Status::Unknown => "unknown",
            Status::Conflict => "conflict",
        }
    }

    pub fn from_str(value: &str) -> Status {
        match value {
            "parsed" => Status::Parsed,
            "conflict" => Status::Conflict,
            _ => Status::Unknown,
        }
    }
}

/// Giá trị thuộc tính giữ cả nguồn và dạng dùng để đối chiếu.
#[derive(Clone, Debug)]
pub struct CanonicalValue {
    pub raw: String,
    pub canonical: Value,
    pub status: Status,
}

impl CanonicalValue {
    pub fn unknown(raw: &str) -> Self {
        CanonicalValue { raw: raw.to_string(), canonical: Value::Null, status: Status::Unknown }
    }

    pub fn as_dict(&self) -> Value {
        object([
            ("raw", Value::from(self.raw.clone())),
            ("canonical", self.canonical.clone()),
            ("status", Value::from(self.status.as_str())),
        ])
    }

    pub fn from_value(value: &Value) -> Self {
        match value {
            Value::Object(map) => CanonicalValue {
                raw: map.get("raw").and_then(Value::as_str).unwrap_or("").to_string(),
                canonical: map.get("canonical").cloned().unwrap_or(Value::Null),
                status: Status::from_str(map.get("status").and_then(Value::as_str).unwrap_or("unknown")),
            },
            _ => CanonicalValue::unknown(""),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AttributeAliasConfig {
    pub alias_version: String,
    pub package_units: Vec<(String, String)>,
    pub issue: String,
    pub customer: String,
    pub approved_by: String,
    pub approved_at: String,
}

/// Nạp bảng bí danh đơn vị đã duyệt, có version, cho một phạm vi nghiệp vụ.
pub fn load_attribute_aliases(path: Option<&Path>, issue: &str, customer: &str) -> Result<Option<AttributeAliasConfig>, String> {
    let Some(path) = path else { return Ok(None) };
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let payload: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let Value::Object(payload) = payload else {
        return Err("attribute_aliases phải là JSON object".into());
    };
    let field = |name: &str| pystr::strip(payload.get(name).and_then(Value::as_str).unwrap_or("")).to_string();
    let version = field("alias_version");
    let approved_by = field("approved_by");
    let approved_at = field("approved_at");
    if version.is_empty() || approved_by.is_empty() || approved_at.is_empty() {
        return Err("attribute_aliases cần alias_version, approved_by và approved_at".into());
    }
    if crate::pytime::fromisoformat(&approved_at.replace('Z', "+00:00")).is_none() {
        return Err("attribute_aliases.approved_at phải là ISO-8601".into());
    }
    let scope = payload.get("scope").and_then(Value::as_object).cloned().unwrap_or_default();
    let scoped_issue = scope.get("issue").and_then(Value::as_str).unwrap_or("").to_string();
    let scoped_customer = scope.get("customer").and_then(Value::as_str).unwrap_or("").to_string();
    if !scoped_issue.is_empty() && scoped_issue != issue {
        return Err(format!("attribute_aliases thuộc issue {scoped_issue}, không phải {issue}"));
    }
    if !scoped_customer.is_empty() && scoped_customer != customer {
        return Err(format!("attribute_aliases thuộc customer {scoped_customer}, không phải {customer}"));
    }
    let raw_aliases = payload.get("package_units").cloned().unwrap_or(Value::Object(Map::new()));
    let Value::Object(raw_aliases) = raw_aliases else {
        return Err("attribute_aliases.package_units phải là JSON object".into());
    };
    let allowed: Vec<&str> = DEFAULT_PACKAGE_ALIASES.iter().map(|(_, unit)| *unit).collect();
    let mut aliases: Vec<(String, String)> = Vec::new();
    for (raw, canonical) in raw_aliases {
        let target = pystr::strip(&python_str(&canonical)).to_string();
        if !allowed.contains(&target.as_str()) {
            return Err(format!("Canonical package unit chưa được hỗ trợ: {target:?}"));
        }
        let key = pystr::casefold(&nfkc(&raw));
        upsert(&mut aliases, key, target);
    }
    Ok(Some(AttributeAliasConfig {
        alias_version: version,
        package_units: aliases,
        issue: scoped_issue,
        customer: scoped_customer,
        approved_by,
        approved_at,
    }))
}

/// Gán `dict[key] = value` của Python: khoá đã có giữ nguyên vị trí.
pub fn upsert(pairs: &mut Vec<(String, String)>, key: String, value: String) {
    match pairs.iter_mut().find(|(existing, _)| *existing == key) {
        Some(entry) => entry.1 = value,
        None => pairs.push((key, value)),
    }
}

/// `str(value)` của Python cho dữ liệu JSON đơn giản.
pub fn python_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

thread_local! {
    static NFKC_CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static NAME_CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static COMPACT_CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static ALIAS_CACHE: RefCell<HashMap<String, Vec<String>>> = RefCell::new(HashMap::new());
}

fn cached<F>(cache: &'static std::thread::LocalKey<RefCell<HashMap<String, String>>>, key: &str, compute: F) -> String
where
    F: FnOnce() -> String,
{
    if let Some(hit) = cache.with(|c| c.borrow().get(key).cloned()) {
        return hit;
    }
    let value = compute();
    cache.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 1 << 17 {
            c.clear();
        }
        c.insert(key.to_string(), value.clone());
    });
    value
}

/// NFKC: full-width ↔ half-width (２２８→228, ＹＯ→YO); dấu sóng về `~`.
pub fn nfkc(text: &str) -> String {
    cached(&NFKC_CACHE, text, || {
        text.nfkc()
            .map(|ch| match ch {
                '\u{301c}' | '\u{2053}' | '\u{223c}' | '\u{ff5e}' => '~',
                other => other,
            })
            .collect()
    })
}

pub fn squeeze_spaces(text: &str) -> String {
    pystr::strip(&SPACE_RE.replace_all(text, " ")).to_string()
}

/// Bỏ mọi khoảng trắng — dùng để so nhãn biểu mẫu bị dãn chữ.
pub fn strip_label_spacing(text: &str) -> String {
    LABEL_NOISE_RE.replace_all(text, "").into_owned()
}

/// Bỏ metadata cuối tên nhưng giữ nguyên chữ gốc còn lại.
pub fn strip_name_metadata(text: &str) -> String {
    let clean = nfkc(text);
    pystr::strip(&TRAILING_TIMESTAMP_RE.replace(&clean, "")).to_string()
}

/// Tên sản phẩm dùng để SO KHỚP: bỏ nhãn `7PF` (không phải tên hàng). Chỉ áp cho tên sản phẩm, không cho
/// mã sản phẩm/barcode; báo cáo vẫn in tên gốc. Tên không có nhãn được trả nguyên văn để mọi tên khác giữ
/// đúng quy tắc cũ; tên chỉ có nhãn thành rỗng và không khớp được với gì.
pub fn match_name(text: &str) -> String {
    let clean = nfkc(text);
    if !NAME_LABEL_RE.is_match(&clean).unwrap_or(false) {
        return text.to_string();
    }
    squeeze_spaces(&NAME_LABEL_RE.replace_all(&clean, " "))
}

/// Chuẩn hóa tên sản phẩm để so khớp (KHÔNG dùng để hiển thị).
pub fn normalize_name(text: &str) -> String {
    cached(&NAME_CACHE, text, || {
        let out = strip_name_metadata(text).replace('・', "");
        let out: String = out.chars().filter(|ch| !NAME_BULLETS.contains(*ch)).collect();
        pystr::lower(&squeeze_spaces(&out))
    })
}

/// Chuẩn hóa mạnh để so tên tiếng Nhật theo ký tự và hình học: bỏ khoảng trắng,
/// dấu câu, bullet (tương đương `[^\w]+` rồi bỏ `_` trong Python).
pub fn compact_name(text: &str) -> String {
    cached(&COMPACT_CACHE, text, || normalize_name(text).chars().filter(|ch| pystr::isalnum(*ch)).collect())
}

pub fn is_japanese_char(ch: char) -> bool {
    matches!(ch, '\u{3041}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}')
}

/// `セブンプレミアムフレッシュ アボカド` → `アボカド`; không thì chuỗi rỗng.
pub fn brand_suffix_name(text: &str) -> String {
    let clean = nfkc(text);
    let words = pystr::split_whitespace(pystr::strip(&clean));
    if words.len() == 2
        && pystr::len(&compact_name(words[0])) >= 6
        && pystr::len(&compact_name(words[1])) >= 4
        && words[1].chars().any(is_japanese_char)
    {
        return words[1].to_string();
    }
    String::new()
}

/// Sinh khóa tên đầy đủ và từng vế `●` để tìm sản phẩm nhiều biến thể.
pub fn name_aliases(text: &str) -> Vec<String> {
    if let Some(hit) = ALIAS_CACHE.with(|c| c.borrow().get(text).cloned()) {
        return hit;
    }
    let clean = strip_name_metadata(&match_name(text));
    let mut candidates: Vec<String> = vec![clean.clone()];
    candidates.extend(split_on_chars(&clean, NAME_BULLETS));
    if pystr::lstrip(&clean).starts_with(['・', '･']) {
        candidates.extend(split_on_chars(&clean, "・･"));
    }
    let suffix = brand_suffix_name(&clean);
    if !suffix.is_empty() {
        candidates.push(suffix);
    }
    let mut out: Vec<String> = Vec::new();
    for candidate in candidates {
        let alias = compact_name(&candidate);
        if !alias.is_empty() && !out.contains(&alias) {
            out.push(alias);
        }
    }
    ALIAS_CACHE.with(|c| c.borrow_mut().insert(text.to_string(), out.clone()));
    out
}

/// `re.split("[<chars>]+", text)`: giữ cả phần rỗng ở đầu/cuối như Python.
pub fn split_on_chars(text: &str, chars: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_sep = false;
    for ch in text.chars() {
        if chars.contains(ch) {
            if !in_sep {
                parts.push(std::mem::take(&mut current));
                in_sep = true;
            }
        } else {
            in_sep = false;
            current.push(ch);
        }
    }
    parts.push(current);
    parts
}

/// Quy 農産部 và 青果部 về một bộ phận — PLAN Stage 1.
pub fn normalize_dept(name: &str) -> String {
    let clean = strip_label_spacing(&nfkc(name));
    dept_alias(&clean).map(str::to_string).unwrap_or(clean)
}

/// '1,080' / '１，０８０' → 1080. None nếu không có chữ số.
pub fn to_int(text: Option<&str>) -> Option<i64> {
    let text = text?;
    if text.is_empty() {
        return None;
    }
    let digits: String = nfkc(text).chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<i64>().ok()
    }
}

/// Số thập phân chính xác như `decimal.Decimal` cho các phép `× 1000` của đơn vị.
#[derive(Clone, Copy, Debug)]
struct Dec {
    mantissa: i128,
    scale: u32,
}

impl Dec {
    fn parse(value: &str) -> Option<Dec> {
        let value = value.replace(',', ".");
        let (int_part, frac_part) = match value.split_once('.') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (value.clone(), String::new()),
        };
        let digit = |ch: char| ch.to_digit(10).map(|d| d as i128);
        let mut mantissa: i128 = 0;
        for ch in int_part.chars().chain(frac_part.chars()) {
            mantissa = mantissa.checked_mul(10)?.checked_add(digit(ch)?)?;
        }
        Some(Dec { mantissa, scale: frac_part.chars().count() as u32 })
    }

    fn times(self, factor: i128) -> Dec {
        Dec { mantissa: self.mantissa * factor, scale: self.scale }
    }

    /// `_whole`: int khi là số nguyên, ngược lại float gần nhất.
    fn whole(self) -> Value {
        let divisor = 10i128.pow(self.scale);
        if self.mantissa % divisor == 0 {
            return Value::from((self.mantissa / divisor) as i64);
        }
        let text = format!("{}e-{}", self.mantissa, self.scale);
        int_or_float(None, text.parse::<f64>().unwrap_or(0.0))
    }
}

fn unique_values(values: Vec<Value>) -> Vec<Value> {
    let mut unique: Vec<Value> = Vec::new();
    for value in values {
        if !unique.iter().any(|existing| py_eq(existing, &value)) {
            unique.push(value);
        }
    }
    unique
}

fn measure(text: &str, pattern: &FancyRegex, thousand_units: &[&str], canonical_unit: &str) -> CanonicalValue {
    let clean = nfkc(text);
    let matches: Vec<_> = pattern.captures_iter(&clean).filter_map(Result::ok).collect();
    if matches.is_empty() {
        return CanonicalValue::unknown(text);
    }
    let mut values = Vec::new();
    for captures in &matches {
        let Some(number) = Dec::parse(captures.name("value").unwrap().as_str()) else { continue };
        let unit = pystr::casefold(captures.name("unit").unwrap().as_str());
        let scaled = if thousand_units.contains(&unit.as_str()) { number.times(1000) } else { number };
        values.push(scaled.whole());
    }
    let unique = unique_values(values);
    if unique.len() == 1 {
        return CanonicalValue {
            raw: matches[0].get(0).unwrap().as_str().to_string(),
            canonical: object([("value", unique[0].clone()), ("unit", Value::from(canonical_unit))]),
            status: Status::Parsed,
        };
    }
    let status = if unique.is_empty() { Status::Unknown } else { Status::Parsed };
    CanonicalValue { raw: text.to_string(), canonical: Value::Array(unique), status }
}

pub fn normalize_volume(text: &str) -> CanonicalValue {
    measure(text, &VOLUME_RE, &["l", "リットル"], "mL")
}

pub fn normalize_mass(text: &str) -> CanonicalValue {
    measure(text, &MASS_RE, &["kg", "キログラム"], "g")
}

pub fn normalize_package(text: &str, aliases: Option<&[(String, String)]>) -> CanonicalValue {
    let clean = nfkc(text);
    let mut mapping: Vec<(String, String)> =
        DEFAULT_PACKAGE_ALIASES.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    for (key, value) in aliases.unwrap_or(&[]) {
        upsert(&mut mapping, pystr::casefold(key), value.clone());
    }
    let matches: Vec<_> = PACKAGE_RE.captures_iter(&clean).filter_map(Result::ok).collect();
    if matches.is_empty() {
        return CanonicalValue::unknown(text);
    }
    let mut values = Vec::new();
    for captures in &matches {
        let number = Dec::parse(captures.name("value").unwrap().as_str());
        let raw_unit = pystr::casefold(captures.name("unit").unwrap().as_str());
        let unit = mapping.iter().find(|(key, _)| key == &raw_unit).map(|(_, v)| v.clone());
        let (Some(number), Some(unit)) = (number, unit) else { continue };
        values.push(object([("quantity", number.whole()), ("unit", Value::from(unit))]));
    }
    let unique = unique_values(values);
    if unique.len() == 1 {
        return CanonicalValue { raw: matches[0].get(0).unwrap().as_str().to_string(), canonical: unique[0].clone(), status: Status::Parsed };
    }
    let status = if unique.is_empty() { Status::Unknown } else { Status::Parsed };
    CanonicalValue { raw: text.to_string(), canonical: Value::Array(unique), status }
}

pub fn normalize_price_basis(text: &str) -> CanonicalValue {
    let clean = nfkc(text);
    let matches: Vec<_> = PER_RE.captures_iter(&clean).filter_map(Result::ok).collect();
    if matches.is_empty() {
        return CanonicalValue::unknown(text);
    }
    let mut values = Vec::new();
    for captures in &matches {
        let Some(number) = Dec::parse(captures.name("value").unwrap().as_str()) else { continue };
        let unit = pystr::casefold(captures.name("unit").unwrap().as_str());
        let factor = if unit == "kg" || unit == "l" { 1000 } else { 1 };
        let canonical_unit = if unit == "kg" || unit == "g" { "g" } else { "mL" };
        values.push(object([("quantity", number.times(factor).whole()), ("unit", Value::from(canonical_unit))]));
    }
    let unique = unique_values(values);
    if unique.len() == 1 {
        return CanonicalValue { raw: matches[0].get(0).unwrap().as_str().to_string(), canonical: unique[0].clone(), status: Status::Parsed };
    }
    let status = if unique.is_empty() { Status::Unknown } else { Status::Parsed };
    CanonicalValue { raw: text.to_string(), canonical: Value::Array(unique), status }
}

/// Parse các thuộc tính có đơn vị mà không làm mất chữ nguồn (thứ tự khoá như Python).
pub fn extract_product_attributes(text: &str, package_aliases: Option<&[(String, String)]>) -> Vec<(&'static str, CanonicalValue)> {
    vec![
        ("volume", normalize_volume(text)),
        ("mass", normalize_mass(text)),
        ("package", normalize_package(text, package_aliases)),
        ("price_basis", normalize_price_basis(text)),
    ]
}

/// So sánh ba trạng thái: thiếu dữ liệu không bao giờ thành mismatch đỏ.
pub fn compare_canonical(expected: &CanonicalValue, actual: &CanonicalValue) -> &'static str {
    if expected.status != Status::Parsed || actual.status != Status::Parsed {
        return "unknown";
    }
    if py_eq(&expected.canonical, &actual.canonical) {
        "equal"
    } else {
        "different"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_and_aliases() {
        assert_eq!(compact_name("●お〜いお茶 ＰＵＲＥ"), compact_name("お～いお茶PURE"));
        assert_eq!(
            name_aliases("ビヒダス ●プレーンヨーグルト(400g) ●4種 のバラエティパック(75g×4)"),
            vec!["ビヒダスプレーンヨーグルト400g4種のバラエティパック75g4", "ビヒダス", "プレーンヨーグルト400g", "4種のバラエティパック75g4"]
        );
        assert_eq!(to_int(Some("１，０８０")), Some(1080));
    }

    /// Nhãn 7PF chỉ là nhãn: có cách, dính liền, toàn chiều rộng đều về cùng tên so khớp.
    #[test]
    fn match_name_drops_7pf_label() {
        for name in ["7PF とまと", "7PFとまと", "７ＰＦ　とまと", "７ＰＦとまと", "7pf とまと"] {
            assert_eq!(name_aliases(name), name_aliases("とまと"), "{name}");
        }
        assert_eq!(match_name("7PF4種のリーフレタス"), "4種のリーフレタス");
        assert_eq!(name_aliases("7PFパプリカ(赤・黄)"), name_aliases("パプリカ(赤・黄)"));
        // Không có nhãn: giữ nguyên văn, kể cả chuỗi có 7PF dính chữ/số Latin (không phải nhãn).
        for name in ["とまと", "セブンプレミアムフレッシュ アボカド", "ビヒダス ●プレーンヨーグルト(400g)", "17PF", "A7PF とまと", "7PFX"] {
            assert_eq!(match_name(name), name, "{name}");
        }
        // Chỉ có nhãn → rỗng, không sinh bí danh nào để khớp.
        assert!(name_aliases("7PF").is_empty());
        assert!(name_aliases("７ＰＦ").is_empty());
    }

    #[test]
    fn units() {
        assert_eq!(normalize_volume("0.5L").canonical, serde_json::json!({"value": 500, "unit": "mL"}));
        assert_eq!(normalize_volume("500ml 当たり").status, Status::Unknown);
        let package = normalize_package("2パック入", None);
        assert_eq!(package.canonical, serde_json::json!({"quantity": 2, "unit": "pack"}));
    }
}
