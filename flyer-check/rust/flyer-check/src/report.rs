//! Stage 7 — báo cáo 5 loại + validator evidence (bản Rust của `report.py`).
//!
//! Validator là chốt chặn: dòng nào không truy được về `source_file + page + evidence`
//! thì báo cáo bị đánh INVALID (PLAN 4.3).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::editions::Edition;
use crate::filters::{day_label, RequiredList};
use crate::flyer::parse::ProofDocument;
use crate::hashing::sha256_bytes;
use crate::models::{level_icon, level_order, EvidenceRef, Finding, ListRecord, MachineConclusion, MachineJudgeNote, PriceRequirement};
use crate::normalize::match_name;
use crate::pyfmt::{float_tuple, format_g, str_value, thousands};
use crate::pyjson::{dumps_indent, dumps_sorted};
use crate::pymath::round_to;
use crate::pyvalue::object;
use crate::reconcile::{coverage_evidence, snapshot_coverage_evidence, upsert, ReconcileResult};
use crate::report_labels::{JA_EXACT, LABELS_JA, LABELS_VI};
use crate::unlisted_hints::{classify_unlisted, hint_text, HINT_ORDER};

pub type Stats = Map<String, Value>;

/// Bảng nhãn theo ngôn ngữ (vi mặc định).
#[derive(Clone, Copy)]
pub struct Lang(&'static [(&'static str, &'static str)]);

impl Lang {
    pub fn of(language: &str) -> Lang {
        Lang(if language == "ja" { LABELS_JA } else { LABELS_VI })
    }

    pub fn get(&self, key: &str) -> Option<&'static str> {
        self.0.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    pub fn l(&self, key: &str) -> &'static str {
        self.get(key).unwrap_or_else(|| panic!("thiếu nhãn báo cáo: {key}"))
    }
}

static JA_SUBSTITUTIONS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"cửa hàng (\S+) không thuộc 版 (.+?) theo cấu hình", "店舗 ${1} は設定上、版 ${2} の対象外です"),
        (r"chưa có bảng cửa hàng thuộc nhóm giá ([^;]+)", "価格グループ ${1} の所属店舗表がありません"),
        (r"chưa biết cửa hàng (\S+) có thuộc nhóm ([^;]+)", "店舗 ${1} が価格グループ ${2} に属するか未確認です"),
        (
            r"chưa có bảng 版 ↔ cửa hàng \(実施店パターン№ (.*?) giống nhau ở mọi bản ghi nên không phân biệt được 版\)",
            "版↔店舗対応表がありません（実施店パターン№ ${1} は全レコードで同一のため、版を識別できません）",
        ),
        (
            r"cả ([0-9]+) cửa hàng trong ô 広告実施店 của tờ rơi đều bị gạch trên lưới List",
            "チラシの広告実施店 ${1} 店がすべて商品リストの実施店グリッドで見扱い（グレー）です",
        ),
        (
            r"chỉ còn 1 cửa hàng của tờ rơi không bị gạch trên lưới List \((.*?)\) — nghi lỗi nhập bản gốc, cần xác nhận",
            "チラシの広告実施店のうち実施店グリッドで有効なのは 1 店のみ（${1}）— 原稿の入力ミスの可能性があるため確認が必要です",
        ),
        (
            r"không còn cửa hàng nào trong ([0-9]+) cửa hàng đã ghép mã; còn ([0-9]+) cửa hàng trên tờ rơi chưa ghép được mã \((.*?)\)",
            "店舗コードを特定できた ${1} 店はすべて見扱いです。店舗コード未特定の広告実施店が ${2} 店あります（${3}）",
        ),
        (
            r"đọc được ([0-9]+) tên cửa hàng trên ([0-9]+) số điện thoại trong ô 広告実施店",
            "広告実施店欄で電話番号 ${2} 件に対し店舗名を ${1} 件しか読み取れません",
        ),
        (
            r"ô 広告実施店 có ([0-9]+) tên cửa hàng theo lưới List nhưng chỉ đọc được ([0-9]+) tên",
            "広告実施店欄に実施店グリッドの店舗名が ${1} 件ありますが、読み取れたのは ${2} 件です",
        ),
        (
            r"không đọc được ô 広告実施店 trên tờ rơi — chưa lọc List theo cửa hàng",
            "チラシの広告実施店欄を読み取れないため、店舗による商品リストの絞り込みを行っていません",
        ),
        (
            r"tên cửa hàng trong ô 広告実施店 chưa ghép được mã trên lưới List: (.*)",
            "広告実施店欄の店舗名のうち、商品リストの店舗コードを特定できないもの: ${1}",
        ),
        (r"thiếu mức giảm ([0-9.]+)%", "割引率 ${1}% が見つかりません"),
        (r"thiếu giá (\[[^\]]*\]) \(bậc ([^)]*)\)", "売価 ${1}（${2}）が見つかりません"),
        (r"thiếu giá (\[[^\]]*\])", "売価 ${1} が見つかりません"),
        (r"đã quét toàn bộ trang:", "全ページ確認済み:"),
        (r"đọc được:", "抽出値:"),
        (r"khớp tên:", "商品名一致:"),
        (r"vùng đọc:", "確認範囲:"),
        (r"day_override_unknown:([^;\s]+)", "日付上書き設定に存在しない商品リストコードがあります: ${1}"),
        (r"page_total không nhất quán:", "page_total が不整合です:"),
        (r"thiếu trang (.*?), số trang trùng=([0-9]+)", "欠落ページ=${1}、重複ページ数=${2}"),
        (r"thiếu evidence", "evidence がありません"),
        (r"evidence thiếu source_file", "evidence に source_file がありません"),
        (r"bbox (.*?) nằm ngoài trang ([0-9]+)", "bbox ${1} がページ ${2} の範囲外です"),
        (r"kết luận 🟠 thiếu bằng chứng coverage toàn trang", "🟠判定に全ページ coverage evidence がありません"),
    ]
    .into_iter()
    .map(|(p, r)| (Regex::new(p).unwrap(), r))
    .collect()
});

static JA_EXACT_SORTED: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| {
    let mut items: Vec<(&str, &str)> = JA_EXACT.to_vec();
    items.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
    items
});

/// Dịch văn bản sinh ra trong báo cáo, giữ nguyên chữ nguồn của sản phẩm.
pub fn localize_text(value: &str, language: &str) -> String {
    if let Some(label) = Lang::of(language).get(value) {
        return label.to_string();
    }
    if language != "ja" || value.is_empty() {
        return value.to_string();
    }
    let mut text = value.to_string();
    for (source, target) in JA_EXACT_SORTED.iter() {
        text = text.replace(source, target);
    }
    for (pattern, replacement) in JA_SUBSTITUTIONS.iter() {
        text = pattern.replace_all(&text, *replacement).into_owned();
    }
    text
}

pub fn localized_value(value: &Value, language: &str) -> Value {
    match value {
        Value::String(s) => Value::from(localize_text(s, language)),
        Value::Array(items) => Value::Array(items.iter().map(|v| localized_value(v, language)).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), localized_value(v, language))).collect()),
        other => other.clone(),
    }
}

/// Khoảng loại của phụ lục (trang là chuỗi để báo cáo chung ghi được `1/A`).
#[derive(Clone, Debug)]
pub struct SpanRow {
    pub page: String,
    pub rule: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct ReportInventory {
    pub boilerplate_spans: Vec<SpanRow>,
    pub fragment_spans: Vec<SpanRow>,
    pub rules_version: String,
}

#[derive(Clone, Debug)]
pub struct PriceNote {
    pub name: String,
    pub expected: String,
    pub complete: bool,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub edition: Edition,
    pub language: String,
    pub findings: Vec<Finding>,
    pub stats: Stats,
    pub validation_errors: Vec<String>,
    pub run_status: String,
    pub inventory: Option<ReportInventory>,
    pub price_notes: Vec<PriceNote>,
}

impl Report {
    pub fn valid(&self) -> bool {
        self.validation_errors.is_empty()
    }

    pub fn status(&self) -> &'static str {
        if !self.valid() {
            return "INVALID";
        }
        let levels: BTreeSet<&str> = self.findings.iter().map(|f| f.level.as_str()).collect();
        if levels.iter().any(|l| matches!(*l, "RED" | "ORANGE" | "IMAGE")) {
            return "FAIL";
        }
        if levels.contains("YELLOW") {
            return "REVIEW_REQUIRED";
        }
        let has_clean = self.findings.iter().any(|f| f.code == "clean");
        if levels.len() == 1 && levels.contains("GREEN") && (self.run_status == "COMPLETE" || has_clean) {
            return "OK";
        }
        "REVIEW_REQUIRED"
    }

    pub fn stat(&self, key: &str) -> Option<&Value> {
        self.stats.get(key)
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

fn get_str(map: &Map<String, Value>, key: &str) -> String {
    map.get(key).map(str_value).unwrap_or_default()
}

/// `str(value or "")`.
fn or_empty(value: Option<&Value>) -> String {
    if truthy(value) { str_value(value.unwrap()) } else { String::new() }
}

fn price_label(record: &ListRecord, preferred: &str) -> String {
    if !preferred.is_empty() {
        return preferred.to_string();
    }
    if let Some(pct) = record.discount_pct {
        return format!("{} {}%引", crate::list_parser::fields::discount_prefix(&record.raw_text), format_g(pct));
    }
    if !record.multi_prices.is_empty() {
        return record
            .multi_prices
            .iter()
            .enumerate()
            .map(|(i, (q, ex, inc))| {
                format!("{} {ex}円 (税込：{inc}円)", crate::reconcile::multi_tier_label(*q, record.multi_price_units.get(i).map(String::as_str).unwrap_or("個")))
            })
            .collect::<Vec<_>>()
            .join(" / ");
    }
    if let Some(expected) = crate::reconcile::flyer_group_price(record, "") {
        return expected.label;
    }
    let mut standard = match (record.price_ex, record.price_in) {
        (Some(ex), Some(inc)) => format!("{ex}円 (税込：{inc}円)"),
        _ => "___円 (税込：___円)".into(),
    };
    if let Some(Value::Object(group)) = &record.group_price {
        if !group.is_empty() {
            let get = |key: &str, default: &str| group.get(key).map(str_value).unwrap_or_else(|| default.to_string());
            standard += &format!(" / {}店のみ {}円 (税込：{}円)", get("group", ""), get("ex", "___"), get("in", "___"));
        }
    }
    standard
}

/// Giá List tờ rơi phải có để AI được chuyển ⑤ (`verified_match`), cùng thứ tự ưu tiên như `price_label`.
/// None khi chưa soát được: List chưa đủ giá, hoặc giá nhóm `①店のみ` không ký hiệu chữ (tuỳ cửa hàng).
fn price_requirement(record: &ListRecord) -> Option<PriceRequirement> {
    if let Some(pct) = record.discount_pct {
        return Some(PriceRequirement { numbers: Vec::new(), percent: Some(pct) });
    }
    if !record.multi_prices.is_empty() {
        let numbers = record.multi_prices.iter().flat_map(|(_, ex, inc)| [*ex, *inc]).collect();
        return Some(PriceRequirement { numbers, percent: None });
    }
    if let Some(expected) = crate::reconcile::flyer_group_price(record, "") {
        return Some(PriceRequirement { numbers: expected.numbers, percent: None });
    }
    // Cửa hàng tờ rơi có nhóm ①Ａ/②Ａ mà nhóm được chọn chưa có giá 円 đọc được → chưa soát được, không lùi về giá thường.
    if !record.flyer_groups.is_empty() {
        return None;
    }
    if matches!(&record.group_price, Some(Value::Object(group)) if !group.is_empty()) {
        return None;
    }
    match (record.price_ex, record.price_in) {
        (Some(ex), Some(inc)) => Some(PriceRequirement { numbers: vec![ex, inc], percent: None }),
        _ => None,
    }
}

fn opt_int(value: Option<i64>) -> Value {
    value.map(Value::from).unwrap_or(Value::Null)
}

/// `_record_kwargs`: gắn thông tin mã List vào một finding.
fn apply_record(finding: &mut Finding, record: &ListRecord, edition: &Edition, preferred_price: &str, effective_days: &BTreeSet<i64>) {
    finding.list_key = Some(record.key());
    finding.list_uid = Some(record.uid());
    finding.store_pattern_no = record.store_pattern_no.clone();
    finding.list_source_file = record.source_file.clone();
    finding.list_source_page = (record.page_no != 0).then_some(record.page_no);
    finding.product_name = Some(record.name.clone());
    finding.price_ex = record.price_ex;
    finding.price_in = record.price_in;
    finding.price_label = price_label(record, preferred_price);
    finding.price_required = price_requirement(record);
    finding.dept_code = record.dept_code.clone();
    finding.dept_name = record.dept_name.clone();
    finding.dept_sub = record.dept_sub.clone();
    finding.day_spec = day_label(effective_days, "vi", &record.period);
    finding.face = edition.face.clone();
    finding.image_ids = record.image_ids.clone();
    finding.issue = if record.issue.is_empty() { edition.issue.clone() } else { record.issue.clone() };
    finding.snapshot_id = record.snapshot_id.clone();
    let Value::Object(mut expected) = object([
        ("list_key", Value::from(record.key())),
        ("name", Value::from(record.name.clone())),
        ("price_ex", opt_int(record.price_ex)),
        ("price_in", opt_int(record.price_in)),
        ("unit", Value::from(record.unit.clone())),
        ("brand", Value::from(record.brand.clone())),
        ("product_type", Value::from(record.product_type.clone())),
        ("variant", Value::from(record.variant.clone())),
    ]) else {
        unreachable!()
    };
    insert_normalized_name(&mut expected, &record.name);
    finding.expected = expected;
}

/// Tên gốc có nhãn bỏ qua khi so tên (7PF): thêm `normalized_name` — khóa so tên — ngay sau `name`.
/// Tên gốc giữ nguyên để hiển thị và truy vết.
fn insert_normalized_name(data: &mut Map<String, Value>, name: &str) {
    let normalized = match_name(name);
    if normalized == name {
        return;
    }
    let entries: Vec<(String, Value)> = std::mem::take(data).into_iter().collect();
    for (key, value) in entries {
        let after_name = key == "name";
        data.insert(key, value);
        if after_name {
            data.insert("normalized_name".into(), Value::from(normalized.clone()));
        }
    }
}

fn proof_evidence(evidence: &EvidenceRef, doc: &ProofDocument) -> EvidenceRef {
    let mut out = evidence.clone();
    if out.source_file.is_empty() {
        out.source_file = doc.name();
    }
    out.source_kind = "proof".into();
    if out.document_sha256.is_empty() {
        out.document_sha256 = doc.sha256().to_string();
    }
    out
}

fn product_actual(product: &crate::models::FlyerProduct) -> Map<String, Value> {
    let Value::Object(map) = object([
        ("flyer_product_id", Value::from(product.flyer_product_id.clone())),
        ("product_id", Value::from(product.product_id.clone())),
        ("barcode", Value::from(product.barcode.clone())),
        ("name", Value::from(product.name.clone())),
        ("price_ex", opt_int(product.price_ex)),
        ("price_in", opt_int(product.price_in)),
        ("brand", Value::from(product.brand.clone())),
        ("product_type", Value::from(product.product_type.clone())),
        ("variant", Value::from(product.variant.clone())),
        ("attributes", Value::Object(product.attributes.clone())),
        ("slot_id", Value::from(product.slot_id.clone())),
    ]) else {
        unreachable!()
    };
    let mut map = map;
    insert_normalized_name(&mut map, &product.name);
    map
}

fn list_evidence(record: &ListRecord, document_sha256: &str) -> EvidenceRef {
    EvidenceRef {
        extracted_value: format!("{} | {}", record.key(), record.name),
        extractor: "list-parser".into(),
        source_kind: "list".into(),
        document_sha256: document_sha256.to_string(),
        ..EvidenceRef::new(record.source_file.clone(), record.page_index)
    }
}

fn section_prefix(section: &str) -> &'static str {
    match section {
        "listing_omission" => "O",
        "erroneous_listing" => "E",
        "outside_flyer_stores" => "S",
        "incomplete_cell" => "I",
        "missing_image" => "M",
        "clean" => "C",
        _ => "R",
    }
}

fn opt_str(value: &Option<String>) -> Value {
    value.clone().map(Value::from).unwrap_or(Value::Null)
}

fn assign_finding_ids(findings: &mut [Finding], doc: &ProofDocument) {
    let mut used: HashSet<String> = HashSet::new();
    let proof = if doc.sha256().is_empty() { doc.name() } else { doc.sha256().to_string() };
    for finding in findings.iter_mut() {
        let first = finding.evidence.first();
        let payload = object([
            ("issue", Value::from(if finding.issue.is_empty() { doc.edition.as_ref().map(|e| e.issue.clone()).unwrap_or_default() } else { finding.issue.clone() })),
            ("snapshot_id", Value::from(finding.snapshot_id.clone())),
            ("snapshot_revision", opt_int(finding.snapshot_revision)),
            ("proof", Value::from(proof.clone())),
            ("code", Value::from(finding.code.clone())),
            ("list_key", opt_str(&finding.list_key)),
            ("page", Value::from(first.map(|e| e.page).unwrap_or(0))),
            ("bbox", first.and_then(|e| e.bbox).map(|b| Value::from(b.to_vec())).unwrap_or(Value::Null)),
            ("actual_id", finding.actual.get("flyer_product_id").cloned().unwrap_or(Value::Null)),
            ("replacement_pair_id", opt_str(&finding.replacement_pair_id)),
            ("duplicate_group_id", opt_str(&finding.duplicate_group_id)),
        ]);
        let digest = sha256_bytes(dumps_sorted(&payload).as_bytes())[..10].to_uppercase();
        let prefix = section_prefix(&finding.business_section);
        let mut candidate = format!("{prefix}-{digest}");
        let mut suffix = 1;
        while used.contains(&candidate) {
            suffix += 1;
            candidate = format!("{prefix}-{digest}-{suffix}");
        }
        used.insert(candidate.clone());
        finding.finding_id = candidate;
    }
}

fn section_order(section: &str) -> i32 {
    match section {
        "listing_omission" => 0,
        "missing_image" => 2,
        "erroneous_listing" => 3,
        "outside_flyer_stores" => 3,
        "incomplete_cell" => 4,
        "clean" => 5,
        // ② Cần xác nhận (`review`) đứng ngay sau ① (người dùng chốt 2026-10-06).
        _ => 1,
    }
}

fn crosscheck_text(state: &str, note: &str) -> String {
    if state.is_empty() { String::new() } else { format!("{state}|{note}") }
}

fn confidence(score: f64) -> f64 {
    round_to(score / 100.0, 3)
}

fn recommendation(code: &str) -> &'static str {
    match code {
        "not_on_flyer" => "rec_add_missing",
        "matched_on_flyer" | "matched_on_other_face" => "",
        "not_in_active_list" => "rec_remove_unknown",
        "not_applicable_to_job" => "rec_fix_scope",
        "outside_flyer_stores" => "rec_outside_flyer_stores",
        "product_attribute_mismatch" | "price_mismatch" => "rec_fix_fields",
        "duplicate_on_flyer" => "rec_remove_duplicate",
        "list_duplicate_name" => "rec_list_duplicate_name",
        "price_placeholder" | "empty_cell" => "rec_complete_cell",
        "gray_block" | "missing_image" => "rec_add_image",
        _ => "rec_review",
    }
}

fn chars_prefix(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// Các mã List áp dụng cho tờ rơi (bắt buộc, kể cả mã chỉ còn 1 cửa hàng) có tên giống 100% (so nguyên văn,
/// không chuẩn hóa — người dùng chốt 2026-10-07) mà khác mã. Mỗi nhóm xếp theo mã; nhóm xếp theo mã đầu.
fn duplicate_name_groups(required: &RequiredList) -> Vec<Vec<&ListRecord>> {
    let mut by_name: BTreeMap<&str, Vec<&ListRecord>> = BTreeMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    for record in required.required.iter().chain(required.store_scope_review.iter().map(|o| &o.record)) {
        if record.name.is_empty() || !seen.insert(record.uid()) {
            continue;
        }
        by_name.entry(record.name.as_str()).or_default().push(record);
    }
    let mut groups: Vec<Vec<&ListRecord>> = by_name
        .into_values()
        .filter(|group| group.iter().map(|r| r.key()).collect::<BTreeSet<_>>().len() > 1)
        .map(|mut group| {
            group.sort_by_key(|r| (r.key(), r.uid()));
            group
        })
        .collect();
    groups.sort_by_key(|group| group[0].key());
    groups
}

/// Phạm vi cột 非実施店 khi chỉ hiện cửa hàng trong ô 広告実施店 (bản 最終/印刷用).
pub const FLYER_BOX_SCOPE: &str = "広告実施店";

/// Chuyển hai chiều đối chiếu thành các nhóm nghiệp vụ cho khách hàng.
/// Cột 非実施店 của ① (và cảnh báo còn 1 cửa hàng bán) lấy từ lưới List. Gọi cho dòng ① và cho dòng ② phía List
/// (có thể được AI chuyển sang ①). `flyer_box` = Some(mã trong ô 広告実施店) với bản 最終/印刷用.
fn fill_list_stores(
    f: &mut Finding,
    record: &ListRecord,
    edition: &Edition,
    grid_names: &BTreeMap<String, String>,
    accepted: &BTreeSet<String>,
    flyer_box: Option<&BTreeSet<String>>,
) {
    f.list_active_stores = record.active_grid_stores();
    match flyer_box {
        // Bản 最終/印刷用, mọi loại tờ rơi (người dùng chốt 2026-10-23): chỉ cửa hàng có trong ô 広告実施店 mà bị tô xám
        // (kể cả mã ngoài 201–340 như IY3 505); chưa đọc được ô thì không liệt kê cửa hàng nào.
        Some(codes) => {
            let mut excluded: Vec<String> = record.stores_excluded.iter().filter(|code| codes.contains(*code)).cloned().collect();
            excluded.sort_by_key(|code| (code.parse::<i64>().unwrap_or(i64::MAX), code.clone()));
            f.list_excluded_stores = excluded;
            f.list_excluded_scope = FLYER_BOX_SCOPE.to_string();
        }
        // Người dùng chốt 2026-10-01: chỉ liệt kê cửa hàng thuộc 版 của tờ rơi (theo store-editions.json)
        // mà bị tô xám; bảng không có bản này thì giữ mọi ô xám 201–340.
        None => {
            let excluded = record.excluded_grid_stores();
            match crate::store_editions::table().and_then(|t| t.resolve(&edition.name)) {
                Some((scope_name, scope)) => {
                    f.list_excluded_stores = excluded.into_iter().filter(|code| scope.contains(code)).collect();
                    f.list_excluded_scope = scope_name.to_string();
                }
                None => f.list_excluded_stores = excluded,
            }
        }
    }
    let page_names = record.store_names();
    let name_of = |code: &String| page_names.get(code).or_else(|| grid_names.get(code)).cloned().unwrap_or_else(|| code.clone());
    f.list_excluded_store_names = f.list_excluded_stores.iter().map(name_of).collect();
    // Còn đúng 1 cửa hàng bán thì ghi tên để báo nghi lỗi nhập liệu — trừ mã bản 最終/印刷用 đã chấp nhận
    // theo luật 1 cửa hàng (người dùng chốt 2026-10-19: chấp nhận, không nghi lỗi nhập). Bản 最終/印刷用 không ghi
    // tên cửa hàng ngoài ô 広告実施店 (người dùng chốt 2026-10-23).
    if let ([only], false) = (f.list_active_stores.as_slice(), accepted.contains(&record.uid())) {
        if flyer_box.is_none_or(|codes| codes.contains(only)) {
            f.list_single_active_store = name_of(only);
        }
    }
}

pub fn build_findings(required: &RequiredList, result: &ReconcileResult, doc: &ProofDocument) -> Vec<Finding> {
    let mut findings: Vec<Finding> = Vec::new();
    let coverage = coverage_evidence(doc);
    let snapshot_records: &[ListRecord] =
        if required.all_active_snapshot_records.is_empty() { &required.required } else { &required.all_active_snapshot_records };
    let list_hashes: HashMap<&String, &String> = required.snapshot_source_names.iter().zip(&required.snapshot_object_hashes).collect();
    let issue = if required.issue.is_empty() { required.edition.issue.clone() } else { required.issue.clone() };
    let snapshot_coverage = snapshot_coverage_evidence(snapshot_records, &required.snapshot_id, &issue, &required.snapshot_object_hashes);
    // Mã → tên cửa hàng in trên lưới List (tên nhiều phiếu nhất), dự phòng khi trang của mã thiếu tên.
    let grid_names = crate::flyer::store_box::grid_store_names(snapshot_records);
    // Bản 最終/印刷用: cột 非実施店 chỉ lấy cửa hàng trong ô 広告実施店 (chưa đọc được ô → rỗng).
    let final_box: Option<BTreeSet<String>> = required.final_stage.then(|| required.flyer_stores.as_ref().map(|s| s.codes()).unwrap_or_default());
    let replacement_evidence: HashMap<String, EvidenceRef> = result
        .not_in_active_list
        .iter()
        .filter_map(|item| {
            let item = item.borrow();
            item.replacement_pair_id.clone().map(|id| (id, proof_evidence(&item.evidence(), doc)))
        })
        .collect();
    let edition = &required.edition;
    let companion_face = &result.companion_face;
    let base = |level: &str, code: &str, message: &str, section: &str| {
        let mut f = Finding::new(level, code, message);
        f.snapshot_revision = required.snapshot_revision;
        f.business_section = section.into();
        f
    };

    for m in &result.matches {
        let m = m.borrow();
        let record = &m.record;
        let mut f = base("GREEN", "matched_on_flyer", "matched_on_flyer", "clean");
        apply_record(&mut f, record, edition, &m.expected_price_label, &required.days_for(record));
        // Dòng ⑤ có thể được AI chuyển sang ① nên cần sẵn cột 非実施店.
        fill_list_stores(&mut f, record, edition, &grid_names, &required.single_store_accepted, final_box.as_ref());
        if result.also_on_companion.contains(&record.uid()) {
            f.face = format!("{}, {companion_face}", edition.face);
        }
        f.price_crosscheck = crosscheck_text(&m.price_crosscheck, &m.price_crosscheck_note);
        let evidence = EvidenceRef {
            bbox: m.bbox,
            extracted_value: if m.matched_text.is_empty() { record.name.clone() } else { m.matched_text.clone() },
            extractor: "name-axis-match".into(),
            confidence: confidence(m.score),
            source_kind: "proof".into(),
            ..EvidenceRef::new(doc.name(), m.page.filter(|p| *p != 0).unwrap_or(1))
        };
        f.evidence = vec![proof_evidence(&evidence, doc)];
        findings.push(f);
    }

    for found in &result.found_on_companion {
        let found = found.borrow();
        let record = &found.record;
        let mut f = base("GREEN", "matched_on_other_face", "matched_on_other_face", "clean");
        apply_record(&mut f, record, edition, &found.expected_price_label, &required.days_for(record));
        fill_list_stores(&mut f, record, edition, &grid_names, &required.single_store_accepted, final_box.as_ref());
        f.face = found.face.clone();
        f.price_crosscheck = crosscheck_text(&found.price_crosscheck, &found.price_crosscheck_note);
        f.evidence = vec![EvidenceRef {
            bbox: found.bbox,
            extracted_value: if found.matched_text.is_empty() { record.name.clone() } else { found.matched_text.clone() },
            extractor: "name-axis-match-other-face".into(),
            confidence: confidence(found.score),
            source_kind: "proof".into(),
            document_sha256: found.source_sha256.clone(),
            ..EvidenceRef::new(found.source_name.clone(), found.page.filter(|p| *p != 0).unwrap_or(1))
        }];
        findings.push(f);
    }

    for miss in &result.missing {
        let miss = miss.borrow();
        let record = &miss.record;
        let mut evidence = vec![coverage.clone()];
        if let Some(c) = &result.companion_coverage {
            evidence.push(c.clone());
        }
        if let Some(e) = miss.replacement_pair_id.as_ref().and_then(|id| replacement_evidence.get(id)) {
            evidence.push(e.clone());
        }
        let message = if result.companion_proof.is_empty() { "missing" } else { "missing_both_faces" };
        let mut f = base("ORANGE", "not_on_flyer", message, "listing_omission");
        apply_record(&mut f, record, edition, &miss.expected_price_label, &required.days_for(record));
        if !result.companion_proof.is_empty() {
            f.face = format!("{}, {companion_face}", edition.face);
        }
        f.replacement_pair_id = miss.replacement_pair_id.clone();
        fill_list_stores(&mut f, record, edition, &grid_names, &required.single_store_accepted, final_box.as_ref());
        f.needs_human = true;
        if !miss.name_decision.is_empty() {
            let Value::Object(actual) = object([
                ("rejected_candidate", Value::from(miss.rejected_candidate.clone())),
                ("decision", Value::from(miss.name_decision.clone())),
                ("required_name_anchor", Value::from(miss.required_name_anchor.clone())),
                ("matched_variant_only", Value::from(miss.rejected_variant.clone())),
            ]) else {
                unreachable!()
            };
            f.actual = actual;
        }
        f.evidence = evidence;
        findings.push(f);
    }

    for item in &result.price_mismatches {
        let item = item.borrow();
        let record = &item.record;
        let mut f = base("RED", "price_mismatch", "price_mismatch", "erroneous_listing");
        apply_record(&mut f, record, edition, &item.expected_price_label, &required.days_for(record));
        let text = chars_prefix(&item.context_text, 500);
        f.actual.insert("text".into(), Value::from(text.clone()));
        f.needs_human = true;
        f.evidence = vec![EvidenceRef {
            bbox: item.bbox,
            extracted_value: format!("{}; extracted: {text}", item.price_reason),
            extractor: "price-check".into(),
            confidence: confidence(item.score),
            source_kind: "proof".into(),
            document_sha256: doc.sha256().to_string(),
            ..EvidenceRef::new(doc.name(), item.page.unwrap_or(0))
        }];
        findings.push(f);
    }

    let groups = [
        (&result.not_in_active_list, "not_in_active_list"),
        (&result.not_applicable_to_job, "not_applicable_to_job"),
        (&result.attribute_mismatches, "product_attribute_mismatch"),
        (&result.duplicates, "duplicate_on_flyer"),
    ];
    // Mã tờ rơi có đăng nhưng mọi cửa hàng trong ô 広告実施店 đều bị gạch trên lưới List:
    // mục riêng ④c (người dùng chốt 2026-09-24), không trộn với đăng nhầm ở ④. Mã bị gạch hết
    // dải 201–304 là lệnh hủy của List, không phải ④c: giữ ở ④ (người dùng chốt 2026-09-24).
    let outside_flyer_stores = |record: &ListRecord| {
        !record.store_block_cancelled()
            && required.flyer_stores.as_ref().is_some_and(|stores| crate::flyer::store_box::active_flyer_stores(record, stores).is_empty())
    };
    for (group, code) in groups {
        for item in group {
            let item = item.borrow();
            let outside = code == "not_applicable_to_job" && item.record.as_ref().is_some_and(outside_flyer_stores);
            let code = if outside { "outside_flyer_stores" } else { code };
            let mut f = base("RED", code, code, if outside { "outside_flyer_stores" } else { "erroneous_listing" });
            match (&item.record, code) {
                (Some(record), c) if c != "not_in_active_list" => apply_record(&mut f, record, edition, "", &required.days_for(record)),
                _ => {
                    f.product_name = Some(item.product.name.clone());
                    f.issue = issue.clone();
                    f.snapshot_id = required.snapshot_id.clone();
                }
            }
            let mut evidence = vec![proof_evidence(&item.evidence(), doc)];
            if code == "not_in_active_list" {
                evidence.push(snapshot_coverage.clone());
                f.hint = classify_unlisted(&item.product.name, snapshot_records).as_dict();
            } else if let Some(record) = &item.record {
                evidence.push(list_evidence(record, list_hashes.get(&record.source_file).map(|s| s.as_str()).unwrap_or("")));
            }
            f.actual = product_actual(&item.product);
            f.mismatched_fields = item.differences.clone();
            f.replacement_pair_id = item.replacement_pair_id.clone();
            f.duplicate_group_id = item.duplicate_group_id.clone();
            f.evidence = evidence;
            findings.push(f);
        }
    }

    // List có hai dòng trùng tên nhưng khác mã (người dùng chốt 2026-10-07): một dòng cho mỗi nhóm, chỉ xét
    // các mã áp dụng cho tờ rơi đang kiểm; dòng gốc của từng mã giữ nguyên mục. Dòng nhóm nằm ở ② Cần xác nhận
    // (vàng) — người dùng chốt 2026-10-08, trước đó là ④ đỏ.
    for group in duplicate_name_groups(required) {
        let first = group[0];
        let mut f = base("YELLOW", "list_duplicate_name", "list_duplicate_name", "review");
        f.list_key = Some(group.iter().map(|r| r.key()).collect::<Vec<_>>().join(" / "));
        f.list_uid = Some(group.iter().map(|r| r.uid()).collect::<Vec<_>>().join(" / "));
        f.product_name = Some(first.name.clone());
        f.issue = if first.issue.is_empty() { issue.clone() } else { first.issue.clone() };
        f.snapshot_id = first.snapshot_id.clone();
        f.face = NO_FACE.into();
        if group.iter().all(|r| (&r.dept_code, &r.dept_name, &r.dept_sub) == (&first.dept_code, &first.dept_name, &first.dept_sub)) {
            f.dept_code = first.dept_code.clone();
            f.dept_name = first.dept_name.clone();
            f.dept_sub = first.dept_sub.clone();
        }
        f.appendix = group
            .iter()
            .map(|r| {
                object([
                    ("list_key", Value::from(r.key())),
                    ("list_uid", Value::from(r.uid())),
                    ("product_name", Value::from(r.name.clone())),
                    ("price_label", Value::from(price_label(r, ""))),
                    ("day_spec", Value::from(day_label(&required.days_for(r), "vi", &r.period))),
                    ("source_file", Value::from(r.source_file.clone())),
                    ("source_page", Value::from(r.page_no)),
                ])
            })
            .collect();
        f.needs_human = true;
        f.evidence = group.iter().map(|r| list_evidence(r, list_hashes.get(&r.source_file).map(|s| s.as_str()).unwrap_or(""))).collect();
        findings.push(f);
    }

    for item in &result.review {
        let item = item.borrow();
        let record = &item.record;
        let mut f = base("YELLOW", "uncertain_match", "review", "review");
        apply_record(&mut f, record, edition, &item.expected_price_label, &required.days_for(record));
        fill_list_stores(&mut f, record, edition, &grid_names, &required.single_store_accepted, final_box.as_ref());
        if !item.face.is_empty() {
            f.face = item.face.clone();
        }
        f.price_crosscheck = crosscheck_text(&item.price_crosscheck, &item.price_crosscheck_note);
        f.needs_human = true;
        let reason = if item.price_reason.is_empty() { String::new() } else { format!("{}; ", item.price_reason) };
        f.evidence = vec![
            coverage.clone(),
            EvidenceRef {
                bbox: item.bbox,
                extracted_value: format!("{reason}khớp tên: {}; vùng đọc: {}", item.matched_text, chars_prefix(&item.context_text, 500)),
                extractor: if item.bbox.is_some() { "spatial-fuzzy-match" } else { "fuzzy-match" }.into(),
                confidence: confidence(item.score),
                source_kind: "proof".into(),
                document_sha256: if item.source_sha256.is_empty() { doc.sha256().to_string() } else { item.source_sha256.clone() },
                ..EvidenceRef::new(if item.source_name.is_empty() { doc.name() } else { item.source_name.clone() }, item.page.unwrap_or(0))
            },
        ];
        findings.push(f);
    }

    // Mã đã có dòng ② phía List (`result.review`) cũng là đã kết luận: thêm dòng ② phía tờ rơi cho cùng
    // mã thì một mã có hai kết luận và báo cáo hai mặt bị chặn (`combined_list_conclusion_duplicate`,
    // 1024号 0041-01 「ミートパエリア¥599」).
    let concluded: HashSet<String> =
        result.matches.iter().chain(&result.found_on_companion).chain(&result.review).map(|i| i.borrow().record.uid()).collect();
    let store_review = required.store_scope_review_uids();
    for item in &result.reverse_review {
        let item = item.borrow();
        if item.record.as_ref().is_some_and(|r| concluded.contains(&r.uid()) || store_review.contains(&r.uid())) {
            continue;
        }
        let mut f = base("YELLOW", "uncertain_match", "review", "review");
        match &item.record {
            Some(record) => apply_record(&mut f, record, edition, "", &required.days_for(record)),
            None => {
                f.product_name = Some(item.product.name.clone());
                f.issue = issue.clone();
                f.snapshot_id = required.snapshot_id.clone();
            }
        }
        f.actual = product_actual(&item.product);
        f.mismatched_fields = item.differences.clone();
        f.needs_human = true;
        f.evidence = vec![proof_evidence(&item.evidence(), doc)];
        findings.push(f);
    }

    let mut pages: Vec<&(i64, Vec<crate::models::FlyerProduct>)> = result.unclassified_by_page.iter().collect();
    pages.sort_by_key(|(page, _)| *page);
    for (page, products) in pages {
        if products.is_empty() {
            continue;
        }
        let mut f = base("YELLOW", "unclassified_flyer_cells", "unclassified_flyer_cells", "review");
        f.face = edition.face.clone();
        f.issue = issue.clone();
        f.snapshot_id = required.snapshot_id.clone();
        f.count = products.len() as i64;
        f.appendix = products
            .iter()
            .map(|p| {
                object([
                    ("flyer_product_id", Value::from(p.flyer_product_id.clone())),
                    ("name", Value::from(p.name.clone())),
                    ("raw_text", Value::from(p.raw_text.clone())),
                    ("bbox", Value::from(p.bbox.to_vec())),
                    ("crop_path", p.crop_path.clone().map(Value::from).unwrap_or(Value::Null)),
                    ("signals", Value::from(p.product_signals.clone())),
                    ("confidence", Value::from(p.product_confidence)),
                ])
            })
            .collect();
        f.needs_human = true;
        f.evidence = vec![EvidenceRef {
            extracted_value: format!("count={}; grouped page review", products.len()),
            extractor: "unclassified-summary".into(),
            source_kind: "proof".into(),
            document_sha256: doc.sha256().to_string(),
            ..EvidenceRef::new(doc.name(), *page)
        }];
        findings.push(f);
    }

    for (defect, record, level) in &result.defect_links {
        let code = defect.kind.as_str();
        // Ô giá ¥000 / ô trống không còn là nghiệp vụ kiểm (người dùng chốt 2026-10-06, để báo cáo gọn và tiết
        // kiệm dữ liệu): không tạo dòng ④b / ② cho chúng. Việc phát hiện vẫn giữ vì đối chiếu còn dùng (bỏ sản
        // phẩm trong ô trống chắc chắn, luật giá còn chờ ¥000 của dòng khớp tên).
        if code == "price_placeholder" || code == "empty_cell" {
            continue;
        }
        let message = match code {
            "price_placeholder" => "placeholder",
            "empty_cell" => "empty",
            "gray_block" => "gray",
            other => other,
        };
        let section = if code == "gray_block" {
            "missing_image"
        } else if level == "YELLOW" {
            "review"
        } else {
            "incomplete_cell"
        };
        let mut f = base(if code == "gray_block" { "IMAGE" } else { level }, code, message, section);
        match record {
            Some(record) => apply_record(&mut f, record, edition, "", &required.days_for(record)),
            None => {
                f.issue = issue.clone();
                f.snapshot_id = required.snapshot_id.clone();
            }
        }
        f.needs_human = level == "YELLOW" || defect.needs_review || (doc.glyph_suspect() && !defect.has_render_evidence());
        f.evidence = defect.evidence.iter().map(|e| proof_evidence(e, doc)).collect();
        findings.push(f);
    }

    for outcome in &required.needs_confirmation {
        let mut f = base("YELLOW", "filter_needs_confirmation", &outcome.reasons.join("; "), "review");
        apply_record(&mut f, &outcome.record, edition, "", &required.days_for(&outcome.record));
        f.needs_human = true;
        f.evidence = vec![list_evidence(&outcome.record, list_hashes.get(&outcome.record.source_file).map(|s| s.as_str()).unwrap_or(""))];
        findings.push(f);
    }

    // Mã chỉ còn 1 cửa hàng của tờ rơi: một dòng ②, gộp luôn vị trí trên tờ rơi nếu tờ rơi có đăng.
    for outcome in &required.store_scope_review {
        let mut f = base("YELLOW", "store_scope_review", &outcome.reasons.join("; "), "review");
        apply_record(&mut f, &outcome.record, edition, "", &required.days_for(&outcome.record));
        f.needs_human = true;
        f.evidence = vec![list_evidence(&outcome.record, list_hashes.get(&outcome.record.source_file).map(|s| s.as_str()).unwrap_or(""))];
        for item in &result.reverse_review {
            let item = item.borrow();
            if item.record.as_ref().is_some_and(|r| r.uid() == outcome.record.uid()) {
                f.evidence.push(proof_evidence(&item.evidence(), doc));
            }
        }
        // Cột 面 = mặt có ô của mã trên tờ rơi, không phải mặt đang xử lý (0150-00 kỳ 1107 日常型版 bị ghi "A"
        // dù không có trên mặt nào — người dùng báo 2026-10-06). Không có ô nào → "—".
        if !f.evidence.iter().any(|e| e.source_kind == "proof") {
            f.face = NO_FACE.into();
        }
        findings.push(f);
    }
    if required.selection_policy == "provided_required" {
        let problem = match required.flyer_stores.as_ref() {
            None => Some("không đọc được ô 広告実施店 trên tờ rơi — chưa lọc List theo cửa hàng".to_string()),
            Some(s) if !s.unresolved.is_empty() || !s.warnings.is_empty() => {
                let mut parts = Vec::new();
                if !s.unresolved.is_empty() {
                    parts.push(format!("tên cửa hàng trong ô 広告実施店 chưa ghép được mã trên lưới List: {}", s.unresolved.join(", ")));
                }
                parts.extend(s.warnings.iter().cloned());
                Some(parts.join("; "))
            }
            _ => None,
        };
        if let Some(message) = problem {
            let mut f = base("YELLOW", "store_box_unresolved", &message, "review");
            f.face = edition.face.clone();
            f.issue = issue.clone();
            f.snapshot_id = required.snapshot_id.clone();
            f.needs_human = true;
            f.evidence = vec![coverage.clone()];
            findings.push(f);
        }
    }

    for error in &required.configuration_errors {
        let mut f = base("YELLOW", "configuration_error", error, "review");
        f.face = edition.face.clone();
        f.issue = issue.clone();
        f.snapshot_id = required.snapshot_id.clone();
        f.needs_human = true;
        f.evidence = vec![coverage.clone()];
        findings.push(f);
    }

    if required.edition_unverified && required.needs_confirmation.is_empty() {
        let mut f = base("YELLOW", "edition_unverified", "incomplete", "review");
        f.face = edition.face.clone();
        f.issue = issue.clone();
        f.snapshot_id = required.snapshot_id.clone();
        f.needs_human = true;
        f.evidence = vec![coverage.clone()];
        findings.push(f);
    }

    for f in &mut findings {
        f.recommendation = recommendation(&f.code).to_string();
        let hint_code = or_empty(f.hint.get("code"));
        if !hint_code.is_empty() {
            f.recommendation = format!("rec_hint_{hint_code}");
        }
    }
    findings.sort_by(|a, b| {
        section_order(&a.business_section)
            .cmp(&section_order(&b.business_section))
            .then(level_order(&a.level).cmp(&level_order(&b.level)))
            .then(a.list_key.as_deref().unwrap_or("").cmp(b.list_key.as_deref().unwrap_or("")))
            .then(a.code.cmp(&b.code))
    });
    assign_finding_ids(&mut findings, doc);
    findings
}

/// Chặn mọi dòng không có nguồn — PLAN 4.3 và PHẦN 6.
pub fn validate(findings: &[Finding], registry: &HashMap<(String, String, i64), (f64, f64)>) -> Vec<String> {
    let mut errors = Vec::new();
    for finding in findings {
        let id = if finding.finding_id.is_empty() { "?" } else { &finding.finding_id };
        let tag = crate::pystr::strip(&format!("{id} {} {} {}", finding.level, finding.code, finding.list_key.as_deref().unwrap_or(""))).to_string();
        if finding.evidence.is_empty() {
            errors.push(format!("{tag}: thiếu evidence"));
            continue;
        }
        for ev in &finding.evidence {
            if ev.source_file.is_empty() {
                errors.push(format!("{tag}: evidence thiếu source_file"));
            }
            let geometry = registry.get(&(ev.source_file.clone(), ev.document_sha256.clone(), ev.page));
            if let (Some(b), Some((width, height))) = (ev.bbox, geometry) {
                if b[0] < -1.0 || b[1] < -1.0 || b[2] > width + 1.0 || b[3] > height + 1.0 {
                    errors.push(format!("{tag}: bbox {} nằm ngoài trang {}", float_tuple(&b), ev.page));
                }
            }
        }
        if finding.code == "not_on_flyer" && !finding.evidence.iter().any(|e| e.extractor == "coverage") {
            errors.push(format!("{tag}: kết luận 🟠 thiếu bằng chứng coverage toàn trang"));
        }
        if finding.code == "not_in_active_list" {
            let proof: Vec<&EvidenceRef> = finding.evidence.iter().filter(|e| e.source_kind == "proof").collect();
            if !proof.iter().any(|e| e.bbox.is_some() || e.crop_path.as_deref().is_some_and(|p| !p.is_empty())) {
                errors.push(format!("{tag}: kết luận RED thiếu bbox/crop sản phẩm trên proof"));
            }
            if !finding.evidence.iter().any(|e| e.source_kind == "snapshot_coverage" && e.extractor == "snapshot-coverage") {
                errors.push(format!("{tag}: kết luận RED thiếu coverage snapshot List"));
            }
        }
    }
    errors
}

fn doc_registry(doc: &ProofDocument) -> HashMap<(String, String, i64), (f64, f64)> {
    doc.pages.iter().map(|p| ((doc.name(), doc.sha256().to_string(), p.page_no), (p.width, p.height))).collect()
}

fn report_inventory(result: &ReconcileResult) -> Option<ReportInventory> {
    let inventory = result.inventory.as_ref()?;
    let rows = |spans: Vec<&crate::flyer::inventory::ExcludedSpan>| {
        spans.into_iter().map(|s| SpanRow { page: s.page.to_string(), rule: s.rule.clone(), text: s.text.clone() }).collect()
    };
    Some(ReportInventory {
        boilerplate_spans: rows(inventory.boilerplate_spans()),
        fragment_spans: rows(inventory.fragment_spans()),
        rules_version: inventory.rules_version.clone(),
    })
}

pub fn build_report(required: &RequiredList, result: &ReconcileResult, doc: &ProofDocument, language: &str) -> Report {
    let mut findings = build_findings(required, result, doc);
    let edition = doc.edition.clone().unwrap_or_else(|| required.edition.clone());
    let completion = crate::completion::audit_completion(required, result, doc);
    let complete = completion.get("complete").and_then(Value::as_bool).unwrap_or(false);
    let run_status = if complete { "COMPLETE" } else { "PARTIAL" };
    let source_records: Vec<&ListRecord> = if required.all_active_snapshot_records.is_empty() {
        required.excluded.iter().map(|o| &o.record).collect()
    } else {
        required.all_active_snapshot_records.iter().collect()
    };
    let mut cancelled_records: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for record in source_records {
        if !record.cancelled_any() || !seen.insert(record.uid()) {
            continue;
        }
        let reason = record.cancel_reason();
        cancelled_records.push(object([
            ("business_code", Value::from(if reason.is_empty() { "cancelled_by_x" } else { reason })),
            ("list_key", Value::from(record.key())),
            ("list_uid", Value::from(record.uid())),
            ("product_name", Value::from(record.name.clone())),
            ("source_file", Value::from(record.source_file.clone())),
            ("source_page", Value::from(record.page_no)),
            ("printed_at", Value::from(record.printed_at.map(|p| p.isoformat()).unwrap_or_default())),
            ("superseded_records", Value::Array(Vec::new())),
        ]));
    }
    let cancelled_count = cancelled_records.len();
    for outcome in &required.not_for_flyer_stores {
        let record = &outcome.record;
        if !seen.insert(record.uid()) {
            continue;
        }
        cancelled_records.push(object([
            ("business_code", Value::from("not_for_flyer_stores")),
            ("list_key", Value::from(record.key())),
            ("list_uid", Value::from(record.uid())),
            ("product_name", Value::from(record.name.clone())),
            ("source_file", Value::from(record.source_file.clone())),
            ("source_page", Value::from(record.page_no)),
            ("printed_at", Value::from(record.printed_at.map(|p| p.isoformat()).unwrap_or_default())),
            ("reason", Value::from(outcome.reasons.join("; "))),
            ("superseded_records", Value::Array(Vec::new())),
        ]));
    }
    let price_notes: Vec<PriceNote> = result
        .matches
        .iter()
        .map(|m| m.borrow())
        .filter(|m| !m.expected_price_label.is_empty() || !m.price_reason.is_empty())
        .map(|m| PriceNote { name: m.record.name.clone(), expected: m.expected_price_label.clone(), complete: m.price_complete, reason: m.price_reason.clone() })
        .collect();
    let green: Vec<_> = result.matches.iter().chain(&result.found_on_companion).map(|m| m.borrow().price_crosscheck.clone()).collect();
    let held = result
        .review
        .iter()
        .map(|m| m.borrow())
        .filter(|m| m.price_crosscheck == "fail" && !(m.price_checkable && !m.price_complete && !m.price_nearby))
        .count();
    let mut stats: Vec<(String, Value)> = required.stats();
    for (k, v) in result.stats() {
        upsert(&mut stats, k, v);
    }
    // ④c tách khỏi ④: trừ khỏi số đăng sai và số `not_applicable_to_job`.
    let outside = findings.iter().filter(|f| f.code == "outside_flyer_stores").count() as i64;
    for key in ["erroneous_listings", "not_applicable_to_job"] {
        if let Some(value) = stats.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_i64()) {
            upsert(&mut stats, key.to_string(), Value::from((value - outside).max(0)));
        }
    }
    upsert(&mut stats, "outside_flyer_stores".to_string(), Value::from(outside));
    let all_records: &[ListRecord] = if required.all_active_snapshot_records.is_empty() { &required.required } else { &required.all_active_snapshot_records };
    let list_names: BTreeSet<&str> = all_records.iter().map(|r| r.source_file.as_str()).filter(|s| !s.is_empty()).collect();
    let page_sources: Map<String, Value> = doc.pages.iter().map(|p| (p.page_no.to_string(), Value::from(p.text_source.clone()))).collect();
    let review_findings = findings.iter().filter(|f| f.business_section == "review").count();
    let extra: Vec<(&str, Value)> = vec![
        (
            "price_crosscheck",
            object([
                ("pass", Value::from(green.iter().filter(|s| *s == "pass").count())),
                ("unchecked", Value::from(green.iter().filter(|s| *s != "pass").count())),
                ("held", Value::from(held)),
            ]),
        ),
        ("glyph_suspect", Value::from(doc.glyph_suspect())),
        ("page_text_sources", Value::Object(page_sources)),
        ("glyph_remap", doc.glyph_remap.clone()),
        ("backend", Value::from(doc.backend.clone())),
        ("proof_file", Value::from(doc.name())),
        ("proof_sha256", Value::from(doc.sha256())),
        ("pages_checked", Value::from(doc.pages.iter().map(|p| p.page_no).collect::<Vec<_>>())),
        (
            "directions_checked",
            Value::from(if result.inventory.as_ref().is_some_and(|i| i.mode == "full") { vec!["list_to_flyer", "flyer_to_list"] } else { vec!["list_to_flyer"] }),
        ),
        ("list_source_names", Value::from(list_names.into_iter().collect::<Vec<_>>())),
        ("review_findings", Value::from(review_findings)),
        ("cancelled_by_x", Value::from(cancelled_count)),
        ("cancelled_records", Value::Array(cancelled_records)),
        ("run_status", Value::from(run_status)),
        ("completion_audit", completion),
    ];
    for (k, v) in extra {
        upsert(&mut stats, k.to_string(), v);
    }
    let problems = findings.iter().any(|f| f.level != "GREEN");
    if !problems && required.ready_for_reconcile() && result.matches.len() == required.required.len() && (result.inventory.is_none() || complete) {
        let mut evidence = vec![coverage_evidence(doc)];
        if result.inventory.is_some() {
            let issue = if required.issue.is_empty() { required.edition.issue.clone() } else { required.issue.clone() };
            evidence.push(snapshot_coverage_evidence(all_records, &required.snapshot_id, &issue, &required.snapshot_object_hashes));
        }
        let mut f = Finding::new("GREEN", "clean", "clean");
        f.face = required.edition.face.clone();
        f.issue = if required.issue.is_empty() { required.edition.issue.clone() } else { required.issue.clone() };
        f.snapshot_id = required.snapshot_id.clone();
        f.snapshot_revision = required.snapshot_revision;
        f.business_section = "clean".into();
        f.evidence = evidence;
        findings.push(f);
        assign_finding_ids(&mut findings, doc);
    }
    let validation_errors = validate(&findings, &doc_registry(doc));
    Report {
        edition,
        language: language.to_string(),
        findings,
        stats: stats.into_iter().collect(),
        validation_errors,
        run_status: run_status.into(),
        inventory: report_inventory(result),
        price_notes,
    }
}

// --- hiển thị ------------------------------------------------------------------------

const FACT_LIMIT: usize = 90;

/// Text nguồn dài chỉ hiển thị phần đầu.
pub fn shorten(value: &str, limit: usize) -> String {
    let text = crate::pystr::split_whitespace(value).join(" ");
    if text.chars().count() <= limit { text } else { text.chars().take(limit - 1).collect::<String>() + "…" }
}

const SUMMARY_ROWS: [(&str, &str); 14] = [
    ("required", "cnt_required"),
    ("cancelled_by_x", "cnt_cancelled"),
    ("not_for_flyer_stores", "cnt_not_for_flyer_stores"),
    ("store_scope_review", "cnt_store_scope_review"),
    ("found", "cnt_found"),
    ("found_on_other_face", "cnt_found_other_face"),
    // Theo thứ tự mục (người dùng chốt 2026-10-06): ① → ② Cần xác nhận → ③ → ④ / ④b / ④c.
    ("missing", "cnt_missing"),
    ("review_findings", "cnt_need_confirm"),
    ("missing_images", "cnt_missing_image"),
    ("not_in_active_list", "cnt_not_in_list"),
    ("erroneous_listings", "cnt_erroneous"),
    ("outside_flyer_stores", "cnt_outside_flyer_stores"),
    ("flyer_products", "cnt_flyer_products"),
    ("unclassified_flyer_cells", "cnt_unclassified"),
];

fn cancelled_block(report: &Report, lang: Lang) -> Vec<String> {
    let records = match report.stat("cancelled_records") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => return Vec::new(),
    };
    let mut lines = vec![format!("## {} ({})", lang.l("section_cancelled"), records.len()), String::new()];
    for record in records {
        let Value::Object(record) = record else { continue };
        let code = or_empty(record.get("business_code"));
        let code = if code.is_empty() { "cancelled_by_x".to_string() } else { code };
        let key = or_empty(record.get("list_key"));
        let name = shorten(&or_empty(record.get("product_name")), FACT_LIMIT);
        lines.push(format!("[INFO] {code} | {} | {name}", if key.is_empty() { "—" } else { &key }).trim_end().to_string());
        let source = or_empty(record.get("source_file"));
        let mut source_line = format!("     {}: {}", lang.l("list_source"), if source.is_empty() { "—" } else { &source });
        if truthy(record.get("source_page")) {
            source_line += &format!(" ({} {})", lang.l("list_source_page"), str_value(&record["source_page"]));
        }
        lines.push(source_line);
        if let Some(Value::Array(superseded)) = record.get("superseded_records") {
            if !superseded.is_empty() {
                let previous: Vec<String> = superseded
                    .iter()
                    .filter_map(Value::as_object)
                    .map(|old| {
                        let key = or_empty(old.get("key"));
                        let file = or_empty(old.get("source_file"));
                        let mut label = format!("{}@{}", if key.is_empty() { "—" } else { &key }, if file.is_empty() { "—" } else { &file });
                        if truthy(old.get("source_page")) {
                            label += &format!(" p.{}", str_value(&old["source_page"]));
                        }
                        label
                    })
                    .collect();
                lines.push(format!("     {}: {}", lang.l("cancelled_previous"), previous.join(", ")));
            }
        }
        let state = match code.as_str() {
            "cancelled_by_store_grid" => "cancelled_state_grid",
            "not_for_flyer_stores" => "cancelled_state_flyer_stores",
            _ => "cancelled_state",
        };
        lines.push(format!("     {}: {}", lang.l("status"), lang.l(state)));
        lines.push(String::new());
    }
    lines
}

const FACT_FIELDS: [(&str, &str); 6] = [
    ("name", "f_name"),
    ("normalized_name", "f_match_name"),
    ("unit", "f_unit"),
    ("brand", "f_brand"),
    ("product_type", "f_type"),
    ("variant", "f_variant"),
];
const DECISION_FIELDS: [(&str, &str); 3] =
    [("required_name_anchor", "f_anchor"), ("matched_variant_only", "f_variant_only"), ("rejected_candidate", "f_rejected")];

fn price_text(data: &Map<String, Value>) -> String {
    let mut parts = Vec::new();
    if let Some(ex) = data.get("price_ex").and_then(Value::as_i64) {
        parts.push(format!("{}円", thousands(ex)));
    }
    if let Some(inc) = data.get("price_in").and_then(Value::as_i64) {
        parts.push(format!("税込 {}円", thousands(inc)));
    }
    parts.join(" / ")
}

fn product_facts(data: &Map<String, Value>, lang: Lang) -> String {
    let mut parts = Vec::new();
    for (key, label) in FACT_FIELDS {
        let value = or_empty(data.get(key));
        let value = crate::pystr::strip(&value);
        if !value.is_empty() {
            parts.push(format!("{} {}", lang.l(label), shorten(value, FACT_LIMIT)));
        }
        if key == "normalized_name" {
            let price = price_text(data);
            if !price.is_empty() {
                parts.push(format!("{} {price}", lang.l("f_price")));
            }
        }
    }
    parts.join(" · ")
}

fn decision_lines(data: &Map<String, Value>, lang: Lang) -> Vec<String> {
    let decision = or_empty(data.get("decision"));
    let decision = crate::pystr::strip(&decision);
    let mut head = format!("     {}", lang.l("why_rejected"));
    if !decision.is_empty() {
        head += &format!(" ({}={decision})", lang.l("f_decision"));
    }
    let mut lines = vec![head + ":"];
    for (key, label) in DECISION_FIELDS {
        let value = or_empty(data.get(key));
        let value = crate::pystr::strip(&value);
        if !value.is_empty() {
            lines.push(format!("       - {}: {}", lang.l(label), shorten(value, FACT_LIMIT)));
        }
    }
    lines
}

fn join_values(value: Option<&Value>) -> String {
    match value {
        Some(Value::Array(items)) => items.iter().map(str_value).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

fn stat_or_dash(stats: &Stats, key: &str) -> String {
    stats.get(key).map(str_value).unwrap_or_else(|| "—".into())
}

fn overview_block(report: &Report, lang: Lang) -> Vec<String> {
    let stats = &report.stats;
    let pages = join_values(stats.get("pages_checked"));
    let pages = if pages.is_empty() { "—".to_string() } else { pages };
    let mut lines = vec![format!("## {}", lang.l("overview")), String::new()];
    lines.push(format!("- {}: {} ({} {pages})", lang.l("ov_proof"), stat_or_dash(stats, "proof_file"), lang.l("ov_page")));
    if let Some(Value::Array(faces)) = stats.get("combined_faces").filter(|v| truthy(Some(v))) {
        let parts: Vec<String> = faces
            .iter()
            .filter_map(Value::as_object)
            .map(|item| format!("{} {} ({})", lang.l("ov_face"), get_str(item, "face"), get_str(item, "proof_file")))
            .collect();
        lines.push(format!("- {}: {}", lang.l("ov_combined"), parts.join(" + ")));
    } else if truthy(stats.get("companion_proof")) {
        lines.push(format!(
            "- {}: {} {} ({}) + {} {} ({})",
            lang.l("ov_companion"),
            lang.l("ov_face"),
            report.edition.face,
            stat_or_dash(stats, "proof_file"),
            lang.l("ov_face"),
            stat_or_dash(stats, "companion_face"),
            get_str(stats, "companion_proof")
        ));
    }
    let list_names: Vec<String> = [stats.get("snapshot_source_names"), stats.get("list_source_names")]
        .into_iter()
        .find(|v| truthy(*v))
        .flatten()
        .and_then(Value::as_array)
        .map(|a| a.iter().map(str_value).collect())
        .unwrap_or_default();
    let effective: String = or_empty(stats.get("snapshot_effective_at")).chars().take(10).collect();
    let effective = if effective.is_empty() { "—".to_string() } else { effective };
    let detail = format!(
        "{} {} · {} {} · {} {effective}",
        lang.l("ov_issue"),
        stat_or_dash(stats, "issue"),
        lang.l("ov_revision"),
        stat_or_dash(stats, "snapshot_revision"),
        lang.l("ov_effective")
    );
    let names = list_names.join(", ");
    lines.push(format!("- {}: {} ({detail})", lang.l("ov_list"), if names.is_empty() { "—" } else { &names }));
    lines.push(format!(
        "- {}: {} {} · {} {} · {} {}",
        lang.l("ov_list_scope"),
        list_names.len(),
        lang.l("ov_list_files"),
        stat_or_dash(stats, "all_active_snapshot_records"),
        lang.l("ov_list_merged"),
        stat_or_dash(stats, "required"),
        lang.l("ov_list_required")
    ));
    if let Some(line) = list_db_line(stats, lang) {
        lines.push(line);
    }
    if let Some(Value::Array(accepted)) = stats.get("accepted_partial_lists") {
        let items: Vec<String> = accepted.iter().map(|v| localize_text(&compact_page_lists(&str_value(v)), &report.language)).collect();
        lines.push(format!("- ⚠ {}: {}", lang.l("ov_partial_list_accepted"), items.join("; ")));
    }
    let scope = if stats.get("selection_policy").and_then(Value::as_str) == Some("provided_required") { "scope_provided" } else { "scope_filtered" };
    lines.push(format!("- {}: {}", lang.l("ov_scope"), lang.l(scope)));
    if let Some(Value::Object(stores)) = stats.get("flyer_stores") {
        let count = |k: &str| match stores.get(k) {
            Some(Value::Object(m)) => m.len(),
            Some(Value::Array(a)) => a.len(),
            _ => 0,
        };
        let sources: Vec<String> = match stores.get("sources") {
            Some(Value::Array(a)) => a.iter().map(str_value).collect(),
            _ => Vec::new(),
        };
        let mut line = format!(
            "- {}: {} {} · {} {} ({})",
            lang.l("ov_flyer_stores"),
            count("resolved") + count("unresolved"),
            lang.l("ov_flyer_stores_total"),
            count("resolved"),
            lang.l("ov_flyer_stores_resolved"),
            sources.join(", ")
        );
        if count("unresolved") > 0 {
            line += &format!(" · {} {}", count("unresolved"), lang.l("ov_flyer_stores_unresolved"));
        }
        lines.push(line);
        if let Some(Value::Array(ambiguous)) = stores.get("ambiguous").filter(|v| truthy(Some(v))) {
            lines.push(format!("- {}: {}", lang.l("ov_flyer_stores_ambiguous"), ambiguous.iter().map(str_value).collect::<Vec<_>>().join("; ")));
        }
    }
    lines.push(String::new());
    lines.push(format!("| {} | {} |", lang.l("col_item"), lang.l("col_count")));
    lines.push("|---|---:|".into());
    for (key, label) in SUMMARY_ROWS {
        match stats.get(key) {
            None | Some(Value::Null) => continue,
            Some(value) => lines.push(format!("| {} | {} |", lang.l(label), str_value(value))),
        }
    }
    if let Some(Value::Object(cross)) = stats.get("price_crosscheck").filter(|v| truthy(Some(v))) {
        let n = |k: &str| cross.get(k).map(str_value).unwrap_or_else(|| "0".into());
        lines.push(format!(
            "| {} | {} {} · {} {} · {} → ② |",
            lang.l("crosscheck_summary"),
            n("pass"),
            lang.l("crosscheck_pass"),
            n("unchecked"),
            lang.l("crosscheck_unchecked"),
            n("held")
        ));
    }
    lines.push(String::new());
    lines.extend(legend_block(lang));
    lines
}

fn legend_block(lang: Lang) -> Vec<String> {
    let rows = [
        ("legend_orange_color", "legend_orange"),
        ("legend_red_color", "legend_red"),
        ("legend_image_color", "legend_image"),
        ("legend_yellow_color", "legend_yellow"),
        ("legend_green_color", "legend_green"),
    ];
    let mut lines = vec![
        format!("### {}", lang.l("legend")),
        String::new(),
        format!("| {} | {} |", lang.l("legend_color"), lang.l("legend_meaning")),
        "|---|---|".into(),
    ];
    lines.extend(rows.iter().map(|(c, d)| format!("| {} | {} |", lang.l(c), lang.l(d))));
    lines.push(String::new());
    lines
}

fn ambiguous_list_keys(findings: &[Finding]) -> HashSet<String> {
    let mut uids: HashMap<&str, HashSet<&str>> = HashMap::new();
    for f in findings {
        if let Some(key) = f.list_key.as_deref().filter(|k| !k.is_empty()) {
            uids.entry(key).or_default().insert(f.list_uid.as_deref().filter(|u| !u.is_empty()).unwrap_or(key));
        }
    }
    uids.into_iter().filter(|(_, v)| v.len() > 1).map(|(k, _)| k.to_string()).collect()
}

fn display_list_key(finding: &Finding, ambiguous: &HashSet<String>) -> String {
    let key = finding.list_key.clone().unwrap_or_default();
    if ambiguous.contains(&key) && !finding.store_pattern_no.is_empty() {
        return format!("{key} (パターン{})", finding.store_pattern_no);
    }
    key
}

fn verdict_label(status: &str) -> &'static str {
    match status {
        "FAIL" => "verdict_fail",
        "OK" => "verdict_ok",
        "INVALID" => "verdict_invalid",
        _ => "verdict_review",
    }
}

fn run_label(status: &str) -> &'static str {
    match status {
        "COMPLETE" => "run_complete",
        "INVALID_INPUT" => "run_invalid",
        _ => "run_partial",
    }
}

/// Báo cáo người đọc. Dữ liệu nguồn (tên, giá, 版) luôn giữ nguyên chữ gốc.
pub fn render_text(report: &Report) -> String {
    let lang = Lang::of(&report.language);
    let language = report.language.as_str();
    let ambiguous = ambiguous_list_keys(&report.findings);
    let list_files: HashSet<String> = ["snapshot_source_names", "list_source_names"]
        .iter()
        .filter_map(|key| report.stat(key).and_then(Value::as_array))
        .flatten()
        .map(str_value)
        .chain(report.findings.iter().map(|f| f.list_source_file.clone()).filter(|n| !n.is_empty()))
        .collect();
    let mut lines = vec![
        format!("=== {} — {} ===", lang.l("title"), report.edition.key()),
        format!("{}: {}", lang.l("verdict"), lang.l(verdict_label(report.status()))),
        format!("{}: {}", lang.l("coverage"), lang.l(run_label(&report.run_status))),
    ];
    if let Some(checked_at) = report.stat("checked_at") {
        lines.push(format!("{}: {}", lang.l("checked_at"), str_value(checked_at)));
    }
    lines.push(String::new());
    lines.extend(overview_block(report, lang));
    if !report.valid() {
        lines.push(format!("!! {}: {} {}", report.status(), report.validation_errors.len(), lang.l("validator_errors")));
        lines.extend(report.validation_errors.iter().take(20).map(|e| format!("   - {}", localize_text(e, language))));
        lines.push(String::new());
    }
    lines.push("## Manifest".into());
    let proof_pages = join_values(report.stat("pages_checked"));
    match report.stat("combined_faces") {
        Some(Value::Array(faces)) if !faces.is_empty() => {
            for item in faces.iter().filter_map(Value::as_object) {
                let pages = join_values(item.get("pages_checked"));
                lines.push(format!(
                    "- proof ({}): {} | sha256={} | pages={}",
                    get_str(item, "face"),
                    get_str(item, "proof_file"),
                    item.get("proof_sha256").map(str_value).unwrap_or_else(|| "—".into()),
                    if pages.is_empty() { "—" } else { &pages }
                ));
            }
        }
        _ => lines.push(format!(
            "- proof: {} | sha256={} | pages={}",
            stat_or_dash(&report.stats, "proof_file"),
            stat_or_dash(&report.stats, "proof_sha256"),
            if proof_pages.is_empty() { "—" } else { &proof_pages }
        )),
    }
    let names: Vec<String> = report.stat("snapshot_source_names").and_then(Value::as_array).map(|a| a.iter().map(str_value).collect()).unwrap_or_default();
    let hashes: Vec<String> = report.stat("snapshot_object_hashes").and_then(Value::as_array).map(|a| a.iter().map(str_value).collect()).unwrap_or_default();
    if !names.is_empty() {
        for (index, name) in names.iter().enumerate() {
            lines.push(format!("- list: {name} | sha256={}", hashes.get(index).map(String::as_str).unwrap_or("—")));
        }
    } else {
        let list_names: Vec<String> = report.stat("list_source_names").and_then(Value::as_array).map(|a| a.iter().map(str_value).collect()).unwrap_or_default();
        if list_names.is_empty() {
            lines.push("- list snapshot: —".into());
        } else {
            lines.extend(list_names.iter().map(|n| format!("- list: {n}")));
        }
    }
    lines.push(String::new());

    // Thứ tự mục (người dùng chốt 2026-10-06): ① → ② Cần xác nhận → ③ → ④ Đăng sai/nhầm (④c) → ⑤.
    // Mục ④b Ô chưa hoàn thiện (¥000 / ô trống) đã bỏ khỏi nghiệp vụ cùng ngày.
    let sections = [
        ("listing_omission", "section_omission"),
        ("review", "section_review"),
        ("missing_image", "section_missing_image"),
        ("erroneous_listing", "section_erroneous"),
        ("outside_flyer_stores", "section_outside_flyer_stores"),
        ("clean", "section_clean"),
    ];
    for (section, title) in sections {
        let group: Vec<&Finding> = report.findings.iter().filter(|f| f.business_section == section).collect();
        lines.push(format!("## {} ({})", lang.l(title), group.len()));
        let summary = match section {
            "listing_omission" => ai_summary(report, lang, "not_on_flyer"),
            "erroneous_listing" => ai_summary(report, lang, "not_in_active_list"),
            "clean" => ai_summary(report, lang, "matched_on_flyer"),
            _ => None,
        };
        if group.is_empty() {
            lines.push(format!("- {}", lang.l("none")));
            lines.push(String::new());
            if let Some(summary) = summary {
                lines.push(summary);
                lines.push(String::new());
            }
            continue;
        }
        let counts: Vec<(&str, usize)> =
            HINT_ORDER.iter().map(|code| (*code, group.iter().filter(|f| or_empty(f.hint.get("code")) == *code).count())).collect();
        if counts.iter().any(|(_, c)| *c > 0) {
            let parts: Vec<String> = counts.iter().filter(|(_, c)| *c > 0).map(|(code, c)| format!("{} {c}", lang.l(&format!("hint_{code}")))).collect();
            lines.push(format!("{}: {}", lang.l("hint_breakdown"), parts.join(" · ")));
            lines.push(String::new());
        }
        for f in group {
            let icon = level_icon(&f.level);
            let head = if f.list_key.as_deref().is_some_and(|k| !k.is_empty()) {
                format!("[{icon}] {} | {} | {}", f.finding_id, display_list_key(f, &ambiguous), f.product_name.as_deref().unwrap_or("")).trim_end().to_string()
            } else if let Some(ev) = f.evidence.first().filter(|e| e.bbox.is_some()) {
                format!("[{icon}] {} | ({}) | {} p.{}", f.finding_id, lang.l("unlinked"), ev.source_file, ev.page)
            } else {
                format!("[{icon}] {} | ({})", f.finding_id, lang.l("unlinked"))
            };
            lines.push(head);
            // Kỳ + tên file List của mã; mã hash snapshot chỉ còn trong JSON nội bộ.
            if !f.issue.is_empty() || !f.list_source_file.is_empty() {
                let mut row = format!("     {}: {}", lang.l("trace_issue"), if f.issue.is_empty() { "—" } else { &f.issue });
                if !f.list_source_file.is_empty() {
                    row += &format!(" | List: {}", f.list_source_file);
                    if let Some(page) = f.list_source_page.filter(|p| *p != 0) {
                        row += &format!(" ({} {page})", lang.l("list_source_page"));
                    }
                    if !f.list_superseded_by.is_empty() {
                        row += &format!(" · {} {}", lang.l("list_superseded"), f.list_superseded_by.join(", "));
                    }
                }
                lines.push(row);
            }
            if !f.dept_name.is_empty() || !f.dept_code.is_empty() {
                lines.push(format!("     {}: {} {} {}", lang.l("department"), f.dept_name, f.dept_code, f.dept_sub).trim_end().to_string());
            }
            if !f.price_label.is_empty() {
                lines.push(format!("     {}: {}", lang.l("price"), localize_text(&f.price_label, language)));
            }
            if !f.price_crosscheck.is_empty() {
                let (state, note) = f.price_crosscheck.split_once('|').unwrap_or((&f.price_crosscheck, ""));
                let label = lang.get(&format!("crosscheck_{state}")).unwrap_or(state);
                lines.push(format!("     {}: {label} — {}", lang.l("price_crosscheck"), localize_text(note, language)));
            }
            if !f.day_spec.is_empty() || !f.face.is_empty() {
                let day = if f.day_spec.is_empty() { "—" } else { &f.day_spec };
                lines.push(format!(
                    "     {}: {} | {}: {}",
                    lang.l("days"),
                    localize_text(day, language),
                    lang.l("face"),
                    if f.face.is_empty() { &report.edition.face } else { &f.face }
                ));
            }
            if !f.image_ids.is_empty() {
                lines.push(format!("     {}: {}", lang.l("positions"), f.image_ids.join(", ")));
            }
            if f.code == "not_on_flyer" {
                // In tên các cửa hàng không bán (ô tô xám) rồi tổng số ở cuối (người dùng chốt 2026-09-29);
                // số hiệu cửa hàng giữ trong JSON nội bộ.
                let stores = if f.list_excluded_store_names.is_empty() {
                    "—".to_string()
                } else {
                    format!(
                        "{} ({} {} {})",
                        f.list_excluded_store_names.join(", "),
                        lang.l("store_total"),
                        f.list_excluded_store_names.len(),
                        lang.l("store_count_unit")
                    )
                };
                let label = if f.list_excluded_scope.is_empty() {
                    lang.l("list_excluded_stores").to_string()
                } else if f.list_excluded_scope == FLYER_BOX_SCOPE {
                    lang.l("list_excluded_stores_box").to_string()
                } else {
                    lang.l("list_excluded_stores_edition").replace("{edition}", &f.list_excluded_scope)
                };
                // Còn đúng 1 cửa hàng bán trên lưới: nghi lỗi nhập liệu (người dùng chốt 2026-10-01).
                let warning = if f.list_single_active_store.is_empty() {
                    String::new()
                } else {
                    format!(" ⚠ {}", lang.l("single_active_store_warning").replace("{store}", &f.list_single_active_store))
                };
                lines.push(format!("     {label}: {stores}{warning}"));
            }
            if f.code == "list_duplicate_name" {
                // Mỗi mã của nhóm một dòng: mã | file List (trang) | giá | 日付.
                lines.push(format!("     {}:", lang.l("list_duplicate_rows")));
                for row in f.appendix.iter().filter_map(Value::as_object) {
                    let name = get_str(row, "product_name");
                    let mut text = get_str(row, "list_key");
                    if f.product_name.as_deref() != Some(name.as_str()) {
                        text += &format!(" {name}");
                    }
                    text += &format!(" | {} ({} {})", get_str(row, "source_file"), lang.l("list_source_page"), int_of(row.get("source_page")));
                    text += &format!(" | {}: {}", lang.l("price"), localize_text(&get_str(row, "price_label"), language));
                    let day = get_str(row, "day_spec");
                    text += &format!(" | {}: {}", lang.l("days"), if day.is_empty() { "—".to_string() } else { localize_text(&day, language) });
                    lines.push(format!("       - {text}"));
                }
            }
            let text = localize_text(&f.message, language);
            let suffix = if f.count > 1 { format!(" (count={})", f.count) } else { String::new() };
            lines.push(format!("     {}: {text}{suffix}", lang.l("status")));
            if !or_empty(f.hint.get("code")).is_empty() {
                lines.push(format!("     {}: {}", lang.l("hint_label"), hint_text(&f.hint, language)));
            }
            // Codex chỉ để tham khảo (2026-10-12): in khi không đồng ý / không chắc với máy; mục do AI kiểm chứng quyết.
            if let Some(judge) = f.machine_judge.as_ref().filter(|m| m.differs()) {
                lines.push(format!("     {} ({}): {}", lang.l("machine_judge_label"), judge.model, judge.reason));
                lines.push(format!("     → {}", lang.l("machine_judge_reference_note")));
            }
            if !f.ai_review.is_empty() {
                lines.push(format!("     {}: {}", lang.l("ai_review_label"), f.ai_review));
                if !f.ai_checked_faces.is_empty() {
                    lines.push(format!("     {}: {}", lang.l("ai_checked_faces"), f.ai_checked_faces.join(", ")));
                }
                if f.recommendation == "rec_ai_disputed" {
                    lines.push(format!("     → {}", lang.l("ai_disputed_note")));
                }
                if f.ai_outcome == "moved_to_omission" && CLEAN_CODES.contains(&machine_code(f)) {
                    lines.push(format!("     → {}", lang.l("ai_omission_from_clean_note")));
                }
                if f.ai_outcome == "moved_to_clean" {
                    let note = if f.ai_label == VERIFIED_MATCH { "ai_verified_clean_note" } else { "ai_moved_to_clean_note" };
                    lines.push(format!("     → {}", lang.l(note)));
                }
                if f.recommendation == "rec_ai_price_unverified" {
                    lines.push(format!("     → {}", lang.l("ai_price_unverified_note")));
                }
            }
            if !f.expected.is_empty() {
                lines.push(format!("     {}: {}", lang.l("expected_label"), product_facts(&f.expected, lang)));
            }
            if !f.actual.is_empty() {
                if truthy(f.actual.get("decision")) {
                    lines.extend(decision_lines(&f.actual, lang));
                } else {
                    lines.push(format!("     {}: {}", lang.l("actual_label"), product_facts(&f.actual, lang)));
                }
            }
            for d in &f.mismatched_fields {
                lines.push(format!(
                    "     {} {}: {} {} vs {} {}",
                    lang.l("diff_label"),
                    d.field,
                    lang.l("diff_expected"),
                    shorten(&str_value(&d.expected_canonical), FACT_LIMIT),
                    lang.l("diff_actual"),
                    shorten(&str_value(&d.actual_canonical), FACT_LIMIT)
                ));
            }
            // Chỉ in bằng chứng trên tờ rơi, không tọa độ; bằng chứng snapshot/trang List
            // trùng dòng List ở trên và vẫn còn đủ trong JSON nội bộ.
            for ev in f.evidence.iter().filter(|e| e.page != 0 && e.source_file != f.snapshot_id && !list_files.contains(&e.source_file)) {
                let place = format!("{} p.{}", ev.source_file, ev.page);
                let extracted = localize_text(&ev.extracted_value, language);
                // Dòng ① từ ⑤: ô máy đã khớp chỉ còn để truy vết, AI đã bác bỏ.
                let label = if f.code == "not_on_flyer" && ev.extractor.starts_with("name-axis-match") {
                    let by_codex = f.ai_outcome != "moved_to_omission" && f.machine_judge.as_ref().is_some_and(|m| m.outcome == "moved_to_omission");
                    if by_codex { "ev_rejected_codex_label" } else { "ev_rejected_label" }
                } else {
                    "ev_label"
                };
                lines.push(format!("     {}: {place} → {}", lang.l(label), shorten(&extracted, 160)));
            }
            if f.needs_human {
                lines.push(format!("     → {}", lang.l("ask")));
            }
            if !f.recommendation.is_empty() {
                lines.push(format!("     {}: {}", lang.l("rec_label"), localize_text(&f.recommendation, language)));
            }
            lines.push(String::new());
        }
        if let Some(summary) = summary {
            lines.push(summary);
            lines.push(String::new());
        }
    }
    // Mã bị X hủy chỉ để tra cứu nên đặt cuối báo cáo.
    lines.extend(cancelled_block(report, lang));
    lines.join("\n")
}

/// Dòng nguồn "List đã lưu theo kỳ" (người dùng chốt 2026-10-14): in khi kiểm bằng `--list-db`, hoặc khi lần kiểm
/// thường bỏ / thay file trong List đã lưu (thiếu trang, cùng lượt in) hay lỗi ghi; chỉ lưu thêm file thì không in.
/// Gộp danh sách trang `[1, 2, 3, 5]` thành dải `[1–3, 5]` (file thiếu hàng trăm trang vẫn gọn một dòng).
pub fn compact_page_lists(text: &str) -> String {
    static LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d+(?:, \d+)+)\]").unwrap());
    LIST.replace_all(text, |caps: &regex::Captures| {
        let pages: Vec<i64> = caps[1].split(", ").filter_map(|p| p.parse().ok()).collect();
        let mut parts: Vec<String> = Vec::new();
        let mut start = 0;
        for i in 1..=pages.len() {
            if i == pages.len() || pages[i] != pages[i - 1] + 1 {
                parts.push(if i - 1 == start { pages[start].to_string() } else { format!("{}–{}", pages[start], pages[i - 1]) });
                start = i;
            }
        }
        format!("[{}]", parts.join(", "))
    })
    .into_owned()
}

fn list_db_line(stats: &Stats, lang: Lang) -> Option<String> {
    let Some(Value::Object(info)) = stats.get("list_db") else { return None };
    let names = |key: &str| info.get(key).and_then(Value::as_array).map(|a| a.iter().map(str_value).collect::<Vec<_>>()).unwrap_or_default();
    let pairs = |value: Option<&Value>, a: &str, b: &str, sep: &str| -> Vec<String> {
        value.and_then(Value::as_array).map(|items| items.iter().map(|v| format!("{}{sep}{}", or_empty(v.get(a)), or_empty(v.get(b)))).collect()).unwrap_or_default()
    };
    let saved = info.get("saved").and_then(Value::as_object);
    let skipped = pairs(saved.and_then(|s| s.get("skipped")), "file", "reason", " — ");
    let mut replaced = pairs(info.get("replaced"), "old", "new", " → ");
    for pair in pairs(saved.and_then(|s| s.get("replaced")), "old", "new", " → ") {
        if !replaced.contains(&pair) {
            replaced.push(pair);
        }
    }
    let mut parts: Vec<String> = Vec::new();
    if info.get("mode").and_then(Value::as_str) == Some("list-db") {
        if info.get("empty_db").and_then(Value::as_bool) == Some(true) {
            parts.push(format!("⚠ {}", lang.l("ov_list_db_empty")));
        } else {
            let before = or_empty(info.get("stored_before"));
            parts.push(format!("{}: {}", lang.l("ov_list_db_before"), if before.is_empty() { "—".to_string() } else { before }));
        }
        let from_db = names("from_db");
        parts.push(format!("{}: {}", lang.l("ov_list_db_used"), if from_db.is_empty() { "—".to_string() } else { from_db.join(", ") }));
        let kept = pairs(info.get("kept_over_partial"), "dropped", "kept", " ⊂ ");
        if !kept.is_empty() {
            parts.push(format!("{}: {}", lang.l("ov_list_db_kept_full"), kept.join(", ")));
        }
        let rejected = pairs(info.get("rejected_before"), "file", "reason", " — ");
        if !rejected.is_empty() {
            parts.push(format!("⚠ {}: {}", lang.l("ov_list_db_rejected"), rejected.join("; ")));
        }
    }
    if !replaced.is_empty() {
        parts.push(format!("{}: {}", lang.l("ov_list_db_replaced"), replaced.join(", ")));
    }
    if !skipped.is_empty() {
        parts.push(format!("{}: {}", lang.l("ov_list_db_skipped"), skipped.join("; ")));
    }
    if let Some(error) = info.get("save_error").and_then(Value::as_str) {
        parts.push(format!("{}: {error}", lang.l("ov_list_db_error")));
    }
    if parts.is_empty() {
        return None;
    }
    Some(format!("- {}: {}", lang.l("ov_list_db"), parts.join(" · ")))
}

const LIST_SIDE_CODES: [&str; 2] = ["matched_on_flyer", "not_on_flyer"];
const FORWARD_CONCLUSION_CODES: [&str; 4] = ["matched_on_flyer", "not_on_flyer", "uncertain_match", "price_mismatch"];
const LIST_SIDE_REVIEW_EXTRACTORS: [&str; 2] = ["fuzzy-match", "spatial-fuzzy-match"];

fn is_list_side(f: &Finding) -> bool {
    if f.list_key.as_deref().unwrap_or("").is_empty() {
        return false;
    }
    if LIST_SIDE_CODES.contains(&f.code.as_str()) {
        return true;
    }
    f.code == "uncertain_match" && f.evidence.iter().any(|e| LIST_SIDE_REVIEW_EXTRACTORS.contains(&e.extractor.as_str()))
}

fn int_of(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

/// Cột 面 của dòng không có ô nào trên tờ rơi.
const NO_FACE: &str = "—";

fn uid_or_key(f: &Finding) -> String {
    f.list_uid.clone().filter(|u| !u.is_empty()).or_else(|| f.list_key.clone()).unwrap_or_default()
}

/// Gộp báo cáo hai mặt của CÙNG một tờ rơi thành MỘT báo cáo.
pub fn combine_reports(face_reports: &mut [(Report, std::sync::Arc<ProofDocument>)], language: &str, required_uids: Option<&BTreeSet<String>>) -> Result<Report, String> {
    if face_reports.len() < 2 {
        return Err("combine_reports cần báo cáo của ít nhất hai mặt".into());
    }
    let edition = face_reports[0].0.edition.clone();
    let faces: Vec<String> = face_reports.iter().map(|(r, _)| r.edition.face.clone()).collect();
    let mut findings: Vec<Finding> = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for (report, _) in face_reports.iter_mut() {
        let face = report.edition.face.clone();
        for finding in report.findings.iter_mut() {
            if finding.code == "matched_on_other_face" || finding.code == "clean" {
                continue;
            }
            if finding.face.is_empty() {
                finding.face = face.clone();
            }
            // Dòng ô 広告実施店, mã chỉ còn 1 cửa hàng và nhóm List trùng tên giống nhau ở hai mặt: giữ một
            // dòng, gộp vị trí tờ rơi của cả hai mặt vào đó.
            if ["store_scope_review", "store_box_unresolved", "list_duplicate_name"].contains(&finding.code.as_str()) {
                let key = (finding.code.clone(), uid_or_key(finding));
                if let Some(kept) = findings.iter_mut().find(|f| (f.code.clone(), uid_or_key(f)) == key) {
                    for evidence in &finding.evidence {
                        if evidence.source_kind == "proof" && !kept.evidence.iter().any(|e| e.source_file == evidence.source_file && e.bbox == evidence.bbox) {
                            kept.evidence.push(evidence.clone());
                        }
                    }
                    // `store_scope_review`: 面 là các mặt có ô trên tờ rơi ("—" khi không mặt nào có).
                    if finding.code == "store_scope_review" && finding.face != NO_FACE {
                        kept.face = if kept.face == NO_FACE || kept.face == finding.face {
                            finding.face.clone()
                        } else {
                            format!("{}, {}", kept.face, finding.face)
                        };
                    }
                    continue;
                }
            }
            if is_list_side(finding) && !seen.insert((finding.code.clone(), uid_or_key(finding))) {
                continue;
            }
            findings.push(finding.clone());
        }
    }
    findings.sort_by(|a, b| {
        section_order(&a.business_section)
            .cmp(&section_order(&b.business_section))
            .then(level_order(&a.level).cmp(&level_order(&b.level)))
            .then(a.list_key.as_deref().unwrap_or("").cmp(b.list_key.as_deref().unwrap_or("")))
            .then(a.code.cmp(&b.code))
            .then(a.face.cmp(&b.face))
    });
    let total = |key: &str| face_reports.iter().map(|(r, _)| int_of(r.stats.get(key))).sum::<i64>();
    let mut stats: Vec<(String, Value)> = face_reports[0].0.stats.clone().into_iter().collect();
    stats.retain(|(k, _)| !["found_on_other_face", "found_on_both_faces", "companion_proof", "companion_face"].contains(&k.as_str()));
    let unique = |code: &str| findings.iter().filter(|f| f.code == code).map(uid_or_key).collect::<HashSet<_>>().len();
    let combined_faces: Vec<Value> = face_reports
        .iter()
        .map(|(r, doc)| {
            object([
                ("face", Value::from(r.edition.face.clone())),
                ("proof_file", Value::from(doc.name())),
                ("proof_sha256", Value::from(doc.sha256())),
                ("pages_checked", Value::from(doc.pages.iter().map(|p| p.page_no).collect::<Vec<_>>())),
                ("run_status", Value::from(r.run_status.clone())),
            ])
        })
        .collect();
    let blockers: Vec<Value> = face_reports
        .iter()
        .flat_map(|(r, _)| {
            let face = r.edition.face.clone();
            r.stats
                .get("completion_audit")
                .and_then(|a| a.get("blockers"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(move |b| Value::from(format!("{face}:{}", str_value(&b))))
        })
        .collect();
    let mut faces_audit = Map::new();
    for (r, _) in face_reports.iter() {
        faces_audit.insert(r.edition.face.clone(), r.stats.get("completion_audit").cloned().unwrap_or(Value::Null));
    }
    let mut audit = Map::new();
    audit.insert("complete".into(), Value::from(face_reports.iter().all(|(r, _)| r.run_status == "COMPLETE")));
    audit.insert("blockers".into(), Value::Array(blockers));
    audit.insert("faces".into(), Value::Object(faces_audit));
    let updates: Vec<(&str, Value)> = vec![
        ("combined_faces", Value::Array(combined_faces)),
        ("proof_file", Value::from(face_reports.iter().map(|(_, d)| d.name()).collect::<Vec<_>>().join(" + "))),
        ("found", Value::from(unique("matched_on_flyer"))),
        ("missing", Value::from(unique("not_on_flyer"))),
        ("listing_omissions", Value::from(unique("not_on_flyer"))),
        ("review_findings", Value::from(findings.iter().filter(|f| f.business_section == "review").count())),
        ("glyph_suspect", Value::from(face_reports.iter().any(|(r, _)| truthy(r.stats.get("glyph_suspect"))))),
    ];
    for (k, v) in updates {
        upsert(&mut stats, k.to_string(), v);
    }
    let green: Vec<&Finding> = findings.iter().filter(|f| f.code == "matched_on_flyer" || f.code == "matched_on_other_face").collect();
    let held: i64 = face_reports.iter().map(|(r, _)| int_of(r.stats.get("price_crosscheck").and_then(|p| p.get("held")))).sum();
    upsert(
        &mut stats,
        "price_crosscheck".into(),
        object([
            ("pass", Value::from(green.iter().filter(|f| f.price_crosscheck.starts_with("pass")).count())),
            ("unchecked", Value::from(green.iter().filter(|f| !f.price_crosscheck.starts_with("pass")).count())),
            ("held", Value::from(held)),
        ]),
    );
    for key in [
        "not_in_active_list",
        "not_applicable_to_job",
        "outside_flyer_stores",
        "attribute_mismatches",
        "duplicate_on_flyer",
        "erroneous_listings",
        "incomplete_cells",
        "missing_images",
        "defects_needing_confirmation",
        "flyer_products",
        "unclassified_flyer_cells",
        "replacement_events",
    ] {
        upsert(&mut stats, key.to_string(), Value::from(total(key)));
    }
    if let Some(required_uids) = required_uids {
        let mut conclusions: BTreeMap<String, i64> = BTreeMap::new();
        for f in &findings {
            if let Some(uid) = f.list_uid.as_ref().filter(|u| !u.is_empty()) {
                if FORWARD_CONCLUSION_CODES.contains(&f.code.as_str()) {
                    *conclusions.entry(uid.clone()).or_default() += 1;
                }
            }
        }
        let missing: Vec<String> = required_uids.iter().filter(|u| !conclusions.contains_key(*u)).cloned().collect();
        let duplicate: Vec<String> = conclusions.iter().filter(|(_, c)| **c > 1).map(|(u, _)| u.clone()).collect();
        let mut extra_blockers = Vec::new();
        if !missing.is_empty() {
            extra_blockers.push(format!("combined_list_conclusion_missing:{}", missing.join(",")));
        }
        if !duplicate.is_empty() {
            extra_blockers.push(format!("combined_list_conclusion_duplicate:{}", duplicate.join(",")));
        }
        audit.insert(
            "combined".into(),
            object([
                ("required", Value::from(required_uids.len())),
                ("concluded", Value::from(conclusions.keys().filter(|u| required_uids.contains(*u)).count())),
                ("missing", Value::from(missing)),
                ("duplicate", Value::from(duplicate)),
            ]),
        );
        if !extra_blockers.is_empty() {
            if let Some(Value::Array(b)) = audit.get_mut("blockers") {
                b.extend(extra_blockers.into_iter().map(Value::from));
            }
            audit.insert("complete".into(), Value::from(false));
        }
    }
    let run_status = if audit.get("complete").and_then(Value::as_bool).unwrap_or(false) { "COMPLETE" } else { "PARTIAL" };
    upsert(&mut stats, "completion_audit".into(), Value::Object(audit));
    upsert(&mut stats, "run_status".into(), Value::from(run_status));

    let mut boilerplate = Vec::new();
    let mut fragments = Vec::new();
    let mut rules_version = None;
    for (r, _) in face_reports.iter() {
        if let Some(inv) = &r.inventory {
            let face = &r.edition.face;
            boilerplate.extend(inv.boilerplate_spans.iter().map(|s| SpanRow { page: format!("{}/{face}", s.page), rule: s.rule.clone(), text: s.text.clone() }));
            fragments.extend(inv.fragment_spans.iter().map(|s| SpanRow { page: format!("{}/{face}", s.page), rule: s.rule.clone(), text: s.text.clone() }));
            if rules_version.is_none() {
                rules_version = Some(inv.rules_version.clone());
            }
        }
    }
    let price_notes: Vec<PriceNote> = face_reports
        .iter()
        .flat_map(|(r, _)| {
            let face = r.edition.face.clone();
            r.price_notes.iter().map(move |n| PriceNote { name: format!("[{face}] {}", n.name), ..n.clone() })
        })
        .collect();
    let mut registry = HashMap::new();
    for (_, doc) in face_reports.iter() {
        registry.extend(doc_registry(doc));
    }
    let validation_errors = validate(&findings, &registry);
    Ok(Report {
        edition: Edition::new(&edition.issue, &faces.join("+"), &edition.name),
        language: language.to_string(),
        findings,
        stats: stats.into_iter().collect(),
        validation_errors,
        run_status: run_status.into(),
        inventory: Some(ReportInventory { boilerplate_spans: boilerplate, fragment_spans: fragments, rules_version: rules_version.unwrap_or_default() }),
        price_notes,
    })
}

pub fn render_json(report: &Report) -> String {
    let language = report.language.as_str();
    let findings: Vec<Value> = report
        .findings
        .iter()
        .map(|f| {
            let mut payload = f.as_dict();
            let map = payload.as_object_mut().unwrap();
            map.insert("message".into(), Value::from(localize_text(&f.message, language)));
            map.insert("price_label".into(), Value::from(localize_text(&f.price_label, language)));
            map.insert("day_spec".into(), Value::from(localize_text(&f.day_spec, language)));
            map.insert("recommendation".into(), Value::from(localize_text(&f.recommendation, language)));
            if !or_empty(f.hint.get("code")).is_empty() {
                if let Some(Value::Object(hint)) = map.get_mut("hint") {
                    hint.insert("label".into(), Value::from(hint_text(&f.hint, language)));
                }
            }
            if let Some(Value::Array(evidence)) = map.get_mut("evidence") {
                for ev in evidence.iter_mut().filter_map(Value::as_object_mut) {
                    let value = ev.get("extracted_value").map(str_value).unwrap_or_default();
                    ev.insert("extracted_value".into(), Value::from(localize_text(&value, language)));
                }
            }
            payload
        })
        .collect();
    let payload = object([
        ("edition", Value::from(report.edition.key())),
        ("language", Value::from(report.language.clone())),
        ("status", Value::from(report.status())),
        ("report_status", Value::from(report.status())),
        ("run_status", Value::from(report.run_status.clone())),
        ("stats", localized_value(&Value::Object(report.stats.clone()), language)),
        ("validation_errors", Value::from(report.validation_errors.iter().map(|e| localize_text(e, language)).collect::<Vec<_>>())),
        ("findings", Value::Array(findings)),
    ]);
    dumps_indent(&payload, 2)
}

/// Một dòng mô tả bản ghi List (mẫu PLAN Stage 7).
pub fn describe_record(record: &ListRecord, language: &str) -> String {
    let lang = Lang::of(language);
    let price = match record.price_ex {
        Some(ex) => format!("{ex}円 (税込：{}円)", record.price_in.map(|v| v.to_string()).unwrap_or_else(|| "None".into())),
        None => "___円".into(),
    };
    format!(
        "{} | {} | {} {} {}\n     {}: {price} | {}: {}",
        record.key(),
        record.name,
        record.dept_name,
        record.dept_code,
        record.dept_sub,
        lang.l("price"),
        lang.l("days"),
        day_label(&record.days, language, &record.period)
    )
}

// --- AI kiểm chứng (Stage 6 bước 2–4) -------------------------------------------------

/// Một kết luận AI kiểm chứng cho một `finding_id`.
#[derive(Clone, Debug)]
pub struct AiReviewEntry {
    pub finding_id: String,
    /// `agree` | `disagree` | `unsure`
    pub verdict: String,
    /// Nhãn AI chọn: `dummy_text`, `section_heading`, `notice_text`, `attribute_fragment`,
    /// `list_fragment`, `unknown_product` (④), `on_flyer` (① máy báo thiếu nhầm),
    /// `wrong_match` / `price_mismatch` (⑤ máy khớp nhầm ô hoặc giá không đúng) hoặc `not_on_flyer`
    /// (②/⑤ phía List: ô không phải sản phẩm của mã và mã không có ở mặt nào đã kiểm → chuyển ①),
    /// hoặc `verified_match` (①/② phía List: AI thấy ô đúng tên, đúng giá → ⑤ khi `flyer_prices` khớp giá List).
    pub label: String,
    /// Chữ in sau `AI kiểm chứng:` trong báo cáo, theo ngôn ngữ báo cáo.
    pub text: String,
    /// Các mặt AI đã tìm mã (`["A", "B"]`). Dòng ⑤ chỉ chuyển ① khi đủ mọi mặt của job.
    pub checked_faces: Vec<String>,
    /// `verified_match`: mọi số tiền AI đọc trong ô trên tờ rơi (税抜 và 税込, mọi nhóm / quy cách).
    pub flyer_prices: Vec<i64>,
    /// `verified_match`: mức %引 AI đọc trong ô (vd `20` cho 「レジにて 20%引」).
    pub flyer_discount_pct: Option<f64>,
}

/// `checked_faces`: mảng hoặc chuỗi `A,B` / `A+B`; chuẩn hóa về chữ in hoa nửa chiều rộng.
fn parse_faces(value: Option<&Value>) -> Vec<String> {
    let parts: Vec<String> = match value {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(Value::String(text)) => text.split([',', '+', '、', '・', ' ']).map(str::to_string).collect(),
        _ => Vec::new(),
    };
    let mut faces: Vec<String> = Vec::new();
    for part in parts {
        let face = crate::normalize::nfkc(part.trim()).to_uppercase();
        if !face.is_empty() && !faces.contains(&face) {
            faces.push(face);
        }
    }
    faces
}

/// `flyer_prices`: mảng số hoặc chuỗi (`"¥1,080"`, `"税込¥1,080"`); mỗi phần tử một số tiền.
fn parse_prices(value: Option<&Value>) -> Vec<i64> {
    let Some(Value::Array(items)) = value else { return Vec::new() };
    let mut out: Vec<i64> = Vec::new();
    for item in items {
        let number = match item {
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|v| v.fract() == 0.0).map(|v| v as i64)),
            Value::String(text) => {
                let digits: String = crate::normalize::nfkc(text).chars().filter(char::is_ascii_digit).collect();
                digits.parse().ok()
            }
            _ => None,
        };
        if let Some(number) = number.filter(|n| !out.contains(n)) {
            out.push(number);
        }
    }
    out
}

/// `flyer_discount_pct`: số (`20`) hoặc chuỗi (`"20%引"`, `"２０％"`).
fn parse_percent(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(n) => n.as_f64(),
        Value::String(text) => {
            let normalized = crate::normalize::nfkc(text);
            let number: String = normalized.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            number.parse().ok()
        }
        _ => None,
    }
}

/// Đọc file `{"reviews": [{"finding_id", "verdict", "label", "text", "checked_faces"?, "flyer_prices"?,
/// "flyer_discount_pct"?}]}`.
pub fn load_ai_review(path: &std::path::Path) -> Result<Vec<AiReviewEntry>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let payload: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", path.display()))?;
    let rows = payload.get("reviews").and_then(Value::as_array).ok_or("file AI kiểm chứng cần mảng \"reviews\"")?;
    let mut out = Vec::new();
    for row in rows {
        let field = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let entry = AiReviewEntry {
            finding_id: field("finding_id"),
            verdict: field("verdict"),
            label: field("label"),
            text: field("text"),
            checked_faces: parse_faces(row.get("checked_faces")),
            flyer_prices: parse_prices(row.get("flyer_prices")),
            flyer_discount_pct: parse_percent(row.get("flyer_discount_pct")),
        };
        if entry.finding_id.is_empty() || entry.text.is_empty() {
            return Err(format!("kết luận AI thiếu finding_id hoặc text: {row}"));
        }
        if !matches!(entry.verdict.as_str(), "agree" | "disagree" | "unsure") {
            return Err(format!("{}: verdict phải là agree|disagree|unsure", entry.finding_id));
        }
        out.push(entry);
    }
    Ok(out)
}

/// Nhãn AI: ô trên tờ rơi đúng tên và đúng giá của mã List (người dùng chốt 2026-10-12).
const VERIFIED_MATCH: &str = "verified_match";
/// Dòng phía List AI quyết bằng `verified_match`: ① máy báo thiếu, ② khớp chưa chắc (→ ⑤), ⑤ (giữ ⑤).
const VERIFIABLE_CODES: [&str; 4] = ["not_on_flyer", "uncertain_match", "matched_on_flyer", "matched_on_other_face"];

/// Giá AI đọc trên tờ rơi có đủ mọi số tiền của List (và đúng mức %引) không.
fn price_verified(required: Option<&PriceRequirement>, entry: &AiReviewEntry) -> bool {
    let Some(required) = required else { return false };
    if required.numbers.is_empty() && required.percent.is_none() {
        return false;
    }
    let numbers_ok = required.numbers.iter().all(|n| entry.flyer_prices.contains(n));
    let percent_ok = match required.percent {
        Some(pct) => entry.flyer_discount_pct.is_some_and(|seen| (seen - pct).abs() < 0.01),
        None => true,
    };
    numbers_ok && percent_ok
}

/// Dòng ⑤ Đối chiếu đúng phía List.
const CLEAN_CODES: [&str; 2] = ["matched_on_flyer", "matched_on_other_face"];

/// AI kiểm chứng khác kết luận nghiệp vụ của máy → đưa dòng sang ② để kiểm lại.
fn ai_disputes(finding: &Finding, entry: &AiReviewEntry) -> bool {
    if entry.verdict != "disagree" {
        return false;
    }
    match finding.code.as_str() {
        // Máy báo thiếu, AI thấy có trên tờ rơi.
        "not_on_flyer" => true,
        // Máy báo đăng nhầm, AI không đồng ý mà không chọn nhãn ④ nào. Có nhãn ④ (kể cả `list_fragment` — mảnh
        // chữ của mã đã có ô riêng) thì AI quyết nhãn, dòng giữ ở ④ (người dùng chốt 2026-10-12).
        "not_in_active_list" => !HINT_ORDER.contains(&entry.label.as_str()),
        // Máy báo đúng (⑤), AI thấy khớp nhầm ô (`wrong_match`), giá không đúng List (`price_mismatch`) hoặc
        // chưa xác nhận vắng mặt trên mọi mặt của job.
        "matched_on_flyer" | "matched_on_other_face" => true,
        _ => false,
    }
}

/// Các mặt của job: mặt của báo cáo (`A+B` khi gộp) và mặt kia khi chạy một mặt có `--companion-proof`.
fn job_faces(report: &Report) -> Vec<String> {
    let mut faces: Vec<String> = Vec::new();
    let companion = report.stats.get("companion_face").and_then(Value::as_str).unwrap_or("");
    for face in report.edition.face.split('+').chain(std::iter::once(companion)) {
        let face = face.trim().to_uppercase();
        if !face.is_empty() && !faces.contains(&face) {
            faces.push(face);
        }
    }
    faces
}

/// AI đã ghi (trường có cấu trúc) là đã tìm trên mọi mặt của job.
fn checked_all_faces(entry: &AiReviewEntry, faces: &[String]) -> bool {
    let checked = parse_faces(Some(&Value::from(entry.checked_faces.clone())));
    !faces.is_empty() && faces.iter().all(|face| checked.contains(face))
}

/// Chuyển ① theo nhãn có cấu trúc (không đọc câu chữ tự do), `label: not_on_flyer`:
/// - ② phía List (người dùng chốt 2026-10-01): tên trên khung không giống mã; `checked_faces` nếu có thì
///   phải đủ mọi mặt của job.
/// - ⑤ `matched_on_flyer` / `matched_on_other_face`: AI `disagree` và `checked_faces` đủ mọi mặt của job.
///   Thiếu mặt, `wrong_match`, `price_mismatch` → ② (`ai_disputes`); `unsure` không đủ căn cứ chuyển cam.
fn ai_moves_to_omission(finding: &Finding, entry: &AiReviewEntry, faces: &[String]) -> bool {
    if entry.label != "not_on_flyer" || finding.list_key.as_deref().unwrap_or("").is_empty() {
        return false;
    }
    match finding.code.as_str() {
        "uncertain_match" => {
            is_list_side(finding) && entry.verdict != "unsure" && (entry.checked_faces.is_empty() || checked_all_faces(entry, faces))
        }
        code if CLEAN_CODES.contains(&code) => entry.verdict == "disagree" && checked_all_faces(entry, faces),
        _ => false,
    }
}

/// Cộng `delta` vào số liệu (không âm); trả lượng thực đã cộng để hoàn lại được.
fn bump(stats: &mut Stats, key: &str, delta: i64) -> i64 {
    let Some(value) = stats.get(key).and_then(Value::as_i64) else { return 0 };
    let next = (value + delta).max(0);
    stats.insert(key.into(), Value::from(next));
    next - value
}

/// Bằng chứng "đã quét toàn bộ trang" của mọi mặt trong báo cáo (dòng ① bắt buộc có `coverage`).
fn job_coverage(report: &Report) -> Vec<EvidenceRef> {
    let mut out: Vec<EvidenceRef> = Vec::new();
    let mut add = |file: String, sha: String, pages: Vec<i64>| {
        if file.is_empty() || out.iter().any(|e| e.source_file == file) {
            return;
        }
        let listed = pages.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
        out.push(EvidenceRef {
            extracted_value: format!("đã quét toàn bộ trang: {listed}"),
            extractor: "coverage".into(),
            source_kind: "proof".into(),
            document_sha256: sha,
            ..EvidenceRef::new(file, pages.first().copied().unwrap_or(1))
        });
    };
    let pages_of = |value: Option<&Value>| value.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    match report.stats.get("combined_faces").and_then(Value::as_array) {
        Some(faces) if !faces.is_empty() => {
            for face in faces.iter().filter_map(Value::as_object) {
                add(get_str(face, "proof_file"), get_str(face, "proof_sha256"), pages_of(face.get("pages_checked")));
            }
        }
        _ => add(get_str(&report.stats, "proof_file"), get_str(&report.stats, "proof_sha256"), pages_of(report.stats.get("pages_checked"))),
    }
    // Mặt kia của báo cáo một mặt: lấy đúng bằng chứng coverage máy đã ghi cho các dòng ①.
    let companion = get_str(&report.stats, "companion_proof");
    if !companion.is_empty() && !out.iter().any(|e| e.source_file == companion) {
        if let Some(e) = report.findings.iter().flat_map(|f| &f.evidence).find(|e| e.extractor == "coverage" && e.source_file == companion) {
            out.push(e.clone());
        }
    }
    out
}

/// Đưa dòng về kết luận máy, hoàn lại số liệu lần áp AI trước.
fn restore_machine(finding: &mut Finding, stats: &mut Stats) {
    let Some(machine) = finding.machine.take() else { return };
    for (key, applied) in &machine.stats_delta {
        bump(stats, key, -applied);
    }
    let machine = *machine;
    finding.level = machine.level;
    finding.code = machine.code;
    finding.message = machine.message;
    finding.business_section = machine.business_section;
    finding.recommendation = machine.recommendation;
    finding.face = machine.face;
    finding.needs_human = machine.needs_human;
    finding.evidence = machine.evidence;
    finding.hint = machine.hint;
    finding.ai_outcome.clear();
}

fn machine_conclusion(finding: &Finding) -> MachineConclusion {
    MachineConclusion {
        level: finding.level.clone(),
        code: finding.code.clone(),
        message: finding.message.clone(),
        business_section: finding.business_section.clone(),
        recommendation: finding.recommendation.clone(),
        face: finding.face.clone(),
        needs_human: finding.needs_human,
        evidence: finding.evidence.clone(),
        hint: finding.hint.clone(),
        stats_delta: Vec::new(),
    }
}

/// Nhãn ④ do AI kiểm chứng quyết (người dùng chốt 2026-10-12): AI chọn nhãn ④ khác nhãn máy → đổi `Phân loại`.
/// `list_fragment` giữ mã List máy đã gắn khi máy cũng là `list_fragment`.
fn relabel_by_ai(finding: &mut Finding, entry: &AiReviewEntry) {
    let current = or_empty(finding.hint.get("code"));
    if finding.code != "not_in_active_list" || entry.verdict == "unsure" || !HINT_ORDER.contains(&entry.label.as_str()) || entry.label == current {
        return;
    }
    finding.hint.insert("code".into(), Value::from(entry.label.clone()));
    finding.hint.insert("matched".into(), Value::from("AI"));
    finding.hint.insert("list_keys".into(), Value::from(Vec::<String>::new()));
    finding.hint.insert("list_names".into(), Value::from(Vec::<String>::new()));
    finding.hint.insert("source".into(), Value::from("ai_review"));
    finding.hint.insert("heuristic_code".into(), Value::from(current));
    if finding.ai_outcome.is_empty() {
        finding.recommendation = format!("rec_hint_{}", entry.label);
    }
}

/// Số liệu ⑤ mà dòng đang được tính vào (`found`, `found_on_other_face`, `found_on_both_faces`).
fn leave_clean(finding: &Finding, stats: &mut Stats, delta: &mut Vec<(String, i64)>) {
    let mut take = |key: &str| delta.push((key.to_string(), bump(stats, key, -1)));
    match finding.code.as_str() {
        "matched_on_flyer" => {
            take("found");
            // Báo cáo một mặt: dòng khớp cả mặt kia (`A, B`) còn được đếm ở `found_on_both_faces`.
            if finding.face.contains(',') {
                take("found_on_both_faces");
            }
        }
        "matched_on_other_face" => take("found_on_other_face"),
        _ => {}
    }
}

/// Mã máy gốc của dòng (trước khi AI đổi mục).
fn machine_code(finding: &Finding) -> &str {
    finding.machine.as_ref().map(|m| m.code.as_str()).unwrap_or(&finding.code)
}

/// Mandatory Stage 6 rows. Match provenance is stable across report languages;
/// localized evidence text must not decide whether a List-side review is skipped.
/// Keep in sync with web-ui/server/src/report-preview.mjs::needsReview.
pub fn requires_ai_review(f: &Finding) -> bool {
    matches!(f.code.as_str(), "not_on_flyer" | "not_in_active_list" | "matched_on_flyer" | "not_applicable_to_job" | "outside_flyer_stores")
        || (f.code == "uncertain_match" && is_list_side(f))
        || (f.business_section == "review" && f.evidence.iter().any(|e| e.extracted_value.contains("giá trên tờ rơi chưa khớp List")))
}

/// Gắn kết luận AI vào báo cáo; dòng lệch kết luận máy chuyển ② (vàng) để kiểm lại, dòng AI xác nhận
/// không có trên mọi mặt chuyển ① (cam). Áp lại (cùng hoặc file mới) luôn tính từ kết luận máy.
/// Mặt của job, câu `missing` và bằng chứng coverage dùng chung khi chuyển mục một dòng.
struct MoveContext {
    faces: Vec<String>,
    all_faces: String,
    omission_message: &'static str,
    coverage: Vec<EvidenceRef>,
}

impl MoveContext {
    fn of(report: &Report) -> Self {
        let faces = job_faces(report);
        MoveContext {
            all_faces: faces.join(", "),
            omission_message: if faces.len() > 1 { "missing_both_faces" } else { "missing" },
            coverage: job_coverage(report),
            faces,
        }
    }
}

static CAMPAIGN_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"ポイント\d+倍|\d+(?:\.\d+)?[%％](?:引|OFF|off)|\d+割引").expect("campaign regex"));

/// Dòng List chỉ là 企画 tặng điểm / giảm giá (người dùng chốt 2026-10-06): List không có giá chính thức
/// (không có số tiền nào) và tên hoặc cột giá có `ポイントN倍`, `N%引`, `N%OFF`, `N割引`.
fn is_campaign_only(finding: &Finding) -> bool {
    if finding.price_ex.is_some() || finding.price_in.is_some() || finding.price_label.contains('円') {
        return false;
    }
    let text: String = crate::normalize::nfkc(&format!("{} {}", finding.product_name.as_deref().unwrap_or(""), finding.price_label))
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    CAMPAIGN_ONLY.is_match(&text)
}

/// Chuyển mục một dòng theo bảng "Luật chuyển ②" (PROMPT Stage 6), dùng chung cho AI kiểm chứng và Codex
/// (phán đoán của máy). Trả `moved_to_omission` | `moved_to_clean` | `moved_to_review` | "" (giữ nguyên);
/// số liệu đã đổi ghi vào `delta`.
fn move_by_review(
    finding: &mut Finding,
    entry: &AiReviewEntry,
    ctx: &MoveContext,
    stats: &mut Stats,
    delta: &mut Vec<(String, i64)>,
    disputed_recommendation: &str,
) -> &'static str {
    if ai_moves_to_omission(finding, entry, &ctx.faces) {
        leave_clean(finding, stats, delta);
        for key in ["missing", "listing_omissions"] {
            delta.push((key.to_string(), bump(stats, key, 1)));
        }
        finding.code = "not_on_flyer".into();
        finding.message = ctx.omission_message.into();
        finding.level = "ORANGE".into();
        finding.business_section = "listing_omission".into();
        finding.recommendation = recommendation("not_on_flyer").into();
        finding.face = ctx.all_faces.clone();
        finding.needs_human = true;
        // ① cần bằng chứng đã quét toàn bộ trang của mọi mặt; bằng chứng khớp cũ vẫn giữ để truy vết.
        let mut evidence: Vec<EvidenceRef> =
            ctx.coverage.iter().filter(|c| !finding.evidence.iter().any(|e| e.extractor == "coverage" && e.source_file == c.source_file)).cloned().collect();
        evidence.append(&mut finding.evidence);
        finding.evidence = evidence;
        "moved_to_omission"
    } else if entry.label == VERIFIED_MATCH
        && entry.verdict != "unsure"
        && VERIFIABLE_CODES.contains(&finding.code.as_str())
        && finding.list_key.as_deref().is_some_and(|k| !k.is_empty())
        // ② phía tờ rơi (chữ tờ rơi gán thử một mã, có thể ngoài job) không được AI đưa vào ⑤.
        && (finding.code != "uncertain_match" || is_list_side(finding))
    {
        // AI quyết mục (người dùng chốt 2026-10-12): AI thấy ô đúng tên, đúng giá → ⑤, nhưng chỉ khi giá AI đọc
        // trên tờ rơi khớp giá List; không khớp hoặc List chưa có giá soát được → ② cho người xem.
        // Dòng đã ở ⑤ (ô đúng có thể ở chỗ khác ô máy khớp): giá khớp → giữ ⑤, không khớp → ②.
        if CLEAN_CODES.contains(&finding.code.as_str()) {
            if price_verified(finding.price_required.as_ref(), entry) {
                return "";
            }
            leave_clean(finding, stats, delta);
            finding.level = "YELLOW".into();
            finding.business_section = "review".into();
            finding.needs_human = true;
            finding.recommendation = "rec_ai_price_unverified".into();
            return "moved_to_review";
        }
        if price_verified(finding.price_required.as_ref(), entry) {
            if finding.code == "not_on_flyer" {
                for key in ["missing", "listing_omissions"] {
                    delta.push((key.to_string(), bump(stats, key, -1)));
                }
            }
            delta.push(("found".to_string(), bump(stats, "found", 1)));
            finding.code = "matched_on_flyer".into();
            finding.message = "matched_on_flyer".into();
            finding.level = "GREEN".into();
            finding.business_section = "clean".into();
            finding.recommendation = recommendation("matched_on_flyer").into();
            finding.needs_human = false;
            "moved_to_clean"
        } else {
            let moved = finding.business_section != "review";
            if finding.code == "not_on_flyer" {
                for key in ["missing", "listing_omissions"] {
                    delta.push((key.to_string(), bump(stats, key, -1)));
                }
            }
            finding.level = "YELLOW".into();
            finding.business_section = "review".into();
            finding.needs_human = true;
            finding.recommendation = "rec_ai_price_unverified".into();
            if moved { "moved_to_review" } else { "" }
        }
    } else if finding.code == "not_on_flyer" && entry.verdict == "disagree" && entry.label == "on_flyer" && is_campaign_only(finding) {
        // ① → ⑤: 企画 tặng điểm / giảm giá không có giá trong List, AI thấy có trên tờ rơi → Đối chiếu đúng.
        for key in ["missing", "listing_omissions"] {
            delta.push((key.to_string(), bump(stats, key, -1)));
        }
        delta.push(("found".to_string(), bump(stats, "found", 1)));
        finding.code = "matched_on_flyer".into();
        finding.message = "matched_on_flyer".into();
        finding.level = "GREEN".into();
        finding.business_section = "clean".into();
        finding.recommendation = recommendation("matched_on_flyer").into();
        finding.needs_human = false;
        "moved_to_clean"
    } else if ai_disputes(finding, entry) {
        match finding.code.as_str() {
            "not_on_flyer" => {
                for key in ["missing", "listing_omissions"] {
                    delta.push((key.to_string(), bump(stats, key, -1)));
                }
            }
            code if CLEAN_CODES.contains(&code) => leave_clean(finding, stats, delta),
            _ => {
                for key in ["not_in_active_list", "erroneous_listings"] {
                    delta.push((key.to_string(), bump(stats, key, -1)));
                }
            }
        }
        finding.level = "YELLOW".into();
        finding.business_section = "review".into();
        finding.needs_human = true;
        finding.recommendation = disputed_recommendation.into();
        "moved_to_review"
    } else {
        ""
    }
}

fn sort_findings(findings: &mut [Finding]) {
    findings.sort_by(|a, b| {
        section_order(&a.business_section)
            .cmp(&section_order(&b.business_section))
            .then(level_order(&a.level).cmp(&level_order(&b.level)))
            .then(a.list_key.as_deref().unwrap_or("").cmp(b.list_key.as_deref().unwrap_or("")))
            .then(a.code.cmp(&b.code))
            .then(a.face.cmp(&b.face))
    });
}

pub fn apply_ai_review(report: &mut Report, entries: &[AiReviewEntry]) {
    let known: HashSet<String> = report.findings.iter().map(|f| f.finding_id.clone()).collect();
    let unknown: Vec<String> = entries.iter().filter(|e| !known.contains(&e.finding_id)).map(|e| e.finding_id.clone()).collect();
    let ctx = MoveContext::of(report);
    let mut stats = std::mem::take(&mut report.stats);
    for finding in report.findings.iter_mut() {
        let Some(entry) = entries.iter().rev().find(|e| e.finding_id == finding.finding_id) else { continue };
        restore_machine(finding, &mut stats);
        let mut machine = machine_conclusion(finding);
        finding.ai_review = entry.text.clone();
        finding.ai_verdict = entry.verdict.clone();
        finding.ai_label = entry.label.clone();
        finding.ai_checked_faces = entry.checked_faces.clone();
        let mut delta: Vec<(String, i64)> = Vec::new();
        finding.ai_outcome = move_by_review(finding, entry, &ctx, &mut stats, &mut delta, "rec_ai_disputed").into();
        relabel_by_ai(finding, entry);
        machine.stats_delta = delta;
        finding.machine = Some(Box::new(machine));
    }
    report.stats = stats;
    let missing: Vec<String> = report
        .findings
        .iter()
        .filter(|f| requires_ai_review(f) && f.ai_review.trim().is_empty())
        .map(|f| f.finding_id.clone())
        .collect();
    sort_findings(&mut report.findings);
    let review_findings = report.findings.iter().filter(|f| f.business_section == "review").count();
    report.stats.insert("review_findings".into(), Value::from(review_findings));
    // Danh sách tính trên trạng thái hiện tại của mọi dòng (kể cả lần áp trước), theo thứ tự báo cáo.
    let outcome = |name: &str| report.findings.iter().filter(|f| f.ai_outcome == name).map(|f| f.finding_id.clone()).collect::<Vec<_>>();
    let (moved, to_omission, to_clean) = (outcome("moved_to_review"), outcome("moved_to_omission"), outcome("moved_to_clean"));
    let reviewed = report.findings.iter().filter(|f| !f.ai_review.is_empty()).count();
    report.stats.insert(
        "ai_review".into(),
        object([
            ("reviewed", Value::from(reviewed)),
            ("moved_to_review", Value::from(moved)),
            ("moved_to_omission", Value::from(to_omission)),
            ("moved_to_clean", Value::from(to_clean)),
            ("missing", Value::from(missing)),
            ("unknown_finding_ids", Value::from(unknown)),
        ]),
    );
}

/// Một kết luận Codex đã qua kiểm hợp lệ (`machine_judge.rs`) cho một `finding_id`.
#[derive(Clone, Debug, Default)]
pub struct MachineAnswer {
    pub finding_id: String,
    /// `agree` | `disagree` | `unsure`, cùng nghĩa như ai-review.json.
    pub verdict: String,
    pub label: String,
    /// Mã List khi `label = list_fragment` (đã kiểm có trong snapshot).
    pub list_code: String,
    pub list_name: String,
    pub checked_faces: Vec<String>,
    pub reason: String,
}

/// Gắn phán đoán Codex vào dòng **chỉ để tham khảo** (người dùng chốt 2026-10-12: AI kiểm chứng quyết mục,
/// Codex không tự chuyển mục, không đổi nhãn `Phân loại`). Ý kiến Codex in trong báo cáo khi khác máy để AI
/// kiểm chứng đọc như ý kiến thứ hai; mục và số liệu giữ nguyên kết luận heuristic.
pub fn apply_machine_judge(report: &mut Report, answers: &[MachineAnswer], model: &str) {
    for finding in report.findings.iter_mut() {
        let Some(answer) = answers.iter().rev().find(|a| a.finding_id == finding.finding_id) else { continue };
        let note = MachineJudgeNote {
            model: model.to_string(),
            verdict: answer.verdict.clone(),
            label: answer.label.clone(),
            checked_faces: answer.checked_faces.clone(),
            reason: answer.reason.clone(),
            outcome: String::new(),
            heuristic_code: finding.code.clone(),
            heuristic_section: finding.business_section.clone(),
            heuristic_level: finding.level.clone(),
            heuristic_label: or_empty(finding.hint.get("code")),
        };
        finding.machine_judge = Some(Box::new(note));
    }
}

/// Dòng tổng hợp cuối ① / ④ / ⑤ (số Đồng ý / Không đồng ý / Không chắc trên toàn báo cáo).
fn ai_summary(report: &Report, lang: Lang, code: &str) -> Option<String> {
    // Dòng AI chuyển sang ① (từ ② hoặc từ ⑤) đã có kết luận riêng: đếm tách, không lẫn vào Đồng ý /
    // Không đồng ý của ①. Ở ⑤, dòng đã chuyển ① vẫn tính vào số kết luận AI của ⑤.
    let promoted_from = |codes: &[&str]| {
        report.findings.iter().filter(|f| f.code == code && f.ai_outcome == "moved_to_omission" && codes.contains(&machine_code(f))).count()
    };
    let (promoted, promoted_clean) = if code == "not_on_flyer" { (promoted_from(&["uncertain_match"]), promoted_from(&CLEAN_CODES)) } else { (0, 0) };
    let rows: Vec<&Finding> = report
        .findings
        .iter()
        // Theo mã máy: dòng ① AI chuyển ② / ⑤ vẫn tính ở ①; dòng AI chuyển từ ②/⑤ sang ① đếm riêng ở trên.
        .filter(|f| machine_code(f) == code)
        .collect();
    let reviewed: Vec<&&Finding> = rows.iter().filter(|f| !f.ai_review.is_empty()).collect();
    if reviewed.is_empty() && promoted == 0 && promoted_clean == 0 {
        return None;
    }
    let count = |verdict: &str| reviewed.iter().filter(|f| f.ai_verdict == verdict).count();
    let (agree, disagree, unsure) = (count("agree"), count("disagree"), count("unsure"));
    let moved = rows.iter().filter(|f| f.business_section == "review").count();
    let moved_to_omission = rows.iter().filter(|f| f.ai_outcome == "moved_to_omission").count();
    let moved_to_clean = rows.iter().filter(|f| f.ai_outcome == "moved_to_clean").count();
    let (title, extra) = if code == "not_on_flyer" {
        ("ai_summary_omission", String::new())
    } else if code == "matched_on_flyer" {
        ("ai_summary_clean", String::new())
    } else {
        let real = reviewed.iter().filter(|f| f.ai_label == "unknown_product" && f.ai_verdict != "unsure").count();
        ("ai_summary_erroneous", format!(" · {} {real}", lang.l("ai_real_products")))
    };
    let mut line = format!(
        "**{}:** {} {agree} · {} {disagree} · {} {unsure}{extra}",
        lang.l(title),
        lang.l("ai_agree"),
        lang.l("ai_disagree"),
        lang.l("ai_unsure")
    );
    if moved > 0 {
        line += &format!(" · {}: {moved}", lang.l("ai_moved"));
    }
    if moved_to_omission > 0 {
        line += &format!(" · {}: {moved_to_omission}", lang.l("ai_moved_to_omission"));
    }
    if moved_to_clean > 0 {
        line += &format!(" · {}: {moved_to_clean}", lang.l("ai_moved_to_clean_count"));
    }
    if promoted > 0 {
        line += &format!(" · {}: {promoted}", lang.l("ai_moved_from_review"));
    }
    if promoted_clean > 0 {
        line += &format!(" · {}: {promoted_clean}", lang.l("ai_moved_from_clean"));
    }
    let missing = rows.len() - reviewed.len();
    if missing > 0 {
        line += &format!(" · {}: {missing}", lang.l("ai_missing"));
    }
    Some(line)
}

#[cfg(test)]
mod ai_review_tests {
    use super::*;

    fn finding(id: &str, level: &str, code: &str, section: &str, list_key: Option<&str>, extractor: &str) -> Finding {
        let mut f = Finding::new(level, code, "review");
        f.finding_id = id.into();
        f.business_section = section.into();
        f.list_key = list_key.map(str::to_string);
        f.face = "A".into();
        if !extractor.is_empty() {
            f.evidence = vec![EvidenceRef { extractor: extractor.into(), ..EvidenceRef::new("1017_A.pdf", 1) }];
        }
        f
    }

    fn entry(id: &str, verdict: &str, label: &str) -> AiReviewEntry {
        AiReviewEntry {
            finding_id: id.into(),
            verdict: verdict.into(),
            label: label.into(),
            text: format!("{verdict}/{label}"),
            checked_faces: Vec::new(),
            flyer_prices: Vec::new(),
            flyer_discount_pct: None,
        }
    }

    fn checked(id: &str, verdict: &str, label: &str, faces: &[&str]) -> AiReviewEntry {
        AiReviewEntry { checked_faces: faces.iter().map(|f| f.to_string()).collect(), ..entry(id, verdict, label) }
    }

    /// Dòng ⑤ máy khớp `7PF とまと` vào khối xuất xứ + giá của ô ブロッコリー trên mặt B.
    fn clean_row(id: &str, code: &str, face: &str, proof: &str) -> Finding {
        let mut f = finding(id, "GREEN", code, "clean", Some("0189-00"), "");
        f.message = code.into();
        f.face = face.into();
        f.product_name = Some("7PF とまと".into());
        f.evidence = vec![EvidenceRef {
            bbox: Some([100.0, 100.0, 220.0, 160.0]),
            extracted_value: "熊本県などの国内産".into(),
            extractor: if code == "matched_on_flyer" { "name-axis-match" } else { "name-axis-match-other-face" }.into(),
            source_kind: "proof".into(),
            document_sha256: format!("sha-{proof}"),
            ..EvidenceRef::new(proof, 1)
        }];
        f
    }

    /// Báo cáo gộp A+B có một dòng ⑤ nghi khớp nhầm (C-TOMATO) và một dòng ⑤ đúng (C-BROC).
    fn combined_clean_report() -> Report {
        let mut stats = Stats::new();
        for (key, value) in [("found", 10), ("missing", 1), ("listing_omissions", 1)] {
            stats.insert(key.into(), Value::from(value));
        }
        stats.insert(
            "combined_faces".into(),
            serde_json::json!([
                {"face": "A", "proof_file": "1099_A.pdf", "proof_sha256": "sha-A", "pages_checked": [1]},
                {"face": "B", "proof_file": "1099_B.pdf", "proof_sha256": "sha-B", "pages_checked": [1]}
            ]),
        );
        let mut broccoli = clean_row("C-BROC", "matched_on_flyer", "B", "1099_B.pdf");
        broccoli.list_key = Some("0065-00".into());
        Report {
            edition: Edition::new("1099", "A+B", "日常型版"),
            language: "vi".into(),
            findings: vec![
                finding("O-1", "ORANGE", "not_on_flyer", "listing_omission", Some("0006-00"), "coverage"),
                clean_row("C-TOMATO", "matched_on_flyer", "B", "1099_B.pdf"),
                broccoli,
            ],
            stats,
            validation_errors: Vec::new(),
            run_status: "COMPLETE".into(),
            inventory: None,
            price_notes: Vec::new(),
        }
    }

    fn state(r: &Report, id: &str) -> (String, String, String) {
        let f = get(r, id);
        (f.code.clone(), f.level.clone(), f.business_section.clone())
    }

    fn green(code: &str) -> (String, String, String) {
        (code.into(), "GREEN".into(), "clean".into())
    }

    fn yellow(code: &str) -> (String, String, String) {
        (code.into(), "YELLOW".into(), "review".into())
    }

    fn orange() -> (String, String, String) {
        ("not_on_flyer".into(), "ORANGE".into(), "listing_omission".into())
    }

    /// ⑤ → ①: AI không đồng ý, `not_on_flyer`, đã tìm đủ A và B. Đồng bộ mã/mục/màu/khuyến nghị, số liệu,
    /// giữ finding_id, mã List, bằng chứng cũ, câu AI; thêm coverage của mọi mặt.
    #[test]
    fn clean_row_absent_on_every_face_moves_to_omission() {
        let mut r = combined_clean_report();
        apply_ai_review(&mut r, &[checked("C-TOMATO", "disagree", "not_on_flyer", &["A", "B"]), entry("C-BROC", "agree", "")]);
        let f = get(&r, "C-TOMATO");
        assert_eq!(state(&r, "C-TOMATO"), orange());
        assert_eq!((f.message.as_str(), f.recommendation.as_str(), f.face.as_str()), ("missing_both_faces", "rec_add_missing", "A, B"));
        assert_eq!((f.list_key.as_deref(), f.ai_review.as_str()), (Some("0189-00"), "disagree/not_on_flyer"));
        assert_eq!(f.ai_checked_faces, vec!["A", "B"]);
        assert!(f.needs_human);
        let coverage: Vec<&str> = f.evidence.iter().filter(|e| e.extractor == "coverage").map(|e| e.source_file.as_str()).collect();
        assert_eq!(coverage, vec!["1099_A.pdf", "1099_B.pdf"]);
        assert!(f.evidence.iter().any(|e| e.extractor == "name-axis-match" && e.extracted_value == "熊本県などの国内産"), "giữ bằng chứng cũ");
        assert!(validate(std::slice::from_ref(f), &HashMap::new()).is_empty());
        assert_eq!((count(&r, "found"), count(&r, "missing"), count(&r, "listing_omissions")), (9, 2, 2));
        assert_eq!(r.stats["ai_review"]["moved_to_omission"], serde_json::json!(["C-TOMATO"]));
        assert_eq!(r.stats["ai_review"]["moved_to_review"], serde_json::json!([]));
        assert_eq!(state(&r, "C-BROC"), green("matched_on_flyer"));
        // Báo cáo: dòng nằm trong ①, ghi rõ các mặt đã kiểm; dòng tổng hợp ① và ⑤ đếm việc chuyển.
        let text = render_text(&r);
        let omission = text.split("## ").find(|s| s.starts_with(Lang::of("vi").l("section_omission"))).unwrap();
        assert!(omission.contains("C-TOMATO") && omission.contains("Mặt AI đã tìm: A, B"), "{omission}");
        assert!(omission.contains("Ô máy đã khớp (AI bác bỏ)"), "{omission}");
        let summary = ai_summary(&r, Lang::of("vi"), "not_on_flyer").unwrap();
        assert!(summary.contains("AI chuyển từ ⑤ sang (khớp nhầm ô, không có trên mọi mặt): 1"), "{summary}");
        assert!(!summary.contains("AI chuyển từ ②"), "{summary}");
        let clean = ai_summary(&r, Lang::of("vi"), "matched_on_flyer").unwrap();
        assert!(clean.contains("Đồng ý 1 · Không đồng ý 1") && clean.contains("chuyển sang ① (không có trên mọi mặt): 1"), "{clean}");
    }

    fn empty_doc(path: &str) -> std::sync::Arc<ProofDocument> {
        std::sync::Arc::new(ProofDocument {
            path: path.into(),
            edition: None,
            pages: Vec::new(),
            backend: "odl".into(),
            odl: std::sync::Arc::new(crate::odl::OdlDocument { path: String::new(), sha256: String::new(), pages: Vec::new(), render_dpi: None }),
            odl_json_path: std::path::PathBuf::new(),
            document_sha256: format!("sha-{path}"),
            glyph_remap: Value::Null,
        })
    }

    /// Dòng "chỉ còn 1 cửa hàng" của một mặt: `on_face` = mặt này có ô của mã trên tờ rơi.
    fn scope_row(face: &str, on_face: bool) -> Finding {
        let mut f = finding("R-SWEETS", "YELLOW", "store_scope_review", "review", Some("0150-00"), "list-parser");
        f.list_uid = Some("6510/0150-00".into());
        f.face = if on_face { face.into() } else { NO_FACE.into() };
        if on_face {
            f.evidence.push(EvidenceRef { source_kind: "proof".into(), bbox: Some([1.0, 1.0, 9.0, 9.0]), ..EvidenceRef::new(format!("1107_{face}.pdf"), 1) });
        }
        f
    }

    fn face_report(face: &str, on_face: bool) -> (Report, std::sync::Arc<ProofDocument>) {
        let report = Report {
            edition: Edition::new("1107", face, "日常型版"),
            language: "ja".into(),
            findings: vec![scope_row(face, on_face)],
            stats: Stats::new(),
            validation_errors: Vec::new(),
            run_status: "COMPLETE".into(),
            inventory: None,
            price_notes: Vec::new(),
        };
        (report, empty_doc(&format!("1107_{face}.pdf")))
    }

    /// 2026-10-06: mục ④b Ô chưa hoàn thiện (¥000 / ô trống) bỏ khỏi nghiệp vụ — báo cáo không còn tiêu đề ④b và
    /// bảng đếm không còn hàng của nó, ở cả hai ngôn ngữ.
    #[test]
    fn incomplete_cell_section_is_gone() {
        let mut r = combined_clean_report();
        r.stats.insert("incomplete_cells".into(), Value::from(38));
        for lang in ["vi", "ja"] {
            r.language = lang.into();
            let text = render_text(&r);
            let l = Lang::of(lang);
            assert!(!text.contains(l.l("section_incomplete")), "{lang}: còn tiêu đề ④b");
            assert!(!text.contains(l.l("cnt_incomplete")), "{lang}: còn hàng ④b trong bảng đếm");
            assert!(text.contains(l.l("section_review")) && text.contains(l.l("section_erroneous")), "{lang}: các mục khác vẫn còn");
        }
    }

    /// 2026-10-06: 0150-00 (1107 日常型版) không có ô trên mặt nào nhưng cột 面 ghi "A" (mặt đang xử lý).
    /// Cột 面 của dòng "chỉ còn 1 cửa hàng" phải là các mặt có ô trên tờ rơi, "—" khi không mặt nào có.
    #[test]
    fn store_scope_row_face_follows_flyer_evidence() {
        for ((on_a, on_b), expected) in [((false, false), NO_FACE), ((false, true), "B"), ((true, false), "A"), ((true, true), "A, B")] {
            let mut faces = vec![face_report("A", on_a), face_report("B", on_b)];
            let combined = combine_reports(&mut faces, "ja", None).unwrap();
            let rows: Vec<&Finding> = combined.findings.iter().filter(|f| f.code == "store_scope_review").collect();
            assert_eq!(rows.len(), 1, "gộp còn một dòng");
            assert_eq!(rows[0].face, expected, "A={on_a} B={on_b}");
        }
    }

    /// Dòng ① không có giá trong List (giá trống, `price_label` không có 円).
    fn campaign_row(id: &str, key: &str, name: &str, price_label: &str) -> Finding {
        let mut f = finding(id, "ORANGE", "not_on_flyer", "listing_omission", Some(key), "coverage");
        f.message = "missing_both_faces".into();
        f.face = "A, B".into();
        f.product_name = Some(name.into());
        f.price_label = price_label.into();
        f.needs_human = true;
        f
    }

    /// 2026-10-06: 企画 tặng điểm / giảm giá không có giá (0061-01 お米 ポイント15倍, 0178-00 加工肉 ポ イント15倍,
    /// 0144-00 レジにて 20%引) — AI thấy có trên tờ rơi → ⑤ thay vì ②. Dòng có giá hoặc không có chữ 企画 → vẫn ②.
    #[test]
    fn campaign_row_found_on_flyer_moves_to_clean() {
        let mut r = combined_clean_report();
        for (key, value) in [("missing", 5), ("listing_omissions", 5)] {
            r.stats.insert(key.into(), Value::from(value));
        }
        let missing_price = "giá chính thức chưa đầy đủ";
        r.findings.push(campaign_row("O-RICE", "0061-01", "お米 ポイント15倍", missing_price));
        r.findings.push(campaign_row("O-HAM", "0178-00", "ハム、ウインナー、ベーコンなどの 加工肉 ポ イント15倍", missing_price));
        r.findings.push(campaign_row("O-BEEF", "0144-00", "黒毛和牛ステーキ用・ブロック各種", "レジにて 20%引"));
        r.findings.push(campaign_row("O-NEWRICE", "0060-00", "8年産新米 銘柄未定", missing_price));
        r.findings.push(campaign_row("O-PRICED", "0006-00", "大葉香る!五目天重 ポイント15倍", "1パック 399円 (税込：430円)"));
        let ids = ["O-RICE", "O-HAM", "O-BEEF", "O-NEWRICE", "O-PRICED"];
        let entries: Vec<AiReviewEntry> = ids.iter().map(|id| entry(id, "disagree", "on_flyer")).collect();
        for _ in 0..2 {
            // Áp hai lần: số liệu luôn tính lại từ kết luận máy.
            apply_ai_review(&mut r, &entries);
            for id in ["O-RICE", "O-HAM", "O-BEEF"] {
                assert_eq!(state(&r, id), green("matched_on_flyer"), "{id}");
                let f = get(&r, id);
                assert_eq!((f.message.as_str(), f.recommendation.as_str(), f.needs_human, f.ai_outcome.as_str()), ("matched_on_flyer", "", false, "moved_to_clean"));
                assert!(validate(std::slice::from_ref(f), &HashMap::new()).is_empty(), "{id}");
            }
            assert_eq!(state(&r, "O-NEWRICE"), yellow("not_on_flyer"));
            assert_eq!(state(&r, "O-PRICED"), yellow("not_on_flyer"));
            assert_eq!((count(&r, "found"), count(&r, "missing"), count(&r, "listing_omissions")), (13, 0, 0));
            assert_eq!(r.stats["ai_review"]["moved_to_clean"], serde_json::json!(["O-RICE", "O-BEEF", "O-HAM"]));
            assert_eq!(r.stats["ai_review"]["moved_to_review"], serde_json::json!(["O-PRICED", "O-NEWRICE"]));
        }
        let text = render_text(&r);
        let clean = text.split("## ").find(|s| s.starts_with(Lang::of("vi").l("section_clean"))).unwrap();
        assert!(clean.contains("O-RICE") && clean.contains(Lang::of("vi").l("ai_moved_to_clean_note")), "{clean}");
        // `agree` / `unsure` / thiếu nhãn on_flyer → giữ ①.
        apply_ai_review(&mut r, &[entry("O-RICE", "agree", ""), entry("O-HAM", "unsure", "on_flyer"), entry("O-BEEF", "disagree", "")]);
        assert_eq!(state(&r, "O-RICE"), orange());
        assert_eq!(state(&r, "O-HAM"), orange());
        assert_eq!(state(&r, "O-BEEF"), yellow("not_on_flyer"));
    }

    /// Codex chỉ tham khảo (2026-10-12): `on_flyer` cho dòng 企画 không có giá không chuyển ⑤; AI kiểm chứng
    /// `disagree` + `on_flyer` mới chuyển.
    #[test]
    fn machine_judge_campaign_answer_is_reference_only() {
        let mut r = combined_clean_report();
        r.findings.push(campaign_row("O-RICE", "0061-01", "お米 ポイント15倍", "giá chính thức chưa đầy đủ"));
        let answer = MachineAnswer { finding_id: "O-RICE".into(), verdict: "disagree".into(), label: "on_flyer".into(), ..Default::default() };
        apply_machine_judge(&mut r, &[answer], "gpt-6.1-sol");
        assert_eq!(state(&r, "O-RICE"), orange());
        assert_eq!(get(&r, "O-RICE").machine_judge.as_ref().unwrap().outcome, "");
        assert_eq!((count(&r, "found"), count(&r, "missing")), (10, 1));
        apply_ai_review(&mut r, &[entry("O-RICE", "disagree", "on_flyer")]);
        assert_eq!(state(&r, "O-RICE"), green("matched_on_flyer"));
        assert_eq!((count(&r, "found"), count(&r, "missing")), (11, 0));
    }

    /// Chưa xác nhận vắng mặt trên mọi mặt, `wrong_match`, `price_mismatch` → ②; `unsure` → giữ ⑤.
    #[test]
    fn clean_row_without_full_absence_stays_out_of_omission() {
        for review in [
            checked("C-TOMATO", "disagree", "not_on_flyer", &["B"]),
            entry("C-TOMATO", "disagree", "not_on_flyer"),
            checked("C-TOMATO", "disagree", "wrong_match", &["A", "B"]),
            checked("C-TOMATO", "disagree", "price_mismatch", &["A", "B"]),
        ] {
            let mut r = combined_clean_report();
            apply_ai_review(&mut r, &[review.clone()]);
            assert_eq!(state(&r, "C-TOMATO"), yellow("matched_on_flyer"), "{review:?}");
            assert_eq!(get(&r, "C-TOMATO").recommendation, "rec_ai_disputed");
            assert_eq!((count(&r, "found"), count(&r, "missing"), count(&r, "listing_omissions")), (9, 1, 1), "{review:?}");
            assert_eq!(r.stats["ai_review"]["moved_to_review"], serde_json::json!(["C-TOMATO"]));
        }
        let mut r = combined_clean_report();
        apply_ai_review(&mut r, &[checked("C-TOMATO", "unsure", "not_on_flyer", &["A", "B"])]);
        assert_eq!(state(&r, "C-TOMATO"), green("matched_on_flyer"));
        assert_eq!((count(&r, "found"), count(&r, "missing")), (10, 1));
    }

    /// Báo cáo một mặt có mặt kia (`companion_face`): `matched_on_other_face` → ① khi đủ A và B.
    #[test]
    fn other_face_row_moves_with_both_faces_checked() {
        let report = || {
            let mut stats = Stats::new();
            for (key, value) in [("found", 5), ("found_on_other_face", 1), ("missing", 0), ("listing_omissions", 0)] {
                stats.insert(key.into(), Value::from(value));
            }
            for (key, value) in [("proof_file", "1099_A.pdf"), ("proof_sha256", "sha-A"), ("companion_face", "B"), ("companion_proof", "1099_B.pdf")] {
                stats.insert(key.into(), Value::from(value));
            }
            stats.insert("pages_checked".into(), serde_json::json!([1]));
            Report {
                edition: Edition::new("1099", "A", "日常型版"),
                language: "ja".into(),
                findings: vec![clean_row("C-TOMATO", "matched_on_other_face", "B", "1099_B.pdf")],
                stats,
                validation_errors: Vec::new(),
                run_status: "COMPLETE".into(),
                inventory: None,
                price_notes: Vec::new(),
            }
        };
        let mut r = report();
        apply_ai_review(&mut r, &[checked("C-TOMATO", "disagree", "not_on_flyer", &["ａ", "B"])]);
        assert_eq!(state(&r, "C-TOMATO"), orange());
        assert_eq!((get(&r, "C-TOMATO").message.as_str(), get(&r, "C-TOMATO").face.as_str()), ("missing_both_faces", "A, B"));
        assert_eq!((count(&r, "found"), count(&r, "found_on_other_face"), count(&r, "missing"), count(&r, "listing_omissions")), (5, 0, 1, 1));
        assert!(get(&r, "C-TOMATO").evidence.iter().any(|e| e.extractor == "coverage" && e.source_file == "1099_A.pdf"));
        let mut r = report();
        apply_ai_review(&mut r, &[checked("C-TOMATO", "disagree", "not_on_flyer", &["A"])]);
        assert_eq!(state(&r, "C-TOMATO"), yellow("matched_on_other_face"));
        assert_eq!((count(&r, "found_on_other_face"), count(&r, "missing")), (0, 0));
    }

    /// Báo cáo một mặt không có mặt kia: đủ mặt A là đủ; thông điệp một mặt.
    #[test]
    fn single_face_clean_row_uses_single_face_message() {
        let mut r = combined_clean_report();
        r.edition = Edition::new("1099", "A", "日常型版");
        r.stats.remove("combined_faces");
        r.stats.insert("proof_file".into(), Value::from("1099_A.pdf"));
        r.stats.insert("pages_checked".into(), serde_json::json!([1, 2]));
        apply_ai_review(&mut r, &[checked("C-TOMATO", "disagree", "not_on_flyer", &["A"])]);
        let f = get(&r, "C-TOMATO");
        assert_eq!((f.message.as_str(), f.face.as_str()), ("missing", "A"));
        let coverage: Vec<&EvidenceRef> = f.evidence.iter().filter(|e| e.extractor == "coverage").collect();
        assert_eq!(coverage.len(), 1);
        assert_eq!(coverage[0].extracted_value, "đã quét toàn bộ trang: 1, 2");
    }

    /// ② → ①: `checked_faces` có ghi thì phải đủ mọi mặt của job.
    #[test]
    fn review_row_with_partial_faces_stays_in_review() {
        let mut r = report();
        apply_ai_review(&mut r, &[checked("R-TOMATO", "disagree", "not_on_flyer", &["A"])]);
        assert_eq!(state(&r, "R-TOMATO"), yellow("uncertain_match"));
        assert_eq!((count(&r, "missing"), count(&r, "listing_omissions")), (1, 1));
        apply_ai_review(&mut r, &[checked("R-TOMATO", "disagree", "not_on_flyer", &["A", "B"])]);
        assert_eq!(state(&r, "R-TOMATO"), orange());
        assert_eq!((count(&r, "missing"), count(&r, "listing_omissions")), (2, 2));
    }

    /// Áp review lặp lại (cùng file, file sửa kết luận) không làm lệch số liệu.
    #[test]
    fn repeated_review_keeps_stats_stable() {
        let entries = [
            checked("C-TOMATO", "disagree", "not_on_flyer", &["A", "B"]),
            entry("C-BROC", "agree", ""),
            entry("O-1", "disagree", "on_flyer"),
        ];
        let mut once = combined_clean_report();
        apply_ai_review(&mut once, &entries);
        let mut twice = combined_clean_report();
        apply_ai_review(&mut twice, &entries);
        apply_ai_review(&mut twice, &entries);
        apply_ai_review(&mut twice, &entries[..1]);
        assert_eq!(render_json(&once), render_json(&twice));
        assert_eq!((count(&twice, "found"), count(&twice, "missing"), count(&twice, "listing_omissions")), (9, 1, 1));
        assert_eq!(twice.stats["ai_review"]["moved_to_omission"], serde_json::json!(["C-TOMATO"]));
        assert_eq!(twice.stats["ai_review"]["moved_to_review"], serde_json::json!(["O-1"]));
        // File AI sửa lại kết luận: dòng quay về kết luận máy rồi áp kết luận mới.
        apply_ai_review(&mut twice, &[entry("C-TOMATO", "agree", ""), entry("O-1", "agree", "")]);
        assert_eq!(state(&twice, "C-TOMATO"), green("matched_on_flyer"));
        assert_eq!(state(&twice, "O-1"), orange());
        assert_eq!(get(&twice, "C-TOMATO").evidence.len(), 1);
        assert_eq!((count(&twice, "found"), count(&twice, "missing"), count(&twice, "listing_omissions")), (10, 1, 1));
        assert_eq!(twice.stats["ai_review"]["moved_to_omission"], serde_json::json!([]));
        // ② → ① cũng không cộng hai lần.
        let mut r = report();
        for _ in 0..3 {
            apply_ai_review(&mut r, &[entry("R-TOMATO", "disagree", "not_on_flyer")]);
        }
        assert_eq!((count(&r, "missing"), count(&r, "listing_omissions")), (2, 2));
    }

    #[test]
    fn checked_faces_parse_array_or_text() {
        assert_eq!(parse_faces(Some(&serde_json::json!(["a", " Ｂ ", "A"]))), vec!["A", "B"]);
        assert_eq!(parse_faces(Some(&Value::from("A+B"))), vec!["A", "B"]);
        assert_eq!(parse_faces(Some(&Value::from("A, B"))), vec!["A", "B"]);
        assert!(parse_faces(None).is_empty());
    }

    /// Báo cáo gộp A+B: một dòng ① (0006-00) và các dòng ② giống bộ 1017 毎日来店型版.
    fn report() -> Report {
        let mut stats = Stats::new();
        stats.insert("missing".into(), Value::from(1));
        stats.insert("listing_omissions".into(), Value::from(1));
        Report {
            edition: Edition::new("1017", "A+B", "毎日来店型版"),
            language: "ja".into(),
            findings: vec![
                finding("O-1", "ORANGE", "not_on_flyer", "listing_omission", Some("0006-00"), "coverage"),
                finding("R-TOMATO", "YELLOW", "uncertain_match", "review", Some("0210-00"), "spatial-fuzzy-match"),
                finding("R-PET", "YELLOW", "uncertain_match", "review", Some("0003-00"), "spatial-fuzzy-match"),
                finding("R-CHICKEN", "YELLOW", "uncertain_match", "review", Some("0271-00"), "fuzzy-match"),
                // ② phía tờ rơi (không phải dòng List giữ vì giá).
                finding("R-FLYER", "YELLOW", "uncertain_match", "review", Some("0300-00"), "flyer-product"),
                // ② không có mã List.
                finding("R-NOCODE", "YELLOW", "uncertain_match", "review", None, "spatial-fuzzy-match"),
            ],
            stats,
            validation_errors: Vec::new(),
            run_status: "COMPLETE".into(),
            inventory: None,
            price_notes: Vec::new(),
        }
    }

    fn get<'a>(r: &'a Report, id: &str) -> &'a Finding {
        r.findings.iter().find(|f| f.finding_id == id).unwrap()
    }

    fn count(r: &Report, key: &str) -> i64 {
        r.stats.get(key).and_then(Value::as_i64).unwrap()
    }

    #[test]
    fn audit_requires_list_side_uncertainty_in_any_language() {
        let mut r = report();
        let tomato = r.findings.iter_mut().find(|f| f.finding_id == "R-TOMATO").unwrap();
        tomato.evidence[0].extracted_value = "売価 [98, 105] が見つかりません; 商品名一致: とまと箱".into();
        r.findings.push(finding("E-SCOPE", "RED", "not_applicable_to_job", "erroneous_listing", Some("0100-00"), "flyer-product"));
        r.findings.push(finding("E-STORES", "RED", "outside_flyer_stores", "outside_flyer_stores", Some("0200-00"), "flyer-product"));
        apply_ai_review(&mut r, &[entry("O-1", "agree", "")]);
        let missing = r.stats["ai_review"]["missing"].as_array().unwrap();
        for id in ["R-TOMATO", "R-PET", "R-CHICKEN", "E-SCOPE", "E-STORES"] {
            assert!(missing.contains(&Value::from(id)), "{id} must be reviewed");
        }
        assert_eq!(missing.len(), 5, "unrelated reverse findings must keep their existing policy");
        assert_eq!(get(&r, "R-TOMATO").business_section, "review", "no automatic verdict");
        assert_eq!(count(&r, "listing_omissions"), 1);

        let entries: Vec<AiReviewEntry> = ["R-TOMATO", "R-PET", "R-CHICKEN", "E-SCOPE", "E-STORES"]
            .iter().map(|id| entry(id, "unsure", "")).collect();
        apply_ai_review(&mut r, &entries);
        assert_eq!(r.stats["ai_review"]["missing"], serde_json::json!([]));
        assert_eq!(get(&r, "R-TOMATO").business_section, "review");
    }

    #[test]
    fn name_mismatch_moves_list_side_review_row_to_omission() {
        let mut r = report();
        apply_ai_review(&mut r, &[entry("R-TOMATO", "disagree", "not_on_flyer")]);
        let f = get(&r, "R-TOMATO");
        assert_eq!((f.code.as_str(), f.level.as_str(), f.business_section.as_str()), ("not_on_flyer", "ORANGE", "listing_omission"));
        assert_eq!(f.message, "missing_both_faces");
        assert_eq!(f.face, "A, B");
        assert_eq!(f.recommendation, "rec_add_missing");
        assert_eq!(f.ai_review, "disagree/not_on_flyer");
        assert_eq!((count(&r, "missing"), count(&r, "listing_omissions")), (2, 2));
        assert_eq!(count(&r, "review_findings"), 4);
        let audit = r.stats.get("ai_review").unwrap();
        assert_eq!(audit["moved_to_omission"], serde_json::json!(["R-TOMATO"]));
        assert_eq!(audit["moved_to_review"], serde_json::json!([]));
        // Dòng chuyển sang ① đứng trong mục ①, trước ②.
        let order: Vec<&str> = r.findings.iter().map(|f| f.finding_id.as_str()).collect();
        assert!(order.iter().position(|id| *id == "R-TOMATO") < order.iter().position(|id| *id == "R-PET"));
    }

    #[test]
    fn other_review_conclusions_stay_in_review() {
        let mut r = report();
        apply_ai_review(
            &mut r,
            &[
                // Ô chờ / ngày trùng kênh khác nhưng AI không chắc → giữ ②.
                entry("R-TOMATO", "unsure", "not_on_flyer"),
                // Cùng tên, chỉ khác giá / không đọc được giá → giữ ②.
                entry("R-PET", "unsure", ""),
                entry("R-CHICKEN", "agree", ""),
                // Nhãn đúng nhưng không phải dòng List giữ vì giá, hoặc không có mã → giữ ②.
                entry("R-FLYER", "disagree", "not_on_flyer"),
                entry("R-NOCODE", "disagree", "not_on_flyer"),
            ],
        );
        for id in ["R-TOMATO", "R-PET", "R-CHICKEN", "R-FLYER", "R-NOCODE"] {
            let f = get(&r, id);
            assert_eq!((f.code.as_str(), f.level.as_str(), f.business_section.as_str()), ("uncertain_match", "YELLOW", "review"), "{id}");
        }
        assert_eq!((count(&r, "missing"), count(&r, "listing_omissions")), (1, 1));
        assert_eq!(count(&r, "review_findings"), 5);
        assert_eq!(r.stats["ai_review"]["moved_to_omission"], serde_json::json!([]));
    }

    #[test]
    fn omission_disputed_as_on_flyer_still_moves_to_review() {
        let mut r = report();
        apply_ai_review(&mut r, &[entry("O-1", "disagree", "on_flyer")]);
        let f = get(&r, "O-1");
        assert_eq!((f.level.as_str(), f.business_section.as_str()), ("YELLOW", "review"));
        assert_eq!((count(&r, "missing"), count(&r, "listing_omissions")), (0, 0));
        assert_eq!(r.stats["ai_review"]["moved_to_review"], serde_json::json!(["O-1"]));
    }

    #[test]
    fn single_face_report_uses_single_face_message() {
        let mut r = report();
        r.edition = Edition::new("1017", "A", "毎日来店型版");
        apply_ai_review(&mut r, &[entry("R-TOMATO", "disagree", "not_on_flyer")]);
        let f = get(&r, "R-TOMATO");
        assert_eq!((f.message.as_str(), f.face.as_str()), ("missing", "A"));
    }

    #[test]
    fn omission_summary_counts_promoted_rows_separately() {
        let mut r = report();
        apply_ai_review(&mut r, &[entry("O-1", "agree", ""), entry("R-TOMATO", "disagree", "not_on_flyer")]);
        let line = ai_summary(&r, Lang::of("ja"), "not_on_flyer").unwrap();
        assert!(line.contains("同意 1"), "{line}");
        assert!(line.contains("不同意 0"), "{line}");
        assert!(line.contains("AIが②から移動（枠の商品名が不一致）: 1"), "{line}");
    }

    fn codex(id: &str, verdict: &str, label: &str, faces: &[&str]) -> MachineAnswer {
        MachineAnswer {
            finding_id: id.into(),
            verdict: verdict.into(),
            label: label.into(),
            checked_faces: faces.iter().map(|f| f.to_string()).collect(),
            reason: format!("codex {verdict}/{label}"),
            ..Default::default()
        }
    }

    /// Codex chỉ tham khảo (2026-10-12): không chuyển mục, không đổi số liệu; ý kiến khác máy vẫn in kèm ghi chú
    /// "chỉ để tham khảo", dòng đồng ý không in thêm gì. AI kiểm chứng quyết mục.
    #[test]
    fn codex_never_moves_rows() {
        let mut r = combined_clean_report();
        apply_machine_judge(&mut r, &[codex("C-TOMATO", "disagree", "not_on_flyer", &["A", "B"]), codex("C-BROC", "agree", "", &["A", "B"])], "gpt-6-luna");
        assert_eq!(state(&r, "C-TOMATO"), green("matched_on_flyer"));
        assert_eq!((count(&r, "found"), count(&r, "missing"), count(&r, "listing_omissions")), (10, 1, 1));
        let note = get(&r, "C-TOMATO").machine_judge.as_ref().unwrap();
        assert_eq!((note.outcome.as_str(), note.heuristic_code.as_str(), note.heuristic_section.as_str()), ("", "matched_on_flyer", "clean"));
        let text = render_text(&r);
        assert!(text.contains("Máy (Codex) (gpt-6-luna): codex disagree/not_on_flyer"), "{text}");
        assert!(text.contains(Lang::of("vi").l("machine_judge_reference_note")), "{text}");
        assert!(!text.contains("codex agree"), "dòng Codex đồng ý không in thêm");
        // AI kiểm chứng quyết: ⑤ → ① khi xác nhận vắng mặt trên mọi mặt.
        apply_ai_review(&mut r, &[checked("C-TOMATO", "disagree", "not_on_flyer", &["A", "B"]), entry("C-BROC", "agree", ""), entry("O-1", "agree", "")]);
        assert_eq!(state(&r, "C-TOMATO"), orange());
        assert_eq!(get(&r, "C-TOMATO").ai_outcome, "moved_to_omission");
        assert_eq!((count(&r, "found"), count(&r, "missing")), (9, 2));
    }

    /// AI kiểm chứng áp sau Codex, áp lặp không cộng hai lần.
    #[test]
    fn ai_review_on_top_of_codex_is_idempotent() {
        let mut r = combined_clean_report();
        apply_machine_judge(&mut r, &[codex("C-TOMATO", "agree", "", &["A", "B"])], "gpt-6-luna");
        let entries = [checked("C-TOMATO", "disagree", "not_on_flyer", &["A", "B"])];
        apply_ai_review(&mut r, &entries);
        apply_ai_review(&mut r, &entries);
        assert_eq!(state(&r, "C-TOMATO"), orange());
        assert_eq!((count(&r, "found"), count(&r, "missing"), count(&r, "listing_omissions")), (9, 2, 2));
        assert_eq!(r.stats["ai_review"]["moved_to_omission"], serde_json::json!(["C-TOMATO"]));
    }

    fn unlisted_report() -> Report {
        let mut r = report();
        r.stats.insert("not_in_active_list".into(), Value::from(3));
        r.stats.insert("erroneous_listings".into(), Value::from(3));
        for (id, label) in [("E-1", "unknown_product"), ("E-2", "unknown_product"), ("E-3", "notice_text")] {
            let mut f = finding(id, "RED", "not_in_active_list", "erroneous_listing", None, "text-block-inventory");
            f.hint = crate::unlisted_hints::classify_unlisted("x", &[]).as_dict();
            f.hint.insert("code".into(), Value::from(label));
            f.recommendation = format!("rec_hint_{label}");
            r.findings.push(f);
        }
        r
    }

    /// ④: Codex không đổi nhãn (chỉ tham khảo); AI kiểm chứng quyết nhãn Phân loại, kể cả `list_fragment` → giữ ④;
    /// `unsure` giữ nhãn máy; áp lại thì hoàn nhãn máy.
    #[test]
    fn ai_decides_unlisted_labels_and_codex_does_not() {
        let mut r = unlisted_report();
        let fragment = MachineAnswer { list_code: "0006-00".into(), list_name: "牛乳".into(), ..codex("E-2", "disagree", "list_fragment", &[]) };
        apply_machine_judge(&mut r, &[codex("E-1", "disagree", "notice_text", &[]), fragment], "gpt-6-luna");
        assert_eq!(get(&r, "E-1").hint["code"], "unknown_product");
        assert_eq!(get(&r, "E-2").business_section, "erroneous_listing");
        apply_ai_review(
            &mut r,
            &[entry("E-1", "disagree", "notice_text"), entry("E-2", "disagree", "list_fragment"), entry("E-3", "unsure", "dummy_text")],
        );
        let e1 = get(&r, "E-1");
        assert_eq!((e1.business_section.as_str(), e1.recommendation.as_str()), ("erroneous_listing", "rec_hint_notice_text"));
        assert_eq!((e1.hint["code"].as_str(), e1.hint["heuristic_code"].as_str(), e1.hint["source"].as_str()), (Some("notice_text"), Some("unknown_product"), Some("ai_review")));
        let e2 = get(&r, "E-2");
        assert_eq!((e2.level.as_str(), e2.business_section.as_str(), e2.hint["code"].as_str()), ("RED", "erroneous_listing", Some("list_fragment")));
        assert_eq!(get(&r, "E-3").hint["code"], "notice_text");
        assert_eq!((count(&r, "not_in_active_list"), count(&r, "erroneous_listings")), (3, 3));
        assert_eq!(r.stats["ai_review"]["moved_to_review"], serde_json::json!([]));
        // Áp lại với `agree` → nhãn máy trở lại.
        apply_ai_review(&mut r, &[entry("E-1", "agree", ""), entry("E-2", "agree", "")]);
        assert_eq!((get(&r, "E-1").hint["code"].as_str(), get(&r, "E-1").recommendation.as_str()), (Some("unknown_product"), "rec_hint_unknown_product"));
        assert_eq!(get(&r, "E-2").hint["code"], "unknown_product");
        // Không đồng ý mà không chọn nhãn ④ → ② như trước.
        apply_ai_review(&mut r, &[entry("E-1", "disagree", "")]);
        assert_eq!(get(&r, "E-1").business_section, "review");
        assert_eq!((count(&r, "not_in_active_list"), count(&r, "erroneous_listings")), (2, 2));
    }

    fn verified(id: &str, prices: &[i64], pct: Option<f64>) -> AiReviewEntry {
        AiReviewEntry { flyer_prices: prices.to_vec(), flyer_discount_pct: pct, ..entry(id, "disagree", VERIFIED_MATCH) }
    }

    /// Báo cáo có ① (O-1) và ② khớp chưa chắc phía List (R-1) với giá List cần soát.
    fn verify_report(required: Option<PriceRequirement>) -> Report {
        let mut r = combined_clean_report();
        get_mut(&mut r, "O-1").price_required = required.clone();
        let mut row = finding("R-1", "YELLOW", "uncertain_match", "review", Some("0274-00"), "spatial-fuzzy-match");
        row.price_required = required;
        row.recommendation = "rec_check".into();
        r.findings.push(row);
        r
    }

    fn get_mut<'a>(r: &'a mut Report, id: &str) -> &'a mut Finding {
        r.findings.iter_mut().find(|f| f.finding_id == id).unwrap()
    }

    /// `verified_match` + giá AI đọc chứa đủ mọi số tiền List cần soát → ⑤; áp lặp không cộng hai lần.
    #[test]
    fn verified_match_with_list_prices_moves_to_clean() {
        let mut r = verify_report(Some(PriceRequirement { numbers: vec![108, 116, 98, 105], percent: None }));
        let entries = [verified("O-1", &[98, 105, 108, 116, 1000], None), verified("R-1", &[108, 116, 98, 105], None)];
        apply_ai_review(&mut r, &entries);
        apply_ai_review(&mut r, &entries);
        assert_eq!(state(&r, "O-1"), green("matched_on_flyer"));
        assert_eq!(state(&r, "R-1"), green("matched_on_flyer"));
        assert_eq!((count(&r, "found"), count(&r, "missing"), count(&r, "listing_omissions")), (12, 0, 0));
        assert_eq!(r.stats["ai_review"]["moved_to_clean"], serde_json::json!(["O-1", "R-1"]));
        let text = render_text(&r);
        assert!(text.contains(Lang::of("vi").l("ai_verified_clean_note")), "{text}");
        // Áp lại không có kết luận AI → về kết luận máy.
        apply_ai_review(&mut r, &[entry("O-1", "agree", ""), entry("R-1", "agree", "")]);
        assert_eq!(state(&r, "O-1"), orange());
        assert_eq!(state(&r, "R-1"), yellow("uncertain_match"));
        assert_eq!((count(&r, "found"), count(&r, "missing")), (10, 1));
    }

    /// Giá AI đọc thiếu một số tiền List cần soát (vd 複数売価 thiếu một quy cách) hoặc List chưa có giá soát được → ②.
    #[test]
    fn verified_match_without_list_price_stays_in_review() {
        for required in [Some(PriceRequirement { numbers: vec![108, 116, 98, 105], percent: None }), None] {
            let mut r = verify_report(required);
            apply_ai_review(&mut r, &[verified("O-1", &[108, 116], None), verified("R-1", &[108, 116], None)]);
            assert_eq!(state(&r, "O-1"), yellow("not_on_flyer"));
            assert_eq!(state(&r, "R-1"), yellow("uncertain_match"));
            assert_eq!((get(&r, "O-1").recommendation.as_str(), get(&r, "R-1").recommendation.as_str()), ("rec_ai_price_unverified", "rec_ai_price_unverified"));
            assert_eq!((count(&r, "found"), count(&r, "missing")), (10, 0));
            assert_eq!(r.stats["ai_review"]["moved_to_review"], serde_json::json!(["O-1"]));
            assert!(render_text(&r).contains(Lang::of("vi").l("ai_price_unverified_note")));
        }
    }

    /// %引: đúng mức giảm → ⑤, sai mức → ②; `unsure` + `verified_match` giữ nguyên.
    #[test]
    fn verified_match_checks_discount_percent() {
        let mut r = verify_report(Some(PriceRequirement { numbers: Vec::new(), percent: Some(20.0) }));
        apply_ai_review(&mut r, &[verified("R-1", &[], Some(20.0)), verified("O-1", &[20], Some(30.0))]);
        assert_eq!(state(&r, "R-1"), green("matched_on_flyer"));
        assert_eq!(state(&r, "O-1"), yellow("not_on_flyer"));
        let unsure = AiReviewEntry { verdict: "unsure".into(), ..verified("R-1", &[], Some(20.0)) };
        apply_ai_review(&mut r, &[unsure]);
        assert_eq!(state(&r, "R-1"), yellow("uncertain_match"));
    }

    /// ⑤ máy khớp nhầm ô nhưng ô đúng có ở chỗ khác (0081-00 サッポロ一番): `verified_match` giá khớp → giữ ⑤;
    /// giá không khớp → ② (số liệu ⑤ giảm).
    #[test]
    fn verified_match_on_clean_row_keeps_or_reviews() {
        let mut r = combined_clean_report();
        get_mut(&mut r, "C-TOMATO").price_required = Some(PriceRequirement { numbers: vec![398, 429], percent: None });
        apply_ai_review(&mut r, &[verified("C-TOMATO", &[398, 429], None)]);
        assert_eq!(state(&r, "C-TOMATO"), green("matched_on_flyer"));
        assert_eq!((get(&r, "C-TOMATO").ai_outcome.as_str(), count(&r, "found")), ("", 10));
        apply_ai_review(&mut r, &[verified("C-TOMATO", &[1220, 1600], None)]);
        assert_eq!(state(&r, "C-TOMATO"), yellow("matched_on_flyer"));
        assert_eq!((get(&r, "C-TOMATO").recommendation.as_str(), count(&r, "found")), ("rec_ai_price_unverified", 9));
        assert_eq!(r.stats["ai_review"]["moved_to_review"], serde_json::json!(["C-TOMATO"]));
    }

    /// ② phía tờ rơi (chữ tờ rơi gán thử một mã, bằng chứng không phải fuzzy-match) không được vào ⑤.
    #[test]
    fn verified_match_ignored_for_flyer_side_review_rows() {
        let mut r = verify_report(Some(PriceRequirement { numbers: vec![108, 116], percent: None }));
        let mut row = finding("R-FLYER", "YELLOW", "uncertain_match", "review", Some("0999-00"), "odl-text");
        row.price_required = Some(PriceRequirement { numbers: vec![108, 116], percent: None });
        r.findings.push(row);
        apply_ai_review(&mut r, &[verified("R-FLYER", &[108, 116], None)]);
        assert_eq!(state(&r, "R-FLYER"), yellow("uncertain_match"));
        assert_eq!((get(&r, "R-FLYER").ai_outcome.as_str(), count(&r, "found")), ("", 10));
    }

    /// Dòng tổng hợp ①: dòng AI chuyển ⑤ vẫn tính vào kết luận AI của ① và có số đếm riêng.
    #[test]
    fn omission_summary_counts_rows_moved_to_clean() {
        let mut r = verify_report(Some(PriceRequirement { numbers: vec![98, 105], percent: None }));
        apply_ai_review(&mut r, &[verified("O-1", &[98, 105], None)]);
        assert_eq!(state(&r, "O-1"), green("matched_on_flyer"));
        let line = ai_summary(&r, Lang::of("vi"), "not_on_flyer").unwrap();
        assert!(line.contains(&format!("{} 1", Lang::of("vi").l("ai_disagree"))), "{line}");
        assert!(line.contains(&format!("{}: 1", Lang::of("vi").l("ai_moved_to_clean_count"))), "{line}");
    }

    /// Dòng ④ (không phải phía List) không được chuyển ⑤ bằng `verified_match`.
    #[test]
    fn verified_match_ignored_for_other_codes() {
        let mut r = unlisted_report();
        get_mut(&mut r, "E-1").price_required = Some(PriceRequirement { numbers: vec![100, 108], percent: None });
        apply_ai_review(&mut r, &[verified("E-1", &[100, 108], None)]);
        assert_eq!(get(&r, "E-1").business_section, "review", "không phải nhãn ④ → ② như không đồng ý");
        assert_ne!(get(&r, "E-1").code, "matched_on_flyer");
    }

    /// Giá List cần soát: %引, 複数売価, MỘT giá của nhóm ①Ａ/②Ａ đông cửa hàng nhất (2026-10-12), giá thường;
    /// `①店のみ` không ký hiệu chữ, nhóm được chọn không có giá 円, hai nhóm bằng nhau, hoặc thiếu giá → không soát được.
    #[test]
    fn price_requirement_follows_list_price_kind() {
        let base = ListRecord { price_ex: Some(108), price_in: Some(116), ..Default::default() };
        assert_eq!(price_requirement(&base), Some(PriceRequirement { numbers: vec![108, 116], percent: None }));
        let discount = ListRecord { discount_pct: Some(20.0), ..base.clone() };
        assert_eq!(price_requirement(&discount), Some(PriceRequirement { numbers: Vec::new(), percent: Some(20.0) }));
        let multi = ListRecord { multi_prices: vec![(4, 430, 464), (2, 220, 237)], ..base.clone() };
        assert_eq!(price_requirement(&multi).unwrap().numbers, vec![430, 464, 220, 237]);
        let stores = |n: usize| (0..n).map(|i| format!("S{i}")).collect::<Vec<_>>();
        let group = |g: &str, ex: i64, inc: i64, n: usize| crate::models::FlyerGroup { group: g.into(), price_ex: Some(ex), price_in: Some(inc), stores: stores(n), ..Default::default() };
        // 0274-00: 62 cửa hàng ②Ａ 108円, 2 cửa hàng ①Ａ 98円 → chỉ một giá 108/116.
        let groups = ListRecord { flyer_groups: vec![group("②", 108, 116, 62), group("①", 98, 105, 2)], ..base.clone() };
        assert_eq!(price_requirement(&groups).unwrap().numbers, vec![108, 116]);
        // Nhóm được chọn (đông nhất) chưa có giá 円 (vd ②店のみ 20%引) → chưa soát được, không lùi về giá thường.
        let unpriced = crate::models::FlyerGroup { group: "②".into(), stores: stores(62), ..Default::default() };
        let missing_group = ListRecord { flyer_groups: vec![unpriced, group("①", 98, 105, 2)], ..base.clone() };
        assert_eq!(price_requirement(&missing_group), None);
        // Hai nhóm bằng số cửa hàng → không có số tiền để soát.
        let tied = ListRecord { flyer_groups: vec![group("①", 98, 105, 3), group("②", 108, 116, 3)], ..base.clone() };
        assert!(!price_verified(price_requirement(&tied).as_ref(), &verified("X", &[98, 105, 108, 116], None)));
        let bare_group = ListRecord { group_price: Some(serde_json::json!({"group": "①", "ex": 98, "in": 105})), ..base.clone() };
        assert_eq!(price_requirement(&bare_group), None);
        assert_eq!(price_requirement(&ListRecord { price_in: None, ..base }), None);
    }

    #[test]
    fn flyer_prices_and_percent_parse_loosely() {
        let row = serde_json::json!({"flyer_prices": [1000, "¥1,080", "税込¥１，０８０", "abc", 98.0], "flyer_discount_pct": "２０％引"});
        assert_eq!(parse_prices(row.get("flyer_prices")), vec![1000, 1080, 98]);
        assert_eq!(parse_percent(row.get("flyer_discount_pct")), Some(20.0));
        assert_eq!(parse_percent(Some(&serde_json::json!(20))), Some(20.0));
        assert_eq!(parse_prices(None), Vec::<i64>::new());
    }
}

#[cfg(test)]
mod reverse_review_tests {
    use super::*;
    use crate::reconcile::{MatchResult, ReverseMatchResult};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn doc() -> ProofDocument {
        ProofDocument {
            path: "1024_A_日常型版_色校.pdf".into(),
            edition: None,
            pages: vec![crate::flyer::parse::ProofPage {
                page_no: 1,
                width: 600.0,
                height: 800.0,
                text: "彩り ミートパエリア¥599".into(),
                words: Vec::new(),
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

    fn reverse(record: &ListRecord, text: &str) -> crate::reconcile::ReverseRef {
        let mut product = crate::models::FlyerProduct::new(format!("p1-{text}"), "1024_A_日常型版_色校.pdf".into(), 1, [100.0, 100.0, 200.0, 120.0], text.into());
        product.name = text.into();
        let mut item = ReverseMatchResult::new(product);
        item.record = Some(record.clone());
        item.status = "uncertain_match".into();
        Rc::new(RefCell::new(item))
    }

    fn uncertain_rows(findings: &[Finding], uid: &str) -> usize {
        findings.iter().filter(|f| f.code == "uncertain_match" && f.list_uid.as_deref() == Some(uid)).count()
    }

    /// 1024号 0041-01: mã đã có dòng ② phía List; khối 「ミートパエリア¥599」 nghi khớp chiều tờ rơi → List
    /// không thêm dòng ② thứ hai cho cùng mã (báo cáo hai mặt sẽ bị chặn vì một mã có hai kết luận).
    #[test]
    fn reverse_review_skips_code_already_in_list_side_review() {
        let paella = ListRecord::new("0041".into(), 1, "彩りミートパエリア".into());
        let other = ListRecord::new("0042".into(), 0, "海老ピラフ".into());
        let mut required = RequiredList::new(Edition::new("1024", "A", "日常型版"), None);
        required.required = vec![paella.clone(), other.clone()];
        let mut result = ReconcileResult::default();
        result.review.push(Rc::new(RefCell::new(MatchResult::new(paella.clone()))));
        result.reverse_review.push(reverse(&paella, "ミートパエリア¥599"));
        // Mã chưa có kết luận phía List thì dòng ② phía tờ rơi vẫn giữ như cũ.
        result.reverse_review.push(reverse(&other, "ピラフ"));
        let findings = build_findings(&required, &result, &doc());
        assert_eq!(uncertain_rows(&findings, &paella.uid()), 1);
        assert_eq!(uncertain_rows(&findings, &other.uid()), 1);
    }

    /// 1107号 「ワイン」 0035-00 / 0083-00: List trùng tên khác mã → một dòng ② Cần xác nhận (vàng) mỗi nhóm
    /// (người dùng chốt 2026-10-08; trước đó ④ đỏ). Tên phải giống 100% (khác một khoảng trắng, dấu ・ hay chữ
    /// toàn/bán giác là không trùng). Chỉ xét mã áp dụng cho tờ rơi (kể cả mã chỉ còn 1 cửa hàng); mã không bán
    /// ở cửa hàng của tờ rơi không tính.
    #[test]
    fn list_duplicate_names_get_one_section_two_row() {
        let rec = |no: &str, name: &str, page: i64| {
            let mut r = ListRecord::new(no.into(), 0, name.into());
            r.source_file = "1107号YO202609281200.pdf".into();
            r.page_no = page;
            r.page_index = page;
            r.dept_code = "513".into();
            r
        };
        let outcome = |record: ListRecord| crate::filters::FilterOutcome { record, reasons: Vec::new() };
        let mut required = RequiredList::new(Edition::new("1107", "A", "郊外小型版"), None);
        required.required = vec![
            rec("0035", "ワイン", 50),
            rec("0083", "ワイン", 54),
            rec("0090", "ワ イン", 55),
            rec("0100", "海老ピラフ", 60),
            rec("0110", "海老・ピラフ", 62),
            rec("0150", "ビール", 65),
            rec("0160", "アルパカBIB", 66),
            rec("0170", "アルパカＢＩＢ", 67),
        ];
        required.store_scope_review.push(outcome(rec("0120", "海老ピラフ", 70)));
        required.not_for_flyer_stores.push(outcome(rec("0200", "ビール", 80)));
        let findings = build_findings(&required, &ReconcileResult::default(), &doc());
        let rows: Vec<&Finding> = findings.iter().filter(|f| f.code == "list_duplicate_name").collect();
        let keys: Vec<&str> = rows.iter().filter_map(|f| f.list_key.as_deref()).collect();
        assert_eq!(keys, vec!["0035-00 / 0083-00", "0100-00 / 0120-00"]);
        assert!(rows.iter().all(|f| f.business_section == "review" && f.level == "YELLOW" && f.evidence.len() == 2 && f.needs_human));
        // Không còn dòng đỏ ở ④ cho nhóm trùng tên.
        assert!(findings.iter().all(|f| f.code != "list_duplicate_name" || f.business_section != "erroneous_listing"));
        let report = Report {
            edition: Edition::new("1107", "A", "郊外小型版"),
            language: "ja".into(),
            findings: findings.clone(),
            stats: Stats::new(),
            validation_errors: validate(&findings, &HashMap::new()),
            run_status: "COMPLETE".into(),
            inventory: None,
            price_notes: Vec::new(),
        };
        assert!(report.validation_errors.is_empty(), "{:?}", report.validation_errors);
        let text = render_text(&report);
        assert!(text.contains("       - 0083-00 | 1107号YO202609281200.pdf (ページ 54) | "), "{text}");
        assert!(text.contains("商品リストに同じ商品名でリストNo.が異なる行があります"), "{text}");
    }
}

#[cfg(test)]
mod single_store_hint_tests {
    use super::*;

    /// Mã chỉ còn 1 cửa hàng bán (208 久里浜): bản 色校 vẫn ghi cảnh báo nghi lỗi nhập; mã bản 最終/印刷用 đã
    /// chấp nhận theo luật 1 cửa hàng (người dùng chốt 2026-10-19) thì không.
    #[test]
    fn accepted_single_store_codes_have_no_input_error_hint() {
        let mut record = ListRecord::new("0229".into(), 0, "石橋さんの長ねぎ".into());
        record.stores_all = ["201", "208", "210"].iter().map(|s| s.to_string()).collect();
        record.stores_excluded = ["201", "210"].iter().map(|s| s.to_string()).collect();
        let edition = Edition::new("1017", "A", "久里浜版");
        let grid: BTreeMap<String, String> = [("208".to_string(), "久里浜".to_string())].into_iter().collect();
        let mut proof = Finding::new("RED", "not_on_flyer", "listing_omission");
        fill_list_stores(&mut proof, &record, &edition, &grid, &BTreeSet::new(), None);
        assert_eq!(proof.list_single_active_store, "久里浜");
        let mut fin = Finding::new("RED", "not_on_flyer", "listing_omission");
        fill_list_stores(&mut fin, &record, &edition, &grid, &[record.uid()].into_iter().collect(), None);
        assert_eq!(fin.list_single_active_store, "");
        assert_eq!(fin.list_active_stores, vec!["208".to_string()]);
    }

    /// Bản 最終/印刷用 (người dùng chốt 2026-10-23): cột 非実施店 chỉ cửa hàng trong ô 広告実施店 (kể cả mã 5xx), không
    /// ghi tên cửa hàng ngoài ô; chưa đọc được ô thì không liệt kê.
    #[test]
    fn final_stage_lists_only_flyer_box_stores() {
        let mut record = ListRecord::new("0290".into(), 0, "黒毛和牛もも".into());
        record.stores_all = ["202", "222", "251", "505", "508"].iter().map(|s| s.to_string()).collect();
        record.stores_excluded = ["202", "222", "505"].iter().map(|s| s.to_string()).collect();
        record.raw_text = "202\n下板橋\n222\n新座馬場\n251\nかなまち\n505\n洋光台\n508\n桂台".into();
        let edition = Edition::new("1031", "A", "日常型版・かなまち版");
        let grid = BTreeMap::new();
        let box_kanamachi: BTreeSet<String> = ["251".to_string()].into_iter().collect();
        let mut f = Finding::new("ORANGE", "not_on_flyer", "listing_omission");
        fill_list_stores(&mut f, &record, &edition, &grid, &BTreeSet::new(), Some(&box_kanamachi));
        assert!(f.list_excluded_stores.is_empty(), "{:?}", f.list_excluded_stores);
        assert_eq!(f.list_excluded_scope, FLYER_BOX_SCOPE);
        let box_iy3: BTreeSet<String> = ["505", "508", "588"].iter().map(|s| s.to_string()).collect();
        let mut g = Finding::new("ORANGE", "not_on_flyer", "listing_omission");
        fill_list_stores(&mut g, &record, &edition, &grid, &BTreeSet::new(), Some(&box_iy3));
        assert_eq!(g.list_excluded_store_names, vec!["洋光台".to_string()]);
        // Chỉ còn 1 cửa hàng bán là cửa hàng ngoài ô → không ghi tên.
        let mut one = ListRecord::new("0300".into(), 0, "上白糖".into());
        one.stores_all = ["222", "251"].iter().map(|s| s.to_string()).collect();
        one.stores_excluded = ["251"].iter().map(|s| s.to_string()).collect();
        one.raw_text = "222\n新座馬場\n251\nかなまち".into();
        let mut h = Finding::new("ORANGE", "not_on_flyer", "listing_omission");
        fill_list_stores(&mut h, &one, &edition, &grid, &BTreeSet::new(), Some(&box_kanamachi));
        assert_eq!((h.list_single_active_store.as_str(), h.list_excluded_store_names.clone()), ("", vec!["かなまち".to_string()]));
        // Bản 色校 (None): giữ cách cũ, có cảnh báo tên cửa hàng.
        let mut k = Finding::new("ORANGE", "not_on_flyer", "listing_omission");
        fill_list_stores(&mut k, &one, &edition, &grid, &BTreeSet::new(), None);
        assert_eq!(k.list_single_active_store, "新座馬場");
    }
}
