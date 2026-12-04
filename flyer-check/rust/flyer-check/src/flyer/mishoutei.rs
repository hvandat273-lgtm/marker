//! Khung xám 「未商提」 (chỗ sản phẩm chưa đề xuất: khung tô xám, giữa có nhãn chữ vàng nền đen 「未商提」) — người dùng
//! chốt 2026-10-23: không báo cáo gì liên quan, mọi bản. Lớp chữ vẽ dưới khung (trước nhãn trong content stream) không
//! hiện trên tờ rơi nên bị bỏ khỏi chữ của trang; chữ vẽ sau nhãn (đè lên khung, ví dụ tiêu đề 「新鮮青果！」) vẫn giữ.
//! Khung xám không có nhãn (後送, 写真指定願います…) và nhãn không có khung xám thì không thuộc luật này.

use super::defects::{VECTOR_GRAY_CHANNEL_SPREAD_MAX, VECTOR_GRAY_MEAN_RANGE};
use crate::geometry::BBox;
use crate::normalize::compact_name;
use crate::odl::document::{OdlChunk, OdlPath};

pub const LABEL: &str = "未商提";
/// Vùng xám lớn hơn tỉ lệ trang này không coi là khung 未商提 (tránh nền xám của cả một khu).
pub const MAX_PAGE_RATIO: f64 = 0.15;
/// Chữ / phát hiện nằm trong khung từ tỉ lệ diện tích này trở lên thì thuộc khung.
pub const INSIDE_MIN: f64 = 0.8;

/// Một khung 未商提: vùng xám và vị trí chunk nhãn trong danh sách chunk của trang.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub bbox: BBox,
    pub label: usize,
}

fn area(b: &BBox) -> f64 {
    (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0)
}

fn contains(b: &BBox, (x, y): (f64, f64)) -> bool {
    b[0] <= x && x <= b[2] && b[1] <= y && y <= b[3]
}

/// Phần diện tích của `inner` nằm trong `outer` (0–1); hộp không có diện tích thì xét tâm.
pub fn inside_ratio(inner: &BBox, outer: &BBox) -> f64 {
    let own = area(inner);
    if own <= 0.0 {
        return if contains(outer, ((inner[0] + inner[2]) / 2.0, (inner[1] + inner[3]) / 2.0)) { 1.0 } else { 0.0 };
    }
    let w = (inner[2].min(outer[2]) - inner[0].max(outer[0])).max(0.0);
    let h = (inner[3].min(outer[3]) - inner[1].max(outer[1])).max(0.0);
    w * h / own
}

fn is_gray(fill: [f64; 3]) -> bool {
    let mean = (fill[0] + fill[1] + fill[2]) / 3.0;
    let spread = fill.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - fill.iter().cloned().fold(f64::INFINITY, f64::min);
    VECTOR_GRAY_MEAN_RANGE.0 <= mean && mean <= VECTOR_GRAY_MEAN_RANGE.1 && spread <= VECTOR_GRAY_CHANNEL_SPREAD_MAX
}

pub fn is_label(chunk: &OdlChunk) -> bool {
    compact_name(&chunk.text).contains(LABEL)
}

/// Khung 未商提 của trang: với mỗi nhãn, vùng tô xám ngoài cùng chứa tâm nhãn (lớn hơn nhãn, nhỏ hơn MAX_PAGE_RATIO trang).
pub fn regions(chunks: &[OdlChunk], paths: &[OdlPath], page_area: f64) -> Vec<Region> {
    let mut out: Vec<Region> = Vec::new();
    for (index, chunk) in chunks.iter().enumerate().filter(|(_, c)| is_label(c)) {
        let center = ((chunk.bbox[0] + chunk.bbox[2]) / 2.0, (chunk.bbox[1] + chunk.bbox[3]) / 2.0);
        let label_area = area(&chunk.bbox).max(1.0);
        let best = paths
            .iter()
            .filter(|p| p.fill.is_some_and(is_gray) && contains(&p.bbox, center))
            .filter(|p| area(&p.bbox) >= 4.0 * label_area && area(&p.bbox) <= MAX_PAGE_RATIO * page_area)
            .max_by(|a, b| area(&a.bbox).total_cmp(&area(&b.bbox)));
        if let Some(path) = best {
            out.push(Region { bbox: path.bbox, label: index });
        }
    }
    out
}

/// Chunk `index` bị khung che: là nhãn, hoặc nằm trong khung và vẽ trước nhãn (cùng content stream); không so được thứ
/// tự vẽ (chunk ODL tự chèn, khác XObject) thì theo vị trí.
pub fn hidden(index: usize, chunk: &OdlChunk, chunks: &[OdlChunk], regions: &[Region]) -> bool {
    regions.iter().any(|region| {
        if index == region.label {
            return true;
        }
        if inside_ratio(&chunk.bbox, &region.bbox) < INSIDE_MIN {
            return false;
        }
        let label = &chunks[region.label];
        match (chunk.stream, label.stream) {
            (Some(own), Some(mark)) if chunk.stream_xobject == label.stream_xobject => own < mark,
            _ => true,
        }
    })
}

/// Bỏ chunk bị khung 未商提 che; trả về chunk còn lại và các khung (để bỏ phát hiện ③ trong khung).
pub fn visible_chunks(chunks: &[OdlChunk], paths: &[OdlPath], page_area: f64) -> (Option<Vec<OdlChunk>>, Vec<BBox>) {
    let regions = regions(chunks, paths, page_area);
    if regions.is_empty() {
        return (None, Vec::new());
    }
    let kept = chunks.iter().enumerate().filter(|(i, c)| !hidden(*i, c, chunks, &regions)).map(|(_, c)| c.clone()).collect();
    (Some(kept), regions.into_iter().map(|r| r.bbox).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(text: &str, bbox: BBox, stream: Option<i64>) -> OdlChunk {
        OdlChunk {
            page: 1,
            text: text.into(),
            font: String::new(),
            size: 10.0,
            bbox,
            symbol_ends: Vec::new(),
            element_id: None,
            line_index: 0,
            chunk_index: 0,
            stream: stream.map(|s| (s, 0)),
            stream_xobject: None,
            header_footer: false,
            raw_text: text.into(),
            glyph_remap: String::new(),
        }
    }

    fn fill(bbox: BBox, rgb: f64) -> OdlPath {
        OdlPath { page: 1, bbox, fill: Some([rgb, rgb, rgb]), stroke: None, width: 0.0, segments: Vec::new() }
    }

    /// 1017 IY3 最終 mặt A: khung lớn [1068.7,386.4,1510.9,712.7] (8.45% trang) che 素洗い里芋…; tiêu đề vẽ sau nhãn vẫn giữ;
    /// khung xám 「後送」 không nhãn và chữ ngoài khung không bị đụng.
    #[test]
    fn hides_text_drawn_under_labelled_gray_box_only() {
        let page_area = 1544.88 * 1105.51;
        let chunks = vec![
            chunk("素洗い里芋", [1300.0, 600.0, 1360.0, 612.0], Some(100)),
            chunk("未商提", [1246.7, 525.7, 1336.7, 569.9], Some(481873)),
            chunk("新鮮青果！", [1250.0, 400.0, 1320.0, 420.0], Some(554787)),
            chunk("後送", [1310.0, 970.0, 1330.0, 980.0], Some(50)),
            chunk("ブロッコリー", [100.0, 100.0, 160.0, 112.0], Some(10)),
        ];
        let paths = vec![
            fill([1068.7, 386.4, 1510.9, 712.7], 0.745),
            fill([1300.7, 957.7, 1402.8, 1019.7], 0.745),
            fill([1260.0, 530.0, 1330.0, 565.0], 0.05),
        ];
        let found = regions(&chunks, &paths, page_area);
        assert_eq!(found, vec![Region { bbox: [1068.7, 386.4, 1510.9, 712.7], label: 1 }]);
        let (kept, boxes) = visible_chunks(&chunks, &paths, page_area);
        let texts: Vec<String> = kept.unwrap().into_iter().map(|c| c.text).collect();
        assert_eq!(texts, ["新鮮青果！", "後送", "ブロッコリー"]);
        assert_eq!(boxes.len(), 1);
    }

    /// Nhãn 未商提 không có khung xám (1003/1107: nhãn đặt trên ảnh thật) → không phải khung, không bỏ chữ nào.
    #[test]
    fn label_without_gray_box_changes_nothing() {
        let chunks = vec![chunk("未商提", [100.0, 100.0, 130.0, 110.0], Some(5)), chunk("ワイン", [100.0, 120.0, 140.0, 130.0], Some(1))];
        let paths = vec![fill([90.0, 90.0, 200.0, 200.0], 0.95)];
        let (kept, boxes) = visible_chunks(&chunks, &paths, 1544.88 * 1105.51);
        assert!(kept.is_none() && boxes.is_empty());
    }
}
