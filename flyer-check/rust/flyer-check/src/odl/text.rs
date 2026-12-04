//! Dựng text, dòng, khối và từ từ text chunk của ODL (bản Rust của `odl/text.py`).
//!
//! Sắp chunk theo vị trí content stream (`stream index`) rồi tách dòng theo quy tắc
//! khoảng cách của text device MuPDF: khác đường chân chữ hoặc lùi ngược → dòng mới;
//! khe hở > SPACE_MAX_DIST × cỡ chữ → dòng mới; khe hở > SPACE_DIST × cỡ chữ giữa hai ký
//! tự Latin → khoảng trắng. Khoảng trắng ODL đã bỏ trong cùng một toán tử được dựng lại
//! theo số ký tự và độ rộng; giữa hai chunk tiếng Nhật chỉ chèn khoảng trắng khi chính
//! ODL đã đặt một chunk khoảng trắng ở đó.

use std::collections::HashSet;

use super::document::{OdlChunk, OdlSchemaError};
use crate::geometry::BBox;

pub const SPACE_DIST: f64 = 0.15;
pub const SPACE_MAX_DIST: f64 = 0.8;
pub const BASELINE_TOLERANCE: f64 = 0.3;
pub const BACKWARD_DIST: f64 = 0.5;
pub const IDEOGRAPHIC_SPACE_DIST: f64 = 0.6;
pub const BLOCK_LINE_DOWN: f64 = 1.6;
pub const BLOCK_SIZE_RATIO: f64 = 1.6;
pub const BLOCK_BULLETS: &str = "●○◆◇■□▲△★☆";

/// Một dòng: các (chunk, text đã ghép kèm khoảng trắng đứng trước).
pub type Line<'a> = Vec<(&'a OdlChunk, String)>;

fn is_blank(text: &str) -> bool {
    crate::pystr::strip(text).is_empty()
}

/// Chunk theo thứ tự content stream; bỏ khoảng trắng do ODL tự chèn.
pub fn stream_ordered(chunks: &[OdlChunk]) -> Result<Vec<&OdlChunk>, OdlSchemaError> {
    for chunk in chunks {
        if !is_blank(&chunk.text) && chunk.stream.is_none() {
            return Err(OdlSchemaError(format!(
                "ODL text missing stream position on page {}, element {}; extraction coverage is incomplete",
                chunk.page,
                chunk.element_id.map(|id| id.to_string()).unwrap_or_else(|| "None".into())
            )));
        }
    }
    let mut ordered: Vec<&OdlChunk> = chunks.iter().filter(|c| c.stream.is_some() && !is_blank(&c.text)).collect();
    ordered.sort_by(|a, b| {
        let ka = (a.stream_xobject.as_deref().unwrap_or(""), a.stream.unwrap());
        let kb = (b.stream_xobject.as_deref().unwrap_or(""), b.stream.unwrap());
        ka.cmp(&kb)
    });
    Ok(ordered)
}

/// Số ký tự trắng ODL đã bỏ giữa hai chunk liền nhau của cùng một toán tử.
fn dropped_whitespace(previous: Option<&OdlChunk>, chunk: &OdlChunk) -> i64 {
    let Some(previous) = previous else { return 0 };
    let (Some(p), Some(c)) = (previous.stream, chunk.stream) else { return 0 };
    if previous.stream_xobject != chunk.stream_xobject || p.0 != c.0 {
        return 0;
    }
    (c.1 - (p.1 + previous.raw_text.chars().count() as i64)).max(0)
}

fn spaced_script(left: Option<char>, right: Option<char>) -> bool {
    matches!((left, right), (Some(l), Some(r)) if l.is_ascii() && r.is_ascii())
}

type SpaceKey = (Option<i64>, i64, i64);

fn odl_spaces(chunks: &[OdlChunk]) -> HashSet<SpaceKey> {
    chunks
        .iter()
        .filter(|c| c.stream.is_none() && !c.text.is_empty() && is_blank(&c.text))
        .map(|c| (c.element_id, c.line_index, c.chunk_index))
        .collect()
}

fn odl_spaced(previous: &OdlChunk, chunk: &OdlChunk, spaces: &HashSet<SpaceKey>) -> bool {
    previous.element_id == chunk.element_id
        && previous.line_index == chunk.line_index
        && chunk.chunk_index == previous.chunk_index + 2
        && spaces.contains(&(chunk.element_id, chunk.line_index, previous.chunk_index + 1))
}

/// Các dòng theo quy tắc MuPDF.
pub fn stream_lines(chunks: &[OdlChunk]) -> Result<Vec<Line<'_>>, OdlSchemaError> {
    let mut lines: Vec<Line> = Vec::new();
    let mut current: Line = Vec::new();
    let mut previous: Option<&OdlChunk> = None;
    let mut last_x1 = 0.0;
    let mut last_base = 0.0;
    let mut last_size = 0.0;
    let spaces = odl_spaces(chunks);
    for chunk in stream_ordered(chunks)? {
        let boxes = chunk.char_boxes();
        let base = chunk.bbox[3];
        let size = if current.is_empty() { chunk.size.max(1.0) } else { chunk.size.max(last_size).max(1.0) };
        let mut prefix = String::new();
        let mut new_line = current.is_empty();
        if !current.is_empty() {
            let gap = boxes.first().map(|b| b.0 - last_x1).unwrap_or(0.0);
            let dropped = dropped_whitespace(previous, chunk);
            let last_char = current.last().and_then(|(_, text)| text.chars().last());
            if (base - last_base).abs() > BASELINE_TOLERANCE * size {
                new_line = true;
            } else if dropped > 0 {
                let wide = gap / dropped as f64 >= IDEOGRAPHIC_SPACE_DIST * size;
                prefix = (if wide { "\u{3000}" } else { " " }).repeat(dropped as usize);
            } else if gap < -BACKWARD_DIST * size || gap > SPACE_MAX_DIST * size {
                new_line = true;
            } else if spaced_script(last_char, chunk.text.chars().next()) {
                if gap > SPACE_DIST * size {
                    prefix = " ".into();
                }
            } else if previous.is_some_and(|p| odl_spaced(p, chunk, &spaces)) {
                prefix = " ".into();
            }
        }
        if new_line && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        current.push((chunk, format!("{prefix}{}", chunk.text)));
        previous = Some(chunk);
        last_x1 = boxes.last().map(|b| b.1).unwrap_or(chunk.bbox[2]);
        last_base = base;
        last_size = chunk.size;
    }
    if !current.is_empty() {
        lines.push(current);
    }
    Ok(lines)
}

/// Số khối của từng dòng: dòng xếp chồng ngay dưới nhau, tách tại dòng mở đầu bằng dấu
/// đầu dòng, gộp chú thích đặt sát bên phải.
pub fn stream_blocks(lines: &[Line]) -> Vec<usize> {
    let mut numbers = Vec::with_capacity(lines.len());
    let mut block: i64 = -1;
    let mut previous: Option<(f64, f64, f64, f64, f64)> = None;
    for line in lines {
        let top = line.iter().map(|(c, _)| c.bbox[1]).fold(f64::INFINITY, f64::min);
        let base = line.iter().map(|(c, _)| c.bbox[3]).fold(f64::NEG_INFINITY, f64::max);
        let x0 = line.iter().map(|(c, _)| c.bbox[0]).fold(f64::INFINITY, f64::min);
        let x1 = line.iter().map(|(c, _)| c.bbox[2]).fold(f64::NEG_INFINITY, f64::max);
        let size = line.iter().map(|(c, _)| c.size).fold(f64::NEG_INFINITY, f64::max).max(1.0);
        let mut joined = false;
        if let Some((p_top, p_base, p_x0, p_x1, p_size)) = previous {
            let scale = size.max(p_size);
            let small = size.min(p_size);
            let below = 0.0 < base - p_base && base - p_base <= BLOCK_LINE_DOWN * scale;
            let overlap = x1.min(p_x1) - x0.max(p_x0) > -0.5 * scale;
            let similar = scale / small <= BLOCK_SIZE_RATIO;
            let beside = base.min(p_base) - top.max(p_top) > 0.0 && (-0.5 * small..=small).contains(&(x0 - p_x1));
            let text: String = line.iter().map(|(_, t)| t.as_str()).collect();
            let bullet = crate::pystr::lstrip(&text).chars().next().is_some_and(|ch| BLOCK_BULLETS.contains(ch));
            joined = !bullet && ((below && overlap && similar) || beside);
        }
        if !joined {
            block += 1;
        }
        numbers.push(block as usize);
        previous = Some((top, base, x0, x1, size));
    }
    numbers
}

/// Text của một trang theo thứ tự content stream, mỗi dòng kết thúc bằng xuống dòng.
pub fn stream_text(chunks: &[OdlChunk]) -> Result<String, OdlSchemaError> {
    let mut out = String::new();
    for line in stream_lines(chunks)? {
        for (_, text) in &line {
            out.push_str(text);
        }
        out.push('\n');
    }
    Ok(out)
}

/// Từ của một dòng: cắt tại khoảng trắng của text đã ghép, không tại ranh giới chunk.
pub fn line_words(line: &Line) -> Vec<(String, BBox)> {
    let mut chars: Vec<(char, Option<(f64, f64, f64, f64)>)> = Vec::new();
    for (chunk, text) in line {
        let prefix_len = text.chars().count() - chunk.text_len();
        for ch in text.chars().take(prefix_len) {
            chars.push((ch, None));
        }
        for (ch, (x0, x1)) in chunk.text.chars().zip(chunk.char_boxes()) {
            chars.push((ch, Some((x0, chunk.bbox[1], x1, chunk.bbox[3]))));
        }
    }
    chars.push((' ', None));
    let mut words = Vec::new();
    let mut current: Vec<(char, (f64, f64, f64, f64))> = Vec::new();
    for (ch, geometry) in chars {
        if crate::pystr::isspace(ch) {
            if !current.is_empty() {
                let text: String = current.iter().map(|(c, _)| *c).collect();
                let bbox = [
                    current.iter().map(|(_, g)| g.0).fold(f64::INFINITY, f64::min),
                    current.iter().map(|(_, g)| g.1).fold(f64::INFINITY, f64::min),
                    current.iter().map(|(_, g)| g.2).fold(f64::NEG_INFINITY, f64::max),
                    current.iter().map(|(_, g)| g.3).fold(f64::NEG_INFINITY, f64::max),
                ];
                words.push((text, bbox));
                current.clear();
            }
        } else {
            current.push((ch, geometry.unwrap_or((0.0, 0.0, 0.0, 0.0))));
        }
    }
    words
}

/// Tách chunk thành từ tại khoảng trắng, bbox theo vị trí ký tự.
pub fn chunk_words(chunk: &OdlChunk) -> Vec<(String, BBox)> {
    let boxes = chunk.char_boxes();
    let chars: Vec<char> = chunk.text.chars().collect();
    let mut words = Vec::new();
    let mut start: Option<usize> = None;
    for index in 0..=chars.len() {
        let ch = chars.get(index).copied().unwrap_or(' ');
        if crate::pystr::isspace(ch) {
            if let Some(s) = start.take() {
                let text: String = chars[s..index].iter().collect();
                words.push((text, [boxes[s].0, chunk.bbox[1], boxes[index - 1].1, chunk.bbox[3]]));
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    words
}
