//! Sửa ký tự theo font ngay khi nạp dữ liệu ODL — PLAN-odl-rust-flyer-check mục 2.1, tầng 1
//! (bản Rust của `odl/glyph_remap.py`).
//!
//! Họ font giá/ngày `iFont2PA-*`/`iFont2DA-*` (Type1 WinAnsi, không ToUnicode) đặt ký hiệu
//! vào mã của chữ ASCII: iFont2PA `o→¥ X→税込 e→%`; iFont2DA `j→土 a→日 d→火 (→8 !→1 =→0`.
//! Ký tự lạ còn lại trong các họ font này được báo `unresolved`.

use serde_json::Value;

use super::document::{OdlChunk, OdlDocument};
use crate::pyvalue::object;

pub const VERSION: &str = "2026-09-19.1";

pub type Table = Vec<(String, Vec<(char, String)>)>;

pub fn default_table() -> Table {
    vec![
        ("iFont2PA".into(), vec![('o', "¥".into()), ('X', "税込".into()), ('e', "%".into())]),
        (
            "iFont2DA".into(),
            vec![
                ('j', "土".into()),
                ('a', "日".into()),
                ('d', "火".into()),
                ('(', "8".into()),
                ('!', "1".into()),
                ('=', "0".into()),
            ],
        ),
    ]
}

const PASSTHROUGH: &str = "0123456789,./:-+ ";

#[derive(Clone, Debug, Default)]
pub struct RemapReport {
    pub version: String,
    /// Số chunk đã sửa theo từng họ font (thứ tự xuất hiện lần đầu, như dict Python).
    pub remapped: Vec<(String, i64)>,
    /// (trang, font, text gốc) còn ký tự lạ trong họ font đã đăng ký.
    pub unresolved: Vec<(usize, String, String)>,
}

impl RemapReport {
    pub fn as_dict(&self) -> Value {
        let remapped: serde_json::Map<String, Value> = self.remapped.iter().map(|(k, v)| (k.clone(), Value::from(*v))).collect();
        let unresolved: Vec<Value> = self
            .unresolved
            .iter()
            .take(50)
            .map(|(page, font, text)| Value::from(vec![Value::from(*page), Value::from(font.clone()), Value::from(text.clone())]))
            .collect();
        object([
            ("version", Value::from(self.version.clone())),
            ("remapped", Value::Object(remapped)),
            ("unresolved", Value::from(unresolved)),
        ])
    }
}

/// Bảng hiện hành: `FLYER_CHECK_GLYPH_REMAP` (JSON có `version`, `fonts`) hoặc mặc định.
pub fn table() -> Result<(String, Table), String> {
    let override_path = std::env::var("FLYER_CHECK_GLYPH_REMAP").unwrap_or_default();
    if override_path.is_empty() {
        return Ok((VERSION.to_string(), default_table()));
    }
    let payload: Value =
        serde_json::from_str(&std::fs::read_to_string(&override_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let version = payload.get("version").and_then(Value::as_str).unwrap_or("").to_string();
    let Some(fonts) = payload.get("fonts").and_then(Value::as_object) else {
        return Err("Bảng glyph cần 'version' và 'fonts'".into());
    };
    if version.is_empty() {
        return Err("Bảng glyph cần 'version' và 'fonts'".into());
    }
    let mut out = Table::new();
    for (family, mapping) in fonts {
        let mut pairs = Vec::new();
        for (from, to) in mapping.as_object().into_iter().flatten() {
            if let (Some(ch), Some(to)) = (from.chars().next(), to.as_str()) {
                pairs.push((ch, to.to_string()));
            }
        }
        out.push((family.clone(), pairs));
    }
    Ok((version, out))
}

pub fn font_family<'a>(font: &str, families: &'a Table) -> Option<&'a (String, Vec<(char, String)>)> {
    let name = font.split_once('+').map(|(_, rest)| rest).unwrap_or(font);
    families.iter().find(|(family, _)| name.starts_with(family.as_str()))
}

/// Sửa text của chunk tại chỗ. Trả (đã sửa, còn ký tự lạ).
pub fn remap_chunk(chunk: &mut OdlChunk, mapping: &[(char, String)]) -> (bool, bool) {
    let boxes = chunk.char_boxes();
    let mut text = String::new();
    let mut ends: Vec<f64> = boxes.first().map(|b| vec![b.0]).unwrap_or_default();
    let mut changed = false;
    let mut unknown = false;
    for (index, ch) in chunk.text.chars().enumerate() {
        let replacement = match mapping.iter().find(|(from, _)| *from == ch) {
            Some((_, to)) => {
                changed = true;
                to.clone()
            }
            None => {
                if !PASSTHROUGH.contains(ch) && !('０'..='９').contains(&ch) {
                    unknown = true;
                }
                ch.to_string()
            }
        };
        let (x0, x1) = boxes.get(index).copied().unwrap_or((chunk.bbox[0], chunk.bbox[2]));
        let count = replacement.chars().count();
        let step = (x1 - x0) / count as f64;
        for offset in 0..count {
            ends.push(x0 + step * (offset as f64 + 1.0));
        }
        text.push_str(&replacement);
    }
    if changed {
        chunk.text = text;
        chunk.symbol_ends = ends;
    }
    (changed, unknown)
}

/// Sửa mọi chunk thuộc họ font đã đăng ký trong tài liệu.
pub fn apply(document: &mut OdlDocument) -> Result<RemapReport, String> {
    let (version, families) = table()?;
    let mut report = RemapReport { version: version.clone(), ..Default::default() };
    for page in &mut document.pages {
        for chunk in &mut page.chunks {
            let Some((family, mapping)) = font_family(&chunk.font, &families) else { continue };
            let original = chunk.text.clone();
            let (changed, unknown) = remap_chunk(chunk, mapping);
            if changed {
                chunk.glyph_remap = format!("{family}@{version}");
                match report.remapped.iter_mut().find(|(name, _)| name == family) {
                    Some(entry) => entry.1 += 1,
                    None => report.remapped.push((family.clone(), 1)),
                }
            }
            if unknown {
                report.unresolved.push((page.number, chunk.font.clone(), original));
            }
        }
    }
    Ok(report)
}
