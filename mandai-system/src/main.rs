//! shusei-check: kiểm tờ rơi 万代 với 修正リスト (SIMA). Hệ riêng, tách khỏi flyer-check.
//!
//! ```text
//! shusei-check.exe [--list-file <修正リスト.pdf> …] --proof-file <tờ rơi 表.pdf> [--proof-file <tờ rơi ウラ.pdf>]
//!                  [--side 表|ウラ] [--edition 大型|小型] [--lang vi|ja] [--ai-review <ai-review.json>]
//!                  [--week 36w|2026-36w] [--no-list-db] [--output-dir <dir>] [--json]
//! shusei-check.exe --list-db-show [--week 36w|2026-36w]
//! shusei-check.exe --list-db-remove <tên file | sha256> [--week 36w|2026-36w]
//! shusei-check.exe --list-info --list-file <修正リスト.pdf> …
//! ```
//!
//! List đã lưu theo tuần (`list_db`, người dùng 2026-11-17): mỗi 修正リスト đính kèm được lưu vào kho của tuần
//! (`2026-36w`…); List kiểm = ラフリスト + các bản sửa 「差分のみ」 đã nạp của tuần đó, bản nạp sau đè lên bản cũ.
//! Không cần đính kèm lại List đã lưu: tờ rơi `A_36w_AB_AA_o.pdf` tự lấy List A và B của tuần 36.
//! `--attached-only` (chức năng kiểm thường, như hệ York): vẫn lưu List đính kèm vào kho, nhưng chỉ kiểm với các file đính kèm.
//! `--no-list-db`: chỉ kiểm đúng các --list-file, không lưu.
//!
//! Nghiệp vụ như `flyer-check.exe check` (mục ①–⑤, 5 màu, vòng AI kiểm chứng `--ai-review`). Mã thoát như `check`:
//! 0 ĐẠT, 1 CÓ LỖI (🔴🟠🖼️), 2 CẦN XÁC NHẬN / chưa kiểm hết, 3 đầu vào sai.

mod business;
mod check;
mod claude;
mod kaku;
mod list_db;
mod merge;
mod parse;
mod report;
mod sales_copy;
mod scope;

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use scope::{ListEdition, Side};

const RESULTS_DIR: &str = "結果";
/// Ảnh chụp kho của lượt kiểm (trong `内部データ`): lần chạy lại `--ai-review` dựng đúng các List này.
const LIST_DB_USED: &str = "list-db-used.json";

struct Args {
    /// Một hay nhiều 修正リスト cùng 折込 (vd 36W-A + 36W-B cho tờ rơi dùng chung `A_36w_AB`), xem `merge`.
    list_files: Vec<PathBuf>,
    proofs: Vec<PathBuf>,
    side: Option<String>,
    edition: String,
    lang: String,
    output_dir: Option<PathBuf>,
    ai_review: Option<PathBuf>,
    json: bool,
    /// Chỉ đọc các --list-file và in JSON (đầu List, số dòng, dấu ○△×, cảnh báo); không cần tờ rơi.
    list_info: bool,
    /// Không dùng kho List theo tuần: chỉ kiểm đúng các --list-file.
    no_list_db: bool,
    /// Tuần của kho (`36`, `36w`, `2026-36w`): cho --list-db-show / --list-db-remove, hoặc khi không đính kèm List
    /// và tên tờ rơi không có tuần.
    week: Option<String>,
    /// In danh mục kho List theo tuần (JSON) rồi thoát.
    list_db_show: bool,
    /// Gỡ file khỏi kho (tên file hoặc sha256) rồi thoát; file đã gỡ không tự lưu lại.
    list_db_remove: Vec<String>,
    /// Chỉ dựng List từ các --list-file của lượt (vẫn lưu vào kho), không lấy file đã lưu trước.
    attached_only: bool,
}

fn usage() -> &'static str {
    "usage: shusei-check [--list-file <修正リスト.pdf> …] --proof-file <tờ rơi.pdf> [--proof-file <mặt kia.pdf>] \
     [--side 表|ウラ] [--edition 大型|小型] [--lang vi|ja] [--ai-review <ai-review.json>] [--week 36w] [--attached-only] [--no-list-db] [--output-dir <dir>] [--json]\n\
     shusei-check --list-db-show [--week 36w] | --list-db-remove <tên file|sha256> [--week 36w] | --list-info --list-file <修正リスト.pdf> …"
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args { list_files: Vec::new(), proofs: Vec::new(), side: None, edition: "大型".into(), lang: "vi".into(), output_dir: None, ai_review: None, json: false, list_info: false, no_list_db: false, week: None, list_db_show: false, list_db_remove: Vec::new(), attached_only: false };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} cần giá trị"));
        match a.as_str() {
            "--list-file" => args.list_files.push(PathBuf::from(value("--list-file")?)),
            "--proof-file" => args.proofs.push(PathBuf::from(value("--proof-file")?)),
            "--side" => args.side = Some(value("--side")?),
            "--edition" => args.edition = value("--edition")?,
            "--lang" => args.lang = value("--lang")?,
            "--output-dir" => args.output_dir = Some(PathBuf::from(value("--output-dir")?)),
            "--ai-review" => args.ai_review = Some(PathBuf::from(value("--ai-review")?)),
            "--json" => args.json = true,
            "--list-info" => args.list_info = true,
            "--no-list-db" => args.no_list_db = true,
            "--week" => args.week = Some(value("--week")?),
            "--list-db-show" => args.list_db_show = true,
            "--list-db-remove" => args.list_db_remove.push(value("--list-db-remove")?),
            "--attached-only" => args.attached_only = true,
            "-h" | "--help" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            other => return Err(format!("tham số lạ: {other}")),
        }
    }
    Ok(args)
}

/// `--list-info`: đọc từng 修正リスト và in JSON để soát bộ đọc (không ghi gì).
fn list_info(files: &[PathBuf]) -> i32 {
    let mut out = Vec::new();
    for path in files {
        match parse::parse_list(path) {
            Ok(l) => {
                let count = |m: &str| l.rows.iter().filter(|r| r.mark == m).count();
                let rows: Vec<serde_json::Value> = l
                    .rows
                    .iter()
                    .map(|r| json!({ "sima": r.sima, "mark": r.mark, "page": r.page, "name": r.name, "price_ex": r.price_ex, "price_in": r.price_in_raw, "old_price_ex": r.old_price_ex,
                        "hikeisai": r.hikeisai, "period_large": r.period_large, "side_large": r.side_large, "grouping_id": r.grouping_id, "changed": r.changed,
                        "size": r.size, "limit_info": r.limit_info, "matome_chirashi": r.matome_chirashi, "matome_kind": r.matome_kind }))
                    .collect();
                out.push(json!({ "file": l.source_file, "sha256": l.sha256, "pages": l.pages, "week": l.header.week, "week_no": l.header.week_no, "year": l.header.year,
                    "orikomi": l.header.orikomi, "list_title": l.header.list_title, "sp_now": l.header.sp_now, "sp_time": l.header.sp_time, "sp_compare": l.header.sp_compare,
                    "diff_only": l.header.diff_only, "rows": l.rows.len(), "marks": { "add": count("○"), "chg": count("△"), "del": count("×"), "none": count("") },
                    "warnings": l.warnings, "data": rows }));
            }
            Err(e) => out.push(json!({ "file": path.display().to_string(), "error": e })),
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap_or_default());
    0
}

/// `--list-db-show`: một tuần → danh mục đầy đủ; không ghi tuần → tóm tắt mọi tuần trong kho.
fn list_db_show(root: &Path, week: Option<&str>) -> i32 {
    let out = match week {
        Some(w) => match list_db::key_from_arg(root, w) {
            Some(key) => match list_db::load(root, &key) {
                Ok(db) => list_db::to_value(&db),
                Err(e) => return invalid(true, &e),
            },
            None => return invalid(true, &format!("kho List chưa có tuần {w} ({})", root.display())),
        },
        None => {
            let weeks: Vec<Value> = list_db::keys(root)
                .iter()
                .filter_map(|k| list_db::load(root, k).ok())
                .map(|db| {
                    let v = list_db::to_value(&db);
                    json!({ "key": db.key, "week": v["week"], "updated_at": db.updated_at, "files": db.files.len(), "tags": v["tags"] })
                })
                .collect();
            json!({ "store": root, "weeks": weeks })
        }
    };
    println!("{}", flyer_check::pyjson::dumps_indent(&out, 2));
    0
}

/// `--list-db-remove`: gỡ file khỏi danh mục (giữ PDF trong `objects` để tra lại). Không ghi tuần → tìm mọi tuần.
fn list_db_remove(root: &Path, week: Option<&str>, needles: &[String]) -> i32 {
    let keys: Vec<String> = match week {
        Some(w) => list_db::key_from_arg(root, w).into_iter().collect(),
        None => list_db::keys(root),
    };
    let mut removed = Vec::new();
    for key in keys {
        let _lock = match list_db::lock(root, &key) {
            Ok(l) => l,
            Err(e) => return invalid(true, &e),
        };
        let mut db = match list_db::load(root, &key) {
            Ok(db) => db,
            Err(e) => return invalid(true, &e),
        };
        let gone: Vec<String> = needles.iter().flat_map(|n| list_db::remove(&mut db, n)).collect();
        if !gone.is_empty() {
            if let Err(e) = list_db::write(root, &mut db) {
                return invalid(true, &e);
            }
            removed.push(json!({ "key": key, "files": gone }));
        }
    }
    if removed.is_empty() {
        return invalid(true, &format!("không thấy file {} trong kho List ({})", needles.join(", "), root.display()));
    }
    println!("{}", flyer_check::pyjson::dumps_indent(&json!({ "removed": removed }), 2));
    0
}

/// Thư mục gốc của shusei-check: `<gốc>\target\release\shusei-check.exe` → `<gốc>`; không thì thư mục exe.
fn tool_root() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    dir.ancestors().find(|a| a.join("Cargo.toml").is_file() && a.join("src").join("main.rs").is_file()).map(Path::to_path_buf).unwrap_or(dir)
}

/// Thư mục flyer-check (chỉ đọc: Java + JAR ODL). `SHUSEI_FLYER_CHECK_ROOT`, không thì thư mục `flyer-check`
/// cạnh một thư mục cha của exe / thư mục hiện tại.
fn flyer_check_root() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("SHUSEI_FLYER_CHECK_ROOT").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(v));
    }
    let has_jar = |p: &Path| p.join("java").join("opendataloader-pdf-cli").join("target").is_dir();
    let mut starts = vec![tool_root()];
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for anc in start.ancestors() {
            if has_jar(anc) {
                return Some(anc.to_path_buf());
            }
            let sibling = anc.join("flyer-check");
            if has_jar(&sibling) {
                return Some(sibling);
            }
        }
    }
    None
}

/// Trỏ Java và JAR ODL vào thư mục flyer-check khi chưa đặt. Gọi trước khi sinh luồng nào.
fn configure_runtime() {
    let Some(root) = flyer_check_root() else { return };
    if std::env::var_os("FLYER_CHECK_JAVA_HOME").is_none_or(|v| v.is_empty()) && root.join("runtime").join("java").is_dir() {
        // SAFETY: chưa có luồng nào khác.
        unsafe { std::env::set_var("FLYER_CHECK_JAVA_HOME", root.join("runtime").join("java")) };
    }
    if std::env::var_os("FLYER_CHECK_ODL_JAR").is_none_or(|v| v.is_empty()) {
        let target = root.join("java").join("opendataloader-pdf-cli").join("target");
        let mut jars: Vec<PathBuf> = std::fs::read_dir(&target)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                n.starts_with("opendataloader-pdf-cli-") && n.ends_with(".jar")
            })
            .collect();
        jars.sort();
        if let Some(jar) = jars.pop() {
            // SAFETY: chưa có luồng nào khác.
            unsafe { std::env::set_var("FLYER_CHECK_ODL_JAR", jar) };
        }
    }
}

fn safe(s: &str) -> String {
    s.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect()
}

/// `<gốc>\結果\修正リスト_<折込>_<面>面_<版>版_<YYYYMMDD>_<NN>`. Không bắt đầu bằng `<số>号`: web tự gắn thư mục
/// `<kỳ>号_…` vào project của 号 đó (projects.mjs `issueOf`), mà 折込 `1110` của 万代 không phải 号 1110 của IY.
fn new_output_dir(orikomi: &str, faces: &str, edition: ListEdition) -> PathBuf {
    let root = tool_root().join(RESULTS_DIR);
    let mut parts = vec!["修正リスト".to_string()];
    if !orikomi.is_empty() {
        parts.push(safe(orikomi));
    }
    parts.push(format!("{}面", safe(faces)));
    parts.push(format!("{}版", edition.label()));
    parts.push(chrono::Local::now().format("%Y%m%d").to_string());
    let prefix = parts.join("_");
    let used = std::fs::read_dir(&root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_prefix(&format!("{prefix}_")).and_then(|n| n.parse::<u32>().ok()))
        .max()
        .unwrap_or(0);
    root.join(format!("{prefix}_{:02}", used + 1))
}

fn invalid(json_mode: bool, message: &str) -> i32 {
    if json_mode {
        println!("{}", json!({ "status": "INVALID_INPUT", "error": message }));
    } else {
        println!("report_status: INVALID_INPUT\n{message}");
    }
    3
}

fn main() {
    configure_runtime();
    let code = run();
    flyer_check::flyer::render::clear_render_cache();
    std::process::exit(code);
}

fn run() -> i32 {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{}", usage());
            return invalid(false, &e);
        }
    };
    let json_mode = args.json;
    if args.list_info {
        return list_info(&args.list_files);
    }
    let store = list_db::store_root(&tool_root());
    if args.list_db_show {
        return list_db_show(&store, args.week.as_deref());
    }
    if !args.list_db_remove.is_empty() {
        return list_db_remove(&store, args.week.as_deref(), &args.list_db_remove);
    }
    if args.list_files.is_empty() && args.no_list_db {
        return invalid(json_mode, "thiếu --list-file (修正リスト PDF); bỏ --no-list-db để dùng List đã lưu theo tuần");
    }
    if args.proofs.is_empty() {
        return invalid(json_mode, "thiếu --proof-file (tờ rơi PDF)");
    }
    if args.proofs.len() > 2 {
        return invalid(json_mode, "tối đa 2 --proof-file (表 và ウラ)");
    }
    let Some(edition) = ListEdition::parse(&args.edition) else { return invalid(json_mode, "--edition chỉ nhận 大型 hoặc 小型") };
    if !matches!(args.lang.as_str(), "vi" | "ja") {
        return invalid(json_mode, "--lang chỉ nhận vi hoặc ja");
    }
    for p in args.list_files.iter().chain(&args.proofs) {
        if !p.is_file() {
            return invalid(json_mode, &format!("không thấy file: {}", p.display()));
        }
    }
    // Mặt của từng tờ rơi: --side (chỉ khi 1 file) hoặc tên file (_o / omo = 表, _u / ura = ウラ).
    let mut proofs: Vec<(Side, PathBuf)> = Vec::new();
    for p in &args.proofs {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let side = match (&args.side, args.proofs.len()) {
            (Some(s), 1) => match Side::parse(s) {
                Some(side) => side,
                None => return invalid(json_mode, "--side chỉ nhận 表 hoặc ウラ"),
            },
            (Some(_), _) => return invalid(json_mode, "--side chỉ dùng khi có 1 --proof-file; 2 file thì mặt lấy từ tên file (_o / _u)"),
            (None, _) => match Side::from_file_name(&name) {
                Some(side) => side,
                None => return invalid(json_mode, &format!("không đoán được mặt của {name} (cần _o / _u, 表 / ウラ hoặc omo / ura trong tên); dùng --side")),
            },
        };
        if proofs.iter().any(|(s, _)| *s == side) {
            return invalid(json_mode, &format!("hai tờ rơi cùng mặt {}", side.label()));
        }
        proofs.push((side, p.clone()));
    }
    proofs.sort();

    let mut attached: Vec<(PathBuf, parse::ShuseiList)> = Vec::new();
    for (i, path) in args.list_files.iter().enumerate() {
        match parse::parse_list(path) {
            Ok(mut l) => {
                // Nhãn List: chữ sau `W-` của tuần, không thì từ tên file, không thì thứ tự (xem `merge::list_tag`).
                let tag = merge::list_tag(&l.header.week, &l.source_file, i);
                for row in &mut l.rows {
                    row.list_tag = tag.clone();
                    row.origin = tag.clone();
                }
                for s in &mut l.sources {
                    s.tag = tag.clone();
                }
                attached.push((path.clone(), l))
            }
            Err(e) => return invalid(json_mode, &format!("không đọc được 修正リスト {}: {e}", path.display())),
        }
    }
    // Thư mục kết quả đã biết trước (chạy lại --ai-review / --output-dir).
    let fixed_out = args.output_dir.clone().or_else(|| args.ai_review.as_ref().and_then(|p| std::path::absolute(p).ok()).and_then(|p| p.parent().map(Path::to_path_buf)));
    // Kho List theo tuần: lưu List đính kèm, dựng List hiện hành (ラフ + các bản sửa) của các List cần kiểm.
    let mut db_warnings = Vec::new();
    let mut db_stats = None;
    let mut db_snapshot = None;
    let lists: Vec<parse::ShuseiList> = if args.no_list_db {
        attached.into_iter().map(|(_, l)| l).collect()
    } else {
        let snapshot: Option<Value> = args
            .ai_review
            .as_ref()
            .and(fixed_out.as_ref())
            .and_then(|d| std::fs::read(d.join(flyer_check::datapaths::DEBUG_DIR).join(LIST_DB_USED)).ok())
            .and_then(|b| serde_json::from_slice(&b).ok());
        let names: Vec<String> = args.proofs.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
        match list_db::resolve(&store, &attached, &names, snapshot.as_ref(), args.week.as_deref(), args.attached_only) {
            Ok(r) => {
                db_warnings = r.warnings;
                db_stats = Some(r.stats);
                db_snapshot = Some(r.snapshot);
                r.lists
            }
            Err(e) => return invalid(json_mode, &e),
        }
    };
    let (mut list, merge_stats) = match merge::merge(lists, edition) {
        Ok(v) => v,
        Err(e) => return invalid(json_mode, &e),
    };
    list.warnings.extend(db_warnings);
    let faces: String = proofs.iter().map(|(s, _)| s.label()).collect();
    // Như `check --ai-review` của flyer-check: chạy lại với ai-review.json thì ghi vào thư mục của file đó.
    let ai_entries = match &args.ai_review {
        Some(p) => match flyer_check::report::load_ai_review(p) {
            Ok(entries) => Some(entries),
            Err(e) => return invalid(json_mode, &format!("ai-review.json không hợp lệ: {e}")),
        },
        None => None,
    };
    let out_dir = fixed_out.unwrap_or_else(|| new_output_dir(&list.header.orikomi, &faces, edition));
    let out_dir = std::path::absolute(&out_dir).unwrap_or(out_dir);
    eprintln!("出力先: {}", out_dir.display());

    let records = check::build_records(&list);
    let mut runs = Vec::new();
    for (side, proof) in &proofs {
        match check::run_side(&list, edition, *side, proof, &records) {
            Ok(run) => runs.push(run),
            Err(e) => return invalid(json_mode, &format!("không đọc được tờ rơi {}: {e}", proof.display())),
        }
    }
    check::link_sides(&mut runs, &list, &records);

    // Nghiệp vụ hệ kiểm tờ rơi: dòng Finding ①–⑤ + AI kiểm chứng (apply_ai_review của flyer-check).
    let mut built = business::build(&list, edition, &runs, &args.lang);
    // 「各」 (người dùng 2026-12-01): ô in chung nhiều sản phẩm thiếu 「各」 trước giá / dung tích / giới hạn → mục ②-1.
    built.kaku = kaku::check(&list, &runs);
    if list.sources.len() > 1 {
        built.report.stats.insert("list_merge".into(), merge_stats.to_json());
    }
    if let Some(s) = db_stats {
        built.report.stats.insert("list_db".into(), s);
    }
    let crop_errors = report::export_crops(&mut built, &runs, &out_dir);
    for e in &crop_errors {
        eprintln!("cảnh báo: không cắt được ảnh {e}");
    }
    if let Some(entries) = &ai_entries {
        flyer_check::report::apply_ai_review(&mut built.report, entries);
        // Mục ②: kết luận của Claude quyết dòng đi mục nào (người dùng chốt 2026-11-12).
        claude::apply(&mut built, entries, &runs, &args.lang);
        // ① Claude đã thấy trên tờ rơi (→ ⑤): cột mặt ghi mặt hàng thật sự nằm, không phải mọi mặt đã tìm.
        let found = args.ai_review.as_deref().map(claude::load_found_faces).unwrap_or_default();
        let faces: Vec<&str> = runs.iter().map(|r| r.side.label()).collect();
        claude::set_found_faces(&mut built.report.findings, &found, &faces);
        // Dòng Claude chuyển về ⑤: câu AI kiểm chứng ghi kết quả (`AI xác nhận: …`) thay cho 「Không đồng ý → …」.
        claude::reword_confirmed(&mut built.report.findings, &args.lang);
        business::sort(&mut built.report.findings);
        business::recount(&mut built.report);
    }
    // セールスコピー (người dùng 2026-11-25): dòng List có セールスコピー mà kết luận cuối là ① → ② để người phụ trách kiểm lại.
    let sales_copy_moved = business::sales_copy_to_review(&mut built.report, &args.lang);
    // Các dòng đó dùng chung một ô giá với sản phẩm cùng セールスコピー: ghi câu tình trạng + dẫn chứng (List, chỗ in giá, ảnh cắt).
    let price_boxes = args.ai_review.as_deref().map(sales_copy::load_price_boxes).unwrap_or_default();
    for e in sales_copy::add_evidence(&mut built.report, &list, edition, &runs, &out_dir, &args.lang, &price_boxes) {
        eprintln!("cảnh báo: không cắt được ảnh {e}");
    }
    // Khung まとめ (người dùng 2026-11-25): ① vì khung tên gộp còn 「未」 mà tên khung đúng まとめ表示名 của List → ② để người
    // kiểm xác nhận (sau セールスコピー: dòng có セールスコピー đã sang ② ở trên).
    let matome_moved = business::matome_frame_to_review(&mut built.report, &args.lang);
    // ① khi có nhiều List: cột mặt ghi mã đăng ở List nào, không đăng / không có ở List nào (sau cùng, vì các bước trên ghi lại `face`).
    business::note_lists(&mut built.report.findings);
    built.report.stats.insert("checked_at".into(), json!(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()));

    let stem = format!("{}_{}_{}版_修正リストチェック", if list.header.orikomi.is_empty() { "list".to_string() } else { list.header.orikomi.clone() }, faces, edition.label());
    let md_path = out_dir.join(flyer_check::datapaths::REPORTS_DIR).join(format!("{stem}.md"));
    let json_path = out_dir.join(flyer_check::datapaths::DEBUG_DIR).join(format!("{stem}.json"));
    let markdown = report::render_markdown(&built, &list, edition, &runs, &args.lang);
    let data = report::render_json(&built);
    for (path, text) in [(&md_path, markdown), (&json_path, flyer_check::pyjson::dumps_indent(&data, 2))] {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = flyer_check::pyfmt::write_text(path, &text) {
            return invalid(json_mode, &format!("không ghi được {}: {e}", path.display()));
        }
    }
    if let Some(snap) = &db_snapshot {
        let path = out_dir.join(flyer_check::datapaths::DEBUG_DIR).join(LIST_DB_USED);
        if let Err(e) = flyer_check::pyfmt::write_text(&path, &flyer_check::pyjson::dumps_indent(snap, 2)) {
            eprintln!("cảnh báo: không ghi được {}: {e}", path.display());
        }
    }

    let report = &built.report;
    let status = report.status();
    let count = |section: &str| report.findings.iter().filter(|f| f.business_section == section).count();
    let ai_review = report.stats.get("ai_review").cloned().unwrap_or(serde_json::Value::Null);
    let summary = json!({
        "report_status": status,
        "run_status": report.run_status,
        "output_dir": out_dir,
        "report_markdown": md_path,
        "report_json": json_path,
        "faces": faces,
        "required": report.stats.get("required"),
        "sections": {
            "listing_omission": count("listing_omission"),
            "review": count("review"),
            "missing_image": count("missing_image"),
            "erroneous_listing": count("erroneous_listing"),
            "clean": count("clean"),
        },
        "ai_review_required": report.findings.iter().filter(|f| claude::requires_review(f)).count(),
        "sales_copy_to_review": sales_copy_moved,
        "matome_frame_to_review": matome_moved,
        "kaku_warnings": built.kaku.len(),
        "ai_review": ai_review,
        "list_db": report.stats.get("list_db"),
        "list_warnings": list.warnings.len(),
    });
    if json_mode {
        println!("{}", flyer_check::pyjson::dumps_indent(&summary, 2));
    } else {
        println!("report_status: {status}");
        println!("run_status: {}", report.run_status);
        println!("report_markdown: {}", md_path.display());
    }
    // Như `exit_code` của `check`: FAIL → 1, chưa kiểm hết → 2, ĐẠT → 0, còn lại 2.
    if status == "FAIL" {
        1
    } else if report.run_status == "PARTIAL" {
        2
    } else if status == "OK" {
        0
    } else {
        2
    }
}
