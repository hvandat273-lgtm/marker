//! Kho snapshot List bất biến theo kỳ (bản Rust của `snapshots.py`).
//!
//! Nguồn PDF là content-addressed object. Manifest là nguồn chuẩn; cache parse chỉ là
//! dữ liệu dẫn xuất và luôn mang parser/normalizer version.

use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::FixedOffset;
use regex::Regex;
use serde_json::{Map, Value};

use crate::hashing::sha256_file;
use crate::models::{ListRecord, ListSnapshot};
use crate::pyjson::{dumps, dumps_indent, sort_keys};
use crate::pytime::{fromisoformat, now_utc, PyDateTime};
use crate::pyvalue::object;

static SAFE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._-]+$").unwrap());
pub const LOCK_TTL_SECONDS: f64 = 900.0;
pub const PARSER_CACHE_VERSION: &str = "list-parser-0.5";
pub const NORMALIZER_CACHE_VERSION: &str = "normalizer-0.2";

#[derive(Debug)]
pub enum SnapshotError {
    Conflict(String),
    NotFound(String),
    Invalid(String),
    Io(String),
    Busy(String),
}

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SnapshotError::Conflict(m) | SnapshotError::NotFound(m) | SnapshotError::Invalid(m) | SnapshotError::Io(m) | SnapshotError::Busy(m) => {
                f.write_str(m)
            }
        }
    }
}

type Result<T> = std::result::Result<T, SnapshotError>;

fn io<E: std::fmt::Display>(error: E) -> SnapshotError {
    SnapshotError::Io(error.to_string())
}

fn utc() -> FixedOffset {
    FixedOffset::east_opt(0).unwrap()
}

/// Giá trị naive được coi là UTC (như `replace(tzinfo=timezone.utc)`).
fn aware(value: PyDateTime) -> PyDateTime {
    if value.is_aware() { value } else { value.with_offset(utc()) }
}

pub fn parse_datetime(value: &str) -> Option<PyDateTime> {
    fromisoformat(&value.replace('Z', "+00:00")).map(aware)
}

fn safe(value: &str, label: &str) -> Result<String> {
    if value.is_empty() || !SAFE_ID.is_match(value) {
        return Err(SnapshotError::Invalid(format!("{label} chỉ được chứa chữ, số, '.', '_' hoặc '-': {}", crate::pyfmt::str_repr(value))));
    }
    Ok(value.to_string())
}

/// Suy thời điểm hiệu lực từ updated_at, sau đó printed_at: `(chọn, nguồn, min, max)`.
pub fn derive_effective_at(records: &[ListRecord]) -> (Option<PyDateTime>, &'static str, String, String) {
    let updated: Vec<PyDateTime> = records.iter().filter_map(|r| r.updated_at).collect();
    let printed: Vec<PyDateTime> = records.iter().filter_map(|r| r.printed_at).collect();
    let (values, source) = if !updated.is_empty() { (updated, "list_updated_at") } else { (printed, "list_printed_at") };
    if values.is_empty() {
        return (None, "missing", String::new(), String::new());
    }
    let values: Vec<PyDateTime> = values.into_iter().map(aware).collect();
    let min = *values.iter().min().unwrap();
    let max = *values.iter().max().unwrap();
    (Some(max), source, min.isoformat(), max.isoformat())
}

fn str_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        None | Some(Value::Null) => String::new(),
        Some(other) => crate::normalize::python_str(other),
    }
}

fn int_of(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

pub struct IngestOptions<'a> {
    pub records: &'a [ListRecord],
    pub snapshot_id: Option<&'a str>,
    pub revision: Option<i64>,
    pub received_at: Option<&'a str>,
    pub effective_at: Option<&'a str>,
    pub override_reason: &'a str,
    pub approved_by: &'a str,
}

/// Filesystem store có commit nguyên tử và snapshot bất biến.
pub struct SnapshotStore {
    pub root: PathBuf,
    objects: PathBuf,
    snapshots: PathBuf,
    cache: PathBuf,
    catalog_path: PathBuf,
    locks: PathBuf,
}

pub struct IssueLock(PathBuf);

impl Drop for IssueLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl SnapshotStore {
    pub fn new(root: &Path) -> SnapshotStore {
        let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
        SnapshotStore {
            objects: root.join("objects").join("sha256"),
            snapshots: root.join("snapshots"),
            cache: root.join("cache"),
            catalog_path: root.join("catalog").join("issues.json"),
            locks: root.join("locks"),
            root,
        }
    }

    fn ensure(&self) -> Result<()> {
        for path in [&self.objects, &self.snapshots, &self.cache, &self.locks] {
            std::fs::create_dir_all(path).map_err(io)?;
        }
        std::fs::create_dir_all(self.catalog_path.parent().unwrap()).map_err(io)
    }

    fn read_catalog(&self) -> Result<Map<String, Value>> {
        if !self.catalog_path.exists() {
            let Value::Object(map) = object([("schema_version", Value::from(1)), ("issues", Value::Object(Map::new()))]) else { unreachable!() };
            return Ok(map);
        }
        let payload: Value = serde_json::from_str(&std::fs::read_to_string(&self.catalog_path).map_err(io)?).map_err(io)?;
        match payload {
            Value::Object(map) if map.get("issues").is_some_and(Value::is_object) => Ok(map),
            _ => Err(SnapshotError::Invalid(format!("Catalog snapshot không hợp lệ: {}", self.catalog_path.display()))),
        }
    }

    pub fn atomic_json(path: &Path, payload: &Value) -> Result<()> {
        std::fs::create_dir_all(path.parent().unwrap()).map_err(io)?;
        let temporary = path.with_file_name(format!("{}.tmp-{}", path.file_name().unwrap().to_string_lossy(), std::process::id()));
        let data = dumps_indent(&sort_keys(payload), 2) + "\n";
        {
            let mut handle = std::fs::File::create(&temporary).map_err(io)?;
            handle.write_all(data.as_bytes()).map_err(io)?;
            handle.sync_all().map_err(io)?;
        }
        std::fs::rename(&temporary, path).map_err(io)
    }

    fn stale_lock(path: &Path) -> bool {
        let Ok(text) = std::fs::read_to_string(path) else { return true };
        let Ok(Value::Object(payload)) = serde_json::from_str::<Value>(&text) else { return true };
        let Some(held) = parse_datetime(&str_of(payload.get("held_at"))) else { return true };
        let age = now_utc().utc() - held.utc();
        age.num_milliseconds() as f64 / 1000.0 > LOCK_TTL_SECONDS
    }

    pub fn issue_lock(&self, issue: &str) -> Result<IssueLock> {
        self.ensure()?;
        let path = self.locks.join(format!("{}.lock", safe(issue, "issue")?));
        let host = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
        let payload = dumps(&object([
            ("pid", Value::from(std::process::id())),
            ("host", Value::from(host)),
            ("held_at", Value::from(now_utc().isoformat())),
        ]));
        for attempt in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    file.write_all(payload.as_bytes()).map_err(io)?;
                    return Ok(IssueLock(path));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if attempt == 0 && Self::stale_lock(&path) {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    return Err(SnapshotError::Busy(format!("Issue {issue} đang được ingest bởi tiến trình khác")));
                }
                Err(error) => return Err(io(error)),
            }
        }
        Err(SnapshotError::Busy(format!("Issue {issue} đang được ingest bởi tiến trình khác")))
    }

    pub fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).unwrap_or(path).to_string_lossy().replace('\\', "/")
    }

    pub fn store_object(&self, source: &Path) -> Result<Value> {
        let digest = sha256_file(source).map_err(io)?;
        let suffix = source.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
        let target = self.objects.join(&digest[..2]).join(format!("{digest}{suffix}"));
        std::fs::create_dir_all(target.parent().unwrap()).map_err(io)?;
        if !target.exists() {
            let temporary = target.with_file_name(format!("{}.tmp-{}", target.file_name().unwrap().to_string_lossy(), std::process::id()));
            std::fs::copy(source, &temporary).map_err(io)?;
            if sha256_file(&temporary).map_err(io)? != digest {
                let _ = std::fs::remove_file(&temporary);
                return Err(SnapshotError::Io(format!("Hash thay đổi khi lưu object: {}", source.display())));
            }
            std::fs::rename(&temporary, &target).map_err(io)?;
        }
        Ok(object([
            ("name", Value::from(crate::models::file_name(&source.to_string_lossy()))),
            ("sha256", Value::from(digest)),
            ("size", Value::from(std::fs::metadata(source).map_err(io)?.len())),
            ("object_path", Value::from(self.relative(&target))),
        ]))
    }

    pub fn ingest(&self, issue: &str, files: &[PathBuf], options: &IngestOptions) -> Result<ListSnapshot> {
        let issue = safe(issue, "issue")?;
        let sources: Vec<PathBuf> = files.iter().map(|p| crate::hashing::resolve(p)).collect();
        if sources.is_empty() || sources.iter().any(|p| !p.is_file()) {
            return Err(SnapshotError::Invalid("Snapshot cần ít nhất một file List tồn tại".into()));
        }
        for source in &sources {
            let mut head = [0u8; 5];
            let ok = std::fs::File::open(source).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok();
            if !ok || &head != b"%PDF-" {
                return Err(SnapshotError::Invalid(format!("Nguồn snapshot không phải PDF theo magic bytes: {}", source.display())));
            }
        }
        let received = match options.received_at {
            Some(text) => parse_datetime(text).ok_or_else(|| SnapshotError::Invalid(format!("received_at không hợp lệ: {text}")))?,
            None => now_utc(),
        };
        let (derived, derived_source, source_min, source_max) = derive_effective_at(options.records);
        let manual = match options.effective_at {
            Some(text) => Some(parse_datetime(text).ok_or_else(|| SnapshotError::Invalid(format!("effective_at không hợp lệ: {text}")))?),
            None => None,
        };
        if (manual.is_some() || options.revision.is_some())
            && (crate::pystr::strip(options.override_reason).is_empty() || crate::pystr::strip(options.approved_by).is_empty())
        {
            return Err(SnapshotError::Invalid("Ghi đè effective_at/revision cần override_reason và approved_by".into()));
        }
        let Some(selected) = manual.or(derived) else {
            return Err(SnapshotError::Invalid("Không suy được effective_at từ List; hãy cung cấp override thủ công".into()));
        };
        let effective_source = if manual.is_some() { "manual_override" } else { derived_source };

        let _lock = self.issue_lock(&issue)?;
        let mut catalog = self.read_catalog()?;
        let entries: Vec<Value> = catalog["issues"].get(&issue).and_then(Value::as_array).cloned().unwrap_or_default();
        let next_revision = entries.iter().map(|e| int_of(e.get("revision"))).max().unwrap_or(0) + 1;
        let assigned_revision = options.revision.filter(|r| *r != 0).unwrap_or(next_revision);
        if assigned_revision < 1 {
            return Err(SnapshotError::Invalid("revision phải là số dương".into()));
        }
        let objects: Vec<Value> = sources.iter().map(|s| self.store_object(s)).collect::<Result<_>>()?;
        let hashes: Vec<String> = objects.iter().map(|o| str_of(o.get("sha256"))).collect();
        let combined = crate::hashing::sha256_bytes(hashes.concat().as_bytes());
        let assigned_id = match options.snapshot_id {
            Some(id) if !id.is_empty() => safe(id, "snapshot_id")?,
            _ => safe(&format!("{issue}-r{assigned_revision:03}-{}", &combined[..8]), "snapshot_id")?,
        };

        if let Some(existing) = entries.iter().find(|e| str_of(e.get("snapshot_id")) == assigned_id) {
            let existing_path = self.root.join(str_of(existing.get("manifest")));
            let manifest: Value = serde_json::from_str(&std::fs::read_to_string(&existing_path).map_err(io)?).map_err(io)?;
            let existing_hashes: Vec<String> =
                manifest.get("objects").and_then(Value::as_array).map(|a| a.iter().map(|o| str_of(o.get("sha256"))).collect()).unwrap_or_default();
            let mut same = hashes == existing_hashes
                && str_of(manifest.get("effective_at")) == selected.isoformat()
                && str_of(manifest.get("update_mode")) == "full"
                && options.revision.is_none_or(|r| int_of(manifest.get("revision")) == r)
                && options.received_at.is_none_or(|_| str_of(manifest.get("received_at")) == received.isoformat());
            if manual.is_some() {
                let manual_override = manifest.get("manual_override");
                same = same
                    && str_of(manual_override.and_then(|m| m.get("reason"))) == options.override_reason
                    && str_of(manual_override.and_then(|m| m.get("approved_by"))) == options.approved_by;
            }
            if same {
                return self.snapshot_from_manifest(&manifest, &existing_path);
            }
            return Err(SnapshotError::Conflict(format!("Snapshot {assigned_id} đã tồn tại nhưng manifest yêu cầu khác")));
        }
        if entries.iter().any(|e| int_of(e.get("revision")) == assigned_revision) {
            return Err(SnapshotError::Conflict(format!("Revision {assigned_revision} của issue {issue} đã tồn tại")));
        }
        let received_date = received.naive.date();
        let daily_count = 1 + entries
            .iter()
            .filter(|e| parse_datetime(&str_of(e.get("received_at"))).is_some_and(|r| r.naive.date() == received_date))
            .count() as i64;
        let manual_used = manual.is_some() || options.revision.is_some_and(|r| r != 0);
        let manifest = object([
            ("schema_version", Value::from(1)),
            ("issue", Value::from(issue.clone())),
            ("snapshot_id", Value::from(assigned_id.clone())),
            ("revision", Value::from(assigned_revision)),
            ("received_at", Value::from(received.isoformat())),
            ("effective_at", Value::from(selected.isoformat())),
            ("effective_at_source", Value::from(effective_source)),
            ("source_timestamp_min", Value::from(source_min)),
            ("source_timestamp_max", Value::from(source_max)),
            ("daily_update_count", Value::from(daily_count)),
            ("update_mode", Value::from("full")),
            ("content_hash", Value::from(combined.clone())),
            ("objects", Value::Array(objects)),
            (
                "manual_override",
                object([
                    ("original_effective_at", derived.map(|d| Value::from(d.isoformat())).unwrap_or(Value::Null)),
                    ("effective_at", manual.map(|d| Value::from(d.isoformat())).unwrap_or(Value::Null)),
                    ("revision", options.revision.map(Value::from).unwrap_or(Value::Null)),
                    ("reason", Value::from(options.override_reason)),
                    ("approved_by", Value::from(options.approved_by)),
                    ("recorded_at", if manual_used { Value::from(now_utc().isoformat()) } else { Value::Null }),
                ]),
            ),
        ]);
        let target = self.snapshots.join(&issue).join(&assigned_id).join("manifest.json");
        Self::atomic_json(&target, &manifest)?;
        let mut entries = entries;
        entries.push(object([
            ("snapshot_id", Value::from(assigned_id)),
            ("revision", Value::from(assigned_revision)),
            ("received_at", manifest["received_at"].clone()),
            ("effective_at", manifest["effective_at"].clone()),
            ("manifest", Value::from(self.relative(&target))),
            ("content_hash", Value::from(combined)),
        ]));
        entries.sort_by(|a, b| str_of(a.get("effective_at")).cmp(&str_of(b.get("effective_at"))).then(int_of(a.get("revision")).cmp(&int_of(b.get("revision")))));
        catalog.get_mut("issues").unwrap().as_object_mut().unwrap().insert(issue, Value::Array(entries));
        Self::atomic_json(&self.catalog_path, &Value::Object(catalog))?;
        self.snapshot_from_manifest(&manifest, &target)
    }

    fn snapshot_from_manifest(&self, payload: &Value, path: &Path) -> Result<ListSnapshot> {
        let objects = payload.get("objects").and_then(Value::as_array).cloned().unwrap_or_default();
        let bad = || SnapshotError::Invalid(format!("Manifest không hợp lệ: {}", path.display()));
        let source = str_of(payload.get("effective_at_source"));
        let mode = str_of(payload.get("update_mode"));
        let daily = int_of(payload.get("daily_update_count"));
        Ok(ListSnapshot {
            issue: str_of(payload.get("issue")),
            snapshot_id: str_of(payload.get("snapshot_id")),
            revision: int_of(payload.get("revision")),
            received_at: parse_datetime(&str_of(payload.get("received_at"))).ok_or_else(bad)?,
            effective_at: parse_datetime(&str_of(payload.get("effective_at"))).ok_or_else(bad)?,
            effective_at_source: if source.is_empty() { "unknown".into() } else { source },
            object_hashes: objects.iter().map(|o| str_of(o.get("sha256"))).collect(),
            source_names: objects.iter().map(|o| str_of(o.get("name"))).collect(),
            update_mode: if mode.is_empty() { "full".into() } else { mode },
            daily_update_count: if daily == 0 { 1 } else { daily },
            manifest_path: path.to_string_lossy().into_owned(),
        })
    }

    pub fn load(&self, snapshot_id: &str, issue: Option<&str>) -> Result<ListSnapshot> {
        let assigned = safe(snapshot_id, "snapshot_id")?;
        let catalog = self.read_catalog()?;
        let issues = catalog["issues"].as_object().unwrap();
        let candidates: Vec<String> = match issue {
            Some(i) => vec![i.to_string()],
            None => issues.keys().cloned().collect(),
        };
        for current in candidates {
            for entry in issues.get(&current).and_then(Value::as_array).cloned().unwrap_or_default() {
                if str_of(entry.get("snapshot_id")) != assigned {
                    continue;
                }
                let path = self.root.join(str_of(entry.get("manifest")));
                let payload: Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(io)?).map_err(io)?;
                return self.snapshot_from_manifest(&payload, &path);
            }
        }
        Err(SnapshotError::NotFound(assigned))
    }

    /// Snapshot đã commit theo thứ tự issue/revision.
    pub fn list(&self, issue: Option<&str>) -> Result<Vec<ListSnapshot>> {
        let catalog = self.read_catalog()?;
        let issues = catalog["issues"].as_object().unwrap();
        let names: Vec<String> = match issue {
            Some(i) => vec![safe(i, "issue")?],
            None => issues.keys().cloned().collect::<BTreeSet<_>>().into_iter().collect(),
        };
        let mut out = Vec::new();
        for current in names {
            let mut entries = issues.get(&current).and_then(Value::as_array).cloned().unwrap_or_default();
            entries.sort_by_key(|e| int_of(e.get("revision")));
            for entry in entries {
                out.push(self.load(&str_of(entry.get("snapshot_id")), Some(&current))?);
            }
        }
        Ok(out)
    }

    pub fn select(&self, issue: &str, snapshot_id: Option<&str>, as_of: Option<&str>) -> Result<ListSnapshot> {
        let issue = safe(issue, "issue")?;
        if let Some(id) = snapshot_id.filter(|s| !s.is_empty()) {
            return self.load(id, Some(&issue));
        }
        let Some(point) = as_of.and_then(parse_datetime) else {
            return Err(SnapshotError::Invalid("Có nhiều snapshot tiềm năng: cần snapshot_id hoặc proof_as_of".into()));
        };
        let catalog = self.read_catalog()?;
        let entries = catalog["issues"].get(&issue).and_then(Value::as_array).cloned().unwrap_or_default();
        let eligible: Vec<&Value> = entries
            .iter()
            .filter(|e| parse_datetime(&str_of(e.get("effective_at"))).is_none_or(|t| t.utc() <= point.utc()))
            .collect();
        let winner = eligible
            .into_iter()
            .max_by(|a, b| str_of(a.get("effective_at")).cmp(&str_of(b.get("effective_at"))).then(int_of(a.get("revision")).cmp(&int_of(b.get("revision")))))
            .ok_or_else(|| SnapshotError::NotFound(format!("Không có snapshot {issue} hiệu lực trước {}", point.isoformat())))?;
        self.load(&str_of(winner.get("snapshot_id")), Some(&issue))
    }

    pub fn source_paths(&self, snapshot: &ListSnapshot) -> Result<Vec<PathBuf>> {
        let payload: Value = serde_json::from_str(&std::fs::read_to_string(&snapshot.manifest_path).map_err(io)?).map_err(io)?;
        Ok(payload.get("objects").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|o| self.root.join(str_of(o.get("object_path")))).collect())
    }

    pub fn stamp_records(&self, records: &mut [ListRecord], snapshot: &ListSnapshot) -> Result<()> {
        let payload: Value = serde_json::from_str(&std::fs::read_to_string(&snapshot.manifest_path).map_err(io)?).map_err(io)?;
        let names: Vec<(String, String)> = payload
            .get("objects")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|o| (crate::models::file_name(&str_of(o.get("object_path"))), str_of(o.get("name"))))
            .collect();
        for record in records {
            record.issue = snapshot.issue.clone();
            record.snapshot_id = snapshot.snapshot_id.clone();
            if let Some((_, name)) = names.iter().find(|(object, _)| *object == record.source_file) {
                record.source_file = name.clone();
            }
        }
        Ok(())
    }

    fn cache_path(&self, snapshot: &ListSnapshot) -> Result<PathBuf> {
        let version = safe(&format!("{PARSER_CACHE_VERSION}-{NORMALIZER_CACHE_VERSION}"), "cache version")?;
        Ok(self.cache.join(version).join(&snapshot.snapshot_id).join("records.jsonl"))
    }

    /// Ghi bản ghi dẫn xuất; object nguồn/manifest vẫn là nguồn chuẩn.
    pub fn write_record_cache(&self, snapshot: &ListSnapshot, records: &[ListRecord]) -> Result<PathBuf> {
        let target = self.cache_path(snapshot)?;
        std::fs::create_dir_all(target.parent().unwrap()).map_err(io)?;
        let temporary = target.with_file_name(format!("records.jsonl.tmp-{}", std::process::id()));
        {
            let mut handle = std::fs::File::create(&temporary).map_err(io)?;
            for record in records {
                handle.write_all((crate::pyjson::dumps_sorted(&record_row(record)) + "\n").as_bytes()).map_err(io)?;
            }
            handle.sync_all().map_err(io)?;
        }
        std::fs::rename(&temporary, &target).map_err(io)?;
        Ok(target)
    }

    pub fn read_record_cache(&self, snapshot: &ListSnapshot) -> Result<Option<Vec<ListRecord>>> {
        let path = self.cache_path(snapshot)?;
        if !path.is_file() {
            return Ok(None);
        }
        let mut records = Vec::new();
        for line in std::fs::read_to_string(&path).map_err(io)?.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let row: Value = serde_json::from_str(line).map_err(io)?;
            records.push(record_from_row(&row));
        }
        self.stamp_records(&mut records, snapshot)?;
        Ok(Some(records))
    }
}

fn opt_i64(value: Option<i64>) -> Value {
    value.map(Value::from).unwrap_or(Value::Null)
}

pub fn record_row(r: &ListRecord) -> Value {
    object([
        ("list_no", Value::from(r.list_no.clone())),
        ("edaban", Value::from(r.edaban)),
        ("name", Value::from(r.name.clone())),
        ("dept_code", Value::from(r.dept_code.clone())),
        ("dept_name", Value::from(r.dept_name.clone())),
        ("dept_sub", Value::from(r.dept_sub.clone())),
        ("dept_theme", Value::from(r.dept_theme.clone())),
        ("maker_or_origin", Value::from(r.maker_or_origin.clone())),
        ("store_pattern_no", Value::from(r.store_pattern_no.clone())),
        ("day_spec", Value::from(r.day_spec.clone())),
        ("days", Value::from(r.days.iter().copied().collect::<Vec<_>>())),
        ("period", Value::from(r.period.clone())),
        ("price_ex", opt_i64(r.price_ex)),
        ("price_in", opt_i64(r.price_in)),
        ("unit", Value::from(r.unit.clone())),
        ("multi_prices", Value::from(r.multi_prices.iter().map(|(a, b, c)| Value::from(vec![*a, *b, *c])).collect::<Vec<_>>())),
        ("multi_price_units", Value::from(r.multi_price_units.clone())),
        ("variant_names", Value::from(r.variant_names.clone())),
        ("group_price", r.group_price.clone().unwrap_or(Value::Null)),
        (
            "group_prices",
            Value::from(
                r.group_prices
                    .iter()
                    .map(|(group, ex, inc)| Value::from(vec![Value::from(group.clone()), opt_i64(*ex), opt_i64(*inc)]))
                    .collect::<Vec<_>>(),
            ),
        ),
        ("store_groups", object(r.store_groups.iter().map(|(store, mark)| (store.clone(), Value::from(mark.clone()))))),
        ("discount_pct", r.discount_pct.map(Value::from).unwrap_or(Value::Null)),
        ("value_combination", Value::from(r.value_combination)),
        ("stores_all", Value::from(r.stores_all.clone())),
        ("stores_excluded", Value::from(r.stores_excluded.iter().cloned().collect::<Vec<_>>())),
        ("image_ids", Value::from(r.image_ids.clone())),
        ("cancelled", Value::from(r.cancelled)),
        ("source_file", Value::from(r.source_file.clone())),
        ("printed_at", r.printed_at.map(|d| Value::from(d.isoformat())).unwrap_or(Value::Null)),
        ("updated_at", r.updated_at.map(|d| Value::from(d.isoformat())).unwrap_or(Value::Null)),
        ("page_no", Value::from(r.page_no)),
        ("page_total", Value::from(r.page_total)),
        ("page_index", Value::from(r.page_index)),
        ("raw_text", Value::from(r.raw_text.clone())),
        ("issue", Value::from(r.issue.clone())),
        ("snapshot_id", Value::from(r.snapshot_id.clone())),
        ("product_id", Value::from(r.product_id.clone())),
        ("barcode", Value::from(r.barcode.clone())),
        ("brand", Value::from(r.brand.clone())),
        ("product_type", Value::from(r.product_type.clone())),
        ("variant", Value::from(r.variant.clone())),
        ("expected_occurrences", Value::from(r.expected_occurrences)),
    ])
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).map(|a| a.iter().map(|v| str_of(Some(v))).collect()).unwrap_or_default()
}

/// Bản ghi từ một dòng JSON đã lưu, theo chế độ đọc của tiến trình (`models::raw_list_reading`, R26).
pub fn record_from_row(row: &Value) -> ListRecord {
    record_from_row_with(row, crate::models::raw_list_reading())
}

/// `raw` = đọc thô (R26, chỉ `list-alloc`): giữ nguyên lưới đã lưu; không thì áp lại luật đọc của hệ thống kiểm.
pub fn record_from_row_with(row: &Value, raw: bool) -> ListRecord {
    let s = |k: &str| str_of(row.get(k));
    let i = |k: &str| int_of(row.get(k));
    let oi = |k: &str| row.get(k).and_then(Value::as_i64);
    let dt = |k: &str| row.get(k).and_then(Value::as_str).and_then(|t| fromisoformat(&t.replace('Z', "+00:00")));
    ListRecord {
        list_no: s("list_no"),
        edaban: i("edaban"),
        name: s("name"),
        dept_code: s("dept_code"),
        dept_name: s("dept_name"),
        dept_sub: s("dept_sub"),
        dept_theme: s("dept_theme"),
        maker_or_origin: s("maker_or_origin"),
        store_pattern_no: s("store_pattern_no"),
        day_spec: s("day_spec"),
        days: row.get("days").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default(),
        period: s("period"),
        price_ex: oi("price_ex"),
        price_in: oi("price_in"),
        unit: s("unit"),
        multi_prices: row
            .get("multi_prices")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_array)
                    .map(|t| (t.first().and_then(Value::as_i64).unwrap_or(0), t.get(1).and_then(Value::as_i64).unwrap_or(0), t.get(2).and_then(Value::as_i64).unwrap_or(0)))
                    .collect()
            })
            .unwrap_or_default(),
        multi_price_units: strings(row.get("multi_price_units")),
        variant_names: strings(row.get("variant_names")),
        group_price: row.get("group_price").filter(|v| !v.is_null()).cloned(),
        group_prices: row
            .get("group_prices")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_array)
                    .map(|t| (str_of(t.first()), t.get(1).and_then(Value::as_i64), t.get(2).and_then(Value::as_i64)))
                    .collect()
            })
            .unwrap_or_default(),
        store_groups: row
            .get("store_groups")
            .and_then(Value::as_object)
            .map(|m| m.iter().map(|(store, mark)| (store.clone(), str_of(Some(mark)))).collect())
            .unwrap_or_default(),
        flyer_groups: Vec::new(),
        discount_pct: row.get("discount_pct").and_then(Value::as_f64),
        value_combination: row.get("value_combination").and_then(Value::as_bool).unwrap_or(false),
        stores_all: strings(row.get("stores_all")),
        stores_excluded: strings(row.get("stores_excluded")).into_iter().collect(),
        image_ids: strings(row.get("image_ids")),
        cancelled: row.get("cancelled").and_then(Value::as_bool).unwrap_or(false),
        source_file: s("source_file"),
        printed_at: dt("printed_at"),
        updated_at: dt("updated_at"),
        page_no: i("page_no"),
        page_total: i("page_total"),
        page_index: i("page_index"),
        raw_text: s("raw_text"),
        issue: s("issue"),
        snapshot_id: s("snapshot_id"),
        product_id: s("product_id"),
        barcode: s("barcode"),
        brand: s("brand"),
        product_type: s("product_type"),
        variant: s("variant"),
        expected_occurrences: row.get("expected_occurrences").and_then(Value::as_i64).unwrap_or(1),
    }
    .reader_rules(raw)
}
