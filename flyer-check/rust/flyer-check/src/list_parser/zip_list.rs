//! Parser List trong ZIP: ưu tiên các file `.txt` (bản Rust của `zip_list.py`).

use std::path::Path;

use super::text_list::{decode_utf8_sig, parse_list_text_content};
use crate::models::{file_name, ListRecord};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u128),
    Text(String),
}

/// `_natural_key`: tách chuỗi số để `page2` đứng trước `page10`.
fn natural_key(name: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut digits = false;
    let flush = |current: &mut String, digits: bool, parts: &mut Vec<Part>| {
        if digits {
            parts.push(Part::Number(current.parse().unwrap_or(0)));
        } else {
            parts.push(Part::Text(current.to_lowercase()));
        }
        current.clear();
    };
    for ch in name.chars() {
        let is_digit = ch.is_ascii_digit();
        if is_digit != digits && !current.is_empty() {
            flush(&mut current, digits, &mut parts);
        }
        digits = is_digit;
        current.push(ch);
    }
    // `re.split(r"(\d+)")` luôn có phần chữ ở đầu/cuối (có thể rỗng).
    if !current.is_empty() || parts.is_empty() {
        flush(&mut current, digits, &mut parts);
    }
    parts
}

pub fn parse_list_zip(path: &Path) -> Result<Vec<ListRecord>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut members: Vec<String> = archive
        .file_names()
        .filter(|name| !name.ends_with('/') && name.to_lowercase().ends_with(".txt"))
        .map(str::to_string)
        .collect();
    members.sort_by(|a, b| natural_key(a).cmp(&natural_key(b)));
    let source = file_name(&path.to_string_lossy());
    let mut out = Vec::new();
    for member in members {
        let mut entry = archive.by_name(&member).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(|e| e.to_string())?;
        let text = decode_utf8_sig(&bytes, true)?;
        out.extend(parse_list_text_content(&text, &source));
    }
    let total = out.len() as i64;
    for (index, record) in out.iter_mut().enumerate() {
        record.page_index = index as i64 + 1;
        if record.page_total <= 1 && total > 1 {
            record.page_no = index as i64 + 1;
            record.page_total = total;
        }
    }
    Ok(out)
}
