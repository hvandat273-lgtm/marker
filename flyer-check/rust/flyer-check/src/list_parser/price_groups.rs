//! Nhóm giá theo cửa hàng của một trang List (người dùng chốt 2026-10-08).
//!
//! Dưới mã cửa hàng trên lưới có ký hiệu nhóm `①Ａ`/`②Ａ`/`③Ａ` (chữ Ａ/Ｂ là mẫu ngày 日替り), và bảng
//! 差替え価格 ghi giá từng nhóm: nhãn `①店のみ` ở đầu cột, giá chưa thuế `98円` và `(105円)` cùng cột ngay
//! dưới. Chữ ODL đọc ra bị xáo thứ tự (nhãn `②③①`, giá `98 99 108`) nên ghép nhãn–giá và mã–ký hiệu
//! theo toạ độ, không theo thứ tự chữ. Ký hiệu số đứng một mình (`①`) không thuộc luật này.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::geometry::BBox;
use crate::normalize::to_int;

static LABEL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([①-⑳])店のみ$").unwrap());
static YEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\()?([\d,]+)円(\))?$").unwrap());
static MARK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[①-⑳][Ａ-ＺA-Z]$").unwrap());
/// Đọc thô (`list-alloc`, người dùng 2026-10-27 「áp dụng quy luật lấy giá ở hệ thống cũ」): nhận cả dấu nhóm không kèm chữ
/// (`①` dưới mã cửa hàng, vd 1114 0006-01 ①店のみ 348円). Hệ thống kiểm vẫn chỉ nhận dấu có chữ (`MARK_RE`).
static BARE_MARK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[①-⑳]$").unwrap());

/// Giá nằm dưới nhãn nhóm tối đa bấy nhiêu pt (thật: 13–35pt).
const PRICE_BELOW_MAX: f64 = 45.0;
/// Bề rộng một cột của bảng 差替え価格 tính từ mép trái nhãn (thật: ~64pt).
const COLUMN_WIDTH: f64 = 70.0;
/// Ký hiệu nằm dưới mã cửa hàng tối đa bấy nhiêu pt (thật: ~12.5pt, một ô cao ~28.5pt).
const MARK_BELOW_MAX: f64 = 20.0;
/// Lệch tâm ngang tối đa giữa ký hiệu và mã cửa hàng (thật: ~0.2pt).
const MARK_X_TOLERANCE: f64 = 6.0;

fn center_x(bbox: &BBox) -> f64 {
    (bbox[0] + bbox[2]) / 2.0
}

/// Bảng 差替え価格: `(nhóm, giá chưa thuế, giá có thuế)` theo thứ tự nhóm. Nhãn không có giá bằng 円 bên
/// dưới (vd `①店のみ 20.0%引`) thì bỏ. Toạ độ trang như `PageSpace::box_of`: gốc ở mép trên, y tăng xuống
/// dưới, `bbox = [trái, trên, phải, dưới]`.
pub fn group_prices(words: &[(String, BBox)]) -> Vec<(String, Option<i64>, Option<i64>)> {
    let labels: Vec<(String, BBox)> =
        words.iter().filter_map(|(text, bbox)| LABEL_RE.captures(text).map(|c| (c[1].to_string(), *bbox))).collect();
    let mut out: BTreeMap<String, (Option<i64>, Option<i64>)> = BTreeMap::new();
    for (group, label) in &labels {
        // Cột của nhãn: từ mép trái nhãn tới mép trái nhãn kế bên phải cùng hàng.
        let right = labels
            .iter()
            .filter(|(_, other)| (other[1] - label[1]).abs() < 3.0 && other[0] > label[0] + 1.0)
            .map(|(_, other)| other[0])
            .fold(label[0] + COLUMN_WIDTH, f64::min);
        let (mut ex, mut inc): (Option<(f64, i64)>, Option<(f64, i64)>) = (None, None);
        for (text, bbox) in words {
            let Some(c) = YEN_RE.captures(text) else { continue };
            let x = center_x(bbox);
            let gap = bbox[1] - label[3];
            if x < label[0] - 4.0 || x >= right - 4.0 || !(0.0..=PRICE_BELOW_MAX).contains(&gap) {
                continue;
            }
            let Some(value) = to_int(Some(&c[2])) else { continue };
            let slot = if c.get(1).is_some() && c.get(3).is_some() { &mut inc } else { &mut ex };
            // Gần nhãn nhất thắng.
            if slot.is_none_or(|(best, _)| gap < best) {
                *slot = Some((gap, value));
            }
        }
        if ex.is_some() || inc.is_some() {
            let entry = out.entry(group.clone()).or_default();
            entry.0 = entry.0.or(ex.map(|v| v.1));
            entry.1 = entry.1.or(inc.map(|v| v.1));
        }
    }
    out.into_iter().map(|(group, (ex, inc))| (group, ex, inc)).collect()
}

/// Ký hiệu nhóm dưới từng mã cửa hàng: `202` → `②Ａ`. `boxes` là bbox mã cửa hàng của lưới.
pub fn store_marks(words: &[(String, BBox)], boxes: &[(String, BBox)]) -> BTreeMap<String, String> {
    store_marks_with(words, boxes, false)
}

/// Như `store_marks`; `bare` = nhận thêm dấu không kèm chữ (`①`), chỉ dùng khi đọc thô.
pub fn store_marks_with(words: &[(String, BBox)], boxes: &[(String, BBox)], bare: bool) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (text, mark) in words.iter().filter(|(text, _)| MARK_RE.is_match(text) || (bare && BARE_MARK_RE.is_match(text))) {
        let owner = boxes
            .iter()
            .filter(|(_, code)| (center_x(code) - center_x(mark)).abs() <= MARK_X_TOLERANCE)
            .map(|(store, code)| (store, mark[1] - code[3]))
            .filter(|(_, gap)| (0.0..=MARK_BELOW_MAX).contains(gap))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((store, _)) = owner {
            out.insert(store.clone(), text.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chiều cao trang List (A4 ngang).
    const PAGE_HEIGHT: f64 = 595.32;

    /// `bbox` lấy nguyên từ JSON ODL (toạ độ PDF, y tăng lên trên), lật như `PageSpace::box_of`.
    fn w(text: &str, [left, bottom, right, top]: [f64; 4]) -> (String, BBox) {
        (text.to_string(), [left, PAGE_HEIGHT - top, right, PAGE_HEIGHT - bottom])
    }

    /// Toạ độ thật trang 1 của 1024号YO202609171200.pdf (0317-00 若鶏モモ肉).
    fn page_0317() -> Vec<(String, BBox)> {
        vec![
            w("(税込：106円)", [217.6, 314.2, 273.6, 324.2]),
            w("①店のみ", [67.9, 203.6, 103.5, 212.6]),
            w("②店のみ", [131.4, 203.6, 166.9, 212.6]),
            w("③店のみ", [196.6, 203.6, 232.1, 212.6]),
            w("98円", [97.3, 181.3, 115.3, 190.3]),
            w("99円", [160.8, 181.3, 178.8, 190.3]),
            w("108円", [220.3, 181.3, 242.8, 190.3]),
            w("(105円)", [87.1, 169.1, 116.9, 177.6]),
            w("(106円)", [150.6, 169.1, 180.3, 177.6]),
            w("(116円)", [214.7, 169.1, 244.4, 177.6]),
            w("Ａ店のみ", [68.8, 122.2, 102.5, 131.2]),
        ]
    }

    #[test]
    fn three_groups_pair_by_column() {
        let got = group_prices(&page_0317());
        assert_eq!(
            got,
            vec![
                ("①".to_string(), Some(98), Some(105)),
                ("②".to_string(), Some(99), Some(106)),
                ("③".to_string(), Some(108), Some(116)),
            ]
        );
    }

    /// 1031号YO202610011400.pdf trang 1 (0267-02 若鶏手羽元): chỉ có ② và ③.
    #[test]
    fn missing_first_group() {
        let words = vec![
            w("②店のみ", [131.4, 203.6, 166.9, 212.6]),
            w("③店のみ", [196.6, 203.6, 232.1, 212.6]),
            w("78円", [160.8, 181.3, 178.8, 190.3]),
            w("88円", [224.8, 181.3, 242.8, 190.3]),
            w("(84円)", [154.8, 169.1, 180.3, 177.6]),
            w("(95円)", [218.9, 169.1, 244.3, 177.6]),
        ];
        assert_eq!(group_prices(&words), vec![("②".to_string(), Some(78), Some(84)), ("③".to_string(), Some(88), Some(95))]);
    }

    /// 0318-00: `①店のみ` chỉ có `20.0%引` → không có giá nhóm bằng 円.
    #[test]
    fn discount_only_group_is_skipped() {
        let words = vec![w("①店のみ", [67.9, 203.6, 103.5, 212.6]), w("20.0%引", [80.0, 181.3, 115.3, 190.3])];
        assert!(group_prices(&words).is_empty());
    }

    /// Ký hiệu thuộc mã ngay trên nó trong cùng ô, không phải mã của hàng dưới (lỗi bản nháp 2026-10-08:
    /// ký hiệu hàng 201–217 bị gán sang hàng 218–238).
    #[test]
    fn marks_attach_to_code_above() {
        let boxes = vec![
            w("201", [388.4, 515.9, 398.9, 522.8]),
            w("202", [414.0, 515.9, 424.4, 522.8]),
            w("218", [388.4, 487.3, 398.9, 494.3]),
            w("219", [414.0, 487.3, 424.4, 494.3]),
            w("259", [745.4, 458.9, 755.9, 465.8]),
            w("270", [516.0, 430.3, 526.4, 437.3]),
        ];
        let mut words = boxes.clone();
        words.extend([
            w("下板橋", [408.7, 506.4, 429.6, 513.3]),
            // 201 tô xám, không có ký hiệu.
            w("②Ａ", [414.2, 497.3, 424.5, 503.3]),
            w("②Ａ", [388.7, 468.8, 399.0, 474.8]),
            w("③Ａ", [414.2, 468.8, 424.5, 474.8]),
            w("①Ａ", [745.7, 440.3, 756.0, 446.3]),
            w("③Ａ", [516.2, 411.8, 526.5, 417.8]),
            // `①` đứng một mình không thuộc luật.
            w("①", [388.7, 440.3, 399.0, 446.3]),
        ]);
        let got = store_marks(&words, &boxes);
        let want: BTreeMap<String, String> = [("202", "②Ａ"), ("218", "②Ａ"), ("219", "③Ａ"), ("259", "①Ａ"), ("270", "③Ａ")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        assert_eq!(got, want);
    }
}
