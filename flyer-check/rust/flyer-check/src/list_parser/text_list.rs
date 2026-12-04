//! Parser List dạng text UTF-8, kể cả file mang nhầm đuôi `.pdf` (bản Rust của `text_list.py`).

use std::path::Path;

use super::common::{record_from_fields, RecordSource};
use super::fields::{parse_fields, TITLE};
use crate::models::{file_name, ListRecord};
use crate::pystr;

/// Tách các trang theo form-feed hoặc tiêu đề biểu mẫu lặp lại.
pub fn split_text_pages(text: &str) -> Vec<String> {
    let form_pages: Vec<String> =
        text.split('\u{0c}').map(|part| pystr::strip(part).to_string()).filter(|part| !part.is_empty()).collect();
    if form_pages.len() > 1 {
        return form_pages;
    }
    let mut starts: Vec<usize> = text.match_indices(TITLE).map(|(index, _)| index).collect();
    if starts.is_empty() {
        return if parse_fields(text).is_some() { vec![text.to_string()] } else { Vec::new() };
    }
    starts.push(text.len());
    starts.windows(2).map(|w| pystr::strip(&text[w[0]..w[1]]).to_string()).collect()
}

pub fn parse_list_text_content(text: &str, source_file: &str) -> Vec<ListRecord> {
    let pages = split_text_pages(text);
    let mut records = Vec::new();
    for (index, page_text) in pages.iter().enumerate() {
        let Some(mut fields) = parse_fields(page_text) else { continue };
        if fields.page_no.is_none() {
            fields.page_no = Some(index as i64 + 1);
        }
        if fields.page_total.is_none() {
            fields.page_total = Some(pages.len() as i64);
        }
        records.push(record_from_fields(
            &fields,
            RecordSource {
                source_file,
                page_index: index as i64 + 1,
                raw_text: page_text,
                stores_all: Vec::new(),
                stores_excluded: Default::default(),
                cancelled: false,
                raw: crate::models::raw_list_reading(),
            },
        ));
    }
    records
}

/// Giải mã `utf-8-sig`.
pub fn decode_utf8_sig(bytes: &[u8], lossy: bool) -> Result<String, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if lossy {
        Ok(String::from_utf8_lossy(bytes).into_owned())
    } else {
        String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string())
    }
}

pub fn parse_list_text(path: &Path) -> Result<Vec<ListRecord>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = decode_utf8_sig(&bytes, false)?;
    // `read_text` của Python chuyển \r\n thành \n (universal newlines).
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    Ok(parse_list_text_content(&text, &file_name(&path.to_string_lossy())))
}
