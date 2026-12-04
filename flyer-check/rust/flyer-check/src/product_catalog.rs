//! Kho sản phẩm của kỳ List đang hiện hành (bản Rust của `product_catalog.py`).
//!
//! Khóa là `list_no` + tên chuẩn hóa; kỳ sau đè TOÀN BỘ kỳ trước; bản ghi X hủy không
//! vào kho; không đoán kỳ khi thiếu ngày kết thúc.

use std::cmp::Ordering;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;
use serde_json::{Map, Value};

use crate::models::ListRecord;
use crate::normalize::compact_name;
use crate::pyjson::{dumps_indent, sort_keys};
use crate::pytime::PyDateTime;
use crate::pyvalue::object;

pub const SCHEMA_VERSION: i64 = 2;

static PERIOD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?P<m1>\d{2})/(?P<d1>\d{2})\([^)]\)[～~](?P<m2>\d{2})/(?P<d2>\d{2})\([^)]\)").unwrap());

#[derive(Clone, Debug, Default)]
pub struct CatalogUpdate {
    pub added: i64,
    pub replaced: i64,
    pub removed: i64,
    pub removed_cancelled: i64,
    pub skipped_cancelled: i64,
    pub skipped_older: i64,
    pub skipped_no_period: i64,
    pub conflicts: Vec<String>,
    pub duplicate_name_keys: i64,
    pub issue: String,
    pub previous_issue: String,
    /// File lưu trữ riêng của kỳ vừa nạp (`archive/<kỳ>.json`) và số sản phẩm trong đó.
    pub issue_archive_path: String,
    pub issue_archive_products: i64,
}

impl CatalogUpdate {
    pub fn issue_changed(&self) -> bool {
        !self.previous_issue.is_empty() && self.previous_issue != self.issue
    }

    pub fn summary(&self) -> String {
        let kept = if self.skipped_older != 0 { self.skipped_older } else { self.skipped_no_period };
        if kept != 0 && self.issue == self.previous_issue {
            let reason = if self.skipped_older != 0 { "cũ hơn" } else { "không suy được đợt bán của" };
            return format!("Kho sản phẩm GIỮ NGUYÊN kỳ {}: List vừa nạp {reason} kỳ đang lưu.{}", self.issue, self.archive_note());
        }
        let head = if self.issue_changed() {
            format!("Phát hiện kỳ mới {} (kho đang là kỳ {}) → đã xóa kỳ cũ.", self.issue, self.previous_issue)
        } else {
            format!("Nạp lại kỳ {}.", self.issue)
        };
        format!(
            "{head} Thêm {}, cập nhật {}, xóa {} (trong đó {} do X hủy); {} mã X hủy không ghi vào kho.{}",
            self.added,
            self.replaced,
            self.removed,
            self.removed_cancelled,
            self.skipped_cancelled,
            self.archive_note()
        )
    }

    fn archive_note(&self) -> String {
        if self.issue_archive_path.is_empty() {
            String::new()
        } else {
            format!(" Lưu trữ kỳ: {} ({} sản phẩm).", self.issue_archive_path, self.issue_archive_products)
        }
    }

    pub fn as_dict(&self) -> Vec<(String, Value)> {
        vec![
            ("catalog_issue".into(), Value::from(self.issue.clone())),
            ("catalog_previous_issue".into(), Value::from(self.previous_issue.clone())),
            ("catalog_issue_changed".into(), Value::from(self.issue_changed())),
            ("catalog_added".into(), Value::from(self.added)),
            ("catalog_replaced".into(), Value::from(self.replaced)),
            ("catalog_removed".into(), Value::from(self.removed)),
            ("catalog_removed_cancelled".into(), Value::from(self.removed_cancelled)),
            ("catalog_skipped_cancelled".into(), Value::from(self.skipped_cancelled)),
            ("catalog_skipped_older".into(), Value::from(self.skipped_older)),
            ("catalog_skipped_no_period".into(), Value::from(self.skipped_no_period)),
            ("catalog_conflicts".into(), Value::from(self.conflicts.clone())),
            ("catalog_duplicate_name_keys".into(), Value::from(self.duplicate_name_keys)),
            ("catalog_issue_archive_path".into(), Value::from(self.issue_archive_path.clone())),
            ("catalog_issue_archive_products".into(), Value::from(self.issue_archive_products)),
        ]
    }
}

/// Ngày bắt đầu/kết thúc từ `対象期間・売出期間`; năm suy từ `printed_at`.
pub fn parse_period(raw: &str, printed_at: Option<PyDateTime>) -> (String, String) {
    let (Some(m), Some(printed)) = (PERIOD_RE.captures(raw), printed_at) else { return (String::new(), String::new()) };
    use chrono::Datelike;
    let year = printed.naive.year();
    let n = |k: &str| m[k].parse::<u32>().unwrap_or(0);
    let (m1, d1, m2, d2) = (n("m1"), n("d1"), n("m2"), n("d2"));
    let start = NaiveDate::from_ymd_opt(year, m1, d1);
    let end = NaiveDate::from_ymd_opt(if m2 < m1 { year + 1 } else { year }, m2, d2);
    match (start, end) {
        (Some(s), Some(e)) => (s.format("%Y-%m-%d").to_string(), e.format("%Y-%m-%d").to_string()),
        _ => (String::new(), String::new()),
    }
}

pub fn catalog_key(record: &ListRecord) -> String {
    format!("{}|{}", record.list_no, compact_name(&record.name))
}

fn iso(value: Option<PyDateTime>) -> Value {
    value.map(|v| Value::from(v.isoformat())).unwrap_or(Value::Null)
}

fn opt_i64(value: Option<i64>) -> Value {
    value.map(Value::from).unwrap_or(Value::Null)
}

/// Chuyển một bản ghi List thành một mục kho, giữ nguyên chữ nguồn.
pub fn record_to_entry(record: &ListRecord, issue: &str, snapshot_id: &str) -> Value {
    let (start, end) = parse_period(&record.period, record.printed_at);
    let multi: Vec<Value> = record
        .multi_prices
        .iter()
        .enumerate()
        .map(|(i, (count, ex, inc))| {
            object([
                ("count", Value::from(*count)),
                ("ex", Value::from(*ex)),
                ("in", Value::from(*inc)),
                ("unit", Value::from(record.multi_price_units.get(i).cloned().unwrap_or_default())),
            ])
        })
        .collect();
    object([
        ("list_key", Value::from(record.key())),
        ("list_no", Value::from(record.list_no.clone())),
        ("edaban", Value::from(record.edaban)),
        ("name", Value::from(record.name.clone())),
        ("name_key", Value::from(compact_name(&record.name))),
        ("maker_or_origin", Value::from(record.maker_or_origin.clone())),
        ("dept_name", Value::from(record.dept_name.clone())),
        ("dept_code", Value::from(record.dept_code.clone())),
        ("dept_sub", Value::from(record.dept_sub.clone())),
        ("dept_theme", Value::from(record.dept_theme.clone())),
        ("period", object([("raw", Value::from(record.period.clone())), ("start", Value::from(start)), ("end", Value::from(end))])),
        ("day_spec", Value::from(record.day_spec.clone())),
        ("days", Value::from(record.days.iter().copied().collect::<Vec<_>>())),
        ("price", object([("ex", opt_i64(record.price_ex)), ("in", opt_i64(record.price_in)), ("unit", Value::from(record.unit.clone()))])),
        ("multi_prices", Value::Array(multi)),
        ("group_price", record.group_price.clone().unwrap_or(Value::Null)),
        ("discount_pct", record.discount_pct.map(Value::from).unwrap_or(Value::Null)),
        ("value_combination", Value::from(record.value_combination)),
        ("image_ids", Value::from(record.image_ids.clone())),
        ("store_pattern_no", Value::from(record.store_pattern_no.clone())),
        ("stores_all", Value::from(record.stores_all.clone())),
        ("stores_excluded", Value::from(record.stores_excluded.iter().cloned().collect::<Vec<_>>())),
        (
            "source",
            object([
                ("issue", Value::from(if issue.is_empty() { record.issue.clone() } else { issue.to_string() })),
                ("file", Value::from(record.source_file.clone())),
                ("page_no", Value::from(record.page_no)),
                ("snapshot_id", Value::from(if snapshot_id.is_empty() { record.snapshot_id.clone() } else { snapshot_id.to_string() })),
                ("printed_at", iso(record.printed_at)),
                ("updated_at", iso(record.updated_at)),
            ]),
        ),
    ])
}

fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => crate::normalize::python_str(other),
    }
}

/// Khóa phá hòa: `(updated_at, printed_at, edaban)`.
type Stamp = Option<(String, String, i64)>;

fn tiebreak(entry: &Value) -> Stamp {
    let source = entry.get("source");
    let edaban = match entry.get("edaban") {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    };
    Some((text(source.and_then(|s| s.get("updated_at"))), text(source.and_then(|s| s.get("printed_at"))), edaban))
}

fn price_of(entry: &Value) -> [Value; 3] {
    let price = entry.get("price");
    let get = |k: &str| price.and_then(|p| p.get(k)).cloned().unwrap_or(Value::Null);
    [get("ex"), get("in"), get("unit")]
}

fn price_repr(price: &[Value; 3]) -> String {
    format!("({})", price.iter().map(crate::pyfmt::repr_value).collect::<Vec<_>>().join(", "))
}

pub fn empty_catalog() -> Map<String, Value> {
    let Value::Object(map) = object([
        ("schema_version", Value::from(SCHEMA_VERSION)),
        ("updated_at", Value::from("")),
        ("issue", Value::from("")),
        ("snapshot_id", Value::from("")),
        ("period_end", Value::from("")),
        ("products", Value::Object(Map::new())),
    ]) else {
        unreachable!()
    };
    map
}

pub fn load_catalog(path: &Path) -> Result<Map<String, Value>, String> {
    if !path.exists() {
        return Ok(empty_catalog());
    }
    let payload: Value = serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    match payload {
        Value::Object(map) if map.get("products").is_some_and(Value::is_object) => Ok(map),
        _ => Err(format!("Kho sản phẩm không hợp lệ: {}", path.display())),
    }
}

/// Ghi nguyên tử: viết file tạm rồi đổi tên.
pub fn save_catalog(path: &Path, catalog: &mut Map<String, Value>) -> Result<PathBuf, String> {
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    catalog.insert("schema_version".into(), Value::from(SCHEMA_VERSION));
    catalog.insert("updated_at".into(), Value::from(crate::pytime::now_utc().isoformat()));
    let temporary = path.with_file_name(format!("{}.tmp-{}", path.file_name().unwrap().to_string_lossy(), std::process::id()));
    let data = dumps_indent(&sort_keys(&Value::Object(catalog.clone())), 2) + "\n";
    {
        let mut handle = std::fs::File::create(&temporary).map_err(|e| e.to_string())?;
        handle.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        handle.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&temporary, path).map_err(|e| e.to_string())?;
    Ok(path.to_path_buf())
}

/// Thay kho bằng trọn bộ bản ghi List đã hợp nhất 枝番 của một kỳ.
pub fn merge_into_catalog(catalog: &mut Map<String, Value>, records: &[ListRecord], issue: &str, snapshot_id: &str) -> CatalogUpdate {
    if !catalog.get("products").is_some_and(Value::is_object) {
        catalog.insert("products".into(), Value::Object(Map::new()));
    }
    let stored_issue = text(catalog.get("issue"));
    let products_snapshot = catalog["products"].as_object().unwrap().clone();
    let previous = if !stored_issue.is_empty() {
        stored_issue
    } else {
        let issues: std::collections::BTreeSet<String> =
            products_snapshot.values().map(|e| text(e.get("source").and_then(|s| s.get("issue")))).filter(|s| !s.is_empty()).collect();
        issues.into_iter().collect::<Vec<_>>().join(",")
    };
    let mut update = CatalogUpdate { issue: previous.clone(), previous_issue: previous, ..Default::default() };
    let mut incoming: Vec<(String, Value)> = Vec::new();
    let mut cancelled: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut incoming_end = String::new();
    let mut incoming_stamp: Stamp = None;
    for record in records {
        let key = catalog_key(record);
        let entry = record_to_entry(record, issue, snapshot_id);
        let end = text(entry.get("period").and_then(|p| p.get("end")));
        if end > incoming_end {
            incoming_end = end;
        }
        incoming_stamp = incoming_stamp.max(tiebreak(&entry));
        // Dấu X hoặc gạch hết dải 201–304 đều là lệnh hủy: không lưu vào kho.
        if record.cancelled_any() {
            update.skipped_cancelled += 1;
            cancelled.insert(key);
            continue;
        }
        match incoming.iter_mut().find(|(k, _)| *k == key) {
            None => incoming.push((key, entry)),
            Some((_, current)) => match tiebreak(&entry).cmp(&tiebreak(current)) {
                Ordering::Greater => *current = entry,
                Ordering::Equal if price_of(&entry) != price_of(current) => update.conflicts.push(format!(
                    "{key}: giá {} vs {} trong cùng kỳ {}",
                    price_repr(&price_of(current)),
                    price_repr(&price_of(&entry)),
                    if issue.is_empty() { "?" } else { issue }
                )),
                _ => {}
            },
        }
    }
    for (key, _) in &incoming {
        cancelled.remove(key);
    }
    if !products_snapshot.is_empty() {
        let stored_end = text(catalog.get("period_end"));
        let current_end = if !stored_end.is_empty() {
            stored_end
        } else {
            products_snapshot.values().map(|e| text(e.get("period").and_then(|p| p.get("end")))).max().unwrap_or_default()
        };
        let current_stamp = products_snapshot.values().map(tiebreak).max().flatten();
        if incoming_end.is_empty() {
            update.skipped_no_period = incoming.len() as i64;
            return finish(update, &products_snapshot);
        }
        if (incoming_end.clone(), incoming_stamp.clone()) < (current_end, current_stamp) {
            update.skipped_older = incoming.len() as i64;
            return finish(update, &products_snapshot);
        }
    }
    update.added = incoming.iter().filter(|(k, _)| !products_snapshot.contains_key(k)).count() as i64;
    update.replaced = incoming.iter().filter(|(k, _)| products_snapshot.contains_key(k)).count() as i64;
    let gone: Vec<&String> = products_snapshot.keys().filter(|k| !incoming.iter().any(|(i, _)| i == *k)).collect();
    update.removed = gone.len() as i64;
    update.removed_cancelled = gone.iter().filter(|k| cancelled.contains(**k)).count() as i64;
    let products: Map<String, Value> = incoming.into_iter().collect();
    catalog.insert("products".into(), Value::Object(products.clone()));
    catalog.insert("issue".into(), Value::from(issue));
    catalog.insert("snapshot_id".into(), Value::from(snapshot_id));
    catalog.insert("period_end".into(), Value::from(incoming_end));
    update.issue = issue.to_string();
    finish(update, &products)
}

/// Đường dẫn file lưu trữ riêng của một kỳ: `<thư mục kho>/archive/<kỳ>.json`.
pub fn issue_archive_path(catalog_path: &Path, issue: &str) -> Option<PathBuf> {
    let safe: String = issue.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    if safe.is_empty() {
        return None;
    }
    Some(catalog_path.parent().unwrap_or(Path::new(".")).join("archive").join(format!("{safe}.json")))
}

/// Đóng gói trọn bộ sản phẩm của MỘT kỳ vào file riêng (cùng định dạng `products.json`).
///
/// Khác kho hiện hành: không so kỳ mới/cũ và không xóa kỳ khác — mỗi kỳ một file, nạp lại
/// kỳ nào thì chỉ thay file của kỳ đó.
pub fn save_issue_archive(catalog_path: &Path, records: &[ListRecord], issue: &str, snapshot_id: &str) -> Result<Option<(PathBuf, CatalogUpdate)>, String> {
    let Some(path) = issue_archive_path(catalog_path, issue) else { return Ok(None) };
    let mut archive = empty_catalog();
    let update = merge_into_catalog(&mut archive, records, issue, snapshot_id);
    save_catalog(&path, &mut archive)?;
    Ok(Some((path, update)))
}

fn finish(mut update: CatalogUpdate, products: &Map<String, Value>) -> CatalogUpdate {
    let mut seen: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for entry in products.values() {
        let name_key = text(entry.get("name_key"));
        if !name_key.is_empty() {
            *seen.entry(name_key).or_default() += 1;
        }
    }
    update.duplicate_name_keys = seen.values().filter(|c| **c > 1).count() as i64;
    update
}
