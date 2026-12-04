//! Đọc 販促商品リスト từ PDF (qua ODL), text hoặc ZIP; điều phối theo magic bytes.

pub mod common;
pub mod fields;
pub mod pdf_list;
pub mod price_groups;
pub mod text_list;
pub mod zip_list;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::models::ListRecord;

pub use fields::parse_fields;
pub use pdf_list::{clear_list_parse_cache, parse_list_pdf, parse_list_pdfs};

pub fn parse_list_source(path: &Path, read_grid: bool) -> Result<Vec<ListRecord>, String> {
    let kind = crate::ingest::sniff(path, false).map_err(|e| e.to_string())?.kind;
    match kind.as_str() {
        "pdf" => parse_list_pdf(path, read_grid),
        "text" => text_list::parse_list_text(path),
        "zip" => zip_list::parse_list_zip(path),
        other => Err(format!("Không hỗ trợ định dạng List: {} ({other})", path.display())),
    }
}

/// Bộ List sản xuất là PDF: gửi cả bộ trong một lần để ODL chỉ khởi động một JVM.
pub fn parse_list_sources(paths: &[PathBuf], read_grid: bool) -> Result<Vec<ListRecord>, String> {
    let mut kinds = Vec::new();
    for path in paths {
        kinds.push(crate::ingest::sniff(path, false).map_err(|e| e.to_string())?.kind);
    }
    if !paths.is_empty() && kinds.iter().all(|kind| kind == "pdf") {
        return parse_list_pdfs(paths, read_grid);
    }
    let mut out = Vec::new();
    for path in paths {
        out.extend(parse_list_source(path, read_grid)?);
    }
    Ok(out)
}

/// `str(list)` của Python cho danh sách số.
fn py_int_list(values: &[i64]) -> String {
    format!("[{}]", values.iter().map(i64::to_string).collect::<Vec<_>>().join(", "))
}

/// Kiểm tra `N of M` theo từng lượt in trong từng file để không bỏ sót trang.
/// Lượt in mới bắt đầu khi tổng trang đổi, hoặc khi lượt đang xét đã đủ trang 1..M mà gặp lại trang 1
/// (vd 1221号YO202611101400.pdf: hai List riêng, mỗi List "1 of 1").
pub fn validate_page_sequences(records: &[ListRecord]) -> Vec<String> {
    let mut by_source: BTreeMap<String, Vec<&ListRecord>> = BTreeMap::new();
    for record in records {
        by_source.entry(record.source_file.clone()).or_default().push(record);
    }
    let mut issues = Vec::new();
    for (source, mut items) in by_source {
        items.sort_by_key(|r| r.page_index);
        let mut batches: Vec<Vec<&ListRecord>> = Vec::new();
        for record in items {
            match batches.last_mut() {
                Some(batch) if batch[0].page_total == record.page_total && !(record.page_no == 1 && batch_complete(batch)) => batch.push(record),
                _ => batches.push(vec![record]),
            }
        }
        let single = batches.len() == 1;
        for batch in &batches {
            let total = batch[0].page_total;
            let label = if single { source.clone() } else { format!("{source} (lượt in of {total})") };
            let actual: std::collections::BTreeSet<i64> = batch.iter().map(|r| r.page_no).collect();
            let expected: std::collections::BTreeSet<i64> = (1..=total).collect();
            if actual != expected || batch.len() as i64 != total {
                let missing: Vec<i64> = expected.difference(&actual).copied().collect();
                let duplicate_count = batch.len() - actual.len();
                let missing_text = if missing.is_empty() { "—".to_string() } else { py_int_list(&missing) };
                issues.push(format!("{label}: thiếu trang {missing_text}, số trang trùng={duplicate_count}"));
            }
        }
    }
    issues
}

/// Lượt in có đủ trang 1..M, mỗi trang một lần.
fn batch_complete(batch: &[&ListRecord]) -> bool {
    let total = batch[0].page_total;
    let pages: std::collections::BTreeSet<i64> = batch.iter().map(|r| r.page_no).collect();
    total > 0 && batch.len() as i64 == total && pages == (1..=total).collect()
}

/// Tách lỗi `N of M` của các file người dùng đồng ý dùng dù thiếu trang (`--accept-partial-list`, theo tên file):
/// trả về (lỗi còn chặn lần kiểm, lỗi đã được chấp nhận). Dòng lỗi bắt đầu bằng `<tên>: ` hoặc `<tên> (lượt in of `.
pub fn split_accepted_page_issues(issues: Vec<String>, accepted: &[String]) -> (Vec<String>, Vec<String>) {
    issues.into_iter().partition(|issue| {
        !accepted.iter().any(|name| issue.starts_with(&format!("{name}: ")) || issue.starts_with(&format!("{name} (lượt in of ")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(file: &str, seq: &[(i64, i64)]) -> Vec<ListRecord> {
        seq.iter()
            .enumerate()
            .map(|(i, &(page_no, page_total))| {
                let mut r = ListRecord::new(format!("{:04}", i + 1), 0, "商品".into());
                (r.source_file, r.page_no, r.page_total, r.page_index) = (file.into(), page_no, page_total, i as i64 + 1);
                r
            })
            .collect()
    }

    /// 1221号YO202611101400.pdf: 0076-01 "1 of 1" + 0001-03 "1 of 1" trong một file → hai lượt in đủ trang.
    #[test]
    fn consecutive_one_page_lists_are_separate_print_runs() {
        assert!(validate_page_sequences(&pages("a.pdf", &[(1, 1), (1, 1)])).is_empty());
        assert!(validate_page_sequences(&pages("a.pdf", &[(1, 1), (1, 1), (1, 1)])).is_empty());
        assert!(validate_page_sequences(&pages("a.pdf", &[(1, 2), (2, 2), (1, 2), (2, 2)])).is_empty());
        assert!(validate_page_sequences(&pages("a.pdf", &[(1, 2), (2, 2), (1, 1), (1, 1)])).is_empty());
    }

    /// Trùng / thiếu trang thật vẫn báo như trước.
    #[test]
    fn real_duplicate_or_missing_pages_still_reported() {
        assert_eq!(validate_page_sequences(&pages("a.pdf", &[(1, 3), (2, 3), (2, 3), (3, 3)])), vec!["a.pdf: thiếu trang —, số trang trùng=1"]);
        assert_eq!(validate_page_sequences(&pages("a.pdf", &[(1, 3), (1, 3), (2, 3), (3, 3)])), vec!["a.pdf: thiếu trang —, số trang trùng=1"]);
        assert_eq!(validate_page_sequences(&pages("a.pdf", &[(1, 3), (3, 3)])), vec!["a.pdf: thiếu trang [2], số trang trùng=0"]);
        assert_eq!(
            validate_page_sequences(&pages("a.pdf", &[(1, 2), (2, 2), (1, 2)])),
            vec!["a.pdf (lượt in of 2): thiếu trang [2], số trang trùng=0"]
        );
    }
}
