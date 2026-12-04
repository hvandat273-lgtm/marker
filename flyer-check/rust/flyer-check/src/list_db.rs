//! List tích lũy theo kỳ (người dùng chốt 2026-10-14): `store/catalog/list-db/<kỳ>.json` giữ mọi file List đã
//! kiểm của một kỳ (bản PDF gốc nằm trong `objects/`) cùng toàn bộ bản ghi đã đọc, để kiểm tờ rơi mới khi List
//! chỉ về 2–3 file: List đã lưu + List mới gộp theo luật 枝番 / giờ in như khi đính kèm đủ mọi file.
//!
//! Luật (người dùng chốt 2026-10-14):
//! - mã có trong List cũ mà file mới không nhắc tới (không X hủy) → giữ;
//! - hai file cùng một lượt in (cùng dấu `YO<yyyymmddHHMM>` trong tên) → file nạp sau thay file trước, nhưng chỉ khi
//!   file nạp sau ĐỦ trang; file thiếu trang là phần con của file đã lưu cùng lượt in (1010 済 119/212 trang ⊂
//!   _IY不要分 212 trang) → giữ file đủ trang, bỏ file thiếu (cùng luật "file con" Stage 0 mục 7 của prompt chính);
//! - file thiếu trang (`N of M` không đủ, vd file ghép tay まとめ) → không lưu, ghi vào `rejected` để lần sau còn cảnh báo;
//! - file đã gỡ bằng `list-db --remove` → ghi vào `removed`, không tự lưu lại;
//! - chương trình ghi file này, AI không tự sửa.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::hashing::sha256_file;
use crate::merge::merge_records;
use crate::models::{file_name, ListRecord};
use crate::pytime::now_utc;
use crate::pyvalue::object;
use crate::snapshots::{record_from_row, record_row, SnapshotStore, PARSER_CACHE_VERSION};

pub const SCHEMA: i64 = 1;
/// Khoá ghi cũ hơn mức này coi là của tiến trình đã chết (lưu chỉ mất vài giây; đọc lại khi đổi bộ đọc < 1 phút).
const LOCK_STALE_SECONDS: u64 = 300;
/// Thư mục bản sao tạm cũ hơn mức này (exe bị dừng giữa chừng) được dọn ở lần sau.
const TEMP_STALE_SECONDS: u64 = 12 * 3600;

static PRINT_KEY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"YO(\d{12})").unwrap());

/// Dấu lượt in trong tên file List: `1010号YO202609021800済.pdf` → `202609021800`.
pub fn print_key(name: &str) -> Option<String> {
    PRINT_KEY_RE.captures(&crate::normalize::nfkc(name)).map(|c| c[1].to_string())
}

pub fn db_path(store: &SnapshotStore, issue: &str) -> PathBuf {
    store.root.join("catalog").join("list-db").join(format!("{issue}.json"))
}

/// Phiên bản bộ đọc List: hằng số cache + dấu vân tay mã nguồn bộ đọc.
pub fn parser_version() -> String {
    format!("{PARSER_CACHE_VERSION}+{}", crate::list_parser::pdf_list::parser_fingerprint())
}

/// Một file List đã lưu.
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub name: String,
    pub sha256: String,
    pub object_path: String,
    pub print_key: String,
    pub added_at: String,
    pub records: Vec<Value>,
}

impl Source {
    fn from_value(value: &Value) -> Source {
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        Source {
            name: text("name"),
            sha256: text("sha256"),
            object_path: text("object_path"),
            print_key: text("print_key"),
            added_at: text("added_at"),
            records: value.get("records").and_then(Value::as_array).cloned().unwrap_or_default(),
        }
    }

    fn to_value(&self) -> Value {
        let pages: BTreeSet<i64> = self.records.iter().filter_map(|r| r.get("page_no").and_then(Value::as_i64)).collect();
        object([
            ("name", Value::from(self.name.clone())),
            ("sha256", Value::from(self.sha256.clone())),
            ("object_path", Value::from(self.object_path.clone())),
            ("print_key", Value::from(self.print_key.clone())),
            ("added_at", Value::from(self.added_at.clone())),
            ("pages", Value::from(pages.into_iter().collect::<Vec<_>>())),
            ("records", Value::Array(self.records.clone())),
        ])
    }
}

/// File không lưu (thiếu trang) hoặc đã gỡ: `{name, sha256, print_key, reason, at}`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub name: String,
    pub sha256: String,
    pub print_key: String,
    pub reason: String,
    pub at: String,
}

impl Mark {
    fn from_value(value: &Value) -> Mark {
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        Mark { name: text("name"), sha256: text("sha256"), print_key: text("print_key"), reason: text("reason"), at: text("at") }
    }

    fn to_value(&self) -> Value {
        object([
            ("name", Value::from(self.name.clone())),
            ("sha256", Value::from(self.sha256.clone())),
            ("print_key", Value::from(self.print_key.clone())),
            ("reason", Value::from(self.reason.clone())),
            ("at", Value::from(self.at.clone())),
        ])
    }
}

#[derive(Clone, Debug, Default)]
pub struct ListDb {
    pub issue: String,
    pub parser_version: String,
    pub updated_at: String,
    pub sources: Vec<Source>,
    /// File thiếu trang không lưu được — lần kiểm `--list-db` sau còn cảnh báo kỳ này từng có file bị loại.
    pub rejected: Vec<Mark>,
    /// File đã gỡ bằng `list-db --remove` — không tự lưu lại khi được đính kèm lần nữa.
    pub removed: Vec<Mark>,
}

impl ListDb {
    pub fn load(store: &SnapshotStore, issue: &str) -> Result<Option<ListDb>, String> {
        let path = db_path(store, issue);
        if !path.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let payload: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", path.display()))?;
        let found = payload.get("issue").and_then(Value::as_str).unwrap_or("");
        if found != issue {
            return Err(format!("{} ghi kỳ {found}, không phải kỳ {issue}", path.display()));
        }
        let marks = |key: &str| payload.get(key).and_then(Value::as_array).map(|a| a.iter().map(Mark::from_value).collect()).unwrap_or_default();
        Ok(Some(ListDb {
            issue: issue.to_string(),
            parser_version: payload.get("parser_version").and_then(Value::as_str).unwrap_or("").to_string(),
            updated_at: payload.get("updated_at").and_then(Value::as_str).unwrap_or("").to_string(),
            sources: payload.get("sources").and_then(Value::as_array).map(|a| a.iter().map(Source::from_value).collect()).unwrap_or_default(),
            rejected: marks("rejected"),
            removed: marks("removed"),
        }))
    }

    /// Mọi bản ghi thô của các file đã lưu.
    pub fn raw_records(&self) -> Vec<ListRecord> {
        self.sources.iter().flat_map(|s| s.records.iter().map(record_from_row)).collect()
    }

    /// Danh sách sản phẩm hiệu lực (bản 枝番 / giờ in thắng của mỗi mã List, gồm cả mã X hủy kèm cờ `cancelled`).
    pub fn products(&self) -> Vec<ListRecord> {
        merge_records(&self.raw_records()).records()
    }

    fn to_value(&self) -> Value {
        let products = self.products();
        let cancelled = products.iter().filter(|r| r.cancelled_any()).count();
        object([
            ("schema", Value::from(SCHEMA)),
            ("issue", Value::from(self.issue.clone())),
            ("parser_version", Value::from(self.parser_version.clone())),
            ("updated_at", Value::from(self.updated_at.clone())),
            (
                "rules",
                Value::from("List tích lũy theo kỳ: mã file mới không nhắc tới thì giữ; cùng dấu YO (lượt in) thì file nạp sau (đủ trang) thay file trước; file thiếu trang không lưu (ghi ở rejected); file đã gỡ ghi ở removed; bản 枝番/giờ in lớn hơn thắng; X hủy mới loại mã. Do flyer-check ghi, không sửa tay."),
            ),
            (
                "summary",
                object([
                    ("sources", Value::from(self.sources.len())),
                    ("products", Value::from(products.len())),
                    ("cancelled", Value::from(cancelled)),
                    ("rejected", Value::from(self.rejected.len())),
                    ("removed", Value::from(self.removed.len())),
                ]),
            ),
            ("sources", Value::Array(self.sources.iter().map(Source::to_value).collect())),
            ("rejected", Value::Array(self.rejected.iter().map(Mark::to_value).collect())),
            ("removed", Value::Array(self.removed.iter().map(Mark::to_value).collect())),
            ("products", Value::Array(products.iter().map(record_row).collect())),
        ])
    }

    fn write(&self, store: &SnapshotStore) -> Result<PathBuf, String> {
        let path = db_path(store, &self.issue);
        SnapshotStore::atomic_json(&path, &self.to_value()).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// Mô tả ngắn cho báo cáo: `5 file (YO202609281200…YO202610011200), 109 SP`.
    pub fn describe(&self) -> String {
        let keys: Vec<&str> = self.sources.iter().map(|s| s.print_key.as_str()).filter(|k| !k.is_empty()).collect();
        let span = match (keys.iter().min(), keys.iter().max()) {
            (Some(a), Some(b)) if a != b => format!(" (YO{a}…YO{b})"),
            (Some(a), _) => format!(" (YO{a})"),
            _ => String::new(),
        };
        format!("{} file{span}, {} SP", self.sources.len(), self.products().len())
    }
}

/// Thư mục tạm chứa bản sao PDF đã lưu mang lại đúng tên gốc (tên file quyết định kỳ, lượt in và `source_file`).
#[derive(Debug)]
pub struct Materialized {
    pub dir: PathBuf,
}

impl Drop for Materialized {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn older_than(path: &Path, seconds: u64) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| std::time::SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age.as_secs() > seconds)
}

fn materialize_dir(tag: &str) -> Result<Materialized, String> {
    let parent = std::env::temp_dir().join("flyer-check-list-db");
    // Dọn bản sao của lần chạy bị dừng giữa chừng (Drop không chạy khi tiến trình bị kill).
    if let Ok(entries) = std::fs::read_dir(&parent) {
        for entry in entries.flatten() {
            if older_than(&entry.path(), TEMP_STALE_SECONDS) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    let dir = parent.join(format!("{tag}-{}-{}", std::process::id(), now_utc().utc().and_utc().timestamp_nanos_opt().unwrap_or(0)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(Materialized { dir })
}

fn copy_out(store: &SnapshotStore, source: &Source, dir: &Path) -> Result<PathBuf, String> {
    let from = store.root.join(&source.object_path);
    if !from.is_file() {
        return Err(format!("Thiếu bản PDF đã lưu của {} ({})", source.name, from.display()));
    }
    let to = dir.join(&source.name);
    std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(to)
}

/// Tên các file có lỗi `N of M` (thiếu / trùng trang) trong danh sách lỗi của `validate_page_sequences`.
fn partial_names(page_issues: &[String], names: &[String]) -> BTreeSet<String> {
    names.iter().filter(|n| page_issues.iter().any(|p| p.starts_with(&format!("{n}:")) || p.starts_with(&format!("{n} (")))).cloned().collect()
}

/// Kết quả gộp List đã lưu vào lần kiểm.
#[derive(Debug, Default)]
pub struct Expansion {
    /// Mọi file dùng cho lần kiểm: file đính kèm (trừ file con thiếu trang) + bản sao file đã lưu.
    pub files: Vec<PathBuf>,
    /// Tên các file lấy từ List đã lưu.
    pub from_db: Vec<String>,
    /// File đã lưu bị file đính kèm (đủ trang) cùng lượt in thay: (cũ, mới).
    pub replaced: Vec<(String, String)>,
    /// File đính kèm thiếu trang bị bỏ vì file đã lưu cùng lượt in đủ trang: (giữ, bỏ).
    pub kept_over_partial: Vec<(String, String)>,
    /// File đính kèm đã có sẵn trong List đã lưu (cùng sha256), vd lần chạy lại `--ai-review`.
    pub attached_already_saved: Vec<String>,
    /// Kỳ chưa có List đã lưu: lần kiểm chỉ dùng file đính kèm.
    pub empty_db: bool,
    /// File từng bị loại khỏi List đã lưu vì thiếu trang (kèm lý do).
    pub rejected: Vec<(String, String)>,
    /// Mô tả List đã lưu trước lần này (không tính file đính kèm).
    pub describe: String,
    pub holder: Option<Materialized>,
}

/// `--list-db`: file đính kèm + mọi file đã lưu của kỳ (bỏ file trùng sha; file đã lưu cùng lượt in với file đính
/// kèm đủ trang thì bị thay; file đính kèm thiếu trang là phần con của file đã lưu thì bỏ file đính kèm).
pub fn expand(store: &SnapshotStore, issue: &str, explicit: &[PathBuf]) -> Result<Expansion, String> {
    expand_with(store, issue, explicit, &|paths| crate::list_parser::parse_list_sources(paths, true))
}

/// `expand` với bộ đọc List truyền vào (chỉ dùng để kiểm `N of M` của file đính kèm): 掲載商品リスト truyền lại bản ghi
/// đã đọc của file đính kèm, test dùng bộ đọc giả.
pub fn expand_with(store: &SnapshotStore, issue: &str, explicit: &[PathBuf], read: &dyn Fn(&[PathBuf]) -> Result<Vec<ListRecord>, String>) -> Result<Expansion, String> {
    let db = ListDb::load(store, issue)?;
    let Some(db) = db.filter(|d| !d.sources.is_empty()) else {
        if explicit.is_empty() {
            return Err(format!("Chưa có List đã lưu cho kỳ {issue} ({}) và không có file List đính kèm", db_path(store, issue).display()));
        }
        return Ok(Expansion { files: explicit.to_vec(), empty_db: true, describe: String::new(), ..Default::default() });
    };
    // Kiểm `N of M` của file đính kèm trước khi quyết định thay (bộ đọc có cache theo sha nên lần đọc sau không tốn thêm).
    let names: Vec<String> = explicit.iter().map(|p| file_name(&p.to_string_lossy())).collect();
    let partial = if explicit.is_empty() {
        BTreeSet::new()
    } else {
        let records = read(explicit)?;
        partial_names(&crate::list_parser::validate_page_sequences(&records), &names)
    };
    let mut attached: Vec<(String, String, String, PathBuf)> = Vec::new();
    for (path, name) in explicit.iter().zip(&names) {
        let sha = sha256_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        attached.push((print_key(name).unwrap_or_default(), sha, name.clone(), path.clone()));
    }
    let holder = materialize_dir(issue)?;
    let mut out = Expansion { rejected: db.rejected.iter().map(|m| (m.name.clone(), m.reason.clone())).collect(), ..Default::default() };
    let mut dropped_attached: BTreeSet<String> = BTreeSet::new();
    let mut used_db: Vec<PathBuf> = Vec::new();
    for source in &db.sources {
        if let Some((_, _, name, _)) = attached.iter().find(|(_, sha, _, _)| *sha == source.sha256) {
            out.attached_already_saved.push(name.clone());
            continue;
        }
        let same: Vec<&(String, String, String, PathBuf)> =
            attached.iter().filter(|(key, _, name, _)| (!source.print_key.is_empty() && *key == source.print_key) || *name == source.name).collect();
        if same.is_empty() {
            used_db.push(copy_out(store, source, &holder.dir)?);
            out.from_db.push(source.name.clone());
            continue;
        }
        if same.iter().all(|(_, _, name, _)| partial.contains(name)) {
            // File đính kèm thiếu trang không thay được file đủ trang đã lưu.
            used_db.push(copy_out(store, source, &holder.dir)?);
            out.from_db.push(source.name.clone());
            for (_, _, name, _) in same {
                dropped_attached.insert(name.clone());
                out.kept_over_partial.push((source.name.clone(), name.clone()));
            }
            continue;
        }
        for (_, _, name, _) in same.iter().filter(|(_, _, name, _)| !partial.contains(name)) {
            out.replaced.push((source.name.clone(), name.clone()));
        }
    }
    out.files = attached.iter().filter(|(_, _, name, _)| !dropped_attached.contains(name)).map(|(_, _, _, path)| path.clone()).collect();
    out.files.extend(used_db);
    let mut before = db.clone();
    before.sources.retain(|s| !attached.iter().any(|(_, sha, _, _)| *sha == s.sha256));
    out.describe = before.describe();
    out.holder = Some(holder);
    Ok(out)
}

/// Kết quả lưu vào List đã lưu.
#[derive(Debug, Default)]
pub struct SaveOutcome {
    pub path: PathBuf,
    pub added: Vec<String>,
    pub replaced: Vec<(String, String)>,
    pub skipped: Vec<(String, String)>,
    pub refreshed: bool,
    pub sources: usize,
    pub products: usize,
}

impl SaveOutcome {
    pub fn as_value(&self) -> Value {
        object([
            ("path", Value::from(self.path.to_string_lossy().into_owned())),
            ("added", Value::from(self.added.clone())),
            ("replaced", Value::Array(self.replaced.iter().map(|(a, b)| object([("old", Value::from(a.clone())), ("new", Value::from(b.clone()))])).collect())),
            ("skipped", Value::Array(self.skipped.iter().map(|(a, b)| object([("file", Value::from(a.clone())), ("reason", Value::from(b.clone()))])).collect())),
            ("refreshed", Value::from(self.refreshed)),
            ("sources", Value::from(self.sources)),
            ("products", Value::from(self.products)),
        ])
    }
}

/// Khoá ghi riêng của List đã lưu theo kỳ; khoá cũ hơn `LOCK_STALE_SECONDS` (exe bị dừng giữa chừng) thì bỏ.
pub struct DbLock(PathBuf);

impl Drop for DbLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn lock(store: &SnapshotStore, issue: &str) -> Result<DbLock, String> {
    let dir = store.root.join("locks");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{issue}.list-db.lock"));
    for _ in 0..100 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let _ = std::io::Write::write_all(&mut file, format!("{{\"pid\": {}}}", std::process::id()).as_bytes());
                return Ok(DbLock(path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if older_than(&path, LOCK_STALE_SECONDS) {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Err(format!("List đã lưu kỳ {issue} đang được ghi bởi tiến trình khác ({})", path.display()))
}

/// Đọc lại bản ghi của các file đã lưu khi bộ đọc List đổi (bản ghi cũ có thể thiếu trường mới). Trả `true` nếu đã đọc lại.
fn refresh(store: &SnapshotStore, db: &mut ListDb) -> Result<bool, String> {
    let current = parser_version();
    if db.parser_version == current {
        return Ok(false);
    }
    if db.sources.is_empty() {
        db.parser_version = current;
        return Ok(false);
    }
    // Chỉ đọc lại file PDF bằng bộ đọc PDF: kho của 掲載商品リスト còn lưu List dạng Excel (.xlsx, `list_xlsx`), bản ghi của
    // file đó giữ nguyên (list-alloc luôn đọc lại file Excel từ bản PDF/Excel gốc trong kho, không dùng bản ghi này).
    let is_pdf = |s: &Source| s.name.to_ascii_lowercase().ends_with(".pdf");
    let holder = materialize_dir(&format!("{}-refresh", db.issue))?;
    let paths: Vec<PathBuf> = db.sources.iter().filter(|s| is_pdf(s)).map(|s| copy_out(store, s, &holder.dir)).collect::<Result<_, _>>()?;
    let records = if paths.is_empty() { Vec::new() } else { crate::list_parser::parse_list_sources(&paths, true)? };
    for source in db.sources.iter_mut().filter(|s| is_pdf(s)) {
        source.records = records.iter().filter(|r| r.source_file == source.name).map(|r| row_for(r, &db.issue)).collect();
    }
    db.parser_version = current;
    Ok(true)
}

fn row_for(record: &ListRecord, issue: &str) -> Value {
    let mut record = record.clone();
    record.issue = issue.to_string();
    record.snapshot_id = String::new();
    record_row(&record)
}

/// Lưu các file List của lần kiểm vào List đã lưu của kỳ. `raw_records` là bản ghi thô (chưa gộp 枝番) với
/// `source_file` là tên file gốc; `page_issues` là kết quả kiểm `N of M` của đúng các bản ghi đó.
pub fn save(store: &SnapshotStore, issue: &str, files: &[PathBuf], raw_records: &[ListRecord], page_issues: &[String]) -> Result<SaveOutcome, String> {
    let _lock = lock(store, issue)?;
    let mut db = ListDb::load(store, issue)?.unwrap_or_else(|| ListDb { issue: issue.to_string(), ..Default::default() });
    let mut outcome = SaveOutcome { refreshed: refresh(store, &mut db)?, ..Default::default() };
    let mut changed = outcome.refreshed;
    let names: Vec<String> = files.iter().map(|p| file_name(&p.to_string_lossy())).collect();
    let partial = partial_names(page_issues, &names);
    for (path, name) in files.iter().zip(&names) {
        let name = name.clone();
        let named_issue = crate::datapaths::list_file_issue(path);
        if !named_issue.is_empty() && named_issue != issue {
            outcome.skipped.push((name, format!("tên file không thuộc kỳ {issue}")));
            continue;
        }
        let sha = sha256_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if db.sources.iter().any(|s| s.sha256 == sha) {
            continue;
        }
        if db.removed.iter().any(|m| m.sha256 == sha) {
            outcome.skipped.push((name, "đã gỡ theo yêu cầu (list-db --remove)".into()));
            continue;
        }
        let key = print_key(&name).unwrap_or_default();
        if partial.contains(&name) {
            let problem = page_issues.iter().find(|p| p.starts_with(&format!("{name}:")) || p.starts_with(&format!("{name} ("))).cloned().unwrap_or_default();
            let covered = db.sources.iter().find(|s| !key.is_empty() && s.print_key == key).map(|s| s.name.clone());
            match covered {
                // File con thiếu trang của file đủ trang đã lưu cùng lượt in: không phải dấu hiệu thiếu List.
                Some(full) => outcome.skipped.push((name, format!("List thiếu trang, là phần con của {full} đã lưu cùng lượt in"))),
                None => {
                    let reason = format!("List thiếu trang — {problem}");
                    if !db.rejected.iter().any(|m| m.sha256 == sha) {
                        db.rejected.push(Mark { name: name.clone(), sha256: sha.clone(), print_key: key.clone(), reason: reason.clone(), at: now_utc().isoformat() });
                        changed = true;
                    }
                    outcome.skipped.push((name, reason));
                }
            }
            continue;
        }
        let records: Vec<Value> = raw_records.iter().filter(|r| r.source_file == name).map(|r| row_for(r, issue)).collect();
        if records.is_empty() {
            outcome.skipped.push((name, "không đọc được trang List nào".into()));
            continue;
        }
        let object = store.store_object(path).map_err(|e| e.to_string())?;
        let mut dropped: Vec<String> = Vec::new();
        db.sources.retain(|s| {
            let same = (!key.is_empty() && s.print_key == key) || s.name == name;
            if same {
                dropped.push(s.name.clone());
            }
            !same
        });
        for old in dropped {
            outcome.replaced.push((old, name.clone()));
        }
        // File đủ trang cùng lượt in / cùng tên thay cho mục "thiếu trang" cũ.
        db.rejected.retain(|m| !((!key.is_empty() && m.print_key == key) || m.name == name));
        db.sources.push(Source {
            name: name.clone(),
            sha256: sha,
            object_path: object.get("object_path").and_then(Value::as_str).unwrap_or("").to_string(),
            print_key: key,
            added_at: now_utc().isoformat(),
            records,
        });
        outcome.added.push(name);
        changed = true;
    }
    if changed {
        db.updated_at = now_utc().isoformat();
        outcome.path = db.write(store)?;
    } else {
        outcome.path = db_path(store, issue);
    }
    outcome.sources = db.sources.len();
    outcome.products = db.products().len();
    Ok(outcome)
}

/// Gỡ một file đã lưu (theo tên hoặc sha256) — dùng khi đã nạp nhầm file; file đó không tự lưu lại sau này.
pub fn remove(store: &SnapshotStore, issue: &str, which: &str) -> Result<Vec<String>, String> {
    let _lock = lock(store, issue)?;
    let Some(mut db) = ListDb::load(store, issue)? else { return Err(format!("Chưa có List đã lưu cho kỳ {issue}")) };
    let mut removed = Vec::new();
    let mut marks = Vec::new();
    db.sources.retain(|s| {
        let hit = s.name == which || s.sha256 == which || (which.len() >= 12 && s.sha256.starts_with(which));
        if hit {
            removed.push(s.name.clone());
            marks.push(Mark { name: s.name.clone(), sha256: s.sha256.clone(), print_key: s.print_key.clone(), reason: "list-db --remove".into(), at: now_utc().isoformat() });
        }
        !hit
    });
    if removed.is_empty() {
        return Err(format!("Không có file {which} trong List đã lưu kỳ {issue}"));
    }
    db.removed.extend(marks);
    db.updated_at = now_utc().isoformat();
    db.write(store)?;
    Ok(removed)
}

/// Dựng List đã lưu của kỳ từ mọi file List đã nạp vào kho (theo thứ tự nạp; cùng lượt in thì file nạp sau thắng).
pub fn import_store(store: &SnapshotStore, issue: &str) -> Result<SaveOutcome, String> {
    let snapshots = store.list(Some(issue)).map_err(|e| e.to_string())?;
    let holder = materialize_dir(&format!("{issue}-import"))?;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut files: Vec<PathBuf> = Vec::new();
    let mut ordered: Vec<_> = snapshots.iter().collect();
    ordered.sort_by(|a, b| a.received_at.utc().cmp(&b.received_at.utc()).then(a.revision.cmp(&b.revision)));
    for snapshot in ordered {
        let paths = store.source_paths(snapshot).map_err(|e| e.to_string())?;
        for (path, name) in paths.iter().zip(&snapshot.source_names) {
            let sha = sha256_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
            if !seen.insert(sha) {
                continue;
            }
            let target = holder.dir.join(format!("{:03}", files.len()));
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            let copy = target.join(name);
            std::fs::copy(path, &copy).map_err(|e| format!("{}: {e}", copy.display()))?;
            files.push(copy);
        }
    }
    if files.is_empty() {
        return Err(format!("Kho chưa có file List nào của kỳ {issue}"));
    }
    let records = crate::list_parser::parse_list_sources(&files, true)?;
    let issues = crate::list_parser::validate_page_sequences(&records);
    save(store, issue, &files, &records, &issues)
}

/// Tóm tắt cho lệnh `list-db`.
pub fn summary(store: &SnapshotStore, issue: &str) -> Result<Value, String> {
    let Some(db) = ListDb::load(store, issue)? else { return Err(format!("Chưa có List đã lưu cho kỳ {issue}")) };
    let products = db.products();
    let mut out = Map::new();
    out.insert("issue".into(), Value::from(issue));
    out.insert("path".into(), Value::from(db_path(store, issue).to_string_lossy().into_owned()));
    out.insert("parser_version".into(), Value::from(db.parser_version.clone()));
    out.insert("updated_at".into(), Value::from(db.updated_at.clone()));
    out.insert(
        "sources".into(),
        Value::Array(
            db.sources
                .iter()
                .map(|s| object([("name", Value::from(s.name.clone())), ("sha256", Value::from(s.sha256.clone())), ("print_key", Value::from(s.print_key.clone())), ("pages", Value::from(s.records.len())), ("added_at", Value::from(s.added_at.clone()))]))
                .collect(),
        ),
    );
    out.insert("rejected".into(), Value::Array(db.rejected.iter().map(Mark::to_value).collect()));
    out.insert("removed".into(), Value::Array(db.removed.iter().map(Mark::to_value).collect()));
    out.insert("products".into(), Value::from(products.len()));
    out.insert("cancelled".into(), Value::from(products.iter().filter(|r| r.cancelled_any()).count()));
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(tag: &str) -> SnapshotStore {
        let dir = std::env::temp_dir().join(format!("flyer-check-list-db-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        SnapshotStore::new(&dir)
    }

    fn pdf(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("%PDF-1.4\n% {body}\n")).unwrap();
        path
    }

    fn record(file: &str, list_no: &str, edaban: i64, page: i64, total: i64, price: i64) -> ListRecord {
        let mut r = ListRecord::new(list_no.into(), edaban, format!("商品{list_no}"));
        r.store_pattern_no = "6524".into();
        r.source_file = file.into();
        r.page_no = page;
        r.page_total = total;
        r.page_index = page;
        r.price_ex = Some(price);
        r.price_in = Some(price + 8);
        r
    }

    #[test]
    fn print_key_reads_yo_stamp() {
        assert_eq!(print_key("1010号YO202609021800済.pdf").as_deref(), Some("202609021800"));
        assert_eq!(print_key("1010号YO202609021800_IY不要分.pdf").as_deref(), Some("202609021800"));
        assert_eq!(print_key("1121号まとめ.pdf"), None);
    }

    /// Lưu cộng dồn: file mới thêm, file trùng sha bỏ qua, mã cũ không nhắc tới vẫn giữ, bản 枝番 mới thắng;
    /// cùng lượt in (đủ trang) thì file nạp sau thay; file thiếu trang không lưu mà ghi vào `rejected`;
    /// file đủ trang sau đó thay mục `rejected`; file đã gỡ không tự lưu lại.
    #[test]
    fn save_accumulates_and_applies_rules() {
        let store = temp_store("save");
        let dir = store.root.join("in");
        std::fs::create_dir_all(&dir).unwrap();
        let a = pdf(&dir, "1104号YO202609281200.pdf", "a");
        let b = pdf(&dir, "1104号YO202610131200.pdf", "b");
        let first = vec![record("1104号YO202609281200.pdf", "0001", 0, 1, 2, 100), record("1104号YO202609281200.pdf", "0002", 0, 2, 2, 200)];
        let out = save(&store, "1104", &[a.clone()], &first, &[]).unwrap();
        assert_eq!((out.added.len(), out.sources, out.products), (1, 1, 2));
        let second = vec![record("1104号YO202610131200.pdf", "0002", 1, 1, 1, 250)];
        let out = save(&store, "1104", &[a.clone(), b.clone()], &[first.clone(), second].concat(), &[]).unwrap();
        assert_eq!((out.added, out.sources, out.products), (vec!["1104号YO202610131200.pdf".to_string()], 2, 2));
        let db = ListDb::load(&store, "1104").unwrap().unwrap();
        let products = db.products();
        let p2 = products.iter().find(|r| r.list_no == "0002").unwrap();
        assert_eq!((p2.edaban, p2.price_ex), (1, Some(250)));
        assert!(products.iter().any(|r| r.list_no == "0001"));
        let a2 = pdf(&dir, "1104号YO202609281200_IY不要分.pdf", "a2");
        let redo = vec![record("1104号YO202609281200_IY不要分.pdf", "0001", 0, 1, 1, 120)];
        let out = save(&store, "1104", &[a2], &redo, &[]).unwrap();
        assert_eq!(out.replaced, vec![("1104号YO202609281200.pdf".to_string(), "1104号YO202609281200_IY不要分.pdf".to_string())]);
        assert_eq!(out.sources, 2);
        // File thiếu trang không thuộc lượt in đã lưu → không lưu, ghi `rejected`.
        let c = pdf(&dir, "1104号まとめ.pdf", "c");
        let partial = vec![record("1104号まとめ.pdf", "0003", 0, 1, 3, 300)];
        let issues = vec!["1104号まとめ.pdf: thiếu trang [2, 3], số trang trùng=0".to_string()];
        let out = save(&store, "1104", &[c], &partial, &issues).unwrap();
        assert!(out.added.is_empty() && out.skipped.len() == 1, "{out:?}");
        assert_eq!(ListDb::load(&store, "1104").unwrap().unwrap().rejected.len(), 1);
        // File thiếu trang cùng lượt in với file đủ trang đã lưu → phần con, không ghi `rejected`.
        let sub = pdf(&dir, "1104号YO202610131200済.pdf", "sub");
        let sub_rows = vec![record("1104号YO202610131200済.pdf", "0002", 1, 1, 2, 250)];
        let out = save(&store, "1104", &[sub], &sub_rows, &["1104号YO202610131200済.pdf: thiếu trang [2], số trang trùng=0".into()]).unwrap();
        assert!(out.skipped[0].1.contains("phần con"), "{out:?}");
        assert_eq!(ListDb::load(&store, "1104").unwrap().unwrap().rejected.len(), 1);
        // Gỡ rồi đính kèm lại → không tự lưu lại.
        remove(&store, "1104", "1104号YO202610131200.pdf").unwrap();
        let again = vec![record("1104号YO202610131200.pdf", "0002", 1, 1, 1, 250)];
        let out = save(&store, "1104", &[b], &again, &[]).unwrap();
        assert!(out.added.is_empty() && out.skipped[0].1.contains("đã gỡ"), "{out:?}");
        let _ = std::fs::remove_dir_all(&store.root);
    }

    /// `--list-db`: file đính kèm + bản sao các file đã lưu mang đúng tên gốc; file cùng lượt in với file đính kèm
    /// bị thay; kỳ chưa có List đã lưu → chỉ file đính kèm kèm cờ `empty_db`; không có gì → lỗi.
    #[test]
    fn expand_adds_stored_files_with_original_names() {
        let store = temp_store("expand");
        assert!(expand(&store, "1104", &[]).is_err());
        let dir = store.root.join("in");
        std::fs::create_dir_all(&dir).unwrap();
        let a = pdf(&dir, "1104号YO202609281200.pdf", "a");
        let b = pdf(&dir, "1104号YO202609291400.pdf", "b");
        let empty = expand(&store, "1104", &[a.clone()]);
        // File giả không phải PDF thật: bộ đọc lỗi khi đọc → expand trả lỗi; kỳ trống không cần đọc nên vẫn được.
        let empty = empty.unwrap();
        assert!(empty.empty_db && empty.files == vec![a.clone()]);
        let rows = vec![record("1104号YO202609281200.pdf", "0001", 0, 1, 1, 100), record("1104号YO202609291400.pdf", "0002", 0, 1, 1, 200)];
        save(&store, "1104", &[a.clone(), b], &rows, &[]).unwrap();
        let only = expand(&store, "1104", &[]).unwrap();
        let names: Vec<String> = only.files.iter().map(|p| file_name(&p.to_string_lossy())).collect();
        assert_eq!(names, vec!["1104号YO202609281200.pdf", "1104号YO202609291400.pdf"]);
        assert!(only.files.iter().all(|p| p.is_file()) && !only.empty_db);
        assert_eq!(only.describe, "2 file (YO202609281200…YO202609291400), 2 SP");
        let removed = remove(&store, "1104", "1104号YO202609281200.pdf").unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(ListDb::load(&store, "1104").unwrap().unwrap().sources.len(), 1);
        drop(only);
        let _ = std::fs::remove_dir_all(&store.root);
    }

    #[test]
    fn partial_names_match_page_issue_labels() {
        let names = vec!["A.pdf".to_string(), "B.pdf".to_string()];
        let issues = vec!["A.pdf: thiếu trang [2], số trang trùng=0".to_string(), "C.pdf (lượt in of 9): thiếu trang [1], số trang trùng=0".into()];
        assert_eq!(partial_names(&issues, &names), BTreeSet::from(["A.pdf".to_string()]));
    }
}
