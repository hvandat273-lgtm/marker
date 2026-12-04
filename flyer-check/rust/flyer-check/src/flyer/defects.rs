//! Stage 5b — ba bộ dò lỗi hình thức (bản Rust của `flyer/defects.py`).
//!
//! Placeholder `¥000` được quét BÊN TRONG token (bộ chế bản gộp `（o000`, `Xo000）`)
//! rồi gộp theo hình học về từng ô giá: số lỗi = số ô chờ điền, không phải số token.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;

use super::cells::cmp_f64;
use super::parse::{ProofDocument, ProofPage};
use super::render::{page_drawings, page_rect, render_clip};
use crate::geometry::{BBox, Rect};
use crate::glyph_audit::{repair_hint, CURRENCY_GLYPHS};
use crate::models::{EvidenceRef, FlyerCell};
use crate::normalize::{compact_name, nfkc};
use crate::pyjson::float_repr;
use crate::pymath::round_to;

static PLACEHOLDER_SCAN_RE: LazyLock<FancyRegex> =
    LazyLock::new(|| FancyRegex::new(&format!("(?<![0-9,.．，])[{CURRENCY_GLYPHS}]?0{{3,}}(?![0-9,.．，])")).unwrap());

pub const PLACEHOLDER_ROW_GAP_MAX: f64 = 20.0;
pub const GRAY_VARIANCE_MAX: f64 = 120.0;
pub const GRAY_MEAN_RANGE: (f64, f64) = (90.0, 210.0);
pub const GRAY_CHANNEL_SPREAD_MAX: f64 = 12.0;
pub const VECTOR_GRAY_MEAN_RANGE: (f64, f64) = (0.35, 0.85);
pub const VECTOR_GRAY_CHANNEL_SPREAD_MAX: f64 = 0.035;
pub const VECTOR_GRAY_AREA_RANGE: (f64, f64) = (0.0015, 0.08);
pub const VECTOR_EMPTY_CELL_AREA_RANGE: (f64, f64) = (0.01, 0.08);
pub const VECTOR_FRAME_TOLERANCE: f64 = 3.0;
pub const VECTOR_WHITE_INNER_MIN_RATIO: f64 = 0.85;

/// Nhãn ngành hàng có thể đặt giữa một slot đang chờ nội dung.
static PRODUCT_SLOT_SECTION_LABELS: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    ["鮮魚", "精肉", "青果", "惣菜", "日配", "加工食品", "冷凍食品", "ベーカリー", "酒", "菓子", "飲料"]
        .iter()
        .map(|v| compact_name(v))
        .collect()
});

#[derive(Clone, Debug)]
pub struct Defect {
    /// "price_placeholder" | "gray_block" | "empty_cell"
    pub kind: String,
    /// "RED" | "IMAGE"
    pub level: String,
    pub page: i64,
    pub bbox: BBox,
    pub value: String,
    pub note: String,
    pub needs_review: bool,
    pub evidence: Vec<EvidenceRef>,
}

impl Defect {
    /// Có crop ảnh từ chính vùng lỗi trên proof.
    pub fn has_render_evidence(&self) -> bool {
        self.evidence.iter().any(|e| e.bbox.is_some() && e.crop_path.as_deref().is_some_and(|p| !p.is_empty()) && e.source_kind == "proof")
    }
}

fn round_box(b: &BBox) -> BBox {
    [round_to(b[0], 1), round_to(b[1], 1), round_to(b[2], 1), round_to(b[3], 1)]
}

fn box_key(b: &BBox) -> [u64; 4] {
    round_box(b).map(f64::to_bits)
}

/// Placeholder tìm được bên trong một token (đã NFKC).
fn scan_placeholders(text: &str) -> Vec<String> {
    let normalized = nfkc(text);
    let token = crate::pystr::strip(&normalized);
    PLACEHOLDER_SCAN_RE
        .find_iter(token)
        .flatten()
        .map(|m| m.as_str().to_string())
        .filter(|value| value.chars().next().is_some_and(|c| CURRENCY_GLYPHS.contains(c)) || value == token)
        .collect()
}

/// Gộp token cùng một ô giá: chồng lấn ngang + cách nhau ≤ 20pt theo dọc.
fn group_price_blocks(hits: &[(BBox, String)]) -> Vec<(BBox, String, Vec<BBox>)> {
    let mut parent: Vec<usize> = (0..hits.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for i in 0..hits.len() {
        for j in i + 1..hits.len() {
            let (a, b) = (&hits[i].0, &hits[j].0);
            if a[2].min(b[2]) - a[0].max(b[0]) <= 0.0 {
                continue;
            }
            if a[1].max(b[1]) - a[3].min(b[3]) > PLACEHOLDER_ROW_GAP_MAX {
                continue;
            }
            let (ra, rb) = (find(&mut parent, i), find(&mut parent, j));
            if ra != rb {
                parent[rb] = ra;
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..hits.len() {
        let root = find(&mut parent, i);
        match groups.iter_mut().find(|(r, _)| *r == root) {
            Some((_, members)) => members.push(i),
            None => groups.push((root, vec![i])),
        }
    }
    let mut blocks: Vec<(BBox, String, Vec<BBox>)> = groups
        .into_iter()
        .map(|(_, members)| {
            let boxes: Vec<BBox> = members.iter().map(|&i| hits[i].0).collect();
            let union = [
                boxes.iter().map(|b| b[0]).fold(f64::INFINITY, f64::min),
                boxes.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min),
                boxes.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max),
                boxes.iter().map(|b| b[3]).fold(f64::NEG_INFINITY, f64::max),
            ];
            let top = *members
                .iter()
                .min_by(|&&x, &&y| cmp_f64(hits[x].0[1], hits[y].0[1]).then(cmp_f64(hits[x].0[0], hits[y].0[0])))
                .unwrap();
            (union, hits[top].1.clone(), boxes)
        })
        .collect();
    blocks.sort_by(|a, b| cmp_f64(a.0[1], b.0[1]).then(cmp_f64(a.0[0], b.0[0])));
    blocks
}

/// 🔴 Giá `¥000` — quét trong token, rồi gộp token về từng ô giá.
pub fn find_price_placeholders(page: &ProofPage, source_file: &str, dedupe: bool) -> Vec<Defect> {
    let mut hits: Vec<(BBox, String)> = Vec::new();
    for word in &page.words {
        for value in scan_placeholders(&word.text) {
            hits.push((word.bbox, value));
        }
    }
    let defect = |bbox: BBox, value: String, note: String, evidence: Vec<EvidenceRef>| Defect {
        kind: "price_placeholder".into(),
        level: "RED".into(),
        page: page.page_no,
        bbox,
        value,
        note,
        needs_review: false,
        evidence,
    };
    if !dedupe {
        return hits
            .into_iter()
            .map(|(bbox, value)| {
                let note = format!("token giá rỗng (đọc theo glyph gốc: {})", repair_hint(&value));
                let evidence = vec![page.evidence(Some(bbox), &value, source_file)];
                defect(bbox, value, note, evidence)
            })
            .collect();
    }
    // sorted(set((round(bbox,1), value)))
    let mut unique: BTreeMap<([u64; 4], String), BBox> = BTreeMap::new();
    for (bbox, value) in &hits {
        unique.insert((box_key(bbox), value.clone()), round_box(bbox));
    }
    let mut ordered: Vec<(BBox, String)> = unique.into_iter().map(|((_, value), b)| (b, value)).collect();
    ordered.sort_by(|a, b| {
        (0..4).fold(std::cmp::Ordering::Equal, |acc, i| acc.then(cmp_f64(a.0[i], b.0[i]))).then(a.1.cmp(&b.1))
    });
    group_price_blocks(&ordered)
        .into_iter()
        .map(|(union, value, boxes)| {
            let mut union_evidence = page.evidence(Some(union), &value, source_file);
            union_evidence.extractor = format!("{}-price-cell-union", union_evidence.extractor);
            let mut evidence = vec![union_evidence];
            evidence.extend(boxes.iter().map(|b| page.evidence(Some(*b), &value, source_file)));
            let note = format!("ô giá còn chờ điền, {} token (đọc theo glyph gốc: {})", boxes.len(), repair_hint(&value));
            defect(union, value, note, evidence)
        })
        .collect()
}

/// (mean từng kênh, variance toàn mảng) như numpy trên ảnh RGB.
fn pixel_stats(samples: &[u8]) -> ([f64; 3], f64) {
    let pixels = (samples.len() / 3).max(1) as f64;
    let mut sums = [0u64; 3];
    for pixel in samples.chunks_exact(3) {
        for c in 0..3 {
            sums[c] += u64::from(pixel[c]);
        }
    }
    let means = sums.map(|s| s as f64 / pixels);
    let total_mean = sums.iter().sum::<u64>() as f64 / samples.len().max(1) as f64;
    let variance = samples.iter().map(|&v| (f64::from(v) - total_mean).powi(2)).sum::<f64>() / samples.len().max(1) as f64;
    (means, variance)
}

/// 🖼️ Khối xám placeholder — phương sai màu thấp + xám đồng nhất. Chỉ là ứng viên.
pub fn find_gray_blocks(page: &ProofPage, source_file: &str, cells: &[&FlyerCell], doc: &ProofDocument, dpi: f64) -> Result<Vec<Defect>, String> {
    let mut out = find_vector_gray_blocks(page, source_file, doc)?;
    let mut seen: BTreeSet<[u64; 4]> = out.iter().map(|d| box_key(&d.bbox)).collect();
    for cell in cells {
        let regions: Vec<BBox> = if cell.image_boxes.is_empty() { vec![cell.bbox] } else { cell.image_boxes.clone() };
        for region in regions {
            let clip = Rect::from_bbox(region);
            if clip.is_empty() || clip.width() < 8.0 || clip.height() < 8.0 {
                continue;
            }
            let pix = render_clip(&doc.odl, page.page_no, clip, dpi)?;
            let (mean, variance) = pixel_stats(&pix.samples);
            let overall = (mean[0] + mean[1] + mean[2]) / 3.0;
            let spread = mean.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - mean.iter().cloned().fold(f64::INFINITY, f64::min);
            if variance <= GRAY_VARIANCE_MAX && GRAY_MEAN_RANGE.0 <= overall && overall <= GRAY_MEAN_RANGE.1 && spread <= GRAY_CHANNEL_SPREAD_MAX {
                if !seen.insert(box_key(&region)) {
                    continue;
                }
                out.push(Defect {
                    kind: "gray_block".into(),
                    level: "IMAGE".into(),
                    page: page.page_no,
                    bbox: region,
                    value: format!("variance={variance:.1} mean={overall:.1}"),
                    note: "ứng viên khối xám — bắt buộc người xác nhận bằng mắt".into(),
                    needs_review: true,
                    evidence: vec![page.evidence(Some(region), &format!("gray variance {variance:.1}"), source_file)],
                });
            }
        }
    }
    Ok(out)
}

/// Dò path vector xám trung tính dùng làm placeholder ảnh.
pub fn find_vector_gray_blocks(page: &ProofPage, source_file: &str, doc: &ProofDocument) -> Result<Vec<Defect>, String> {
    let mut out = Vec::new();
    let mut seen: BTreeSet<[u64; 4]> = BTreeSet::new();
    let page_box = page_rect(&doc.odl, page.page_no)?;
    let page_area = page_box.get_area().abs().max(1.0);
    for drawing in page_drawings(&doc.odl, page.page_no)? {
        let Some(channels) = drawing.fill else { continue };
        let mean = (channels[0] + channels[1] + channels[2]) / 3.0;
        let spread = channels.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - channels.iter().cloned().fold(f64::INFINITY, f64::min);
        let rect = drawing.rect;
        if rect.is_empty() {
            continue;
        }
        let ratio = rect.get_area().abs() / page_area;
        if !(VECTOR_GRAY_MEAN_RANGE.0 <= mean
            && mean <= VECTOR_GRAY_MEAN_RANGE.1
            && spread <= VECTOR_GRAY_CHANNEL_SPREAD_MAX
            && VECTOR_GRAY_AREA_RANGE.0 <= ratio
            && ratio <= VECTOR_GRAY_AREA_RANGE.1)
        {
            continue;
        }
        let Some(bbox) = clip_to_page(&rect, &page_box) else { continue };
        if !seen.insert(box_key(&bbox)) {
            continue;
        }
        let rgb = channels.iter().map(|v| float_repr(round_to(*v, 3))).collect::<Vec<_>>().join(", ");
        let mut evidence = page.evidence(Some(bbox), &format!("vector gray fill rgb=({rgb})"), source_file);
        evidence.extractor = "odl-vector-fill".into();
        out.push(Defect {
            kind: "gray_block".into(),
            level: "IMAGE".into(),
            page: page.page_no,
            bbox,
            value: format!("vector-gray mean={mean:.3} spread={spread:.3}"),
            note: "ứng viên khối xám vector — bắt buộc người xác nhận bằng mắt".into(),
            needs_review: true,
            evidence: vec![evidence],
        });
    }
    Ok(out)
}

/// Path tràn lề (bleed) ra ngoài trang: chỉ giữ phần nằm trong trang để bbox qua validator.
/// Ngoài hẳn trang → `None`.
fn clip_to_page(rect: &Rect, page_box: &Rect) -> Option<BBox> {
    let visible = *rect & *page_box;
    if visible.is_empty() { None } else { Some(visible.bbox()) }
}

pub fn overlap_fraction(a: &BBox, b: &BBox) -> f64 {
    let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x1, y1) = (a[2].min(b[2]), a[3].min(b[3]));
    let intersection = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
    let smaller = rect_area(a).min(rect_area(b));
    if smaller != 0.0 { intersection / smaller } else { 0.0 }
}

fn rect_area(b: &BBox) -> f64 {
    (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0)
}

fn same_rect(rect: &Rect, b: &BBox) -> bool {
    [rect.x0, rect.y0, rect.x1, rect.y1].iter().zip(b).all(|(v, e)| (v - e).abs() <= VECTOR_FRAME_TOLERANCE)
}

fn inside_rect(rect: &Rect, b: &BBox) -> bool {
    let t = VECTOR_FRAME_TOLERANCE;
    rect.x0 >= b[0] - t && rect.y0 >= b[1] - t && rect.x1 <= b[2] + t && rect.y1 <= b[3] + t
}

fn only_section_labels(texts: &[String]) -> bool {
    texts.iter().all(|t| PRODUCT_SLOT_SECTION_LABELS.contains(&compact_name(t)))
}

/// Xác nhận khung sản phẩm vector có viền màu và lòng trắng gần trọn ô.
fn vector_empty_product_frames(page: &ProofPage, cells: &[&FlyerCell], doc: &ProofDocument) -> Result<BTreeSet<[u64; 4]>, String> {
    let page_area = (page.width * page.height).max(1.0);
    let candidates: Vec<&&FlyerCell> = cells
        .iter()
        .filter(|cell| {
            let ratio = rect_area(&cell.bbox) / page_area;
            cell.page == page.page_no
                && cell.method == "vector"
                && !cell.has_image
                && !cell.texts.is_empty()
                && only_section_labels(&cell.texts)
                && VECTOR_EMPTY_CELL_AREA_RANGE.0 <= ratio
                && ratio <= VECTOR_EMPTY_CELL_AREA_RANGE.1
        })
        .collect();
    let mut confirmed = BTreeSet::new();
    if candidates.is_empty() {
        return Ok(confirmed);
    }
    let drawings = page_drawings(&doc.odl, page.page_no)?;
    for cell in candidates {
        let area = rect_area(&cell.bbox);
        let (mut colored_outer, mut white_inner) = (false, false);
        for drawing in &drawings {
            let Some(channels) = drawing.fill else { continue };
            let rect = drawing.rect;
            if rect.is_empty() {
                continue;
            }
            let high = channels.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let low = channels.iter().cloned().fold(f64::INFINITY, f64::min);
            if same_rect(&rect, &cell.bbox) && high - low >= 0.12 {
                colored_outer = true;
            }
            let inner_ratio = rect.get_area().abs() / area.max(1.0);
            if inside_rect(&rect, &cell.bbox) && VECTOR_WHITE_INNER_MIN_RATIO <= inner_ratio && inner_ratio < 1.0 && low >= 0.95 {
                white_inner = true;
            }
        }
        if colored_outer && white_inner {
            confirmed.insert(box_key(&cell.bbox));
        }
    }
    Ok(confirmed)
}

/// 🔴 Ô trống trơn — ô ĐÃ XÁC ĐỊNH mà không có ảnh, tên, giá.
pub fn find_empty_cells(page: &ProofPage, source_file: &str, cells: &[&FlyerCell], doc: &ProofDocument) -> Result<Vec<Defect>, String> {
    let frames = vector_empty_product_frames(page, cells, doc)?;
    let mut out = Vec::new();
    for cell in cells {
        if cell.page != page.page_no {
            continue;
        }
        let verified_template = cell.method == "template" && cell.verified_product_zone;
        let verified_vector = cell.method == "vector" && frames.contains(&box_key(&cell.bbox));
        if !verified_template && !verified_vector {
            continue;
        }
        if cell.has_image || (verified_template && !cell.texts.is_empty()) {
            continue;
        }
        if verified_vector && !only_section_labels(&cell.texts) {
            continue;
        }
        let mut evidence = page.evidence(Some(cell.bbox), "empty product cell", source_file);
        if verified_vector {
            evidence.extractor = "odl-vector-empty-product-frame".into();
        }
        out.push(Defect {
            kind: "empty_cell".into(),
            level: "RED".into(),
            page: page.page_no,
            bbox: cell.bbox,
            value: "(ô không có ảnh/tên sản phẩm/giá)".into(),
            note: if verified_vector {
                "khung sản phẩm vector chỉ còn nhãn ngành hàng".into()
            } else {
                format!("ô dựng bằng phương pháp '{}'", cell.method)
            },
            needs_review: cell.needs_review(),
            evidence: vec![evidence],
        });
    }
    Ok(out)
}

/// Chạy cả ba bộ dò trên một bản in thử.
pub fn find_defects(doc: &ProofDocument, cells: &[FlyerCell], with_gray: bool, dedupe: bool) -> Result<Vec<Defect>, String> {
    let name = doc.name();
    let mut out = Vec::new();
    for page in &doc.pages {
        let page_cells: Vec<&FlyerCell> = cells.iter().filter(|c| c.page == page.page_no).collect();
        // Khung xám 「未商提」 (người dùng chốt 2026-10-23): không báo khung, ô trống hay giá chờ nằm trong khung.
        let outside = |d: &Defect| !page.mishoutei.iter().any(|r| super::mishoutei::inside_ratio(&d.bbox, r) >= super::mishoutei::INSIDE_MIN);
        out.extend(find_price_placeholders(page, &name, dedupe).into_iter().filter(outside));
        let gray: Vec<Defect> = if with_gray { find_gray_blocks(page, &name, &page_cells, doc, 96.0)? } else { Vec::new() };
        let gray: Vec<Defect> = gray.into_iter().filter(outside).collect();
        let empty: Vec<Defect> = find_empty_cells(page, &name, &page_cells, doc)?.into_iter().filter(outside).collect();
        out.extend(empty.into_iter().filter(|d| !gray.iter().any(|g| overlap_fraction(&d.bbox, &g.bbox) >= 0.8)));
        out.extend(gray);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gray_block_bleeding_off_page_is_clipped() {
        // 1104 A面: khối xám 「後送」 tràn lề phải 1552.81 > 1544.88.
        let page_box = Rect::new(0.0, 0.0, 1544.88, 1105.51);
        let bleed = Rect::new(1298.62, 79.6, 1552.81, 221.46);
        assert_eq!(clip_to_page(&bleed, &page_box), Some([1298.62, 79.6, 1544.88, 221.46]));
        let inside = Rect::new(823.93, 386.35, 873.04, 455.27);
        assert_eq!(clip_to_page(&inside, &page_box), Some(inside.bbox()));
        assert_eq!(clip_to_page(&Rect::new(1550.0, 10.0, 1600.0, 50.0), &page_box), None);
    }
}
