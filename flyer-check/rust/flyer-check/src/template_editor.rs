//! Trình phân vùng offline gắn với đúng PDF nguồn (bản Rust của `template_editor.py`).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::flyer::cells::{build_cells, uncovered_content_cells};
use crate::flyer::parse::ProofDocument;
use crate::flyer::render::render_clip;
use crate::geometry::Rect;
use crate::pyvalue::object;

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn write_template_editor(doc: &ProofDocument, output: &Path) -> Result<PathBuf, String> {
    let edition = doc.edition.as_ref().ok_or("Proof cần kỳ/mặt/edition rõ ràng")?;
    let scratch = std::env::temp_dir().join(format!("flyer-check-template-{}.png", std::process::id()));
    let mut pages = Vec::new();
    for page in &doc.pages {
        let mut cells = build_cells(doc, page, None, None)?;
        let extra = uncovered_content_cells(page, &cells, None);
        cells.extend(extra);
        render_clip(&doc.odl, page.page_no, Rect::from_bbox(page.rect()), 108.0)?.save(&scratch)?;
        let png = std::fs::read(&scratch).map_err(|e| e.to_string())?;
        let regions: Vec<Value> = cells
            .iter()
            .map(|c| object([("bbox", Value::from(c.bbox.to_vec())), ("kind", Value::from("unclassified")), ("text", Value::from(c.texts.join(" ")))]))
            .collect();
        pages.push(object([
            ("number", Value::from(page.page_no)),
            ("width", Value::from(page.width)),
            ("height", Value::from(page.height)),
            ("image", Value::from(base64(&png))),
            ("regions", Value::Array(regions)),
        ]));
    }
    let _ = std::fs::remove_file(&scratch);
    let payload = object([
        ("source", Value::from(doc.name())),
        ("sha256", Value::from(doc.sha256())),
        ("edition", Value::from(edition.key())),
        ("pages", Value::Array(pages)),
    ]);
    // Chữ trong PDF là dữ liệu, không bao giờ là HTML/Javascript chạy được.
    let data = crate::pyjson::dumps_ascii(&payload).replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    crate::pyfmt::write_text(output, &HTML.replace("__DATA__", &data)).map_err(|e| e.to_string())?;
    Ok(output.to_path_buf())
}

const HTML: &str = include_str!("template_editor.html");
