//! Stage 5a — dựng ô sản phẩm (bản Rust của `flyer/cells.py`).
//!
//! Thứ tự ưu tiên: template đã duyệt → khung vector → phần tử ODL (ứng viên).

use std::cmp::Ordering;

use serde_json::Value;

use super::parse::{ProofDocument, ProofPage, Word};
use super::render::page_drawings;
use super::templates::TemplatePage;
use crate::geometry::{BBox, Rect};
use crate::models::FlyerCell;
use crate::pymath::round_to;

const MIN_SIDE_RATIO: f64 = 0.04;
const MAX_SIDE_RATIO: f64 = 0.6;
const DEDUPE_TOL: f64 = 2.0;

pub fn cmp_f64(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

fn rect_area(b: &BBox) -> f64 {
    (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0)
}

fn dedupe(boxes: Vec<BBox>) -> Vec<BBox> {
    let mut sorted = boxes;
    sorted.sort_by(|a, b| cmp_f64(rect_area(b), rect_area(a)));
    let mut out: Vec<BBox> = Vec::new();
    for b in sorted {
        if out.iter().any(|kept| (0..4).all(|i| (b[i] - kept[i]).abs() <= DEDUPE_TOL)) {
            continue;
        }
        out.push(b);
    }
    out
}

/// Dựng ô từ khung vector của chính trang, kẹp vào trang.
pub fn cells_from_vector(doc: &ProofDocument, page: &ProofPage) -> Result<Vec<FlyerCell>, String> {
    let page_rect = Rect::new(0.0, 0.0, page.width, page.height);
    let (min_w, min_h) = (page.width * MIN_SIDE_RATIO, page.height * MIN_SIDE_RATIO);
    let (max_w, max_h) = (page.width * MAX_SIDE_RATIO, page.height * MAX_SIDE_RATIO);
    let mut boxes = Vec::new();
    for drawing in page_drawings(&doc.odl, page.page_no)? {
        let rect = drawing.rect;
        if !(min_w <= rect.width() && rect.width() <= max_w && min_h <= rect.height() && rect.height() <= max_h) {
            continue;
        }
        let clipped = rect & page_rect;
        if clipped.is_empty() || clipped.width() < min_w || clipped.height() < min_h {
            continue;
        }
        boxes.push(clipped.bbox());
    }
    Ok(dedupe(boxes).into_iter().map(|b| FlyerCell::new(page.page_no, b, "vector")).collect())
}

/// Dựng ô từ toạ độ template đã duyệt.
pub fn cells_from_template(page: &ProofPage, template: &TemplatePage) -> Vec<FlyerCell> {
    template
        .product_cells
        .iter()
        .map(|slot| {
            let mut cell = FlyerCell::new(page.page_no, slot.bbox, "template");
            cell.slot_id = slot.slot_id.clone();
            cell.expected_list_keys = slot.expected_list_keys.clone();
            cell.expected_occurrences = slot.expected_occurrences;
            cell.verified_product_zone = !slot.slot_id.is_empty() && !slot.needs_review;
            cell.geometry_review = slot.needs_review;
            cell
        })
        .collect()
}

// --- ô từ phần tử ngữ nghĩa ODL (`--cell-source odl`) -----------------------------------

const ODL_MAX_AREA_RATIO: f64 = 0.12;
const ODL_MIN_IMAGE_RATIO: f64 = 0.0015;
const ODL_MAX_CELL_RATIO: f64 = 0.05;
const ODL_TEXT_ATTACH: f64 = 26.0;

/// Một phần tử ngữ nghĩa ODL, toạ độ đã đổi về hệ trên-trái.
#[derive(Clone, Debug)]
pub struct SemanticElement {
    pub kind: String,
    pub page: i64,
    pub bbox: BBox,
    pub content: String,
}

impl SemanticElement {
    fn area(&self) -> f64 {
        rect_area(&self.bbox)
    }
}

fn walk<'a>(node: &'a Value, out: &mut Vec<&'a serde_json::Map<String, Value>>) {
    match node {
        Value::Object(map) => {
            if map.contains_key("type") && map.contains_key("bounding box") {
                out.push(map);
            }
            for value in map.values() {
                walk(value, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
        _ => {}
    }
}

/// Toàn bộ phần tử của JSON ODL (`odl_json.load_elements`), bỏ trùng theo (trang, id, loại, bbox).
pub fn load_elements(doc: &ProofDocument) -> Result<Vec<SemanticElement>, String> {
    let payload: Value = serde_json::from_slice(&std::fs::read(&doc.odl_json_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut nodes = Vec::new();
    walk(&payload, &mut nodes);
    let mut seen: Vec<(i64, String, String, String)> = Vec::new();
    let mut out = Vec::new();
    for node in nodes {
        let Some(page) = node.get("page number").and_then(Value::as_i64) else { continue };
        let Some(Value::Array(raw)) = node.get("bounding box") else { continue };
        if raw.len() != 4 {
            continue;
        }
        let Ok(odl_page) = doc.odl.page(page) else { continue };
        let key = (page, node.get("id").map(Value::to_string).unwrap_or_default(), node.get("type").map(Value::to_string).unwrap_or_default(), Value::from(raw.clone()).to_string());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(SemanticElement {
            kind: node.get("type").map(crate::normalize::python_str).unwrap_or_default(),
            page,
            bbox: odl_page.space.box_of(&Value::from(raw.clone())).map_err(|e| e.to_string())?,
            content: match node.get("content") {
                Some(Value::String(s)) => s.clone(),
                None | Some(Value::Null) => String::new(),
                Some(other) => crate::normalize::python_str(other),
            },
        });
    }
    Ok(out)
}

fn rect_distance(a: &Rect, b: &Rect) -> f64 {
    let dx = (a.x0 - b.x1).max(b.x0 - a.x1).max(0.0);
    let dy = (a.y0 - b.y1).max(b.y0 - a.y1).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// Dựng ô sản phẩm từ phần tử ngữ nghĩa của ODL — gieo mầm từ ảnh (mỗi ảnh một mầm).
pub fn cells_from_odl(elements: &[SemanticElement], page: &ProofPage) -> Vec<FlyerCell> {
    let page_area = (page.width * page.height).max(1.0);
    let elements: Vec<&SemanticElement> = elements.iter().filter(|e| e.page == page.page_no && e.area() > 0.0).collect();
    let seeds: Vec<&SemanticElement> = elements
        .iter()
        .copied()
        .filter(|e| e.kind == "image" && (ODL_MIN_IMAGE_RATIO..=ODL_MAX_AREA_RATIO).contains(&(e.area() / page_area)))
        .collect();
    if seeds.is_empty() {
        return Vec::new();
    }
    let boxes: Vec<Rect> = seeds.iter().map(|e| Rect::from_bbox(e.bbox)).collect();
    let mut texts: Vec<Vec<&SemanticElement>> = vec![Vec::new(); seeds.len()];
    for element in &elements {
        if element.content.is_empty() || element.area() / page_area > ODL_MAX_AREA_RATIO {
            continue;
        }
        let rect = Rect::from_bbox(element.bbox);
        let (mut best, mut best_distance) = (None, ODL_TEXT_ATTACH);
        for (position, b) in boxes.iter().enumerate() {
            let distance = rect_distance(b, &rect);
            if distance <= best_distance {
                best = Some(position);
                best_distance = distance;
            }
        }
        if let Some(best) = best {
            texts[best].push(element);
        }
    }
    let page_rect = Rect::new(0.0, 0.0, page.width, page.height);
    let mut cells = Vec::new();
    for (position, members) in texts.iter().enumerate() {
        if members.is_empty() {
            continue;
        }
        let mut b = boxes[position];
        for element in members {
            b = b | Rect::from_bbox(element.bbox);
        }
        b = b & page_rect;
        if b.is_empty() || b.get_area() / page_area > ODL_MAX_CELL_RATIO {
            continue;
        }
        let mut types: Vec<(String, i64)> = vec![("image".into(), 1)];
        for element in members {
            match types.iter_mut().find(|(k, _)| *k == element.kind) {
                Some(entry) => entry.1 += 1,
                None => types.push((element.kind.clone(), 1)),
            }
        }
        let mut cell = FlyerCell::new(page.page_no, b.bbox(), "odl");
        cell.texts = members.iter().filter(|e| !e.content.is_empty()).map(|e| e.content.clone()).collect();
        cell.has_image = true;
        cell.image_boxes = vec![seeds[position].bbox];
        cell.element_types = types;
        cells.push(cell);
    }
    cells.sort_by(|a, b| cmp_f64(round_to(a.bbox[1], 1), round_to(b.bbox[1], 1)).then(cmp_f64(a.bbox[0], b.bbox[0])));
    cells
}

pub fn center_in(b: &BBox, container: &BBox) -> bool {
    let cx = (b[0] + b[2]) / 2.0;
    let cy = (b[1] + b[3]) / 2.0;
    container[0] <= cx && cx <= container[2] && container[1] <= cy && cy <= container[3]
}

/// Dựng lại dòng PDF thật, chỉ bỏ bản in chồng trùng vị trí.
fn content_lines(words: &[&Word]) -> Vec<String> {
    let mut unique: Vec<&Word> = Vec::new();
    let mut by_text: Vec<(&str, Vec<BBox>)> = Vec::new();
    for word in words {
        let entry = match by_text.iter().position(|(t, _)| *t == word.text) {
            Some(i) => &mut by_text[i].1,
            None => {
                by_text.push((&word.text, Vec::new()));
                &mut by_text.last_mut().unwrap().1
            }
        };
        if entry.iter().any(|b| word.bbox.iter().zip(b).all(|(a, b)| (a - b).abs() <= 0.5)) {
            continue;
        }
        entry.push(word.bbox);
        unique.push(word);
    }
    let mut lines: Vec<((i64, i64, i64), Vec<&Word>)> = Vec::new();
    for (index, word) in unique.iter().enumerate() {
        let key = if word.block_no >= 0 && word.line_no >= 0 { (0, word.block_no, word.line_no) } else { (1, index as i64, 0) };
        match lines.iter_mut().find(|(k, _)| *k == key) {
            Some((_, line)) => line.push(word),
            None => lines.push((key, vec![word])),
        }
    }
    let min_of = |line: &[&Word], i: usize| line.iter().map(|w| w.bbox[i]).fold(f64::INFINITY, f64::min);
    let mut ordered: Vec<Vec<&Word>> = lines.into_iter().map(|(_, l)| l).collect();
    ordered.sort_by(|a, b| cmp_f64(min_of(a, 1), min_of(b, 1)).then(cmp_f64(min_of(a, 0), min_of(b, 0))));
    ordered
        .into_iter()
        .map(|mut line| {
            line.sort_by(|a, b| a.word_no.cmp(&b.word_no).then(cmp_f64(a.bbox[0], b.bbox[0])));
            line.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
        })
        .collect()
}

/// Gắn text và ảnh vào ô vector/template bằng tâm bbox.
fn fill_content(cells: &mut [FlyerCell], page: &ProofPage) {
    for cell in cells {
        let mut words: Vec<&Word> = page.words.iter().filter(|w| center_in(&w.bbox, &cell.bbox)).collect();
        words.sort_by(|a, b| cmp_f64(round_to(a.bbox[1], 1), round_to(b.bbox[1], 1)).then(cmp_f64(a.bbox[0], b.bbox[0])));
        let images: Vec<BBox> = page.image_boxes.iter().copied().filter(|b| center_in(b, &cell.bbox)).collect();
        cell.texts = content_lines(&words);
        cell.has_image = !images.is_empty();
        cell.element_types = vec![("word".into(), words.len() as i64), ("image".into(), images.len() as i64)];
        cell.image_boxes = images;
    }
}

/// Giữ nội dung nằm ngoài mọi ô đã biết làm ứng viên cần review.
pub fn uncovered_content_cells(page: &ProofPage, cells: &[FlyerCell], template_page: Option<&TemplatePage>) -> Vec<FlyerCell> {
    let mut boxes: Vec<BBox> = cells.iter().filter(|c| c.page == page.page_no).map(|c| c.bbox).collect();
    if let Some(template) = template_page {
        boxes.extend(template.non_product_zones.iter().map(|z| z.bbox));
    }
    let mut groups: Vec<((bool, i64), Vec<&Word>)> = Vec::new();
    for (index, word) in page.words.iter().enumerate() {
        if boxes.iter().any(|b| center_in(&word.bbox, b)) {
            continue;
        }
        let key = if word.block_no >= 0 { (true, word.block_no) } else { (false, index as i64) };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, g)) => g.push(word),
            None => groups.push((key, vec![word])),
        }
    }
    let page_rect = Rect::from_bbox(page.rect());
    let mut candidates: Vec<FlyerCell> = Vec::new();
    for (_, mut words) in groups {
        words.sort_by(|a, b| a.line_no.cmp(&b.line_no).then(a.word_no.cmp(&b.word_no)).then(cmp_f64(a.bbox[0], b.bbox[0])));
        let mut rect = Rect::from_bbox(words[0].bbox);
        for word in &words[1..] {
            rect = rect | Rect::from_bbox(word.bbox);
        }
        rect = rect & page_rect;
        if rect.is_empty() {
            continue;
        }
        let mut cell = FlyerCell::new(page.page_no, rect.bbox(), "cluster");
        cell.texts = words.iter().map(|w| w.text.clone()).collect();
        candidates.push(cell);
    }
    for image_box in &page.image_boxes {
        if boxes.iter().any(|b| center_in(image_box, b)) {
            continue;
        }
        let rect = Rect::from_bbox(*image_box) & page_rect;
        if rect.is_empty() {
            continue;
        }
        let owner = match candidates.iter().position(|c| center_in(image_box, &c.bbox)) {
            Some(i) => i,
            None => {
                candidates.push(FlyerCell::new(page.page_no, rect.bbox(), "cluster"));
                candidates.len() - 1
            }
        };
        candidates[owner].has_image = true;
        candidates[owner].image_boxes.push(rect.bbox());
    }
    candidates
}

/// Dựng ô theo đúng thứ tự ưu tiên và gắn nội dung vào từng ô.
pub fn build_cells(
    doc: &ProofDocument,
    page: &ProofPage,
    template: Option<&TemplatePage>,
    odl_elements: Option<&[SemanticElement]>,
) -> Result<Vec<FlyerCell>, String> {
    let mut cells = if let Some(template) = template {
        cells_from_template(page, template)
    } else if let Some(elements) = odl_elements {
        return Ok(cells_from_odl(elements, page));
    } else {
        cells_from_vector(doc, page)?
    };
    fill_content(&mut cells, page);
    Ok(cells)
}
