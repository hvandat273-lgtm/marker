//! List đã lưu theo tuần (người dùng 2026-11-17): `<kho>\list-db\<năm>-<tuần>w.json` + bản gốc PDF trong
//! `<kho>\objects\<2 ký tự đầu>\<sha256>.pdf`. Kho mặc định `<gốc shusei-check>\store` (đổi bằng `SHUSEI_STORE`),
//! tách hẳn kho `list-db` theo 号 của flyer-check.
//!
//! Khác List của hệ kiểm tờ rơi cũ: chỉ **ラフリスト** là List đầy đủ (今回 SP = 比較 SP, không có 「差分のみ」);
//! mọi 修正リスト sau đó là 「差分のみ」 — chỉ các dòng thay đổi so với 比較 SP (○ thêm, △ sửa, × xoá). Nên mỗi
//! List (A, B, …) của tuần là một **chuỗi**: List đầy đủ rồi các bản sửa áp lần lượt theo SP; bản nạp sau **đè lên**
//! bản đã lưu:
//! - List đầy đủ có SP lớn nhất là gốc; bản sửa có 今回 SP ≤ SP của gốc thì hết hiệu lực (`superseded`).
//! - Bản sửa áp lần lượt theo 今回 SP (4 → 8 → 13 → 14 → 19), nạp theo thứ tự nào cũng được. Người dùng chốt 2026-11-19
//!   ("bỏ quy tắc, cho phép nạp không thứ tự sp"): 比較 SP khác SP hiện hành (thiếu bản sửa ở giữa) vẫn **áp**, kèm
//!   cảnh báo (`Gap`, hiển thị là đã áp + ghi chú); nạp thêm bản ở giữa thì chuỗi tự xếp lại theo SP. Chỉ chờ khi chưa
//!   có List đầy đủ.
//! - Áp theo mã SIMA: ○ thêm dòng, △ thay cả dòng bằng giá trị mới (bộ đọc đã lấy vế phải của `cũ ⇒ mới`), × xoá dòng.
//! - Cùng sha256 → đã lưu, bỏ qua. Cùng List + cùng SP nhưng file khác → file nạp sau thay file cũ.
//! - File đã gỡ (`--list-db-remove`) không tự lưu lại.
//!
//! Kho chỉ giữ PDF gốc và danh mục; List hiện hành được dựng lại mỗi lượt bằng bộ đọc hiện tại.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::parse::{ChainItem, ListSource, ShuseiList, ShuseiRow};

const SCHEMA: i64 = 1;
const RULES: &str = "List đã lưu theo tuần của shusei-check: mỗi List (A, B…) = ラフリスト đầy đủ + các 修正リスト 「差分のみ」 áp theo SP \
(○ thêm, △ sửa, × xoá); bản nạp sau đè lên bản đã lưu. Do shusei-check ghi, không sửa tay.";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoreFile {
    pub tag: String,
    pub name: String,
    pub sha256: String,
    /// `true` = 「差分のみ」 (bản sửa); `false` = List đầy đủ.
    pub diff: bool,
    pub sp_now: i64,
    pub sp_compare: i64,
    pub sp_time: String,
    pub orikomi: String,
    pub list_title: String,
    pub period: [String; 2],
    pub pages: i64,
    pub rows: usize,
    pub marks: [usize; 3],
    pub added_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct Note {
    pub name: String,
    pub sha256: String,
    pub tag: String,
    pub reason: String,
    pub at: String,
}

#[derive(Clone, Debug, Default)]
pub struct WeekDb {
    pub key: String,
    pub year: String,
    pub week_no: String,
    pub updated_at: String,
    pub files: Vec<StoreFile>,
    /// File bị file nạp sau thay (cùng List, cùng SP).
    pub replaced: Vec<Note>,
    /// File đã gỡ theo yêu cầu: không tự lưu lại.
    pub removed: Vec<Note>,
    /// Số dòng hiện hành của từng List, ghi lại mỗi lần dựng (chỉ để hiển thị).
    pub rows_now: BTreeMap<String, usize>,
}

/// Trạng thái của một file trong chuỗi của List.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Base,
    Applied,
    /// Đã áp dù 比較 SP ≠ SP hiện hành của chuỗi (thiếu / chồng bản sửa ở giữa): ghi chú cho người dùng.
    Gap(String),
    Pending(String),
    Superseded,
}

impl Status {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Applied | Self::Gap(_) => "applied",
            Self::Pending(_) => "pending",
            Self::Superseded => "superseded",
        }
    }
}

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn store_root(tool_root: &Path) -> PathBuf {
    std::env::var_os("SHUSEI_STORE").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| tool_root.join("store"))
}

/// Khoá của tuần: `2026-36w`.
pub fn key_of(year: &str, week_no: &str) -> String {
    format!("{year}-{}w", week_no.trim_start_matches('0'))
}

fn db_path(root: &Path, key: &str) -> PathBuf {
    root.join("list-db").join(format!("{key}.json"))
}

pub fn object_path(root: &Path, sha: &str) -> PathBuf {
    root.join("objects").join(&sha[..sha.len().min(2)]).join(format!("{sha}.pdf"))
}

/// Các khoá tuần đang có trong kho (`2026-36w`…).
pub fn keys(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root.join("list-db"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".json").map(str::to_string))
        .filter(|k| k.len() >= 7 && k.ends_with('w'))
        .collect();
    out.sort();
    out
}

/// Tuần chỉ biết số (`36`, từ tên tờ rơi): lấy năm mới nhất trong kho có tuần đó.
pub fn latest_key_for_week(root: &Path, week_no: &str) -> Option<String> {
    let suffix = format!("-{}w", week_no.trim_start_matches('0'));
    keys(root).into_iter().filter(|k| k.ends_with(&suffix)).max()
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn note_from(v: &Value) -> Note {
    Note { name: s(v, "name"), sha256: s(v, "sha256"), tag: s(v, "tag"), reason: s(v, "reason"), at: s(v, "at") }
}

fn note_json(x: &Note) -> Value {
    json!({ "name": x.name, "sha256": x.sha256, "tag": x.tag, "reason": x.reason, "at": x.at })
}

pub fn load(root: &Path, key: &str) -> Result<WeekDb, String> {
    let path = db_path(root, key);
    let (year, week) = key.split_once('-').unwrap_or((key, ""));
    let mut db = WeekDb { key: key.to_string(), year: year.to_string(), week_no: week.trim_end_matches('w').to_string(), ..Default::default() };
    let Ok(bytes) = std::fs::read(&path) else { return Ok(db) };
    let text = String::from_utf8_lossy(&bytes);
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: JSON hỏng: {e}", path.display()))?;
    if s(&v, "key") != key {
        return Err(format!("{} ghi tuần {}, không phải {key}", path.display(), s(&v, "key")));
    }
    db.updated_at = s(&v, "updated_at");
    for f in v.get("files").and_then(Value::as_array).into_iter().flatten() {
        let arr = |k: &str| f.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let period = arr("period");
        let marks = f.get("marks").cloned().unwrap_or(Value::Null);
        db.files.push(StoreFile {
            tag: s(f, "tag"),
            name: s(f, "name"),
            sha256: s(f, "sha256"),
            diff: s(f, "kind") == "diff",
            sp_now: n(f, "sp_now"),
            sp_compare: n(f, "sp_compare"),
            sp_time: s(f, "sp_time"),
            orikomi: s(f, "orikomi"),
            list_title: s(f, "list_title"),
            period: [period.first().and_then(Value::as_str).unwrap_or("").to_string(), period.get(1).and_then(Value::as_str).unwrap_or("").to_string()],
            pages: n(f, "pages"),
            rows: n(f, "rows") as usize,
            marks: [n(&marks, "add") as usize, n(&marks, "chg") as usize, n(&marks, "del") as usize],
            added_at: s(f, "added_at"),
        });
    }
    db.replaced = v.get("replaced").and_then(Value::as_array).into_iter().flatten().map(note_from).collect();
    db.removed = v.get("removed").and_then(Value::as_array).into_iter().flatten().map(note_from).collect();
    for (tag, t) in v.get("tags").and_then(Value::as_object).into_iter().flatten() {
        if let Some(rows) = t.get("rows_now").and_then(Value::as_u64) {
            db.rows_now.insert(tag.clone(), rows as usize);
        }
    }
    Ok(db)
}

pub fn tags(db: &WeekDb) -> Vec<String> {
    let mut out: Vec<String> = db.files.iter().map(|f| f.tag.clone()).collect();
    out.sort();
    out.dedup();
    out
}

/// Chuỗi của một List chỉ theo danh mục (không đọc PDF): trạng thái từng file, theo thứ tự áp.
pub fn chain<'a>(db: &'a WeekDb, tag: &str) -> Vec<(&'a StoreFile, Status)> {
    let files: Vec<&StoreFile> = db.files.iter().filter(|f| f.tag == tag).collect();
    let base = files.iter().copied().filter(|f| !f.diff).max_by(|a, b| (a.sp_now, &a.added_at).cmp(&(b.sp_now, &b.added_at)));
    let mut out: Vec<(&StoreFile, Status)> = Vec::new();
    for f in files.iter().copied().filter(|f| !f.diff) {
        if base.is_some_and(|b| std::ptr::eq(b, f)) {
            out.insert(0, (f, Status::Base));
        } else {
            out.push((f, Status::Superseded));
        }
    }
    let mut diffs: Vec<&StoreFile> = files.iter().copied().filter(|f| f.diff).collect();
    diffs.sort_by(|a, b| (a.sp_now, a.sp_compare, &a.added_at).cmp(&(b.sp_now, b.sp_compare, &b.added_at)));
    let mut head = base.map(|b| b.sp_now);
    for d in diffs {
        let status = match head {
            None => Status::Pending("chưa có ラフリスト (List đầy đủ) của List này".into()),
            Some(h) if d.sp_now <= h => Status::Superseded,
            Some(h) if d.sp_compare == h => {
                head = Some(d.sp_now);
                Status::Applied
            }
            Some(h) => {
                head = Some(d.sp_now);
                Status::Gap(gap_note(h, d.sp_compare))
            }
        };
        out.push((d, status));
    }
    out
}

/// Ghi chú khi áp bản sửa không nối liền SP hiện hành `head`.
fn gap_note(head: i64, compare: i64) -> String {
    if compare > head {
        format!("đã áp dù thiếu 修正リスト SP {head} → SP {compare}: thay đổi trong khoảng đó chưa có trong List")
    } else {
        format!("bản sửa so với SP {compare} nhưng List đang ở SP {head}: đã áp đè lên")
    }
}

pub fn head_sp(db: &WeekDb, tag: &str) -> Option<i64> {
    chain(db, tag).iter().filter(|(_, s)| matches!(s, Status::Base | Status::Applied | Status::Gap(_))).map(|(f, _)| f.sp_now).max()
}

pub fn to_value(db: &WeekDb) -> Value {
    let mut tag_map = serde_json::Map::new();
    let mut files = Vec::new();
    for tag in tags(db) {
        let ch = chain(db, &tag);
        let base = ch.iter().find(|(_, s)| *s == Status::Base).map(|(f, _)| *f);
        let last = ch.iter().filter(|(_, s)| matches!(s, Status::Base | Status::Applied | Status::Gap(_))).map(|(f, _)| *f).last();
        tag_map.insert(
            tag.clone(),
            json!({
                "head_sp": head_sp(db, &tag),
                "head_time": last.map(|f| f.sp_time.clone()),
                "rows_now": db.rows_now.get(&tag),
                "orikomi": base.or(last).map(|f| f.orikomi.clone()).unwrap_or_default(),
                "list_title": base.or(last).map(|f| f.list_title.clone()).unwrap_or_default(),
                "period": base.or(last).map(|f| f.period.clone()),
                "files": ch.len(),
                "pending": ch.iter().filter(|(_, s)| matches!(s, Status::Pending(_))).count(),
            }),
        );
        for (f, status) in ch {
            files.push(json!({
                "tag": f.tag, "name": f.name, "sha256": f.sha256, "kind": if f.diff { "diff" } else { "base" },
                "sp_now": f.sp_now, "sp_compare": f.sp_compare, "sp_time": f.sp_time, "orikomi": f.orikomi, "list_title": f.list_title,
                "period": f.period, "pages": f.pages, "rows": f.rows, "marks": { "add": f.marks[0], "chg": f.marks[1], "del": f.marks[2] },
                "added_at": f.added_at, "status": status.key(),
                "status_note": match &status { Status::Pending(r) | Status::Gap(r) => r.clone(), _ => String::new() },
                "object_path": format!("objects/{}/{}.pdf", &f.sha256[..f.sha256.len().min(2)], f.sha256),
            }));
        }
    }
    json!({
        "schema": SCHEMA, "key": db.key, "year": db.year, "week": format!("{}w", db.week_no), "updated_at": db.updated_at, "rules": RULES,
        "tags": tag_map, "files": files,
        "replaced": db.replaced.iter().map(note_json).collect::<Vec<_>>(),
        "removed": db.removed.iter().map(note_json).collect::<Vec<_>>(),
    })
}

pub fn write(root: &Path, db: &mut WeekDb) -> Result<(), String> {
    db.updated_at = now();
    let path = db_path(root, &db.key);
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!("{}.{}.tmp", db.key, std::process::id()));
    let text = serde_json::to_string_pretty(&to_value(db)).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Khoá ghi của một tuần: nhiều lượt kiểm chạy cùng lúc không ghi đè danh mục của nhau.
pub struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn lock(root: &Path, key: &str) -> Result<Lock, String> {
    let dir = root.join("locks");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{key}.lock"));
    for _ in 0..200 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                use std::io::Write;
                let _ = write!(f, "{}", std::process::id());
                return Ok(Lock(path));
            }
            Err(_) => {
                // Khoá để lại quá 5 phút (lượt trước chết giữa chừng) → bỏ.
                let stale = std::fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 300);
                if stale {
                    let _ = std::fs::remove_file(&path);
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
            }
        }
    }
    Err(format!("kho List đang bận (khoá {})", path.display()))
}

#[derive(Debug, PartialEq)]
pub enum Added {
    Saved,
    AlreadySaved,
    /// Thay file cũ cùng List + cùng SP (tên file cũ).
    Replaced(String),
    /// Đã gỡ theo yêu cầu: không lưu lại.
    Removed,
}

pub fn file_of(list: &ShuseiList, tag: &str) -> StoreFile {
    let h = &list.header;
    let count = |m: &str| list.rows.iter().filter(|r| r.mark == m).count();
    StoreFile {
        tag: tag.to_string(),
        name: list.source_file.clone(),
        sha256: list.sha256.clone(),
        diff: h.diff_only,
        sp_now: h.sp_now.unwrap_or(0),
        sp_compare: h.sp_compare.unwrap_or(0),
        sp_time: h.sp_time.clone(),
        orikomi: h.orikomi.clone(),
        list_title: h.list_title.clone(),
        period: [h.period_start.clone(), h.period_end.clone()],
        pages: list.pages,
        rows: list.rows.len(),
        marks: [count("○"), count("△"), count("×")],
        added_at: now(),
    }
}

/// Ghi nhận một file vào danh mục (chưa ghi đĩa); `Saved` / `Replaced` thì người gọi chép PDF bằng `store_pdf`.
pub fn add(db: &mut WeekDb, file: StoreFile) -> Added {
    if db.removed.iter().any(|r| r.sha256 == file.sha256) {
        return Added::Removed;
    }
    if db.files.iter().any(|f| f.sha256 == file.sha256) {
        return Added::AlreadySaved;
    }
    let same = db.files.iter().position(|f| f.tag == file.tag && f.diff == file.diff && f.sp_now == file.sp_now && f.sp_compare == file.sp_compare);
    let outcome = match same {
        Some(i) => {
            let old = db.files.remove(i);
            db.replaced.push(Note { name: old.name.clone(), sha256: old.sha256, tag: old.tag, reason: format!("thay bằng {} (cùng List, cùng SP {})", file.name, file.sp_now), at: now() });
            Added::Replaced(old.name)
        }
        None => Added::Saved,
    };
    db.files.push(file);
    outcome
}

pub fn store_pdf(root: &Path, sha: &str, source: &Path) -> Result<(), String> {
    let dest = object_path(root, sha);
    if dest.is_file() {
        return Ok(());
    }
    let dir = dest.parent().map(Path::to_path_buf).unwrap_or_default();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!("{sha}.{}.tmp", std::process::id()));
    std::fs::copy(source, &tmp).map_err(|e| format!("{} → {}: {e}", source.display(), tmp.display()))?;
    std::fs::rename(&tmp, &dest).map_err(|e| format!("{}: {e}", dest.display()))
}

/// Gỡ file theo tên hoặc sha256 (đầy đủ / phần đầu ≥ 8 ký tự). Trả về tên các file đã gỡ.
pub fn remove(db: &mut WeekDb, needle: &str) -> Vec<String> {
    let hit = |f: &StoreFile| f.name == needle || f.sha256 == needle || (needle.len() >= 8 && f.sha256.starts_with(needle));
    let mut gone = Vec::new();
    let mut kept = Vec::new();
    for f in db.files.drain(..) {
        if hit(&f) {
            gone.push(f.name.clone());
            // Số dòng đã ghi của List này không còn đúng; lượt dựng sau ghi lại.
            db.rows_now.remove(&f.tag);
            db.removed.push(Note { name: f.name, sha256: f.sha256, tag: f.tag, reason: "gỡ khỏi kho theo yêu cầu người phụ trách".into(), at: now() });
        } else {
            kept.push(f);
        }
    }
    db.files = kept;
    gone
}

/// Áp một bản sửa 「差分のみ」 lên List hiện hành theo mã SIMA. Trả về (thêm, sửa, xoá).
pub fn apply(rows: &mut Vec<ShuseiRow>, diff: &ShuseiList, tag: &str, warnings: &mut Vec<String>) -> (usize, usize, usize) {
    let (mut add, mut chg, mut del) = (0, 0, 0);
    for d in &diff.rows {
        if d.sima.is_empty() {
            // Không có mã thì không biết áp vào dòng nào: báo, không đoán.
            warnings.push(format!("{} trang {}: dòng {} không có mã SIMA — chưa áp được, cần xem tay", diff.source_file, d.page, d.mark));
            continue;
        }
        let at = rows.iter().position(|r| r.sima == d.sima);
        let mut row = d.clone();
        row.list_tag = tag.to_string();
        row.origin = tag.to_string();
        row.source_file = diff.source_file.clone();
        match (d.mark.as_str(), at) {
            ("×", Some(i)) => {
                rows.remove(i);
                del += 1;
            }
            ("×", None) => warnings.push(format!("{}: × xoá mã {} ({}) nhưng List đã lưu không có mã này", diff.source_file, d.sima, d.name)),
            ("○", None) => {
                rows.push(row);
                add += 1;
            }
            ("○", Some(i)) => {
                warnings.push(format!("{}: ○ thêm mã {} ({}) nhưng List đã lưu đã có mã này — dùng dòng mới", diff.source_file, d.sima, d.name));
                rows[i] = row;
                chg += 1;
            }
            (mark, Some(i)) => {
                if mark.is_empty() {
                    warnings.push(format!("{}: dòng mã {} không có dấu ○△× — coi là sửa", diff.source_file, d.sima));
                }
                if let (Some(old), Some(cur)) = (d.old_price_ex, rows[i].price_ex) {
                    if old != cur {
                        warnings.push(format!("{}: mã {} ghi giá cũ {old} nhưng List đã lưu đang là {cur}", diff.source_file, d.sima));
                    }
                }
                rows[i] = row;
                chg += 1;
            }
            (_, None) => {
                warnings.push(format!("{}: △ sửa mã {} ({}) nhưng List đã lưu không có mã này — thêm mới", diff.source_file, d.sima, d.name));
                rows.push(row);
                add += 1;
            }
        }
    }
    (add, chg, del)
}

/// Kết quả dựng List hiện hành của một List (tag).
pub struct Built {
    pub list: ShuseiList,
    pub head_sp: i64,
    pub pending: Vec<(String, String)>,
    /// Bản sửa đã áp dù không nối liền SP (tên file, ghi chú).
    pub gaps: Vec<(String, String)>,
    pub warnings: Vec<String>,
    /// sha256 các file đã dùng (gốc + các bản sửa đã áp), theo thứ tự.
    pub used: Vec<String>,
}

/// Dựng List hiện hành của `tag`: đọc List đầy đủ rồi áp các bản sửa. `parsed`: các file vừa đọc ở lượt này
/// (theo sha256) để khỏi đọc lại; file khác đọc từ kho bằng `read`.
pub fn build(db: &WeekDb, tag: &str, parsed: &BTreeMap<String, ShuseiList>, read: &dyn Fn(&StoreFile) -> Result<ShuseiList, String>) -> Result<Built, String> {
    let ch = chain(db, tag);
    let Some((base, _)) = ch.iter().find(|(_, s)| *s == Status::Base) else {
        return Err(format!("tuần {} chưa có ラフリスト (List đầy đủ) của List {tag}; các 修正リスト 「差分のみ」 chỉ ghi dòng thay đổi nên chưa dùng được", db.key));
    };
    let get = |f: &StoreFile| -> Result<ShuseiList, String> {
        let mut l = match parsed.get(&f.sha256) {
            Some(l) => l.clone(),
            None => read(f).map_err(|e| format!("không đọc lại được {} trong kho: {e}", f.name))?,
        };
        l.source_file = f.name.clone();
        for row in &mut l.rows {
            row.source_file = f.name.clone();
            row.list_tag = tag.to_string();
            row.origin = tag.to_string();
        }
        Ok(l)
    };
    let mut list = get(base)?;
    let mut warnings: Vec<String> = list.warnings.iter().map(|w| format!("[{}] {w}", base.name)).collect();
    let mut used = vec![base.sha256.clone()];
    let mut items = vec![ChainItem { name: base.name.clone(), sp_now: base.sp_now, sp_compare: base.sp_compare, sp_time: base.sp_time.clone(), diff: false, rows: list.rows.len(), add: 0, chg: 0, del: 0 }];
    let mut head = base.sp_now;
    let mut head_time = base.sp_time.clone();
    let mut gaps: Vec<(String, String)> = Vec::new();
    for (f, status) in &ch {
        if !matches!(status, Status::Applied | Status::Gap(_)) {
            continue;
        }
        if let Status::Gap(note) = status {
            gaps.push((f.name.clone(), note.clone()));
        }
        let diff = get(f)?;
        warnings.extend(diff.warnings.iter().map(|w| format!("[{}] {w}", f.name)));
        let (add, chg, del) = apply(&mut list.rows, &diff, tag, &mut warnings);
        items.push(ChainItem { name: f.name.clone(), sp_now: f.sp_now, sp_compare: f.sp_compare, sp_time: f.sp_time.clone(), diff: true, rows: diff.rows.len(), add, chg, del });
        used.push(f.sha256.clone());
        head = f.sp_now;
        head_time = f.sp_time.clone();
    }
    for (i, row) in list.rows.iter_mut().enumerate() {
        row.index = i;
        // Dấu ○△× chỉ có nghĩa trong bản sửa; List hiện hành không còn dòng × (đã xoá).
        row.mark.clear();
    }
    let pending: Vec<(String, String)> = ch.iter().filter_map(|(f, s)| match s { Status::Pending(r) => Some((f.name.clone(), r.clone())), _ => None }).collect();
    list.header.sp_now = Some(head);
    list.header.sp_time = head_time;
    list.header.diff_only = false;
    list.warnings.clear();
    list.sha256 = used.join("+");
    list.source_file = if items.len() > 1 { format!("{} + {} 修正リスト", base.name, items.len() - 1) } else { base.name.clone() };
    list.sources = vec![ListSource { tag: tag.to_string(), file: list.source_file.clone(), sha256: base.sha256.clone(), pages: base.pages, header: list.header.clone(), rows: list.rows.len(), chain: items }];
    Ok(Built { list, head_sp: head, pending, gaps, warnings, used })
}

/// Chế độ chỉ dùng file đính kèm: List nào trong `only` không có ラフリスト (chỉ đính kèm bản sửa 「差分のみ」) thì chép từ kho
/// `store` ラフリスト hiện hành của List đó cùng các bản sửa đã áp **trước** bản sửa đính kèm đầu tiên (SP mới ≤ 比較 SP nhỏ nhất
/// của các bản đính kèm). Trả về {List: [tên file lấy từ kho]}; kho không có ラフリスト thì không chép gì.
fn borrow_base(only: &mut WeekDb, store: &WeekDb, tags: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for tag in tags {
        if only.files.iter().any(|f| f.tag == *tag && !f.diff) {
            continue;
        }
        let Some(first) = only.files.iter().filter(|f| f.tag == *tag && f.diff).map(|f| f.sp_compare).min() else { continue };
        let take: Vec<StoreFile> = chain(store, tag)
            .into_iter()
            .filter(|(f, s)| match s {
                Status::Base => true,
                Status::Applied | Status::Gap(_) => f.sp_now <= first,
                _ => false,
            })
            .filter(|(f, _)| !only.files.iter().any(|o| o.sha256 == f.sha256))
            .map(|(f, _)| f.clone())
            .collect();
        if !take.iter().any(|f| !f.diff) {
            continue;
        }
        out.insert(tag.clone(), take.iter().map(|f| f.name.clone()).collect());
        only.files.extend(take);
    }
    out
}

/// `--week`: `2026-36w` → giữ nguyên; `36` / `36w` / `36W` → năm mới nhất trong kho có tuần đó.
pub fn key_from_arg(root: &Path, week: &str) -> Option<String> {
    let w = week.trim().trim_end_matches(['w', 'W']);
    if let Some((y, n)) = w.split_once('-') {
        let n = n.trim_end_matches(['w', 'W']);
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        return (y.len() == 4 && digits(y) && digits(n)).then(|| key_of(y, n));
    }
    if w.is_empty() || !w.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    latest_key_for_week(root, w)
}

/// Tuần và nhãn List từ tên tờ rơi: `A_36w_AB_AA_o.pdf` → (`36`, [`A`, `B`]); `A_38w_A_AA_u.pdf` → (`38`, [`A`]).
pub fn flyer_week_tags(name: &str) -> Option<(String, Vec<String>)> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?:^|_)(\d{1,2})[wW]_([A-Z]{1,4})_").unwrap());
    let name = flyer_check::normalize::nfkc(name);
    let m = RE.captures(&name)?;
    Some((m[1].trim_start_matches('0').to_string(), m[2].chars().map(String::from).collect()))
}

/// Kết quả dùng kho cho một lượt kiểm.
pub struct Resolved {
    /// List hiện hành của từng List (tag) cần kiểm, đưa tiếp vào `merge`.
    pub lists: Vec<ShuseiList>,
    /// `stats.list_db` của báo cáo.
    pub stats: Value,
    /// Cảnh báo đưa vào báo cáo (file chờ, thiếu List, dòng áp không khớp…).
    pub warnings: Vec<String>,
    /// Ghi vào `<job>\内部データ\list-db-used.json`: lần chạy lại `--ai-review` dựng đúng các file này.
    pub snapshot: Value,
}

/// Lưu các 修正リスト đính kèm vào kho của tuần rồi dựng List hiện hành cho các List cần kiểm.
/// - Tuần: từ đầu 修正リスト đính kèm; không đính kèm thì từ tên tờ rơi (năm mới nhất trong kho có tuần đó).
/// - List cần kiểm: các List đính kèm, cộng các List ghi trong tên tờ rơi (`_AB_`) — không cần đính kèm lại List đã lưu.
/// - `snapshot` (lần chạy lại `--ai-review`): dựng đúng các file của lần chạy đầu, không lưu thêm.
/// - `attached_only` (chức năng kiểm thường): vẫn lưu file đính kèm vào kho, nhưng List chỉ dựng từ các file đính kèm của lượt.
pub fn resolve(root: &Path, attached: &[(PathBuf, ShuseiList)], proof_names: &[String], snapshot: Option<&Value>, week_arg: Option<&str>, attached_only: bool) -> Result<Resolved, String> {
    let mut warnings: Vec<String> = Vec::new();
    for (_, l) in attached {
        if l.header.year.is_empty() || l.header.week_no.is_empty() {
            return Err(format!("không đọc được năm / tuần ở đầu 修正リスト {}", l.source_file));
        }
    }
    let mut weeks: Vec<(String, String)> = attached.iter().map(|(_, l)| (l.header.year.clone(), l.header.week_no.trim_start_matches('0').to_string())).collect();
    weeks.sort();
    weeks.dedup();
    if weeks.len() > 1 {
        let names: Vec<String> = attached.iter().map(|(_, l)| format!("{} ({}年{})", l.source_file, l.header.year, l.header.week)).collect();
        return Err(format!("các 修正リスト không cùng tuần: {}", names.join(", ")));
    }
    let flyer: Vec<(String, Vec<String>)> = proof_names.iter().filter_map(|n| flyer_week_tags(n)).collect();
    let key = match (weeks.first(), week_arg) {
        (Some((year, week)), Some(arg)) => {
            let key = key_of(year, week);
            let a = arg.trim().trim_end_matches(['w', 'W']);
            let same = match a.split_once('-') {
                Some((y, n)) => key_of(y, n.trim_end_matches(['w', 'W'])) == key,
                None => a.trim_start_matches('0') == week.as_str(),
            };
            if !same {
                return Err(format!("--week {arg} khác tuần của 修正リスト đính kèm ({key})"));
            }
            key
        }
        (Some((year, week)), None) => key_of(year, week),
        (None, Some(arg)) => key_from_arg(root, arg).ok_or_else(|| format!("kho List chưa có tuần {arg} ({})", root.display()))?,
        (None, None) => {
            let week = flyer.first().map(|f| f.0.clone()).ok_or("không đính kèm 修正リスト và tên tờ rơi không cho biết tuần (vd A_36w_AB_AA_o.pdf): hãy đính kèm 修正リスト")?;
            latest_key_for_week(root, &week).ok_or_else(|| format!("Chưa có List đã lưu cho tuần {week}w ({}) và không đính kèm 修正リスト nào", root.display()))?
        }
    };
    let week_no = key.split_once('-').map(|(_, w)| w.trim_end_matches('w').to_string()).unwrap_or_default();
    let mut flyer_tags: Vec<String> = Vec::new();
    for (week, tags) in &flyer {
        if *week == week_no {
            for t in tags {
                if !flyer_tags.contains(t) {
                    flyer_tags.push(t.clone());
                }
            }
        }
    }
    if !flyer.is_empty() && flyer_tags.is_empty() {
        warnings.push(format!("Tên tờ rơi ghi tuần {}w nhưng 修正リスト là tuần {week_no}w: không lấy nhãn List từ tên tờ rơi", flyer[0].0));
    }
    let tag_of = |l: &ShuseiList| l.sources.first().map(|s| s.tag.clone()).unwrap_or_default();
    let mut attached_tags: Vec<String> = Vec::new();
    for (_, l) in attached {
        let t = tag_of(l);
        if !attached_tags.contains(&t) {
            attached_tags.push(t);
        }
    }
    attached_tags.sort();
    let parsed: BTreeMap<String, ShuseiList> = attached.iter().map(|(_, l)| (l.sha256.clone(), l.clone())).collect();
    let read = |f: &StoreFile| crate::parse::parse_list(&object_path(root, &f.sha256));

    let finish = |db: &mut WeekDb, tags: &[String], mode: &str, saved: Vec<Value>, mut warnings: Vec<String>, persist: bool| -> Result<Resolved, String> {
        let mut lists = Vec::new();
        let mut tag_stats = serde_json::Map::new();
        let mut used = serde_json::Map::new();
        let mut missing: Vec<String> = Vec::new();
        let before = db.rows_now.clone();
        for tag in tags {
            match build(db, tag, &parsed, &read) {
                Ok(b) => {
                    for (name, reason) in &b.pending {
                        warnings.push(format!("List {tag}: {name} chưa áp được — {reason}"));
                    }
                    for (name, note) in &b.gaps {
                        warnings.push(format!("List {tag}: {name} {note}"));
                    }
                    warnings.extend(b.warnings.iter().cloned());
                    let chain_json: Vec<Value> = b.list.sources[0]
                        .chain
                        .iter()
                        .map(|c| json!({ "name": c.name, "kind": if c.diff { "diff" } else { "base" }, "sp_now": c.sp_now, "sp_compare": c.sp_compare, "sp_time": c.sp_time, "rows": c.rows, "add": c.add, "chg": c.chg, "del": c.del }))
                        .collect();
                    tag_stats.insert(
                        tag.clone(),
                        json!({ "head_sp": b.head_sp, "rows": b.list.rows.len(), "chain": chain_json,
                            "pending": b.pending.iter().map(|(n, r)| json!({ "name": n, "reason": r })).collect::<Vec<_>>(),
                            "gaps": b.gaps.iter().map(|(n, r)| json!({ "name": n, "note": r })).collect::<Vec<_>>() }),
                    );
                    used.insert(tag.clone(), json!(b.used));
                    db.rows_now.insert(tag.clone(), b.list.rows.len());
                    lists.push(b.list);
                }
                Err(e) if attached_tags.contains(tag) || mode == "snapshot" => return Err(e),
                Err(_) => {
                    missing.push(tag.clone());
                    warnings.push(format!("Tờ rơi dùng chung List {tag} nhưng tuần {} chưa có ラフリスト của List {tag}: hàng của List {tag} chưa được đối chiếu — hãy đính kèm 修正リスト {tag}", db.key));
                }
            }
        }
        if lists.is_empty() {
            return Err(format!("tuần {} chưa có List nào dùng được cho lượt kiểm này", db.key));
        }
        if persist && (!saved.is_empty() || before != db.rows_now) {
            write(root, db)?;
        }
        let stats = json!({ "store": root.display().to_string(), "key": db.key, "week": format!("{}w", db.week_no), "year": db.year, "mode": mode,
            "attached": saved, "tags": tag_stats, "missing_tags": missing, "files_in_store": db.files.len() });
        Ok(Resolved { lists, stats, warnings, snapshot: json!({ "key": db.key, "tags": used }) })
    };

    // Chạy lại `--ai-review`: dựng đúng các file của lần đầu để `finding_id` không đổi.
    if let Some(snap) = snapshot.filter(|v| v.get("key").and_then(Value::as_str) == Some(key.as_str())) {
        let db = load(root, &key)?;
        let wanted: Vec<(String, Vec<String>)> = snap
            .get("tags")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(t, v)| (t.clone(), v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()))
            .collect();
        let present = wanted.iter().all(|(_, shas)| shas.iter().all(|sha| db.files.iter().any(|f| f.sha256 == *sha)));
        if present && !wanted.is_empty() {
            let mut frozen = db.clone();
            frozen.files.retain(|f| wanted.iter().any(|(t, shas)| *t == f.tag && shas.contains(&f.sha256)));
            let tags: Vec<String> = wanted.iter().map(|(t, _)| t.clone()).collect();
            return finish(&mut frozen, &tags, "snapshot", Vec::new(), warnings, false);
        }
        warnings.push("List đã lưu của tuần đã đổi so với lần chạy đầu (có file bị gỡ): dựng lại theo kho hiện tại — finding_id có thể khác lần đầu".into());
    }

    let _lock = lock(root, &key)?;
    let mut db = load(root, &key)?;
    let mut order: Vec<&(PathBuf, ShuseiList)> = attached.iter().collect();
    order.sort_by_key(|(_, l)| (tag_of(l), l.header.sp_now.unwrap_or(0)));
    let mut saved: Vec<Value> = Vec::new();
    for (path, l) in order {
        let tag = tag_of(l);
        let file = file_of(l, &tag);
        let (name, sha, kind) = (file.name.clone(), file.sha256.clone(), if file.diff { "diff" } else { "base" });
        let outcome = match add(&mut db, file) {
            Added::AlreadySaved => "already_saved".to_string(),
            Added::Removed => {
                warnings.push(if attached_only {
                    format!("{name} đã được gỡ khỏi kho theo yêu cầu người phụ trách: không lưu lại vào kho (lượt này vẫn kiểm với file này vì được đính kèm)")
                } else {
                    format!("{name} đã được gỡ khỏi kho theo yêu cầu người phụ trách: không lưu lại và không dùng")
                });
                "removed".to_string()
            }
            added => match store_pdf(root, &sha, path) {
                Ok(()) => match added {
                    Added::Replaced(old) => format!("replaced:{old}"),
                    _ => "saved".to_string(),
                },
                Err(e) => {
                    db.files.retain(|f| f.sha256 != sha);
                    return Err(format!("không lưu được {name} vào kho List: {e}"));
                }
            },
        };
        saved.push(json!({ "name": name, "tag": tag, "kind": kind, "sp_now": l.header.sp_now, "sp_compare": l.header.sp_compare, "outcome": outcome }));
    }
    let tags: Vec<String> = if attached_tags.is_empty() {
        flyer_tags.clone()
    } else if flyer_tags.is_empty() || attached_tags.iter().any(|t| !flyer_tags.contains(t)) {
        attached_tags.clone()
    } else {
        flyer_tags.clone()
    };
    if tags.is_empty() {
        return Err("không xác định được List nào cần kiểm (không đính kèm 修正リスト, tên tờ rơi không có nhãn List)".into());
    }
    // Lưu danh mục trước khi dựng: file đính kèm vẫn được lưu kể cả khi lượt này dừng vì thiếu ラフリスト.
    if saved.iter().any(|s| s["outcome"].as_str().is_some_and(|o| o == "saved" || o.starts_with("replaced"))) {
        write(root, &mut db)?;
    }
    if !attached_only {
        return finish(&mut db, &tags, "store", saved, warnings, true);
    }
    // Chỉ kiểm với file đính kèm (chức năng kiểm thường, như prompt kiểm thường của hệ York): vẫn lưu vào kho ở trên,
    // nhưng List chỉ dựng từ các file đính kèm của lượt này (ラフリスト + các bản sửa đính kèm cùng).
    if attached.is_empty() {
        return Err("chế độ chỉ dùng file đính kèm cần ít nhất một 修正リスト".into());
    }
    // Dựng danh mục riêng từ đúng các file đính kèm (không lấy gì của kho: kể cả file từng bị gỡ khỏi kho vẫn được dùng,
    // vì người dùng vừa đính kèm nó). List chỉ đọc từ các file vừa đọc ở lượt này (`parsed`), không đọc PDF trong kho.
    let mut only = WeekDb { key: db.key.clone(), year: db.year.clone(), week_no: db.week_no.clone(), ..Default::default() };
    let mut order: Vec<&(PathBuf, ShuseiList)> = attached.iter().collect();
    order.sort_by_key(|(_, l)| (tag_of(l), l.header.sp_now.unwrap_or(0)));
    for (_, l) in order {
        if let Added::Replaced(old) = add(&mut only, file_of(l, &tag_of(l))) {
            warnings.push(format!("{old} và {} cùng List, cùng SP: dùng {} (file đính kèm sau)", l.source_file, l.source_file));
        }
    }
    // Đính kèm chỉ có bản sửa 「差分のみ」 của một List (người dùng 2026-11-26: "các bản list này vẫn được check"): lấy
    // ラフリスト của List đó (và các bản sửa trước bản đính kèm đầu tiên) từ kho tuần, rồi áp các bản sửa đính kèm lên.
    let borrowed = borrow_base(&mut only, &db, &attached_tags);
    let mut r = match finish(&mut only, &attached_tags, "attached", saved, warnings, false) {
        Ok(r) => r,
        Err(e) if e.contains("chưa có ラフリスト") => {
            let tag = e.split("của List ").nth(1).and_then(|s| s.split(';').next()).unwrap_or("").trim().to_string();
            return Err(format!(
                "Các 修正リスト đính kèm của List {tag} chỉ là bản sửa 「差分のみ」 (chỉ ghi dòng thay đổi), không có ラフリスト (List đầy đủ),                  và kho List tuần {} cũng chưa có ラフリスト của List {tag} — hãy đính kèm thêm ラフリスト của List {tag}",
                db.key
            ));
        }
        Err(e) => return Err(e),
    };
    if !borrowed.is_empty() {
        r.stats["borrowed"] = json!(borrowed);
    }
    for t in flyer_tags.iter().filter(|t| !attached_tags.contains(t)) {
        r.warnings.push(format!(
            "Tờ rơi dùng chung List {t} nhưng lượt này không đính kèm 修正リスト {t} (chỉ kiểm với file đính kèm): hàng của List {t} chưa được đối chiếu"
        ));
        if let Some(arr) = r.stats.get_mut("missing_tags").and_then(Value::as_array_mut) {
            arr.push(json!(t));
        }
    }
    // Số file của cả kho tuần (không phải chỉ các file đính kèm).
    r.stats["files_in_store"] = json!(db.files.len());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::ShuseiHeader;

    fn file(tag: &str, name: &str, diff: bool, now: i64, cmp: i64) -> StoreFile {
        StoreFile { tag: tag.into(), name: name.into(), sha256: format!("sha-{name}"), diff, sp_now: now, sp_compare: cmp, added_at: name.into(), ..Default::default() }
    }

    fn row(sima: &str, mark: &str, price: i64) -> ShuseiRow {
        ShuseiRow { sima: sima.into(), mark: mark.into(), name: format!("商品{sima}"), price_ex: Some(price), ..Default::default() }
    }

    fn list(name: &str, diff: bool, now: i64, cmp: i64, rows: Vec<ShuseiRow>) -> ShuseiList {
        ShuseiList { source_file: name.into(), sha256: format!("sha-{name}"), header: ShuseiHeader { sp_now: Some(now), sp_compare: Some(cmp), diff_only: diff, week: "36W-A".into(), ..Default::default() }, rows, ..Default::default() }
    }

    #[test]
    fn borrow_base_from_store_when_only_diffs_attached() {
        let mut store = WeekDb::default();
        for f in [file("A", "ラフ4", false, 4, 4), file("A", "修正8", true, 8, 4), file("A", "修正10", true, 10, 8), file("B", "ラフB4", false, 4, 4)] {
            store.files.push(f);
        }
        // A: chỉ đính kèm bản sửa SP10 (so với SP8) → lấy ラフ4 + 修正8 từ kho.
        let mut only = WeekDb::default();
        only.files.push(file("A", "修正10", true, 10, 8));
        let got = borrow_base(&mut only, &store, &["A".to_string()]);
        assert_eq!(got.get("A"), Some(&vec!["ラフ4".to_string(), "修正8".to_string()]));
        assert_eq!(head_sp(&only, "A"), Some(10));
        // A: đính kèm bản sửa SP8 (so với SP4) → chỉ lấy ラフ4, không lấy 修正10 mới hơn của kho.
        let mut only = WeekDb::default();
        only.files.push(file("A", "修正8", true, 8, 4));
        let got = borrow_base(&mut only, &store, &["A".to_string()]);
        assert_eq!(got.get("A"), Some(&vec!["ラフ4".to_string()]));
        assert_eq!(head_sp(&only, "A"), Some(8));
        // Đã đính kèm ラフリスト → không lấy gì; kho không có ラフリスト của List C → không lấy gì.
        let mut only = WeekDb::default();
        only.files.push(file("B", "ラフB4", false, 4, 4));
        only.files.push(file("C", "修正C8", true, 8, 4));
        assert!(borrow_base(&mut only, &store, &["B".to_string(), "C".to_string()]).is_empty());
        assert_eq!(only.files.len(), 2);
    }

    #[test]
    fn chain_statuses() {
        let mut db = WeekDb { key: "2026-36w".into(), ..Default::default() };
        // Chưa có List đầy đủ: bản sửa chờ.
        assert_eq!(add(&mut db, file("A", "d8", true, 8, 4)), Added::Saved);
        assert!(matches!(chain(&db, "A")[0].1, Status::Pending(_)));
        assert_eq!(head_sp(&db, "A"), None);
        add(&mut db, file("A", "raf", false, 4, 4));
        add(&mut db, file("A", "d14", true, 14, 13));
        add(&mut db, file("A", "d19", true, 19, 14));
        let st = |db: &WeekDb| {
            chain(db, "A").iter().map(|(f, s)| format!("{}:{}", f.name, if matches!(s, Status::Gap(_)) { "gap" } else { s.key() })).collect::<Vec<_>>().join(" ")
        };
        // Thiếu SP13 (người dùng 2026-11-19: vẫn áp): 14 áp kèm ghi chú thiếu SP 8 → 13, 19 nối tiếp.
        assert_eq!(st(&db), "raf:base d8:applied d14:gap d19:applied");
        assert_eq!(head_sp(&db, "A"), Some(19));
        assert!(matches!(&chain(&db, "A")[2].1, Status::Gap(n) if n.contains("SP 8 → SP 13")));
        assert_eq!(chain(&db, "A")[2].1.key(), "applied");
        add(&mut db, file("A", "d13", true, 13, 8));
        assert_eq!(st(&db), "raf:base d8:applied d13:applied d14:applied d19:applied");
        assert_eq!(head_sp(&db, "A"), Some(19));
        // Cùng sha → đã lưu; cùng List + cùng SP, file khác → thay.
        assert_eq!(add(&mut db, file("A", "d13", true, 13, 8)), Added::AlreadySaved);
        let mut again = file("A", "d13b", true, 13, 8);
        again.sha256 = "khac".into();
        assert_eq!(add(&mut db, again), Added::Replaced("d13".into()));
        assert_eq!(db.replaced.len(), 1);
        // List đầy đủ mới hơn (SP 10) đè lên: bản sửa SP ≤ 10 hết hiệu lực, SP13 (so với 8) áp đè kèm ghi chú.
        add(&mut db, file("A", "raf10", false, 10, 10));
        assert_eq!(st(&db), "raf10:base raf:superseded d8:superseded d13b:gap d14:applied d19:applied");
        assert!(matches!(&chain(&db, "A")[3].1, Status::Gap(n) if n.contains("đè lên")));
        // List khác không lẫn.
        add(&mut db, file("B", "rafB", false, 4, 4));
        assert_eq!(tags(&db), vec!["A".to_string(), "B".to_string()]);
        assert_eq!(chain(&db, "B").len(), 1);
        // Gỡ: không tự lưu lại.
        assert_eq!(remove(&mut db, "rafB"), vec!["rafB".to_string()]);
        assert_eq!(add(&mut db, file("B", "rafB", false, 4, 4)), Added::Removed);
    }

    #[test]
    fn build_applies_marks() {
        let mut db = WeekDb { key: "2026-36w".into(), ..Default::default() };
        let base = list("raf", false, 4, 4, vec![row("1", "", 98), row("2", "", 178), row("3", "", 258)]);
        let mut chg = row("2", "△", 158);
        chg.old_price_ex = Some(178);
        let d8 = list("d8", true, 8, 4, vec![chg, row("3", "×", 258), row("4", "○", 398)]);
        let mut wrong = row("1", "△", 108);
        wrong.old_price_ex = Some(99);
        let d13 = list("d13", true, 13, 8, vec![wrong, row("9", "×", 1)]);
        let mut parsed = BTreeMap::new();
        for l in [&base, &d8, &d13] {
            add(&mut db, file_of(l, "A"));
            parsed.insert(l.sha256.clone(), l.clone());
        }
        let built = build(&db, "A", &parsed, &|_| Err("không có trong kho".into())).unwrap();
        let got: Vec<(String, i64, String)> = built.list.rows.iter().map(|r| (r.sima.clone(), r.price_ex.unwrap(), r.source_file.clone())).collect();
        assert_eq!(got, vec![("1".into(), 108, "d13".into()), ("2".into(), 158, "d8".into()), ("4".into(), 398, "d8".into())]);
        assert_eq!(built.head_sp, 13);
        assert_eq!(built.list.rows.iter().map(|r| r.index).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert!(built.list.rows.iter().all(|r| r.mark.is_empty() && r.origin == "A"));
        // Giá cũ lệch và × mã không có → cảnh báo, không âm thầm.
        assert_eq!(built.warnings.len(), 2);
        assert_eq!(built.list.sources[0].chain.len(), 3);
        assert_eq!(built.used.len(), 3);
        // Chưa có List đầy đủ → lỗi rõ.
        let mut only = WeekDb { key: "2026-37w".into(), ..Default::default() };
        add(&mut only, file_of(&d8, "A"));
        assert!(build(&only, "A", &parsed, &|_| Err(String::new())).is_err());
        // Thiếu bản sửa ở giữa (chỉ có ラフ SP4 + SP8→13): vẫn áp, ghi khoảng thiếu (người dùng 2026-11-19).
        let mut gap = WeekDb { key: "2026-38w".into(), ..Default::default() };
        add(&mut gap, file_of(&base, "A"));
        add(&mut gap, file_of(&d13, "A"));
        let built = build(&gap, "A", &parsed, &|_| Err(String::new())).unwrap();
        assert_eq!(built.head_sp, 13);
        assert!(built.pending.is_empty());
        assert_eq!(built.gaps.len(), 1);
        assert!(built.gaps[0].1.contains("SP 4 → SP 8"));
        let got: Vec<(String, i64)> = built.list.rows.iter().map(|r| (r.sima.clone(), r.price_ex.unwrap())).collect();
        assert_eq!(got, vec![("1".into(), 108), ("2".into(), 178), ("3".into(), 258)]);
        // Nạp thêm bản ở giữa sau: chuỗi tự xếp lại, hết ghi chú thiếu.
        add(&mut gap, file_of(&d8, "A"));
        let built = build(&gap, "A", &parsed, &|_| Err(String::new())).unwrap();
        assert!(built.gaps.is_empty());
        assert_eq!(built.list.rows.len(), 3);
    }

    #[test]
    fn flyer_name_week_and_tags() {
        assert_eq!(flyer_week_tags("A_36w_AB_AA_o.pdf"), Some(("36".into(), vec!["A".into(), "B".into()])));
        assert_eq!(flyer_week_tags("A_38w_A_AA_u.pdf"), Some(("38".into(), vec!["A".into()])));
        assert_eq!(flyer_week_tags("チラシ表.pdf"), None);
        let dir = std::env::temp_dir().join(format!("shusei-listdb-key-{}", std::process::id()));
        assert_eq!(key_from_arg(&dir, "2026-36w"), Some("2026-36w".into()));
        assert_eq!(key_from_arg(&dir, "2026-036"), Some("2026-36w".into()));
        assert_eq!(key_from_arg(&dir, "36w"), None);
        assert_eq!(key_from_arg(&dir, "abc"), None);
    }

    #[test]
    fn json_round_trip() {
        let dir = std::env::temp_dir().join(format!("shusei-listdb-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut db = load(&dir, "2026-36w").unwrap();
        assert!(db.files.is_empty());
        add(&mut db, file("A", "raf", false, 4, 4));
        add(&mut db, file("A", "d8", true, 8, 4));
        db.rows_now.insert("A".into(), 793);
        {
            let _lock = lock(&dir, "2026-36w").unwrap();
            write(&dir, &mut db).unwrap();
        }
        let back = load(&dir, "2026-36w").unwrap();
        assert_eq!(back.files.len(), 2);
        assert_eq!(head_sp(&back, "A"), Some(8));
        assert_eq!(back.rows_now.get("A"), Some(&793));
        assert_eq!(keys(&dir), vec!["2026-36w".to_string()]);
        assert_eq!(latest_key_for_week(&dir, "36"), Some("2026-36w".into()));
        assert_eq!(key_of("2026", "36"), "2026-36w");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
