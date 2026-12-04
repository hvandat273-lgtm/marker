//! Mô hình dữ liệu dùng chung cho toàn pipeline (PLAN Stage 0-7), bản Rust của `models.py`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::geometry::BBox;
use crate::pyvalue::object;
use crate::pytime::PyDateTime;

pub fn level_order(level: &str) -> i32 {
    match level {
        "RED" | "ORANGE" => 0,
        "IMAGE" => 1,
        "YELLOW" => 2,
        "GREEN" => 3,
        _ => 9,
    }
}

pub fn level_icon(level: &str) -> &'static str {
    match level {
        "RED" => "🔴",
        "ORANGE" => "🟠",
        "IMAGE" => "🖼️",
        "YELLOW" => "🟡",
        "GREEN" => "🟢",
        _ => "",
    }
}

pub fn bbox_value(bbox: &Option<BBox>) -> Value {
    match bbox {
        Some(b) => Value::from(b.to_vec()),
        None => Value::Null,
    }
}

/// Stage 0 — một file đầu vào đã được nhận diện bằng magic bytes.
#[derive(Clone, Debug)]
pub struct RawSource {
    pub path: String,
    pub kind: String,
    pub magic: String,
    pub sha256: String,
    pub size: u64,
    pub page_count: Option<usize>,
}

impl RawSource {
    pub fn name(&self) -> String {
        file_name(&self.path)
    }
}

pub fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Cửa hàng đã loại khỏi nghiệp vụ (利用者確定 2026-09-30: 233, 340; 2026-10-22 xóa vĩnh viễn: 201 勝田台,
/// 209 石神井, 302 立石, 312 新宿富久): bỏ khỏi lưới List ngay khi dựng bản ghi nên không xuất hiện trong
/// bất kỳ danh sách cửa hàng nào (thực hiện, không thực hiện, tên cửa hàng, khung 広告実施店, kho sản phẩm).
pub const REMOVED_STORES: [&str; 6] = ["233", "340", "201", "209", "302", "312"];

/// Tên in trên lưới của các cửa hàng xóa ngày 2026-10-22. Lưới List không còn các mã này, nhưng ô
/// 広告実施店 trên tờ rơi có thể vẫn in tên: dùng bảng này để ghép tên đó về mã rồi bỏ đi, không để
/// nó thành "tên chưa ghép được".
pub const REMOVED_STORE_NAMES: [(&str, &str); 4] = [("201", "勝田台"), ("209", "石神井"), ("302", "立石"), ("312", "新宿富久")];

pub fn is_removed_store(code: &str) -> bool {
    REMOVED_STORES.contains(&code)
}

/// Cửa hàng không bán hàng của một DPT (利用者確定 2026-10-07): (DPT, mã cửa hàng). DPT 513 酒 không đưa
/// lên 習志野台 (203): dòng List của DPT đó coi cửa hàng như bị tô xám trên lưới, kể cả khi List quên tô.
pub const DEPT_EXCLUDED_STORES: [(&str, &str); 1] = [("513", "203")];

/// Đọc List thô (người dùng chốt 2026-10-27, R26 của `PLAN-danh-sach-dang-to-roi.md`): chỉ lệnh `list-alloc` bật, trước
/// khi đọc List nào. Khi bật, bản ghi giữ đúng lưới in trên List: không bỏ `REMOVED_STORES`. `DEPT_EXCLUDED_STORES`
/// (酒 513 → tô xám 203) vẫn áp (người dùng bật lại 2026-10-27). Hệ thống kiểm tờ rơi không bật nên giữ cả hai luật.
static RAW_LIST_READING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_raw_list_reading(raw: bool) {
    RAW_LIST_READING.store(raw, std::sync::atomic::Ordering::SeqCst);
}

pub fn raw_list_reading() -> bool {
    RAW_LIST_READING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Một nhóm giá của các cửa hàng 広告実施店 còn bán mã List (người dùng chốt 2026-10-08): cửa hàng mang
/// `②Ａ` trên lưới List thì giá trên tờ rơi là giá `②店のみ` của bảng 差替え価格.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlyerGroup {
    /// `②`, hoặc rỗng khi cửa hàng không có ký hiệu (giá chính 売価).
    pub group: String,
    /// Ký hiệu in trên lưới (`②Ａ`, `②Ｂ`).
    pub marks: BTreeSet<String>,
    pub price_ex: Option<i64>,
    pub price_in: Option<i64>,
    /// Tên cửa hàng của tờ rơi thuộc nhóm.
    pub stores: Vec<String>,
}

/// Stage 1 — một bản ghi 販促商品リスト. Một trang PDF = một bản ghi.
#[derive(Clone, Debug, Default)]
pub struct ListRecord {
    pub list_no: String,
    pub edaban: i64,
    pub name: String,
    pub dept_code: String,
    pub dept_name: String,
    pub dept_sub: String,
    pub dept_theme: String,
    pub maker_or_origin: String,
    pub store_pattern_no: String,
    pub day_spec: String,
    pub days: BTreeSet<i64>,
    pub period: String,
    pub price_ex: Option<i64>,
    pub price_in: Option<i64>,
    pub unit: String,
    pub multi_prices: Vec<(i64, i64, i64)>,
    pub multi_price_units: Vec<String>,
    pub variant_names: Vec<String>,
    pub group_price: Option<Value>,
    /// Bảng 差替え価格 đọc theo toạ độ cột: `(nhóm ①…, giá chưa thuế, giá có thuế)`.
    pub group_prices: Vec<(String, Option<i64>, Option<i64>)>,
    /// Ký hiệu nhóm dưới mã cửa hàng trên lưới (`202` → `②Ａ`); chỉ dạng số + chữ.
    pub store_groups: BTreeMap<String, String>,
    /// Nhóm giá của cửa hàng 広告実施店 còn bán mã này, gắn khi kiểm một tờ rơi. Rỗng = không áp luật.
    pub flyer_groups: Vec<FlyerGroup>,
    pub discount_pct: Option<f64>,
    pub value_combination: bool,
    pub stores_all: Vec<String>,
    pub stores_excluded: BTreeSet<String>,
    pub image_ids: Vec<String>,
    pub cancelled: bool,
    pub source_file: String,
    pub printed_at: Option<PyDateTime>,
    pub updated_at: Option<PyDateTime>,
    pub page_no: i64,
    pub page_total: i64,
    pub page_index: i64,
    pub raw_text: String,
    pub issue: String,
    pub snapshot_id: String,
    pub product_id: String,
    pub barcode: String,
    pub brand: String,
    pub product_type: String,
    pub variant: String,
    pub expected_occurrences: i64,
}

impl ListRecord {
    pub fn new(list_no: String, edaban: i64, name: String) -> Self {
        ListRecord { list_no, edaban, name, page_no: 1, page_total: 1, expected_occurrences: 1, ..Default::default() }
    }

    pub fn key(&self) -> String {
        format!("{}-{:02}", self.list_no, self.edaban)
    }

    /// Bỏ các cửa hàng trong `REMOVED_STORES` khỏi lưới của bản ghi.
    pub fn drop_removed_stores(mut self) -> Self {
        self.stores_all.retain(|store| !is_removed_store(store));
        self.stores_excluded.retain(|store| !is_removed_store(store));
        self.store_groups.retain(|store, _| !is_removed_store(store));
        self
    }

    /// Tô xám các cửa hàng trong `DEPT_EXCLUDED_STORES` của DPT dòng này. Chỉ áp khi cửa hàng có trên
    /// lưới: lưới không đọc được thì giữ nguyên (vẫn là `store_grid_unread`).
    pub fn exclude_dept_stores(mut self) -> Self {
        for (dept, store) in DEPT_EXCLUDED_STORES {
            if self.dept_code == dept && self.stores_all.iter().any(|s| s == store) {
                self.stores_excluded.insert(store.to_string());
            }
        }
        self
    }

    /// Luật đọc List của hệ thống kiểm (`drop_removed_stores` + `exclude_dept_stores`); `raw` = đọc thô (R26) thì giữ
    /// các cửa hàng đã xoá nhưng vẫn tô xám theo `DEPT_EXCLUDED_STORES` (người dùng bật lại 2026-10-27).
    pub fn reader_rules(self, raw: bool) -> Self {
        if raw {
            self.exclude_dept_stores()
        } else {
            self.drop_removed_stores().exclude_dept_stores()
        }
    }

    /// Nhóm hợp nhất 枝番: `実施店パターン№/list_no`.
    pub fn group_id(&self) -> String {
        if self.store_pattern_no.is_empty() {
            self.list_no.clone()
        } else {
            format!("{}/{}", self.store_pattern_no, self.list_no)
        }
    }

    /// Định danh duy nhất của bản ghi sau hợp nhất; `key` chỉ để hiển thị.
    pub fn uid(&self) -> String {
        if self.store_pattern_no.is_empty() {
            self.key()
        } else {
            format!("{}/{}", self.store_pattern_no, self.key())
        }
    }

    /// Cả dải cửa hàng 201–304 bị gạch chéo = lệnh hủy, như dấu X (không bắt buộc, không lưu kho).
    pub fn store_block_cancelled(&self) -> bool {
        let block: BTreeSet<&String> = self
            .stores_all
            .iter()
            .filter(|store| crate::pystr::str_isdigit(store) && store.parse::<i64>().is_ok_and(|n| (201..=304).contains(&n)))
            .collect();
        if block.len() < 5 {
            return false;
        }
        block.iter().all(|store| self.stores_excluded.contains(*store))
    }

    /// Số cửa hàng 201–340 có trên lưới và không bị gạch, xếp theo số.
    pub fn active_grid_stores(&self) -> Vec<String> {
        let mut codes: Vec<(i64, String)> = self
            .stores_all
            .iter()
            .filter(|store| !self.stores_excluded.contains(*store))
            .filter_map(|store| store.parse::<i64>().ok().filter(|n| (201..=340).contains(n)).map(|n| (n, store.clone())))
            .collect();
        codes.sort();
        codes.dedup();
        codes.into_iter().map(|(_, store)| store).collect()
    }

    /// Số cửa hàng 201–340 bị gạch (ô tô xám) trên lưới List — không bán, xếp theo số.
    pub fn excluded_grid_stores(&self) -> Vec<String> {
        let mut codes: Vec<(i64, String)> = self
            .stores_excluded
            .iter()
            .filter_map(|store| store.parse::<i64>().ok().filter(|n| (201..=340).contains(n)).map(|n| (n, store.clone())))
            .collect();
        codes.sort();
        codes.dedup();
        codes.into_iter().map(|(_, store)| store).collect()
    }

    pub fn cancelled_any(&self) -> bool {
        self.cancelled || self.store_block_cancelled()
    }

    pub fn cancel_reason(&self) -> &'static str {
        if self.cancelled {
            "cancelled_by_x"
        } else if self.store_block_cancelled() {
            "cancelled_by_store_grid"
        } else {
            ""
        }
    }

    /// Khóa so sánh Stage 2: (枝番, thời điểm in). Bản lớn hơn thắng.
    pub fn merge_key(&self) -> (i64, PyDateTime) {
        (self.edaban, self.printed_at.unwrap_or_else(PyDateTime::min))
    }

    pub fn store_included(&self, store_code: &str) -> bool {
        !self.stores_excluded.contains(store_code)
    }

    /// Tên cửa hàng in dưới từng mã trên lưới (`raw_text` xen kẽ dòng mã rồi dòng tên). Tên in
    /// trên lưới có thể bị cắt ngắn (`練馬高野` cho 練馬高野台).
    pub fn store_names(&self) -> BTreeMap<String, String> {
        let codes: BTreeSet<&str> = self.stores_all.iter().map(String::as_str).collect();
        let lines: Vec<&str> = self.raw_text.lines().map(str::trim).collect();
        let mut names = BTreeMap::new();
        for pair in lines.windows(2) {
            let (code, name) = (pair[0], pair[1]);
            if codes.contains(code) && !name.is_empty() && !codes.contains(name) && !name.chars().all(|c| c.is_ascii_digit()) {
                names.entry(code.to_string()).or_insert_with(|| name.to_string());
            }
        }
        names
    }
}

/// PLAN 4.3 — mọi kết luận phải truy ngược được về file/trang/bbox.
#[derive(Clone, Debug)]
pub struct EvidenceRef {
    pub source_file: String,
    pub page: i64,
    pub bbox: Option<BBox>,
    pub crop_path: Option<String>,
    pub extracted_value: String,
    pub extractor: String,
    pub confidence: f64,
    pub source_kind: String,
    pub document_sha256: String,
}

impl EvidenceRef {
    pub fn new(source_file: impl Into<String>, page: i64) -> Self {
        EvidenceRef {
            source_file: source_file.into(),
            page,
            bbox: None,
            crop_path: None,
            extracted_value: String::new(),
            extractor: "odl-text".into(),
            confidence: 1.0,
            source_kind: "other".into(),
            document_sha256: String::new(),
        }
    }

    pub fn as_dict(&self) -> Value {
        object([
            ("source_file", Value::from(self.source_file.clone())),
            ("page", Value::from(self.page)),
            ("bbox", bbox_value(&self.bbox)),
            ("crop_path", self.crop_path.clone().map(Value::from).unwrap_or(Value::Null)),
            ("extracted_value", Value::from(self.extracted_value.clone())),
            ("extractor", Value::from(self.extractor.clone())),
            ("confidence", Value::from(self.confidence)),
            ("source_kind", Value::from(self.source_kind.clone())),
            ("document_sha256", Value::from(self.document_sha256.clone())),
        ])
    }
}

/// Stage 5a — ô sản phẩm dựng từ vector/template/cluster.
#[derive(Clone, Debug)]
pub struct FlyerCell {
    pub page: i64,
    pub bbox: BBox,
    pub method: String,
    pub texts: Vec<String>,
    pub has_image: bool,
    pub image_boxes: Vec<BBox>,
    pub crop_path: Option<String>,
    pub element_types: Vec<(String, i64)>,
    pub slot_id: String,
    pub expected_list_keys: Vec<String>,
    pub expected_occurrences: i64,
    pub verified_product_zone: bool,
    pub non_product_zone_id: String,
    pub geometry_review: bool,
}

impl FlyerCell {
    pub fn new(page: i64, bbox: BBox, method: &str) -> Self {
        FlyerCell {
            page,
            bbox,
            method: method.to_string(),
            texts: Vec::new(),
            has_image: false,
            image_boxes: Vec::new(),
            crop_path: None,
            element_types: Vec::new(),
            slot_id: String::new(),
            expected_list_keys: Vec::new(),
            expected_occurrences: 1,
            verified_product_zone: false,
            non_product_zone_id: String::new(),
            geometry_review: false,
        }
    }

    /// Ô dựng bằng phân cụm/ODL chỉ là ỨNG VIÊN — PLAN Stage 5a.
    pub fn needs_review(&self) -> bool {
        self.geometry_review || self.method == "cluster" || self.method == "odl"
    }
}

/// Một thuộc tính khác nhau sau khi đã chuẩn hóa cả hai phía.
#[derive(Clone, Debug)]
pub struct FieldDifference {
    pub field: String,
    pub expected_raw: Value,
    pub expected_canonical: Value,
    pub actual_raw: Value,
    pub actual_canonical: Value,
    pub comparison: String,
    pub evidence: String,
}

impl FieldDifference {
    pub fn as_dict(&self) -> Value {
        object([
            ("field", Value::from(self.field.clone())),
            ("expected_raw", self.expected_raw.clone()),
            ("expected_canonical", self.expected_canonical.clone()),
            ("actual_raw", self.actual_raw.clone()),
            ("actual_canonical", self.actual_canonical.clone()),
            ("comparison", Value::from(self.comparison.clone())),
            ("evidence", Value::from(self.evidence.clone())),
        ])
    }
}

/// Stage 5b — một sản phẩm/ứng viên sản phẩm đã kiểm kê trên proof.
#[derive(Clone, Debug)]
pub struct FlyerProduct {
    pub flyer_product_id: String,
    pub source_file: String,
    pub page: i64,
    pub bbox: BBox,
    pub raw_text: String,
    pub name: String,
    pub canonical_name: String,
    pub name_candidates: Vec<String>,
    pub product_id: String,
    pub barcode: String,
    pub brand: String,
    pub product_type: String,
    pub variant: String,
    /// Thứ tự khoá như dict Python; giá trị là `CanonicalValue.as_dict()`.
    pub attributes: serde_json::Map<String, Value>,
    pub price_ex: Option<i64>,
    pub price_in: Option<i64>,
    pub unlabeled_prices: Vec<i64>,
    pub discount_pct: Option<f64>,
    pub has_valid_image: bool,
    pub image_boxes: Vec<BBox>,
    pub slot_id: String,
    pub expected_list_keys: Vec<String>,
    pub expected_occurrences: i64,
    pub verified_product_zone: bool,
    pub product_confidence: f64,
    pub product_signals: Vec<String>,
    pub crop_path: Option<String>,
    pub extractor: String,
    pub needs_review: bool,
}

impl FlyerProduct {
    pub fn new(flyer_product_id: String, source_file: String, page: i64, bbox: BBox, raw_text: String) -> Self {
        FlyerProduct {
            flyer_product_id,
            source_file,
            page,
            bbox,
            raw_text,
            name: String::new(),
            canonical_name: String::new(),
            name_candidates: Vec::new(),
            product_id: String::new(),
            barcode: String::new(),
            brand: String::new(),
            product_type: String::new(),
            variant: String::new(),
            attributes: serde_json::Map::new(),
            price_ex: None,
            price_in: None,
            unlabeled_prices: Vec::new(),
            discount_pct: None,
            has_valid_image: false,
            image_boxes: Vec::new(),
            slot_id: String::new(),
            expected_list_keys: Vec::new(),
            expected_occurrences: 1,
            verified_product_zone: false,
            product_confidence: 0.0,
            product_signals: Vec::new(),
            crop_path: None,
            extractor: "cell-inventory".into(),
            needs_review: false,
        }
    }

    pub fn evidence(&self) -> EvidenceRef {
        EvidenceRef {
            source_file: self.source_file.clone(),
            page: self.page,
            bbox: Some(self.bbox),
            crop_path: self.crop_path.clone(),
            extracted_value: self.raw_text.clone(),
            extractor: self.extractor.clone(),
            confidence: self.product_confidence,
            source_kind: "proof".into(),
            document_sha256: String::new(),
        }
    }
}

/// Metadata bất biến của một lần nạp bản gốc trong đúng một kỳ.
#[derive(Clone, Debug)]
pub struct ListSnapshot {
    pub issue: String,
    pub snapshot_id: String,
    pub revision: i64,
    pub received_at: PyDateTime,
    pub effective_at: PyDateTime,
    pub effective_at_source: String,
    pub object_hashes: Vec<String>,
    pub source_names: Vec<String>,
    pub update_mode: String,
    pub daily_update_count: i64,
    pub manifest_path: String,
}

/// Kết luận của máy trước khi áp AI kiểm chứng. Mỗi lần áp lại review bắt đầu từ đây và hoàn lại
/// phần số liệu lần trước đã đổi, nên áp lặp lại không trừ/cộng hai lần.
#[derive(Clone, Debug)]
pub struct MachineConclusion {
    pub level: String,
    pub code: String,
    pub message: String,
    pub business_section: String,
    pub recommendation: String,
    pub face: String,
    pub needs_human: bool,
    pub evidence: Vec<EvidenceRef>,
    /// Nhãn `Phân loại` ④ của máy (AI kiểm chứng có thể đổi nhãn; áp lại thì hoàn nhãn này).
    pub hint: serde_json::Map<String, Value>,
    /// Số liệu lần áp AI trước đã đổi: (khoá, lượng thực cộng).
    pub stats_delta: Vec<(String, i64)>,
}

/// Giá List mà tờ rơi phải có để AI kiểm chứng được chuyển dòng sang ⑤ (`verified_match`, người dùng chốt
/// 2026-10-12): mọi số tiền (giá nhóm ①Ａ/②Ａ…, 複数売価, giá thường — cả 税抜 lẫn 税込) và/hoặc mức %引.
/// Chỉ dùng trong lần chạy (không ghi JSON).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PriceRequirement {
    pub numbers: Vec<i64>,
    pub percent: Option<f64>,
}

/// Kết luận của Codex CLI thay phần phán đoán heuristic của máy (`machine_judge.rs`). Kết luận heuristic
/// gốc giữ lại để truy vết; dòng do Codex chuyển mục là "kết luận máy" mà AI kiểm chứng xem tiếp.
#[derive(Clone, Debug, Default)]
pub struct MachineJudgeNote {
    pub model: String,
    /// `agree` | `disagree` | `unsure` (cùng nghĩa như ai-review.json).
    pub verdict: String,
    pub label: String,
    pub checked_faces: Vec<String>,
    pub reason: String,
    /// `moved_to_review` | `moved_to_omission` | `relabeled` | rỗng (giữ kết luận heuristic).
    pub outcome: String,
    pub heuristic_code: String,
    pub heuristic_section: String,
    pub heuristic_level: String,
    pub heuristic_label: String,
}

impl MachineJudgeNote {
    /// Codex đã đổi kết luận hoặc nhãn của heuristic (báo cáo cũ; từ 2026-10-12 Codex chỉ tham khảo, luôn rỗng).
    pub fn changed(&self) -> bool {
        !self.outcome.is_empty()
    }

    /// Codex không đồng ý / không chắc với kết luận máy — in ý kiến trong báo cáo để AI kiểm chứng tham khảo.
    pub fn differs(&self) -> bool {
        matches!(self.verdict.as_str(), "disagree" | "unsure")
    }

    pub fn as_dict(&self) -> Value {
        object([
            ("model", Value::from(self.model.clone())),
            ("verdict", Value::from(self.verdict.clone())),
            ("label", Value::from(self.label.clone())),
            ("checked_faces", Value::from(self.checked_faces.clone())),
            ("reason", Value::from(self.reason.clone())),
            ("outcome", Value::from(self.outcome.clone())),
            (
                "heuristic",
                object([
                    ("code", Value::from(self.heuristic_code.clone())),
                    ("business_section", Value::from(self.heuristic_section.clone())),
                    ("level", Value::from(self.heuristic_level.clone())),
                    ("label", Value::from(self.heuristic_label.clone())),
                ]),
            ),
        ])
    }
}

/// Một dòng báo cáo Stage 7.
#[derive(Clone, Debug)]
pub struct Finding {
    pub level: String,
    pub code: String,
    pub message: String,
    pub evidence: Vec<EvidenceRef>,
    pub list_key: Option<String>,
    pub list_uid: Option<String>,
    pub store_pattern_no: String,
    pub price_crosscheck: String,
    pub product_name: Option<String>,
    pub price_ex: Option<i64>,
    pub price_in: Option<i64>,
    pub price_label: String,
    pub dept_code: String,
    pub dept_name: String,
    pub dept_sub: String,
    pub day_spec: String,
    pub face: String,
    pub image_ids: Vec<String>,
    /// Riêng ①: số cửa hàng 201–340 trên lưới List không bị gạch (còn bán theo List).
    pub list_active_stores: Vec<String>,
    /// Riêng ①: số cửa hàng 201–340 bị gạch (tô xám) trên lưới List — không bán.
    pub list_excluded_stores: Vec<String>,
    /// Tên in trên lưới List của `list_excluded_stores`, cùng thứ tự (thiếu tên thì giữ số hiệu).
    pub list_excluded_store_names: Vec<String>,
    /// Riêng ①: 版 của tờ rơi dùng để giới hạn `list_excluded_stores` theo `store-editions.json`;
    /// rỗng khi bảng không có bản này (khi đó giữ mọi ô xám 201–340).
    pub list_excluded_scope: String,
    /// Riêng ①: tên cửa hàng khi `list_active_stores` chỉ còn đúng 1 mã (nghi lỗi nhập liệu), không thì rỗng.
    pub list_single_active_store: String,
    pub needs_human: bool,
    pub finding_id: String,
    pub business_section: String,
    pub issue: String,
    pub snapshot_id: String,
    pub snapshot_revision: Option<i64>,
    pub expected: serde_json::Map<String, Value>,
    pub actual: serde_json::Map<String, Value>,
    pub mismatched_fields: Vec<FieldDifference>,
    pub replacement_pair_id: Option<String>,
    pub duplicate_group_id: Option<String>,
    pub count: i64,
    pub appendix: Vec<Value>,
    pub recommendation: String,
    pub list_source_file: String,
    pub list_source_page: Option<i64>,
    pub list_superseded_by: Vec<String>,
    pub hint: serde_json::Map<String, Value>,
    /// Kết luận của AI kiểm chứng (Stage 6 bước 2–4), đưa vào bằng `check --ai-review`.
    pub ai_review: String,
    pub ai_verdict: String,
    pub ai_label: String,
    /// Các mặt AI đã tìm mã (trường có cấu trúc `checked_faces` của ai-review.json).
    pub ai_checked_faces: Vec<String>,
    /// `moved_to_review` | `moved_to_omission` khi AI kiểm chứng đã đổi mục của dòng, không thì rỗng.
    pub ai_outcome: String,
    /// Kết luận máy trước khi AI đổi mục (chỉ có khi đã áp AI kiểm chứng).
    pub machine: Option<Box<MachineConclusion>>,
    /// Kết luận Codex (phán đoán của máy), chỉ có khi bật machine-judge và Codex đã trả lời dòng này.
    pub machine_judge: Option<Box<MachineJudgeNote>>,
    /// Giá List để soát `verified_match` của AI kiểm chứng; None khi List chưa có giá soát được.
    pub price_required: Option<PriceRequirement>,
}

impl Finding {
    pub fn new(level: &str, code: &str, message: &str) -> Self {
        Finding {
            level: level.into(),
            code: code.into(),
            message: message.into(),
            evidence: Vec::new(),
            list_key: None,
            list_uid: None,
            store_pattern_no: String::new(),
            price_crosscheck: String::new(),
            product_name: None,
            price_ex: None,
            price_in: None,
            price_label: String::new(),
            dept_code: String::new(),
            dept_name: String::new(),
            dept_sub: String::new(),
            day_spec: String::new(),
            face: String::new(),
            image_ids: Vec::new(),
            list_active_stores: Vec::new(),
            list_excluded_stores: Vec::new(),
            list_excluded_store_names: Vec::new(),
            list_excluded_scope: String::new(),
            list_single_active_store: String::new(),
            needs_human: false,
            finding_id: String::new(),
            business_section: "review".into(),
            issue: String::new(),
            snapshot_id: String::new(),
            snapshot_revision: None,
            expected: serde_json::Map::new(),
            actual: serde_json::Map::new(),
            mismatched_fields: Vec::new(),
            replacement_pair_id: None,
            duplicate_group_id: None,
            count: 1,
            appendix: Vec::new(),
            recommendation: String::new(),
            list_source_file: String::new(),
            list_source_page: None,
            list_superseded_by: Vec::new(),
            hint: serde_json::Map::new(),
            ai_review: String::new(),
            ai_verdict: String::new(),
            ai_label: String::new(),
            ai_checked_faces: Vec::new(),
            ai_outcome: String::new(),
            machine: None,
            machine_judge: None,
            price_required: None,
        }
    }

    pub fn as_dict(&self) -> Value {
        let opt = |value: &Option<String>| value.clone().map(Value::from).unwrap_or(Value::Null);
        let opt_int = |value: &Option<i64>| value.map(Value::from).unwrap_or(Value::Null);
        let mut out = object([
            ("level", Value::from(self.level.clone())),
            ("icon", Value::from(level_icon(&self.level))),
            ("code", Value::from(self.code.clone())),
            ("message", Value::from(self.message.clone())),
            ("list_key", opt(&self.list_key)),
            ("list_uid", opt(&self.list_uid)),
            ("price_crosscheck", Value::from(self.price_crosscheck.clone())),
            (
                "list_source",
                object([
                    ("file", Value::from(self.list_source_file.clone())),
                    ("page", opt_int(&self.list_source_page)),
                    ("superseded", Value::from(self.list_superseded_by.clone())),
                ]),
            ),
            ("product_name", opt(&self.product_name)),
            ("price_ex", opt_int(&self.price_ex)),
            ("price_in", opt_int(&self.price_in)),
            ("price_label", Value::from(self.price_label.clone())),
            (
                "department",
                object([
                    ("code", Value::from(self.dept_code.clone())),
                    ("name", Value::from(self.dept_name.clone())),
                    ("sub", Value::from(self.dept_sub.clone())),
                ]),
            ),
            ("day_spec", Value::from(self.day_spec.clone())),
            ("face", Value::from(self.face.clone())),
            ("image_ids", Value::from(self.image_ids.clone())),
            ("list_active_stores", Value::from(self.list_active_stores.clone())),
            ("list_excluded_stores", Value::from(self.list_excluded_stores.clone())),
            ("list_excluded_store_names", Value::from(self.list_excluded_store_names.clone())),
            ("list_excluded_scope", Value::from(self.list_excluded_scope.clone())),
            ("list_single_active_store", Value::from(self.list_single_active_store.clone())),
            ("needs_human", Value::from(self.needs_human)),
            ("finding_id", Value::from(self.finding_id.clone())),
            ("business_section", Value::from(self.business_section.clone())),
            ("issue", Value::from(self.issue.clone())),
            ("snapshot_id", Value::from(self.snapshot_id.clone())),
            ("snapshot_revision", opt_int(&self.snapshot_revision)),
            ("expected", Value::Object(self.expected.clone())),
            ("actual", Value::Object(self.actual.clone())),
            ("mismatched_fields", Value::from(self.mismatched_fields.iter().map(FieldDifference::as_dict).collect::<Vec<_>>())),
            ("replacement_pair_id", opt(&self.replacement_pair_id)),
            ("duplicate_group_id", opt(&self.duplicate_group_id)),
            ("count", Value::from(self.count)),
            ("appendix", Value::from(self.appendix.clone())),
            ("recommendation", Value::from(self.recommendation.clone())),
            ("hint", Value::Object(self.hint.clone())),
            (
                "ai_review",
                if self.ai_review.is_empty() {
                    Value::Null
                } else {
                    let mut review = object([
                        ("verdict", Value::from(self.ai_verdict.clone())),
                        ("label", Value::from(self.ai_label.clone())),
                        ("text", Value::from(self.ai_review.clone())),
                    ]);
                    let map = review.as_object_mut().unwrap();
                    if !self.ai_checked_faces.is_empty() {
                        map.insert("checked_faces".into(), Value::from(self.ai_checked_faces.clone()));
                    }
                    if let (false, Some(machine)) = (self.ai_outcome.is_empty(), &self.machine) {
                        map.insert("outcome".into(), Value::from(self.ai_outcome.clone()));
                        map.insert(
                            "machine".into(),
                            object([
                                ("level", Value::from(machine.level.clone())),
                                ("code", Value::from(machine.code.clone())),
                                ("business_section", Value::from(machine.business_section.clone())),
                            ]),
                        );
                    }
                    review
                },
            ),
            ("evidence", Value::from(self.evidence.iter().map(EvidenceRef::as_dict).collect::<Vec<_>>())),
        ]);
        // Chỉ thêm khi Codex đã phán đoán dòng này: tắt machine-judge thì JSON giữ y như bản trước.
        if let (Some(judge), Some(map)) = (&self.machine_judge, out.as_object_mut()) {
            map.insert("machine_judge".into(), judge.as_dict());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_stores_never_listed() {
        let mut record = ListRecord::new("0003".into(), 0, "お月見天丼".into());
        record.stores_all = ["203", "233", "308", "340"].map(String::from).to_vec();
        record.stores_excluded = ["203", "233", "340"].map(String::from).into_iter().collect();
        record.raw_text = "203\n習志野台\n233\n西落合\n308\n鎌ヶ谷\n340\n西馬込".into();
        let record = record.drop_removed_stores();
        assert_eq!(record.active_grid_stores(), vec!["308"]);
        assert_eq!(record.excluded_grid_stores(), vec!["203"]);
        let names: Vec<String> = record.store_names().into_values().collect();
        assert_eq!(names, vec!["習志野台", "鎌ヶ谷"]);
    }

    #[test]
    fn stores_removed_20261022_never_listed() {
        let mut record = ListRecord::new("0197".into(), 2, "おいしい牛乳".into());
        record.stores_all = ["201", "202", "209", "302", "307", "312"].map(String::from).to_vec();
        record.stores_excluded = ["201", "209", "312"].map(String::from).into_iter().collect();
        record.raw_text = "201
勝田台
202
下板橋
209
石神井
302
立石
307
石神井公
312
新宿富久".into();
        let record = record.drop_removed_stores();
        assert_eq!(record.active_grid_stores(), vec!["202", "307"]);
        assert!(record.excluded_grid_stores().is_empty());
        let names: Vec<String> = record.store_names().into_values().collect();
        assert_eq!(names, vec!["下板橋", "石神井公"]);
    }

    #[test]
    fn sake_never_active_at_narashinodai() {
        let grid = |dept: &str, excluded: &[&str], all: &[&str]| {
            let mut record = ListRecord::new("0031".into(), 0, "極上宝焼酎 25度".into());
            record.dept_code = dept.into();
            record.stores_all = all.iter().map(|s| s.to_string()).collect();
            record.stores_excluded = excluded.iter().map(|s| s.to_string()).collect();
            record.exclude_dept_stores()
        };
        // List quên tô xám 習志野台 cho dòng 酒: coi như đã tô.
        let sake = grid("513", &[], &["203", "205", "308"]);
        assert_eq!(sake.active_grid_stores(), vec!["205", "308"]);
        assert_eq!(sake.excluded_grid_stores(), vec!["203"]);
        // List đã tô sẵn: giữ nguyên.
        assert_eq!(grid("513", &["203"], &["203", "308"]).excluded_grid_stores(), vec!["203"]);
        // DPT khác không đổi.
        assert_eq!(grid("512", &[], &["203", "308"]).active_grid_stores(), vec!["203", "308"]);
        // Lưới không đọc được: không tự thêm cửa hàng.
        assert!(grid("513", &[], &[]).stores_excluded.is_empty());
    }

    #[test]
    fn raw_reading_keeps_printed_grid() {
        let record = || {
            let mut record = ListRecord::new("0031".into(), 0, "極上宝焼酎 25度".into());
            record.dept_code = "513".into();
            record.stores_all = ["201", "203", "233", "308"].map(String::from).to_vec();
            record.stores_excluded = ["233"].map(String::from).into_iter().collect();
            record.store_groups = [("201", "②Ａ"), ("308", "②Ａ")].map(|(s, m)| (s.to_string(), m.to_string())).into_iter().collect();
            record
        };
        // Đọc thô (list-alloc, R26): giữ cửa hàng đã xoá; dòng 酒 vẫn tô xám 203 (người dùng bật lại 2026-10-27).
        let raw = record().reader_rules(true);
        assert_eq!(raw.stores_all, vec!["201", "203", "233", "308"]);
        assert_eq!(raw.stores_excluded.iter().collect::<Vec<_>>(), vec!["203", "233"]);
        assert_eq!(raw.store_groups.keys().collect::<Vec<_>>(), vec!["201", "308"]);
        // Mặc định (hệ thống kiểm): y như hai luật cũ.
        let checked = record().reader_rules(false);
        let rules = record().drop_removed_stores().exclude_dept_stores();
        assert_eq!(checked.stores_all, vec!["203", "308"]);
        assert_eq!(checked.excluded_grid_stores(), vec!["203"]);
        assert_eq!(checked.store_groups.keys().collect::<Vec<_>>(), vec!["308"]);
        assert_eq!((checked.stores_all, checked.stores_excluded, checked.store_groups), (rules.stores_all, rules.stores_excluded, rules.store_groups));
        assert!(!raw_list_reading(), "hệ thống kiểm không bật đọc thô");
    }
}
