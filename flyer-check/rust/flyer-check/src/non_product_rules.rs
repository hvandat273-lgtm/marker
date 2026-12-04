//! Luật nhận diện văn bản không phải sản phẩm trên bản in thử (bản Rust của
//! `non_product_rules.py`). Luật là DỮ LIỆU: kỳ sau có mẫu mới thì bổ sung file.
//!
//! Tầng 1 `boilerplate` (khung cố định) → tầng 2 `not_product_like` (mảnh vụn) →
//! chỉ `candidate` mới được đưa vào so khớp.

use std::path::Path;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::Value;

use crate::normalize::{compact_name, nfkc};
use crate::pyvalue::object;

pub const BOILERPLATE: &str = "boilerplate";
pub const NOT_PRODUCT_LIKE: &str = "not_product_like";
pub const CANDIDATE: &str = "candidate";
pub const DEFAULT_MIN_NAME_CHARS: usize = 4;
const BUILTIN_VERSION: &str = "builtin-0815-1";

const BUILTIN_PREFIXES: &[&str] = &["※", "「", "☆", "＊"];

const BUILTIN_KEYWORDS: &[&str] = &[
    "有効期間", "消費税", "税率", "税込価格", "ポイント", "ご容赦", "併用",
    "カード", "nanaco", "ナナコ", "イメージ", "お一人", "クーポン", "対象外",
    "レジにて", "販売はいたしません", "表示しております", "除きます",
    "限ります", "適用外", "取扱いのない",
    "リストは", "後送", "一例として", "商品名", "販売売価", "掲載",
    "写真指定", "願います", "画像カット", "記載無し", "差し替え", "要確認",
    "表示価格", "割引後", "希望小売", "メーカー希望", "店での",
    "色校", "郊外小型版", "日常型版", "毎日来店型版", "号 B4", "B面", "A面",
    "限り", "大市", "ざんまい", "自慢の", "海の幸",
    "チラシ", "ホームページ", "york-inc", "ヨークマート", "ヨークフーズ",
    "イトーヨーカ堂", "営業時間", "地図", "再生紙", "インターネット",
    "広告実施店", "実施しておりません", "お間違え", "ご来店",
];

const BUILTIN_STORE_TOKENS: &[&str] = &[
    "習志野台", "平和台", "下前", "都賀", "五香", "湘南台", "西新井", "厚木",
    "秦野", "鎌ヶ谷", "梅島", "咲が丘", "西大竹", "草加", "八柱", "新柏",
    "戸塚深谷町", "藤沢六会", "南毛利", "東道野辺", "伊勢原成瀬", "妻田",
    "立場", "ララガーデン川口", "六高台", "青葉台",
];

const BUILTIN_UNIT_TOKENS: &[&str] = &[
    "1パック", "2パック", "3パック", "各1パック", "各1袋", "各1本", "各1コ",
    "各1個", "よりどり", "後送", "増量", "各2食入", "1袋", "1本", "1コ", "1個",
];

const BUILTIN_ORIGIN_TOKENS: &[&str] = &[
    "国産", "国内産", "国内産原料", "北海道産原料", "北海道産", "カナダ産",
    "メキシコ産", "アルゼンチン産", "岩手県産", "鹿児島", "千葉県", "原料原産地",
];

const BUILTIN_BRAND_TOKENS: &[&str] = &[
    "アサヒ", "サッポロ", "サントリー", "キリン", "フジッコ", "プリマハム",
    "伊藤ハム", "森永製菓", "ヤマザキ", "木村屋", "マルちゃん", "ピックルス",
    "ヒガシマル", "ケンミン", "丸星食品", "山安干物", "一正", "紀文", "久原",
    "日清", "明治", "ニチレイ",
    "キユーピー", "不二家", "マルコメ", "味の素", "ハウス", "カゴメ",
    "エスビー", "永谷園", "大塚食品", "ハウス食品", "キッコーマン",
];

const MEASURE_WORDS: &[&str] = &[
    "パック", "本体", "税込", "均一", "均", "各", "点", "枚", "入", "個", "コ",
    "袋", "本", "食", "尾", "巻", "当たり", "円", "g", "ｇ", "kg", "ml", "㎖",
];

static ORIGIN_PHRASE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[一-鿿ぁ-ゟ゠-ヿ又はまたは等などの・、,\s]{0,24}(?:国内産|国産|産))$").unwrap());
static PHONE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"0\d{1,3}\s*[（(]\s*\d{2,4}\s*[)）]\s*\d{3,4}").unwrap());
static PRICE_NOISE_RE: LazyLock<FancyRegex> =
    LazyLock::new(|| FancyRegex::new(r"[0-9,.．、〜~％%＋+－\-]|[oXe](?=[0-9])|(?<=[0-9])[oXe]|[oXe]$").unwrap());
static UNIT_SHAPE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[（(].{0,24}[)）]$|^各?\d+[パック個本袋点枚コ食尾]$|^\d{2}/\d{2}|^\d+[gｇkgml㎖]+$").unwrap()
});
static JAPANESE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[一-鿿ぁ-ゟ゠-ヿ]").unwrap());

fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

/// Bộ luật đã được duyệt. `version` đi vào báo cáo để truy vết.
#[derive(Clone, Debug)]
pub struct NonProductRules {
    pub version: String,
    pub approved_by: String,
    pub source: String,
    pub min_name_chars: usize,
    pub prefixes: Vec<String>,
    pub keywords: Vec<String>,
    pub store_tokens: Vec<String>,
    pub unit_tokens: Vec<String>,
    pub origin_tokens: Vec<String>,
    pub brand_tokens: Vec<String>,
}

impl Default for NonProductRules {
    fn default() -> Self {
        NonProductRules {
            version: BUILTIN_VERSION.into(),
            approved_by: "builtin".into(),
            source: "builtin".into(),
            min_name_chars: DEFAULT_MIN_NAME_CHARS,
            prefixes: owned(BUILTIN_PREFIXES),
            keywords: owned(BUILTIN_KEYWORDS),
            store_tokens: owned(BUILTIN_STORE_TOKENS),
            unit_tokens: owned(BUILTIN_UNIT_TOKENS),
            origin_tokens: owned(BUILTIN_ORIGIN_TOKENS),
            brand_tokens: owned(BUILTIN_BRAND_TOKENS),
        }
    }
}

impl NonProductRules {
    pub fn stats(&self) -> Value {
        object([
            ("non_product_rules_version", Value::from(self.version.clone())),
            ("non_product_rules_source", Value::from(self.source.clone())),
            ("non_product_rules_approved_by", Value::from(self.approved_by.clone())),
        ])
    }

    /// Tầng 1: trả mã luật đã khớp, hoặc chuỗi rỗng.
    pub fn is_boilerplate(&self, text: &str) -> String {
        let normalized_owned = nfkc(text);
        let normalized = crate::pystr::strip(&normalized_owned);
        if normalized.is_empty() {
            return String::new();
        }
        let lowered = crate::pystr::lower(normalized);
        let compact = compact_name(normalized);
        let unwrapped = normalized.trim_start_matches(|c: char| "（(【［[〈《 ".contains(c));
        for prefix in &self.prefixes {
            if normalized.starts_with(prefix.as_str()) || unwrapped.starts_with(prefix.as_str()) {
                return format!("prefix:{prefix}");
            }
        }
        for keyword in &self.keywords {
            if lowered.contains(&crate::pystr::lower(keyword)) || compact.contains(&compact_name(keyword)) {
                return format!("keyword:{keyword}");
            }
        }
        for store in &self.store_tokens {
            if normalized.contains(store.as_str()) || compact.contains(&compact_name(store)) {
                return format!("store:{store}");
            }
        }
        if PHONE_RE.is_match(normalized) {
            return "phone_number".into();
        }
        String::new()
    }

    /// Tầng 2: chuỗi rỗng nếu đủ tư cách; ngược lại trả lý do loại.
    pub fn is_product_like(&self, text: &str) -> String {
        let normalized_owned = nfkc(text);
        let normalized = crate::pystr::strip(&normalized_owned);
        let compact = compact_name(normalized);
        if compact.chars().count() < self.min_name_chars {
            return format!("too_short:<{}", self.min_name_chars);
        }
        if UNIT_SHAPE_RE.is_match(normalized) {
            return "unit_shape".into();
        }
        for (tokens, label) in [(&self.unit_tokens, "unit"), (&self.origin_tokens, "origin")] {
            for token in tokens {
                if compact == compact_name(token) {
                    return format!("{label}:{token}");
                }
            }
        }
        if ORIGIN_PHRASE_RE.is_match(normalized) {
            return "origin_phrase".into();
        }
        for token in &self.brand_tokens {
            if compact == compact_name(token) {
                return format!("brand:{token}");
            }
        }
        if !JAPANESE_RE.is_match(normalized) {
            return "no_japanese".into();
        }
        if self.name_residue(normalized).chars().count() < self.min_name_chars {
            return "price_only".into();
        }
        String::new()
    }

    fn name_residue(&self, normalized: &str) -> String {
        let mut residue = PRICE_NOISE_RE.replace_all(normalized, "").into_owned();
        for token in self.unit_tokens.iter().map(String::as_str).chain(MEASURE_WORDS.iter().copied()) {
            residue = residue.replace(token, "");
        }
        compact_name(&residue)
    }

    /// Phân loại một đoạn văn bản: `(verdict, lý do)`.
    pub fn classify(&self, text: &str) -> (&'static str, String) {
        let rule = self.is_boilerplate(text);
        if !rule.is_empty() {
            return (BOILERPLATE, rule);
        }
        let reason = self.is_product_like(text);
        if !reason.is_empty() {
            return (NOT_PRODUCT_LIKE, reason);
        }
        (CANDIDATE, String::new())
    }
}

fn string_list(payload: &serde_json::Map<String, Value>, key: &str, fallback: &[&str]) -> Result<Vec<String>, String> {
    match payload.get(key) {
        None => Ok(owned(fallback)),
        Some(Value::Array(items)) if items.iter().all(Value::is_string) => {
            Ok(items.iter().map(|v| v.as_str().unwrap().to_string()).collect())
        }
        Some(_) => Err(format!("non_product_rules.{key} phải là mảng chuỗi")),
    }
}

fn truthy_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => crate::normalize::python_str(other),
    }
}

/// Nạp file luật. Không có file thì dùng bộ dựng sẵn đã đo trên kỳ 0815.
pub fn load_non_product_rules(path: Option<&Path>) -> Result<NonProductRules, String> {
    let Some(path) = path else { return Ok(NonProductRules::default()) };
    let payload: Value =
        serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| e.to_string())?;
    let Value::Object(payload) = payload else { return Err("non-product rules phải là JSON object".into()) };
    let version = crate::pystr::strip(&truthy_string(payload.get("version"))).to_string();
    let approved_by = crate::pystr::strip(&truthy_string(payload.get("approved_by"))).to_string();
    if version.is_empty() || approved_by.is_empty() {
        return Err("non-product rules cần version và approved_by".into());
    }
    let minimum = match payload.get("min_name_chars") {
        None => DEFAULT_MIN_NAME_CHARS as i64,
        Some(Value::Number(n)) if n.is_i64() || n.is_u64() => n.as_i64().unwrap_or(0),
        Some(Value::Bool(b)) => i64::from(*b),
        Some(_) => 0,
    };
    if minimum < 1 {
        return Err("non_product_rules.min_name_chars phải là số nguyên dương".into());
    }
    Ok(NonProductRules {
        version,
        approved_by,
        source: path.to_string_lossy().into_owned(),
        min_name_chars: minimum as usize,
        prefixes: string_list(&payload, "prefixes", BUILTIN_PREFIXES)?,
        keywords: string_list(&payload, "keywords", BUILTIN_KEYWORDS)?,
        store_tokens: string_list(&payload, "store_tokens", BUILTIN_STORE_TOKENS)?,
        unit_tokens: string_list(&payload, "unit_tokens", BUILTIN_UNIT_TOKENS)?,
        origin_tokens: string_list(&payload, "origin_tokens", BUILTIN_ORIGIN_TOKENS)?,
        brand_tokens: string_list(&payload, "brand_tokens", BUILTIN_BRAND_TOKENS)?,
    })
}
