//! Đọc lưới cửa hàng và dấu hủy từ chữ cùng các nét vector (bản Rust của
//! `vector_extractor.py`). Đã kiểm chứng trên `0815号YO202607081800.pdf` trang 1:
//! 198 mã cửa hàng thật · 24 đoạn chéo · 24 mã bị gạch → 174 mã hiệu lực.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::geometry::BBox;
use crate::pymath::round_half_even;

/// Mã cửa hàng thật nằm trong dải 201…593 (PLAN Stage 1).
static STORE_CODE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[2-5]\d{2}\n?$").unwrap());
const MIN_CODES_PER_ROW: usize = 3;
const ROW_TOLERANCE: f64 = 4.0;
const DIAGONAL_MIN: f64 = 2.0;
const CODE_PAD: f64 = 1.5;

#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Segment {
    pub fn is_diagonal(&self) -> bool {
        (self.x1 - self.x0).abs() > DIAGONAL_MIN && (self.y1 - self.y0).abs() > DIAGONAL_MIN
    }

    pub fn length(&self) -> f64 {
        ((self.x1 - self.x0).powi(2) + (self.y1 - self.y0).powi(2)).sqrt()
    }
}

#[derive(Clone, Debug, Default)]
pub struct StoreGrid {
    pub codes: Vec<String>,
    pub boxes: Vec<(String, BBox)>,
    /// Mã bị 見扱い: ô tô xám (tín hiệu chính). Trang không có ô xám nào thì dùng nét chéo.
    pub excluded: BTreeSet<String>,
    /// Mã có nét chéo cắt qua nhưng ô không xám — chỉ để chẩn đoán, không tính là bị gạch.
    pub line_only: BTreeSet<String>,
}

impl StoreGrid {
    pub fn included(&self) -> Vec<String> {
        self.codes.iter().filter(|code| !self.excluded.contains(*code)).cloned().collect()
    }
}

/// Liang-Barsky: đoạn thẳng có cắt hình chữ nhật không.
fn segment_hits_rect(seg: &Segment, rect: &BBox) -> bool {
    let [x0, y0, x1, y1] = *rect;
    let (dx, dy) = (seg.x1 - seg.x0, seg.y1 - seg.y0);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-dx, seg.x0 - x0), (dx, x1 - seg.x0), (-dy, seg.y0 - y0), (dy, y1 - seg.y0)] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return false;
            }
            t0 = t0.max(r);
        } else {
            if r < t0 {
                return false;
            }
            t1 = t1.min(r);
        }
    }
    t0 <= t1
}

/// Lọc ra các mã cửa hàng thuộc lưới, bỏ mã 部門 lẻ ở đầu trang.
pub fn grid_words(words: &[(String, BBox)]) -> Vec<(String, BBox)> {
    let mut rows: Vec<(f64, Vec<(String, BBox)>)> = Vec::new();
    for (text, bbox) in words {
        if !STORE_CODE_RE.is_match(text) {
            continue;
        }
        let key = round_half_even(bbox[1] / ROW_TOLERANCE) * ROW_TOLERANCE;
        match rows.iter_mut().find(|(k, _)| *k == key) {
            Some((_, items)) => items.push((text.clone(), *bbox)),
            None => rows.push((key, vec![(text.clone(), *bbox)])),
        }
    }
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut kept = Vec::new();
    for (_, mut items) in rows {
        if items.len() >= MIN_CODES_PER_ROW {
            items.sort_by(|a, b| a.1[0].partial_cmp(&b.1[0]).unwrap());
            kept.extend(items);
        }
    }
    kept
}

/// Ô xám của lưới: màu trung tính (r≈g≈b) trong khoảng 0.5–0.92, cỡ một ô cửa hàng.
pub fn is_grid_gray(fill: [f64; 3], bbox: &BBox) -> bool {
    let (lo, hi) = (fill.iter().cloned().fold(f64::INFINITY, f64::min), fill.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    let (w, h) = (bbox[2] - bbox[0], bbox[3] - bbox[1]);
    hi - lo <= 0.03 && (0.5..=0.92).contains(&((lo + hi) / 2.0)) && (6.0..=80.0).contains(&w) && (6.0..=50.0).contains(&h)
}

fn contains_point(rect: &BBox, x: f64, y: f64) -> bool {
    rect[0] <= x && x <= rect[2] && rect[1] <= y && y <= rect[3]
}

/// Đọc lưới từ word/bbox, các nét đã chuẩn hóa và các ô tô xám.
///
/// Cửa hàng bị gạch khi **tâm số mã nằm trong ô tô xám**. Nét chéo dễ bắt nhầm sang ô ngay
/// trên nên chỉ được dùng khi trang không có ô xám nào (List cũ chỉ vẽ nét chéo).
pub fn read_store_grid_words(words: &[(String, BBox)], segments: &[Segment], gray_cells: &[BBox]) -> StoreGrid {
    let words = grid_words(words);
    let diagonals: Vec<&Segment> = segments.iter().filter(|s| s.is_diagonal()).collect();
    let mut grid = StoreGrid::default();
    let mut crossed = BTreeSet::new();
    let mut grayed = BTreeSet::new();
    for (code, bbox) in words {
        if !grid.boxes.iter().any(|(c, _)| *c == code) {
            grid.codes.push(code.clone());
        }
        match grid.boxes.iter_mut().find(|(c, _)| *c == code) {
            Some(entry) => entry.1 = bbox,
            None => grid.boxes.push((code.clone(), bbox)),
        }
        let padded = [bbox[0] - CODE_PAD, bbox[1] - CODE_PAD, bbox[2] + CODE_PAD, bbox[3] + CODE_PAD];
        if diagonals.iter().any(|seg| segment_hits_rect(seg, &padded)) {
            crossed.insert(code.clone());
        }
        let (cx, cy) = ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
        if gray_cells.iter().any(|cell| contains_point(cell, cx, cy)) {
            grayed.insert(code);
        }
    }
    if gray_cells.is_empty() {
        grid.excluded = crossed;
    } else {
        grid.line_only = crossed.difference(&grayed).cloned().collect();
        grid.excluded = grayed;
    }
    grid
}

/// Phát hiện cặp đường chéo dài phủ phần lớn hình chữ nhật trang (dấu X hủy).
pub fn detect_cancel_mark_rect(rect: BBox, segments: &[Segment], coverage: f64) -> bool {
    let (width, height) = (rect[2] - rect[0], rect[3] - rect[1]);
    let span = width.min(height) * coverage;
    let long: Vec<&Segment> = segments.iter().filter(|s| s.is_diagonal() && s.length() >= span).collect();
    let down = long.iter().any(|s| (s.x1 - s.x0) * (s.y1 - s.y0) > 0.0);
    let up = long.iter().any(|s| (s.x1 - s.x0) * (s.y1 - s.y0) < 0.0);
    down && up
}
