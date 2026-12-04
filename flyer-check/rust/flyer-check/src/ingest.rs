//! Stage 0 — nhận diện định dạng thật bằng magic bytes (bản Rust của `ingest/sniff.py`).
//!
//! Không bao giờ tin đuôi file. Số trang PDF lấy từ khối `pages` của ODL, mọi PDF đếm
//! trong một lần gọi Java; file hỏng chỉ không đếm được trang, không làm sập inventory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::models::RawSource;
use crate::odl::{self, OdlOptions};

const PDF_MAGIC: &[u8] = b"%PDF";
const ZIP_MAGIC: &[u8] = b"PK\x03\x04";
const HEAD_BYTES: usize = 1024;

fn classify(head: &[u8]) -> (&'static str, String) {
    if head.starts_with(PDF_MAGIC) {
        return ("pdf", String::from_utf8_lossy(&head[..head.len().min(8)]).into_owned());
    }
    if head.starts_with(ZIP_MAGIC) {
        return ("zip", "PK\\x03\\x04".into());
    }
    // Như Python: decode nghiêm ngặt 1024 byte đầu, kể cả khi đoạn cắt rơi giữa ký tự.
    match std::str::from_utf8(head) {
        Ok(_) => ("text", "utf-8".into()),
        Err(_) => ("unknown", hex::encode(&head[..head.len().min(8)])),
    }
}

fn page_counts(paths: &[PathBuf]) -> BTreeMap<PathBuf, Option<usize>> {
    let mut counts: BTreeMap<PathBuf, Option<usize>> = paths.iter().map(|p| (p.clone(), None)).collect();
    if paths.is_empty() {
        return counts;
    }
    let options = OdlOptions { text_chunks: true, vector_paths: false, render_dpi: None, include_header_footer: true };
    let Ok(outputs) = odl::convert(paths, &options) else { return counts };
    for path in paths {
        let Some(output) = outputs.get(&crate::hashing::resolve(path)) else { continue };
        if let Ok(document) = odl::load_document(&output.json_path, &path.to_string_lossy(), &output.sha256, None, None) {
            counts.insert(path.clone(), Some(document.pages.len()));
        }
    }
    counts
}

/// Nhận diện một file. KHÔNG đọc đuôi file để quyết định loại.
pub fn sniff(path: &Path, count_pages: bool) -> std::io::Result<RawSource> {
    let data = std::fs::read(path)?;
    let head = &data[..data.len().min(HEAD_BYTES)];
    let (kind, magic) = classify(head);
    let page_count = if count_pages && kind == "pdf" { page_counts(&[path.to_path_buf()])[path] } else { None };
    Ok(RawSource {
        path: path.to_string_lossy().into_owned(),
        kind: kind.to_string(),
        magic,
        sha256: crate::hashing::sha256_bytes(&data),
        size: data.len() as u64,
        page_count,
    })
}

/// Nhận diện nhiều file; đếm trang mọi PDF trong một lần gọi ODL.
pub fn sniff_many(paths: &[PathBuf]) -> std::io::Result<Vec<RawSource>> {
    let mut sources = Vec::new();
    for path in paths {
        sources.push(sniff(path, false)?);
    }
    let pdfs: Vec<PathBuf> = sources.iter().filter(|s| s.kind == "pdf").map(|s| PathBuf::from(&s.path)).collect();
    let counts = page_counts(&pdfs);
    for source in &mut sources {
        source.page_count = counts.get(&PathBuf::from(&source.path)).copied().flatten();
    }
    Ok(sources)
}
