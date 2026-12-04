//! Stage 3 — lọc ra "Danh sách cần có" cho một bản in cụ thể (bản Rust của `filters.py`).
//!
//! 5 điều kiện: mặt A/B · khoảng ngày · chưa bị X hủy · cửa hàng không bị gạch chéo ·
//! 版 khớp bản in đang kiểm. Mọi trường hợp thiếu tín hiệu đi vào `needs_confirmation`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use chrono::{Duration, NaiveDate};
use fancy_regex::Regex as FancyRegex;
use serde_json::Value;

use crate::editions::{Edition, EditionMap};
use crate::flyer::store_box::{active_flyer_stores, FlyerStores};
use crate::list_parser::fields::{face_from_days, face_from_theme};
use crate::models::{FlyerGroup, ListRecord};
use crate::pyvalue::object;

/// 日付 → ngày thật của kỳ YO 8/15: (ngày, thứ, mặt).
pub fn day_calendar(day: i64) -> Option<(&'static str, &'static str, &'static str)> {
    match day {
        1 => Some(("15/08", "土", "A")),
        2 => Some(("16/08", "日", "A")),
        3 => Some(("17/08", "月", "B")),
        4 => Some(("18/08", "火", "B")),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct FilterOutcome {
    pub record: ListRecord,
    pub reasons: Vec<String>,
}

impl FilterOutcome {
    pub fn ok(&self) -> bool {
        self.reasons.is_empty()
    }
}

/// Kết quả Stage 3.
#[derive(Clone, Debug)]
pub struct RequiredList {
    pub edition: Edition,
    pub store_code: Option<String>,
    pub required: Vec<ListRecord>,
    pub needs_confirmation: Vec<FilterOutcome>,
    pub excluded: Vec<FilterOutcome>,
    pub edition_unverified: bool,
    pub configuration_errors: Vec<String>,
    pub effective_days: BTreeMap<String, BTreeSet<i64>>,
    pub day_overrides_applied: i64,
    pub all_active_snapshot_records: Vec<ListRecord>,
    pub issue: String,
    pub snapshot_id: String,
    pub snapshot_revision: Option<i64>,
    pub snapshot_effective_at: String,
    pub snapshot_source_names: Vec<String>,
    pub snapshot_object_hashes: Vec<String>,
    pub selection_policy: String,
    /// Cửa hàng in trong ô 広告実施店 của tờ rơi (đã ghép mã), khi đọc được.
    pub flyer_stores: Option<FlyerStores>,
    /// Mã List mà mọi cửa hàng của tờ rơi đều tô xám → tờ rơi này không đăng (INFO).
    pub not_for_flyer_stores: Vec<FilterOutcome>,
    /// Mã chỉ còn 1 cửa hàng của tờ rơi (nghi lỗi nhập bản gốc), hoặc 0 cửa hàng khi còn tên
    /// cửa hàng chưa ghép được mã → ② cần xác nhận, không chặn báo cáo.
    pub store_scope_review: Vec<FilterOutcome>,
    /// Mã không đọc được lưới cửa hàng — giữ bắt buộc như cũ.
    pub store_grid_unread: usize,
    /// Bản 最終/印刷用: uid các mã chỉ còn 1 cửa hàng của tờ rơi được nhận là bắt buộc (bản 色校 thì vào ②);
    /// báo cáo không gắn cảnh báo "còn 1 cửa hàng — nghi lỗi nhập" cho các mã này.
    pub single_store_accepted: BTreeSet<String>,
    /// List đã lưu theo kỳ (`list-db`): nguồn dùng thêm và kết quả lưu; Null khi không dùng/lưu.
    pub list_db: Value,
    /// Lỗi `N of M` của file List thiếu trang người dùng đồng ý dùng (`--accept-partial-list`, người dùng chốt
    /// 2026-11-02, 1107 YO202610291800 20/200 trang): không chặn lần kiểm, báo cáo ghi một dòng cảnh báo.
    pub accepted_partial_lists: Vec<String>,
    /// Mọi proof của lần kiểm là 最終/印刷用: báo cáo chỉ hiện cửa hàng có trong ô 広告実施店 (người dùng chốt 2026-10-23).
    pub final_stage: bool,
}

impl RequiredList {
    pub fn new(edition: Edition, store_code: Option<String>) -> Self {
        RequiredList {
            edition,
            store_code,
            required: Vec::new(),
            needs_confirmation: Vec::new(),
            excluded: Vec::new(),
            edition_unverified: false,
            configuration_errors: Vec::new(),
            effective_days: BTreeMap::new(),
            day_overrides_applied: 0,
            all_active_snapshot_records: Vec::new(),
            issue: String::new(),
            snapshot_id: String::new(),
            snapshot_revision: None,
            snapshot_effective_at: String::new(),
            snapshot_source_names: Vec::new(),
            snapshot_object_hashes: Vec::new(),
            selection_policy: "job_filtered".into(),
            flyer_stores: None,
            not_for_flyer_stores: Vec::new(),
            store_scope_review: Vec::new(),
            store_grid_unread: 0,
            single_store_accepted: BTreeSet::new(),
            list_db: Value::Null,
            accepted_partial_lists: Vec::new(),
            final_stage: false,
        }
    }

    pub fn ready_for_reconcile(&self) -> bool {
        self.configuration_errors.is_empty() && !self.edition_unverified && self.needs_confirmation.is_empty()
    }

    pub fn stats(&self) -> Vec<(String, Value)> {
        let issue = if self.issue.is_empty() { self.edition.issue.clone() } else { self.issue.clone() };
        let mut out = vec![
            ("edition".into(), Value::from(self.edition.key())),
            ("store_code".into(), self.store_code.clone().map(Value::from).unwrap_or(Value::Null)),
            ("required".into(), Value::from(self.required.len())),
            ("needs_confirmation".into(), Value::from(self.needs_confirmation.len())),
            ("excluded".into(), Value::from(self.excluded.len())),
            ("edition_unverified".into(), Value::from(self.edition_unverified)),
            ("configuration_errors".into(), Value::from(self.configuration_errors.clone())),
            ("day_overrides_applied".into(), Value::from(self.day_overrides_applied)),
            ("ready_for_reconcile".into(), Value::from(self.ready_for_reconcile())),
            ("issue".into(), Value::from(issue)),
            ("snapshot_id".into(), Value::from(self.snapshot_id.clone())),
            ("snapshot_revision".into(), self.snapshot_revision.map(Value::from).unwrap_or(Value::Null)),
            ("snapshot_effective_at".into(), Value::from(self.snapshot_effective_at.clone())),
            ("all_active_snapshot_records".into(), Value::from(self.all_active_snapshot_records.len())),
            ("snapshot_source_names".into(), Value::from(self.snapshot_source_names.clone())),
            ("snapshot_object_hashes".into(), Value::from(self.snapshot_object_hashes.clone())),
            ("selection_policy".into(), Value::from(self.selection_policy.clone())),
            ("flyer_store_box_found".into(), Value::from(self.flyer_stores.as_ref().is_some_and(|s| s.box_found))),
            ("flyer_stores".into(), self.flyer_stores_value()),
            ("not_for_flyer_stores".into(), Value::from(self.not_for_flyer_stores.len())),
            ("store_scope_review".into(), Value::from(self.store_scope_review.len())),
            ("store_grid_unread".into(), Value::from(self.store_grid_unread)),
        ];
        if !self.single_store_accepted.is_empty() {
            out.push(("single_store_accepted".into(), Value::from(self.single_store_accepted.len())));
        }
        if !self.list_db.is_null() {
            out.push(("list_db".into(), self.list_db.clone()));
        }
        if !self.accepted_partial_lists.is_empty() {
            out.push(("accepted_partial_lists".into(), Value::from(self.accepted_partial_lists.clone())));
        }
        out
    }

    fn flyer_stores_value(&self) -> Value {
        let Some(stores) = &self.flyer_stores else { return Value::Null };
        let mut value = object([
            ("sources", Value::from(stores.sources.iter().map(|(f, p)| format!("{f} p.{p}")).collect::<Vec<_>>())),
            ("resolved", Value::Object(stores.resolved.iter().map(|(c, n)| (c.clone(), Value::from(n.clone()))).collect())),
            ("unresolved", Value::from(stores.unresolved.clone())),
            (
                "ambiguous",
                Value::from(stores.ambiguous.iter().map(|(n, codes, pick)| format!("{n}: {} → {pick}", codes.join("/"))).collect::<Vec<_>>()),
            ),
            ("notes", Value::from(stores.notes.clone())),
            ("warnings", Value::from(stores.warnings.clone())),
        ]);
        // Giới hạn cửa hàng theo dạng tờ rơi (store_limits): chỉ ghi khi có, JSON của tờ rơi khác giữ nguyên.
        if let (false, Value::Object(map)) = (stores.limit.is_empty(), &mut value) {
            map.insert("limit".into(), Value::from(stores.limit.clone()));
            map.insert("limited_out".into(), Value::from(stores.limited_out.clone()));
        }
        value
    }

    /// Mã List không bắt buộc nhưng tờ rơi đăng thì chỉ cần xác nhận (②), không phải đăng nhầm.
    pub fn store_scope_review_uids(&self) -> std::collections::HashSet<String> {
        self.store_scope_review.iter().map(|o| o.record.uid()).collect()
    }

    pub fn stats_value(&self) -> Value {
        object(self.stats())
    }

    /// Ngày hiệu lực đã duyệt dùng để lọc `record`.
    pub fn days_for(&self, record: &ListRecord) -> BTreeSet<i64> {
        self.effective_days.get(&record.uid()).cloned().unwrap_or_else(|| record.days.clone())
    }
}

fn cancel_label(record: &ListRecord) -> String {
    if record.cancelled {
        "bị đánh dấu X hủy".into()
    } else {
        "toàn bộ dải cửa hàng 201–304 bị gạch chéo".into()
    }
}

/// Suy mặt của một bản ghi. Trả `(face, nguồn tín hiệu)`.
pub fn resolve_face(record: &ListRecord, effective_days: Option<&BTreeSet<i64>>) -> (Option<&'static str>, &'static str) {
    if let Some(face) = face_from_days(effective_days.unwrap_or(&record.days)) {
        return (Some(face), "day_spec");
    }
    if let Some(face) = face_from_theme(&record.dept_theme) {
        return (Some(face), "dept_theme");
    }
    (None, "none")
}

pub struct RequiredOptions<'a> {
    pub store_code: Option<&'a str>,
    pub days: Option<&'a BTreeSet<i64>>,
    pub edition_map: Option<&'a EditionMap>,
    pub day_overrides: Option<&'a BTreeMap<String, BTreeSet<i64>>>,
    pub provided_list_required: bool,
    /// Cửa hàng trong ô 広告実施店 của tờ rơi; chỉ dùng cho `provided_required`.
    pub flyer_stores: Option<&'a FlyerStores>,
    /// Bản cuối/bản in (`最終`/`印刷用`, mọi proof của lần kiểm): mã chỉ còn 1 cửa hàng của tờ rơi là
    /// bắt buộc, không đưa ② "nghi lỗi nhập" — luật đó chỉ dành cho bản 色校 (người dùng chốt 2026-10-19).
    pub accept_single_store: bool,
}

fn store_list(codes: &[String], stores: &FlyerStores) -> String {
    codes.iter().map(|c| format!("{c} {}", stores.name_of(c))).collect::<Vec<_>>().join(", ")
}

/// Nhóm giá của các cửa hàng 広告実施店 còn bán mã List (người dùng chốt 2026-10-08): cửa hàng mang `②Ａ` trên
/// lưới List thì giá trên tờ rơi là giá `②店のみ`; cửa hàng không có ký hiệu theo giá chính. Nhóm đông cửa
/// hàng nhất đứng đầu. Rỗng khi lưới không có ký hiệu nhóm hoặc không còn cửa hàng nào của tờ rơi bán mã.
pub fn flyer_price_groups(record: &ListRecord, stores: &FlyerStores) -> Vec<FlyerGroup> {
    if record.store_groups.is_empty() {
        return Vec::new();
    }
    let mut groups: Vec<FlyerGroup> = Vec::new();
    for code in active_flyer_stores(record, stores) {
        let mark = record.store_groups.get(&code).cloned().unwrap_or_default();
        let group: String = mark.chars().take(1).collect();
        let index = match groups.iter().position(|g| g.group == group) {
            Some(index) => index,
            None => {
                let (price_ex, price_in) = if group.is_empty() {
                    (record.price_ex, record.price_in)
                } else {
                    record.group_prices.iter().find(|(g, _, _)| *g == group).map(|(_, ex, inc)| (*ex, *inc)).unwrap_or((None, None))
                };
                groups.push(FlyerGroup { group, price_ex, price_in, ..Default::default() });
                groups.len() - 1
            }
        };
        if !mark.is_empty() {
            groups[index].marks.insert(mark);
        }
        let name = stores.name_of(&code);
        groups[index].stores.push(if name.is_empty() { code } else { name });
    }
    groups.sort_by(|a, b| b.stores.len().cmp(&a.stores.len()).then_with(|| a.group.cmp(&b.group)));
    groups
}

/// Gắn `flyer_groups` cho mọi bản ghi khi biết cửa hàng 広告実施店 của tờ rơi (ô trên tờ rơi hoặc ảnh).
pub fn apply_flyer_price_groups(records: &mut [ListRecord], stores: &FlyerStores) {
    if !stores.box_found {
        return;
    }
    for record in records {
        record.flyer_groups = flyer_price_groups(record, stores);
    }
}

/// Luật 0 / 1 / ≥2 cửa hàng của tờ rơi còn bán mã List (ô không tô xám). `accept_single_store`
/// (bản 最終/印刷用): 1 cửa hàng cũng bắt buộc như ≥2. Tờ rơi mà ô 広告実施店 chỉ có đúng 1 cửa hàng (đã ghép
/// mã, không còn tên chưa ghép — ví dụ 1121 青葉台版) thì 1 cửa hàng cũng bắt buộc ở mọi bản, kể cả 色校/再校
/// (người dùng chốt 2026-11-05).
fn scope_by_flyer_stores(out: &mut RequiredList, record: &ListRecord, stores: &FlyerStores, accept_single_store: bool) {
    let active = active_flyer_stores(record, stores);
    let total = stores.resolved.len();
    let pending = stores.unresolved.len();
    let accept_single_store = accept_single_store || (total == 1 && pending == 0);
    match active.len() {
        0 if pending == 0 => out.not_for_flyer_stores.push(FilterOutcome {
            record: record.clone(),
            reasons: vec![format!("cả {total} cửa hàng trong ô 広告実施店 của tờ rơi đều bị gạch trên lưới List")],
        }),
        0 => out.store_scope_review.push(FilterOutcome {
            record: record.clone(),
            reasons: vec![format!(
                "không còn cửa hàng nào trong {total} cửa hàng đã ghép mã; còn {pending} cửa hàng trên tờ rơi chưa ghép được mã ({})",
                stores.unresolved.join(", ")
            )],
        }),
        1 if accept_single_store => {
            out.single_store_accepted.insert(record.uid());
            out.required.push(record.clone());
        }
        1 => out.store_scope_review.push(FilterOutcome {
            record: record.clone(),
            reasons: vec![format!(
                "chỉ còn 1 cửa hàng của tờ rơi không bị gạch trên lưới List ({}) — nghi lỗi nhập bản gốc, cần xác nhận",
                store_list(&active, stores)
            )],
        }),
        _ => out.required.push(record.clone()),
    }
}

/// Xác định danh sách cần có cho proof.
pub fn required_products(records: &[ListRecord], edition: &Edition, options: RequiredOptions) -> RequiredList {
    let default_map = EditionMap::default();
    let edition_map = options.edition_map.unwrap_or(&default_map);
    let empty = BTreeMap::new();
    let day_overrides = options.day_overrides.unwrap_or(&empty);
    let edition_days = edition.days();
    let wanted_days = options.days.unwrap_or(&edition_days);
    let store_code = options.store_code.filter(|code| !code.is_empty());
    let mut out = RequiredList::new(edition.clone(), options.store_code.map(str::to_string));
    out.final_stage = options.accept_single_store;
    out.all_active_snapshot_records = records.to_vec();
    out.issue = match records.first() {
        Some(first) if !first.issue.is_empty() => first.issue.clone(),
        _ => edition.issue.clone(),
    };
    out.snapshot_id = records.first().map(|r| r.snapshot_id.clone()).unwrap_or_default();
    out.edition_unverified =
        if options.provided_list_required { false } else { options.store_code.is_none() && !edition_map.verified() };
    out.selection_policy = if options.provided_list_required { "provided_required" } else { "job_filtered" }.into();

    if options.provided_list_required {
        out.excluded = records
            .iter()
            .filter(|r| r.cancelled_any())
            .map(|r| FilterOutcome { record: r.clone(), reasons: vec![cancel_label(r)] })
            .collect();
        out.effective_days = records.iter().map(|r| (r.uid(), r.days.clone())).collect();
        let flyer_stores = options.flyer_stores.filter(|s| s.box_found);
        out.flyer_stores = flyer_stores.cloned();
        for record in records.iter().filter(|r| !r.cancelled_any()) {
            match flyer_stores {
                Some(stores) if !record.stores_all.is_empty() => {
                    scope_by_flyer_stores(&mut out, record, stores, options.accept_single_store);
                }
                Some(_) => {
                    out.store_grid_unread += 1;
                    out.required.push(record.clone());
                }
                None => out.required.push(record.clone()),
            }
        }
        return out;
    }

    let record_keys: BTreeSet<String> = records.iter().map(ListRecord::key).collect();
    for key in day_overrides.keys().filter(|k| !record_keys.contains(*k)) {
        out.configuration_errors.push(format!("day_override_unknown:{key}"));
    }
    let edition_stores = edition_map.stores_for(edition);
    if let (Some(code), Some(stores)) = (store_code, edition_stores) {
        if !stores.contains(code) {
            out.configuration_errors.push(format!("cửa hàng {code} không thuộc 版 {} theo cấu hình", edition.name));
            return out;
        }
    }

    for record in records {
        let mut outcome = FilterOutcome { record: record.clone(), reasons: Vec::new() };
        let effective_days = day_overrides.get(&record.key()).cloned().unwrap_or_else(|| record.days.clone());
        out.effective_days.insert(record.uid(), effective_days.clone());
        if day_overrides.contains_key(&record.key()) {
            out.day_overrides_applied += 1;
        }

        let (face, signal) = resolve_face(record, Some(&effective_days));
        match face {
            None => outcome.reasons.push("không xác định được mặt (日付 trống, 部門テーマ không nói mặt)".into()),
            Some(face) if face != "AB" && face != edition.face => {
                out.excluded.push(FilterOutcome { record: record.clone(), reasons: vec![format!("thuộc mặt {face} (theo {signal})")] });
                continue;
            }
            _ => {}
        }

        if !effective_days.is_empty() && !wanted_days.is_empty() && effective_days.is_disjoint(wanted_days) {
            out.excluded.push(FilterOutcome { record: record.clone(), reasons: vec!["ngoài khoảng ngày đang kiểm".into()] });
            continue;
        }
        if effective_days.is_empty() {
            outcome.reasons.push("日付 để trống — không tự quyết khoảng ngày".into());
        }

        if record.cancelled_any() {
            out.excluded.push(FilterOutcome { record: record.clone(), reasons: vec![cancel_label(record)] });
            continue;
        }

        if let Some(code) = store_code {
            if record.stores_all.is_empty() {
                outcome.reasons.push("không đọc được lưới cửa hàng của trang".into());
            } else if !record.stores_all.iter().any(|s| s == code) {
                out.excluded.push(FilterOutcome { record: record.clone(), reasons: vec![format!("cửa hàng {code} không có trong lưới")] });
                continue;
            } else if record.stores_excluded.contains(code) {
                out.excluded.push(FilterOutcome { record: record.clone(), reasons: vec![format!("cửa hàng {code} bị gạch chéo")] });
                continue;
            }
        } else {
            outcome.reasons.push("chưa chỉ định mã cửa hàng cần kiểm".into());
        }

        let active: BTreeSet<String> =
            record.stores_all.iter().filter(|s| !record.stores_excluded.contains(*s)).cloned().collect();
        let matched = if store_code.is_some() && !edition_map.verified() {
            Some(true)
        } else {
            edition_map.matches(&record.store_pattern_no, edition, (!active.is_empty()).then_some(&active))
        };
        match matched {
            Some(false) => {
                out.excluded.push(FilterOutcome {
                    record: record.clone(),
                    reasons: vec![format!("không phục vụ cửa hàng nào của 版 {}", edition.name)],
                });
                continue;
            }
            None => {
                let pattern = if record.store_pattern_no.is_empty() { "—" } else { &record.store_pattern_no };
                outcome.reasons.push(format!(
                    "chưa có bảng 版 ↔ cửa hàng (実施店パターン№ {pattern} giống nhau ở mọi bản ghi nên không phân biệt được 版)"
                ));
            }
            Some(true) => {}
        }

        if let (Some(group_price), Some(code)) = (&record.group_price, store_code) {
            if group_price.as_object().is_some_and(|m| !m.is_empty()) {
                let group = group_price.get("group").map(crate::normalize::python_str).filter(|g| g != "None").unwrap_or_default();
                if edition_map.store_in_price_group(code, &group).is_none() {
                    let label = if group.is_empty() { "đặc biệt".to_string() } else { group };
                    outcome.reasons.push(format!("chưa có bảng cửa hàng thuộc nhóm giá {label}"));
                }
            }
        }

        if outcome.ok() {
            out.required.push(record.clone());
        } else {
            out.needs_confirmation.push(outcome);
        }
    }
    out
}

/// Nạp bảng ngày đã duyệt cho từng mã: `{"record_days": {"0043-00": [3, 4]}}` hoặc chính mapping.
pub fn load_day_overrides(path: Option<&Path>) -> Result<BTreeMap<String, BTreeSet<i64>>, String> {
    let Some(path) = path else { return Ok(BTreeMap::new()) };
    let payload: Value = serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let raw = match &payload {
        Value::Object(map) => map.get("record_days").cloned().unwrap_or(payload.clone()),
        _ => Value::Null,
    };
    let Value::Object(raw) = raw else { return Err("day overrides must be a JSON object".into()) };
    let mut overrides = BTreeMap::new();
    for (raw_key, raw_days) in raw {
        let key = crate::pystr::strip(&raw_key).to_string();
        let Value::Array(items) = raw_days else { return Err(format!("invalid day override for '{raw_key}'")) };
        if key.is_empty() {
            return Err(format!("invalid day override for '{raw_key}'"));
        }
        let mut selected = BTreeSet::new();
        for item in items {
            let day = match item {
                Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
                Value::String(s) => crate::pystr::strip(&s).parse::<i64>().ok(),
                Value::Bool(b) => Some(i64::from(b)),
                _ => None,
            };
            let Some(day) = day else { return Err(format!("invalid day override for '{key}'")) };
            selected.insert(day);
        }
        if selected.is_empty() || !selected.iter().all(|d| (1..=4).contains(d)) {
            return Err(format!("day override for '{key}' must contain only [1, 2, 3, 4]"));
        }
        overrides.insert(key, selected);
    }
    Ok(overrides)
}

static PERIOD_START_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?<!\d)(\d{1,2})/(\d{1,2})(?!\d)").unwrap());

/// Hiển thị số ngày theo kỳ bán của bản ghi nếu có.
pub fn day_label(days: &BTreeSet<i64>, language: &str, period: &str) -> String {
    if days.is_empty() {
        return if language == "ja" { "(未設定)".into() } else { "(trống)".into() };
    }
    let ordered: Vec<i64> = days.iter().copied().collect();
    let start = PERIOD_START_RE.captures(period).ok().flatten().and_then(|m| {
        let month: u32 = m.get(1)?.as_str().parse().ok()?;
        let day: u32 = m.get(2)?.as_str().parse().ok()?;
        NaiveDate::from_ymd_opt(2000, month, day)
    });
    let dates: Vec<String> = match start {
        Some(start) => ordered.iter().map(|d| (start + Duration::days(d - 1)).format("%d/%m").to_string()).collect(),
        None => ordered.iter().filter_map(|d| day_calendar(*d).map(|c| c.0.to_string())).collect(),
    };
    let spec = ordered.iter().map(i64::to_string).collect::<Vec<_>>().join(",") + "日目";
    let range = if dates.is_empty() { "?".to_string() } else { format!("{}–{}", dates[0], dates[dates.len() - 1]) };
    format!("{spec} ({range})")
}
