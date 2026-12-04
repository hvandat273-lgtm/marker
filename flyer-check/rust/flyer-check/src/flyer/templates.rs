//! Template toạ độ ô đã được người duyệt xác nhận (bản Rust của `flyer/templates.py`).

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use crate::editions::Edition;
use crate::geometry::BBox;
use crate::normalize::python_str;

/// Phần diện tích product cell bị non-product zone phủ mà vẫn coi là chạm mép.
pub const DEFAULT_OVERLAP_THRESHOLD: f64 = 0.10;

#[derive(Clone, Debug)]
pub struct TemplateSlot {
    pub bbox: BBox,
    pub slot_id: String,
    pub expected_list_keys: Vec<String>,
    pub expected_occurrences: i64,
    pub needs_review: bool,
}

impl TemplateSlot {
    fn plain(bbox: BBox) -> Self {
        TemplateSlot { bbox, slot_id: String::new(), expected_list_keys: Vec::new(), expected_occurrences: 1, needs_review: false }
    }
}

#[derive(Clone, Debug)]
pub struct NonProductZone {
    pub bbox: BBox,
    pub zone_id: String,
    pub kind: String,
    pub approved_by: String,
    pub approved_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct TemplatePage {
    pub product_cells: Vec<TemplateSlot>,
    pub non_product_zones: Vec<NonProductZone>,
    pub schema_version: i64,
    pub review_notes: Vec<String>,
}

impl TemplatePage {
    pub fn has_non_product_allowlist(&self) -> bool {
        self.schema_version >= 2
    }
}

fn py_float(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => crate::pystr::strip(s).parse().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn py_int(value: Option<&Value>, default: i64) -> Result<i64, String> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(false)) => Ok(default),
        Some(Value::Number(n)) if n.as_i64() == Some(0) => Ok(default),
        Some(Value::String(s)) if s.is_empty() => Ok(default),
        Some(Value::Number(n)) => Ok(n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0).trunc() as i64)),
        Some(Value::Bool(true)) => Ok(1),
        Some(Value::String(s)) => crate::pystr::strip(s).parse().map_err(|_| format!("invalid literal for int(): '{s}'")),
        Some(other) => Err(format!("int() không nhận {other}")),
    }
}

fn truthy_str(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(Value::Array(a)) if a.is_empty() => String::new(),
        Some(Value::Object(o)) if o.is_empty() => String::new(),
        Some(other) => python_str(other),
    }
}

fn bbox_of(raw: Option<&Value>, label: &str) -> Result<BBox, String> {
    let shown = raw.map(python_str).unwrap_or_else(|| "None".into());
    let Some(Value::Array(items)) = raw else { return Err(format!("{label} bbox không hợp lệ: {shown}")) };
    if items.len() != 4 {
        return Err(format!("{label} bbox không hợp lệ: {shown}"));
    }
    let mut out = [0.0; 4];
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = py_float(item).ok_or_else(|| format!("{label} bbox không hợp lệ: {shown}"))?;
    }
    if !out.iter().all(|v| v.is_finite()) || out[2] <= out[0] || out[3] <= out[1] {
        return Err(format!("{label} bbox rỗng/ngược: {shown}"));
    }
    Ok(out)
}

/// Phần diện tích của product cell bị vùng phi sản phẩm phủ lên.
fn overlap_ratio(slot: &BBox, zone: &BBox) -> f64 {
    let width = slot[2].min(zone[2]) - slot[0].max(zone[0]);
    let height = slot[3].min(zone[3]) - slot[1].max(zone[1]);
    if width <= 0.0 || height <= 0.0 {
        return 0.0;
    }
    let area = (slot[2] - slot[0]) * (slot[3] - slot[1]);
    if area > 0.0 { width * height / area } else { 0.0 }
}

fn percent(value: f64) -> String {
    format!("{:.0}%", value * 100.0)
}

/// Đọc schema v2 và tương thích format bbox phẳng schema v1.
pub fn load_template_page(
    path: Option<&Path>,
    edition: &Edition,
    page_no: i64,
    source_sha256: &str,
    page_size: Option<(f64, f64)>,
) -> Result<Option<TemplatePage>, String> {
    let Some(path) = path else { return Ok(None) };
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let payload: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let Value::Object(root) = &payload else { return Err("Template phải là JSON object".into()) };
    let bound_hash = truthy_str(root.get("source_sha256"));
    if !bound_hash.is_empty() && !source_sha256.is_empty() && bound_hash != source_sha256 {
        return Err("Template thuộc PDF khác: source_sha256 không khớp".into());
    }
    let schema_version = py_int(root.get("schema_version"), 1)?;
    let editions = root.get("editions").unwrap_or(&payload);
    let Value::Object(editions) = editions else { return Ok(None) };
    let Some(Value::Object(edition_payload)) = editions.get(&edition.key()).or_else(|| editions.get(&edition.name)) else {
        return Ok(None);
    };
    let pages = edition_payload.get("pages").cloned().unwrap_or_else(|| Value::Object(edition_payload.clone()));
    let Value::Object(pages) = pages else { return Ok(None) };
    let Some(raw_page) = pages.get(&page_no.to_string()) else { return Ok(None) };

    if let Value::Array(items) = raw_page {
        let cells = items.iter().map(|raw| bbox_of(Some(raw), "Template").map(TemplateSlot::plain)).collect::<Result<_, _>>()?;
        return Ok(Some(TemplatePage { product_cells: cells, schema_version: 1, ..Default::default() }));
    }
    let Value::Object(raw_page) = raw_page else { return Err(format!("Template page không hợp lệ: {}", python_str(raw_page))) };

    let empty = Vec::new();
    let mut slots = Vec::new();
    let product_cells = raw_page.get("product_cells").and_then(Value::as_array).unwrap_or(&empty);
    for (index, raw) in product_cells.iter().enumerate() {
        let index = index + 1;
        if raw.is_array() {
            slots.push(TemplateSlot::plain(bbox_of(Some(raw), "Product cell")?));
            continue;
        }
        let Value::Object(raw) = raw else { return Err(format!("Product cell không hợp lệ: {}", python_str(raw))) };
        let occurrences = py_int(raw.get("expected_occurrences"), 1)?;
        if occurrences < 1 {
            return Err("expected_occurrences phải >= 1".into());
        }
        let slot_id = truthy_str(raw.get("slot_id"));
        slots.push(TemplateSlot {
            bbox: bbox_of(raw.get("bbox"), "Product cell")?,
            slot_id: if slot_id.is_empty() { format!("p{page_no}-s{index:02}") } else { slot_id },
            expected_list_keys: raw.get("expected_list_keys").and_then(Value::as_array).map(|a| a.iter().map(python_str).collect()).unwrap_or_default(),
            expected_occurrences: occurrences,
            needs_review: false,
        });
    }

    let mut zones = Vec::new();
    let raw_zones = raw_page.get("non_product_zones").and_then(Value::as_array).unwrap_or(&empty);
    for (index, raw) in raw_zones.iter().enumerate() {
        let index = index + 1;
        let Value::Object(raw) = raw else { return Err(format!("Non-product zone không hợp lệ: {}", python_str(raw))) };
        let approved_by = crate::pystr::strip(&truthy_str(raw.get("approved_by"))).to_string();
        let approved_at = crate::pystr::strip(&truthy_str(raw.get("approved_at"))).to_string();
        if approved_by.is_empty() || approved_at.is_empty() {
            return Err("Non-product zone cần approved_by và approved_at".into());
        }
        if crate::pytime::fromisoformat(&approved_at.replace('Z', "+00:00")).is_none() {
            return Err("Non-product zone approved_at phải là ISO-8601".into());
        }
        let zone_id = truthy_str(raw.get("zone_id"));
        let kind = truthy_str(raw.get("kind"));
        zones.push(NonProductZone {
            bbox: bbox_of(raw.get("bbox"), "Non-product zone")?,
            zone_id: if zone_id.is_empty() { format!("p{page_no}-np{index:02}") } else { zone_id },
            kind: if kind.is_empty() { "other".into() } else { kind },
            approved_by,
            approved_at,
        });
    }
    if let Some((width, height)) = page_size {
        let regions = slots.iter().map(|s| s.bbox).chain(zones.iter().map(|z| z.bbox));
        for [x0, y0, x1, y1] in regions {
            if x0 < 0.0 || y0 < 0.0 || x1 > width || y1 > height {
                return Err(format!("Template p.{page_no}: bbox nằm ngoài trang"));
            }
        }
    }
    let slot_ids: Vec<&String> = slots.iter().map(|s| &s.slot_id).filter(|s| !s.is_empty()).collect();
    if slot_ids.len() != slot_ids.iter().collect::<BTreeSet<_>>().len() {
        return Err(format!("slot_id bị trùng ở trang {page_no}"));
    }
    let zone_ids: Vec<&String> = zones.iter().map(|z| &z.zone_id).collect();
    if zone_ids.len() != zone_ids.iter().collect::<BTreeSet<_>>().len() {
        return Err(format!("zone_id bị trùng ở trang {page_no}"));
    }

    let threshold = match root.get("non_product_overlap_threshold") {
        None => DEFAULT_OVERLAP_THRESHOLD,
        Some(value) => py_float(value).ok_or("non_product_overlap_threshold không hợp lệ")?,
    };
    if !(0.0..=1.0).contains(&threshold) {
        return Err("non_product_overlap_threshold phải nằm trong [0, 1]".into());
    }
    let mut notes = Vec::new();
    let mut checked = Vec::new();
    for mut slot in slots {
        let mut worst: (f64, Option<&NonProductZone>) = (0.0, None);
        for zone in &zones {
            let ratio = overlap_ratio(&slot.bbox, &zone.bbox);
            if worst.1.is_none() || ratio > worst.0 {
                worst = (ratio, Some(zone));
            }
        }
        if let (ratio, Some(zone)) = worst {
            if ratio > threshold {
                let name = if slot.slot_id.is_empty() { "(unnamed)" } else { &slot.slot_id };
                notes.push(format!(
                    "template p.{page_no}: product cell {name} chồng non-product zone {} {} (ngưỡng {}) — cần người duyệt xác định loại vùng",
                    zone.zone_id,
                    percent(ratio),
                    percent(threshold)
                ));
                slot.needs_review = true;
            }
        }
        checked.push(slot);
    }
    Ok(Some(TemplatePage { product_cells: checked, non_product_zones: zones, schema_version: schema_version.max(2), review_notes: notes }))
}
