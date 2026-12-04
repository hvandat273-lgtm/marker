//! Stage 1 — đọc List từ PDF thật qua ODL (bản Rust của `list_parser/pdf_list.py`).
//!
//! Một trang PDF = một bản ghi. Kết quả trên 13 file List thật (336 bản ghi) được khoá bằng
//! `tests/list_parity.rs`: mọi trường, lưới cửa hàng, mã bị gạch và dấu X hủy.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::common::{record_from_fields, RecordSource};
use super::fields::parse_fields;
use super::price_groups;
use crate::models::{file_name, ListRecord};
use crate::odl::{self, text, OdlDocument, OdlOptions, OdlPage};
use crate::vector_extractor::{detect_cancel_mark_rect, is_grid_gray, read_store_grid_words, Segment};

/// Kết quả parse theo SHA-256 nội dung file: bản gốc, bản đóng băng trong snapshot store
/// và lần đọc cho mặt kia dùng chung một kết quả. Khoá = (SHA, đọc lưới, đọc thô R26): bản ghi thô và bản ghi đã áp
/// luật đọc của hệ thống kiểm không bao giờ lẫn nhau.
static PARSE_CACHE: Mutex<Option<HashMap<(String, bool, bool), Vec<ListRecord>>>> = Mutex::new(None);

pub fn clear_list_parse_cache() {
    *PARSE_CACHE.lock().unwrap() = None;
}

pub fn odl_segments(page: &OdlPage) -> Vec<Segment> {
    page.paths
        .iter()
        .flat_map(|path| path.segments.iter())
        .filter(|(operator, points)| operator == "l" && points.len() >= 4)
        .map(|(_, p)| Segment { x0: p[0], y0: p[1], x1: p[2], y1: p[3] })
        .collect()
}

/// Ô tô xám của lưới cửa hàng (見扱い) trên một trang List.
pub fn odl_gray_cells(page: &OdlPage) -> Vec<crate::geometry::BBox> {
    page.paths.iter().filter_map(|path| path.fill.filter(|fill| is_grid_gray(*fill, &path.bbox)).map(|_| path.bbox)).collect()
}

/// Dựng ListRecord chỉ từ JSON hình học ODL, không mở lại PDF. `raw` = đọc thô (R26, chỉ `list-alloc`): giữ nguyên
/// lưới in trên List, không áp luật đọc của hệ thống kiểm.
pub fn list_records_from_odl(document: &OdlDocument, source_file: &str, read_grid: bool, raw: bool) -> Result<Vec<ListRecord>, String> {
    let mut records = Vec::new();
    for page in &document.pages {
        let page_text = text::stream_text(&page.chunks).map_err(|e| e.to_string())?;
        let Some(fields) = parse_fields(&page_text) else { continue };
        let segments = odl_segments(page);
        let cancelled = detect_cancel_mark_rect([0.0, 0.0, page.width, page.height], &segments, 0.5);
        let mut stores_all = Vec::new();
        let mut stores_excluded = BTreeSet::new();
        let mut store_groups = BTreeMap::new();
        let mut group_prices = Vec::new();
        if read_grid {
            let words: Vec<_> = page.chunks.iter().flat_map(text::chunk_words).collect();
            let grid = read_store_grid_words(&words, &segments, &odl_gray_cells(page));
            store_groups = price_groups::store_marks_with(&words, &grid.boxes, raw);
            if !store_groups.is_empty() {
                group_prices = price_groups::group_prices(&words);
            }
            stores_all = grid.codes;
            stores_excluded = grid.excluded;
        }
        let mut record = record_from_fields(
            &fields,
            RecordSource {
                source_file,
                page_index: page.number as i64,
                raw_text: &page_text,
                stores_all,
                stores_excluded,
                cancelled,
                raw,
            },
        );
        if !raw {
            store_groups.retain(|store, _| !crate::models::is_removed_store(store));
        }
        record.store_groups = store_groups;
        record.group_prices = group_prices;
        records.push(record);
    }
    Ok(records)
}

/// Mã nguồn quyết định kết quả parse List; đổi code thì cache bản ghi trên đĩa tự vô hiệu.
const PARSER_SOURCES: [&str; 11] = [
    include_str!("pdf_list.rs"),
    include_str!("fields.rs"),
    include_str!("price_groups.rs"),
    include_str!("common.rs"),
    include_str!("../vector_extractor.rs"),
    include_str!("../odl/text.rs"),
    include_str!("../odl/document.rs"),
    include_str!("../odl/glyph_remap.rs"),
    include_str!("../normalize.rs"),
    include_str!("../models.rs"),
    include_str!("../pytime.rs"),
];

static PARSER_FINGERPRINT: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| crate::hashing::sha256_bytes(PARSER_SOURCES.concat().as_bytes())[..16].to_string());

/// Dấu vân tay mã nguồn bộ đọc List (đổi khi sửa bộ đọc, kể cả khi không tăng `PARSER_CACHE_VERSION`).
pub fn parser_fingerprint() -> String {
    PARSER_FINGERPRINT.clone()
}

/// Bản ghi đã parse, lưu cạnh JSON ODL (thư mục đó đã mang khoá SHA PDF + tuỳ chọn + JAR). Bản ghi đọc thô (R26)
/// nằm ở file riêng (`-raw`), tên file của hệ thống kiểm giữ nguyên dạng cũ.
fn records_cache_path(json_path: &Path, read_grid: bool, raw: bool) -> PathBuf {
    let mode = format!("{}{}", if read_grid { "grid" } else { "fast" }, if raw { "-raw" } else { "" });
    json_path.with_file_name(format!("list-records-{mode}-{}.json", *PARSER_FINGERPRINT))
}

fn read_records_cache(path: &Path, source_file: &str, raw: bool) -> Option<Vec<ListRecord>> {
    let text = std::fs::read_to_string(path).ok()?;
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).ok()?;
    let records: Vec<ListRecord> = rows.iter().map(|row| crate::snapshots::record_from_row_with(row, raw)).collect();
    Some(records.into_iter().map(|mut r| {
        r.source_file = source_file.to_string();
        r
    }).collect())
}

fn write_records_cache(path: &Path, records: &[ListRecord]) {
    let rows: Vec<serde_json::Value> = records.iter().map(crate::snapshots::record_row).collect();
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    if std::fs::write(&temporary, serde_json::to_string(&rows).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}

/// Bản ghi của các file List; chỉ gọi ODL và nạp JSON cho file chưa có trong cache. Chế độ đọc thô (R26) lấy một lần
/// ở đây rồi truyền tường minh cho mọi luồng đọc.
pub fn parse_list_pdfs(paths: &[PathBuf], read_grid: bool) -> Result<Vec<ListRecord>, String> {
    let raw = crate::models::raw_list_reading();
    let mut keys = Vec::new();
    for path in paths {
        let digest = crate::hashing::sha256_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        keys.push((digest, read_grid, raw));
    }
    let pending: Vec<((String, bool, bool), PathBuf)> = {
        let cache = PARSE_CACHE.lock().unwrap();
        let mut seen = BTreeSet::new();
        keys.iter()
            .zip(paths)
            .filter(|(key, _)| cache.as_ref().is_none_or(|c| !c.contains_key(*key)))
            .filter(|(key, _)| seen.insert((*key).clone()))
            .map(|(key, path)| (key.clone(), crate::hashing::resolve(path)))
            .collect()
    };
    if !pending.is_empty() {
        let sources: Vec<PathBuf> = pending.iter().map(|(_, path)| path.clone()).collect();
        let outputs = odl::convert(&sources, &OdlOptions { text_chunks: true, vector_paths: true, render_dpi: None, include_header_footer: true })
            .map_err(|e| e.to_string())?;
        // JSON của List rất lớn (hàng chục–hàng trăm MB mỗi file): nạp song song, file lớn
        // trước, giới hạn số luồng để giữ bộ nhớ đỉnh trong tầm kiểm soát.
        let mut order: Vec<usize> = (0..pending.len()).collect();
        let size_of = |i: usize| std::fs::metadata(&outputs[&pending[i].1].json_path).map(|m| m.len()).unwrap_or(0);
        order.sort_by_key(|&i| std::cmp::Reverse(size_of(i)));
        let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 4).min(order.len());
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results: Mutex<Vec<(usize, Result<Vec<ListRecord>, String>)>> = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let slot = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(&index) = order.get(slot) else { break };
                    let source = &pending[index].1;
                    let output = &outputs[source];
                    let source_name = file_name(&source.to_string_lossy());
                    let cache_path = records_cache_path(&output.json_path, read_grid, raw);
                    if let Some(records) = read_records_cache(&cache_path, &source_name, raw) {
                        results.lock().unwrap().push((index, Ok(records)));
                        continue;
                    }
                    let parsed = odl::document::load_document_geometry(&output.json_path, &source.to_string_lossy(), &output.sha256)
                        .map_err(|e| e.to_string())
                        .and_then(|document| list_records_from_odl(&document, &source_name, read_grid, raw));
                    if let Ok(records) = &parsed {
                        write_records_cache(&cache_path, records);
                    }
                    results.lock().unwrap().push((index, parsed));
                });
            }
        });
        let mut results = results.into_inner().unwrap();
        results.sort_by_key(|(index, _)| *index);
        for (index, parsed) in results {
            let records = parsed?;
            PARSE_CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(pending[index].0.clone(), records);
        }
    }
    let cache = PARSE_CACHE.lock().unwrap();
    let cache = cache.as_ref().expect("list parse cache");
    let mut out = Vec::new();
    for (key, path) in keys.iter().zip(paths) {
        for record in &cache[key] {
            let mut record = record.clone();
            record.source_file = file_name(&path.to_string_lossy());
            out.push(record);
        }
    }
    Ok(out)
}

pub fn parse_list_pdf(path: &Path, read_grid: bool) -> Result<Vec<ListRecord>, String> {
    parse_list_pdfs(&[path.to_path_buf()], read_grid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bản ghi đọc thô (R26, `list-alloc`) có file cache riêng; tên file của hệ thống kiểm giữ dạng cũ.
    #[test]
    fn raw_records_cache_kept_apart() {
        let json = Path::new("odl-cache").join("abc").join("document.json");
        let name = |grid: bool, raw: bool| file_name(&records_cache_path(&json, grid, raw).to_string_lossy());
        assert_eq!(name(true, false), format!("list-records-grid-{}.json", parser_fingerprint()));
        assert_eq!(name(false, false), format!("list-records-fast-{}.json", parser_fingerprint()));
        assert_eq!(name(true, true), format!("list-records-grid-raw-{}.json", parser_fingerprint()));
        assert_eq!(name(false, true), format!("list-records-fast-raw-{}.json", parser_fingerprint()));
    }
}
