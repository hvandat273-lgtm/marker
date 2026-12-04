//! Stage 6 — đối chiếu HAI CHIỀU và kiểm tra giá trong cùng ngữ cảnh ô (bản Rust của
//! `reconcile.py`).
//!
//! Chiều 1: lỗi hình thức trên tờ rơi → truy ngược List. Chiều 2: từng mã bắt buộc trong
//! List → tìm trên toàn bộ tờ rơi. Chiều A: từng ứng viên trên tờ rơi → List đang hiệu lực.
//!
//! Kết quả dùng `Rc<RefCell<…>>` để việc chuyển một kết luận giữa các nhóm giữ đúng ngữ
//! nghĩa đối tượng dùng chung của Python.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::Value;

use crate::editions::EditionMap;
use crate::flyer::cells::cmp_f64;
use crate::flyer::defects::Defect;
use crate::flyer::inventory::{InventoryResult, PublicationExemption};
use crate::flyer::parse::ProofDocument;
use crate::fuzz;
use crate::geometry::BBox;
use crate::hashing::sha256_bytes;
use crate::models::{EvidenceRef, FieldDifference, FlyerCell, FlyerGroup, FlyerProduct, ListRecord};
use crate::normalize::{
    brand_suffix_name, compact_name, compare_canonical, extract_product_attributes, match_name, name_aliases, nfkc, normalize_name, CanonicalValue,
};
use crate::pyfmt::{float_tuple, format_g, int_list};
use crate::pymath::round_to;
use crate::pytime::PyDateTime;

pub const AUTO_MATCH: f64 = 95.0;
pub const REVIEW_BAND: f64 = 80.0;
pub const REVERSE_AUTO_MATCH: f64 = 97.0;
pub const REVERSE_REVIEW_BAND: f64 = 85.0;
pub const REVERSE_MIN_MARGIN: f64 = 5.0;
pub const REVERSE_PRODUCT_CONFIDENCE: f64 = 0.95;
const CONTAINED_MIN_CHARS: usize = 4;

/// Quy cách, số lượng và giá theo đơn vị dính theo tên. Giá theo đơn vị (`100ｇ当たり280円`) phải đứng trước
/// nhánh số lượng: nhánh đó ăn mất `100ｇ` trước và để sót `当たり280円` (khối 〈一例として〉 của 0264-00 kỳ
/// 1031). Không bỏ giá trần (`18,000円`): khối điều kiện `税抜18,000円以上` sẽ chỉ còn `税抜以上` và lọt vào tên
/// khuyến mãi khác.
static QUANTITY_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\d+(?:[,.]\d+)?\s*(?:[gｇ]|kg|ml|㎖)\s*(?:当たり|あたり|当り)\s*\d[\d,]*\s*円",
        r"|[（(][^（()）]{0,20}[)）]",
        r"|(?:各\s*)?\d+(?:[,.]\d+)?\s*(?:パック|袋|本|コ|個|点|枚|食|尾|巻|g|ｇ|kg|ml|㎖)",
    ))
    .unwrap()
});
/// Giá trần trong một ô — chỉ bỏ khi tách cụm tên, không dùng cho phép so "khối nằm trong tên List".
static PRICE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:税込|税抜|本体)?\s*[¥￥]\s*\d[\d,]*|\d[\d,]*\s*円").unwrap());
static TOKEN_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?<!\d)[0-9][0-9,]*(?!\d)").unwrap());
static PERCENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([0-9]+(?:\.[0-9]+)?)\s*[%％]\s*引?").unwrap());
static GLYPH_PERCENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([0-9]+(?:\.[0-9]+)?)\s*[eE]").unwrap());
static NAME_VARIANT_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[●○◆■□▲△★☆]+").unwrap());
static NAME_TOKEN_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\s　:：,，、/／|｜]+").unwrap());
/// Quy cách số lượng dính sau tên (`なす(5本入)`, `とまと1コ`); ngoặc không có chữ số (`(赤・黄)`) giữ nguyên.
static QUANTITY_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[(（][^()（）]*\d[^()（）]*[)）]|(?:各\s*)?\d+(?:[,.]\d+)?\s*(?:パック|袋|本|コ|個|点|枚|食|尾|巻|g|ｇ|kg|ml|㎖)(?:入り?)?").unwrap()
});
static NOTE_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ぁ-ゟ゠-ヿ一-鿿ー]{3,}").unwrap());
const GENERIC_NOTE_TOKENS: &[&str] =
    &["もございます", "ございます", "税込価格", "国内産", "北海道", "各種", "ポイント", "よりどり", "パック", "セール", "限定", "税込"];
const PRODUCT_CELL_MAX_PAGE_SHARE: f64 = 0.10;
const NOTE_MIN_COVERAGE: f64 = 0.80;
pub const PRICE_HOLD_REASON: &str = "giá trên tờ rơi chưa khớp List";
/// Bản ghi List không mang giá nào mà vùng giá của trang List có số tiền: không cho ⑤ khi chưa so được giá.
pub const LIST_PRICE_UNREAD: &str = "List có giá nhưng máy chưa đọc được (vùng giá trang List có số tiền), cần xem trang List";
/// Giới hạn của phép kiểm 複数売価: chỉ kiểm đủ số của mọi bậc, chưa ghép nhãn bậc (2人前, 4個) với giá.
pub const MULTI_TIER_LIMIT: &str = "chỉ kiểm đủ số của mọi bậc, chưa ghép nhãn bậc ↔ giá";

/// Nhãn một bậc 複数売価: `2パック`, `4個 1パック`; bậc không có số lượng đầu nhãn (`S 1パック`, tên biến thể)
/// giữ nguyên nhãn hàng của List.
pub fn multi_tier_label(quantity: i64, unit: &str) -> String {
    if quantity > 0 { format!("{quantity}{unit}") } else { unit.to_string() }
}
pub const CROSSCHECK_PAD: f64 = 30.0;
pub const CROSSCHECK_WIDE_PAD: f64 = 150.0;

fn clen(text: &str) -> usize {
    text.chars().count()
}

// --- so tên ---------------------------------------------------------------------------

fn alias_similarity(alias: &str, context: &str) -> f64 {
    if alias == context {
        return 100.0;
    }
    let (la, lc) = (clen(alias), clen(context));
    if la >= 4 && context.contains(alias) {
        return 100.0;
    }
    let mut best: f64 = 0.0;
    if lc >= 4 && alias.contains(context) {
        let coverage = lc as f64 / la.max(1) as f64;
        best = best.max(if coverage >= 0.65 { 98.0 } else { coverage * 100.0 });
    }
    best = best.max(fuzz::ratio(alias, context));
    let length_ratio = la.min(lc) as f64 / la.max(lc) as f64;
    if la >= 6 && lc >= 4 && length_ratio >= 0.65 {
        best = best.max(fuzz::partial_ratio(alias, context).min(98.0));
    }
    best
}

/// Tên họ sản phẩm đứng trước danh sách biến thể `●`.
pub fn primary_name_anchor(name: &str) -> String {
    let normalized = nfkc(&match_name(name));
    if crate::pystr::lstrip(&normalized).starts_with(['・', '･']) {
        return String::new();
    }
    let explicit = NAME_VARIANT_SPLIT_RE.is_match(&normalized);
    if !explicit {
        let suffix = brand_suffix_name(&normalized);
        if !suffix.is_empty() {
            return compact_name(&suffix);
        }
    }
    let prefix = NAME_VARIANT_SPLIT_RE.split(&normalized).next().unwrap_or("");
    let anchor = compact_name(prefix);
    let minimum = if explicit { 2 } else { 4 };
    if clen(&anchor) >= minimum { anchor } else { String::new() }
}

thread_local! {
    static TOKEN_CACHE: RefCell<HashMap<String, Rc<HashSet<String>>>> = RefCell::new(HashMap::new());
    static DETAIL_CACHE: RefCell<HashMap<(String, String), NameDetail>> = RefCell::new(HashMap::new());
    static NUMBER_CACHE: RefCell<HashMap<String, Rc<HashSet<i64>>>> = RefCell::new(HashMap::new());
}

fn candidate_tokens(candidate: &str) -> Rc<HashSet<String>> {
    if let Some(hit) = TOKEN_CACHE.with(|c| c.borrow().get(candidate).cloned()) {
        return hit;
    }
    let text = nfkc(&match_name(candidate));
    let mut tokens: HashSet<String> = NAME_TOKEN_SPLIT_RE.split(&text).filter(|t| !t.is_empty()).map(compact_name).collect();
    // Cả khối chỉ là tên kèm quy cách (`なす(5本入)`) thì vẫn là chính tên sản phẩm; không tách tên ngắn
    // ra khỏi chuỗi dài hơn.
    let bare = compact_name(&QUANTITY_SUFFIX_RE.replace_all(&text, ""));
    if !bare.is_empty() {
        tokens.insert(bare);
    }
    let tokens = Rc::new(tokens);
    TOKEN_CACHE.with(|c| c.borrow_mut().insert(candidate.to_string(), tokens.clone()));
    tokens
}

fn standalone_alias_score(alias: &str, candidate: &str) -> f64 {
    let expected = compact_name(alias);
    if clen(&expected) < 2 {
        return 0.0;
    }
    if candidate_tokens(candidate).contains(&expected) { 100.0 } else { 0.0 }
}

#[derive(Clone, Debug, Default)]
pub struct NameDetail {
    pub score: f64,
    pub decision: String,
    pub required_anchor: String,
    pub matched_variant: String,
    pub rejection_strength: f64,
}

impl NameDetail {
    fn plain(score: f64) -> Self {
        NameDetail { score, ..Default::default() }
    }
}

fn compute_name_detail(name: &str, candidate: &str) -> NameDetail {
    let context = compact_name(&match_name(candidate));
    if context.is_empty() {
        return NameDetail::plain(0.0);
    }
    let score = |alias: &str| alias_similarity(alias, &context).max(standalone_alias_score(alias, candidate));
    let anchor = primary_name_anchor(name);
    let mut anchor_score = 0.0;
    if !anchor.is_empty() {
        anchor_score = score(&anchor);
        if NAME_VARIANT_SPLIT_RE.is_match(&nfkc(name)) && context.contains(&anchor) {
            anchor_score = 100.0;
        }
        if anchor_score < REVIEW_BAND {
            let mut best: Option<(f64, String)> = None;
            for alias in name_aliases(name) {
                if alias == anchor || alias.contains(&anchor) {
                    continue;
                }
                let s = score(&alias);
                let better = match &best {
                    None => true,
                    Some((bs, ba)) => s > *bs || (s == *bs && alias > *ba),
                };
                if better {
                    best = Some((s, alias));
                }
            }
            let (variant_score, matched_variant) = best.unwrap_or((0.0, String::new()));
            if variant_score >= REVIEW_BAND {
                return NameDetail {
                    score: anchor_score,
                    decision: "semantic_role_conflict".into(),
                    required_anchor: anchor,
                    matched_variant,
                    rejection_strength: variant_score,
                };
            }
            return NameDetail::plain(anchor_score);
        }
    }
    let best = name_aliases(name).iter().map(|a| score(a)).fold(anchor_score, f64::max);
    NameDetail::plain(best)
}

pub fn name_similarity_detail(name: &str, candidate: &str) -> NameDetail {
    let key = (name.to_string(), candidate.to_string());
    if let Some(hit) = DETAIL_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let detail = compute_name_detail(name, candidate);
    DETAIL_CACHE.with(|c| c.borrow_mut().insert(key, detail.clone()));
    detail
}

/// Một tên dùng để đối chiếu mã List. `core` khác rỗng khi tên là tên ngắn ghép thêm xuất xứ/hãng: tên
/// ghép chỉ được tính khi chữ so khớp có chính `core` (tên sản phẩm), vì xuất xứ chỉ là bằng chứng bổ trợ.
#[derive(Clone, Debug)]
pub struct MatchName {
    pub name: String,
    pub core: String,
}

impl MatchName {
    /// Chữ so khớp (dạng compact) có đủ tên sản phẩm để dùng tên này không.
    fn usable_for(&self, compact_context: &str) -> bool {
        self.core.is_empty() || compact_context.contains(self.core.as_str())
    }
}

/// Các tên dùng để đối chiếu một mã List: tên ô và tên biến thể 複数売価 (đã bỏ nhãn 7PF).
pub fn match_names(record: &ListRecord) -> Vec<String> {
    match_name_entries(record).into_iter().map(|entry| entry.name).collect()
}

pub fn match_name_entries(record: &ListRecord) -> Vec<MatchName> {
    let mut out: Vec<MatchName> = base_match_names(record).into_iter().map(|name| MatchName { name, core: String::new() }).collect();
    // Tên ngắn (dưới 4 ký tự, ví dụ `なす`) chỉ khớp được khi đứng riêng thành một từ, nên
    // `高知県等の国内産 なす(4本入)` trên tờ rơi bị bỏ sót dù trang List ghi đủ xuất xứ. Ghép
    // xuất xứ/hãng của chính mã đó thành tên đầy đủ để so ở cả hai chiều. Tên rỗng (vd. chỉ có nhãn
    // 7PF) không được ghép: tên ghép khi đó chỉ còn xuất xứ.
    let origin = compact_name(&record.maker_or_origin);
    if !origin.is_empty() {
        let short: Vec<String> =
            out.iter().map(|entry| compact_name(&entry.name)).filter(|core| !core.is_empty() && clen(core) < CONTAINED_MIN_CHARS).collect();
        for core in short {
            out.push(MatchName { name: format!("{origin}{core}"), core });
        }
    }
    out
}

/// Tên List ghi lại phần đầu cho từng vị (`豆腐と油揚げのグラタン トリュフソース 豆腐と油揚げのグラタン
/// トマトソース …`) trong khi tờ rơi in phần đầu một lần rồi liệt kê `・トリュフソース ・トマトソース`: tách
/// thành từng vị. Phần đầu dài ≥4 ký tự, đứng đầu tên, lặp ≥2 lần; mỗi vị còn ≥2 ký tự sau phần đầu.
pub fn repeated_stem_variants(name: &str) -> Vec<String> {
    if NAME_VARIANT_SPLIT_RE.is_match(&nfkc(name)) {
        return Vec::new();
    }
    let chars: Vec<char> = compact_name(name).chars().collect();
    let starts_of = |len: usize| -> Vec<usize> {
        let stem = &chars[..len];
        let mut starts = Vec::new();
        let mut i = 0;
        while i + len <= chars.len() {
            if &chars[i..i + len] == stem {
                starts.push(i);
                i += len;
            } else {
                i += 1;
            }
        }
        starts
    };
    let mut best: Option<Vec<usize>> = None;
    for len in CONTAINED_MIN_CHARS..=chars.len() / 2 {
        let starts = starts_of(len);
        if starts.len() < 2 {
            continue;
        }
        let ends: Vec<usize> = starts.iter().skip(1).copied().chain(std::iter::once(chars.len())).collect();
        if starts.iter().zip(&ends).any(|(s, e)| e - s < len + 2) {
            continue;
        }
        // Ưu tiên nhiều vị nhất, rồi phần đầu dài nhất.
        if best.as_ref().is_none_or(|b| starts.len() >= b.len()) {
            best = Some(starts);
        }
    }
    let Some(starts) = best else { return Vec::new() };
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain(std::iter::once(chars.len())).collect();
    starts.iter().zip(ends).map(|(s, e)| chars[*s..e].iter().collect()).collect()
}

fn base_match_names(record: &ListRecord) -> Vec<String> {
    let variants: Vec<String> = record.variant_names.iter().filter(|n| !n.is_empty()).map(|n| match_name(n)).collect();
    let name = match_name(&record.name);
    if variants.is_empty() {
        let mut out = vec![name.clone()];
        out.extend(repeated_stem_variants(&name));
        return out;
    }
    let head = compact_name(&name);
    if !head.is_empty() && variants.iter().all(|v| compact_name(v).contains(&head)) {
        return variants;
    }
    let mut out = vec![name];
    out.extend(variants);
    out
}

/// Chi tiết khớp tốt nhất trên mọi tên đối chiếu (max theo (score, không có decision)).
pub fn record_name_detail(record: &ListRecord, candidate: &str) -> NameDetail {
    let mut best: Option<NameDetail> = None;
    let context = compact_name(&match_name(candidate));
    for entry in match_name_entries(record) {
        if !entry.usable_for(&context) {
            continue;
        }
        let detail = name_similarity_detail(&entry.name, candidate);
        let better = match &best {
            None => true,
            Some(b) => detail.score > b.score || (detail.score == b.score && detail.decision.is_empty() && !b.decision.is_empty()),
        };
        if better {
            best = Some(detail);
        }
    }
    let mut best = best.unwrap_or_default();
    if best.score >= AUTO_MATCH && extends_into_other_name(record, candidate) {
        best.score = best.score.min(EXTENSION_CAP);
    }
    best
}

/// Tên của mã chỉ có trong ô dưới dạng dính thêm chữ phía sau mà chữ đó không thuộc mã (`とまと箱`,
/// `ブロッコリースプラウト`): tiếng Nhật đặt danh từ chính ở cuối nên đó là tên sản phẩm khác. Chữ phía
/// trước (hãng, xuất xứ, mô tả) và quy cách/số lượng/giá không tính.
fn extends_into_other_name(record: &ListRecord, candidate: &str) -> bool {
    let pieces = name_pieces(candidate);
    let text = record_text(record);
    let touched: Vec<&String> = pieces.iter().filter(|p| text.touches(p)).collect();
    !touched.is_empty() && !touched.iter().any(|p| text.explains(p) || text.ends_piece(p))
}

pub fn record_aliases(record: &ListRecord) -> Vec<String> {
    record_alias_entries(record).into_iter().map(|entry| entry.name).collect()
}

/// Bí danh compact của mã List, giữ `core` của tên ghép xuất xứ.
fn record_alias_entries(record: &ListRecord) -> Vec<MatchName> {
    let mut out: Vec<MatchName> = Vec::new();
    for entry in match_name_entries(record) {
        for alias in name_aliases(&entry.name) {
            if !out.iter().any(|known| known.name == alias) {
                out.push(MatchName { name: alias, core: entry.core.clone() });
            }
        }
    }
    out
}

/// Matcher đối xứng cho chiều flyer → List (không substring/partial-ratio).
pub fn symmetric_name_similarity(left: &str, right: &str) -> f64 {
    let (a, b) = (compact_name(left), compact_name(right));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 100.0;
    }
    fuzz::ratio(&a, &b)
}

#[derive(Clone, Copy, Debug)]
pub struct ReverseThresholds {
    pub auto: f64,
    pub review: f64,
    pub min_margin: f64,
    pub product_confidence: f64,
}

impl Default for ReverseThresholds {
    fn default() -> Self {
        ReverseThresholds {
            auto: REVERSE_AUTO_MATCH,
            review: REVERSE_REVIEW_BAND,
            min_margin: REVERSE_MIN_MARGIN,
            product_confidence: REVERSE_PRODUCT_CONFIDENCE,
        }
    }
}

fn canonical_value(value: Option<&Value>) -> CanonicalValue {
    match value {
        Some(v @ Value::Object(_)) => CanonicalValue::from_value(v),
        _ => CanonicalValue::unknown(""),
    }
}

fn product_evidence_text(product: &FlyerProduct) -> String {
    format!("{} p.{} bbox={}", product.source_file, product.page, float_tuple(&product.bbox))
}

fn field_difference(field: &str, expected_raw: Value, expected_canonical: Value, actual_raw: Value, actual_canonical: Value, comparison: &str, evidence: String) -> FieldDifference {
    FieldDifference { field: field.into(), expected_raw, expected_canonical, actual_raw, actual_canonical, comparison: comparison.into(), evidence }
}

/// Field diff ba trạng thái; dữ liệu thiếu không bị biến thành lỗi đỏ.
pub fn compare_product_attributes(
    product: &FlyerProduct,
    record: &ListRecord,
    package_aliases: Option<&[(String, String)]>,
    store_code: Option<&str>,
    edition_map: Option<&EditionMap>,
) -> Vec<FieldDifference> {
    let expected = extract_product_attributes(&format!("{} {}", match_name(&record.name), record.unit), package_aliases);
    let mut differences = Vec::new();
    let evidence = product_evidence_text(product);
    let product_names: HashSet<String> = product_aliases(product).into_iter().collect();
    let expected_names: HashSet<String> = record_aliases(record).into_iter().collect();
    if !product_names.is_empty() && !expected_names.is_empty() && product_names.is_disjoint(&expected_names) {
        differences.push(field_difference(
            "name",
            Value::from(record.name.clone()),
            Value::from(compact_name(&match_name(&record.name))),
            Value::from(product.name.clone()),
            Value::from(product.canonical_name.clone()),
            "different",
            evidence.clone(),
        ));
    }
    for (field, expected_value) in &expected {
        let actual = canonical_value(product.attributes.get(*field));
        if compare_canonical(expected_value, &actual) != "different" {
            continue;
        }
        differences.push(field_difference(
            field,
            Value::from(expected_value.raw.clone()),
            expected_value.canonical.clone(),
            Value::from(actual.raw.clone()),
            actual.canonical.clone(),
            "different",
            evidence.clone(),
        ));
    }
    for (field, expected_raw, actual_raw) in [
        ("product_id", &record.product_id, &product.product_id),
        ("barcode", &record.barcode, &product.barcode),
        ("brand", &record.brand, &product.brand),
        ("product_type", &record.product_type, &product.product_type),
        ("variant", &record.variant, &product.variant),
    ] {
        if !expected_raw.is_empty() && !actual_raw.is_empty() && compact_name(expected_raw) != compact_name(actual_raw) {
            differences.push(field_difference(
                field,
                Value::from(expected_raw.clone()),
                Value::from(compact_name(expected_raw)),
                Value::from(actual_raw.clone()),
                Value::from(compact_name(actual_raw)),
                "different",
                evidence.clone(),
            ));
        }
    }
    differences.extend(price_differences(product, record, store_code, edition_map));
    differences
}

fn observed_prices(product: &FlyerProduct) -> Vec<i64> {
    let mut out: Vec<i64> = [product.price_ex, product.price_in].into_iter().flatten().collect();
    out.extend(&product.unlabeled_prices);
    out
}

fn expected_canonical(expected: &ExpectedPrice) -> Value {
    if !expected.numbers.is_empty() {
        Value::from(expected.numbers.clone())
    } else {
        expected.percent.map(Value::from).unwrap_or(Value::Null)
    }
}

fn price_differences(product: &FlyerProduct, record: &ListRecord, store_code: Option<&str>, edition_map: Option<&EditionMap>) -> Vec<FieldDifference> {
    let expected = expected_price(record, store_code, edition_map);
    if !expected.checkable() {
        return Vec::new();
    }
    let observed = observed_prices(product);
    let evidence = product_evidence_text(product);
    let (complete, reason) = check_expected_price(&expected, &product.raw_text);
    if complete {
        return Vec::new();
    }
    if observed.is_empty() && product.discount_pct.is_none() {
        return vec![field_difference(
            "price",
            Value::from(expected.label.clone()),
            expected_canonical(&expected),
            Value::from(""),
            Value::Null,
            "unknown",
            evidence,
        )];
    }
    let parts = [
        product.price_ex.map(|v| format!("本体 {v}円")).unwrap_or_default(),
        product.price_in.map(|v| format!("税込 {v}円")).unwrap_or_default(),
        if product.unlabeled_prices.is_empty() { String::new() } else { format!("未ラベル {}", int_list(&product.unlabeled_prices)) },
        product.discount_pct.map(|v| format!("{}%引", format_g(v))).unwrap_or_default(),
    ];
    let actual_raw = parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join("; ");
    let actual_canonical = if !observed.is_empty() { Value::from(observed) } else { product.discount_pct.map(Value::from).unwrap_or(Value::Null) };
    vec![field_difference(
        "price",
        Value::from(expected.label.clone()),
        expected_canonical(&expected),
        Value::from(actual_raw),
        actual_canonical,
        "different",
        if reason.is_empty() { evidence } else { format!("{reason}; {evidence}") },
    )]
}

#[derive(Clone, Debug, Default)]
pub struct ExpectedPrice {
    pub kind: String,
    pub numbers: Vec<i64>,
    pub percent: Option<f64>,
    pub label: String,
    pub needs_confirmation: String,
    /// 複数売価: (nhãn bậc, giá chưa thuế + gồm thuế) của từng bậc.
    pub tiers: Vec<(String, Vec<i64>)>,
}

impl ExpectedPrice {
    pub fn official(&self) -> bool {
        !self.numbers.is_empty() || self.percent.is_some()
    }

    pub fn checkable(&self) -> bool {
        self.official() && self.needs_confirmation.is_empty()
    }
}

fn group_price_active(record: &ListRecord) -> Option<&serde_json::Map<String, Value>> {
    record.group_price.as_ref().and_then(Value::as_object).filter(|m| !m.is_empty())
}

fn truthy_str(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => crate::normalize::python_str(other),
    }
}

fn py_int_value(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0).trunc() as i64),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

/// Giá cần có theo nhóm ①Ａ/②Ａ/③Ａ của cửa hàng 広告実施店 (người dùng chốt 2026-10-08): mọi cửa hàng tờ rơi
/// là `③Ａ` thì giá tờ rơi phải là giá `③店のみ`. Tờ rơi chỉ có **một giá** (người dùng chốt 2026-10-12: 1114 0274-00
/// 108円 đúng, 98円 của 入間・入間扇台 không phải "thiếu"). Cách chọn khi cửa hàng thuộc nhiều nhóm — nhóm đông cửa
/// hàng nhất (`flyer_price_groups` đã xếp đầu), nhóm ít chỉ ghi chú; nhiều nhóm bằng số cửa hàng mà khác giá → chưa
/// chọn được, giữ ② — là cách áp dụng của trợ lý, chờ người dùng xác nhận.
/// None (giữ cách kiểm cũ) khi chưa gắn nhóm hoặc nhóm được chọn không có giá bằng 円 (vd `①店のみ 20.0%引`).
pub fn flyer_group_price(record: &ListRecord, suffix: &str) -> Option<ExpectedPrice> {
    let groups = &record.flyer_groups;
    let main = groups.first()?;
    // `62店 ②Ａ`, nhóm nhỏ kèm tên cửa hàng: `2店 ①Ａ（入間・入間扇台）`.
    let describe = |group: &FlyerGroup, names: bool| {
        let marks = if group.marks.is_empty() { "記号なし".to_string() } else { group.marks.iter().cloned().collect::<Vec<_>>().join("・") };
        let mut text = format!("{}店 {marks}", group.stores.len());
        if names && group.stores.len() <= 5 {
            text += &format!("（{}）", group.stores.join("・"));
        }
        text
    };
    let yen = |group: &FlyerGroup| match (group.price_ex, group.price_in) {
        (Some(ex), Some(inc)) => format!("{ex}円 (税込：{inc}円)"),
        _ => "円の売価なし".to_string(),
    };
    let minority: Vec<String> = groups.iter().filter(|g| g.stores.len() < main.stores.len()).map(|g| describe(g, true)).collect();
    let minority_note = if minority.is_empty() { String::new() } else { format!(" · 対象外（少数グループ）: {}", minority.join(" / ")) };
    if flyer_group_tied(record) {
        // Nhiều nhóm cùng số cửa hàng, khác giá: không chọn bừa một giá; liệt kê mọi nhóm, giữ ② (hold_unconfirmed_prices).
        let tied: Vec<String> = groups.iter().filter(|g| g.stores.len() == main.stores.len()).map(|g| format!("{} {}", describe(g, true), yen(g))).collect();
        return Some(ExpectedPrice {
            kind: "flyer_group".into(),
            needs_confirmation: FLYER_GROUP_TIED.into(),
            label: format!("価格未確定（同数グループ）: {}{minority_note}{suffix}", tied.join(" / ")),
            ..Default::default()
        });
    }
    let (ex, inc) = (main.price_ex?, main.price_in?);
    let head = if main.group.is_empty() { "売価".to_string() } else { format!("{}店のみ", main.group) };
    let same: Vec<String> = groups[1..].iter().filter(|g| g.stores.len() == main.stores.len()).map(|g| describe(g, true)).collect();
    let mut label = format!("{head} {ex}円 (税込：{inc}円) · 広告実施店 {}", describe(main, false));
    if !same.is_empty() {
        label += &format!(" · 同額グループ: {}", same.join(" / "));
    }
    Some(ExpectedPrice { kind: "flyer_group".into(), numbers: vec![ex, inc], label: label + &minority_note + suffix, ..Default::default() })
}

/// Lý do giữ ② khi cửa hàng tờ rơi chia đều nhiều nhóm giá khác nhau.
const FLYER_GROUP_TIED: &str = "cửa hàng tờ rơi chia đều nhiều nhóm giá khác nhau, chưa chọn được một giá";

/// Cửa hàng tờ rơi chia đều cho nhiều nhóm có giá khác nhau (cùng số cửa hàng với nhóm đứng đầu) → không có một
/// giá để so; dòng giữ ② để người phụ trách quyết.
pub fn flyer_group_tied(record: &ListRecord) -> bool {
    let groups = &record.flyer_groups;
    let Some(main) = groups.first() else { return false };
    groups[1..].iter().any(|g| g.stores.len() == main.stores.len() && (g.price_ex, g.price_in) != (main.price_ex, main.price_in))
}

/// Chọn đúng dạng giá, kể cả `①店のみ`, 複数売価 và giảm phần trăm.
pub fn expected_price(record: &ListRecord, store_code: Option<&str>, edition_map: Option<&EditionMap>) -> ExpectedPrice {
    let default_map = EditionMap::default();
    let edition_map = edition_map.unwrap_or(&default_map);
    let store_code = store_code.filter(|s| !s.is_empty());
    let suffix = if record.value_combination { " · 値組み有" } else { "" };
    if let Some(pct) = record.discount_pct {
        return ExpectedPrice { kind: "discount".into(), percent: Some(pct), label: format!("{} {}%引{suffix}", crate::list_parser::fields::discount_prefix(&record.raw_text), format_g(pct)), ..Default::default() };
    }
    if !record.multi_prices.is_empty() {
        let mut numbers = Vec::new();
        let mut labels = Vec::new();
        let mut tiers = Vec::new();
        for (index, (quantity, ex, inc)) in record.multi_prices.iter().enumerate() {
            let label = multi_tier_label(*quantity, record.multi_price_units.get(index).map(String::as_str).unwrap_or("個"));
            numbers.extend([*ex, *inc]);
            labels.push(format!("{label} {ex}円 (税込：{inc}円)"));
            tiers.push((label, vec![*ex, *inc]));
        }
        return ExpectedPrice { kind: "multi".into(), numbers, label: labels.join(" / ") + suffix, tiers, ..Default::default() };
    }
    if let Some(expected) = flyer_group_price(record, suffix) {
        return expected;
    }
    if let Some(group_price) = group_price_active(record) {
        let group = truthy_str(group_price.get("group"));
        let Some(code) = store_code else {
            return ExpectedPrice {
                kind: "group".into(),
                needs_confirmation: "chưa chỉ định cửa hàng để chọn giá nhóm".into(),
                label: format!("{group}店のみ"),
                ..Default::default()
            };
        };
        match edition_map.store_in_price_group(code, &group) {
            None => {
                return ExpectedPrice {
                    kind: "group".into(),
                    needs_confirmation: format!("chưa biết cửa hàng {code} có thuộc nhóm {group}"),
                    label: format!("{group}店のみ"),
                    ..Default::default()
                };
            }
            Some(true) => {
                let ex = py_int_value(group_price.get("ex"));
                let inc = py_int_value(group_price.get("in"));
                return ExpectedPrice {
                    kind: "group".into(),
                    numbers: vec![ex, inc],
                    label: format!("{group}店のみ {ex}円 (税込：{inc}円){suffix}"),
                    ..Default::default()
                };
            }
            Some(false) => {}
        }
    }
    let numbers: Vec<i64> = [record.price_ex, record.price_in].into_iter().flatten().collect();
    let incomplete = record.price_ex.is_none() || record.price_in.is_none();
    let label = match (record.price_ex, record.price_in) {
        (Some(ex), Some(inc)) => format!("{ex}円 (税込：{inc}円){suffix}"),
        _ => "giá chính thức chưa đầy đủ".into(),
    };
    ExpectedPrice {
        kind: "standard".into(),
        numbers,
        label,
        needs_confirmation: if incomplete { "List chưa có đủ giá chính thức".into() } else { String::new() },
        percent: None,
        tiers: Vec::new(),
    }
}

/// Bản ghi List không mang giá nào máy đọc được (không đủ 売価, không 複数売価, %引, giá nhóm) mà vùng giá của trang
/// List có số tiền (bảng 複数売価 dạng mới, chữ dính…): List có giá nhưng máy chưa đọc được. Giá nhóm `①店のみ` đã
/// đọc mà chưa biết cửa hàng không thuộc đây (luật giá của 🟢: giá nhóm chưa chỉ định cửa hàng vẫn 🟢).
pub fn list_price_unread(record: &ListRecord) -> bool {
    record.multi_prices.is_empty()
        && record.discount_pct.is_none()
        && (record.price_ex.is_none() || record.price_in.is_none())
        && group_price_active(record).is_none()
        && record.group_prices.is_empty()
        && record.flyer_groups.iter().all(|g| g.price_ex.is_none() && g.price_in.is_none())
        && crate::list_parser::fields::price_area_has_amounts(&record.raw_text)
}

fn number_tokens(text: &str) -> Rc<HashSet<i64>> {
    if let Some(hit) = NUMBER_CACHE.with(|c| c.borrow().get(text).cloned()) {
        return hit;
    }
    let normalized = nfkc(text);
    let out: HashSet<i64> = TOKEN_RE.find_iter(&normalized).flatten().filter_map(|m| m.as_str().replace(',', "").parse::<i64>().ok()).collect();
    let out = Rc::new(out);
    NUMBER_CACHE.with(|c| c.borrow_mut().insert(text.to_string(), out.clone()));
    out
}

pub fn check_expected_price(expected: &ExpectedPrice, text: &str) -> (bool, String) {
    if !expected.needs_confirmation.is_empty() {
        return (false, expected.needs_confirmation.clone());
    }
    if !expected.official() {
        return (false, "List chưa có giá chính thức".into());
    }
    if let Some(pct) = expected.percent {
        let normalized = nfkc(text);
        let close = |re: &Regex| re.captures_iter(&normalized).filter_map(|c| c[1].parse::<f64>().ok()).any(|v| (v - pct).abs() < 0.001);
        let mut ok = close(&PERCENT_RE);
        if !ok && normalized.contains("レジ") && normalized.contains('引') {
            ok = close(&GLYPH_PERCENT_RE);
        }
        return (ok, if ok { String::new() } else { format!("thiếu mức giảm {}%", format_g(pct)) });
    }
    let tokens = number_tokens(text);
    let missing: Vec<i64> = expected.numbers.iter().copied().filter(|n| !tokens.contains(n)).collect();
    if missing.is_empty() {
        return (true, String::new());
    }
    if expected.tiers.is_empty() {
        return (false, format!("thiếu giá {}", int_list(&missing)));
    }
    // 複数売価: chỉ nêu bậc không thấy số nào (số của bậc đã thấy có thể bị tách chữ, như `¥1,490`).
    let absent: Vec<&(String, Vec<i64>)> = expected.tiers.iter().filter(|(_, values)| !values.iter().any(|v| tokens.contains(v))).collect();
    let shown = if absent.is_empty() {
        format!("thiếu giá {}", int_list(&missing))
    } else {
        let values: Vec<i64> = absent.iter().flat_map(|(_, values)| values.iter().copied()).collect();
        format!("thiếu giá {} (bậc {})", int_list(&values), absent.iter().map(|(label, _)| label.as_str()).collect::<Vec<_>>().join("・"))
    };
    (false, format!("{shown}; {MULTI_TIER_LIMIT}"))
}

// --- ngữ cảnh chiều List → tờ rơi ----------------------------------------------------

#[derive(Clone, Debug)]
struct Context {
    page: i64,
    search_text: String,
    evidence_text: String,
    bbox: Option<BBox>,
    priority: i64,
}

fn union_bbox(boxes: impl Iterator<Item = BBox>) -> BBox {
    boxes.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |a, b| {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
    })
}

fn spatial_evidence(page: &crate::flyer::parse::ProofPage, identity: BBox) -> (String, BBox) {
    let width = (identity[2] - identity[0]).max(1.0);
    let pad_x = 100.0f64.max(160.0f64.min(width * 0.75));
    let region = [
        (identity[0] - pad_x).max(0.0),
        (identity[1] - 125.0).max(0.0),
        page.width.min(identity[2] + pad_x),
        page.height.min(identity[3] + 135.0),
    ];
    let mut words: Vec<&crate::flyer::parse::Word> = page
        .words
        .iter()
        .filter(|w| {
            let cx = (w.bbox[0] + w.bbox[2]) / 2.0;
            let cy = (w.bbox[1] + w.bbox[3]) / 2.0;
            region[0] <= cx && cx <= region[2] && region[1] <= cy && cy <= region[3]
        })
        .collect();
    let key = |w: &crate::flyer::parse::Word| {
        (
            if w.block_no >= 0 { w.block_no as f64 } else { 1e9 },
            if w.line_no >= 0 { w.line_no as f64 } else { round_to(w.bbox[1], 1) },
            if w.word_no >= 0 { w.word_no as f64 } else { w.bbox[0] },
        )
    };
    words.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        cmp_f64(ka.0, kb.0).then(cmp_f64(ka.1, kb.1)).then(cmp_f64(ka.2, kb.2))
    });
    (words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join("\n"), region)
}

fn expanded_price_evidence(doc: &ProofDocument, page_no: Option<i64>, bbox: Option<BBox>) -> Option<(String, BBox)> {
    let (page_no, b) = (page_no?, bbox?);
    let page = doc.pages.iter().find(|p| p.page_no == page_no)?;
    let region = [(b[0] - 140.0).max(0.0), (b[1] - 70.0).max(0.0), page.width.min(b[2] + 140.0), page.height.min(b[3] + 70.0)];
    let mut words: Vec<&crate::flyer::parse::Word> = page
        .words
        .iter()
        .filter(|w| {
            let cx = (w.bbox[0] + w.bbox[2]) / 2.0;
            let cy = (w.bbox[1] + w.bbox[3]) / 2.0;
            region[0] <= cx && cx <= region[2] && region[1] <= cy && cy <= region[3]
        })
        .collect();
    words.sort_by(|a, b| cmp_f64(round_to(a.bbox[1], 1), round_to(b.bbox[1], 1)).then(cmp_f64(a.bbox[0], b.bbox[0])));
    Some((words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join("\n"), region))
}

fn contexts(doc: &ProofDocument, cells: &[FlyerCell]) -> Vec<Context> {
    let mut out = Vec::new();
    for page in &doc.pages {
        let mut blocks: Vec<(i64, Vec<&crate::flyer::parse::Word>)> = Vec::new();
        let mut lines: Vec<((i64, i64), Vec<&crate::flyer::parse::Word>)> = Vec::new();
        let mut block_index: HashMap<i64, usize> = HashMap::new();
        let mut line_index: HashMap<(i64, i64), usize> = HashMap::new();
        for word in &page.words {
            if word.block_no < 0 {
                continue;
            }
            let bi = *block_index.entry(word.block_no).or_insert_with(|| {
                blocks.push((word.block_no, Vec::new()));
                blocks.len() - 1
            });
            blocks[bi].1.push(word);
            let key = (word.block_no, word.line_no);
            let li = *line_index.entry(key).or_insert_with(|| {
                lines.push((key, Vec::new()));
                lines.len() - 1
            });
            lines[li].1.push(word);
        }
        let groups = blocks.into_iter().map(|(_, m)| (m, 3)).chain(lines.into_iter().map(|(_, m)| (m, 2)));
        for (mut members, priority) in groups {
            members.sort_by(|a, b| a.line_no.cmp(&b.line_no).then(a.word_no.cmp(&b.word_no)).then(cmp_f64(a.bbox[0], b.bbox[0])));
            let identity = union_bbox(members.iter().map(|w| w.bbox));
            let (evidence, region) = spatial_evidence(page, identity);
            out.push(Context {
                page: page.page_no,
                search_text: members.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
                evidence_text: evidence,
                bbox: Some(region),
                priority,
            });
        }
        let text_lines: Vec<&str> = crate::pystr::splitlines(&page.text).into_iter().map(crate::pystr::strip).filter(|l| !l.is_empty()).collect();
        for (index, line) in text_lines.iter().enumerate() {
            let window = text_lines[index.saturating_sub(2)..(index + 5).min(text_lines.len())].join("\n");
            out.push(Context { page: page.page_no, search_text: line.to_string(), evidence_text: window, bbox: None, priority: 0 });
        }
    }
    for cell in cells {
        let text = cell.texts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join("\n");
        if !text.is_empty() {
            out.push(Context { page: cell.page, search_text: text.clone(), evidence_text: text, bbox: Some(cell.bbox), priority: 1 });
        }
    }
    out
}

// --- kết quả -------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct MatchResult {
    pub record: ListRecord,
    pub score: f64,
    pub matched_text: String,
    pub context_text: String,
    pub page: Option<i64>,
    pub bbox: Option<BBox>,
    pub price_hit: bool,
    pub price_complete: bool,
    pub price_checkable: bool,
    pub price_nearby: bool,
    pub price_reason: String,
    pub price_hold: bool,
    pub price_crosscheck: String,
    pub price_crosscheck_note: String,
    pub expected_price_label: String,
    pub image_hit: bool,
    pub name_decision: String,
    pub required_name_anchor: String,
    pub rejected_candidate: String,
    pub rejected_variant: String,
    pub replacement_pair_id: Option<String>,
    pub face: String,
    pub source_name: String,
    pub source_sha256: String,
    /// Mã khác giải thích trọn hơn ô bằng chứng đang chọn (ô thuộc sản phẩm khác), không thì rỗng.
    pub evidence_owner: String,
}

impl MatchResult {
    pub fn new(record: ListRecord) -> Self {
        MatchResult {
            record,
            score: 0.0,
            matched_text: String::new(),
            context_text: String::new(),
            page: None,
            bbox: None,
            price_hit: false,
            price_complete: false,
            price_checkable: false,
            price_nearby: false,
            price_reason: String::new(),
            price_hold: false,
            price_crosscheck: String::new(),
            price_crosscheck_note: String::new(),
            expected_price_label: String::new(),
            image_hit: false,
            name_decision: String::new(),
            required_name_anchor: String::new(),
            rejected_candidate: String::new(),
            rejected_variant: String::new(),
            replacement_pair_id: None,
            face: String::new(),
            source_name: String::new(),
            source_sha256: String::new(),
            evidence_owner: String::new(),
        }
    }

    /// Trục đối chiếu là TÊN; giá chỉ giữ 🟢 lại ở ② khi List có giá mà ô không có.
    pub fn status(&self) -> &'static str {
        if self.score >= AUTO_MATCH && !self.price_hold {
            return "found";
        }
        if self.price_hold || self.score >= REVIEW_BAND || self.image_hit {
            return "review";
        }
        "missing"
    }
}

#[derive(Clone, Debug)]
pub struct ReverseMatchResult {
    pub product: FlyerProduct,
    pub record: Option<ListRecord>,
    pub status: String,
    pub best_score: f64,
    pub second_best_score: f64,
    pub score_margin: f64,
    pub differences: Vec<FieldDifference>,
    pub exemption_id: String,
    pub replacement_pair_id: Option<String>,
    pub duplicate_group_id: Option<String>,
    pub variant_only: bool,
    /// Khối chữ chỉ được chữ List phủ (xuất xứ/hãng, mô tả 商品機能), không có tên sản phẩm của mã:
    /// không phải đăng nhầm, nhưng không chứng minh mã đã được đăng.
    pub fragment_only: bool,
}

impl ReverseMatchResult {
    pub fn new(product: FlyerProduct) -> Self {
        ReverseMatchResult {
            product,
            record: None,
            status: "unclassified".into(),
            best_score: 0.0,
            second_best_score: 0.0,
            score_margin: 0.0,
            differences: Vec::new(),
            exemption_id: String::new(),
            replacement_pair_id: None,
            duplicate_group_id: None,
            variant_only: false,
            fragment_only: false,
        }
    }

    pub fn evidence(&self) -> EvidenceRef {
        self.product.evidence()
    }
}

pub type MatchRef = Rc<RefCell<MatchResult>>;
pub type ReverseRef = Rc<RefCell<ReverseMatchResult>>;

fn shared<T>(value: T) -> Rc<RefCell<T>> {
    Rc::new(RefCell::new(value))
}

fn contains<T>(items: &[Rc<RefCell<T>>], item: &Rc<RefCell<T>>) -> bool {
    items.iter().any(|x| Rc::ptr_eq(x, item))
}

#[derive(Debug, Default)]
pub struct ReconcileResult {
    pub matches: Vec<MatchRef>,
    pub missing: Vec<MatchRef>,
    pub review: Vec<MatchRef>,
    pub price_mismatches: Vec<MatchRef>,
    pub defect_links: Vec<(Defect, Option<ListRecord>, String)>,
    pub pages_checked: Vec<i64>,
    pub inventory: Option<InventoryResult>,
    pub reverse_matches: Vec<ReverseRef>,
    pub not_in_active_list: Vec<ReverseRef>,
    pub not_applicable_to_job: Vec<ReverseRef>,
    pub attribute_mismatches: Vec<ReverseRef>,
    pub duplicates: Vec<ReverseRef>,
    pub reverse_review: Vec<ReverseRef>,
    pub reverse_shadow: Vec<ReverseRef>,
    pub exemptions: Vec<ReverseRef>,
    /// Thứ tự trang theo lần xuất hiện đầu tiên, như dict Python.
    pub unclassified_by_page: Vec<(i64, Vec<FlyerProduct>)>,
    pub replacement_events: i64,
    pub found_on_companion: Vec<MatchRef>,
    pub also_on_companion: BTreeSet<String>,
    pub companion_face: String,
    pub companion_proof: String,
    pub companion_coverage: Option<EvidenceRef>,
}

impl ReconcileResult {
    pub fn unclassified_count(&self) -> usize {
        self.unclassified_by_page.iter().map(|(_, items)| items.len()).sum()
    }

    pub fn stats(&self) -> Vec<(String, Value)> {
        let incomplete_cells = self
            .defect_links
            .iter()
            .filter(|(d, _, level)| (d.kind == "price_placeholder" || d.kind == "empty_cell") && level != "YELLOW")
            .count();
        let missing_images = self.defect_links.iter().filter(|(d, _, _)| d.kind == "gray_block").count();
        let deferred = self.defect_links.iter().filter(|(d, _, level)| level == "YELLOW" && d.kind != "gray_block").count();
        let mut stats: Vec<(String, Value)> = vec![
            ("found".into(), Value::from(self.matches.len())),
            ("review".into(), Value::from(self.review.len())),
            ("missing".into(), Value::from(self.missing.len())),
            ("price_mismatches".into(), Value::from(self.price_mismatches.len())),
            ("defects".into(), Value::from(self.defect_links.len())),
            ("flyer_products".into(), Value::from(self.inventory.as_ref().map(|i| i.products.len()).unwrap_or(0))),
            ("not_in_active_list".into(), Value::from(self.not_in_active_list.len())),
            ("not_applicable_to_job".into(), Value::from(self.not_applicable_to_job.len())),
            ("attribute_mismatches".into(), Value::from(self.attribute_mismatches.len())),
            ("duplicate_on_flyer".into(), Value::from(self.duplicates.len())),
            ("reverse_review".into(), Value::from(self.reverse_review.len())),
            ("unclassified_flyer_cells".into(), Value::from(self.unclassified_count())),
            ("replacement_events".into(), Value::from(self.replacement_events)),
            ("reverse_shadow".into(), Value::from(self.reverse_shadow.len())),
            ("publication_exemptions".into(), Value::from(self.exemptions.len())),
            ("listing_omissions".into(), Value::from(self.missing.len())),
            (
                "erroneous_listings".into(),
                Value::from(self.price_mismatches.len() + self.not_in_active_list.len() + self.not_applicable_to_job.len() + self.attribute_mismatches.len()),
            ),
            ("incomplete_cells".into(), Value::from(incomplete_cells)),
            ("missing_images".into(), Value::from(missing_images)),
            ("defects_needing_confirmation".into(), Value::from(deferred)),
        ];
        if !self.companion_proof.is_empty() {
            stats.push(("found_on_other_face".into(), Value::from(self.found_on_companion.len())));
            stats.push(("found_on_both_faces".into(), Value::from(self.also_on_companion.len())));
            stats.push(("companion_proof".into(), Value::from(self.companion_proof.clone())));
            stats.push(("companion_face".into(), Value::from(self.companion_face.clone())));
        }
        if let Some(inventory) = &self.inventory {
            for (key, value) in inventory.stats() {
                upsert(&mut stats, key, value);
            }
        }
        stats
    }
}

/// `dict.update` giữ vị trí khoá đã có.
pub fn upsert(pairs: &mut Vec<(String, Value)>, key: String, value: Value) {
    match pairs.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => pairs.push((key, value)),
    }
}

// --- chiều List → tờ rơi --------------------------------------------------------------

/// Điểm tên của mọi (record, context) — phần nặng nhất, chạy song song theo record.
fn score_records(records: &[ListRecord], contexts: &[Context]) -> Vec<Vec<NameDetail>> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(records.len().max(1));
    let chunk = records.len().div_ceil(threads.max(1)).max(1);
    let texts: Vec<&str> = contexts.iter().map(|c| c.search_text.as_str()).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = records
            .chunks(chunk)
            .map(|part| {
                let texts = &texts;
                scope.spawn(move || part.iter().map(|record| texts.iter().map(|t| record_name_detail(record, t)).collect::<Vec<_>>()).collect::<Vec<_>>())
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("luồng chấm điểm tên")).collect()
    })
}

/// List → tờ rơi: tìm tên rồi kiểm toàn bộ dạng giá trong cùng ngữ cảnh. `owners` là mọi mã List đang
/// hiệu lực (kể cả ngoài job): ô mà mã khác giải thích trọn hơn thì không làm bằng chứng cho mã này.
pub fn direction_2(
    records: &[ListRecord],
    owners: &[ListRecord],
    doc: &ProofDocument,
    cells: &[FlyerCell],
    store_code: Option<&str>,
    edition_map: Option<&EditionMap>,
) -> ReconcileResult {
    let mut result = ReconcileResult { pages_checked: doc.pages.iter().map(|p| p.page_no).collect(), ..Default::default() };
    let contexts = contexts(doc, cells);
    let all_text = doc.all_text();
    let details = score_records(records, &contexts);
    let owner_texts: Vec<Rc<RecordText>> = owners.iter().map(record_text).collect();
    let owner_uids: Vec<String> = owners.iter().map(ListRecord::uid).collect();
    let job_uids: HashSet<String> = records.iter().map(ListRecord::uid).collect();
    let in_job = |index: usize| job_uids.contains(&owner_uids[index]);
    let mut claims_cache: HashMap<usize, Rc<Vec<(usize, PieceClaim)>>> = HashMap::new();
    for (record, record_details) in records.iter().zip(details) {
        let expected = expected_price(record, store_code, edition_map);
        let own_text = record_text(record);
        let own_uid = record.uid();
        let mut best = MatchResult::new(record.clone());
        // Thứ hạng: điểm tên, đủ giá, số cụm tên trong ô do chính mã giải thích, loại ngữ cảnh.
        let mut best_rank = (-1.0f64, -1i64, -1i64, -1i64);
        let mut semantic: Option<(f64, usize, NameDetail)> = None;
        // Ô có điểm cao nhất bị loại vì thuộc mã khác: (điểm, ngữ cảnh, mã chiếm ô).
        let mut owned: Option<(f64, usize, usize)> = None;
        let mut best_index: Option<usize> = None;
        for (index, (context, detail)) in contexts.iter().zip(record_details).enumerate() {
            let score = detail.score;
            if !detail.decision.is_empty() && semantic.as_ref().is_none_or(|(strength, _, _)| detail.rejection_strength > *strength) {
                semantic = Some((detail.rejection_strength, index, detail.clone()));
            }
            // Giá chỉ ảnh hưởng thứ hạng khi điểm tên bằng hoặc cao hơn — bỏ qua sớm.
            if score < best_rank.0 {
                continue;
            }
            // Tỉ lệ (‰) cụm của ô do chính mã giải thích: ô gọn đúng sản phẩm thắng khối lớn gom nhiều sản phẩm.
            let mut explained = 0i64;
            if score >= REVIEW_BAND {
                let pieces = name_pieces(&context.search_text);
                let claim = piece_claim(&own_text, &pieces);
                let claims = claims_cache.entry(index).or_insert_with(|| Rc::new(context_claims(&pieces, &owner_texts))).clone();
                let others: Vec<(usize, PieceClaim)> = claims.iter().filter(|(i, _)| owner_uids[*i] != own_uid).cloned().collect();
                if let Some(owner) = dominating_owner(&claim, &others, in_job) {
                    if owned.as_ref().is_none_or(|(s, _, _)| score > *s) {
                        owned = Some((score, index, owner));
                    }
                    continue;
                }
                explained = (claim.explained.len() * 1000 / pieces.len().max(1)) as i64;
            }
            let (complete, reason) = check_expected_price(&expected, &context.evidence_text);
            let rank = (score, i64::from(complete), explained, context.priority);
            if rank.0 > best_rank.0 || (rank.0 == best_rank.0 && (rank.1, rank.2, rank.3) > (best_rank.1, best_rank.2, best_rank.3)) {
                best_rank = rank;
                best_index = Some(index);
                best = MatchResult {
                    score,
                    matched_text: context.search_text.clone(),
                    context_text: context.evidence_text.clone(),
                    page: Some(context.page),
                    bbox: context.bbox,
                    price_complete: complete,
                    price_reason: reason,
                    ..MatchResult::new(record.clone())
                };
            }
        }
        // Ô điểm thấp (dưới ②) chưa qua chốt sở hữu: ghi lại nếu ô thuộc mã khác, để khi mã được chiều tờ rơi →
        // List xác nhận thì không in ô của sản phẩm khác làm bằng chứng.
        if let Some(index) = best_index.filter(|_| best.score < REVIEW_BAND) {
            let pieces = name_pieces(&contexts[index].search_text);
            let claim = piece_claim(&own_text, &pieces);
            let claims = claims_cache.entry(index).or_insert_with(|| Rc::new(context_claims(&pieces, &owner_texts))).clone();
            let others: Vec<(usize, PieceClaim)> = claims.iter().filter(|(i, _)| owner_uids[*i] != own_uid).cloned().collect();
            if let Some(owner) = dominating_owner(&claim, &others, in_job) {
                best.evidence_owner = format!("{} {}", owners[owner].key(), owners[owner].name);
            }
        }
        best.expected_price_label = expected.label.clone();
        best.price_checkable = expected.checkable();
        if best.price_checkable && !best.price_complete {
            if let Some((text, region)) = expanded_price_evidence(doc, best.page, best.bbox) {
                if check_expected_price(&expected, &text).0 {
                    best.price_nearby = true;
                    best.price_reason = "đủ giá trong vùng lân cận rộng nhưng chưa chắc thuộc đúng ô".into();
                    best.context_text = text;
                    best.bbox = Some(region);
                }
            }
        }
        let (state, note) = price_crosscheck(doc, &best, &expected);
        best.price_crosscheck = state.into();
        best.price_crosscheck_note = note;
        tiers_seen_complete(doc, &mut best, &expected);
        let numbers = number_tokens(&best.context_text);
        best.price_hit = expected.numbers.iter().any(|n| numbers.contains(n));
        best.image_hit = record.image_ids.iter().any(|id| !id.is_empty() && all_text.contains(id.as_str()));
        let status = best.status();
        if status == "missing" {
            if let Some((_, index, detail)) = semantic {
                best.name_decision = detail.decision;
                best.required_name_anchor = detail.required_anchor;
                best.rejected_candidate = contexts[index].search_text.clone();
                best.rejected_variant = detail.matched_variant;
            } else if let Some((_, index, owner)) = owned {
                let owner = &owners[owner];
                best.name_decision = "owned_by_other_code".into();
                best.rejected_candidate = format!("{} → {} {}", contexts[index].search_text, owner.key(), owner.name);
            }
        }
        let item = shared(best);
        match status {
            "found" => result.matches.push(item),
            "review" => result.review.push(item),
            _ => result.missing.push(item),
        }
    }
    result
}

/// Ô chứa lỗi rộng hơn tỉ lệ này của trang coi là khung gom nhiều sản phẩm.
const LINK_CROWDED_CELL_RATIO: f64 = 0.08;
/// Đoạn thẳng ngắn hơn mức này không coi là đường chia ô.
const RULE_MIN_LENGTH: f64 = 15.0;
/// Độ lệch tối đa để coi một đoạn là thẳng đứng/nằm ngang; cũng là độ dày tối đa của vạch.
const RULE_TOLERANCE: f64 = 4.0;

/// Đường chia ô của một trang: dọc (x, y0, y1) và ngang (y, x0, x1), hệ trên-trái.
#[derive(Default)]
struct PageRules {
    vertical: Vec<(f64, f64, f64)>,
    horizontal: Vec<(f64, f64, f64)>,
}

fn page_rules(doc: &ProofDocument, page_no: i64) -> PageRules {
    let mut rules = PageRules::default();
    let Ok(page) = doc.odl.page(page_no) else { return rules };
    let mut add = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let (w, h) = ((x1 - x0).abs(), (y1 - y0).abs());
        if w <= RULE_TOLERANCE && h >= RULE_MIN_LENGTH {
            rules.vertical.push(((x0 + x1) / 2.0, y0.min(y1), y0.max(y1)));
        } else if h <= RULE_TOLERANCE && w >= RULE_MIN_LENGTH {
            rules.horizontal.push(((y0 + y1) / 2.0, x0.min(x1), x0.max(x1)));
        }
    };
    for path in &page.paths {
        // Vạch vẽ bằng hình chữ nhật mảnh (cả tô lẫn nét).
        add(path.bbox[0], path.bbox[1], path.bbox[2], path.bbox[3]);
        // Từng đoạn thẳng của đường gấp khúc (lưới kẻ thường là một path nhiều đoạn).
        for (op, p) in &path.segments {
            if op == "l" && p.len() >= 4 {
                add(p[0], p[1], p[2], p[3]);
            }
        }
    }
    rules
}

/// Ô thật quanh lỗi: đường chia gần nhất ở bốn phía (nằm ngoài lỗi, phủ qua tâm lỗi),
/// không vượt khung vector chứa lỗi. `None` khi một phía không có đường chia riêng — ô
/// không khép kín (sản phẩm chung nền, không kẻ ô) thì không đoán.
fn grid_cell(rules: &PageRules, b: &BBox, frame: &BBox) -> Option<BBox> {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let covers = |lo: f64, hi: f64, v: f64| lo - RULE_TOLERANCE <= v && v <= hi + RULE_TOLERANCE;
    let mut cell = [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY];
    for &(x, y0, y1) in &rules.vertical {
        if covers(y0, y1, cy) {
            if x < b[0] - 1.0 && x > cell[0] {
                cell[0] = x;
            }
            if x > b[2] + 1.0 && x < cell[2] {
                cell[2] = x;
            }
        }
    }
    for &(y, x0, x1) in &rules.horizontal {
        if covers(x0, x1, cx) {
            if y < b[1] - 1.0 && y > cell[1] {
                cell[1] = y;
            }
            if y > b[3] + 1.0 && y < cell[3] {
                cell[3] = y;
            }
        }
    }
    if cell.iter().any(|v| v.is_infinite()) {
        return None;
    }
    // Đường chia nằm ngoài khung chứa lỗi không phải của ô này.
    let inside = cell[0] >= frame[0] - RULE_TOLERANCE
        && cell[1] >= frame[1] - RULE_TOLERANCE
        && cell[2] <= frame[2] + RULE_TOLERANCE
        && cell[3] <= frame[3] + RULE_TOLERANCE;
    inside.then_some(cell)
}

/// Trong ô có sản phẩm khác đã khớp ⑤ (giá lớn thường là nét vector, không đọc được ¥).
fn holds_claimed(claimed: &[(i64, BBox)], page_no: i64, cell: &BBox) -> bool {
    claimed.iter().any(|(page, b)| {
        let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        *page == page_no && cell[0] <= cx && cx <= cell[2] && cell[1] <= cy && cy <= cell[3]
    })
}

/// Trong ô còn giá ¥ nằm ngoài lỗi → ô gom cả sản phẩm khác.
fn has_other_price(doc: &ProofDocument, page_no: i64, cell: &BBox, defect: &BBox) -> bool {
    doc.pages.iter().filter(|p| p.page_no == page_no).flat_map(|p| &p.words).any(|word| {
        let cx = (word.bbox[0] + word.bbox[2]) / 2.0;
        let cy = (word.bbox[1] + word.bbox[3]) / 2.0;
        let in_cell = cell[0] <= cx && cx <= cell[2] && cell[1] <= cy && cy <= cell[3];
        let in_defect = defect[0] - 5.0 <= cx && cx <= defect[2] + 5.0 && defect[1] - 5.0 <= cy && cy <= defect[3] + 5.0;
        let text = word.text.trim_start();
        in_cell && !in_defect && (text.starts_with('¥') || text.starts_with('￥')) && text.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
    })
}

fn rect_area(b: &BBox) -> f64 {
    (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0)
}

/// Chữ có tâm nằm trong ô.
fn words_inside(doc: &ProofDocument, page_no: i64, cell: &BBox) -> String {
    let mut out: Vec<&str> = Vec::new();
    for page in doc.pages.iter().filter(|p| p.page_no == page_no) {
        for word in &page.words {
            let cx = (word.bbox[0] + word.bbox[2]) / 2.0;
            let cy = (word.bbox[1] + word.bbox[3]) / 2.0;
            if cell[0] <= cx && cx <= cell[2] && cell[1] <= cy && cy <= cell[3] {
                out.push(&word.text);
            }
        }
    }
    out.join(" ")
}

/// Tờ rơi → List: chỉ gắn lỗi khi cùng cell có tên sản phẩm.
pub fn direction_1(
    defects: &[Defect],
    records: &[ListRecord],
    doc: &ProofDocument,
    cells: &[FlyerCell],
    store_code: Option<&str>,
    edition_map: Option<&EditionMap>,
    claimed: &[(i64, BBox)],
) -> Vec<(Defect, Option<ListRecord>, String)> {
    let mut links = Vec::new();
    let mut rules_by_page: HashMap<i64, PageRules> = HashMap::new();
    for defect in defects {
        let mut defect = defect.clone();
        let mut standalone: Option<&str> = None;
        if defect.kind == "price_placeholder" {
            let value = nfkc(&defect.value);
            let value = crate::pystr::strip(&value);
            let glyph_suspect = doc.pages.iter().any(|p| p.page_no == defect.page && p.glyph.as_ref().is_some_and(|g| g.suspect()));
            if defect.has_render_evidence() || ((value.starts_with('¥') || value.starts_with('￥')) && !glyph_suspect) {
                standalone = Some("RED");
            }
        } else if defect.kind == "empty_cell" && !defect.needs_review {
            standalone = Some("RED");
        }
        let cx = (defect.bbox[0] + defect.bbox[2]) / 2.0;
        let cy = (defect.bbox[1] + defect.bbox[3]) / 2.0;
        let containing: Vec<&FlyerCell> = cells
            .iter()
            .filter(|c| c.page == defect.page && c.bbox[0] <= cx && cx <= c.bbox[2] && c.bbox[1] <= cy && cy <= c.bbox[3])
            .collect();
        if containing.is_empty() {
            links.push((defect, None, standalone.unwrap_or("YELLOW").to_string()));
            continue;
        }
        let area = |c: &FlyerCell| (c.bbox[2] - c.bbox[0]) * (c.bbox[3] - c.bbox[1]);
        let cell = containing.iter().copied().fold(None::<&FlyerCell>, |best, c| match best {
            Some(b) if area(b) <= area(c) => Some(b),
            _ => Some(c),
        });
        let cell = cell.unwrap();
        // Khung vector lớn gom nhiều sản phẩm: chữ của cả khung gắn nhầm lỗi sang sản phẩm
        // khác (1010 mặt B: ô ¥000 「加食 カテ割含む」 bị gắn サッポロ一番). Khi đó chỉ đọc chữ
        // trong ô thật do đường kẻ chia ô bao quanh lỗi; không khép được ô nhỏ thì không đoán.
        let page_area = doc.pages.iter().find(|p| p.page_no == defect.page).map(|p| (p.width * p.height).max(1.0)).unwrap_or(1.0);
        let context = if area(cell) / page_area > LINK_CROWDED_CELL_RATIO {
            let rules = rules_by_page.entry(defect.page).or_insert_with(|| page_rules(doc, defect.page));
            match grid_cell(rules, &defect.bbox, &cell.bbox) {
                Some(grid)
                    if rect_area(&grid) / page_area <= LINK_CROWDED_CELL_RATIO
                        && !(defect.kind == "price_placeholder"
                            && (has_other_price(doc, defect.page, &grid, &defect.bbox) || holds_claimed(claimed, defect.page, &grid))) =>
                {
                    normalize_name(&words_inside(doc, defect.page, &grid))
                }
                _ => String::new(),
            }
        } else {
            normalize_name(&cell.texts.join(" "))
        };
        if context.is_empty() {
            links.push((defect, None, standalone.unwrap_or("YELLOW").to_string()));
            continue;
        }
        let mut best: Option<&ListRecord> = None;
        let mut best_score = 0.0;
        for record in records {
            let score = record_name_detail(record, &context).score;
            if score > best_score {
                best = Some(record);
                best_score = score;
            }
        }
        let official = best.is_some_and(|b| expected_price(b, store_code, edition_map).checkable());
        if best.is_some() && best_score >= REVIEW_BAND && official {
            defect.needs_review = defect.needs_review || cell.needs_review();
            let level = if cell.needs_review() {
                if let Some(level) = standalone {
                    links.push((defect, None, level.to_string()));
                    continue;
                }
                "YELLOW"
            } else if defect.kind == "gray_block" {
                "IMAGE"
            } else {
                "RED"
            };
            links.push((defect, best.cloned(), level.to_string()));
        } else if let Some(level) = standalone {
            links.push((defect, None, level.to_string()));
        } else {
            let linked = if best_score >= REVIEW_BAND { best.cloned() } else { None };
            links.push((defect, linked, "YELLOW".to_string()));
        }
    }
    links
}

// --- chiều tờ rơi → List --------------------------------------------------------------

/// Bí danh phía flyer: từng đoạn chữ của ô, không phải chuỗi nối cả ô.
pub fn product_aliases(product: &FlyerProduct) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let sources: Vec<&String> =
        if product.name_candidates.is_empty() { vec![&product.name] } else { product.name_candidates.iter().collect() };
    for source in sources.into_iter().chain(std::iter::once(&product.name)) {
        for alias in name_aliases(source) {
            if !alias.is_empty() && !out.contains(&alias) {
                out.push(alias);
            }
        }
    }
    if out.is_empty() {
        let canonical = compact_name(&match_name(&product.canonical_name));
        if !canonical.is_empty() {
            out.push(canonical);
        }
    }
    out
}

fn has_stable_identity(product: &FlyerProduct, record: Option<&ListRecord>) -> bool {
    let Some(record) = record else { return false };
    (!product.product_id.is_empty() && !record.product_id.is_empty() && product.product_id == record.product_id)
        || (!product.barcode.is_empty() && !record.barcode.is_empty() && product.barcode == record.barcode)
}

fn same_visual_occurrence(left: &FlyerProduct, right: &FlyerProduct) -> bool {
    if left.page != right.page {
        return false;
    }
    let (l, r) = (left.bbox, right.bbox);
    let iw = (l[2].min(r[2]) - l[0].max(r[0])).max(0.0);
    let ih = (l[3].min(r[3]) - l[1].max(r[1])).max(0.0);
    let la = (l[2] - l[0]).max(0.0) * (l[3] - l[1]).max(0.0);
    let ra = (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let smaller = la.min(ra);
    smaller != 0.0 && iw * ih / smaller >= 0.80
}

fn can_prove_duplicate(reverse: &ReverseMatchResult) -> bool {
    reverse.record.is_some()
        && !reverse.variant_only
        && !reverse.fragment_only
        && (reverse.product.verified_product_zone || has_stable_identity(&reverse.product, reverse.record.as_ref()))
}

fn reverse_name_score(product: &FlyerProduct, record: &ListRecord) -> f64 {
    if !product.product_id.is_empty() && !record.product_id.is_empty() && product.product_id == record.product_id {
        return 101.0;
    }
    if !product.barcode.is_empty() && !record.barcode.is_empty() && product.barcode == record.barcode {
        return 101.0;
    }
    let left = product_aliases(product);
    let right = record_alias_entries(record);
    left.iter()
        .flat_map(|a| right.iter().filter(|b| b.usable_for(a)).map(move |b| symmetric_name_similarity(a, &b.name)))
        .fold(0.0, f64::max)
}

fn product_contexts(product: &FlyerProduct) -> Vec<&str> {
    [product.raw_text.as_str(), product.name.as_str()].into_iter().filter(|t| !t.is_empty()).collect()
}

thread_local! {
    static FEATURE_CACHE: RefCell<HashMap<String, Rc<Vec<String>>>> = RefCell::new(HashMap::new());
}

/// Nội dung mục `＜商品機能＞` và xuất xứ/hãng của trang List (dạng compact, ≥4 ký tự).
///
/// Ô tên có thể chỉ ghi một ví dụ (`豚肉しゃぶしゃぶ用 <一例として> ・国産豚 肩ロース…`)
/// còn các biến thể khác trên tờ rơi (`・国産豚もも…`, `・鹿児島県産 黒豚もも…`) nằm ở
/// mục này. Khối chữ trên tờ rơi nằm gọn trong một mục như vậy là đã được List phủ.
pub fn feature_aliases(record: &ListRecord) -> Rc<Vec<String>> {
    let key = format!("{}\u{1}{}", record.uid(), record.source_file);
    if let Some(hit) = FEATURE_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let mut out = Vec::new();
    // Mã đã hủy không phủ được chữ trên tờ rơi: câu chung (`となります。`) trong trang của
    // mã hủy từng biến chú thích thành `not_applicable_to_job` giả.
    let usable = !record.cancelled_any();
    if let Some(start) = record.raw_text.find("＜商品機能＞").filter(|_| usable) {
        let body = &record.raw_text[start + "＜商品機能＞".len()..];
        // Mục kết thúc ở tiêu đề `＜…＞` kế tiếp hoặc ở dòng đầu của phần khung cố định.
        let end = ["＜", "日替", "販促商品リスト"].iter().filter_map(|m| body.find(m)).min().unwrap_or(body.len());
        // Chữ trong ô bị ngắt dòng giữa từ (`しゃぶし\nゃぶ用`): nối lại rồi so cả mục, vì
        // mục này có thể là danh sách `・…` hoặc câu mô tả (`焼き上げ後、冷凍せずにお届け!`).
        let joined: String = body[..end].split(['\n', '\r']).collect();
        let compact = compact_name(&match_name(&joined));
        if clen(&compact) >= CONTAINED_MIN_CHARS {
            out.push(compact);
        }
    }
    // Xuất xứ/hãng in thành khối riêng trên tờ rơi (`熊本県産 (味咲グループより)`).
    let origin = compact_name(&record.maker_or_origin);
    if usable && clen(&origin) >= CONTAINED_MIN_CHARS && !out.contains(&origin) {
        out.push(origin);
    }
    let out = Rc::new(out);
    FEATURE_CACHE.with(|c| c.borrow_mut().insert(key, out.clone()));
    out
}

/// Độ dài đoạn chung liên tiếp dài nhất của hai chuỗi.
fn longest_common_run(a: &[char], b: &[char]) -> usize {
    let mut best = 0;
    let mut previous = vec![0usize; b.len() + 1];
    for &x in a {
        let mut current = vec![0usize; b.len() + 1];
        for (j, &y) in b.iter().enumerate() {
            if x == y {
                current[j + 1] = previous[j] + 1;
                best = best.max(current[j + 1]);
            }
        }
        previous = current;
    }
    best
}

/// Khối chữ được mục 商品機能 phủ chỉ là biến thể hợp lệ khi có chung TÊN HÀNG với mã List
/// (`黒豚もも しゃぶしゃぶ用` ↔ `豚肉しゃぶしゃぶ用 …`). Xuất xứ/hãng của mã không tính là tên hàng.
fn shares_product_name(compact: &str, record: &ListRecord) -> bool {
    let origin = compact_name(&record.maker_or_origin);
    let text: Vec<char> = if clen(&origin) >= 2 { compact.replace(&origin, "|") } else { compact.to_string() }.chars().collect();
    record_alias_entries(record).iter().filter(|entry| entry.core.is_empty()).any(|entry| {
        let name: Vec<char> = entry.name.chars().collect();
        !name.is_empty() && longest_common_run(&text, &name) >= name.len().min(3)
    })
}

// --- quyền sở hữu ô: cụm tên của một ngữ cảnh do mã List nào giải thích ----------------

/// Ranh giới giữa các cụm tên trong một ô (khoảng trắng, bullet, `・`, ngoặc, dấu câu).
static PIECE_SPLIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\s　:：,，、/／|｜●○◆■□▲△★☆・･「」『』【】〈〉<>＜＞()（）!！?？※。~〜]+").unwrap());
/// Tỉ lệ ký tự của một cụm phải nằm trong chữ của mã List (tên, hãng/xuất xứ, 商品機能) để coi là mã đó
/// giải thích cụm.
const PIECE_EXPLAINED: f64 = 0.9;
/// Điểm tối đa khi tên List chỉ có trên tờ rơi dưới dạng dính thêm chữ phía sau thành tên khác
/// (`とまと` ↔ `とまと箱`): còn ở ② để người phụ trách xác nhận, không bao giờ ⑤.
pub const EXTENSION_CAP: f64 = 90.0;

thread_local! {
    static PIECE_CACHE: RefCell<HashMap<String, Rc<Vec<String>>>> = RefCell::new(HashMap::new());
    static RECORD_TEXT_CACHE: RefCell<HashMap<String, Rc<RecordText>>> = RefCell::new(HashMap::new());
}

/// Các cụm tên (compact) của một ngữ cảnh, đã bỏ nhãn 7PF, quy cách, số lượng và giá.
pub fn name_pieces(text: &str) -> Rc<Vec<String>> {
    if let Some(hit) = PIECE_CACHE.with(|c| c.borrow().get(text).cloned()) {
        return hit;
    }
    let clean = nfkc(&match_name(text));
    let clean = QUANTITY_TAIL_RE.replace_all(&clean, " ");
    let clean = QUANTITY_SUFFIX_RE.replace_all(&clean, " ");
    let clean = PRICE_RE.replace_all(&clean, " ");
    let mut out: Vec<String> = Vec::new();
    for part in PIECE_SPLIT_RE.split(&clean) {
        let piece = compact_name(part);
        if clen(&piece) >= 2 && piece.chars().any(|c| !c.is_ascii_digit()) && !out.contains(&piece) {
            out.push(piece);
        }
    }
    let out = Rc::new(out);
    PIECE_CACHE.with(|c| c.borrow_mut().insert(text.to_string(), out.clone()));
    out
}

/// Chữ của một mã List dùng để biết mã giải thích/chạm cụm nào.
struct RecordText {
    /// Tên (từng tên đối chiếu), hãng/xuất xứ, mục 商品機能 — dạng compact.
    texts: Vec<Vec<char>>,
    /// Bí danh tên của chính mã (không gồm tên ghép xuất xứ).
    cores: Vec<Vec<char>>,
    bigrams: HashSet<(char, char)>,
}

fn record_text(record: &ListRecord) -> Rc<RecordText> {
    let key = format!("{}\u{1}{}\u{1}{}\u{1}{}", record.uid(), record.source_file, record.name, record.maker_or_origin);
    if let Some(hit) = RECORD_TEXT_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let mut texts: Vec<Vec<char>> = Vec::new();
    let mut push = |text: String| {
        let chars: Vec<char> = text.chars().collect();
        if !chars.is_empty() && !texts.contains(&chars) {
            texts.push(chars);
        }
    };
    for name in base_match_names(record) {
        push(compact_name(&name));
    }
    push(compact_name(&record.maker_or_origin));
    for feature in feature_aliases(record).iter() {
        push(feature.clone());
    }
    let cores: Vec<Vec<char>> =
        record_alias_entries(record).into_iter().filter(|e| e.core.is_empty() && !e.name.is_empty()).map(|e| e.name.chars().collect()).collect();
    let bigrams = texts.iter().flat_map(|t| t.windows(2).map(|w| (w[0], w[1]))).collect();
    let out = Rc::new(RecordText { texts, cores, bigrams });
    RECORD_TEXT_CACHE.with(|c| c.borrow_mut().insert(key, out.clone()));
    out
}

impl RecordText {
    /// Gần như toàn bộ ký tự của cụm nằm trong chữ của mã (đoạn chung ≥2 ký tự).
    fn explains(&self, piece: &str) -> bool {
        let chars: Vec<char> = piece.chars().collect();
        if chars.len() < 2 || !chars.windows(2).any(|w| self.bigrams.contains(&(w[0], w[1]))) {
            return false;
        }
        let mut covered = vec![false; chars.len()];
        for text in &self.texts {
            for (i, _, n) in crate::difflib::matching_blocks(&chars, text) {
                if n >= 2 {
                    covered[i..i + n].iter_mut().for_each(|c| *c = true);
                }
            }
        }
        covered.iter().filter(|c| **c).count() as f64 >= PIECE_EXPLAINED * chars.len() as f64
    }

    /// Cụm có chứa tên của mã (đoạn chung ≥3 ký tự, hoặc trọn tên ngắn).
    fn touches(&self, piece: &str) -> bool {
        let chars: Vec<char> = piece.chars().collect();
        self.cores.iter().any(|core| longest_common_run(&chars, core) >= core.len().min(3))
    }

    /// Cụm có tên của mã ở cuối (chữ phía trước là hãng/xuất xứ/mô tả: `雪国ぶなしめじ`, `メキシコ産アボカド`).
    fn ends_piece(&self, piece: &str) -> bool {
        self.cores.iter().any(|core| core.len() >= 2 && piece.ends_with(&core.iter().collect::<String>()))
    }
}

/// Cụm của ngữ cảnh mà mã giải thích, và cụm có chạm tên mã.
#[derive(Clone, Debug, Default)]
pub struct PieceClaim {
    pub explained: Vec<usize>,
    pub touched: Vec<usize>,
}

fn piece_claim(text: &RecordText, pieces: &[String]) -> PieceClaim {
    let mut claim = PieceClaim::default();
    for (index, piece) in pieces.iter().enumerate() {
        if text.explains(piece) {
            claim.explained.push(index);
        }
        if text.touches(piece) {
            claim.touched.push(index);
        }
    }
    claim
}

/// Ô thuộc mã khác: có mã giải thích mọi cụm mà mã này dựa vào (cụm chạm tên + cụm mã này giải thích)
/// và giải thích nhiều cụm hơn (`とまと箱` thuộc 0208-00 とまと箱, không thuộc 0210-00 とまと; `むらせ 令和8年産
/// 茨城県産コシヒカリ` thuộc mã コシヒカリ, không thuộc mã 宮城ひとめぼれ). Ô bán nhiều mã (mỗi mã có tên riêng
/// trong ô) và mã trùng tên không bị loại. Trả chỉ số mã chiếm ô; nhiều mã ngang nhau thì ưu tiên mã thuộc
/// job (`preferred`), rồi mã đứng trước.
fn dominating_owner(own: &PieceClaim, others: &[(usize, PieceClaim)], preferred: impl Fn(usize) -> bool) -> Option<usize> {
    if own.touched.is_empty() {
        return None;
    }
    let need: BTreeSet<usize> = own.touched.iter().chain(&own.explained).copied().collect();
    others
        .iter()
        .filter(|(_, claim)| claim.explained.len() > own.explained.len() && need.iter().all(|i| claim.explained.contains(i)))
        .max_by_key(|(index, claim)| (claim.explained.len(), preferred(*index), std::cmp::Reverse(*index)))
        .map(|(index, _)| *index)
}

/// Mã thuộc job giải thích ít nhất bằng mã đang chọn (ngoài job) mọi cụm mà mã đó dựa vào; nhiều mã thì mã
/// giải thích nhiều cụm hơn, rồi mã đứng trước.
fn equal_job_owner(own: &PieceClaim, others: &[(usize, PieceClaim)], in_job: impl Fn(usize) -> bool) -> Option<usize> {
    if own.touched.is_empty() {
        return None;
    }
    let need: BTreeSet<usize> = own.touched.iter().chain(&own.explained).copied().collect();
    others
        .iter()
        .filter(|(index, claim)| in_job(*index) && claim.explained.len() >= own.explained.len() && need.iter().all(|i| claim.explained.contains(i)))
        .max_by_key(|(index, claim)| (claim.explained.len(), std::cmp::Reverse(*index)))
        .map(|(index, _)| *index)
}

/// Mọi mã chạm hoặc giải thích ít nhất một cụm của ngữ cảnh (lọc nhanh bằng cặp ký tự).
fn context_claims(pieces: &[String], owners: &[Rc<RecordText>]) -> Vec<(usize, PieceClaim)> {
    let piece_bigrams: Vec<HashSet<(char, char)>> =
        pieces.iter().map(|p| p.chars().collect::<Vec<_>>().windows(2).map(|w| (w[0], w[1])).collect()).collect();
    owners
        .iter()
        .enumerate()
        .filter(|(_, text)| piece_bigrams.iter().any(|b| b.iter().any(|g| text.bigrams.contains(g))))
        .map(|(index, text)| (index, piece_claim(text, pieces)))
        .filter(|(_, claim)| !claim.explained.is_empty())
        .collect()
}

/// Chấm điểm ngược bằng đúng hàm của chiều thuận. Phần thứ hai cho biết điểm có dựa trên chính tên sản
/// phẩm của mã không: `false` khi chỉ có chữ List *phủ* khối chữ (xuất xứ/hãng, mô tả 商品機能) — khối
/// đó không phải đăng nhầm, nhưng cũng không chứng minh mã List đã được đăng.
/// Khối chữ chỉ là một đoạn trong tên của mã, không trọn tên (`黒毛和牛` trong `黒毛和牛ローストビーフ`).
fn is_name_fragment(product: &FlyerProduct, record: &ListRecord) -> bool {
    let aliases = record_alias_entries(record);
    product_contexts(product).iter().any(|context| {
        [context.to_string(), QUANTITY_TAIL_RE.replace_all(context, "").into_owned()].iter().any(|variant| {
            let compact = compact_name(&match_name(variant));
            clen(&compact) >= CONTAINED_MIN_CHARS && aliases.iter().any(|a| a.name != compact && a.name.contains(&compact) && a.usable_for(&compact))
        })
    })
}

fn name_axis_match(product: &FlyerProduct, record: &ListRecord) -> (f64, bool) {
    if !product.product_id.is_empty() && !record.product_id.is_empty() && product.product_id == record.product_id {
        return (101.0, true);
    }
    if !product.barcode.is_empty() && !record.barcode.is_empty() && product.barcode == record.barcode {
        return (101.0, true);
    }
    let contexts = product_contexts(product);
    let aliases = record_alias_entries(record);
    let features = feature_aliases(record);
    let mut covered: Vec<String> = Vec::new();
    for context in &contexts {
        for variant in [context.to_string(), QUANTITY_TAIL_RE.replace_all(context, "").into_owned()] {
            let compact = compact_name(&match_name(&variant));
            if clen(&compact) < CONTAINED_MIN_CHARS {
                continue;
            }
            if aliases.iter().any(|a| !a.name.is_empty() && a.name.contains(&compact) && a.usable_for(&compact)) {
                return (100.0, true);
            }
            if features.iter().any(|a| !a.is_empty() && a.contains(&compact)) {
                covered.push(compact);
            }
        }
    }
    let score = contexts.iter().map(|c| record_name_detail(record, c).score).fold(0.0, f64::max);
    if covered.is_empty() {
        return (score, true);
    }
    (100.0, score >= AUTO_MATCH || covered.iter().any(|c| shares_product_name(c, record)))
}

fn variant_aliases_only(record: &ListRecord, aliases: &HashSet<String>) -> bool {
    for name in match_names(record) {
        let anchor = primary_name_anchor(&name);
        let anchored = !anchor.is_empty() && NAME_VARIANT_SPLIT_RE.is_match(&nfkc(&name));
        let name_alias_list = name_aliases(&name);
        for alias in aliases {
            if !name_alias_list.contains(alias) {
                continue;
            }
            if !anchored || alias.contains(&anchor) {
                return false;
            }
        }
    }
    true
}

fn covers_only_variant(product: &FlyerProduct, record: &ListRecord) -> bool {
    let contexts = product_contexts(product);
    if contexts.iter().any(|c| record_name_detail(record, c).score >= AUTO_MATCH) {
        return false;
    }
    let mut variant_only = false;
    for entry in match_name_entries(record) {
        let name = &entry.name;
        let aliases: Vec<String> = name_aliases(name).iter().map(|a| compact_name(a)).collect();
        let anchor = primary_name_anchor(name);
        let anchored = !anchor.is_empty() && NAME_VARIANT_SPLIT_RE.is_match(&nfkc(name));
        for context in &contexts {
            for variant in [context.to_string(), QUANTITY_TAIL_RE.replace_all(context, "").into_owned()] {
                let compact = compact_name(&match_name(&variant));
                if clen(&compact) < CONTAINED_MIN_CHARS {
                    continue;
                }
                if !entry.usable_for(&compact) || !aliases.iter().any(|a| !a.is_empty() && a.contains(&compact)) {
                    continue;
                }
                if !anchored || compact.contains(&anchor) || anchor.contains(&compact) {
                    return false;
                }
                variant_only = true;
            }
        }
    }
    variant_only
}

fn secondary_agreements(product: &FlyerProduct, record: &ListRecord, package_aliases: Option<&[(String, String)]>) -> i64 {
    let expected = extract_product_attributes(&format!("{} {}", match_name(&record.name), record.unit), package_aliases);
    let mut count = 0;
    for (field, value) in &expected {
        if compare_canonical(value, &canonical_value(product.attributes.get(*field))) == "equal" {
            count += 1;
        }
    }
    if !record.brand.is_empty() && !product.brand.is_empty() && compact_name(&record.brand) == compact_name(&product.brand) {
        count += 1;
    }
    if !record.product_type.is_empty() && !product.product_type.is_empty() && compact_name(&record.product_type) == compact_name(&product.product_type) {
        count += 1;
    }
    if check_expected_price(&expected_price(record, None, None), &product.raw_text).0 {
        count += 1;
    }
    count
}

fn is_exempt<'a>(product: &FlyerProduct, exemptions: &'a [PublicationExemption], doc: &ProofDocument, at: Option<PyDateTime>) -> Option<&'a PublicationExemption> {
    let issue = doc.edition.as_ref().map(|e| e.issue.clone()).unwrap_or_default();
    let edition = doc.edition.as_ref().map(|e| e.key()).unwrap_or_default();
    exemptions.iter().find(|e| e.matches(product, &issue, &edition, at))
}

fn unclassified(result: &mut ReconcileResult, product: &FlyerProduct) {
    match result.unclassified_by_page.iter_mut().find(|(p, _)| *p == product.page) {
        Some((_, items)) => items.push(product.clone()),
        None => result.unclassified_by_page.push((product.page, vec![product.clone()])),
    }
}

pub struct ReverseOptions<'a> {
    pub exemptions: &'a [PublicationExemption],
    pub thresholds: ReverseThresholds,
    pub snapshot_coverage: bool,
    pub job_scope_resolved: bool,
    /// Mã List ngoài danh sách bắt buộc nhưng chỉ cần xác nhận (ví dụ chỉ còn 1 cửa hàng của
    /// tờ rơi): tờ rơi đăng mã này thì là ②, không phải `not_applicable_to_job`.
    pub review_uids: Option<&'a HashSet<String>>,
    pub package_aliases: Option<&'a [(String, String)]>,
    pub exemption_as_of: Option<PyDateTime>,
    pub store_code: Option<&'a str>,
    pub edition_map: Option<&'a EditionMap>,
}

const HARD_FIELDS: &[&str] = &["product_id", "barcode", "brand", "product_type", "variant", "volume", "mass", "package"];

/// Điểm của từng sản phẩm với mọi bản ghi, kèm cờ "điểm dựa trên tên sản phẩm" — chạy song song theo sản phẩm.
fn score_products(products: &[FlyerProduct], records: &[ListRecord], name_axis: bool) -> Vec<Vec<(f64, bool)>> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(products.len().max(1));
    let chunk = products.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = products
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|product| {
                            records
                                .iter()
                                .map(|record| if name_axis { name_axis_match(product, record) } else { (reverse_name_score(product, record), true) })
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("luồng chấm điểm ngược")).collect()
    })
}

/// Flyer → List bằng matcher đối xứng, gate thuộc tính và allowlist.
pub fn direction_a(
    inventory: &InventoryResult,
    all_records: &[ListRecord],
    required_records: &[ListRecord],
    doc: &ProofDocument,
    options: &ReverseOptions,
) -> ReconcileResult {
    let mut result = ReconcileResult {
        inventory: Some(inventory.clone()),
        pages_checked: doc.pages.iter().map(|p| p.page_no).collect(),
        ..Default::default()
    };
    if inventory.mode == "defect_only" {
        return result;
    }
    let thresholds = options.thresholds;
    let required_keys: HashSet<String> = required_records.iter().map(ListRecord::uid).collect();
    let mut identity_matches: Vec<ReverseRef> = Vec::new();
    let name_axis = inventory.candidate_source == "text_block";

    // Chỉ chấm điểm các sản phẩm vượt các cổng đầu (miễn trừ, không tên, thiếu tín hiệu).
    let mut eligible: Vec<usize> = Vec::new();
    let mut early: Vec<Option<&PublicationExemption>> = Vec::new();
    for product in &inventory.products {
        early.push(is_exempt(product, options.exemptions, doc, options.exemption_as_of));
    }
    for (index, product) in inventory.products.iter().enumerate() {
        if early[index].is_none()
            && !(product.canonical_name.is_empty() && product.product_id.is_empty() && product.barcode.is_empty())
            && (name_axis || product.product_signals.len() >= 2)
        {
            eligible.push(index);
        }
    }
    let eligible_products: Vec<FlyerProduct> = eligible.iter().map(|&i| inventory.products[i].clone()).collect();
    let scores = score_products(&eligible_products, all_records, name_axis);
    let owner_texts: Vec<Rc<RecordText>> = all_records.iter().map(record_text).collect();
    let mut score_iter = scores.into_iter();

    for (index, product) in inventory.products.iter().enumerate() {
        if let Some(exemption) = early[index] {
            let mut reverse = ReverseMatchResult::new(product.clone());
            reverse.status = "exempt".into();
            reverse.exemption_id = exemption.exemption_id.clone();
            result.exemptions.push(shared(reverse));
            continue;
        }
        if product.canonical_name.is_empty() && product.product_id.is_empty() && product.barcode.is_empty() {
            unclassified(&mut result, product);
            continue;
        }
        if !name_axis && product.product_signals.len() < 2 {
            unclassified(&mut result, product);
            continue;
        }
        let record_scores = score_iter.next().expect("điểm của sản phẩm");
        // Cùng điểm: ưu tiên mã khớp bằng chính tên sản phẩm trước mã chỉ phủ khối chữ (xuất xứ/mô tả).
        let mut ranked: Vec<(f64, bool, bool, usize)> =
            record_scores.iter().enumerate().map(|(i, (s, identity))| (*s, *identity, !all_records[i].cancelled_any(), i)).collect();
        ranked.sort_by(|a, b| cmp_f64(b.0, a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
        // Cụm tên của khối và mã nào giải thích cụm nào (chỉ khi có mã đủ điểm để xét).
        let pieces = name_pieces(if product.raw_text.is_empty() { &product.name } else { &product.raw_text });
        let claims: Vec<(usize, PieceClaim)> =
            if ranked.first().is_some_and(|r| r.0 >= thresholds.review) { context_claims(&pieces, &owner_texts) } else { Vec::new() };
        let explained_of = |i: usize| claims.iter().find(|(j, _)| *j == i).map(|(_, c)| c.explained.len()).unwrap_or(0);
        if let Some(&(top_score, top_identity, _, _)) = ranked.first() {
            // Cùng điểm, cùng loại khớp: mã giải thích nhiều cụm của khối hơn, rồi mã thuộc job.
            let ties = ranked.iter().take_while(|r| r.0 == top_score && r.1 == top_identity).count();
            ranked[..ties].sort_by(|a, b| {
                explained_of(b.3)
                    .cmp(&explained_of(a.3))
                    .then(required_keys.contains(&all_records[b.3].uid()).cmp(&required_keys.contains(&all_records[a.3].uid())))
                    .then(b.2.cmp(&a.2))
            });
        }
        let (best_score, mut best_identity, mut best_index) =
            ranked.first().map(|(s, identity, _, i)| (*s, *identity, Some(*i))).unwrap_or((0.0, false, None));
        // Khối thuộc mã khác giải thích trọn hơn (`ヤマザキ 薄皮` thuộc 0077-00 có hãng ヤマザキ, không thuộc
        // 0147-00 chỉ trùng `薄皮`): đổi sang mã đó.
        if let Some(index) = best_index.filter(|_| best_score >= thresholds.review) {
            let own = piece_claim(&owner_texts[index], &pieces);
            let uid = all_records[index].uid();
            let others: Vec<(usize, PieceClaim)> = claims.iter().filter(|(j, _)| all_records[*j].uid() != uid).cloned().collect();
            if let Some(owner) = dominating_owner(&own, &others, |j| required_keys.contains(&all_records[j].uid())) {
                best_index = Some(owner);
                best_identity = true;
            } else if !required_keys.contains(&uid) {
                // Mã ngoài job và mã thuộc job giải thích **ngang nhau** mọi cụm của khối (cùng tên, cùng hãng):
                // khối thuộc mã của job. Kỳ 1031: 「ヤマザキ 薄皮」 của 0077-00, không phải 0147-00 (■店のみ) — từ khi
                // ô hãng 0147-00 đọc đúng là ヤマザキ (người dùng chốt 2026-10-09).
                if let Some(owner) = equal_job_owner(&own, &others, |j| required_keys.contains(&all_records[j].uid())) {
                    best_index = Some(owner);
                    best_identity = true;
                }
            }
        }
        // Khối chỉ là đoạn tên chung của nhiều mã khác tên (tiêu đề `黒毛和牛` nằm trong cả 0037-02 黒毛和牛肩ロース…
        // lẫn 0285-00 黒毛和牛ローストビーフ): không xác định được sản phẩm nào, coi là mảnh chữ List phủ.
        if let Some(index) = best_index.filter(|_| name_axis && best_identity && best_score >= thresholds.auto) {
            let record = &all_records[index];
            if is_name_fragment(product, record) {
                let own = compact_name(&match_name(&record.name));
                let shared = ranked.iter().filter(|r| r.0 >= thresholds.auto && r.3 != index).any(|r| {
                    let other = &all_records[r.3];
                    compact_name(&match_name(&other.name)) != own && is_name_fragment(product, other)
                });
                if shared {
                    best_identity = false;
                }
            }
        }
        let best_record = best_index.map(|i| &all_records[i]);
        let second_score = ranked.get(1).map(|r| r.0).unwrap_or(0.0);
        let margin = best_score - second_score;
        let stable_identity = has_stable_identity(product, best_record);
        let reliable = best_record.is_some() && (product.verified_product_zone || stable_identity);
        let differences = match best_record {
            Some(record) if reliable => compare_product_attributes(product, record, options.package_aliases, options.store_code, options.edition_map),
            _ => Vec::new(),
        };
        let confirmed: Vec<&FieldDifference> = differences.iter().filter(|d| d.comparison == "different").collect();
        let hard_contradiction = confirmed.iter().any(|d| HARD_FIELDS.contains(&d.field.as_str()));
        let exact_name = match best_record {
            Some(record) => {
                let record_set: HashSet<String> = record_aliases(record).into_iter().collect();
                let product_set: HashSet<String> = product_aliases(product).into_iter().collect();
                let exact: HashSet<String> = record_set.intersection(&product_set).cloned().collect();
                !exact.is_empty() && !variant_aliases_only(record, &exact)
            }
            None => false,
        };
        let confident_match = match best_record {
            None => false,
            Some(record) => {
                if name_axis {
                    stable_identity || exact_name || best_score >= thresholds.auto
                } else {
                    stable_identity
                        || exact_name
                        || (best_score >= thresholds.auto
                            && margin >= thresholds.min_margin
                            && secondary_agreements(product, record, options.package_aliases) >= 1)
                }
            }
        };
        let has_confirmed = !confirmed.is_empty();
        let variant_only = name_axis
            && best_record.is_some_and(|record| !stable_identity && !exact_name && covers_only_variant(product, record));
        let fragment_only = name_axis && best_record.is_some() && !best_identity && !stable_identity && !exact_name;
        let reverse = shared(ReverseMatchResult {
            record: best_record.cloned(),
            best_score,
            second_best_score: second_score,
            score_margin: margin,
            differences: if fragment_only { Vec::new() } else { differences },
            variant_only,
            fragment_only,
            ..ReverseMatchResult::new(product.clone())
        });
        // Mảnh chữ List phủ (xuất xứ/hãng, mô tả) không xác lập danh tính sản phẩm: không phải đăng nhầm,
        // nhưng không làm mã List thành "đã đăng", không tính đăng trùng hay không áp dụng cho job.
        if confident_match && fragment_only {
            reverse.borrow_mut().status = "list_fragment".into();
            result.reverse_matches.push(reverse);
            continue;
        }
        if confident_match {
            identity_matches.push(reverse.clone());
            let record = best_record.unwrap();
            if !required_keys.contains(&record.uid()) {
                let resolved = options.job_scope_resolved && !options.review_uids.is_some_and(|u| u.contains(&record.uid()));
                reverse.borrow_mut().status = if resolved { "not_applicable_to_job" } else { "uncertain_match" }.into();
                if inventory.mode == "full" && !resolved {
                    result.reverse_review.push(reverse);
                } else if inventory.mode == "full" {
                    result.not_applicable_to_job.push(reverse);
                } else {
                    result.reverse_shadow.push(reverse);
                }
            } else if has_confirmed {
                reverse.borrow_mut().status = "product_attribute_mismatch".into();
                if inventory.mode == "full" {
                    result.attribute_mismatches.push(reverse);
                } else {
                    result.reverse_shadow.push(reverse);
                }
            } else {
                reverse.borrow_mut().status = "matched".into();
                result.reverse_matches.push(reverse);
            }
            continue;
        }
        if best_score >= thresholds.review || hard_contradiction {
            reverse.borrow_mut().status = "uncertain_match".into();
            if inventory.mode == "full" {
                result.reverse_review.push(reverse);
            } else {
                result.reverse_shadow.push(reverse);
            }
            continue;
        }
        let can_prove_unknown = if name_axis {
            options.snapshot_coverage && !product.canonical_name.is_empty()
        } else {
            options.snapshot_coverage
                && inventory.coverage_complete
                && inventory.has_non_product_allowlist
                && product.verified_product_zone
                && product.product_confidence >= thresholds.product_confidence
                && product.product_signals.len() >= 2
                && !doc.glyph_suspect()
        };
        reverse.borrow_mut().status = if can_prove_unknown { "not_in_active_list" } else { "unclassified" }.into();
        if can_prove_unknown && inventory.mode == "full" {
            result.not_in_active_list.push(reverse);
        } else if can_prove_unknown {
            result.reverse_shadow.push(reverse);
        } else {
            unclassified(&mut result, product);
        }
    }

    // Đăng trùng: chỉ các occurrence vượt số được phép trở thành finding.
    let mut grouped: Vec<(String, Vec<ReverseRef>)> = Vec::new();
    for reverse in &identity_matches {
        let item = reverse.borrow();
        if !can_prove_duplicate(&item) {
            continue;
        }
        let uid = item.record.as_ref().unwrap().uid();
        match grouped.iter_mut().find(|(k, _)| *k == uid) {
            Some((_, list)) => list.push(reverse.clone()),
            None => grouped.push((uid, vec![reverse.clone()])),
        }
    }
    for (key, matches) in grouped {
        let first_expected = matches[0].borrow().record.as_ref().unwrap().expected_occurrences;
        let allowed = matches.iter().map(|m| m.borrow().product.expected_occurrences).fold(first_expected, i64::max).max(0) as usize;
        let mut ordered = matches.clone();
        ordered.sort_by(|a, b| {
            let (a, b) = (a.borrow(), b.borrow());
            b.differences
                .is_empty()
                .cmp(&a.differences.is_empty())
                .then(cmp_f64(b.best_score, a.best_score))
                .then(cmp_f64(b.product.product_confidence, a.product.product_confidence))
        });
        let mut occurrences: Vec<ReverseRef> = Vec::new();
        for candidate in ordered {
            if occurrences.iter().any(|kept| same_visual_occurrence(&candidate.borrow().product, &kept.borrow().product)) {
                continue;
            }
            occurrences.push(candidate);
        }
        let group_id = sha256_bytes(format!("{}|{key}", doc.name()).as_bytes())[..16].to_string();
        for duplicate in occurrences.iter().skip(allowed) {
            {
                let mut item = duplicate.borrow_mut();
                item.status = "duplicate_on_flyer".into();
                item.duplicate_group_id = Some(group_id.clone());
            }
            for collection in [&mut result.reverse_matches, &mut result.attribute_mismatches, &mut result.not_applicable_to_job] {
                if let Some(pos) = collection.iter().position(|x| Rc::ptr_eq(x, duplicate)) {
                    collection.remove(pos);
                }
            }
            if inventory.mode == "full" {
                result.duplicates.push(duplicate.clone());
            } else if !contains(&result.reverse_shadow, duplicate) {
                result.reverse_shadow.push(duplicate.clone());
            }
        }
    }
    result
}

fn merge_reverse(target: &mut ReconcileResult, reverse: ReconcileResult) {
    target.inventory = reverse.inventory;
    target.reverse_matches = reverse.reverse_matches;
    target.not_in_active_list = reverse.not_in_active_list;
    target.not_applicable_to_job = reverse.not_applicable_to_job;
    target.attribute_mismatches = reverse.attribute_mismatches;
    target.duplicates = reverse.duplicates;
    target.reverse_review = reverse.reverse_review;
    target.reverse_shadow = reverse.reverse_shadow;
    target.exemptions = reverse.exemptions;
    target.unclassified_by_page = reverse.unclassified_by_page;
}

fn bbox_coverage(a: &BBox, container: &BBox) -> f64 {
    let (x0, y0) = (a[0].max(container[0]), a[1].max(container[1]));
    let (x1, y1) = (a[2].min(container[2]), a[3].min(container[3]));
    let intersection = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
    let area = (a[2] - a[0]).max(0.0) * (a[3] - a[1]).max(0.0);
    if area != 0.0 { intersection / area } else { 0.0 }
}

/// Khối chữ nằm trong ô của một mã đã khớp là thuộc tính của mã đó.
fn attach_notes_to_matched_cells(result: &mut ReconcileResult, doc: &ProofDocument) {
    let page_area = |page_no: i64| doc.pages.iter().find(|p| p.page_no == page_no).map(|p| (p.width * p.height).max(1.0)).unwrap_or(1.0);
    let regions: Vec<MatchRef> = result
        .matches
        .iter()
        .filter(|m| {
            let m = m.borrow();
            match (m.page, m.bbox) {
                (Some(page), Some(b)) => (b[2] - b[0]) * (b[3] - b[1]) <= PRODUCT_CELL_MAX_PAGE_SHARE * page_area(page),
                _ => false,
            }
        })
        .cloned()
        .collect();
    if regions.is_empty() {
        return;
    }
    let mut kept = Vec::new();
    for item in std::mem::take(&mut result.not_in_active_list) {
        let product = item.borrow().product.clone();
        let source = if !product.raw_text.is_empty() { &product.raw_text } else { &product.name };
        let text = nfkc(source);
        let all_tokens: Vec<String> = NOTE_TOKEN_RE.find_iter(&text).map(|m| m.as_str().trim_matches(['・', '･', 'ー']).to_string()).collect();
        let tokens: Vec<String> = all_tokens.iter().filter(|t| clen(t) >= 3 && !GENERIC_NOTE_TOKENS.contains(&t.as_str())).cloned().collect();
        // Khối chỉ gồm chữ chung (`もございます。` — đuôi dòng biến thể trong ô): là ghi chú của ô chứa nó.
        let generic_only = tokens.is_empty() && all_tokens.iter().any(|t| GENERIC_NOTE_TOKENS.contains(&t.as_str()));
        let mut best: Option<((usize, f64, f64), MatchRef)> = None;
        for region in &regions {
            let m = region.borrow();
            if m.page != Some(product.page) {
                continue;
            }
            let b = m.bbox.unwrap();
            let coverage = bbox_coverage(&product.bbox, &b);
            if coverage < NOTE_MIN_COVERAGE {
                continue;
            }
            let mut parts = match_names(&m.record);
            parts.push(m.record.maker_or_origin.clone());
            let record_text = compact_name(&parts.join(" "));
            let shared_count = tokens.iter().filter(|t| record_text.contains(&compact_name(t))).count();
            if shared_count == 0 && !generic_only {
                continue;
            }
            let area = (b[2] - b[0]) * (b[3] - b[1]);
            let rank = (shared_count, coverage, -area);
            let better = match &best {
                None => true,
                Some((r, _)) => {
                    rank.0 > r.0 || (rank.0 == r.0 && (rank.1 > r.1 || (rank.1 == r.1 && rank.2 > r.2)))
                }
            };
            if better {
                best = Some((rank, region.clone()));
            }
        }
        let Some(((shared_count, _, _), matched)) = best else {
            kept.push(item);
            continue;
        };
        {
            let m = matched.borrow();
            let mut entry = item.borrow_mut();
            entry.record = Some(m.record.clone());
            entry.best_score = entry.best_score.max(m.score);
            entry.status = if shared_count == tokens.len() { "matched_in_product_cell" } else { "uncertain_match" }.into();
        }
        if shared_count == tokens.len() {
            result.reverse_matches.push(item);
        } else {
            result.reverse_review.push(item);
        }
    }
    result.not_in_active_list = kept;
}

fn remove_products_in_confirmed_empty_cells(result: &mut ReconcileResult) {
    let empty: Vec<(i64, BBox)> =
        result.defect_links.iter().filter(|(d, _, level)| d.kind == "empty_cell" && level != "YELLOW").map(|(d, _, _)| (d.page, d.bbox)).collect();
    if empty.is_empty() {
        return;
    }
    let inside = |product: &FlyerProduct| empty.iter().any(|(page, b)| product.page == *page && bbox_coverage(&product.bbox, b) >= 0.8);
    if let Some(inventory) = &mut result.inventory {
        inventory.products.retain(|p| !inside(p));
    }
    for collection in [
        &mut result.reverse_matches,
        &mut result.not_in_active_list,
        &mut result.not_applicable_to_job,
        &mut result.attribute_mismatches,
        &mut result.duplicates,
        &mut result.reverse_review,
        &mut result.reverse_shadow,
        &mut result.exemptions,
    ] {
        collection.retain(|item| !inside(&item.borrow().product));
    }
    result.unclassified_by_page = std::mem::take(&mut result.unclassified_by_page)
        .into_iter()
        .filter(|(_, products)| products.iter().any(|p| !inside(p)))
        .map(|(page, products)| (page, products.into_iter().filter(|p| !inside(p)).collect()))
        .collect();
}

/// Ghép cặp thay thế CHỈ khi slot template chỉ đích danh mã bị thiếu.
fn link_replacements(result: &mut ReconcileResult, doc: &ProofDocument) {
    let mut used: BTreeSet<String> = BTreeSet::new();
    let occupants: Vec<ReverseRef> = result.not_in_active_list.iter().chain(&result.not_applicable_to_job).cloned().collect();
    for missing in &result.missing {
        for extra in &occupants {
            if extra.borrow().replacement_pair_id.is_some() {
                continue;
            }
            let product = extra.borrow().product.clone();
            let key = missing.borrow().record.key();
            if !product.expected_list_keys.contains(&key) || product.slot_id.is_empty() {
                continue;
            }
            let payload = format!(
                "{}|{}|{}|{}|{}|{}",
                doc.edition.as_ref().map(|e| e.issue.as_str()).unwrap_or(""),
                doc.sha256(),
                product.page,
                product.slot_id,
                key,
                product.flyer_product_id
            );
            let pair_id = sha256_bytes(payload.as_bytes())[..20].to_string();
            if !used.insert(pair_id.clone()) {
                continue;
            }
            missing.borrow_mut().replacement_pair_id = Some(pair_id.clone());
            extra.borrow_mut().replacement_pair_id = Some(pair_id);
            break;
        }
    }
    result.replacement_events = used.len() as i64;
}

pub struct ReconcileOptions<'a> {
    pub cells: &'a [FlyerCell],
    pub store_code: Option<&'a str>,
    pub edition_map: Option<&'a EditionMap>,
    pub inventory: Option<&'a InventoryResult>,
    pub all_records: Option<&'a [ListRecord]>,
    pub exemptions: &'a [PublicationExemption],
    pub snapshot_coverage: bool,
    pub job_scope_resolved: bool,
    pub review_uids: Option<&'a HashSet<String>>,
    pub package_aliases: Option<&'a [(String, String)]>,
    pub exemption_as_of: Option<PyDateTime>,
}

pub fn reconcile(records: &[ListRecord], doc: &ProofDocument, defects: &[Defect], options: &ReconcileOptions) -> ReconcileResult {
    let mut result = direction_2(records, options.all_records.unwrap_or(records), doc, options.cells, options.store_code, options.edition_map);
    // Vùng đã khớp ⑤: ô ¥000 nằm chung ô với sản phẩm đã có giá thì không phải giá của nó.
    let claimed: Vec<(i64, BBox)> = result
        .matches
        .iter()
        .filter_map(|m| {
            let m = m.borrow();
            Some((m.page?, m.bbox?))
        })
        .collect();
    result.defect_links = direction_1(defects, records, doc, options.cells, options.store_code, options.edition_map, &claimed);
    if let Some(inventory) = options.inventory {
        let reverse = direction_a(
            inventory,
            options.all_records.unwrap_or(records),
            records,
            doc,
            &ReverseOptions {
                exemptions: options.exemptions,
                thresholds: ReverseThresholds::default(),
                snapshot_coverage: options.snapshot_coverage,
                job_scope_resolved: options.job_scope_resolved,
                review_uids: options.review_uids,
                package_aliases: options.package_aliases,
                exemption_as_of: options.exemption_as_of,
                store_code: options.store_code,
                edition_map: options.edition_map,
            },
        );
        merge_reverse(&mut result, reverse);
        remove_products_in_confirmed_empty_cells(&mut result);
        let mut resolved: HashSet<String> = result
            .reverse_matches
            .iter()
            .chain(&result.attribute_mismatches)
            .chain(&result.duplicates)
            .filter_map(|item| {
                let item = item.borrow();
                if item.variant_only || item.fragment_only { None } else { item.record.as_ref().map(ListRecord::uid) }
            })
            .collect();
        // Mã được khối tờ rơi xác nhận nhưng ô bằng chứng chiều List → tờ rơi thuộc mã khác: lấy chính khối đó
        // làm bằng chứng (và kiểm giá trên khối đó), không in ô của sản phẩm khác.
        let mut identifying: HashMap<String, (f64, FlyerProduct)> = HashMap::new();
        for item in result.reverse_matches.iter().chain(&result.attribute_mismatches).chain(&result.duplicates) {
            let item = item.borrow();
            let Some(uid) = item.record.as_ref().map(ListRecord::uid).filter(|_| !item.variant_only && !item.fragment_only) else { continue };
            if identifying.get(&uid).is_none_or(|(score, _)| item.best_score > *score) {
                identifying.insert(uid, (item.best_score, item.product.clone()));
            }
        }
        for item in result.missing.iter().chain(&result.review) {
            let mut m = item.borrow_mut();
            if m.evidence_owner.is_empty() || !resolved.contains(&m.record.uid()) {
                continue;
            }
            if let Some((score, product)) = identifying.get(&m.record.uid()) {
                evidence_from_product(&mut m, product, *score, doc, options.store_code, options.edition_map);
            }
        }
        for item in &result.missing {
            let item = item.borrow();
            if item.score < REVIEW_BAND && item.price_checkable && !item.price_complete && !item.price_nearby {
                resolved.remove(&item.record.uid());
            }
        }
        let uid_of = |item: &MatchRef| item.borrow().record.uid();
        let mut promoted: Vec<MatchRef> = result.missing.iter().filter(|i| resolved.contains(&uid_of(i))).cloned().collect();
        promoted.extend(result.review.iter().filter(|i| resolved.contains(&uid_of(i))).cloned());
        result.missing.retain(|i| !resolved.contains(&uid_of(i)));
        result.review.retain(|i| !resolved.contains(&uid_of(i)));
        let mut matched: HashSet<String> = result.matches.iter().map(uid_of).collect();
        for item in promoted {
            let uid = uid_of(&item);
            if !matched.contains(&uid) {
                result.matches.push(item);
                matched.insert(uid);
            }
        }
        let mismatch: HashSet<String> = result.attribute_mismatches.iter().filter_map(|i| i.borrow().record.as_ref().map(ListRecord::uid)).collect();
        result.price_mismatches.retain(|i| !mismatch.contains(&uid_of(i)));
        let replacement_expected: HashSet<String> = result
            .not_in_active_list
            .iter()
            .chain(&result.not_applicable_to_job)
            .filter(|i| !i.borrow().product.slot_id.is_empty())
            .flat_map(|i| i.borrow().product.expected_list_keys.clone())
            .collect();
        let replacement_reviews: Vec<MatchRef> = result.review.iter().filter(|i| replacement_expected.contains(&i.borrow().record.key())).cloned().collect();
        result.review.retain(|i| !replacement_expected.contains(&i.borrow().record.key()));
        for item in replacement_reviews {
            if !contains(&result.missing, &item) {
                result.missing.push(item);
            }
        }
        attach_notes_to_matched_cells(&mut result, doc);
        link_replacements(&mut result, doc);
    }
    hold_unconfirmed_prices(&mut result, doc);
    result
}

/// Đặt bằng chứng của mã List vào khối tờ rơi đã xác nhận mã (vùng quanh khối như ngữ cảnh chiều List → tờ
/// rơi), kiểm lại giá trên vùng đó.
fn evidence_from_product(
    m: &mut MatchResult,
    product: &FlyerProduct,
    score: f64,
    doc: &ProofDocument,
    store_code: Option<&str>,
    edition_map: Option<&EditionMap>,
) {
    let Some(page) = doc.pages.iter().find(|p| p.page_no == product.page) else { return };
    let (text, region) = spatial_evidence(page, product.bbox);
    let expected = expected_price(&m.record, store_code, edition_map);
    let (complete, reason) = check_expected_price(&expected, &text);
    m.score = m.score.max(score.min(100.0));
    m.matched_text = product.raw_text.clone();
    m.context_text = text;
    m.page = Some(product.page);
    m.bbox = Some(region);
    m.price_complete = complete;
    m.price_reason = reason;
    m.price_nearby = false;
    if m.price_checkable && !m.price_complete {
        if let Some((text, region)) = expanded_price_evidence(doc, m.page, m.bbox) {
            if check_expected_price(&expected, &text).0 {
                m.price_nearby = true;
                m.price_reason = "đủ giá trong vùng lân cận rộng nhưng chưa chắc thuộc đúng ô".into();
                m.context_text = text;
                m.bbox = Some(region);
            }
        }
    }
    let (state, note) = price_crosscheck(doc, m, &expected);
    m.price_crosscheck = state.into();
    m.price_crosscheck_note = note;
    tiers_seen_complete(doc, m, &expected);
    let numbers = number_tokens(&m.context_text);
    m.price_hit = expected.numbers.iter().any(|n| numbers.contains(n));
    m.evidence_owner.clear();
}

/// 複数売価: kiểm chéo đã "pass" và MỌI số của MỌI bậc (税抜 lẫn 税込) đều có quanh ô (±150pt) thì giá coi là đủ, dù
/// vùng chữ hẹp quanh ô không chứa bậc in xa (1031 0126-02 giá 2人前 ở nửa phải ô, 1024 0046-01 ở dải chân trang lặp
/// lại tên). Chỉ thấy một số của bậc (1104 高解像度 0145-00: thấy 350, không thấy 378) → không đủ.
fn tiers_seen_complete(doc: &ProofDocument, m: &mut MatchResult, expected: &ExpectedPrice) {
    if expected.tiers.is_empty() || m.price_crosscheck != "pass" || m.price_complete {
        return;
    }
    let (Some(page), Some(b)) = (m.page, m.bbox) else { return };
    let wide = number_tokens(&words_near(doc, page, b, CROSSCHECK_WIDE_PAD));
    if expected.tiers.iter().all(|(_, values)| values.iter().all(|v| wide.contains(v))) {
        m.price_complete = true;
        m.price_reason = format!("đủ giá mọi bậc 複数売価 ({})", m.price_crosscheck_note);
    }
}

fn words_near(doc: &ProofDocument, page_no: i64, b: BBox, pad: f64) -> String {
    let mut out: Vec<&str> = Vec::new();
    for page in doc.pages.iter().filter(|p| p.page_no == page_no) {
        for word in &page.words {
            let [a, bb, c, d] = word.bbox;
            if a < b[2] + pad && c > b[0] - pad && bb < b[3] + pad && d > b[1] - pad {
                out.push(&word.text);
            }
        }
    }
    out.join(" ")
}

/// Lớp kiểm chéo độc lập: giá List có nằm ngay quanh ô đã khớp không?
pub fn price_crosscheck(doc: &ProofDocument, m: &MatchResult, expected: &ExpectedPrice) -> (&'static str, String) {
    let mut wanted: BTreeSet<i64> = expected.numbers.iter().copied().collect();
    if let Some(pct) = expected.percent {
        wanted.insert(pct.trunc() as i64);
    }
    if expected.kind == "flyer_group" && !expected.needs_confirmation.is_empty() {
        return ("unchecked", expected.needs_confirmation.clone());
    }
    if !expected.checkable() || wanted.is_empty() {
        return ("unchecked", "List chưa có giá kiểm được".into());
    }
    let (Some(page), Some(b)) = (m.page, m.bbox) else { return ("unchecked", "ô đã khớp không có toạ độ".into()) };
    let near = number_tokens(&words_near(doc, page, b, CROSSCHECK_PAD));
    let hit: Vec<String> = wanted.iter().filter(|v| near.contains(v)).map(i64::to_string).collect();
    // 複数売価: chỉ "pass" khi MỌI bậc đều thấy ĐỦ số (税抜 và 税込) quanh ô — một số lẻ có thể là số trùng của ô bên
    // cạnh (2026-10-12); thiếu bậc nào thì nêu đúng bậc đó. Bậc in xa ô hơn
    // ±30pt (cùng ô rộng, hoặc dải chân trang lặp lại tên — 1031 0126-02, 1024 0046-01) vẫn tính là thấy khi vùng rộng
    // có ĐỦ cả cặp số của bậc (税抜 và 税込), tránh nhận nhầm một số trùng của ô bên cạnh.
    let wide_all = number_tokens(&words_near(doc, page, b, CROSSCHECK_WIDE_PAD));
    let unseen: Vec<&(String, Vec<i64>)> = expected
        .tiers
        .iter()
        .filter(|(_, values)| !values.iter().all(|v| near.contains(v)) && !(values.len() >= 2 && values.iter().all(|v| wide_all.contains(v))))
        .collect();
    if !hit.is_empty() && !unseen.is_empty() {
        let values: Vec<i64> = unseen.iter().flat_map(|(_, values)| values.iter().copied()).collect();
        let wide = number_tokens(&words_near(doc, page, b, CROSSCHECK_WIDE_PAD));
        let place = if values.iter().any(|v| wide.contains(v)) { format!("; chỉ thấy ở vùng rộng ±{}pt", format_g(CROSSCHECK_WIDE_PAD)) } else { " lẫn vùng rộng".into() };
        return (
            "fail",
            format!(
                "thấy {} nhưng không thấy bậc {} {} quanh ô (±{}pt){place}",
                hit.join(", "),
                unseen.iter().map(|(label, _)| label.as_str()).collect::<Vec<_>>().join("・"),
                int_list(&values),
                format_g(CROSSCHECK_PAD)
            ),
        );
    }
    if !hit.is_empty() {
        return ("pass", format!("thấy {} quanh ô (±{}pt)", hit.join(", "), format_g(CROSSCHECK_PAD)));
    }
    let wide = number_tokens(&words_near(doc, page, b, CROSSCHECK_WIDE_PAD));
    let want_text = wanted.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
    if wanted.iter().any(|v| wide.contains(v)) {
        return (
            "fail",
            format!(
                "không thấy {want_text} quanh ô (±{}pt); chỉ thấy ở vùng rộng ±{}pt",
                format_g(CROSSCHECK_PAD),
                format_g(CROSSCHECK_WIDE_PAD)
            ),
        );
    }
    ("fail", format!("không thấy {want_text} quanh ô lẫn vùng rộng"))
}

/// Giá chờ điền trong một chữ trên tờ rơi: `¥000`, `¥0000` và dạng có dấu phân cách `¥0,000` / `¥00,000`.
static PLACEHOLDER_WORD_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(&format!("(?<![0-9,.．，])[{}](?:0{{1,3}}(?:[,，]0{{3}})+|0{{3,}})(?![0-9,.．，])", crate::glyph_audit::CURRENCY_GLYPHS)).unwrap()
});

/// Giá thật (không phải giá chờ) trong một chữ trên tờ rơi: `¥158`, `¥1,180`, `税込¥267）`.
static REAL_PRICE_WORD_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(&format!(
        "(?<![0-9,.．，])[{}]\\s*(?:[1-9][0-9]{{0,2}}(?:[,，][0-9]{{3}})+|[1-9][0-9]{{1,5}})(?![0-9])",
        crate::glyph_audit::CURRENCY_GLYPHS
    ))
    .unwrap()
});

/// Dung sai (pt) khi xét ô giá chờ nằm hẳn phía trên hay hẳn bên trái chữ tên.
const PLACEHOLDER_SIDE_TOLERANCE: f64 = 2.0;

fn bbox_center(b: &BBox) -> (f64, f64) {
    ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
}

fn inside(point: (f64, f64), b: &BBox) -> bool {
    b[0] <= point.0 && point.0 <= b[2] && b[1] <= point.1 && point.1 <= b[3]
}

/// Vị trí chữ tên của sản phẩm đã khớp: các chữ trong vùng ô mà nằm trong `matched_text` (vùng ô có thể rộng,
/// chồng lên ô bên cạnh; chữ tên thì không).
fn name_anchor(doc: &ProofDocument, m: &MatchResult) -> Option<(i64, BBox)> {
    let (page_no, b) = (m.page?, m.bbox?);
    let name = compact_name(&m.matched_text);
    let mut anchor: Option<BBox> = None;
    for page in doc.pages.iter().filter(|p| p.page_no == page_no) {
        for word in &page.words {
            let token = compact_name(&word.text);
            if token.chars().count() >= 2 && name.contains(&token) && inside(bbox_center(&word.bbox), &b) {
                anchor = Some(anchor.map_or(word.bbox, |a| [a[0].min(word.bbox[0]), a[1].min(word.bbox[1]), a[2].max(word.bbox[2]), a[3].max(word.bbox[3])]));
            }
        }
    }
    anchor.map(|a| (page_no, a))
}

/// Ô giá chờ điền trên một trang: chữ `¥000`/`¥0,000` gộp theo ô giá (chồng lấn ngang, cách nhau ≤ 20pt theo
/// dọc — như ô ¥000 ở ④b), để `¥0,000` và dòng `（税込¥0,000）` ngay dưới là MỘT ô giá.
fn placeholder_cells(doc: &ProofDocument, page_no: i64) -> Vec<(BBox, String)> {
    let mut cells: Vec<(BBox, String)> = Vec::new();
    for page in doc.pages.iter().filter(|p| p.page_no == page_no) {
        for word in &page.words {
            let text = nfkc(&word.text);
            let Some(found) = PLACEHOLDER_WORD_RE.find(&text).ok().flatten() else { continue };
            let b = word.bbox;
            let joined = cells.iter_mut().find(|(c, _)| {
                c[2].min(b[2]) - c[0].max(b[0]) > 0.0 && c[1].max(b[1]) - c[3].min(b[3]) <= crate::flyer::defects::PLACEHOLDER_ROW_GAP_MAX
            });
            match joined {
                Some((c, _)) => *c = [c[0].min(b[0]), c[1].min(b[1]), c[2].max(b[2]), c[3].max(b[3])],
                None => cells.push((b, found.as_str().to_string())),
            }
        }
    }
    cells
}

/// Giá chờ điền của CHÍNH sản phẩm `index`: tâm ô giá chờ nằm trong vùng ô của nó và gần chữ tên của nó nhất so
/// với chữ tên mọi sản phẩm đã khớp khác trên cùng trang (vùng ô rộng có thể chồng lên ô giá của sản phẩm bên cạnh).
/// Ô bên cạnh chưa điền thường không có tên khớp List để giành ô giá chờ, nên còn hai chốt (khách hàng chốt
/// 2026-10-05): giá của một sản phẩm nằm bên phải hoặc phía dưới tên, nên ô giá chờ nằm hẳn phía trên hay hẳn
/// bên trái chữ tên là của ô khác (0229-00 豚肉 lấy ¥000 của ô trên, こくうまキムチ lấy ¥000 của ô trái); và sản
/// phẩm đã có giá thật gần chữ tên hơn ô giá chờ thì ô đó không phải giá của nó (なす ¥158, 知覧茶 ¥1,180).
fn own_price_placeholder(doc: &ProofDocument, matches: &[MatchRef], anchors: &[Option<(i64, BBox)>], index: usize) -> Option<String> {
    let (page_no, own) = anchors[index]?;
    let region = matches[index].borrow().bbox?;
    let distance = |a: &BBox, p: (f64, f64)| {
        let c = bbox_center(a);
        ((c.0 - p.0).powi(2) + (c.1 - p.1).powi(2)).sqrt()
    };
    let real_prices: Vec<(f64, f64)> = doc
        .pages
        .iter()
        .filter(|p| p.page_no == page_no)
        .flat_map(|p| &p.words)
        .filter(|w| inside(bbox_center(&w.bbox), &region) && REAL_PRICE_WORD_RE.is_match(&nfkc(&w.text)).unwrap_or(false))
        .map(|w| bbox_center(&w.bbox))
        .collect();
    for (cell, value) in placeholder_cells(doc, page_no) {
        let point = bbox_center(&cell);
        if !inside(point, &region) {
            continue;
        }
        if cell[3] <= own[1] + PLACEHOLDER_SIDE_TOLERANCE || cell[2] <= own[0] + PLACEHOLDER_SIDE_TOLERANCE {
            continue;
        }
        let mine = distance(&own, point);
        if real_prices.iter().any(|p| distance(&own, *p) < mine) {
            continue;
        }
        let closer_other = anchors.iter().enumerate().any(|(j, a)| j != index && a.as_ref().is_some_and(|(p, b)| *p == page_no && distance(b, point) < mine));
        if !closer_other {
            return Some(value);
        }
    }
    None
}

/// 🟢 phải khớp cả tên lẫn giá; giá List đủ mà ô không có → ② cần xác nhận. Sản phẩm có cả ở List lẫn tờ rơi mà
/// giá cả hai đều chưa có (List chưa có giá kiểm được, ô trên tờ rơi còn giá chờ `¥000`/`¥0,000`) → cũng ② để
/// kiểm lại, không để ⑤ (người dùng chốt 2026-10-03).
fn hold_unconfirmed_prices(result: &mut ReconcileResult, doc: &ProofDocument) {
    let anchors: Vec<Option<(i64, BBox)>> = result.matches.iter().map(|m| name_anchor(doc, &m.borrow())).collect();
    let placeholders: Vec<Option<String>> = (0..result.matches.len())
        .map(|i| if result.matches[i].borrow().price_crosscheck == "unchecked" { own_price_placeholder(doc, &result.matches, &anchors, i) } else { None })
        .collect();
    let mut kept = Vec::new();
    for (item, placeholder) in std::mem::take(&mut result.matches).into_iter().zip(placeholders) {
        let hold = {
            let mut m = item.borrow_mut();
            let failed = m.price_crosscheck == "fail";
            let tied = flyer_group_tied(&m.record);
            if failed || placeholder.is_some() || tied || (m.price_checkable && !m.price_complete && !m.price_nearby) {
                m.price_hold = true;
                let detail = if let Some(value) = &placeholder {
                    if tied { format!("giá trên tờ rơi còn chờ điền {value}, {FLYER_GROUP_TIED}") } else { format!("giá trên tờ rơi còn chờ điền {value}, List chưa có giá") }
                } else if tied {
                    FLYER_GROUP_TIED.to_string()
                } else if failed {
                    format!("kiểm chéo giá: {}", m.price_crosscheck_note)
                } else {
                    m.price_reason.clone()
                };
                m.price_reason = if detail.is_empty() { PRICE_HOLD_REASON.into() } else { format!("{PRICE_HOLD_REASON} ({detail})") };
                true
            } else {
                false
            }
        };
        if hold {
            result.review.push(item);
        } else {
            kept.push(item);
        }
    }
    result.matches = kept;
}

/// Gộp chiều List → tờ rơi của hai mặt thuộc CÙNG một tờ rơi.
pub fn apply_companion(result: &mut ReconcileResult, companion: &ReconcileResult, companion_doc: &ProofDocument, companion_face: &str) {
    let stamp = |item: &MatchRef| {
        let mut m = item.borrow_mut();
        m.face = companion_face.to_string();
        m.source_name = companion_doc.name();
        m.source_sha256 = companion_doc.sha256().to_string();
    };
    let uid_of = |item: &MatchRef| item.borrow().record.uid();
    let found: HashMap<String, MatchRef> = companion.matches.iter().map(|i| (uid_of(i), i.clone())).collect();
    let uncertain: HashMap<String, MatchRef> = companion.review.iter().map(|i| (uid_of(i), i.clone())).collect();
    let mut moved = Vec::new();
    for collection in [&mut result.missing, &mut result.review] {
        let mut kept = Vec::new();
        for item in std::mem::take(collection) {
            match found.get(&uid_of(&item)) {
                Some(other) if item.borrow().replacement_pair_id.is_none() => {
                    stamp(other);
                    moved.push(other.clone());
                }
                _ => kept.push(item),
            }
        }
        *collection = kept;
    }
    let mut still_missing = Vec::new();
    for item in std::mem::take(&mut result.missing) {
        match uncertain.get(&uid_of(&item)) {
            Some(other) if item.borrow().replacement_pair_id.is_none() => {
                stamp(other);
                result.review.push(other.clone());
            }
            _ => still_missing.push(item),
        }
    }
    result.missing = still_missing;
    result.found_on_companion = moved;
    result.also_on_companion = result.matches.iter().map(uid_of).filter(|uid| found.contains_key(uid)).collect();
    result.companion_face = companion_face.to_string();
    result.companion_proof = companion_doc.name();
    result.companion_coverage = Some(coverage_evidence(companion_doc));
}

pub fn coverage_evidence(doc: &ProofDocument) -> EvidenceRef {
    let pages = doc.pages.iter().map(|p| p.page_no.to_string()).collect::<Vec<_>>().join(", ");
    EvidenceRef {
        extracted_value: format!("đã quét toàn bộ trang: {pages}"),
        extractor: "coverage".into(),
        source_kind: "proof".into(),
        document_sha256: doc.sha256().to_string(),
        ..EvidenceRef::new(doc.name(), doc.pages.first().map(|p| p.page_no).unwrap_or(0))
    }
}

pub fn snapshot_coverage_evidence(records: &[ListRecord], snapshot_id: &str, issue: &str, object_hashes: &[String]) -> EvidenceRef {
    let files: BTreeSet<&str> = records.iter().map(|r| r.source_file.as_str()).filter(|f| !f.is_empty()).collect();
    let keys: BTreeSet<String> = records.iter().map(ListRecord::uid).collect();
    let dash = |v: &str| if v.is_empty() { "—".to_string() } else { v.to_string() };
    EvidenceRef {
        extracted_value: format!(
            "issue={}; snapshot={}; records={}; files={}; objects={}",
            dash(issue),
            dash(snapshot_id),
            keys.len(),
            files.into_iter().collect::<Vec<_>>().join(", "),
            object_hashes.join(",")
        ),
        extractor: "snapshot-coverage".into(),
        source_kind: "snapshot_coverage".into(),
        ..EvidenceRef::new(if snapshot_id.is_empty() { "active-list-snapshot" } else { snapshot_id }, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ô ¥000 「加食 カテ割含む」 trên 1010 mặt B: bốn đường kẻ bao quanh, khung nền lớn hơn nhiều.
    #[test]
    fn grid_cell_stops_at_nearest_rules() {
        let rules = PageRules {
            vertical: vec![(542.0, 582.0, 857.0), (657.0, 630.0, 857.0), (772.0, 582.0, 857.0)],
            horizontal: vec![(436.0, 675.0, 1044.0), (681.0, 430.0, 884.0), (768.0, 430.0, 884.0)],
        };
        let frame = [539.0, 71.0, 1055.0, 900.0];
        assert_eq!(grid_cell(&rules, &[722.0, 641.0, 768.0, 678.0], &frame), Some([657.0, 436.0, 772.0, 681.0]));
    }

    /// Không có đường kẻ ở một phía (sản phẩm chung nền) thì không khép ô, không đoán.
    #[test]
    fn grid_cell_needs_rules_on_every_side() {
        let rules = PageRules { vertical: vec![(657.0, 400.0, 857.0), (772.0, 400.0, 857.0)], horizontal: vec![(681.0, 430.0, 884.0)] };
        assert_eq!(grid_cell(&rules, &[722.0, 641.0, 768.0, 678.0], &[539.0, 71.0, 1055.0, 900.0]), None);
    }

    fn record(name: &str, origin: &str, raw_text: &str) -> ListRecord {
        ListRecord {
            maker_or_origin: origin.into(),
            raw_text: raw_text.into(),
            ..ListRecord::new("0234".into(), 0, name.into())
        }
    }

    /// Kỳ 1010: `なす` (2 ký tự) phải khớp khối `高知県等の国内産 なす(4本入)` nhờ xuất xứ trên List.
    #[test]
    fn short_name_matches_with_its_origin() {
        let nasu = record("なす", "高知県等の国内産", "");
        assert!(record_name_detail(&nasu, "高知県等の国内産 なす(4本入)").score >= AUTO_MATCH);
        // Không có xuất xứ đi kèm thì tên ngắn vẫn không tự khớp vào chuỗi dài.
        let bare = record("なす", "", "");
        assert!(record_name_detail(&bare, "高知県等の国内産 なす(4本入)").score < AUTO_MATCH);
    }

    /// Kỳ 1010: biến thể ghi ở `＜商品機能＞` (0273-00) phủ khối chữ trên tờ rơi.
    #[test]
    fn product_feature_section_covers_flyer_text() {
        let raw = "＜商品機能＞\n・国産豚ももしゃぶし\nゃぶ用 ・鹿児島県産\n黒豚ももしゃぶしゃぶ\n用\n※一部商品は除きます。\n日替\n販促商品リスト(チラシ)";
        let shabu = record("豚肉しゃぶしゃぶ用 <一例として> ・国産豚 肩ロースしゃぶしゃぶ用", "", raw);
        let product = |text: &str| FlyerProduct::new("p1-b001".into(), "proof.pdf".into(), 1, [0.0; 4], text.into());
        // Biến thể hợp lệ: chung tên hàng với mã → vẫn là chính sản phẩm của mã.
        assert_eq!(name_axis_match(&product("黒豚もも しゃぶしゃぶ用"), &shabu), (100.0, true));
        assert_eq!(name_axis_match(&product("豚もも しゃぶしゃぶ用"), &shabu), (100.0, true));
        // Mã đã hủy không được dùng để phủ chữ trên tờ rơi.
        let mut cancelled = record("豚肉しゃぶしゃぶ用", "", raw);
        cancelled.list_no = "0163".into();
        cancelled.cancelled = true;
        assert!(feature_aliases(&cancelled).is_empty());
    }

    /// Câu mô tả trong 商品機能 phủ khối chữ (không phải đăng nhầm) nhưng không phải tên hàng của mã.
    #[test]
    fn product_feature_description_is_not_identity() {
        let raw = "＜商品機能＞\n焼き上げ後、冷凍せずにお届け!\n日替";
        let bread = ListRecord { list_no: "0401".into(), raw_text: raw.into(), ..ListRecord::new("0401".into(), 0, "メロンパン".into()) };
        assert_eq!(name_axis_match(&flyer_product("焼き上げ後 冷凍せずにお届け"), &bread), (100.0, false));
        assert_eq!(name_axis_match(&flyer_product("メロンパン"), &bread), (100.0, true));
    }

    fn listed(no: &str, name: &str, origin: &str, ex: i64, inc: i64) -> ListRecord {
        ListRecord {
            maker_or_origin: origin.into(),
            price_ex: Some(ex),
            price_in: Some(inc),
            unit: "1コ".into(),
            source_file: format!("list-{no}.pdf"),
            ..ListRecord::new(no.into(), 0, name.into())
        }
    }

    fn flyer_product(text: &str) -> FlyerProduct {
        let mut product = FlyerProduct::new(format!("p1-{text}"), "proof_B.pdf".into(), 1, [0.0; 4], text.into());
        product.name = text.into();
        product.canonical_name = compact_name(text);
        product.extractor = "text-block".into();
        product
    }

    /// Có/không có nhãn 7PF (cách, dính liền, toàn chiều rộng) cho cùng điểm ở cả hai chiều.
    #[test]
    fn label_7pf_does_not_change_name_scores() {
        let contexts = [
            "群馬県などの 国内産 とまと",
            "とまと",
            "7PF とまと",
            "７ＰＦとまと",
            "ミニトマト",
            "とまと箱",
            "熊本県などの国内産",
            "熊本県などの国内産 ブロッコリー",
        ];
        let plain = listed("0342", "とまと", "群馬県などの国内産", 148, 159);
        for labelled in ["7PF とまと", "7PFとまと", "７ＰＦ　とまと", "７ＰＦとまと"] {
            let tagged = listed("0342", labelled, "群馬県などの国内産", 148, 159);
            assert_eq!(match_names(&tagged), match_names(&plain), "{labelled}");
            for context in contexts {
                assert_eq!(record_name_detail(&tagged, context).score, record_name_detail(&plain, context).score, "{labelled} / {context}");
                assert_eq!(name_axis_match(&flyer_product(context), &tagged), name_axis_match(&flyer_product(context), &plain), "{labelled} / {context}");
            }
            // Nhãn nằm ở phía tờ rơi cũng không đổi kết quả.
            assert_eq!(name_axis_match(&flyer_product(labelled), &plain), name_axis_match(&flyer_product("とまと"), &plain), "{labelled}");
            assert_eq!(reverse_name_score(&flyer_product(labelled), &plain), reverse_name_score(&flyer_product("とまと"), &plain), "{labelled}");
        }
        // Nhãn dính liền tên khác (7PFアボカド) và tên có số ngay sau nhãn (7PF4種…).
        let avocado = listed("0341", "7PFアボカド", "メキシコ産", 178, 192);
        assert!(record_name_detail(&avocado, "メキシコ産 アボカド").score >= AUTO_MATCH);
        let leaf = listed("0344", "7PF4種のリーフレタス", "静岡県産", 198, 213);
        assert_eq!(name_axis_match(&flyer_product("4種のリーフレタス"), &leaf), (100.0, true));
        assert!(compare_product_attributes(&flyer_product("アボカド"), &avocado, None, None, None).iter().all(|d| d.field != "name"));
    }

    /// Mã sản phẩm/barcode chứa 7PF giữ nguyên: chỉ tên mới bỏ nhãn.
    #[test]
    fn product_codes_keep_7pf() {
        let mut avocado = listed("0341", "7PFアボカド", "メキシコ産", 178, 192);
        avocado.product_id = "7PF-0341".into();
        avocado.barcode = "7PF4901234567".into();
        let mut product = flyer_product("アボカド");
        product.product_id = "7PF-0341".into();
        assert_eq!(name_axis_match(&product, &avocado), (101.0, true));
        product.product_id = "0341".into();
        product.barcode = "4901234567".into();
        assert!(!has_stable_identity(&product, Some(&avocado)));
        let differences = compare_product_attributes(&product, &avocado, None, None, None);
        let field = |name: &str| differences.iter().find(|d| d.field == name).map(|d| d.expected_raw.clone());
        assert_eq!(field("product_id"), Some(Value::from("7PF-0341")));
        assert_eq!(field("barcode"), Some(Value::from("7PF4901234567")));
        // Tên không có 7PF không bị đổi.
        let broccoli = listed("0065", "ブロッコリー", "熊本県などの国内産", 98, 105);
        assert_eq!(match_names(&broccoli), vec!["ブロッコリー".to_string()]);
    }

    /// Tên chỉ có nhãn 7PF: bỏ nhãn thành rỗng thì không khớp gì, kể cả ghép với xuất xứ.
    #[test]
    fn label_only_name_never_matches() {
        let only = listed("0500", "7PF", "熊本県などの国内産", 98, 105);
        assert_eq!(match_name_entries(&only).len(), 1, "không sinh tên ghép xuất xứ từ tên rỗng");
        for context in ["7PF", "７ＰＦ", "熊本県などの国内産", "熊本県などの国内産 7PF"] {
            assert!(record_name_detail(&only, context).score < REVIEW_BAND, "{context}");
        }
        assert_eq!(name_axis_match(&flyer_product("7PF"), &only).0, 0.0);
        assert_eq!(reverse_name_score(&flyer_product("7PF"), &only), 0.0);
        // Khối xuất xứ chỉ được List phủ, không xác lập danh tính.
        assert_eq!(name_axis_match(&flyer_product("熊本県などの国内産"), &only), (100.0, false));
    }

    /// Tên ngắn vẫn khớp khi có chính tên + xuất xứ; xuất xứ đứng riêng thì không.
    #[test]
    fn short_name_needs_its_own_name_besides_origin() {
        for name in ["なす", "7PF なす", "７ＰＦなす"] {
            let nasu = listed("0234", name, "高知県等の国内産", 158, 170);
            assert!(record_name_detail(&nasu, "高知県等の国内産 なす(4本入)").score >= AUTO_MATCH, "{name}");
            assert!(record_name_detail(&nasu, "高知県等の国内産").score < REVIEW_BAND, "{name}");
            assert!(record_name_detail(&nasu, "高知県等の国内産 158円 (税込170円)").score < REVIEW_BAND, "{name}");
            assert_eq!(name_axis_match(&flyer_product("高知県等の国内産 なす(4本入)"), &nasu), (100.0, true), "{name}");
            assert_eq!(name_axis_match(&flyer_product("高知県等の国内産"), &nasu), (100.0, false), "{name}");
            assert!(reverse_name_score(&flyer_product("高知県等の国内産"), &nasu) < REVERSE_REVIEW_BAND, "{name}");
            // Kỳ 1031 mặt B: tên in thành khối riêng kèm quy cách, tách khỏi khối xuất xứ.
            assert!(record_name_detail(&nasu, "なす(5本入)").score >= AUTO_MATCH, "{name}");
            assert_eq!(name_axis_match(&flyer_product("なす(5本入)"), &nasu), (100.0, true), "{name}");
        }
        // Chỉ bỏ quy cách số lượng: tên khác (なすび漬, ミニとまと, とまと箱) không thành tên ngắn.
        let tomato = listed("0342", "とまと", "群馬県などの国内産", 148, 159);
        for other in ["ミニとまと(1パック)", "とまと箱", "とまと箱(4kg)"] {
            assert!(record_name_detail(&tomato, other).score < AUTO_MATCH, "{other}");
        }
        assert!(record_name_detail(&listed("0234", "なす", "", 158, 170), "なすび漬(1袋)").score < AUTO_MATCH);
    }

    fn word(text: &str, bbox: BBox, block: i64) -> crate::flyer::parse::Word {
        crate::flyer::parse::Word { text: text.into(), bbox, block_no: block, line_no: block, word_no: 0 }
    }

    /// Mặt B chỉ có ô ブロッコリー: khối xuất xứ 「熊本県などの国内産」, tên, 98円 (税込105円), 1コ.
    fn broccoli_face() -> ProofDocument {
        let words = vec![
            word("熊本県などの国内産", [100.0, 100.0, 220.0, 112.0], 0),
            word("ブロッコリー", [100.0, 116.0, 200.0, 132.0], 1),
            word("98円", [100.0, 140.0, 140.0, 160.0], 2),
            word("(税込105円)", [145.0, 145.0, 210.0, 158.0], 2),
            word("1コ", [215.0, 145.0, 235.0, 158.0], 2),
        ];
        ProofDocument {
            path: "1099_B_日常型版_色校.pdf".into(),
            edition: None,
            pages: vec![crate::flyer::parse::ProofPage {
                page_no: 1,
                width: 600.0,
                height: 800.0,
                text: "熊本県などの国内産\nブロッコリー\n98円 (税込105円) 1コ".into(),
                words,
                image_boxes: Vec::new(),
                glyph: None,
                text_source: "odl-native-text".into(),
                mishoutei: Vec::new(),
            }],
            backend: "odl".into(),
            odl: std::sync::Arc::new(crate::odl::OdlDocument { path: String::new(), sha256: String::new(), pages: Vec::new(), render_dpi: None }),
            odl_json_path: std::path::PathBuf::new(),
            document_sha256: "test-sha".into(),
            glyph_remap: Value::Null,
        }
    }

    fn broccoli_inventory() -> InventoryResult {
        let mut inventory = InventoryResult::new("full", vec![1], "");
        inventory.candidate_source = "text_block".into();
        inventory.products = vec![flyer_product("熊本県などの国内産"), flyer_product("ブロッコリー")];
        inventory
    }

    fn reconcile_broccoli_face(records: &[ListRecord]) -> ReconcileResult {
        let doc = broccoli_face();
        let inventory = broccoli_inventory();
        reconcile(
            records,
            &doc,
            &[],
            &ReconcileOptions {
                cells: &[],
                store_code: None,
                edition_map: None,
                inventory: Some(&inventory),
                all_records: None,
                exemptions: &[],
                snapshot_coverage: true,
                job_scope_resolved: true,
                review_uids: None,
                package_aliases: None,
                exemption_as_of: None,
            },
        )
    }

    fn uids(items: &[MatchRef]) -> Vec<String> {
        items.iter().map(|m| m.borrow().record.key()).collect()
    }

    /// Ca lỗi: List とまと (kể cả có 7PF) cùng xuất xứ, giá, đơn vị với ô ブロッコリー trên mặt B. Mảnh
    /// xuất xứ + giá của ô ブロッコリー không được xác nhận mã とまと ở chiều nào; ブロッコリー vẫn khớp.
    #[test]
    fn tomato_is_not_matched_to_broccoli_origin_and_price() {
        // Hai biến thể xuất xứ của ブロッコリー trên List: trùng hẳn và khác chữ với khối trên tờ rơi.
        for (index, broccoli_origin) in ["熊本県などの国内産", "熊本県産"].iter().enumerate() {
            for tomato_name in ["とまと", "7PF とまと", "7PFとまと", "７ＰＦ　とまと"] {
                let broccoli = listed(&format!("006{index}"), "ブロッコリー", broccoli_origin, 98, 105);
                let tomato = listed(&format!("018{index}"), tomato_name, "熊本県などの国内産", 98, 105);
                let result = reconcile_broccoli_face(&[broccoli.clone(), tomato.clone()]);
                let tag = format!("{broccoli_origin} / {tomato_name}");
                assert_eq!(uids(&result.matches), vec![broccoli.key()], "{tag}");
                assert_eq!(uids(&result.missing), vec![tomato.key()], "{tag}");
                assert!(result.review.is_empty(), "{tag}");
                // Khối xuất xứ chỉ là mảnh chữ List phủ: không phải đăng nhầm, không xác lập mã nào.
                let fragment = result.reverse_matches.iter().find(|r| r.borrow().product.name == "熊本県などの国内産").expect("khối xuất xứ");
                assert!(fragment.borrow().fragment_only, "{tag}");
                assert_eq!(fragment.borrow().status, "list_fragment", "{tag}");
                assert!(result.not_in_active_list.is_empty() && result.not_applicable_to_job.is_empty(), "{tag}");
                let named = result.reverse_matches.iter().find(|r| r.borrow().product.name == "ブロッコリー").expect("ô ブロッコリー");
                assert_eq!(named.borrow().record.as_ref().map(ListRecord::key), Some(broccoli.key()), "{tag}");
                assert!(!named.borrow().fragment_only, "{tag}");
            }
        }
    }

    // --- ràng buộc quyền sở hữu ô (kỳ 1017/1031/1003) -----------------------------------

    /// Một trang thử: mỗi khối chữ một dòng, đặt cách xa nhau; trang đủ lớn để ô đã khớp < 10% trang.
    fn page_of(blocks: &[(&str, BBox)]) -> ProofDocument {
        let words: Vec<crate::flyer::parse::Word> = blocks.iter().enumerate().map(|(i, (text, bbox))| word(text, *bbox, i as i64)).collect();
        let mut doc = broccoli_face();
        doc.pages[0].width = 1500.0;
        doc.pages[0].height = 1100.0;
        doc.pages[0].text = blocks.iter().map(|(t, _)| *t).collect::<Vec<_>>().join("\n");
        doc.pages[0].words = words;
        doc
    }

    fn reconcile_page(records: &[ListRecord], all_records: &[ListRecord], doc: &ProofDocument, products: &[&str]) -> ReconcileResult {
        let mut inventory = InventoryResult::new("full", vec![1], "");
        inventory.candidate_source = "text_block".into();
        inventory.products = products
            .iter()
            .map(|text| {
                let word = doc.pages[0].words.iter().find(|w| w.text == *text).expect("khối của sản phẩm");
                FlyerProduct { bbox: word.bbox, ..flyer_product(text) }
            })
            .collect();
        reconcile(
            records,
            doc,
            &[],
            &ReconcileOptions {
                cells: &[],
                store_code: None,
                edition_map: None,
                inventory: Some(&inventory),
                all_records: Some(all_records),
                exemptions: &[],
                snapshot_coverage: true,
                job_scope_resolved: true,
                review_uids: None,
                package_aliases: None,
                exemption_as_of: None,
            },
        )
    }

    fn priced(no: &str, name: &str, origin: &str, price: Option<(i64, i64)>) -> ListRecord {
        ListRecord {
            maker_or_origin: origin.into(),
            price_ex: price.map(|p| p.0),
            price_in: price.map(|p| p.1),
            source_file: format!("list-{no}.pdf"),
            ..ListRecord::new(no.into(), 0, name.into())
        }
    }

    fn find<'a>(items: &'a [MatchRef], key: &str) -> Option<&'a MatchRef> {
        items.iter().find(|m| m.borrow().record.key() == key)
    }

    /// Kỳ 1017: ô 「とまと箱」 thuộc 0208-00; 0210-00 とまと (1コ 98円) không được lấy ô đó làm bằng chứng.
    #[test]
    fn tomato_does_not_take_tomato_box_cell() {
        let doc = page_of(&[("とまと箱", [100.0, 100.0, 180.0, 120.0]), ("¥498 (税込¥537) 1箱", [100.0, 125.0, 220.0, 140.0])]);
        let tomato_box = priced("0208", "とまと箱", "群馬県などの国内産", Some((498, 537)));
        let tomato = priced("0210", "とまと", "北海道などの国内産", Some((98, 105)));
        let records = vec![tomato_box.clone(), tomato.clone()];
        // Mã とまと箱 khác ngoài job (không bán ở cửa hàng của tờ rơi) cũng giải thích ô; ghi chú nêu mã thuộc job.
        let outside = priced("0207", "とまと箱", "千葉県などの国内産", Some((498, 537)));
        let all = vec![outside, tomato_box.clone(), tomato.clone()];
        let result = reconcile_page(&records, &all, &doc, &["とまと箱"]);
        assert!(find(&result.matches, "0208-00").is_some());
        let missing = find(&result.missing, "0210-00").expect("とまと → ①");
        assert_eq!(missing.borrow().name_decision, "owned_by_other_code");
        assert!(missing.borrow().rejected_candidate.contains("0208-00"), "{}", missing.borrow().rejected_candidate);
        assert!(find(&result.review, "0210-00").is_none());
        // Không có mã とまと箱 trong List: とまと vẫn không bao giờ thành ⑤ với ô 「とまと箱」.
        let alone = reconcile_page(std::slice::from_ref(&tomato), std::slice::from_ref(&tomato), &doc, &[]);
        assert!(find(&alone.matches, "0210-00").is_none());
    }

    /// Kỳ 1031: 0080-01 宮城ひとめぼれ (tên họ `令和8年産` trước `●`) phải khớp ô ひとめぼれ, không phải ô コシヒカリ.
    #[test]
    fn rice_matches_its_own_cell() {
        let koshihikari = priced("0079", "令和8年産茨城県産コシヒカリ", "むらせ", None);
        let hitomebore = priced("0080", "令和8年産 ●宮城ひとめぼれ ●無洗米 宮城ひとめぼれ", "あたたか", None);
        let records = vec![koshihikari.clone(), hitomebore.clone()];
        let both = page_of(&[
            ("むらせ 令和8年産 茨城県産コシヒカリ (5kg)", [266.0, 139.0, 402.0, 192.0]),
            ("あたたか 令和8年産 宮城 ひとめぼれ (5kg)", [900.0, 793.0, 1000.0, 847.0]),
            ("無洗米(5kg)1袋 0,000円(税込0,000円)", [905.0, 899.0, 975.0, 914.0]),
            ("もございます。", [978.0, 906.0, 1010.0, 914.0]),
        ]);
        let products = ["むらせ 令和8年産 茨城県産コシヒカリ (5kg)", "あたたか 令和8年産 宮城 ひとめぼれ (5kg)", "無洗米(5kg)1袋 0,000円(税込0,000円)", "もございます。"];
        let result = reconcile_page(&records, &records, &both, &products);
        let rice = find(&result.matches, "0080-00").expect("0080-01 ⑤");
        assert!(rice.borrow().matched_text.contains("ひとめぼれ"), "{}", rice.borrow().matched_text);
        assert!(find(&result.matches, "0079-00").unwrap().borrow().matched_text.contains("コシヒカリ"));
        // Dòng biến thể và đuôi chung trong ô ひとめぼれ là ghi chú của 0080-01, không phải ④ đăng nhầm.
        assert!(result.not_in_active_list.is_empty(), "{:?}", result.not_in_active_list.iter().map(|r| r.borrow().product.name.clone()).collect::<Vec<_>>());
        for note in ["無洗米(5kg)1袋 0,000円(税込0,000円)", "もございます。"] {
            let item = result.reverse_matches.iter().find(|r| r.borrow().product.name == note).expect(note);
            assert_eq!(item.borrow().record.as_ref().map(ListRecord::key), Some("0080-00".to_string()), "{note}");
        }
        // Chỉ còn ô コシヒカリ: ひとめぼれ là ① (ô thuộc 0079-01), không khớp nhầm.
        let only = page_of(&[("むらせ 令和8年産 茨城県産コシヒカリ (5kg)", [266.0, 139.0, 402.0, 192.0])]);
        let result = reconcile_page(&records, &records, &only, &["むらせ 令和8年産 茨城県産コシヒカリ (5kg)"]);
        let missing = find(&result.missing, "0080-00").expect("0080-01 ①");
        assert_eq!(missing.borrow().name_decision, "owned_by_other_code");
    }

    /// Kỳ 1031: khối 「ヤマザキ 薄皮」 là của 0077-00 (hãng ヤマザキ, thuộc job), không phải 0147-00 (■店のみ).
    #[test]
    fn brand_block_goes_to_code_that_explains_it() {
        let job = priced("0077", "薄皮 つぶあんぱん・クリームパン・北海道産 チー ズのチーズクリームパン", "ヤマザキ", Some((129, 139)));
        let other = priced("0147", "薄皮 ●つぶあんぱん●クリームパン●北海 道チー ズのチーズクリームパン", "■店のみ", Some((129, 139)));
        let doc = page_of(&[
            ("ヤマザキ 薄皮", [255.0, 741.0, 299.0, 753.0]),
            ("つぶあんぱん・クリームパン・北海道産チーズのチーズクリームパン", [255.0, 760.0, 420.0, 772.0]),
            ("¥129 (税込¥139)", [255.0, 780.0, 320.0, 795.0]),
        ]);
        let result = reconcile_page(std::slice::from_ref(&job), &[job.clone(), other.clone()], &doc, &["ヤマザキ 薄皮"]);
        assert!(result.not_applicable_to_job.is_empty() && result.reverse_review.is_empty());
        let block = result.reverse_matches.iter().find(|r| r.borrow().product.name == "ヤマザキ 薄皮").expect("khối hãng");
        assert_eq!(block.borrow().record.as_ref().map(ListRecord::key), Some("0077-00".to_string()));

        // Từ 2026-10-09 ô hãng của 0147-00 đọc đúng là ヤマザキ: hai mã giải thích ngang nhau → vẫn là mã của job.
        let other = priced("0147", "薄皮 ●つぶあんぱん●クリームパン●北海 道チー ズのチーズクリームパン", "ヤマザキ", Some((129, 139)));
        let result = reconcile_page(std::slice::from_ref(&job), &[job.clone(), other], &doc, &["ヤマザキ 薄皮"]);
        assert!(result.not_applicable_to_job.is_empty() && result.reverse_review.is_empty());
        let block = result.reverse_matches.iter().find(|r| r.borrow().product.name == "ヤマザキ 薄皮").expect("khối hãng");
        assert_eq!(block.borrow().record.as_ref().map(ListRecord::key), Some("0077-00".to_string()));
    }

    /// Khối chỉ thuộc mã ngoài job (mã của job không giải thích đủ) vẫn báo "không áp dụng" như cũ.
    #[test]
    fn block_of_other_code_still_not_applicable() {
        let job = priced("0077", "薄皮 つぶあんぱん・クリームパン", "ヤマザキ", Some((129, 139)));
        let other = priced("0147", "ランチパック ピーナッツ", "ヤマザキ", Some((158, 170)));
        let doc = page_of(&[
            ("ヤマザキ ランチパック ピーナッツ", [255.0, 741.0, 420.0, 753.0]),
            ("¥158 (税込¥170)", [255.0, 780.0, 320.0, 795.0]),
        ]);
        let result = reconcile_page(std::slice::from_ref(&job), &[job.clone(), other], &doc, &["ヤマザキ ランチパック ピーナッツ"]);
        let hit = result.not_applicable_to_job.iter().find(|r| r.borrow().product.name == "ヤマザキ ランチパック ピーナッツ");
        assert_eq!(hit.and_then(|r| r.borrow().record.as_ref().map(ListRecord::key)), Some("0147-00".to_string()));
    }

    /// Kỳ 1017: tiêu đề 「黒毛和牛」 là đoạn tên chung của hai mã → mảnh chữ; không làm mã của job đang thiếu
    /// thành "đã đăng", cũng không báo ④c cho mã ngoài job.
    #[test]
    fn shared_family_heading_is_not_a_product() {
        let job = priced("0036", "黒毛和牛肩ロースまたはロース<うす切・し ゃぶしゃぶ用>", "岩手県産・鹿児島県産などの国産", Some((798, 861)));
        let other = priced("0285", "黒毛和牛ローストビーフ 牛肉:原料原産地 国産", "", Some((1380, 1490)));
        let doc = page_of(&[("黒毛和牛", [109.0, 872.0, 171.0, 895.0])]);
        let result = reconcile_page(std::slice::from_ref(&job), &[job.clone(), other], &doc, &["黒毛和牛"]);
        assert!(find(&result.matches, "0036-00").is_none(), "tiêu đề không chứng minh 0036 đã đăng");
        assert!(result.not_applicable_to_job.is_empty() && result.not_in_active_list.is_empty());
        let heading = result.reverse_matches.iter().find(|r| r.borrow().product.name == "黒毛和牛").expect("khối tiêu đề");
        assert!(heading.borrow().fragment_only);
    }

    /// Kỳ 1010: 0273-00 豚肉しゃぶしゃぶ用 được xác nhận nhờ biến thể 商品機能 trên tờ rơi; bằng chứng in ra
    /// phải là khối đó, không phải ô bò 「●肩ロース ・うす切 ・しゃぶしゃぶ用」 của 0311-00.
    #[test]
    fn promoted_code_shows_its_own_block() {
        let raw = "＜商品機能＞\n・国産豚ももしゃぶし\nゃぶ用 ・鹿児島県産\n黒豚ももしゃぶしゃぶ\n用\n日替\n販促商品リスト(チラシ)";
        let pork = ListRecord { raw_text: raw.into(), ..priced("0273", "豚肉しゃぶしゃぶ用 <一例として> ・国産豚 肩ロースしゃぶしゃぶ用", "", None) };
        let beef = priced("0311", "黒毛和牛肩ロース ・うす切 ・しゃぶしゃぶ用", "", None);
        let doc = page_of(&[
            ("黒毛和牛 ●肩ロース ・うす切 ・しゃぶしゃぶ用 （※一部商品は除きます。）", [100.0, 100.0, 300.0, 140.0]),
            ("鹿児島県産 黒豚もも しゃぶしゃぶ用", [900.0, 700.0, 1050.0, 730.0]),
        ]);
        let records = vec![pork, beef];
        let result = reconcile_page(&records, &records, &doc, &["鹿児島県産 黒豚もも しゃぶしゃぶ用"]);
        let pork = find(&result.matches, "0273-00").expect("0273 ⑤");
        assert_eq!(pork.borrow().matched_text, "鹿児島県産 黒豚もも しゃぶしゃぶ用");
        assert!(pork.borrow().evidence_owner.is_empty());
        assert!(find(&result.matches, "0311-00").unwrap().borrow().matched_text.contains("肩ロース"));
    }

    /// Kỳ 1003: 「日本ハムお楽しみ袋」 là của mã cùng tên; mã chỉ có 「お楽しみ袋」 (không ghi hãng) không lấy ô đó.
    /// Ghi hãng 日本ハム thì là cùng sản phẩm, cả hai giữ nguyên.
    #[test]
    fn lucky_bag_cell_belongs_to_exact_code() {
        let doc = page_of(&[("日本ハムお楽しみ袋（683g）", [100.0, 100.0, 260.0, 120.0])]);
        let exact = priced("0018", "日本ハムお楽しみ袋", "日本ハム", None);
        let bare = priced("0250", "お楽しみ袋", "", None);
        let records = vec![exact.clone(), bare.clone()];
        let result = reconcile_page(&records, &records, &doc, &[]);
        assert!(find(&result.matches, "0018-00").is_some());
        assert!(find(&result.matches, "0250-00").is_none());
        let branded = priced("0250", "お楽しみ袋", "日本ハム", None);
        let records = vec![exact, branded];
        let result = reconcile_page(&records, &records, &doc, &[]);
        assert!(find(&result.matches, "0018-00").is_some() && find(&result.matches, "0250-00").is_some());
    }

    /// Ô bán nhiều mã (mỗi mã có tên riêng trong ô) vẫn khớp đủ từng mã.
    #[test]
    fn shared_cells_keep_every_listed_code() {
        let doc = page_of(&[
            ("●相模屋・北海道産大豆とろける生とうふ(100g×4)1パック・濃厚豆乳たっぷりスンドゥブ(300ｇ)1袋・あさりの旨み！海鮮スンドゥブ(300ｇ)1袋", [100.0, 100.0, 400.0, 160.0]),
            ("●ふじや・懐石黒胡麻どうふ・懐石金胡麻とうふ(80ｇ×2)各1パック", [600.0, 100.0, 800.0, 140.0]),
        ]);
        let records = vec![
            priced("0259", "●北海道産大豆とろける生とうふ", "相模屋", None),
            priced("0261", "●濃厚豆乳たっぷりスンドゥブ●あさりの旨み!海鮮スンドゥブ", "相模屋", None),
            priced("0279", "懐石黒胡麻どうふ", "ふじや", None),
            priced("0280", "懐石金胡麻とうふ", "ふじや", None),
        ];
        let result = reconcile_page(&records, &records, &doc, &[]);
        for key in ["0259-00", "0261-00", "0279-00", "0280-00"] {
            assert!(find(&result.matches, key).is_some(), "{key}: {:?}", result.missing.iter().map(|m| m.borrow().name_decision.clone()).collect::<Vec<_>>());
        }
        // Hai mã trùng tên (ngày/giảm giá khác nhau) cùng dùng một ô.
        let doc = page_of(&[("ペットフード・マスク", [100.0, 100.0, 240.0, 120.0])]);
        let twins = vec![priced("0003", "ペットフード・マスク", "", None), priced("0005", "ペットフード・マスク", "", None)];
        let result = reconcile_page(&twins, &twins, &doc, &[]);
        assert_eq!(result.matches.len(), 2);
    }

    /// G2: tên dính thêm chữ phía sau là sản phẩm khác (tối đa ②); chữ phía trước, quy cách thì không.
    #[test]
    fn suffix_extension_is_another_product() {
        let broccoli = priced("0065", "ブロッコリー", "熊本県などの国内産", None);
        assert!(record_name_detail(&broccoli, "ブロッコリースプラウト").score <= EXTENSION_CAP);
        for same in ["ブロッコリー(600g)", "熊本県などの国内産 ブロッコリー", "ブロッコリー 1コ ¥98"] {
            assert!(record_name_detail(&broccoli, same).score >= AUTO_MATCH, "{same}");
        }
        let shimeji = priced("0136", "ぶなしめじ", "", None);
        assert!(record_name_detail(&shimeji, "雪国ぶなしめじ 1パック").score >= AUTO_MATCH);
        let melon = priced("0401", "メロン", "", None);
        assert!(record_name_detail(&melon, "メロンパン").score < AUTO_MATCH);
        let tomato = priced("0210", "とまと", "北海道などの国内産", Some((98, 105)));
        assert!(record_name_detail(&tomato, "とまと箱").score < AUTO_MATCH);
    }

    /// Kỳ 1031: 0367-00 ghi lại phần đầu cho từng vị; tờ rơi in phần đầu một lần rồi liệt kê các vị.
    #[test]
    fn repeated_stem_name_matches_listed_flavours() {
        let name = "豆腐と油揚げのグラタン トリュフソース 豆腐 と油揚げのグラタントマトソース 豆腐と油揚 げのグラタン海老クリーミィソー ス";
        assert_eq!(
            repeated_stem_variants(name),
            vec!["豆腐と油揚げのグラタントリュフソース", "豆腐と油揚げのグラタントマトソース", "豆腐と油揚げのグラタン海老クリーミィソース"]
        );
        let gratin = priced("0367", name, "相模屋", None);
        let flyer = "●相模屋 豆腐と油揚げの グラタン ・トリュフソース ・トマトソース ・海老クリーミィソース 1コ";
        assert!(record_name_detail(&gratin, flyer).score >= AUTO_MATCH);
        assert_eq!(name_axis_match(&flyer_product(flyer), &gratin), (100.0, true));
        // Không lặp phần đầu, hoặc đã có `●`: không tách.
        for plain in ["豚肉ロース ソテー用・生姜焼用", "令和8年産 ●宮城ひとめぼれ ●無洗米 宮城ひとめぼれ", "とまと", "ペットフード・マスク"] {
            assert!(repeated_stem_variants(plain).is_empty(), "{plain}");
        }
    }

    /// Kỳ 1031: dòng 〈一例として〉 kèm giá theo 100g là chữ của 0264-00, không phải đăng nhầm.
    #[test]
    fn unit_price_line_is_list_text() {
        let raw = "＜商品機能＞\n・専用シールが目印  ・国産豚肉肩ロースしゃぶしゃぶ用230g ユニット280円\n日替";
        let pork = ListRecord { raw_text: raw.into(), ..priced("0264", "豚肉 <一例として> ・国産豚肉肩ロースし ゃぶしゃぶ用 230 g", "", Some((598, 645))) };
        let block = flyer_product("豚肉肩ロース しゃぶしゃぶ用（230ｇ） 100ｇ当たり280円（税込）");
        assert_eq!(name_axis_match(&block, &pork), (100.0, true));
        // Kỳ 1017/1031: điều kiện coupon 「税抜18,000円以上」 không phải chữ của mã khuyến mãi 冷凍食品.
        let frozen = priced("0137", "冷凍食品 合計200円(税抜)以上のお買 い上げで ポイント15倍", "", None);
        assert!(name_axis_match(&flyer_product("税抜18,000円以上"), &frozen).0 < REVIEW_BAND);
    }
}

#[cfg(test)]
mod placeholder_hold_tests {
    use super::*;

    #[test]
    fn placeholder_word_pattern_accepts_comma_grouped_zeros_only() {
        let hit = |t: &str| PLACEHOLDER_WORD_RE.find(&nfkc(t)).ok().flatten().map(|m| m.as_str().to_string());
        assert_eq!(hit("o0,000").as_deref(), Some("o0,000"));
        assert_eq!(hit("1袋（税込o0,000）").as_deref(), Some("o0,000"));
        assert_eq!(hit("¥000").as_deref(), Some("¥000"));
        for real in ["o1,000", "税抜18,000円以上", "¥10,000", "o2,980", "1,000"] {
            assert_eq!(hit(real), None, "{real}");
        }
    }

    #[test]
    fn real_price_pattern_skips_placeholders_and_plain_numbers() {
        let hit = |t: &str| REAL_PRICE_WORD_RE.is_match(&nfkc(t)).unwrap();
        for real in ["¥158", "o1,180", "1パックXo1,274）", "税込¥267）", "¥ 248"] {
            assert!(hit(real), "{real}");
        }
        for other in ["¥000", "o0,000", "（Xo000", "100ｇ当たり215円（税込）", "(300ｇ)", "12時以降", "¥5"] {
            assert!(!hit(other), "{other}");
        }
    }

    fn word(text: &str, bbox: BBox) -> crate::flyer::parse::Word {
        crate::flyer::parse::Word { text: text.into(), bbox, block_no: 0, line_no: 0, word_no: 0 }
    }

    fn page(words: Vec<crate::flyer::parse::Word>) -> ProofDocument {
        ProofDocument {
            path: "1107_A_郊外小型版_色校_検1.pdf".into(),
            edition: None,
            pages: vec![crate::flyer::parse::ProofPage {
                page_no: 1,
                width: 1500.0,
                height: 1100.0,
                text: words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join("\n"),
                words,
                image_boxes: Vec::new(),
                glyph: None,
                text_source: "odl-native-text".into(),
                mishoutei: Vec::new(),
            }],
            backend: "odl".into(),
            odl: std::sync::Arc::new(crate::odl::OdlDocument { path: String::new(), sha256: String::new(), pages: Vec::new(), render_dpi: None }),
            odl_json_path: std::path::PathBuf::new(),
            document_sha256: "test-sha".into(),
            glyph_remap: Value::Null,
        }
    }

    /// Giá chờ mà hàm gán cho sản phẩm duy nhất đã khớp: tên `name`, vùng ô `region` (List chưa có giá kiểm được).
    fn own_placeholder(doc: &ProofDocument, name: &str, region: BBox) -> Option<String> {
        let m = MatchResult { matched_text: name.into(), page: Some(1), bbox: Some(region), ..MatchResult::new(ListRecord::new("0229".into(), 0, name.into())) };
        let matches = vec![shared(m)];
        let anchors: Vec<Option<(i64, BBox)>> = matches.iter().map(|m| name_anchor(doc, &m.borrow())).collect();
        own_price_placeholder(doc, &matches, &anchors, 0)
    }

    /// 1107 郊外 mặt A, 0229-00: ô tặng điểm 豚肉 không có giá; ¥000 ngay phía trên là của ô 焼肉盛合せ.
    #[test]
    fn placeholder_above_the_name_belongs_to_the_cell_above() {
        let doc = page(vec![
            word("o000", [849.0, 488.0, 916.0, 520.0]),
            word("税込o000）", [860.0, 520.0, 916.0, 535.0]),
            word("豚肉", [802.0, 537.0, 852.0, 574.0]),
            word("（うす切・", [855.0, 540.0, 920.0, 556.0]),
            word("しゃぶしゃぶ用）", [855.0, 556.0, 960.0, 572.0]),
        ]);
        assert_eq!(own_placeholder(&doc, "豚肉 （うす切・ しゃぶしゃぶ用）", [701.0, 412.0, 1026.0, 708.0]), None);
    }

    /// 1107 毎日来店型版 mặt B, 0233-00: ¥000 cùng hàng bên trái tên là của ô 「デイリー 冷凍食品」; giá ¥248 bên phải.
    #[test]
    fn placeholder_left_of_the_name_belongs_to_the_cell_on_the_left() {
        let mut words = vec![
            word("o000", [242.0, 661.0, 300.0, 691.0]),
            word("（Xo000", [241.0, 688.0, 295.0, 707.0]),
            word("東海漬物", [307.0, 659.0, 343.0, 670.0]),
            word("こくうま", [307.0, 670.0, 343.0, 681.0]),
            word("キムチ", [307.0, 681.0, 343.0, 692.0]),
        ];
        let region = [207.0, 534.0, 443.0, 837.0];
        assert_eq!(own_placeholder(&page(words.clone()), "東海漬物 こくうま キムチ", region), None);
        // Không có giá thật thì chốt hướng vẫn đủ: ¥000 bên trái không phải giá của ô.
        words.push(word("o248", [363.0, 661.0, 420.0, 691.0]));
        assert_eq!(own_placeholder(&page(words), "東海漬物 こくうま キムチ", region), None);
    }

    /// 1031 郊外 mặt A, 0350-00: ¥000 phía dưới-trái chồng lên mép tên (ô 朝市, không bị chốt hướng loại), nhưng
    /// なす có giá ¥158 ngay dưới tên, gần tên hơn ô ¥000.
    #[test]
    fn real_price_nearer_than_the_placeholder_wins() {
        let mut words = vec![
            word("なす(5本入)", [546.0, 445.0, 622.0, 468.0]),
            word("o000", [468.0, 455.0, 552.0, 500.0]),
            word("12時以降o000", [468.0, 505.0, 552.0, 524.0]),
        ];
        let region = [446.0, 320.0, 722.0, 603.0];
        assert_eq!(own_placeholder(&page(words.clone()), "なす(5本入)", region).as_deref(), Some("o000"));
        words.push(word("o158", [560.0, 470.0, 640.0, 505.0]));
        words.push(word("税込o170）", [580.0, 505.0, 650.0, 525.0]));
        assert_eq!(own_placeholder(&page(words), "なす(5本入)", region), None);
    }

    /// Cửa hàng tờ rơi chia đều hai nhóm khác giá (3 ①Ａ 98円 / 3 ②Ａ 108円): không có một giá để so → dòng đã khớp tên
    /// phải bị giữ ② (không vào ⑤ khi kiểm chéo giá "unchecked"), lý do ghi rõ; nhóm đông hơn hẳn thì không giữ.
    #[test]
    fn tied_store_groups_hold_the_row_in_review() {
        let group = |g: &str, ex: i64, inc: i64, n: usize| FlyerGroup {
            group: g.into(),
            price_ex: Some(ex),
            price_in: Some(inc),
            stores: (0..n).map(|i| format!("S{g}{i}")).collect(),
            ..Default::default()
        };
        let run = |groups: Vec<FlyerGroup>| {
            let mut record = ListRecord::new("0274".into(), 0, "若鶏モモ肉".into());
            record.flyer_groups = groups;
            let expected = flyer_group_price(&record, "").unwrap();
            let m = MatchResult { page: Some(1), bbox: Some([10.0, 10.0, 200.0, 200.0]), price_crosscheck: "unchecked".into(), ..MatchResult::new(record) };
            let mut result = ReconcileResult { matches: vec![shared(m)], ..Default::default() };
            hold_unconfirmed_prices(&mut result, &page(vec![word("若鶏", [20.0, 20.0, 60.0, 40.0]), word("o128", [20.0, 50.0, 80.0, 80.0])]));
            (expected, result)
        };
        let (expected, result) = run(vec![group("①", 98, 105, 3), group("②", 108, 116, 3)]);
        assert!(expected.numbers.is_empty() && !expected.needs_confirmation.is_empty());
        assert!(expected.label.starts_with("価格未確定（同数グループ）: 3店"), "{}", expected.label);
        assert!(!expected.label.contains("対象外"), "{}", expected.label);
        assert!(result.matches.is_empty());
        let held = result.review[0].borrow();
        assert!(held.price_hold && held.price_reason.contains(FLYER_GROUP_TIED), "{}", held.price_reason);
        drop(held);
        // Nhóm đông hơn hẳn (62 / 2) → một giá, không giữ vì hoà.
        let (expected, result) = run(vec![group("②", 108, 116, 62), group("①", 98, 105, 2)]);
        assert_eq!(expected.numbers, vec![108, 116]);
        assert!(result.review.is_empty() && result.matches.len() == 1);
        // Cùng số cửa hàng nhưng cùng giá → không phải hoà.
        let (expected, _) = run(vec![group("①", 108, 116, 3), group("②", 108, 116, 3)]);
        assert_eq!(expected.numbers, vec![108, 116]);
    }

    /// Ca đúng của lần sửa 2026-10-03 (1107 mặt B, 0060-00 8年産新米): ¥0,000 phía dưới tên, không có giá thật → vẫn giữ.
    #[test]
    fn own_placeholder_below_the_name_is_kept() {
        let doc = page(vec![
            word("8年産新米", [188.0, 180.0, 263.0, 200.0]),
            word("銘柄未定", [188.0, 200.0, 263.0, 220.0]),
            word("o0,000", [185.0, 216.0, 315.0, 290.0]),
            word("（税込o0,000）", [200.0, 290.0, 315.0, 319.0]),
        ]);
        assert_eq!(own_placeholder(&doc, "8年産新米 銘柄未定", [88.0, 55.0, 363.0, 355.0]).as_deref(), Some("o0,000"));
    }

    /// Giá thật của ô khác nằm xa tên hơn ô giá chờ của chính sản phẩm thì không bỏ ô giá chờ.
    #[test]
    fn farther_real_price_does_not_release_own_placeholder() {
        let doc = page(vec![
            word("8年産新米", [188.0, 180.0, 263.0, 200.0]),
            word("銘柄未定", [188.0, 200.0, 263.0, 220.0]),
            word("o0,000", [185.0, 225.0, 300.0, 260.0]),
            word("o1,980", [300.0, 330.0, 360.0, 352.0]),
        ]);
        assert_eq!(own_placeholder(&doc, "8年産新米 銘柄未定", [88.0, 55.0, 363.0, 355.0]).as_deref(), Some("o0,000"));
    }

    /// Bản ghi 0092-01 北海極み握り (1114): bảng 複数売価 hai bậc `N人前 1パック`.
    fn gokumi() -> ListRecord {
        let mut record = ListRecord::new("0092".into(), 1, "北海極み握り".into());
        record.multi_prices = vec![(1, 1380, 1490), (2, 2750, 2970)];
        record.multi_price_units = vec!["人前 1パック".into(), "人前 1パック".into()];
        record
    }

    /// Lý do thiếu giá của 複数売価 chỉ nêu bậc không thấy số nào (`¥1,490` bị ODL tách chữ vẫn là bậc đã thấy), kèm
    /// giới hạn của phép kiểm (S101: bản 郊外 không in bậc 2人前).
    #[test]
    fn multi_price_reason_names_only_absent_tiers() {
        let expected = expected_price(&gokumi(), None, None);
        assert_eq!(expected.label, "1人前 1パック 1380円 (税込：1490円) / 2人前 1パック 2750円 (税込：2970円)");
        let (complete, reason) = check_expected_price(&expected, "北海極み握り\n1パック\n1,380\n（\n0\n90\n0");
        assert!(!complete);
        assert_eq!(reason, format!("thiếu giá [2750, 2970] (bậc 2人前 1パック); {MULTI_TIER_LIMIT}"));
        // Mọi bậc đều thấy ít nhất một số nhưng còn thiếu số: vẫn chưa đủ, nêu đúng số thiếu.
        let (complete, reason) = check_expected_price(&expected, "1,380\n2,750\n(2,970)");
        assert!(!complete);
        assert_eq!(reason, format!("thiếu giá [1490]; {MULTI_TIER_LIMIT}"));
        assert_eq!(check_expected_price(&expected, "1,380 (1,490) 2,750 (2,970)"), (true, String::new()));
        assert_eq!(crate::report::localize_text(&reason, "ja"), "売価 [1490] が見つかりません; 複数売価は全段の数値の有無のみ確認（段のラベルと売価の対応は未確認）");
        let (_, absent) = check_expected_price(&expected, "1,380");
        assert!(crate::report::localize_text(&absent, "ja").starts_with("売価 [2750, 2970]（2人前 1パック）が見つかりません"));
    }

    /// Kiểm chéo của giá nhiều bậc chỉ "pass" khi MỌI bậc đều thấy số quanh ô.
    #[test]
    fn multi_price_crosscheck_needs_every_tier() {
        let mut words = vec![word("北海極み握り", [100.0, 100.0, 200.0, 120.0]), word("o1,380", [100.0, 125.0, 160.0, 150.0]), word("Xo1,490）", [110.0, 150.0, 170.0, 165.0])];
        let m = MatchResult { matched_text: "北海極み握り".into(), page: Some(1), bbox: Some([90.0, 90.0, 260.0, 200.0]), ..MatchResult::new(gokumi()) };
        let expected = expected_price(&m.record, None, None);
        let (state, note) = price_crosscheck(&page(words.clone()), &m, &expected);
        assert_eq!(state, "fail");
        assert_eq!(note, "thấy 1380, 1490 nhưng không thấy bậc 2人前 1パック [2750, 2970] quanh ô (±30pt) lẫn vùng rộng");
        // Bậc 2 chỉ có ở ô xa (cách hơn 30pt): vẫn fail.
        words.push(word("o2,750", [400.0, 125.0, 460.0, 150.0]));
        let (state, note) = price_crosscheck(&page(words.clone()), &m, &expected);
        assert_eq!((state, note.ends_with("chỉ thấy ở vùng rộng ±150pt")), ("fail", true));
        // Đủ cả cặp số của bậc 2 trong vùng rộng (giá 2人前 in xa trong cùng ô / dải chân trang): pass.
        let mut far_pair = words.clone();
        far_pair.push(word("税込o2,970）", [400.0, 150.0, 460.0, 165.0]));
        assert_eq!(price_crosscheck(&page(far_pair), &m, &expected).0, "pass");
        // Chỉ một số của bậc 2 sát ô (2,750, thiếu 2,970): chưa đủ — số lẻ có thể là của ô bên cạnh (2026-10-12).
        words.push(word("o2,750", [200.0, 125.0, 260.0, 150.0]));
        assert_eq!(price_crosscheck(&page(words.clone()), &m, &expected).0, "fail");
        words.push(word("税込o2,970）", [200.0, 150.0, 260.0, 165.0]));
        assert_eq!(price_crosscheck(&page(words), &m, &expected).0, "pass");
    }

    /// Kiểm chéo thấy mọi bậc 複数売価 → giá đủ (không giữ ② chỉ vì vùng chữ hẹp không chứa bậc in xa); chưa thấy đủ
    /// bậc (fail) hoặc không có bậc → giữ nguyên.
    #[test]
    fn crosscheck_pass_on_every_tier_completes_the_price() {
        let expected = ExpectedPrice { kind: "multi".into(), numbers: vec![1380, 1490, 2750, 2970], tiers: vec![("1人前".into(), vec![1380, 1490]), ("2人前".into(), vec![2750, 2970])], ..Default::default() };
        let base = MatchResult { price_checkable: true, price_crosscheck: "pass".into(), page: Some(1), bbox: Some([90.0, 90.0, 260.0, 200.0]), ..MatchResult::new(ListRecord::new("0126".into(), 2, "北海極み握り".into())) };
        let all = page(vec![word("o1,380", [100.0, 125.0, 160.0, 150.0]), word("税込o1,490）", [100.0, 150.0, 160.0, 165.0]), word("o2,750", [380.0, 125.0, 440.0, 150.0]), word("税込o2,970）", [380.0, 150.0, 440.0, 165.0])]);
        let mut m = base.clone();
        tiers_seen_complete(&all, &mut m, &expected);
        assert!(m.price_complete && m.price_reason.starts_with("đủ giá mọi bậc"));
        // Chỉ thấy một số của bậc 2 (2,750, không có 2,970) → chưa đủ.
        let partial = page(vec![word("o1,380", [100.0, 125.0, 160.0, 150.0]), word("税込o1,490）", [100.0, 150.0, 160.0, 165.0]), word("o2,750", [380.0, 125.0, 440.0, 150.0])]);
        let mut p = base.clone();
        tiers_seen_complete(&partial, &mut p, &expected);
        assert!(!p.price_complete);
        let mut failed = MatchResult { price_crosscheck: "fail".into(), ..base.clone() };
        tiers_seen_complete(&all, &mut failed, &expected);
        assert!(!failed.price_complete);
        let mut single = base;
        tiers_seen_complete(&all, &mut single, &ExpectedPrice { numbers: vec![98, 105], ..Default::default() });
        assert!(!single.price_complete);
    }

    /// Nhận ra bản ghi List có số tiền ở vùng giá mà không mang giá nào. Chỉ để chẩn đoán, CHƯA dùng để giữ ②: người
    /// dùng 2026-10-12 chỉ yêu cầu đọc đủ 複数売価; chặn chung này còn đẩy cả mã giá nhóm ①店のみ không ký hiệu
    /// (1107 0085-00, 1104 0116-00) sang ②.
    #[test]
    fn unread_list_price_is_detected_but_not_held() {
        let doc = page(vec![word("北海極み握り", [100.0, 100.0, 200.0, 120.0]), word("o1,380", [100.0, 125.0, 160.0, 150.0])]);
        let mut record = ListRecord::new("0092".into(), 1, "北海極み握り".into());
        record.raw_text = "0092-01 202610042359\nポイント\n売\n価\n日\n替\nり\n1人前 1パック\n2人前 1パック\n1,380\n2,750\n(税込1,490)\n(税込2,970)\n複 数 売 価 差\n替\nえ\n".into();
        assert!(list_price_unread(&record));
        let m = MatchResult { matched_text: "北海極み握り".into(), page: Some(1), bbox: Some([90.0, 90.0, 260.0, 200.0]), price_crosscheck: "unchecked".into(), ..MatchResult::new(record.clone()) };
        let mut result = ReconcileResult { matches: vec![shared(m)], ..Default::default() };
        hold_unconfirmed_prices(&mut result, &doc);
        assert!(result.review.is_empty() && result.matches.len() == 1);
        // Đã đọc được giá (bảng, %引, giá nhóm) hoặc trang không có số tiền: không thuộc chặn này.
        let mut read = record.clone();
        read.multi_prices = vec![(1, 1380, 1490)];
        assert!(!list_price_unread(&read));
        let mut discount = record.clone();
        discount.discount_pct = Some(20.0);
        assert!(!list_price_unread(&discount));
        let mut blank = record;
        blank.raw_text = "0092-01 202610042359\nポイント\n売\n価\n日\n替\nり\n1パック\n複 数 売 価\n差\n替\nえ\n".into();
        assert!(!list_price_unread(&blank));
    }
}
