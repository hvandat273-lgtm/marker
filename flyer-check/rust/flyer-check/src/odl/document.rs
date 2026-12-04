//! Mô hình trang từ JSON của ODL (bản Rust của `odl/document.py`).
//!
//! JSON của ODL dùng hệ toạ độ PDF (gốc dưới-trái, chưa xoay). Nghiệp vụ tờ rơi làm
//! việc ở hệ của trang hiển thị: gốc trên-trái của CropBox, trục y đi xuống. Mọi toạ độ
//! ở đây đã được đổi sang hệ đó khi nạp.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::geometry::BBox;

#[derive(Debug)]
pub struct OdlSchemaError(pub String);

impl std::fmt::Display for OdlSchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OdlSchemaError {}

type Result<T> = std::result::Result<T, OdlSchemaError>;

fn err<T>(message: impl Into<String>) -> Result<T> {
    Err(OdlSchemaError(message.into()))
}

/// Số trang hợp lệ: số nguyên trong [1, count] (như `type(value) is int`).
fn page_number(value: &Value, count: usize) -> Result<usize> {
    match value.as_i64() {
        Some(number) if value.is_i64() || value.is_u64() => {
            if number >= 1 && (number as usize) <= count {
                return Ok(number as usize);
            }
        }
        _ => {}
    }
    err(format!("Invalid ODL page reference: {}, count={count}", python_repr(value)))
}

fn python_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(text) => format!("'{text}'"),
        other => other.to_string(),
    }
}

fn float_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => crate::pystr::strip(text).parse::<f64>().ok(),
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn box_values(raw: &Value) -> Result<[f64; 4]> {
    let Some(items) = raw.as_array().filter(|items| items.len() == 4) else {
        return err("ODL box must have four coordinates");
    };
    let mut out = [0.0; 4];
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = float_of(item).ok_or_else(|| OdlSchemaError("Invalid ODL box coordinates".into()))?;
    }
    if !(out[0] + out[1] + out[2] + out[3]).is_finite() {
        return err("Non-finite ODL box coordinates");
    }
    Ok(out)
}

/// Đổi toạ độ PDF sang hệ trên-trái của CropBox.
#[derive(Clone, Copy, Debug)]
pub struct PageSpace {
    pub x0: f64,
    pub y1: f64,
    pub width: f64,
    pub height: f64,
}

impl PageSpace {
    pub fn point(&self, x: f64, y: f64) -> (f64, f64) {
        (x - self.x0, self.y1 - y)
    }

    fn box_of_loose(&self, raw: Option<&[Loose]>) -> Result<BBox> {
        let Some(items) = raw.filter(|items| items.len() == 4) else {
            return err("ODL box must have four coordinates");
        };
        let mut out = [0.0; 4];
        for (slot, item) in out.iter_mut().zip(items) {
            *slot = item.0.ok_or_else(|| OdlSchemaError("Invalid ODL box coordinates".into()))?;
        }
        if !(out[0] + out[1] + out[2] + out[3]).is_finite() {
            return err("Non-finite ODL box coordinates");
        }
        let [left, bottom, right, top] = out;
        Ok([left - self.x0, self.y1 - top, right - self.x0, self.y1 - bottom])
    }

    pub fn box_of(&self, raw: &Value) -> Result<BBox> {
        let [left, bottom, right, top] = box_values(raw)?;
        Ok([left - self.x0, self.y1 - top, right - self.x0, self.y1 - bottom])
    }
}

#[derive(Clone, Debug)]
pub struct OdlChunk {
    pub page: usize,
    pub text: String,
    pub font: String,
    pub size: f64,
    pub bbox: BBox,
    /// Mép trái rồi mép phải của từng ký tự (toạ độ x của trang).
    pub symbol_ends: Vec<f64>,
    pub element_id: Option<i64>,
    pub line_index: i64,
    pub chunk_index: i64,
    /// (toán tử, vị trí ký tự) trong content stream; None với chunk ODL tự chèn.
    pub stream: Option<(i64, i64)>,
    pub stream_xobject: Option<String>,
    pub header_footer: bool,
    /// Text đúng như ODL xuất, trước khi sửa glyph theo font.
    pub raw_text: String,
    /// "<họ font>@<version bảng>" khi text đã được sửa theo `glyph_remap`.
    pub glyph_remap: String,
}

impl OdlChunk {
    pub fn text_len(&self) -> usize {
        self.text.chars().count()
    }

    /// (x0, x1) của từng ký tự; chia đều bbox khi thiếu symbol ends.
    pub fn char_boxes(&self) -> Vec<(f64, f64)> {
        let length = self.text_len();
        let ends = &self.symbol_ends;
        if ends.len() == length + 1 {
            return (0..length).map(|index| (ends[index], ends[index + 1])).collect();
        }
        if length == 0 {
            return Vec::new();
        }
        let step = (self.bbox[2] - self.bbox[0]) / length as f64;
        (0..length)
            .map(|index| (self.bbox[0] + index as f64 * step, self.bbox[0] + (index as f64 + 1.0) * step))
            .collect()
    }
}

/// Bản sao in đè của một glyph có độ rộng dưới tỉ lệ này so với glyph trước nó.
pub const OVERPRINT_WIDTH_RATIO: f64 = 0.05;

/// Bỏ glyph bị in đè để làm chữ đậm: cùng ký tự, độ rộng ~0, ngay sau glyph gốc.
pub fn drop_overprinted_glyphs(chunk: &mut OdlChunk) -> bool {
    let chars: Vec<char> = chunk.text.chars().collect();
    let boxes = chunk.char_boxes();
    if boxes.len() != chars.len() || chars.len() < 2 {
        return false;
    }
    let mut keep = vec![0usize];
    for index in 1..chars.len() {
        let previous = *keep.last().unwrap();
        let width = boxes[index].1 - boxes[index].0;
        let previous_width = boxes[previous].1 - boxes[previous].0;
        if chars[index] == chars[previous] && previous_width > 0.0 && width <= previous_width * OVERPRINT_WIDTH_RATIO {
            continue;
        }
        keep.push(index);
    }
    if keep.len() == chars.len() {
        return false;
    }
    chunk.text = keep.iter().map(|&index| chars[index]).collect();
    let mut ends = vec![boxes[keep[0]].0];
    ends.extend(keep.iter().map(|&index| boxes[index].1));
    chunk.symbol_ends = ends;
    true
}

#[derive(Clone, Debug)]
pub struct OdlPath {
    pub page: usize,
    pub bbox: BBox,
    pub fill: Option<[f64; 3]>,
    pub stroke: Option<[f64; 3]>,
    pub width: f64,
    /// Toán tử ("l", "c", "re") và các điểm đã đổi sang hệ trên-trái.
    pub segments: Vec<(String, Vec<f64>)>,
}

#[derive(Clone, Debug)]
pub struct OdlElement {
    pub kind: String,
    pub page: usize,
    pub bbox: BBox,
    pub element_id: Option<i64>,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct OdlPage {
    pub number: usize,
    pub width: f64,
    pub height: f64,
    pub rotation: i64,
    pub space: PageSpace,
    pub chunks: Vec<OdlChunk>,
    pub paths: Vec<OdlPath>,
    pub elements: Vec<OdlElement>,
    pub image: Option<PathBuf>,
}

impl OdlPage {
    pub fn image_boxes(&self) -> Vec<BBox> {
        self.elements.iter().filter(|element| element.kind == "image").map(|element| element.bbox).collect()
    }
}

#[derive(Clone, Debug)]
pub struct OdlDocument {
    pub path: String,
    pub sha256: String,
    pub pages: Vec<OdlPage>,
    pub render_dpi: Option<f64>,
}

impl OdlDocument {
    pub fn page(&self, number: i64) -> Result<&OdlPage> {
        let index = page_number(&Value::from(number), self.pages.len())?;
        Ok(&self.pages[index - 1])
    }
}

#[derive(Deserialize)]
struct RawPayload<K> {
    #[serde(rename = "number of pages", default)]
    number_of_pages: Value,
    #[serde(default)]
    pages: Value,
    #[serde(rename = "text chunks", default)]
    text_chunks: Vec<RawChunk>,
    #[serde(rename = "vector paths", default)]
    vector_paths: Vec<RawPath>,
    #[serde(default)]
    kids: K,
}

/// Cây phần tử ngữ nghĩa bị bỏ qua khi chỉ cần hình học trang (List).
#[derive(Default, Deserialize)]
struct Skipped(#[serde(default)] serde::de::IgnoredAny);

trait Kids {
    fn value(&self) -> Option<&Value>;
}

impl Kids for Value {
    fn value(&self) -> Option<&Value> {
        Some(self)
    }
}

impl Kids for Skipped {
    fn value(&self) -> Option<&Value> {
        None
    }
}

/// Số "mềm" như `float()` của Python: số, chuỗi số hoặc bool; còn lại là None.
struct Loose(Option<f64>);

impl<'de> Deserialize<'de> for Loose {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Loose;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("số")
            }
            fn visit_f64<E>(self, v: f64) -> std::result::Result<Loose, E> {
                Ok(Loose(Some(v)))
            }
            fn visit_i64<E>(self, v: i64) -> std::result::Result<Loose, E> {
                Ok(Loose(Some(v as f64)))
            }
            fn visit_u64<E>(self, v: u64) -> std::result::Result<Loose, E> {
                Ok(Loose(Some(v as f64)))
            }
            fn visit_bool<E>(self, v: bool) -> std::result::Result<Loose, E> {
                Ok(Loose(Some(if v { 1.0 } else { 0.0 })))
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Loose, E> {
                Ok(Loose(crate::pystr::strip(v).parse().ok()))
            }
            fn visit_unit<E>(self) -> std::result::Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Loose, A::Error> {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(Loose(None))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> std::result::Result<Loose, A::Error> {
                while map.next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?.is_some() {}
                Ok(Loose(None))
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// Một đoạn path `["l", x0, y0, x1, y1]`: toán tử rồi các toạ độ.
struct RawSegment {
    operator: String,
    values: Vec<f64>,
}

impl<'de> Deserialize<'de> for RawSegment {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = RawSegment;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("đoạn path")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<RawSegment, A::Error> {
                let operator = match seq.next_element::<Value>()? {
                    Some(Value::String(op)) => op,
                    _ => String::new(),
                };
                let mut values = Vec::with_capacity(seq.size_hint().unwrap_or(4));
                while let Some(Loose(value)) = seq.next_element::<Loose>()? {
                    if let Some(v) = value {
                        values.push(v);
                    }
                }
                Ok(RawSegment { operator, values })
            }
        }
        deserializer.deserialize_seq(V)
    }
}

/// Một text chunk của ODL; trường kiểu `Value` giữ ngữ nghĩa ép kiểu mềm của bản Python.
#[derive(Deserialize)]
struct RawChunk {
    #[serde(rename = "page number", default)]
    page_number: Value,
    #[serde(rename = "bounding box", default)]
    bounding_box: Option<Vec<Loose>>,
    #[serde(default)]
    content: Value,
    #[serde(default)]
    font: Value,
    #[serde(rename = "font size", default)]
    font_size: Value,
    #[serde(rename = "symbol ends", default)]
    symbol_ends: Option<Vec<Loose>>,
    #[serde(rename = "element id", default)]
    element_id: Value,
    #[serde(rename = "line index", default)]
    line_index: Value,
    #[serde(rename = "chunk index", default)]
    chunk_index: Value,
    #[serde(rename = "stream index", default)]
    stream_index: Option<Vec<Value>>,
    #[serde(rename = "stream xobject", default)]
    stream_xobject: Value,
    #[serde(rename = "header or footer", default)]
    header_or_footer: Value,
}

fn int_value(value: &Value) -> i64 {
    match value {
        Value::Number(n) => n.as_i64().unwrap_or(n.as_f64().unwrap_or(0.0) as i64),
        Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn str_value(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::String(s) => s.clone(),
        other => crate::normalize::python_str(other),
    }
}

#[derive(Deserialize)]
struct RawPath {
    #[serde(rename = "page number", default)]
    page_number: Value,
    #[serde(rename = "bounding box", default)]
    bounding_box: Value,
    #[serde(rename = "fill color", default)]
    fill_color: Option<Vec<f64>>,
    #[serde(rename = "stroke color", default)]
    stroke_color: Option<Vec<f64>>,
    #[serde(rename = "line width", default)]
    line_width: Option<f64>,
    #[serde(default)]
    segments: Vec<RawSegment>,
}

fn color(values: &Option<Vec<f64>>) -> Option<[f64; 3]> {
    match values {
        Some(v) if !v.is_empty() => Some([v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0), v.get(2).copied().unwrap_or(0.0)]),
        _ => None,
    }
}

fn int_field(map: &serde_json::Map<String, Value>, name: &str) -> i64 {
    match map.get(name) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(n.as_f64().unwrap_or(0.0) as i64),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn str_field(map: &serde_json::Map<String, Value>, name: &str) -> String {
    match map.get(name) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(false)) => String::new(),
        Some(other) => crate::normalize::python_str(other),
    }
}

fn walk_elements<'a>(node: &'a Value, out: &mut Vec<&'a serde_json::Map<String, Value>>) {
    match node {
        Value::Object(map) => {
            if map.contains_key("type") && map.contains_key("bounding box") && map.contains_key("page number") {
                out.push(map);
            }
            for (key, value) in map {
                if key == "text chunks" || key == "vector paths" || key == "pages" {
                    continue;
                }
                walk_elements(value, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk_elements(item, out);
            }
        }
        _ => {}
    }
}

pub fn load_document(
    json_path: &Path,
    source_path: &str,
    sha256: &str,
    pages_dir: Option<&Path>,
    render_dpi: Option<f64>,
) -> std::result::Result<OdlDocument, Box<dyn std::error::Error>> {
    let raw = std::fs::read(json_path)?;
    let payload: RawPayload<Value> = serde_json::from_slice(&raw)?;
    Ok(build_document(payload, source_path, sha256, pages_dir, render_dpi)?)
}

pub fn load_document_value(
    payload: Value,
    source_path: &str,
    sha256: &str,
    pages_dir: Option<&Path>,
    render_dpi: Option<f64>,
) -> std::result::Result<OdlDocument, Box<dyn std::error::Error>> {
    let payload: RawPayload<Value> = serde_json::from_value(payload)?;
    Ok(build_document(payload, source_path, sha256, pages_dir, render_dpi)?)
}

/// Như `load_document` nhưng bỏ cây phần tử ngữ nghĩa — đủ cho List, nạp nhanh hơn.
pub fn load_document_geometry(
    json_path: &Path,
    source_path: &str,
    sha256: &str,
) -> std::result::Result<OdlDocument, Box<dyn std::error::Error>> {
    let raw = std::fs::read(json_path)?;
    let payload: RawPayload<Skipped> = serde_json::from_slice(&raw)?;
    Ok(build_document(payload, source_path, sha256, None, None)?)
}

fn build_document<K: Kids>(
    payload: RawPayload<K>,
    source_path: &str,
    sha256: &str,
    pages_dir: Option<&Path>,
    render_dpi: Option<f64>,
) -> Result<OdlDocument> {
    let raw_pages = match &payload.pages {
        Value::Array(items) if !items.is_empty() => items,
        _ => return err("JSON ODL thiếu khối 'pages' (cần --export-text-chunks/--export-vector-paths)"),
    };
    let declared = match &payload.number_of_pages {
        Value::Number(n) => n.as_i64().unwrap_or(0),
        _ => 0,
    };
    if declared != raw_pages.len() as i64 {
        return err(format!("ODL báo {declared} trang nhưng khối 'pages' có {}", raw_pages.len()));
    }
    let count = raw_pages.len();
    let mut pages: Vec<OdlPage> = Vec::new();
    for raw in raw_pages {
        let Value::Object(raw) = raw else { return err("Trang ODL không hợp lệ") };
        let number = page_number(raw.get("page number").unwrap_or(&Value::Null), count)?;
        let rotation = int_field(raw, "rotation").rem_euclid(360);
        if rotation != 0 {
            return err(format!("Trang {number} xoay {rotation}°: chưa hỗ trợ trang xoay"));
        }
        let crop = box_values(raw.get("crop box").unwrap_or(&Value::Null))?;
        let (width, height) = (crop[2] - crop[0], crop[3] - crop[1]);
        if width <= 0.0 || height <= 0.0 {
            return err(format!("Invalid CropBox dimensions on page {number}"));
        }
        let image = pages_dir
            .map(|dir| dir.join(format!("page-{number:04}.png")))
            .filter(|path| path.is_file());
        pages.push(OdlPage {
            number,
            width,
            height,
            rotation,
            space: PageSpace { x0: crop[0], y1: crop[3], width, height },
            chunks: Vec::new(),
            paths: Vec::new(),
            elements: Vec::new(),
            image,
        });
    }
    if pages.iter().enumerate().any(|(index, page)| page.number != index + 1) {
        return err("Khối 'pages' không liên tục từ trang 1");
    }

    for raw in &payload.text_chunks {
        let index = page_number(&raw.page_number, count)? - 1;
        let space = pages[index].space;
        let stream = raw.stream_index.as_ref().and_then(|items| Some((items.first()?.as_i64()?, items.get(1)?.as_i64()?)));
        let symbol_ends = raw.symbol_ends.as_ref().map(|items| items.iter().filter_map(|v| v.0).map(|x| x - space.x0).collect()).unwrap_or_default();
        let text = str_value(&raw.content);
        let mut chunk = OdlChunk {
            page: index + 1,
            raw_text: text.clone(),
            text,
            font: str_value(&raw.font),
            size: float_of(&raw.font_size).unwrap_or(0.0),
            bbox: space.box_of_loose(raw.bounding_box.as_deref())?,
            symbol_ends,
            element_id: raw.element_id.as_i64(),
            line_index: int_value(&raw.line_index),
            chunk_index: int_value(&raw.chunk_index),
            stream,
            stream_xobject: raw.stream_xobject.as_str().map(str::to_string),
            header_footer: raw.header_or_footer.as_bool().unwrap_or(false),
            glyph_remap: String::new(),
        };
        drop_overprinted_glyphs(&mut chunk);
        pages[index].chunks.push(chunk);
    }

    for raw in &payload.vector_paths {
        let index = page_number(&raw.page_number, count)? - 1;
        let space = pages[index].space;
        let mut segments = Vec::with_capacity(raw.segments.len());
        for segment in &raw.segments {
            let operator = segment.operator.clone();
            let values = &segment.values;
            let mut points = Vec::with_capacity(values.len());
            let mut i = 0;
            while i + 1 < values.len() {
                let (x, y) = space.point(values[i], values[i + 1]);
                points.push(x);
                points.push(y);
                i += 2;
            }
            segments.push((operator, points));
        }
        pages[index].paths.push(OdlPath {
            page: index + 1,
            bbox: space.box_of(&raw.bounding_box)?,
            fill: color(&raw.fill_color),
            stroke: color(&raw.stroke_color),
            width: raw.line_width.unwrap_or(0.0),
            segments,
        });
    }

    let mut nodes = Vec::new();
    if let Some(kids) = payload.kids.value() {
        walk_elements(kids, &mut nodes);
    }
    for node in nodes {
        let index = page_number(node.get("page number").unwrap_or(&Value::Null), count)? - 1;
        let space = pages[index].space;
        pages[index].elements.push(OdlElement {
            kind: str_field(node, "type"),
            page: index + 1,
            bbox: space.box_of(node.get("bounding box").unwrap_or(&Value::Null))?,
            element_id: node.get("id").and_then(Value::as_i64),
            content: str_field(node, "content"),
        });
    }
    Ok(OdlDocument { path: source_path.to_string(), sha256: sha256.to_string(), pages, render_dpi })
}
