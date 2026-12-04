//! Phân loại dòng 🔴 "đăng nhầm" để người soát biết ngay đó là gì (bản Rust của
//! `unlisted_hints.py`). Khối chữ không khớp List vẫn báo đỏ; nhãn chỉ giúp xử lý nhanh.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::Value;

use crate::models::ListRecord;
use crate::normalize::{compact_name, match_name, nfkc};
use crate::pyvalue::object;

pub const DUMMY_TEXT: &str = "dummy_text";
pub const SECTION_HEADING: &str = "section_heading";
pub const LIST_FRAGMENT: &str = "list_fragment";
pub const NOTICE_TEXT: &str = "notice_text";
pub const ATTRIBUTE_FRAGMENT: &str = "attribute_fragment";
pub const UNKNOWN_PRODUCT: &str = "unknown_product";

pub const HINT_ORDER: [&str; 6] = [DUMMY_TEXT, SECTION_HEADING, LIST_FRAGMENT, NOTICE_TEXT, ATTRIBUTE_FRAGMENT, UNKNOWN_PRODUCT];

const LABELS_VI: &[(&str, &str)] = &[
    ("hint_label", "Phân loại"),
    ("hint_breakdown", "Phân loại dòng đăng nhầm"),
    ("hint_matched", "dấu hiệu"),
    ("hint_section_item", "nhãn bộ phận + tên hàng"),
    ("hint_list_match", "khớp List"),
    ("hint_dummy_text", "Chữ mẫu chưa thay"),
    ("hint_dummy_text_note", "ô còn chữ/giá mẫu của bản dàn trang"),
    ("hint_section_heading", "Tiêu đề khu vực"),
    ("hint_section_heading_note", "nhãn bộ phận/khu vực trên tờ rơi, không phải tên sản phẩm"),
    ("hint_list_fragment", "Mảnh chữ của sản phẩm có trong List"),
    ("hint_list_fragment_note", "tên/xuất xứ/hãng của một mã List bị tách thành khối riêng"),
    ("hint_notice_text", "Chú thích / câu quảng cáo"),
    ("hint_notice_text_note", "điều kiện bán, giờ bán, câu quảng cáo — không phải tên sản phẩm"),
    ("hint_attribute_fragment", "Mảnh mô tả sản phẩm"),
    ("hint_attribute_fragment_note", "xuất xứ/quy cách/mô tả đứng lẻ, thuộc một ô sản phẩm bên cạnh"),
    ("hint_unknown_product", "Có thể là sản phẩm thật không có trong List"),
    ("hint_unknown_product_note", "không có dấu hiệu chắc chắn của tiêu đề/chú thích — cần kiểm tra kỹ"),
    ("rec_hint_dummy_text", "Thay chữ/giá mẫu bằng nội dung thật trước khi phát hành"),
    ("rec_hint_section_heading", "Xác nhận đây là tiêu đề khu vực rồi bỏ qua; nếu là sản phẩm thì bổ sung vào List"),
    ("rec_hint_list_fragment", "Kiểm tra ô của mã List đã khớp — tên trên tờ rơi bị tách hoặc ghi khác List"),
    ("rec_hint_notice_text", "Xác nhận đây là chú thích/quảng cáo rồi bỏ qua"),
    ("rec_hint_attribute_fragment", "Kiểm tra ô sản phẩm bên cạnh; mảnh mô tả này thuộc ô đó"),
    ("rec_hint_unknown_product", "Gỡ/thay sản phẩm hoặc bổ sung ngoại lệ đăng được phê duyệt"),
];

const LABELS_JA: &[(&str, &str)] = &[
    ("hint_label", "分類"),
    ("hint_breakdown", "誤掲載の分類"),
    ("hint_matched", "判定根拠"),
    ("hint_section_item", "部門ラベル＋品名"),
    ("hint_list_match", "リスト一致"),
    ("hint_dummy_text", "ダミー文字が未差替え"),
    ("hint_dummy_text_note", "レイアウトのダミー文字・仮売価が残っています"),
    ("hint_section_heading", "売場見出し"),
    ("hint_section_heading_note", "部門・売場の見出しで、商品名ではありません"),
    ("hint_list_fragment", "リスト掲載商品の文字断片"),
    ("hint_list_fragment_note", "リスト商品の商品名・産地・メーカーが別ブロックに分かれています"),
    ("hint_notice_text", "注記・キャッチコピー"),
    ("hint_notice_text_note", "販売条件・販売時間・キャッチコピーで、商品名ではありません"),
    ("hint_attribute_fragment", "商品説明の断片"),
    ("hint_attribute_fragment_note", "産地・規格・説明のみのブロックで、隣接する商品枠の一部です"),
    ("hint_unknown_product", "リストにない実商品の可能性"),
    ("hint_unknown_product_note", "見出し・注記と断定できる特徴がありません。重点確認してください"),
    ("rec_hint_dummy_text", "発行前にダミー文字・仮売価を正式な内容に差し替えてください"),
    ("rec_hint_section_heading", "売場見出しであることを確認してください。商品の場合はリストに追加してください"),
    ("rec_hint_list_fragment", "一致したリスト商品の枠を確認してください（商品名の分割またはリストとの表記差）"),
    ("rec_hint_notice_text", "注記・キャッチコピーであることを確認してください"),
    ("rec_hint_attribute_fragment", "隣接する商品枠を確認してください（この説明文はその枠の一部です）"),
    ("rec_hint_unknown_product", "商品を削除・差替えするか、承認済み掲載例外を追加してください"),
];

/// Nhãn hiển thị theo ngôn ngữ (`HINT_LABELS[language]`, mặc định vi).
pub fn hint_label(language: &str, key: &str) -> Option<&'static str> {
    let table = if language == "ja" { LABELS_JA } else { LABELS_VI };
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn text_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => crate::normalize::python_str(other),
    }
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).map(|a| a.iter().map(crate::normalize::python_str).collect()).unwrap_or_default()
}

/// `Tiêu đề khu vực — nhãn bộ phận… (dấu hiệu: 青果)` cho báo cáo và PDF.
pub fn hint_text(hint: &serde_json::Map<String, Value>, language: &str) -> String {
    let code = text_value(hint.get("code"));
    if code.is_empty() {
        return String::new();
    }
    let label = hint_label(language, &format!("hint_{code}")).map(str::to_string).unwrap_or_else(|| code.clone());
    let note = hint_label(language, &format!("hint_{code}_note")).unwrap_or("");
    let mut text = format!("{label} — {note}").trim_end_matches([' ', '—']).to_string();
    let keys = string_list(hint.get("list_keys"));
    let names = string_list(hint.get("list_names"));
    let matched = text_value(hint.get("matched"));
    if !keys.is_empty() {
        let pairs: Vec<String> =
            keys.iter().enumerate().map(|(i, key)| names.get(i).map(|n| format!("{key} {n}")).unwrap_or_else(|| key.clone())).collect();
        text += &format!(" ({}: {})", hint_label(language, "hint_list_match").unwrap(), pairs.join("; "));
    } else if code == UNKNOWN_PRODUCT && matched.contains(" + ") {
        text += &format!(" ({}: {matched})", hint_label(language, "hint_section_item").unwrap());
    } else if !matched.is_empty() {
        text += &format!(" ({}: {matched})", hint_label(language, "hint_matched").unwrap());
    }
    text
}

static PRICE_GLYPH_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"X?o[\d,]+|X(?=o)|[（(]\s*[)）]").unwrap());
static PLACEHOLDER_PRICE_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?<![\d,])o0{2,}(?![\d,])|¥\s*0{2,}").unwrap());
static DUMMY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)ダミー|ﾀﾞﾐｰ|サンプル|^テキスト$|^text$|^dummy").unwrap());
static BULLET_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[●○◆◇■□★☆※]").unwrap());
static SPACES_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
const SECTION_WORDS: &[&str] = &[
    "惣菜", "お惣菜", "青果", "野菜", "果物", "精肉", "鮮魚", "水産", "デイリー", "日配", "銘菓", "菓子", "加工食品", "冷凍食品",
    "ベーカリー", "パン", "酒", "お酒", "飲料", "住居", "衣料", "寿司", "弁当", "生花", "ドラッグ",
];
const SECTION_TAIL_WORDS: &[&str] = &["頻度品", "よりどりセール", "セール", "特集", "コーナー"];
static NOTICE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"から販売|販売いたします|販売します|場合は|未満|以上お買上|お一人様|限定\s*\d*|数量限定|期間計|なくなり次第|売り切れ|アプリ|お得に|お買物|お買い物|ご利用|ご了承|予めご|あらかじめ|実施店|対象店",
    )
    .unwrap()
});
static COPY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[!！]\s*$").unwrap());
static ATTRIBUTE_RES: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    [
        Regex::new(r"^(?:[・･]|などの|等の|の\s|原料原産地|原産地|産地)").unwrap(),
        Regex::new(r"(?:産|産地|産など|産等|等の国内産|などの国内産|国内産|国産)$").unwrap(),
        Regex::new(r"部位|使用|入り$|仕立て$|風味$").unwrap(),
        Regex::new(r"^(?:\d+\s*(?:ネット|パック|袋|本|個|コ|点|枚|尾|切|玉|束|房|株))+$").unwrap(),
    ]
});
static BRACKET_SPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\s（）()]+").unwrap());
static QUANTITY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[（(]?\s*\d+(?:[.,]\d+)?\s*(?:ml|㎖|l|g|ｇ|kg|切|巻|本|個|コ|袋|枚|尾|食|入|パック|ネット)(?:\s*[+＋]\s*\d+\s*\D{0,2})?\s*[)）]?")
        .unwrap()
});
static SECTION_QUANTITY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\d+\s*(?:PK|P|パック|点|品)$").unwrap());
static SECTION_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\s・/／]+").unwrap());

const FRAGMENT_MIN_COVER: f64 = 0.6;
const FRAGMENT_MIN_CHARS: usize = 3;
const LABELLED_ITEM_MIN_COVER: f64 = 0.85;

#[derive(Clone, Debug, Default)]
pub struct UnlistedHint {
    pub code: String,
    pub matched: String,
    pub list_keys: Vec<String>,
    pub list_names: Vec<String>,
}

impl UnlistedHint {
    fn new(code: &str, matched: &str) -> Self {
        UnlistedHint { code: code.into(), matched: matched.into(), ..Default::default() }
    }

    pub fn as_dict(&self) -> serde_json::Map<String, Value> {
        let Value::Object(map) = object([
            ("code", Value::from(self.code.clone())),
            ("matched", Value::from(self.matched.clone())),
            ("list_keys", Value::from(self.list_keys.clone())),
            ("list_names", Value::from(self.list_names.clone())),
        ]) else {
            unreachable!()
        };
        map
    }
}

fn clean(text: &str) -> String {
    let value = nfkc(text);
    let value = PRICE_GLYPH_RE.replace_all(&value, " ");
    let value = BULLET_RE.replace_all(&value, " ");
    crate::pystr::strip(&SPACES_RE.replace_all(&value, " ")).to_string()
}

fn covered_chars(text: &[char], target: &str, out: &mut BTreeSet<usize>) {
    let target: Vec<char> = target.chars().collect();
    if text.is_empty() || target.is_empty() {
        return;
    }
    for (a, _, size) in crate::difflib::matching_blocks(text, &target) {
        if size >= 2 {
            out.extend(a..a + size);
        }
    }
}

fn list_fragment(text: &str, records: &[ListRecord], min_cover: f64) -> Option<UnlistedHint> {
    let compact: Vec<char> = compact_name(&match_name(&QUANTITY_RE.replace_all(text, " "))).chars().collect();
    if compact.len() < FRAGMENT_MIN_CHARS {
        return None;
    }
    let mut scored: Vec<(f64, &ListRecord)> = Vec::new();
    for record in records {
        let mut covered = BTreeSet::new();
        covered_chars(&compact, &compact_name(&match_name(&record.name)), &mut covered);
        covered_chars(&compact, &compact_name(&record.maker_or_origin), &mut covered);
        if covered.len() < FRAGMENT_MIN_CHARS {
            continue;
        }
        let ratio = covered.len() as f64 / compact.len() as f64;
        if ratio >= min_cover {
            scored.push((ratio, record));
        }
    }
    if scored.is_empty() {
        return None;
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then_with(|| a.1.key().cmp(&b.1.key())));
    let best = scored[0].0;
    let winners: Vec<&ListRecord> = scored.iter().filter(|(r, _)| *r >= best - 0.05).map(|(_, rec)| *rec).take(3).collect();
    Some(UnlistedHint {
        code: LIST_FRAGMENT.into(),
        matched: format!("{}%", crate::pymath::round_half_even(best * 100.0) as i64),
        list_keys: winners.iter().map(|r| r.key()).collect(),
        list_names: winners
            .iter()
            .map(|r| if r.maker_or_origin.is_empty() { r.name.clone() } else { format!("{} ({})", r.name, r.maker_or_origin) })
            .collect(),
    })
}

/// `(tên bộ phận, phần còn lại)` nếu khối chữ mở đầu bằng tên bộ phận.
fn section_heading(cleaned: &str) -> (String, String) {
    let tokens: Vec<&str> = SECTION_SPLIT_RE.split(cleaned).filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() || !SECTION_WORDS.contains(&tokens[0]) {
        return (String::new(), String::new());
    }
    let rest: Vec<&str> = tokens[1..]
        .iter()
        .copied()
        .filter(|t| !SECTION_WORDS.contains(t) && !SECTION_TAIL_WORDS.contains(t) && !SECTION_QUANTITY_RE.is_match(t))
        .collect();
    (tokens[0].to_string(), rest.join(" "))
}

/// Gắn nhãn cho một khối chữ trên tờ rơi đã bị kết luận 🔴 đăng nhầm.
pub fn classify_unlisted(text: &str, records: &[ListRecord]) -> UnlistedHint {
    let raw_owned = nfkc(text);
    let raw = crate::pystr::strip(&raw_owned);
    let cleaned = clean(raw);
    if let Some(hit) = DUMMY_RE.find(&cleaned) {
        return UnlistedHint::new(DUMMY_TEXT, hit.as_str());
    }
    if PLACEHOLDER_PRICE_RE.is_match(raw).unwrap_or(false) {
        return UnlistedHint::new(DUMMY_TEXT, "o000");
    }
    let (section, rest) = section_heading(&cleaned);
    if !section.is_empty() && rest.is_empty() {
        return UnlistedHint::new(SECTION_HEADING, &section);
    }
    if !section.is_empty() {
        if let Some(fragment) = list_fragment(&rest, records, LABELLED_ITEM_MIN_COVER) {
            return fragment;
        }
        return UnlistedHint::new(UNKNOWN_PRODUCT, &format!("{section} + {rest}"));
    }
    if let Some(fragment) = list_fragment(&cleaned, records, FRAGMENT_MIN_COVER) {
        return fragment;
    }
    if let Some(notice) = NOTICE_RE.find(&cleaned) {
        return UnlistedHint::new(NOTICE_TEXT, crate::pystr::strip(notice.as_str()));
    }
    if COPY_RE.is_match(&cleaned) {
        return UnlistedHint::new(NOTICE_TEXT, "!");
    }
    let compact = BRACKET_SPACE_RE.replace_all(&cleaned, "");
    for pattern in ATTRIBUTE_RES.iter() {
        if let Some(hit) = pattern.find(&compact).or_else(|| pattern.find(&cleaned)) {
            return UnlistedHint::new(ATTRIBUTE_FRAGMENT, hit.as_str());
        }
    }
    UnlistedHint::new(UNKNOWN_PRODUCT, "")
}
