//! CLI flyer-check (bản Rust của `cli.py`) — cùng lệnh, cùng cờ, cùng mã thoát.
//!
//!     flyer-check inventory
//!     flyer-check list --show-overridden
//!     flyer-check snapshot-ingest --issue 0815
//!     flyer-check product-status --issue 0815 --list-snapshot <id> --name <name>
//!     flyer-check proof --file 0815_A_日常型版_色校_キレイ.pdf
//!     flyer-check check --face A --edition 日常型版 [--store 228] [--lang ja]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use flyer_check::datapaths::{
    artifact_dir, data_dir, list_file_issue, list_files, new_check_output_dir, non_product_rules_path, proof_files, snapshot_store_dir, CROPS_DIR, DEBUG_DIR, DIAGNOSTICS_DIR, REPORTS_DIR,
    TEMPLATES_DIR,
};
use flyer_check::editions::{is_borrowed_face, load_edition_map, pair_edition_name, parse_proof_name, Edition};
use flyer_check::filters::{apply_flyer_price_groups, load_day_overrides, required_products, RequiredOptions};
use flyer_check::flyer::cells::{build_cells, load_elements, uncovered_content_cells};
use flyer_check::flyer::crops::{export_crops, DEFAULT_DPI};
use flyer_check::flyer::defects::{find_defects, find_price_placeholders};
use flyer_check::flyer::inventory::{inventory_from_text_blocks, inventory_products, load_publication_exemptions};
use flyer_check::flyer::parse::{parse_proof, ProofDocument};
use flyer_check::flyer::store_box::{
    box_store_names, drop_removed_flyer_stores, exclude_store_box_products, extract_store_boxes, grid_store_names, limit_flyer_stores, load_flyer_stores,
    resolve_flyer_stores,
};
use flyer_check::flyer::templates::{load_template_page, TemplatePage};
use flyer_check::list_parser::{clear_list_parse_cache, parse_list_sources, split_accepted_page_issues, validate_page_sequences};
use flyer_check::merge::{group_of_uid, merge_records, MergeResult};
use flyer_check::models::{FlyerCell, ListRecord};
use flyer_check::non_product_rules::load_non_product_rules;
use flyer_check::normalize::load_attribute_aliases;
use flyer_check::product_catalog::{load_catalog, merge_into_catalog, save_catalog, save_issue_archive, CatalogUpdate};
use flyer_check::pyjson::{dumps, dumps_indent};
use flyer_check::pyvalue::object;
use flyer_check::queries::{product_price, product_status};
use flyer_check::reconcile::{apply_companion, reconcile, upsert, ReconcileOptions};
use flyer_check::report::{build_report, combine_reports, render_json, render_text, Report};
use flyer_check::snapshots::{IngestOptions, SnapshotError, SnapshotStore};

// --- argparse tối giản -----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Flag,
    Value,
    Append,
}

struct Spec {
    names: &'static [&'static str],
    dest: &'static str,
    kind: Kind,
    /// Với cờ: giá trị gán khi xuất hiện ("true"/"false").
    constant: &'static str,
    required: bool,
    choices: &'static [&'static str],
}

const fn opt(names: &'static [&'static str], dest: &'static str, kind: Kind) -> Spec {
    Spec { names, dest, kind, constant: "true", required: false, choices: &[] }
}

const fn req(names: &'static [&'static str], dest: &'static str) -> Spec {
    Spec { names, dest, kind: Kind::Value, constant: "", required: true, choices: &[] }
}

const fn neg(names: &'static [&'static str], dest: &'static str) -> Spec {
    Spec { names, dest, kind: Kind::Flag, constant: "false", required: false, choices: &[] }
}

const fn choice(names: &'static [&'static str], dest: &'static str, choices: &'static [&'static str], required: bool) -> Spec {
    Spec { names, dest, kind: Kind::Value, constant: "", required, choices }
}

#[derive(Default, Debug, Clone)]
struct Args {
    command: String,
    values: BTreeMap<String, Vec<String>>,
}

impl Args {
    fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).and_then(|v| v.last()).map(String::as_str).filter(|v| !v.is_empty())
    }

    fn all(&self, key: &str) -> Vec<String> {
        self.values.get(key).cloned().unwrap_or_default()
    }

    fn flag(&self, key: &str, default: bool) -> bool {
        match self.values.get(key).and_then(|v| v.last()) {
            Some(v) => v == "true",
            None => default,
        }
    }

    fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.to_string(), vec![value.to_string()]);
    }
}

fn command_specs(command: &str) -> Option<Vec<Spec>> {
    use Kind::*;
    Some(match command {
        "prepare-template" => vec![req(&["--file"], "file")],
        "inventory" => vec![opt(&["--json"], "json", Flag)],
        "catalog-build" => vec![
            opt(&["--issue"], "issue", Value),
            opt(&["--list-file"], "list_file", Append),
            opt(&["--product-catalog"], "product_catalog", Value),
            opt(&["--fast"], "fast", Flag),
        ],
        "list" => vec![opt(&["--json"], "json", Flag), opt(&["--fast"], "fast", Flag), opt(&["--show-overridden"], "show_overridden", Flag)],
        "snapshot-ingest" => vec![
            req(&["--issue"], "issue"),
            opt(&["--file"], "file", Append),
            opt(&["--snapshot-id"], "snapshot_id", Value),
            opt(&["--revision"], "revision", Value),
            opt(&["--received-at"], "received_at", Value),
            opt(&["--effective-at"], "effective_at", Value),
            opt(&["--override-reason"], "override_reason", Value),
            opt(&["--approved-by"], "approved_by", Value),
            opt(&["--fast"], "fast", Flag),
            opt(&["--product-catalog"], "product_catalog", Value),
        ],
        "snapshot-list" => vec![opt(&["--issue"], "issue", Value)],
        "product-status" | "product-price" => vec![
            req(&["--issue"], "issue"),
            req(&["--name"], "name"),
            opt(&["--list-snapshot"], "list_snapshot", Value),
            opt(&["--as-of"], "as_of", Value),
            opt(&["--fast"], "fast", Flag),
        ],
        "proof" => vec![
            opt(&["--file"], "file", Value),
            choice(&["--backend"], "backend", &["odl"], false),
            opt(&["--verbose"], "verbose", Flag),
            opt(&["--crops"], "crops", Value),
        ],
        "check" => vec![
            opt(&["--list-file"], "list_file", Append),
            opt(&["--require-complete"], "require_complete", Flag),
            neg(&["--allow-partial"], "require_complete"),
            opt(&["--issue"], "issue", Value),
            opt(&["--proof-file"], "proof_file", Value),
            opt(&["--combined-report"], "combined_report", Flag),
            opt(&["--companion-proof"], "companion_proof", Value),
            opt(&["--ocr"], "ocr", Flag),
            opt(&["--tessdata"], "tessdata", Value),
            opt(&["--list-snapshot"], "list_snapshot", Value),
            opt(&["--proof-as-of"], "proof_as_of", Value),
            choice(&["--face"], "face", &["A", "B"], true),
            req(&["--edition"], "edition"),
            opt(&["--store"], "store", Value),
            opt(&["--provided-list-required"], "provided_list_required", Flag),
            opt(&["--customer"], "customer", Value),
            opt(&["--edition-map"], "edition_map", Value),
            opt(&["--days"], "days", Value),
            opt(&["--day-overrides"], "day_overrides", Value),
            choice(&["--lang"], "lang", &["vi", "ja"], false),
            choice(&["--backend"], "backend", &["odl"], false),
            opt(&["--fast"], "fast", Flag),
            opt(&["--cells"], "cells", Flag),
            neg(&["--no-cells"], "cells"),
            choice(&["--cell-source"], "cell_source", &["vector", "odl"], false),
            opt(&["--gray"], "gray", Flag),
            neg(&["--no-gray"], "gray"),
            opt(&["--template"], "template", Value),
            choice(&["--inventory-mode"], "inventory_mode", &["defect_only", "full_shadow", "full"], false),
            opt(&["--publication-exemptions"], "publication_exemptions", Value),
            choice(&["--candidate-source"], "candidate_source", &["text_block", "cell"], false),
            opt(&["--product-catalog"], "product_catalog", Value),
            neg(&["--no-product-catalog"], "product_catalog_enabled"),
            opt(&["--non-product-rules"], "non_product_rules", Value),
            opt(&["--attribute-aliases"], "attribute_aliases", Value),
            opt(&["--crops"], "crops", Value),
            opt(&["--json"], "json", Flag),
            opt(&["--debug-json"], "debug_json", Flag),
            opt(&["--ai-review"], "ai_review", Value),
            opt(&["--flyer-stores"], "flyer_stores", Value),
            opt(&["--list-db"], "list_db", Flag),
            opt(&["--no-list-db-save"], "list_db_save_off", Flag),
            opt(&["--accept-partial-list"], "accept_partial_list", Append),
        ],
        "list-db" => vec![
            req(&["--issue"], "issue"),
            opt(&["--remove"], "remove", Value),
            opt(&["--import-store"], "import_store", Flag),
            opt(&["--json"], "json", Flag),
        ],
        "list-alloc" => vec![opt(&["--issue"], "issue", Value), opt(&["--list-file"], "list_file", Append), opt(&["--list-db"], "list_db", Flag), opt(&["--analyze"], "analyze", Flag), opt(&["--json"], "json", Flag)],
        "list-alloc-xlsx" => vec![req(&["--result"], "result")],
        _ => return None,
    })
}

const GLOBAL: [(&str, &str); 3] = [("--data-dir", "data_dir"), ("--output-dir", "output_dir"), ("--store-dir", "store_dir")];
const COMMANDS: &str = "prepare-template, inventory, catalog-build, list, snapshot-ingest, snapshot-list, product-status, product-price, proof, check, list-db, list-alloc, list-alloc-xlsx";

fn usage_error(message: &str) -> ! {
    eprintln!("usage: flyer-check [-h] [--data-dir DATA_DIR] [--output-dir OUTPUT_DIR] [--store-dir STORE_DIR] {{{COMMANDS}}} ...");
    eprintln!("flyer-check: error: {message}");
    std::process::exit(2);
}

fn split_eq(token: &str) -> (String, Option<String>) {
    match token.split_once('=') {
        Some((name, value)) if name.starts_with("--") => (name.to_string(), Some(value.to_string())),
        _ => (token.to_string(), None),
    }
}

fn parse_args(argv: &[String]) -> Args {
    let mut args = Args::default();
    let mut index = 0;
    while index < argv.len() {
        let (name, inline) = split_eq(&argv[index]);
        if let Some((_, dest)) = GLOBAL.iter().find(|(n, _)| *n == name) {
            let value = match inline {
                Some(v) => v,
                None => {
                    index += 1;
                    argv.get(index).cloned().unwrap_or_else(|| usage_error(&format!("argument {name}: expected one argument")))
                }
            };
            args.set(dest, &value);
            index += 1;
            continue;
        }
        if name == "-h" || name == "--help" {
            println!("usage: flyer-check [--data-dir DIR] [--output-dir DIR] [--store-dir DIR] {{{COMMANDS}}} ...");
            std::process::exit(0);
        }
        break;
    }
    let Some(command) = argv.get(index) else { usage_error("the following arguments are required: command") };
    let Some(specs) = command_specs(command) else { usage_error(&format!("argument command: invalid choice: '{command}'")) };
    args.command = command.clone();
    index += 1;
    while index < argv.len() {
        let (name, inline) = split_eq(&argv[index]);
        if name == "-h" || name == "--help" {
            let flags: Vec<String> = specs
                .iter()
                .map(|s| match s.kind {
                    Kind::Flag => format!("[{}]", s.names[0]),
                    _ if s.required => format!("{} {}", s.names[0], s.dest.to_uppercase()),
                    _ => format!("[{} {}]", s.names[0], s.dest.to_uppercase()),
                })
                .collect();
            println!("usage: flyer-check {command} {}", flags.join(" "));
            std::process::exit(0);
        }
        let Some(spec) = specs.iter().find(|s| s.names.contains(&name.as_str())) else {
            usage_error(&format!("unrecognized arguments: {}", argv[index]))
        };
        match spec.kind {
            Kind::Flag => args.set(spec.dest, spec.constant),
            Kind::Value | Kind::Append => {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        index += 1;
                        argv.get(index).cloned().unwrap_or_else(|| usage_error(&format!("argument {name}: expected one argument")))
                    }
                };
                if !spec.choices.is_empty() && !spec.choices.contains(&value.as_str()) {
                    usage_error(&format!("argument {name}: invalid choice: '{value}'"));
                }
                if spec.kind == Kind::Append {
                    args.values.entry(spec.dest.to_string()).or_default().push(value);
                } else {
                    args.set(spec.dest, &value);
                }
            }
        }
        index += 1;
    }
    for spec in &specs {
        if spec.required && !args.values.contains_key(spec.dest) {
            usage_error(&format!("the following arguments are required: {}", spec.names[0]));
        }
    }
    args
}

// --- tiện ích ------------------------------------------------------------------------

static STARTED: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

/// `FLYER_CHECK_TIMING=1`: in thời điểm từng giai đoạn ra stderr để đo hiệu năng.
fn phase(name: &str) {
    if std::env::var_os("FLYER_CHECK_TIMING").is_some() {
        eprintln!("[timing] {:>7.2}s {name}", STARTED.elapsed().as_secs_f64());
    }
}

/// Như `sys.stdout.write(text + "\n")` ở chế độ văn bản: trên Windows mọi `\n` thành CRLF.
fn out(text: &str) {
    use std::io::Write;
    let line = format!("{text}\n");
    let line = if cfg!(windows) { line.replace('\n', "\r\n") } else { line };
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(line.as_bytes());
    let _ = stdout.flush();
}

/// Mã thoát riêng cho đầu vào không hợp lệ (PLAN AC-18).
const INVALID_INPUT: i32 = 3;

fn invalid_input(reason: &str) -> i32 {
    out("report_status: INVALID_INPUT");
    out(&format!("  {reason}"));
    INVALID_INPUT
}

fn expand(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~") {
        if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            return PathBuf::from(home).join(rest.trim_start_matches(['/', '\\']));
        }
    }
    PathBuf::from(path)
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn store_of(args: &Args) -> SnapshotStore {
    SnapshotStore::new(&args.get("store_dir").map(PathBuf::from).unwrap_or_else(snapshot_store_dir))
}

fn product_catalog_path(args: &Args) -> PathBuf {
    match args.get("product_catalog") {
        Some(path) => PathBuf::from(path),
        None => store_of(args).root.join("catalog").join("products.json"),
    }
}

fn write_product_catalog(args: &Args, records: &[ListRecord], issue: &str, snapshot_id: &str) -> Result<(PathBuf, CatalogUpdate), String> {
    let path = product_catalog_path(args);
    // Mỗi kỳ được đóng gói riêng (`archive/<kỳ>.json`) TRƯỚC, độc lập với kho hiện hành: kho giữ
    // kỳ khác hay đang lỗi thì file của kỳ vừa đọc vẫn được lưu.
    let archive = save_issue_archive(&path, records, issue, snapshot_id)?;
    let mut catalog = load_catalog(&path)?;
    let mut update = merge_into_catalog(&mut catalog, records, issue, snapshot_id);
    save_catalog(&path, &mut catalog)?;
    if let Some((archive_path, archived)) = archive {
        update.issue_archive_path = archive_path.to_string_lossy().into_owned();
        update.issue_archive_products = archived.added;
    }
    Ok((path, update))
}

fn merge_stats(merged: &MergeResult) -> Value {
    object(merged.stats().into_iter().map(|(k, v)| (k, Value::from(v))))
}

fn snapshot_records(store: &SnapshotStore, snapshot: &flyer_check::models::ListSnapshot, fast: bool) -> Result<Vec<ListRecord>, String> {
    if let Some(cached) = store.read_record_cache(snapshot).map_err(|e| e.to_string())? {
        return Ok(cached);
    }
    let mut raw = parse_list_sources(&store.source_paths(snapshot).map_err(|e| e.to_string())?, !fast)?;
    store.stamp_records(&mut raw, snapshot).map_err(|e| e.to_string())?;
    let mut records = merge_records(&raw).records();
    store.stamp_records(&mut records, snapshot).map_err(|e| e.to_string())?;
    store.write_record_cache(snapshot, &records).map_err(|e| e.to_string())?;
    Ok(records)
}

// --- lệnh ----------------------------------------------------------------------------

fn cmd_snapshot_ingest(args: &Args) -> i32 {
    let issue = args.get("issue").unwrap_or("");
    let mut paths: Vec<PathBuf> = args.all("file").iter().map(|p| expand(p)).collect();
    if paths.is_empty() {
        paths = list_files(None, Some(issue));
    }
    let paths: Vec<PathBuf> = paths.into_iter().map(|p| if p.is_file() { p } else { data_dir().join(file_name(&p)) }).collect();
    if paths.is_empty() || paths.iter().any(|p| !p.is_file()) {
        out(&format!("Không thấy đủ file List cho kỳ {issue}"));
        return 1;
    }
    let run = || -> Result<(flyer_check::models::ListSnapshot, Vec<ListRecord>), String> {
        let mut raw = parse_list_sources(&paths, !args.flag("fast", false))?;
        let store = store_of(args);
        let revision = match args.get("revision") {
            Some(r) => Some(r.parse::<i64>().map_err(|_| format!("revision không hợp lệ: {r}"))?),
            None => None,
        };
        let snapshot = store
            .ingest(
                issue,
                &paths,
                &IngestOptions {
                    records: &raw,
                    snapshot_id: args.get("snapshot_id"),
                    revision,
                    received_at: args.get("received_at"),
                    effective_at: args.get("effective_at"),
                    override_reason: args.get("override_reason").unwrap_or(""),
                    approved_by: args.get("approved_by").unwrap_or(""),
                },
            )
            .map_err(|e| e.to_string())?;
        store.stamp_records(&mut raw, &snapshot).map_err(|e| e.to_string())?;
        let mut merged = merge_records(&raw).records();
        store.stamp_records(&mut merged, &snapshot).map_err(|e| e.to_string())?;
        store.write_record_cache(&snapshot, &merged).map_err(|e| e.to_string())?;
        Ok((snapshot, merged))
    };
    let (snapshot, merged) = match run() {
        Ok(v) => v,
        Err(e) => {
            out(&format!("Không ingest được snapshot: {e}"));
            return 2;
        }
    };
    let (catalog_path, update) = match write_product_catalog(args, &merged, &snapshot.issue, &snapshot.snapshot_id) {
        Ok(v) => v,
        Err(e) => {
            out(&format!("Không ghi được kho sản phẩm: {e}"));
            return 2;
        }
    };
    let mut payload = vec![
        ("issue".to_string(), Value::from(snapshot.issue.clone())),
        ("snapshot_id".into(), Value::from(snapshot.snapshot_id.clone())),
        ("revision".into(), Value::from(snapshot.revision)),
        ("effective_at".into(), Value::from(snapshot.effective_at.isoformat())),
        ("effective_at_source".into(), Value::from(snapshot.effective_at_source.clone())),
        ("daily_update_count".into(), Value::from(snapshot.daily_update_count)),
        ("source_names".into(), Value::from(snapshot.source_names.clone())),
        ("manifest_path".into(), Value::from(snapshot.manifest_path.clone())),
        ("product_catalog_path".into(), Value::from(catalog_path.to_string_lossy().into_owned())),
    ];
    for (k, v) in update.as_dict() {
        upsert(&mut payload, k, v);
    }
    out(&dumps_indent(&object(payload), 2));
    out(&update.summary());
    for conflict in &update.conflicts {
        out(&format!("XUNG DOT: {conflict}"));
    }
    0
}

/// `list-db --issue <kỳ> [--remove <tên|sha>] [--import-store] [--json]`: xem / gỡ file / dựng từ kho List đã lưu.
fn cmd_list_db(args: &Args) -> i32 {
    let store = store_of(args);
    let issue = args.get("issue").unwrap_or("").to_string();
    if let Some(which) = args.get("remove") {
        return match flyer_check::list_db::remove(&store, &issue, which) {
            Ok(removed) => {
                out(&format!("Đã gỡ khỏi List đã lưu kỳ {issue}: {}", removed.join(", ")));
                0
            }
            Err(e) => {
                out(&e);
                2
            }
        };
    }
    if args.flag("import_store", false) {
        match flyer_check::list_db::import_store(&store, &issue) {
            Ok(outcome) => {
                for (name, reason) in &outcome.skipped {
                    eprintln!("Không lưu {name}: {reason}");
                }
                for (old, new) in &outcome.replaced {
                    eprintln!("Cùng lượt in: {new} thay {old}");
                }
            }
            Err(e) => {
                out(&e);
                return 2;
            }
        }
    }
    match flyer_check::list_db::summary(&store, &issue) {
        Ok(summary) => {
            if args.flag("json", false) {
                out(&dumps_indent(&summary, 2));
            } else {
                let sources = summary.get("sources").and_then(Value::as_array).cloned().unwrap_or_default();
                out(&format!(
                    "List đã lưu kỳ {issue}: {} file, {} SP ({} mã X hủy) — {}",
                    sources.len(),
                    summary.get("products").and_then(Value::as_i64).unwrap_or(0),
                    summary.get("cancelled").and_then(Value::as_i64).unwrap_or(0),
                    summary.get("path").and_then(Value::as_str).unwrap_or("")
                ));
                for s in &sources {
                    out(&format!(
                        "- {} | {} trang | sha256={} | lưu lúc {}",
                        s.get("name").and_then(Value::as_str).unwrap_or(""),
                        s.get("pages").and_then(Value::as_i64).unwrap_or(0),
                        s.get("sha256").and_then(Value::as_str).unwrap_or(""),
                        s.get("added_at").and_then(Value::as_str).unwrap_or("")
                    ));
                }
            }
            0
        }
        Err(e) => {
            out(&e);
            2
        }
    }
}

/// `list-alloc [--issue <号>] [--list-file <pdf|xlsx>]... [--list-db] [--json]` (List PDF và / hoặc List Excel CEMGCSVXLS,
/// chọn bộ đọc theo đuôi file — `CONTRACT-v3-excel.md`): 掲載商品リスト bản 2 「差分リスト（DPT分類付き）」
/// (người dùng chốt 2026-11-02) — một bảng 追加 / 変更 / 削除 cho cả 号 theo ngày + 3 bản 日常版 / 郊外小型版 / 毎日来店型版
/// (giữ lại như bản 1, cửa hàng theo bản từ `store-editions.json`), ghi `result.json` (schema 2) + file Excel vào thư
/// mục kết quả (`--output-dir`). Không `--list-db`: chỉ tính trên file đính kèm (người dùng chốt
/// 2026-10-27), cần ít nhất một `--list-file`, không đọc / ghi kho. `--list-db`: gộp thêm List đã lưu của kỳ rồi lưu các
/// file đính kèm được dùng vào kho — bắt buộc `--store-dir` (kho RIÊNG của trang này do server truyền), để không bao giờ
/// rơi về kho mặc định của hệ thống kiểm. Không dùng luật kiểm tờ rơi (xem `list_alloc.rs`); List đọc thô (R26).
/// `--issue` không bắt buộc (`CONTRACT-v4-excel-only.md`, server chỉ gửi List Excel, không 号): không có thì không kiểm file
/// thuộc 号, ngày 1 của 日替 = ngày 日替 sớm nhất của các file Excel; kết quả đặt tên theo セール指定コード của file Excel;
/// `--list-db` cần `--issue`. `--analyze`: 「リスト分析」 (người dùng 2026-11-06) — đúng một `--list-file` Excel, không
/// `--issue` / `--list-db`; liệt kê mọi mã của file theo 3 bản / mục ngày, không so sánh (`list_alloc::analyze`).
fn cmd_list_alloc(args: &Args) -> i32 {
    let json = args.flag("json", false);
    let fail = |e: String| {
        out(&if json { dumps_indent(&object([("error", Value::from(e))]), 2) } else { e });
        2
    };
    // Bật trước khi đọc List nào: bản ghi giữ đúng lưới in trên List (R26).
    flyer_check::models::set_raw_list_reading(true);
    let issue = args.get("issue");
    // Không bỏ đường dẫn trùng ở đây: file đính kèm hai lần được `list_alloc` báo `duplicate_in_batch`.
    let files: Vec<PathBuf> = args.all("list_file").iter().map(|p| flyer_check::hashing::resolve(&expand(p))).collect();
    let store = match (args.flag("list_db", false), args.get("store_dir")) {
        (false, _) => None,
        (true, Some(_)) => Some(store_of(args)),
        (true, None) => return fail("--list-db cần --store-dir (kho List đã lưu riêng của 掲載商品リスト)".into()),
    };
    let analyze = args.flag("analyze", false);
    if analyze && (issue.is_some() || store.is_some()) {
        return fail("--analyze (リスト分析) không dùng cùng --issue / --list-db".into());
    }
    let done = if analyze {
        flyer_check::list_alloc::analyze(flyer_check::store_editions::list_alloc_table(), &files, &artifact_dir())
    } else {
        flyer_check::list_alloc::run(flyer_check::store_editions::list_alloc_table(), issue, &files, &artifact_dir(), store.as_ref())
    };
    let done = match done {
        Ok(done) => done,
        Err(e) => return fail(e),
    };
    if !done.diff.unread_grid.is_empty() {
        let uids: Vec<&str> = done.diff.unread_grid.iter().map(|u| u.uid.as_str()).collect();
        eprintln!("Cảnh báo: {} mã không đọc được lưới cửa hàng nên không xét được 削除: {}", uids.len(), uids.join(", "));
    }
    // Lượt trộn List PDF + nhóm file Excel so trực tiếp (CONTRACT-v5): trang PDF của mã thuộc nhóm Excel không dùng.
    if !done.replaced_by_excel.is_empty() {
        eprintln!(
            "Cảnh báo: {} trang List không dùng vì mã thuộc nhóm file Excel so trực tiếp (dùng kết quả so các file Excel): {}",
            done.replaced_by_excel.len(),
            done.replaced_by_excel.join(", ")
        );
    }
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    for s in done.result["inputs"]["skipped"].as_array().into_iter().flatten() {
        eprintln!("Không dùng {}: {}", text(s, "name"), text(s, "reason"));
    }
    for w in done.result["inputs"]["page_warnings"].as_array().into_iter().flatten() {
        eprintln!("Cảnh báo thiếu trang (file vẫn được dùng) {}: {}", text(w, "file"), text(w, "detail"));
    }
    let db = &done.result["list_db"];
    if !db.is_null() {
        let names = |key: &str| db[key].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        eprintln!("List đã lưu kỳ {}: dùng thêm [{}]; lưu mới [{}]; kho còn {} file", issue.unwrap_or_default(), names("from_db"), names("saved"), db["sources"].as_u64().unwrap_or(0));
        for s in db["save_skipped"].as_array().into_iter().flatten() {
            eprintln!("Không lưu {}: {}", text(s, "file"), text(s, "reason"));
        }
        if let Some(e) = db["error"].as_str() {
            eprintln!("Lỗi lưu List đã lưu (kết quả vẫn dùng được): {e}");
        }
    }
    if json {
        out(&dumps_indent(&done.result, 2));
        return 0;
    }
    let (added, changed, deleted, branch_only) = done.diff.counts();
    out(&format!(
        "{} — {} file, リスト {} ～ {}",
        done.result["title"].as_str().unwrap_or(""),
        done.result["lists"]["sources"].as_u64().unwrap_or(0),
        done.result["lists"]["first"].as_str().unwrap_or(""),
        done.result["lists"]["latest"].as_str().unwrap_or("")
    ));
    let per_day: Vec<String> = done.diff.sections.iter().map(|s| format!("{} {}", s.label, s.rows.len())).collect();
    out(&format!("- 追加 {added} / 変更 {changed} / 削除 {deleted} / 枝番のみ {branch_only} ({})", per_day.join(", ")));
    for edition in &done.editions {
        let (added, changed, deleted, branch_only) = edition.counts();
        let per_day: Vec<String> = edition.sections.iter().map(|s| format!("{} {}", s.label, s.rows.len())).collect();
        out(&format!("- {}: 追加 {added} / 変更 {changed} / 削除 {deleted} / 枝番のみ {branch_only} ({})", edition.key, per_day.join(", ")));
    }
    out(&format!("result.json: {}", done.json_path.display()));
    out(&format!("Excel: {}", done.xlsx_path.display()));
    0
}

/// `list-alloc-xlsx --result <result.json>`: dựng lại file Excel 差分リスト (bảng chung + 3 bản + DPT分類まとめ) từ
/// result.json schema 2 đã sửa (Claude review, người dùng 2026-10-28), ghi đè file cùng tên cạnh result.json. Không đọc
/// List; result.json schema 1 → lỗi.
fn cmd_list_alloc_xlsx(args: &Args) -> i32 {
    let result = flyer_check::hashing::resolve(&expand(args.get("result").unwrap_or("")));
    match flyer_check::list_alloc::rebuild_xlsx(&result) {
        Ok(path) => {
            out(&format!("Excel: {}", path.display()));
            0
        }
        Err(e) => {
            out(&e);
            2
        }
    }
}

fn cmd_snapshot_list(args: &Args) -> i32 {
    let snapshots = match store_of(args).list(args.get("issue")) {
        Ok(s) => s,
        Err(e) => {
            out(&format!("Không đọc được snapshot catalog: {e}"));
            return 2;
        }
    };
    let rows: Vec<Value> = snapshots
        .iter()
        .map(|s| {
            object([
                ("issue", Value::from(s.issue.clone())),
                ("snapshot_id", Value::from(s.snapshot_id.clone())),
                ("revision", Value::from(s.revision)),
                ("received_at", Value::from(s.received_at.isoformat())),
                ("effective_at", Value::from(s.effective_at.isoformat())),
                ("daily_update_count", Value::from(s.daily_update_count)),
            ])
        })
        .collect();
    out(&dumps_indent(&Value::Array(rows), 2));
    0
}

fn cmd_product_query(args: &Args) -> i32 {
    let store = store_of(args);
    let issue = args.get("issue").unwrap_or("");
    let selected = store.select(issue, args.get("list_snapshot"), args.get("as_of")).map_err(|e| e.to_string()).and_then(|snapshot| {
        let records = snapshot_records(&store, &snapshot, args.flag("fast", false))?;
        Ok((snapshot, records))
    });
    let (snapshot, records) = match selected {
        Ok(v) => v,
        Err(e) => {
            out(&format!("Không chọn/đọc được snapshot: {e}"));
            return 2;
        }
    };
    let name = args.get("name").unwrap_or("");
    let answer = if args.command == "product-price" { product_price(&records, &snapshot, name) } else { product_status(&records, &snapshot, name) };
    out(&dumps_indent(&answer, 2));
    if answer.get("ambiguous").and_then(Value::as_bool).unwrap_or(false) { 2 } else { 0 }
}

fn cmd_inventory(args: &Args) -> i32 {
    let mut paths = list_files(None, None);
    paths.extend(proof_files(None, None));
    if paths.is_empty() {
        out(&format!("Không thấy dữ liệu trong {}", data_dir().display()));
        return 1;
    }
    let sources = match flyer_check::ingest::sniff_many(&paths) {
        Ok(s) => s,
        Err(e) => {
            out(&format!("Không đọc được dữ liệu: {e}"));
            return 2;
        }
    };
    let rows: Vec<Value> = sources
        .iter()
        .map(|s| {
            object([
                ("file", Value::from(s.name())),
                ("kind", Value::from(s.kind.clone())),
                ("magic", Value::from(s.magic.clone())),
                ("pages", s.page_count.map(Value::from).unwrap_or(Value::Null)),
                ("size", Value::from(s.size)),
                ("sha256", Value::from(s.sha256[..16].to_string())),
            ])
        })
        .collect();
    if args.flag("json", false) {
        out(&dumps_indent(&Value::Array(rows), 2));
    } else {
        for s in &sources {
            let pages = s.page_count.map(|p| p.to_string()).unwrap_or_else(|| "None".into());
            out(&format!("{:<5} {:<10} pages={pages:>4} {}  {}", s.kind, s.magic, &s.sha256[..16], s.name()));
        }
    }
    0
}

fn cmd_catalog_build(args: &Args) -> i32 {
    let issue = args.get("issue").unwrap_or("").to_string();
    let explicit = args.all("list_file");
    let files: Vec<PathBuf> = if explicit.is_empty() {
        list_files(None, (!issue.is_empty()).then_some(issue.as_str()))
    } else {
        explicit.iter().map(|p| flyer_check::hashing::resolve(Path::new(p))).collect()
    };
    if let Some(missing) = files.iter().find(|p| !p.is_file()) {
        return invalid_input(&format!("Không thấy file List: {}", missing.display()));
    }
    if files.is_empty() {
        out(&format!("Không thấy file List cho kỳ {} trong {}", if issue.is_empty() { "?" } else { &issue }, data_dir().display()));
        return 1;
    }
    let known: BTreeSet<String> = files.iter().map(|p| list_file_issue(p)).filter(|s| !s.is_empty()).collect();
    if known.len() > 1 {
        return invalid_input(&format!("Nhiều kỳ List cùng lúc {}; hãy chỉ định --issue", py_list(&known)));
    }
    let records = match parse_list_sources(&files, !args.flag("fast", false)) {
        Ok(r) => r,
        Err(e) => {
            out(&format!("Không đọc được List: {e}"));
            return 2;
        }
    };
    let merged = merge_records(&records);
    let catalog_issue = if issue.is_empty() { known.iter().next().cloned().unwrap_or_default() } else { issue };
    let (path, update) = match write_product_catalog(args, &merged.records(), &catalog_issue, "") {
        Ok(v) => v,
        Err(e) => {
            out(&format!("Không ghi được kho sản phẩm: {e}"));
            return 2;
        }
    };
    let mut payload = vec![
        ("list_files".to_string(), Value::from(files.len())),
        ("raw_records".into(), Value::from(records.len())),
        ("merged_records".into(), Value::from(merged.unique_count())),
        ("catalog_path".into(), Value::from(path.to_string_lossy().into_owned())),
    ];
    for (k, v) in update.as_dict() {
        upsert(&mut payload, k, v);
    }
    out(&dumps_indent(&object(payload), 2));
    out(&update.summary());
    for conflict in &update.conflicts {
        out(&format!("XUNG DOT: {conflict}"));
    }
    0
}

fn py_list(values: &BTreeSet<String>) -> String {
    format!("[{}]", values.iter().map(|v| flyer_check::pyfmt::str_repr(v)).collect::<Vec<_>>().join(", "))
}

fn cmd_list(args: &Args) -> i32 {
    let files = list_files(None, None);
    if files.is_empty() {
        out(&format!("Không thấy file List trong {}", data_dir().display()));
        return 1;
    }
    let records = match parse_list_sources(&files, !args.flag("fast", false)) {
        Ok(r) => r,
        Err(e) => {
            out(&format!("Không đọc được List: {e}"));
            return 2;
        }
    };
    let merged = merge_records(&records);
    let page_issues = validate_page_sequences(&records);
    if args.flag("json", false) {
        let mut stats = vec![("records".to_string(), Value::from(records.len()))];
        stats.extend(merged.stats().into_iter().map(|(k, v)| (k.to_string(), Value::from(v))));
        stats.push(("page_issues".into(), Value::from(page_issues)));
        out(&dumps_indent(&object(stats), 2));
        return 0;
    }
    let stats: BTreeMap<&str, usize> = merged.stats().into_iter().collect();
    out(&format!("Bản ghi thô: {}", records.len()));
    out(&format!("Mã duy nhất sau hợp nhất: {}", stats["unique"]));
    out(&format!("Mã bị ghi đè: {} (loại bỏ {} bản cũ)", stats["overridden"], stats["dropped"]));
    if !page_issues.is_empty() {
        out(&format!("CẢNH BÁO N of M: {} vấn đề", page_issues.len()));
        for issue in &page_issues {
            out(&format!("  - {issue}"));
        }
    }
    if args.flag("show_overridden", false) {
        for code in merged.overridden_codes() {
            let winner = &merged.winners[&code];
            let losers = merged.superseded_of(&code).iter().map(ListRecord::key).collect::<Vec<_>>().join(", ");
            out(&format!("  {code}: giữ {} ({}) — bỏ {losers}", winner.key(), winner.source_file));
        }
    }
    0
}

fn cmd_proof(args: &Args) -> i32 {
    let targets = match args.get("file") {
        Some(file) => vec![PathBuf::from(file)],
        None => proof_files(None, None),
    };
    if targets.is_empty() {
        out(&format!("Không thấy bản in thử trong {}", data_dir().display()));
        return 1;
    }
    for target in targets {
        let path = if target.exists() { target } else { data_dir().join(file_name(&target)) };
        let doc = match parse_proof(&path) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        };
        let mut placeholders: Vec<_> = doc.pages.iter().flat_map(|p| find_price_placeholders(p, &doc.name(), true)).collect();
        let glyph = if doc.glyph_suspect() { "SUSPECT" } else { "ok" };
        let edition = doc.edition.as_ref().map(Edition::key).unwrap_or_else(|| "?".into());
        out(&format!("{}  版={edition}  glyph={glyph}  ¥000={}", doc.name(), placeholders.len()));
        if let Some(crops) = args.get("crops") {
            if !placeholders.is_empty() {
                let target = Path::new(crops).join(path.file_stem().unwrap_or_default());
                if let Err(e) = export_crops(&doc, &mut placeholders, &target, DEFAULT_DPI) {
                    eprintln!("{e}");
                    return 1;
                }
                out(&format!("    → {} ảnh crop tại {}", placeholders.len(), target.display()));
            }
        }
        if args.flag("verbose", false) {
            for defect in &placeholders {
                let b = defect.bbox.iter().map(|v| flyer_check::pyjson::float_repr(flyer_check::pymath::round_to(*v, 1))).collect::<Vec<_>>().join(", ");
                out(&format!("    p.{} [{b}] {}", defect.page, defect.value));
            }
        }
    }
    0
}

fn parse_days(value: &str) -> Result<BTreeSet<i64>, String> {
    let mut days = BTreeSet::new();
    for part in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        days.insert(part.parse::<i64>().map_err(|_| "--days must be comma-separated numbers".to_string())?);
    }
    if days.is_empty() || !days.iter().all(|d| (1..=4).contains(d)) {
        return Err("--days accepts only day numbers 1,2,3,4".into());
    }
    Ok(days)
}

struct Captured {
    report: Report,
    doc: Arc<ProofDocument>,
    crop_dir: PathBuf,
    required_uids: BTreeSet<String>,
    /// Bản ghi List sau hợp nhất 枝番 (Codex cần để kiểm mã `list_fragment` và dựng danh sách mã).
    records: Vec<ListRecord>,
}

fn stem(path: &str) -> String {
    Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn completion_blockers(report: &Report) -> Vec<String> {
    report
        .stats
        .get("completion_audit")
        .and_then(|a| a.get("blockers"))
        .and_then(Value::as_array)
        .map(|b| b.iter().map(flyer_check::pyfmt::str_value).collect())
        .unwrap_or_default()
}

fn write_incomplete(stem: &str, report: &Report) -> i32 {
    let dir = artifact_dir().join(DIAGNOSTICS_DIR).join(stem);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        out(&format!("{e}"));
        return 2;
    }
    let path = dir.join("completion.md");
    let blockers: Vec<String> = completion_blockers(report).iter().map(|b| format!("- {b}")).collect();
    let text = format!(
        "# Chưa đủ điều kiện hoàn tất đối chiếu hai chiều\n\nKhông phát hành báo cáo nghiệp vụ cuối.\n\n{}\n\n{}",
        blockers.join("\n"),
        render_text(report)
    );
    let _ = flyer_check::pyfmt::write_text(&path, &text);
    out(&format!("CHECK_INCOMPLETE: {}", path.display()));
    4
}

fn exit_code(report: &Report) -> i32 {
    if report.status() == "FAIL" {
        return 1;
    }
    if report.run_status == "PARTIAL" {
        return 2;
    }
    if report.status() == "OK" { 0 } else { 2 }
}

fn cmd_check_combined(args: &Args) -> i32 {
    let (Some(main_proof), Some(other_proof)) = (args.get("proof_file"), args.get("companion_proof")) else {
        return invalid_input("--combined-report cần cả --proof-file và --companion-proof");
    };
    let main_proof = expand(main_proof);
    let other_proof = expand(other_proof);
    let Some(other_edition) = parse_proof_name(&other_proof) else {
        return invalid_input(&format!("Không nhận ra mặt của proof: {}", file_name(&other_proof)));
    };
    // Bản 最終 / 印刷用 (cùng giai đoạn): mặt A và mặt B của hai 版 khác nhau kiểm như một cặp A+B thường, báo cáo mang tên ghép
    // `版A・版B` (người dùng chốt 2026-10-20/21; 印刷用 từ 2026-10-27).
    let main_edition = parse_proof_name(&main_proof);
    let pair = main_edition.as_ref().filter(|own| is_borrowed_face(own, &other_edition)).map(|own| (own.name.clone(), pair_edition_name(own, &other_edition)));
    let borrowed_proof = pair.as_ref().map(|_| other_proof.to_string_lossy().into_owned());
    let face = args.get("face").unwrap_or("").to_string();
    let mut captured: Vec<Captured> = Vec::new();
    let runs = [(face.clone(), main_proof.clone(), other_proof.clone(), args.flag("product_catalog_enabled", true)), (other_edition.face.clone(), other_proof, main_proof, false)];
    for (index, (run_face, proof, companion, catalog)) in runs.into_iter().enumerate() {
        let mut run_args = args.clone();
        run_args.set("combined_report", "false");
        run_args.set("face", &run_face);
        run_args.set("proof_file", &proof.to_string_lossy());
        run_args.set("companion_proof", &companion.to_string_lossy());
        run_args.set("product_catalog_enabled", if catalog { "true" } else { "false" });
        if let (Some(borrowed), Some((_, name))) = (&borrowed_proof, &pair) {
            run_args.set("borrowed_proof", borrowed);
            run_args.set("pair_edition", name);
        }
        let code = cmd_check(&run_args, Some(&mut captured));
        if code != 0 {
            return code;
        }
        if captured.len() != index + 1 {
            return 2;
        }
    }
    let lang = args.get("lang").unwrap_or("vi").to_string();
    let required_uids = captured[0].required_uids.clone();
    let mut face_reports: Vec<(Report, Arc<ProofDocument>)> = captured.iter().map(|c| (c.report.clone(), c.doc.clone())).collect();
    let mut report = match combine_reports(&mut face_reports, &lang, Some(&required_uids)) {
        Ok(r) => r,
        Err(e) => {
            out(&e);
            return 2;
        }
    };
    // Codex (phán đoán của máy) áp trước AI kiểm chứng; tắt / không có Codex thì báo cáo như cũ.
    let judge_docs: Vec<(String, &ProofDocument)> = captured.iter().map(|c| (c.report.edition.face.clone(), c.doc.as_ref())).collect();
    let judge = flyer_check::machine_judge::run(&mut report, &judge_docs, &captured[0].records, &lang, &artifact_dir());
    phase("machine judge");
    if let Err(code) = apply_ai_review_arg(args, &mut report) {
        return code;
    }
    if let Some(judge) = &judge {
        judge.write_compare(&report);
    }
    report.stats.insert("checked_at".into(), Value::from(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()));
    for key in ["product_catalog_path", "catalog_issue", "catalog_added", "catalog_removed", "catalog_issue_archive_path", "catalog_issue_archive_products"] {
        if let Some(value) = captured[0].report.stats.get(key) {
            report.stats.insert(key.into(), value.clone());
        }
    }
    let first_stem = stem(&captured[0].doc.path);
    let combined_stem = match &pair {
        Some((own, name)) => first_stem.replacen(&format!("_{face}_{own}_"), &format!("_AB_{name}_"), 1),
        None => first_stem.replacen(&format!("_{face}_"), &format!("_{face}{}_", other_edition.face), 1),
    };
    if args.flag("require_complete", true) && report.run_status != "COMPLETE" {
        return write_incomplete(&combined_stem, &report);
    }
    if let Some(customer) = args.get("customer") {
        report.stats.insert("customer".into(), Value::from(customer));
    }
    let reports_dir = artifact_dir().join(REPORTS_DIR);
    let _ = std::fs::create_dir_all(&reports_dir);
    let markdown = reports_dir.join(format!("{combined_stem}.md"));
    report.stats.insert("report_markdown".into(), Value::from(markdown.to_string_lossy().into_owned()));
    report.stats.insert("crop_dir".into(), Value::Array(captured.iter().map(|c| Value::from(c.crop_dir.to_string_lossy().into_owned())).collect()));
    if args.flag("debug_json", false) {
        let debug = artifact_dir().join(DEBUG_DIR);
        let _ = std::fs::create_dir_all(&debug);
        let _ = flyer_check::pyfmt::write_text(&debug.join(format!("{combined_stem}.json")), &render_json(&report));
    }
    phase("combined annotated");
    let _ = flyer_check::pyfmt::write_text(&markdown, &render_text(&report));
    out(&if args.flag("json", false) { render_json(&report) } else { render_text(&report) });
    phase("combined written");
    exit_code(&report)
}

/// `--ai-review`: gắn kết luận AI kiểm chứng; dòng lệch kết luận máy chuyển ② (vàng).
fn apply_ai_review_arg(args: &Args, report: &mut Report) -> Result<(), i32> {
    let Some(path) = args.get("ai_review") else { return Ok(()) };
    let entries = match flyer_check::report::load_ai_review(Path::new(path)) {
        Ok(entries) => entries,
        Err(e) => return Err(invalid_input(&format!("Không đọc được file AI kiểm chứng: {e}"))),
    };
    flyer_check::report::apply_ai_review(report, &entries);
    let audit = report.stats.get("ai_review").cloned().unwrap_or(Value::Null);
    let ids = |key: &str| audit.get(key).and_then(Value::as_array).map(|a| a.iter().map(flyer_check::pyfmt::str_value).collect::<Vec<_>>()).unwrap_or_default();
    let (unknown, missing, moved, promoted) = (ids("unknown_finding_ids"), ids("missing"), ids("moved_to_review"), ids("moved_to_omission"));
    let to_clean = ids("moved_to_clean");
    if !unknown.is_empty() {
        eprintln!("AI kiểm chứng: finding_id không có trong báo cáo: {}", unknown.join(", "));
    }
    if !missing.is_empty() {
        eprintln!("AI kiểm chứng: còn {} dòng bắt buộc ở ①/④/④c/②/⑤ chưa có kết luận: {}", missing.len(), missing.join(", "));
    }
    if !moved.is_empty() {
        eprintln!("AI kiểm chứng: {} dòng lệch kết luận máy đã chuyển ②: {}", moved.len(), moved.join(", "));
    }
    if !promoted.is_empty() {
        eprintln!("AI kiểm chứng: {} dòng ②/⑤ AI xác nhận không có trên mọi mặt đã chuyển ①: {}", promoted.len(), promoted.join(", "));
    }
    if !to_clean.is_empty() {
        eprintln!("AI kiểm chứng: {} dòng AI thấy có trên tờ rơi (企画 không giá, hoặc verified_match đã soát giá List) đã chuyển ⑤: {}", to_clean.len(), to_clean.join(", "));
    }
    Ok(())
}

fn resolve_proof(value: &str) -> PathBuf {
    let path = expand(value);
    if path.is_file() { path } else { data_dir().join(file_name(&path)) }
}

fn cmd_check(args: &Args, capture: Option<&mut Vec<Captured>>) -> i32 {
    if args.flag("combined_report", false) {
        return cmd_check_combined(args);
    }
    let face = args.get("face").unwrap_or("").to_string();
    let edition_name = args.get("edition").unwrap_or("").to_string();
    let arg_issue = args.get("issue").map(str::to_string);
    let lang = args.get("lang").unwrap_or("vi").to_string();
    if args.flag("ocr", false) {
        return invalid_input("Không đọc/kiểm chứng được proof: --ocr đã bỏ; glyph lỗi được sửa theo font khi đọc ODL");
    }
    // Mặt của 版 khác trong cặp (chỉ --combined-report đặt): khớp proof không theo tên 版.
    let pair_edition = args.get("pair_edition").map(str::to_string);
    let borrowed_proof = args.get("borrowed_proof").map(|p| flyer_check::hashing::resolve(&expand(p)));
    let is_borrowed = |p: &Path| borrowed_proof.as_ref().is_some_and(|b| *b == flyer_check::hashing::resolve(p));
    let proofs: Vec<PathBuf> = match args.get("proof_file") {
        Some(value) => {
            let path = resolve_proof(value);
            if path.is_file() { vec![path] } else { Vec::new() }
        }
        None => proof_files(None, arg_issue.as_deref()),
    };
    let matching: Vec<&PathBuf> = proofs
        .iter()
        .filter(|p| {
            parse_proof_name(p).is_some_and(|e| e.face == face && (e.name == edition_name || is_borrowed(p)) && arg_issue.as_ref().is_none_or(|i| e.issue == *i))
        })
        .collect();
    if matching.is_empty() {
        let available: BTreeSet<String> = proofs.iter().filter_map(|p| parse_proof_name(p)).map(|e| e.key()).collect();
        out(&format!("Không thấy bản in {face}/{edition_name}. Có sẵn: {}", available.into_iter().collect::<Vec<_>>().join(", ")));
        return 1;
    }
    if matching.len() > 1 {
        out(&format!(
            "Có nhiều proof phù hợp; phải chỉ định --proof-file để không chọn nhầm: {}",
            matching.iter().map(|p| file_name(p)).collect::<Vec<_>>().join(", ")
        ));
        return 2;
    }
    phase("start check");
    let mut doc = match parse_proof(matching[0]) {
        Ok(d) => d,
        Err(e) => return invalid_input(&format!("Không đọc/kiểm chứng được proof: {e}")),
    };
    // Cặp hai 版: cả hai trang mang tên ghép (báo cáo, cột 非実施店, miễn đăng).
    if let Some(name) = &pair_edition {
        if let Some(e) = Arc::make_mut(&mut doc).edition.as_mut() {
            e.name = name.clone();
        }
    }
    let edition = doc.edition.clone().unwrap_or_else(|| Edition::new(arg_issue.as_deref().unwrap_or(""), &face, &edition_name));
    let issue = arg_issue.clone().unwrap_or_else(|| edition.issue.clone());
    if let Some(i) = &arg_issue {
        if !edition.issue.is_empty() && *i != edition.issue {
            return invalid_input(&format!("Proof thuộc kỳ {}, không phải kỳ {i}", edition.issue));
        }
    }

    let store = store_of(args);
    let mut snapshot = None;
    let explicit = args.all("list_file");
    let wants_snapshot = args.get("list_snapshot").is_some() || args.get("proof_as_of").is_some();
    if !explicit.is_empty() && wants_snapshot {
        return invalid_input("--list-file không dùng cùng --list-snapshot/--proof-as-of");
    }
    let use_list_db = args.flag("list_db", false);
    if use_list_db && wants_snapshot {
        return invalid_input("--list-db không dùng cùng --list-snapshot/--proof-as-of");
    }
    // List đã lưu của kỳ (bản sao PDF mang tên gốc); giữ tới cuối lần kiểm để thư mục tạm còn tồn tại.
    let mut list_db_expansion: Option<flyer_check::list_db::Expansion> = None;
    let mut files: Vec<PathBuf>;
    if use_list_db {
        if issue.is_empty() {
            return invalid_input("--list-db cần biết kỳ (--issue hoặc tên tờ rơi)");
        }
        let attached: Vec<PathBuf> = explicit.iter().map(|p| flyer_check::hashing::resolve(Path::new(p))).collect();
        if attached.iter().any(|p| !p.is_file()) {
            return invalid_input("Có file List không tồn tại trong --list-file");
        }
        let mut seen = BTreeSet::new();
        let attached: Vec<PathBuf> = attached.into_iter().filter(|p| seen.insert(p.clone())).collect();
        match flyer_check::list_db::expand(&store, &issue, &attached) {
            Ok(expansion) => {
                files = expansion.files.clone();
                list_db_expansion = Some(expansion);
            }
            Err(e) => return invalid_input(&e),
        }
    } else if wants_snapshot {
        match store.select(&issue, args.get("list_snapshot"), args.get("proof_as_of")).and_then(|s| store.source_paths(&s).map(|p| (s, p))) {
            Ok((s, paths)) => {
                snapshot = Some(s);
                files = paths;
            }
            Err(e) => {
                out(&format!("Không chọn được snapshot List cho kỳ {issue}: {e}"));
                return 2;
            }
        }
    } else if !explicit.is_empty() {
        files = explicit.iter().map(|p| flyer_check::hashing::resolve(Path::new(p))).collect();
        if files.iter().any(|p| !p.is_file()) {
            return invalid_input("Có file List không tồn tại trong --list-file");
        }
        let mut seen = BTreeSet::new();
        files.retain(|p| seen.insert(p.clone()));
    } else {
        files = list_files(None, (!issue.is_empty()).then_some(issue.as_str()));
    }
    let known: BTreeSet<String> = files.iter().map(|p| list_file_issue(p)).filter(|s| !s.is_empty()).collect();
    if !issue.is_empty() && known.iter().any(|k| *k != issue) {
        return invalid_input(&format!("File List thuộc kỳ {} không khớp kỳ proof {issue}", py_list(&known)));
    }
    if known.len() > 1 {
        return invalid_input(&format!("Nhiều kỳ List cùng lúc {}; hãy chỉ định --issue", py_list(&known)));
    }
    if let Some(s) = &snapshot {
        if !issue.is_empty() && s.issue != issue {
            return invalid_input(&format!("Snapshot {} thuộc kỳ {}, không phải {issue}", s.snapshot_id, s.issue));
        }
    }
    if !issue.is_empty() && files.is_empty() && snapshot.is_none() {
        let other: BTreeSet<String> = list_files(None, None).iter().map(|p| list_file_issue(p)).filter(|v| !v.is_empty() && *v != issue).collect();
        if !other.is_empty() {
            return invalid_input(&format!("Chỉ có List kỳ {}, không có List nào cho kỳ proof {issue}", py_list(&other)));
        }
    }
    if files.is_empty() {
        out(&format!("Không thấy file List cho kỳ {} trong {}", if issue.is_empty() { "?" } else { &issue }, data_dir().display()));
        return 1;
    }
    // File List thiếu trang người dùng đồng ý dùng (người dùng chốt 2026-11-02): nhận đường dẫn hoặc tên file, phải là
    // một file List của lần kiểm này.
    let accepted_partial: Vec<String> = args.all("accept_partial_list").iter().map(|p| file_name(Path::new(p))).collect();
    if let Some(unknown) = accepted_partial.iter().find(|name| !files.iter().any(|p| file_name(p) == **name)) {
        return invalid_input(&format!("--accept-partial-list {unknown} không phải file List của lần kiểm này"));
    }
    let fast = args.flag("fast", false);
    phase("proof parsed");
    let mut raw_records = match parse_list_sources(&files, !fast) {
        Ok(r) => r,
        Err(e) => return invalid_input(&format!("Không đọc được List: {e}")),
    };
    phase("lists parsed");
    let mut snapshot_error = String::new();
    let inventory_mode = args.get("inventory_mode").unwrap_or("full").to_string();
    if inventory_mode == "full" && snapshot.is_none() {
        let frozen = (|| -> Result<(flyer_check::models::ListSnapshot, Vec<ListRecord>), String> {
            let mut fingerprints = Vec::new();
            for path in &files {
                let digest = flyer_check::hashing::sha256_file(path).map_err(|e| e.to_string())?;
                fingerprints.push(Value::from(vec![Value::from(file_name(path)), Value::from(digest)]));
            }
            let fingerprint = flyer_check::hashing::sha256_bytes(dumps(&Value::Array(fingerprints)).as_bytes());
            let id = format!("{issue}-check-{fingerprint}");
            let s = store
                .ingest(
                    &issue,
                    &files,
                    &IngestOptions {
                        records: &raw_records,
                        snapshot_id: Some(&id),
                        revision: None,
                        received_at: None,
                        effective_at: None,
                        override_reason: "",
                        approved_by: "",
                    },
                )
                .map_err(|e: SnapshotError| e.to_string())?;
            let records = parse_list_sources(&store.source_paths(&s).map_err(|e| e.to_string())?, !fast)?;
            Ok((s, records))
        })();
        match frozen {
            Ok((s, records)) => {
                snapshot = Some(s);
                raw_records = records;
            }
            Err(e) => snapshot_error = format!("Chưa khóa được snapshot List cho đối chiếu hai chiều: {e}"),
        }
    }
    phase("snapshot frozen");
    if let Some(s) = &snapshot {
        let _ = store.stamp_records(&mut raw_records, s);
    }
    let page_issues = validate_page_sequences(&raw_records);
    // Lưu List của lần kiểm vào List đã lưu của kỳ (người dùng chốt 2026-10-14); lỗi ghi không chặn lần kiểm.
    let mut list_db_stat = Value::Null;
    if !issue.is_empty() && !wants_snapshot && (use_list_db || !explicit.is_empty()) {
        let mut info = serde_json::Map::new();
        info.insert("mode".into(), Value::from(if use_list_db { "list-db" } else { "save-only" }));
        info.insert("file".into(), Value::from(flyer_check::list_db::db_path(&store, &issue).to_string_lossy().into_owned()));
        if let Some(expansion) = &list_db_expansion {
            let pairs = |items: &[(String, String)], a: &str, b: &str| {
                Value::Array(items.iter().map(|(x, y)| object([(a, Value::from(x.clone())), (b, Value::from(y.clone()))])).collect())
            };
            info.insert("stored_before".into(), Value::from(expansion.describe.clone()));
            info.insert("empty_db".into(), Value::from(expansion.empty_db));
            info.insert("from_db".into(), Value::from(expansion.from_db.clone()));
            info.insert("replaced".into(), pairs(&expansion.replaced, "old", "new"));
            info.insert("kept_over_partial".into(), pairs(&expansion.kept_over_partial, "kept", "dropped"));
            info.insert("attached_already_saved".into(), Value::from(expansion.attached_already_saved.clone()));
            info.insert("rejected_before".into(), pairs(&expansion.rejected, "file", "reason"));
        }
        if args.flag("list_db_save_off", false) {
            info.insert("saved".into(), Value::Null);
        } else {
            match flyer_check::list_db::save(&store, &issue, &files, &raw_records, &page_issues) {
                Ok(outcome) => {
                    info.insert("saved".into(), outcome.as_value());
                }
                Err(e) => {
                    info.insert("save_error".into(), Value::from(e));
                }
            }
        }
        list_db_stat = Value::Object(info);
    }
    let merged = merge_records(&raw_records);
    let mut records = merged.records();
    if let Some(s) = &snapshot {
        let _ = store.stamp_records(&mut records, s);
    }

    let edition_map = match load_edition_map(args.get("edition_map").map(Path::new)) {
        Ok(m) => m,
        Err(e) => {
            out(&format!("Không đọc được edition map: {e}"));
            return 2;
        }
    };
    let day_overrides = match load_day_overrides(args.get("day_overrides").map(Path::new)) {
        Ok(d) => d,
        Err(e) => {
            let label = if lang == "ja" { "日付上書き設定を読み込めません" } else { "Không đọc được cấu hình ngày" };
            out(&format!("{label}: {e}"));
            return 2;
        }
    };
    let days = match args.get("days").map(parse_days).transpose() {
        Ok(d) => d,
        Err(e) => usage_error(&format!("argument --days: {e}")),
    };
    let store_code = args.get("store").map(str::to_string);
    // Ô 広告実施店 có thể chỉ in ở một mặt (mặt kia ghi 裏面の広告実施店…): đọc cả hai proof.
    // Tìm theo tên cửa hàng của lưới List nên không phụ thuộc thiết kế tờ rơi.
    let grid_names = grid_store_names(&records);
    // Ô in tên cửa hàng đã xóa vĩnh viễn: vẫn ghép được mã (rồi bỏ đi bên dưới), không thành tên chưa ghép.
    let box_names = box_store_names(&grid_names);
    let mut store_boxes = extract_store_boxes(&doc, &box_names);
    if let Some(companion) = args.get("companion_proof") {
        let companion_file = resolve_proof(companion);
        if companion_file.is_file() {
            if let Ok(companion_doc) = parse_proof(&companion_file) {
                store_boxes.extend(extract_store_boxes(&companion_doc, &box_names));
            }
        }
    }
    // Danh sách người/AI đọc từ ảnh (`--flyer-stores`) thay kết quả đọc tự động; vùng ô đọc tự
    // động vẫn dùng để loại tên cửa hàng khỏi chiều tờ rơi → List.
    let mut flyer_stores = match args.get("flyer_stores") {
        Some(path) => match load_flyer_stores(Path::new(path)) {
            Ok(manual) => resolve_flyer_stores(&[manual], &box_names),
            Err(e) => return invalid_input(&format!("Không đọc được danh sách cửa hàng --flyer-stores: {e}")),
        },
        None => resolve_flyer_stores(&store_boxes, &box_names),
    };
    drop_removed_flyer_stores(&mut flyer_stores);
    // Dạng tờ rơi có giới hạn cửa hàng (IY3 → 505/508/588, bảng store_limits; người dùng chốt 2026-10-23): chỉ giữ các mã
    // này. Máy không đọc được (hoặc chỉ ra cửa hàng khác) → báo "không đọc được ô" như thường để AI đọc từ ảnh.
    if let Some((key, allowed)) = flyer_check::store_editions::table().and_then(|t| t.store_limit(&edition.name)) {
        if !allowed.is_empty() {
            limit_flyer_stores(&mut flyer_stores, key, allowed);
        }
    }
    // Giá theo nhóm ①Ａ/②Ａ/③Ａ của cửa hàng 広告実施店 (người dùng chốt 2026-10-08): gắn trước khi lọc để mọi
    // bản sao bản ghi phía sau (đối chiếu hai chiều, báo cáo) cùng một giá cần có.
    apply_flyer_price_groups(&mut records, &flyer_stores);
    let mut required = required_products(
        &records,
        &edition,
        RequiredOptions {
            store_code: store_code.as_deref(),
            days: days.as_ref(),
            edition_map: Some(&edition_map),
            day_overrides: Some(&day_overrides),
            provided_list_required: args.flag("provided_list_required", false),
            flyer_stores: Some(&flyer_stores),
            // Luật "1 cửa hàng → ②" chỉ cho bản 色校: mọi proof của lần kiểm (cả mặt kia) đều là 最終/印刷用.
            accept_single_store: edition.is_final_stage()
                && args.get("companion_proof").is_none_or(|c| parse_proof_name(&resolve_proof(c)).is_some_and(|e| e.is_final_stage())),
        },
    );
    required.issue = issue.clone();
    required.all_active_snapshot_records = records.clone();
    if let Some(s) = &snapshot {
        required.snapshot_id = s.snapshot_id.clone();
        required.snapshot_revision = Some(s.revision);
        required.snapshot_effective_at = s.effective_at.isoformat();
        required.snapshot_source_names = s.source_names.clone();
        required.snapshot_object_hashes = s.object_hashes.clone();
    }
    // list-db vẫn nhận đủ lỗi ở trên: file thiếu trang không lưu vào List đã lưu dù được chấp nhận cho lần kiểm này.
    let (page_issues, accepted_page_issues) = split_accepted_page_issues(page_issues, &accepted_partial);
    required.configuration_errors.extend(page_issues);
    required.accepted_partial_lists = accepted_page_issues;
    required.list_db = list_db_stat;
    if !snapshot_error.is_empty() {
        required.configuration_errors.push(snapshot_error);
    }
    let cell_source = args.get("cell_source").unwrap_or("vector");
    let odl_elements = if cell_source == "odl" {
        match load_elements(&doc) {
            Ok(e) => Some(e),
            Err(e) => {
                out(&format!("Không đọc được phần tử ODL: {e}"));
                return 2;
            }
        }
    } else {
        None
    };
    let mut cells: Vec<FlyerCell> = Vec::new();
    let mut template_pages: BTreeMap<i64, TemplatePage> = BTreeMap::new();
    if args.flag("cells", true) {
        for page in &doc.pages {
            let template = match load_template_page(args.get("template").map(Path::new), &edition, page.page_no, doc.sha256(), Some((page.width, page.height))) {
                Ok(t) => t,
                Err(e) => {
                    out(&format!("Không đọc/dựng được template: {e}"));
                    return 2;
                }
            };
            if let Some(t) = &template {
                required.configuration_errors.extend(t.review_notes.clone());
            }
            match build_cells(&doc, page, template.as_ref(), odl_elements.as_deref()) {
                Ok(c) => cells.extend(c),
                Err(e) => {
                    out(&format!("Không đọc/dựng được template: {e}"));
                    return 2;
                }
            }
            if let Some(t) = template {
                template_pages.insert(page.page_no, t);
            }
        }
    }
    phase("cells built");
    let mut defects = match find_defects(&doc, &cells, args.flag("gray", true), true) {
        Ok(d) => d,
        Err(e) => return invalid_input(&format!("Không dò được lỗi trên proof: {e}")),
    };
    let crop_root = args.get("crops").map(PathBuf::from).unwrap_or_else(|| artifact_dir().join(CROPS_DIR));
    let doc_stem = stem(&doc.path);
    if !defects.is_empty() {
        if let Err(e) = export_crops(&doc, &mut defects, &crop_root.join(&doc_stem), DEFAULT_DPI) {
            out(&format!("Không xuất được crop: {e}"));
            return 2;
        }
    }
    phase("defects + crops");
    let configs = (|| -> Result<_, String> {
        let exemptions = load_publication_exemptions(args.get("publication_exemptions").map(Path::new))?;
        let aliases = load_attribute_aliases(args.get("attribute_aliases").map(Path::new), &issue, args.get("customer").unwrap_or(""))?;
        let rules_path = args.get("non_product_rules").map(PathBuf::from).or_else(non_product_rules_path);
        let rules = load_non_product_rules(rules_path.as_deref())?;
        Ok((exemptions, aliases, rules))
    })();
    let (exemptions, alias_config, rules) = match configs {
        Ok(v) => v,
        Err(e) => {
            out(&format!("Không đọc được publication exemptions/attribute aliases/non-product rules: {e}"));
            return 2;
        }
    };
    let package_aliases = alias_config.as_ref().map(|a| a.package_units.as_slice());
    let alias_version = alias_config.as_ref().map(|a| a.alias_version.clone()).unwrap_or_default();
    let candidate_source = args.get("candidate_source").unwrap_or("text_block");
    let inventory_crop_dir = (inventory_mode != "defect_only").then(|| crop_root.join(&doc_stem).join("inventory"));
    let inventory = if inventory_mode == "defect_only" {
        let mut own = cells.clone();
        inventory_products(&doc, &mut own, "defect_only", &template_pages, None, package_aliases, &alias_version)
    } else if candidate_source == "text_block" {
        inventory_from_text_blocks(&doc, &rules, inventory_crop_dir.as_deref(), package_aliases, &alias_version)
    } else {
        let mut inventory_cells = cells.clone();
        for page in &doc.pages {
            inventory_cells.extend(uncovered_content_cells(page, &cells, template_pages.get(&page.page_no)));
        }
        inventory_products(&doc, &mut inventory_cells, &inventory_mode, &template_pages, inventory_crop_dir.as_deref(), package_aliases, &alias_version)
    };
    let inventory = match inventory {
        Ok(mut i) => {
            exclude_store_box_products(&mut i, &store_boxes, &doc.name());
            i
        }
        Err(e) => {
            out(&format!("Không kiểm kê được sản phẩm trên proof: {e}"));
            return 2;
        }
    };
    phase("inventory");
    let exemption_as_of = match args.get("proof_as_of") {
        Some(text) => flyer_check::pytime::fromisoformat(&text.replace('Z', "+00:00")),
        None => snapshot.as_ref().map(|s| s.effective_at),
    };
    let ready = required.ready_for_reconcile();
    let review_uids = required.store_scope_review_uids();
    let mut result = reconcile(
        &required.required,
        &doc,
        &defects,
        &ReconcileOptions {
            cells: &cells,
            store_code: store_code.as_deref(),
            edition_map: Some(&edition_map),
            inventory: Some(&inventory),
            all_records: Some(&records),
            exemptions: &exemptions,
            snapshot_coverage: snapshot.is_some(),
            job_scope_resolved: ready,
            review_uids: Some(&review_uids),
            package_aliases,
            exemption_as_of,
        },
    );
    phase("reconcile");
    if let Some(companion) = args.get("companion_proof") {
        let companion_file = resolve_proof(companion);
        if !companion_file.is_file() {
            return invalid_input(&format!("Không thấy proof mặt còn lại: {companion}"));
        }
        if flyer_check::hashing::resolve(&companion_file) == flyer_check::hashing::resolve(Path::new(&doc.path)) {
            return invalid_input("--companion-proof phải là mặt còn lại, không phải chính proof đang kiểm");
        }
        let companion_edition = parse_proof_name(&companion_file);
        let valid = companion_edition
            .as_ref()
            .is_some_and(|e| e.face != edition.face && (e.name == edition.name || pair_edition.is_some()) && (issue.is_empty() || e.issue == issue));
        if !valid {
            return invalid_input(&format!(
                "--companion-proof phải cùng kỳ và cùng 版 nhưng khác mặt với proof đang kiểm: {}",
                file_name(&companion_file)
            ));
        }
        let mut companion_doc = match parse_proof(&companion_file) {
            Ok(d) => d,
            Err(e) => return invalid_input(&format!("Không đọc/kiểm chứng được proof mặt còn lại: {e}")),
        };
        if let Some(name) = &pair_edition {
            if let Some(e) = Arc::make_mut(&mut companion_doc).edition.as_mut() {
                e.name = name.clone();
            }
        }
        let mut companion_cells = Vec::new();
        if args.flag("cells", true) {
            for page in &companion_doc.pages {
                match build_cells(&companion_doc, page, None, None) {
                    Ok(c) => companion_cells.extend(c),
                    Err(e) => return invalid_input(&format!("Không dựng được ô của proof mặt còn lại: {e}")),
                }
            }
        }
        let companion_inventory = if inventory_mode != "defect_only" && candidate_source == "text_block" {
            match inventory_from_text_blocks(&companion_doc, &rules, None, package_aliases, &alias_version) {
                Ok(mut i) => {
                    exclude_store_box_products(&mut i, &store_boxes, &companion_doc.name());
                    Some(i)
                }
                Err(e) => return invalid_input(&format!("Không kiểm kê được proof mặt còn lại: {e}")),
            }
        } else {
            None
        };
        let companion_result = reconcile(
            &required.required,
            &companion_doc,
            &[],
            &ReconcileOptions {
                cells: &companion_cells,
                store_code: store_code.as_deref(),
                edition_map: Some(&edition_map),
                inventory: companion_inventory.as_ref(),
                all_records: Some(&records),
                exemptions: &exemptions,
                snapshot_coverage: snapshot.is_some(),
                job_scope_resolved: ready,
                review_uids: Some(&review_uids),
                package_aliases,
                exemption_as_of: None,
            },
        );
        apply_companion(&mut result, &companion_result, &companion_doc, &companion_edition.unwrap().face);
    }
    phase("companion");
    let mut report = build_report(&required, &result, &doc, &lang);
    for finding in &mut report.findings {
        let group = match &finding.list_uid {
            Some(uid) => group_of_uid(uid),
            None => finding.list_key.clone().unwrap_or_default().split('-').next().unwrap_or("").to_string(),
        };
        let rows = merged.superseded_of(&group);
        if !rows.is_empty() {
            finding.list_superseded_by = rows.iter().map(|r| format!("{}@{}", r.key(), r.source_file)).collect();
        }
    }
    if let Some(Value::Array(cancelled)) = report.stats.get_mut("cancelled_records") {
        for item in cancelled.iter_mut().filter_map(Value::as_object_mut) {
            let uid = item.get("list_uid").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
            let list_no = match uid {
                Some(uid) => group_of_uid(&uid),
                None => item.get("list_key").map(flyer_check::pyfmt::str_value).unwrap_or_default().split('-').next().unwrap_or("").to_string(),
            };
            let rows: Vec<Value> = merged
                .superseded_of(&list_no)
                .iter()
                .map(|r| object([("key", Value::from(r.key())), ("source_file", Value::from(r.source_file.clone())), ("source_page", Value::from(r.page_no))]))
                .collect();
            item.insert("superseded_records".into(), Value::Array(rows));
        }
    }
    phase("report built");
    if args.flag("product_catalog_enabled", true) {
        let catalog_issue = if required.issue.is_empty() { issue.clone() } else { required.issue.clone() };
        match write_product_catalog(args, &merged.records(), &catalog_issue, &required.snapshot_id) {
            Ok((path, update)) => {
                for (k, v) in update.as_dict() {
                    report.stats.insert(k, v);
                }
                report.stats.insert("product_catalog_path".into(), Value::from(path.to_string_lossy().into_owned()));
            }
            Err(e) => {
                let label = if lang == "ja" { "商品カタログを保存できません" } else { "Không ghi được kho sản phẩm" };
                out(&format!("{label}: {e}"));
                return 2;
            }
        }
    }
    report.stats.insert("merge".into(), merge_stats(&merged));
    let superseded: serde_json::Map<String, Value> = merged
        .superseded
        .iter()
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(key, rows)| {
            (
                key.clone(),
                Value::Array(
                    rows.iter()
                        .map(|r| object([("key", Value::from(r.key())), ("source_file", Value::from(r.source_file.clone())), ("source_page", Value::from(r.page_no))]))
                        .collect(),
                ),
            )
        })
        .collect();
    report.stats.insert("superseded_records".into(), Value::Object(superseded));
    phase("catalog written");
    if let Some(capture) = capture {
        capture.push(Captured {
            required_uids: required.required.iter().map(ListRecord::uid).collect(),
            records: merged.records(),
            crop_dir: crop_root.join(&doc_stem),
            report,
            doc,
        });
        return 0;
    }
    let judge_face = report.edition.face.clone();
    let judge = flyer_check::machine_judge::run(&mut report, &[(judge_face, doc.as_ref())], &merged.records(), &lang, &artifact_dir());
    if let Err(code) = apply_ai_review_arg(args, &mut report) {
        return code;
    }
    if let Some(judge) = &judge {
        judge.write_compare(&report);
    }
    report.stats.insert("checked_at".into(), Value::from(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()));
    if args.flag("require_complete", true) && report.run_status != "COMPLETE" {
        return write_incomplete(&doc_stem, &report);
    }
    if let Some(customer) = args.get("customer") {
        report.stats.insert("customer".into(), Value::from(customer));
    }
    let reports_dir = artifact_dir().join(REPORTS_DIR);
    let _ = std::fs::create_dir_all(&reports_dir);
    if args.flag("debug_json", false) {
        let debug = artifact_dir().join(DEBUG_DIR);
        let _ = std::fs::create_dir_all(&debug);
        let _ = flyer_check::pyfmt::write_text(&debug.join(format!("{doc_stem}.json")), &render_json(&report));
    }
    let markdown = reports_dir.join(format!("{doc_stem}.md"));
    report.stats.insert("report_markdown".into(), Value::from(markdown.to_string_lossy().into_owned()));
    report.stats.insert("crop_dir".into(), Value::from(crop_root.join(&doc_stem).to_string_lossy().into_owned()));
    let _ = flyer_check::pyfmt::write_text(&markdown, &render_text(&report));
    out(&if args.flag("json", false) { render_json(&report) } else { render_text(&report) });
    exit_code(&report)
}

fn cmd_prepare_template(args: &Args) -> i32 {
    let doc = match parse_proof(Path::new(args.get("file").unwrap_or(""))) {
        Ok(d) => d,
        Err(e) => return invalid_input(&format!("Không đọc/kiểm chứng được proof: {e}")),
    };
    if doc.edition.is_none() {
        return invalid_input("Tên proof cần chỉ rõ kỳ/mặt/edition");
    }
    let target = artifact_dir().join(TEMPLATES_DIR).join(format!("{}-regions.html", stem(&doc.path)));
    match flyer_check::template_editor::write_template_editor(&doc, &target) {
        Ok(path) => {
            out(&path.to_string_lossy());
            0
        }
        Err(e) => {
            out(&e);
            2
        }
    }
}

/// Thư mục kết quả mặc định của `check` khi không có `--output-dir`/`FLYER_CHECK_OUTPUT`.
/// Lần chạy lại với `--ai-review`/`--flyer-stores` dùng lại thư mục job chứa file đó;
/// lần chạy đầu tạo thư mục mới trên Desktop (xem `new_check_output_dir`).
fn default_check_output_dir(args: &Args) -> PathBuf {
    for key in ["ai_review", "flyer_stores"] {
        if let Some(parent) = args.get(key).map(|v| std::path::absolute(expand(v)).unwrap_or_else(|_| PathBuf::from(v))).and_then(|p| p.parent().map(Path::to_path_buf)) {
            return parent;
        }
    }
    let main = args.get("proof_file").and_then(|p| parse_proof_name(&expand(p)));
    let companion = args.get("companion_proof").and_then(|p| parse_proof_name(&expand(p)));
    let issue = args.get("issue").map(str::to_string).or_else(|| main.as_ref().map(|e| e.issue.clone())).unwrap_or_default();
    let pair = match (&main, &companion) {
        (Some(own), Some(other)) if args.flag("combined_report", false) && is_borrowed_face(own, other) => Some(pair_edition_name(own, other)),
        _ => None,
    };
    let edition = pair.unwrap_or_else(|| args.get("edition").unwrap_or("").to_string());
    let mut faces: Vec<String> = vec![args.get("face").unwrap_or("").to_string()];
    if args.flag("combined_report", false) {
        faces.extend(companion.map(|e| e.face));
    }
    faces.sort();
    faces.dedup();
    new_check_output_dir(&issue, &faces.concat(), &edition)
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = parse_args(&argv);
    for (key, var) in [("data_dir", "FLYER_CHECK_DATA"), ("output_dir", "FLYER_CHECK_OUTPUT"), ("store_dir", "FLYER_CHECK_STORE")] {
        if let Some(value) = args.get(key) {
            let path = std::path::absolute(expand(value)).unwrap_or_else(|_| PathBuf::from(value));
            // SAFETY: đặt biến môi trường trước khi sinh luồng nào khác.
            unsafe { std::env::set_var(var, path) };
        }
    }
    if args.command == "check" && std::env::var_os("FLYER_CHECK_OUTPUT").is_none_or(|v| v.is_empty()) {
        let dir = default_check_output_dir(&args);
        eprintln!("出力先: {}", dir.display());
        // SAFETY: đặt biến môi trường trước khi sinh luồng nào khác.
        unsafe { std::env::set_var("FLYER_CHECK_OUTPUT", dir) };
    }
    let code = match args.command.as_str() {
        "inventory" => cmd_inventory(&args),
        "catalog-build" => cmd_catalog_build(&args),
        "list" => cmd_list(&args),
        "snapshot-ingest" => cmd_snapshot_ingest(&args),
        "snapshot-list" => cmd_snapshot_list(&args),
        "list-db" => cmd_list_db(&args),
        "list-alloc" => cmd_list_alloc(&args),
        "list-alloc-xlsx" => cmd_list_alloc_xlsx(&args),
        "product-status" | "product-price" => cmd_product_query(&args),
        "proof" => cmd_proof(&args),
        "check" => cmd_check(&args, None),
        "prepare-template" => cmd_prepare_template(&args),
        _ => unreachable!(),
    };
    flyer_check::flyer::render::clear_render_cache();
    clear_list_parse_cache();
    std::process::exit(code);
}
