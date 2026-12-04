//! Ô 「広告実施店」 trên tờ rơi: danh sách cửa hàng mà tờ rơi này phát hành.
//!
//! Luật nghiệp vụ (người dùng chốt 2026-09-24): với mỗi mã List, đếm cửa hàng in trong ô này
//! mà trên lưới List của mã đó **không bị tô xám** — 0 → tờ rơi này không đăng mã đó,
//! 1 → nghi lỗi nhập bản gốc, cần xác nhận, ≥2 → bắt buộc đăng.
//!
//! Hai dạng ô đã gặp: tên + số điện thoại (0815: `千 住 03（3881）1611`) và bảng chỉ có tên
//! (1010 mặt B, ~71 cửa hàng, chữ giãn cách `八 千 代 台`). Mặt không in ô (`裏面の広告実施店…`)
//! dùng ô của mặt kia.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::inventory::block_units;
use super::parse::ProofDocument;
use crate::geometry::BBox;
use crate::models::ListRecord;
use crate::normalize::{compact_name, is_japanese_char, nfkc};

static PHONE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"0\d{1,4}\s*[（(]\s*\d{2,4}\s*[)）]\s*\d{3,4}").unwrap());
static HINT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[（(]([^()（）]*)[)）]").unwrap());
/// Chữ của khung/tiêu đề/chú thích trong ô — không phải tên cửa hàng.
/// Gồm cả ghi chú biên tập dán cạnh ô (`内容確認 願います。`, `写真指定`).
const NOT_A_STORE: [&str; 15] = [
    "広告実施店", "確認", "ください", "間違え", "実施", "セール", "チラシ", "ヨーク", "ホームページ", "営業時間", "ポイント", "こちら", "願い",
    "指定", "内容",
];
/// Khoảng trống dọc lớn hơn mức này thì coi là hết ô.
const MAX_GAP: f64 = 30.0;
/// Dải cột quanh tiêu đề dùng để gom tên cửa hàng.
const COLUMN_PAD: f64 = 30.0;
const MAX_NAME_CHARS: usize = 12;
/// Tên cửa hàng ngắn nhất (`中町`); chữ lẻ một ký tự là mảnh vụn của khối bên cạnh.
const MIN_NAME_CHARS: usize = 2;
/// Tên cửa hàng không lấn ra ngoài mép trái/phải của tiêu đề ô quá mức này.
const EDGE_PAD: f64 = 10.0;
/// Sai số x cho phép khi so bề rộng ô tên.
const COLUMN_JOIN: f64 = 3.0;
/// Chênh lệch tâm y tối đa giữa các chữ của cùng một dòng tên.
const ROW_TOLERANCE: f64 = 3.0;
/// Số điện thoại tối thiểu để một cụm được coi là bảng 広告実施店 (khi tiêu đề không phải chữ).
const MIN_PHONE_CELLS: usize = 6;
/// Khoảng cách tối đa giữa hai ô điện thoại của cùng một bảng.
const PHONE_CLUSTER_GAP: f64 = 25.0;
/// Chiều cao dòng tên cửa hàng nằm trên dòng số điện thoại đầu tiên.
const NAME_ROW_ABOVE: f64 = 12.0;
/// Số tên cửa hàng (theo từ điển lưới List) tối thiểu để một cụm được coi là bảng 広告実施店.
const MIN_DICT_HITS: usize = 4;
/// Khoảng cách tối đa giữa hai tên cửa hàng của cùng một bảng.
const DICT_CLUSTER_GAP: f64 = 30.0;
/// Hai chữ cách nhau hơn mức này trên cùng một dòng thì thuộc hai đoạn chữ khác nhau.
const SEGMENT_GAP: f64 = 60.0;
/// Số điện thoại nằm tối đa bao xa dưới tên cửa hàng cuối của bảng.
const PHONE_BELOW: f64 = 16.0;
/// Tên cửa hàng nằm tối đa bao xa phía trên số điện thoại của nó.
const NAME_ABOVE: f64 = 18.0;
/// Dòng có các chữ này là câu chú thích (cửa hàng *không* áp dụng…), không phải bảng cửa hàng.
const NOTE_MARKERS: [&str; 8] = ["店では", "実施して", "実施いたし", "別チラシ", "除き", "休業", "閉店", "取り扱い"];
/// Bề rộng ô tên tối thiểu khi ô không có word nhiều chữ nào.
const DEFAULT_CELL_WIDTH: f64 = 36.0;

#[derive(Clone, Debug)]
pub struct StoreEntry {
    /// Tên in trên tờ rơi, đã bỏ khoảng trắng giãn chữ (`八千代台`).
    pub name: String,
    /// Chú thích trong ngoặc (`平和台(千葉県)` → `千葉県`), dùng để phân biệt.
    pub hint: String,
    pub bbox: BBox,
}

#[derive(Clone, Debug)]
pub struct StoreBox {
    pub source_file: String,
    pub page: i64,
    /// Vùng bao tiêu đề và mọi tên cửa hàng đã đọc.
    pub bbox: BBox,
    pub entries: Vec<StoreEntry>,
    /// Bbox các khối chữ thuộc ô (để loại khỏi chiều tờ rơi → List).
    pub blocks: Vec<BBox>,
    /// Câu chú thích dài trong ô, ví dụ `…店ではこのセールは実施いたしません。`.
    pub notes: Vec<String>,
    /// Dấu hiệu đọc chưa chắc (số tên lệch số điện thoại/số tên tìm thấy) → một dòng ②.
    pub warnings: Vec<String>,
}

fn union(a: BBox, b: BBox) -> BBox {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Bỏ khoảng trắng giãn chữ và ký tự chọn biến thể (IVS, `逗\u{e0100}`).
fn despace(text: &str) -> String {
    nfkc(text)
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '|' && !matches!(*c, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}'))
        .collect()
}

/// Tên cửa hàng trong một đoạn chữ (đã bỏ số điện thoại); `None` nếu không giống tên.
fn store_name(segment: &str) -> Option<(String, String)> {
    let text = despace(segment);
    let hint = HINT_RE.captures(&text).map(|c| c[1].to_string()).unwrap_or_default();
    let name = HINT_RE.replace_all(&text, "").trim_matches(|c: char| "・、,.。:：".contains(c)).to_string();
    let chars = name.chars().count();
    if chars < MIN_NAME_CHARS
        || chars > MAX_NAME_CHARS
        || !name.chars().any(is_japanese_char)
        || name.chars().any(|c| c.is_ascii_digit() || c == '¥' || c == '円')
    {
        return None;
    }
    if NOT_A_STORE.iter().any(|w| name.contains(w)) {
        return None;
    }
    Some((name, hint))
}

/// Khối chữ dài trong ô (chú thích `…ではこのセールは実施いたしません`, bản quyền) — không phải tên.
fn is_note(text: &str) -> bool {
    let flat = despace(text);
    flat.contains('©') || (flat.chars().count() > MAX_NAME_CHARS && !PHONE_RE.is_match(&flat))
}

/// Bề rộng một ô tên: word nhiều chữ dài nhất (tên liền hoặc số điện thoại chiếm trọn ô).
fn cell_width(words: &[&super::parse::Word]) -> f64 {
    words
        .iter()
        .filter(|w| despace(&w.text).chars().count() >= 2)
        .map(|w| w.bbox[2] - w.bbox[0])
        .fold(0.0, f64::max)
        .max(DEFAULT_CELL_WIDTH)
}

/// Gom word theo dòng (tâm y), rồi trong mỗi dòng ghép từ trái sang phải thành từng ô tên:
/// tên căn đều hai đầu không bao giờ rộng hơn một ô.
fn cells_of(words: &[&super::parse::Word]) -> Vec<(String, BBox)> {
    let width = cell_width(words) + COLUMN_JOIN;
    let mut sorted: Vec<&super::parse::Word> = words.to_vec();
    sorted.sort_by(|a, b| ((a.bbox[1] + a.bbox[3]) / 2.0).partial_cmp(&((b.bbox[1] + b.bbox[3]) / 2.0)).unwrap_or(std::cmp::Ordering::Equal));
    let mut rows: Vec<Vec<&super::parse::Word>> = Vec::new();
    for word in sorted {
        let cy = (word.bbox[1] + word.bbox[3]) / 2.0;
        match rows.last_mut() {
            Some(row) if (cy - (row[0].bbox[1] + row[0].bbox[3]) / 2.0).abs() <= ROW_TOLERANCE => row.push(word),
            _ => rows.push(vec![word]),
        }
    }
    let mut cells = Vec::new();
    for mut row in rows {
        row.sort_by(|a, b| a.bbox[0].partial_cmp(&b.bbox[0]).unwrap_or(std::cmp::Ordering::Equal));
        let mut current: Vec<&super::parse::Word> = Vec::new();
        for word in row {
            if let Some(first) = current.first() {
                if word.bbox[2] - first.bbox[0] > width {
                    cells.push(current.drain(..).collect::<Vec<_>>());
                }
            }
            current.push(word);
        }
        if !current.is_empty() {
            cells.push(current);
        }
    }
    cells
        .into_iter()
        .map(|cell| (cell.iter().map(|w| w.text.as_str()).collect::<String>(), cell.iter().map(|w| w.bbox).reduce(union).unwrap()))
        .collect()
}

/// Đọc tên cửa hàng trong vùng bảng: word nằm trong `region`, trừ các vùng `excluded`.
fn read_entries(page: &super::parse::ProofPage, region: BBox, excluded: &[BBox]) -> Vec<StoreEntry> {
    let words: Vec<&super::parse::Word> = page
        .words
        .iter()
        .filter(|w| {
            let (cx, cy) = ((w.bbox[0] + w.bbox[2]) / 2.0, (w.bbox[1] + w.bbox[3]) / 2.0);
            region[0] - 1.0 <= cx
                && cx <= region[2] + 1.0
                && region[1] - 1.0 <= cy
                && cy <= region[3] + 1.0
                && !excluded.iter().any(|n| n[0] <= cx && cx <= n[2] && n[1] <= cy && cy <= n[3])
        })
        .collect();
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for (text, bbox) in cells_of(&words) {
        for piece in PHONE_RE.split(&text) {
            if let Some((name, hint)) = store_name(piece) {
                if seen.insert(compact_name(&name)) {
                    entries.push(StoreEntry { name, hint, bbox });
                }
            }
        }
    }
    entries
}

/// Ô có tiêu đề 「広告実施店」 là chữ: đi xuống dưới tiêu đề tới khoảng trống lớn.
fn anchored_box(doc: &ProofDocument, page: &super::parse::ProofPage, units: &[(BBox, Vec<String>)]) -> Option<StoreBox> {
    let anchors: Vec<BBox> = units
        .iter()
        .filter(|(_, lines)| {
            let text = despace(&lines.join(""));
            text.contains("広告実施店") && !text.contains("裏面")
        })
        .map(|(bbox, _)| *bbox)
        .collect();
    if anchors.is_empty() {
        return None;
    }
    let head = anchors.iter().copied().reduce(union).unwrap();
    let (x0, x1) = (head[0] - COLUMN_PAD, head[2] + COLUMN_PAD);
    let mut below: Vec<&(BBox, Vec<String>)> = units
        .iter()
        .filter(|(bbox, _)| {
            let cx = (bbox[0] + bbox[2]) / 2.0;
            x0 <= cx
                && cx <= x1
                && bbox[0] >= head[0] - EDGE_PAD
                && bbox[2] <= head[2] + EDGE_PAD
                && bbox[1] >= head[1] - 2.0
                && !anchors.contains(bbox)
        })
        .collect();
    below.sort_by(|a, b| a.0[1].partial_cmp(&b.0[1]).unwrap_or(std::cmp::Ordering::Equal));
    let mut found = StoreBox {
        source_file: doc.name(),
        page: page.page_no,
        bbox: head,
        entries: Vec::new(),
        blocks: anchors.clone(),
        notes: Vec::new(),
        warnings: Vec::new(),
    };
    // 1. Phạm vi ô: đi xuống dưới tiêu đề, dừng ở khoảng trống lớn.
    let mut bottom = head[3];
    let mut notes: Vec<BBox> = Vec::new();
    let mut region: Option<BBox> = None;
    for (bbox, lines) in below {
        if bbox[1] > bottom + MAX_GAP {
            break;
        }
        let text = lines.join(" ");
        if is_note(&text) {
            if despace(&text).contains("実施") {
                found.notes.push(text.trim().to_string());
            }
            notes.push(*bbox);
            continue;
        }
        let plausible = PHONE_RE.is_match(&text) || PHONE_RE.split(&text).any(|piece| store_name(piece).is_some());
        if !plausible {
            // Chữ không phải tên (giá, câu quảng cáo…) — không kéo dài ô qua nó.
            continue;
        }
        bottom = bottom.max(bbox[3]);
        region = Some(region.map_or(*bbox, |r| union(r, *bbox)));
        found.blocks.push(*bbox);
    }
    let region = region?;
    found.bbox = union(head, region);
    // 2. Word trong vùng tên (trừ tiêu đề và chú thích), ghép theo cột × dòng.
    let excluded: Vec<BBox> = notes.iter().chain(&anchors).copied().collect();
    found.entries = read_entries(page, region, &excluded);
    Some(found)
}

/// Tiêu đề bảng không phải chữ (vẽ bằng hình/nét, như 1017 mặt A): nhận bảng qua cụm các ô
/// có số điện thoại nằm sát nhau. Cần ít nhất `MIN_PHONE_CELLS` số điện thoại để không nhầm
/// với số liên hệ lẻ trên trang.
fn phone_cluster_box(doc: &ProofDocument, page: &super::parse::ProofPage, units: &[(BBox, Vec<String>)]) -> Option<StoreBox> {
    let phones: Vec<(BBox, usize)> = units
        .iter()
        .map(|(bbox, lines)| (*bbox, PHONE_RE.find_iter(&lines.join(" ")).count()))
        .filter(|(_, count)| *count > 0)
        .collect();
    let near = |a: &BBox, b: &BBox| {
        let dx = (a[0] - b[2]).max(b[0] - a[2]).max(0.0);
        let dy = (a[1] - b[3]).max(b[1] - a[3]).max(0.0);
        dx <= PHONE_CLUSTER_GAP && dy <= PHONE_CLUSTER_GAP
    };
    let mut group: Vec<usize> = (0..phones.len()).collect();
    for i in 0..phones.len() {
        for j in 0..i {
            if near(&phones[i].0, &phones[j].0) {
                let (gi, gj) = (group[i], group[j]);
                for g in group.iter_mut() {
                    if *g == gi {
                        *g = gj;
                    }
                }
            }
        }
    }
    let best = group
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|g| {
            let members: Vec<usize> = (0..phones.len()).filter(|i| group[*i] == g).collect();
            (members.iter().map(|i| phones[*i].1).sum::<usize>(), members)
        })
        .max_by_key(|(count, _)| *count)?;
    if best.0 < MIN_PHONE_CELLS {
        return None;
    }
    let cluster = best.1.iter().map(|i| phones[*i].0).reduce(union)?;
    // Tên nằm ngay trên số điện thoại: nới vùng lên trên một dòng tên.
    let region = [cluster[0] - 2.0, cluster[1] - NAME_ROW_ABOVE, cluster[2] + 2.0, cluster[3] + 2.0];
    let mut found = StoreBox {
        source_file: doc.name(),
        page: page.page_no,
        bbox: region,
        entries: read_entries(page, region, &[]),
        blocks: units.iter().map(|(b, _)| *b).filter(|b| inside(b, &region)).collect(),
        notes: Vec::new(),
        warnings: Vec::new(),
    };
    found.bbox = found.blocks.iter().copied().fold(region, union);
    Some(found)
}

/// Một đoạn chữ liền trên một dòng: ký tự (đã bỏ khoảng trắng) kèm bbox ước lượng của từng ký tự.
struct Segment {
    chars: Vec<char>,
    boxes: Vec<BBox>,
}

fn center(b: &BBox) -> (f64, f64) {
    ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
}

/// Các đoạn chữ của trang: word gom theo dòng (tâm y), trong dòng cắt đoạn ở khoảng trống lớn.
/// Chữ giãn cách (`梅　　島`) vẫn nằm chung một đoạn.
fn page_segments(page: &super::parse::ProofPage) -> Vec<Segment> {
    let mut words: Vec<&super::parse::Word> = page.words.iter().collect();
    words.sort_by(|a, b| center(&a.bbox).1.partial_cmp(&center(&b.bbox).1).unwrap_or(std::cmp::Ordering::Equal));
    let mut rows: Vec<Vec<&super::parse::Word>> = Vec::new();
    for word in words {
        let cy = center(&word.bbox).1;
        match rows.last_mut() {
            Some(row) if (cy - center(&row[0].bbox).1).abs() <= ROW_TOLERANCE => row.push(word),
            _ => rows.push(vec![word]),
        }
    }
    let mut segments = Vec::new();
    for mut row in rows {
        row.sort_by(|a, b| a.bbox[0].partial_cmp(&b.bbox[0]).unwrap_or(std::cmp::Ordering::Equal));
        let mut current = Segment { chars: Vec::new(), boxes: Vec::new() };
        let mut right = f64::NEG_INFINITY;
        for word in row {
            if !current.chars.is_empty() && word.bbox[0] - right > SEGMENT_GAP {
                segments.push(std::mem::replace(&mut current, Segment { chars: Vec::new(), boxes: Vec::new() }));
            }
            let chars: Vec<char> = despace(&word.text).chars().collect();
            let step = (word.bbox[2] - word.bbox[0]) / chars.len().max(1) as f64;
            for (i, ch) in chars.into_iter().enumerate() {
                let x0 = word.bbox[0] + step * i as f64;
                current.chars.push(ch);
                current.boxes.push([x0, word.bbox[1], x0 + step, word.bbox[3]]);
            }
            right = right.max(word.bbox[2]);
        }
        if !current.chars.is_empty() {
            segments.push(current);
        }
    }
    segments
}

/// Tên lưới List dạng so khớp: NFKC, bỏ khoảng trắng, bỏ tiền tố `P`/`Ｐ` (cửa hàng ヨークプライス).
fn dictionary_key(name: &str) -> Vec<char> {
    let text: String = despace(name).chars().filter(|c| !c.is_ascii_punctuation()).collect();
    text.strip_prefix('P').or_else(|| text.strip_prefix('p')).unwrap_or(&text).chars().collect()
}

/// Tên cửa hàng (theo từ điển lưới List) tìm thấy trên trang: (mã, bbox).
fn dictionary_hits(segments: &[Segment], grid_names: &BTreeMap<String, String>) -> Vec<(String, BBox)> {
    let mut names: Vec<(String, Vec<char>)> =
        grid_names.iter().map(|(code, name)| (code.clone(), dictionary_key(name))).filter(|(_, key)| key.len() >= MIN_NAME_CHARS).collect();
    names.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    let mut hits = Vec::new();
    for segment in segments {
        let text: String = segment.chars.iter().collect();
        if NOTE_MARKERS.iter().any(|m| text.contains(m)) {
            continue;
        }
        let mut i = 0;
        while i < segment.chars.len() {
            let found = names.iter().find(|(_, key)| segment.chars[i..].starts_with(key));
            match found {
                Some((code, key)) => {
                    // `磯子・大倉山店では…`: tên đứng trước 「店」/「・」 là câu chú thích (có thể
                    // xuống dòng nên không bắt được bằng NOTE_MARKERS), không phải bảng cửa hàng.
                    let next = segment.chars.get(i + key.len());
                    if !matches!(next, Some('店') | Some('・')) {
                        let bbox = segment.boxes[i..i + key.len()].iter().copied().reduce(union).unwrap();
                        hits.push((code.clone(), bbox));
                    }
                    i += key.len();
                }
                None => i += 1,
            }
        }
    }
    hits
}

fn gap_between(a: &BBox, b: &BBox) -> (f64, f64) {
    ((a[0] - b[2]).max(b[0] - a[2]).max(0.0), (a[1] - b[3]).max(b[1] - a[3]).max(0.0))
}

/// Cụm dày nhất các tên cửa hàng: (vùng, số mã khác nhau).
fn densest_cluster(hits: &[(String, BBox)]) -> Option<(BBox, usize)> {
    let mut group: Vec<usize> = (0..hits.len()).collect();
    for i in 0..hits.len() {
        for j in 0..i {
            let (dx, dy) = gap_between(&hits[i].1, &hits[j].1);
            if dx <= DICT_CLUSTER_GAP && dy <= DICT_CLUSTER_GAP && group[i] != group[j] {
                let (from, to) = (group[i], group[j]);
                group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
            }
        }
    }
    group
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|g| {
            let members: Vec<&(String, BBox)> = (0..hits.len()).filter(|i| group[*i] == g).map(|i| &hits[i]).collect();
            let codes: BTreeSet<&String> = members.iter().map(|(c, _)| c).collect();
            (members.iter().map(|(_, b)| *b).reduce(union).unwrap(), codes.len())
        })
        .max_by_key(|(_, count)| *count)
}

/// Ký tự của các đoạn nằm trong `region`, theo từng đoạn.
fn chars_in(segments: &[Segment], region: &BBox) -> Vec<Vec<(char, BBox)>> {
    segments
        .iter()
        .map(|seg| {
            seg.chars
                .iter()
                .zip(&seg.boxes)
                .filter(|(_, b)| {
                    let (cx, cy) = center(b);
                    region[0] <= cx && cx <= region[2] && region[1] <= cy && cy <= region[3]
                })
                .map(|(c, b)| (*c, *b))
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .collect()
}

/// Dải x của từng cột số điện thoại: các số cùng cột chồng nhau theo x nên gộp lại; cột khác nhau
/// không chồng nhau. Lấy từ mọi số của ô nên ô trống cuối bảng vẫn giữ được ranh giới cột.
fn phone_columns(phones: &[BBox]) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = phones.iter().map(|p| (p[0], p[2])).collect();
    spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut columns: Vec<(f64, f64)> = Vec::new();
    for (a, b) in spans {
        match columns.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => columns.push((a, b)),
        }
    }
    columns
}

/// Tên cửa hàng của từng số điện thoại: dòng chữ ngay trên số, trong dải ±12pt quanh số nhưng
/// không vượt quá giữa khe với cột số bên cạnh. Ô xếp cột sát (1017 最終 mặt B: khe ~7pt, tên giãn
/// chữ đúng bằng bề rộng số) mà lấy đủ ±12pt thì dính chữ mép của hai cột bên (`橋小豆沢保`).
/// Trả về (tên đọc được, cảnh báo cho số không đọc được tên).
fn names_above_phones(all: &[(char, BBox)], phones: &[BBox]) -> (Vec<StoreEntry>, Vec<String>) {
    let columns = phone_columns(phones);
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut seen = BTreeSet::new();
    for phone in phones {
        let pcx = (phone[0] + phone[2]) / 2.0;
        let col = columns.iter().position(|c| c.0 - 0.5 <= pcx && pcx <= c.1 + 0.5).unwrap_or(0);
        let left = if col > 0 { (columns[col - 1].1 + columns[col].0) / 2.0 } else { f64::NEG_INFINITY };
        let right = if col + 1 < columns.len() { (columns[col].1 + columns[col + 1].0) / 2.0 } else { f64::INFINITY };
        let (px0, px1, py0) = ((phone[0] - 12.0).max(left), (phone[2] + 12.0).min(right), phone[1]);
        let above: Vec<&(char, BBox)> = all
            .iter()
            .filter(|(c, b)| {
                let (cx, cy) = center(b);
                !c.is_ascii_digit() && px0 <= cx && cx <= px1 && cy < py0 - 0.5 && cy >= py0 - NAME_ABOVE
            })
            .collect();
        let nearest = above.iter().map(|(_, b)| center(b).1).fold(f64::NEG_INFINITY, f64::max);
        let mut row: Vec<&&(char, BBox)> = above.iter().filter(|(_, b)| nearest - center(b).1 <= ROW_TOLERANCE + 1.0).collect();
        row.sort_by(|a, b| a.1[0].partial_cmp(&b.1[0]).unwrap_or(std::cmp::Ordering::Equal));
        let text: String = row.iter().map(|(c, _)| *c).collect();
        match store_name(&text) {
            Some((name, hint)) => {
                if seen.insert(compact_name(&name)) {
                    let bbox = row.iter().map(|(_, b)| *b).fold(*phone, union);
                    entries.push(StoreEntry { name, hint, bbox });
                }
            }
            None => warnings.push(format!("không đọc được tên cửa hàng trên số điện thoại ở {:?}", phone.map(|v| v.round()))),
        }
    }
    (entries, warnings)
}

/// Bảng 広告実施店 tìm theo **tên cửa hàng của lưới List**, không phụ thuộc bố cục: không cần tiêu
/// đề là chữ, bảng xếp ngang hay dọc, có hay không có số điện thoại.
///
/// Có số điện thoại thì mỗi số là một cửa hàng và tên là dòng chữ ngay trên nó, giới hạn trong
/// cột của số đó (`names_above_phones`); không có thì ghép tên theo ô như bảng chỉ có tên.
fn dictionary_box(doc: &ProofDocument, page: &super::parse::ProofPage, grid_names: &BTreeMap<String, String>) -> Option<StoreBox> {
    let segments = page_segments(page);
    let hits = dictionary_hits(&segments, grid_names);
    let (cluster, found_codes) = densest_cluster(&hits)?;
    if found_codes < MIN_DICT_HITS {
        return None;
    }
    let region = [cluster[0] - 6.0, cluster[1] - 2.0, cluster[2] + 6.0, cluster[3] + PHONE_BELOW];
    // Số điện thoại trong vùng.
    let mut phones: Vec<BBox> = Vec::new();
    for run in chars_in(&segments, &region) {
        let text: String = run.iter().map(|(c, _)| *c).collect();
        let offsets: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        for m in PHONE_RE.find_iter(&text) {
            let (a, b) = (offsets.iter().position(|o| *o == m.start()).unwrap(), offsets.iter().position(|o| *o == m.end()).unwrap_or(run.len()));
            phones.push(run[a..b].iter().map(|(_, bx)| *bx).reduce(union).unwrap());
        }
    }
    let mut warnings = Vec::new();
    let entries: Vec<StoreEntry> = if phones.len() >= 3 && phones.len() * 2 >= found_codes {
        let all: Vec<(char, BBox)> = chars_in(&segments, &[region[0] - 20.0, region[1] - NAME_ABOVE, region[2] + 20.0, region[3]]).concat();
        let (entries, missed) = names_above_phones(&all, &phones);
        warnings.extend(missed);
        if entries.len() < phones.len() {
            warnings.push(format!("đọc được {} tên cửa hàng trên {} số điện thoại trong ô 広告実施店", entries.len(), phones.len()));
        }
        entries
    } else {
        // Bảng chỉ có tên: không kéo vùng xuống dưới (dòng chú thích dài ngay dưới bảng làm sai
        // bề rộng ô).
        let names_region = [region[0], region[1], region[2], cluster[3] + 2.0];
        let entries = read_entries(page, names_region, &[]);
        if entries.len() + 2 < found_codes {
            warnings.push(format!("ô 広告実施店 có {found_codes} tên cửa hàng theo lưới List nhưng chỉ đọc được {} tên", entries.len()));
        }
        entries
    };
    Some(StoreBox {
        source_file: doc.name(),
        page: page.page_no,
        bbox: entries.iter().map(|e| e.bbox).fold(region, union),
        entries,
        blocks: vec![region],
        notes: Vec::new(),
        warnings,
    })
}

/// Đọc mọi ô 「広告実施店」 trên các trang của một proof.
///
/// Cách chính: tìm tên cửa hàng của lưới List (`grid_names`) trên trang và lấy cụm dày nhất —
/// không phụ thuộc thiết kế tờ rơi. Chỉ khi không có từ điển (List không có lưới) mới dùng hai
/// cách theo bố cục: tiêu đề 「広告実施店」 là chữ, hoặc cụm số điện thoại.
pub fn extract_store_boxes(doc: &ProofDocument, grid_names: &BTreeMap<String, String>) -> Vec<StoreBox> {
    let mut boxes = Vec::new();
    for page in &doc.pages {
        let units = block_units(page);
        let found = dictionary_box(doc, page, grid_names)
            .filter(|b| !b.entries.is_empty())
            .or_else(|| grid_names.is_empty().then(|| anchored_box(doc, page, &units)).flatten().filter(|b| !b.entries.is_empty()))
            .or_else(|| grid_names.is_empty().then(|| phone_cluster_box(doc, page, &units)).flatten().filter(|b| !b.entries.is_empty()));
        if let Some(found) = found {
            boxes.push(found);
        }
    }
    boxes
}

/// Danh sách cửa hàng do người/AI đọc từ ảnh tờ rơi (`--flyer-stores`): `{"stores": [...]}` hoặc mảng.
/// Dùng khi ô 広告実施店 đọc tự động chưa chắc; thay hẳn kết quả đọc tự động.
pub fn load_flyer_stores(path: &std::path::Path) -> Result<StoreBox, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let payload: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", path.display()))?;
    let items = payload.get("stores").unwrap_or(&payload).as_array().ok_or("file cửa hàng cần mảng \"stores\"")?;
    let entries: Vec<StoreEntry> = items
        .iter()
        .filter_map(|v| v.as_str())
        .filter_map(|name| {
            let clean = despace(name);
            let hint = HINT_RE.captures(&clean).map(|c| c[1].to_string()).unwrap_or_default();
            let name = HINT_RE.replace_all(&clean, "").to_string();
            (!name.is_empty()).then_some(StoreEntry { name, hint, bbox: [0.0; 4] })
        })
        .collect();
    if entries.is_empty() {
        return Err(format!("{}: không có tên cửa hàng nào", path.display()));
    }
    Ok(StoreBox {
        source_file: crate::models::file_name(&path.to_string_lossy()),
        page: 0,
        bbox: [0.0; 4],
        entries,
        blocks: Vec::new(),
        notes: Vec::new(),
        warnings: Vec::new(),
    })
}

/// Cửa hàng của tờ rơi sau khi ghép tên với mã trên lưới List.
#[derive(Clone, Debug, Default)]
pub struct FlyerStores {
    /// Có đọc được ít nhất một ô 広告実施店 hay không.
    pub box_found: bool,
    /// File/trang chứa ô, để ghi vào báo cáo.
    pub sources: Vec<(String, i64)>,
    /// Mã cửa hàng → tên in trên tờ rơi.
    pub resolved: BTreeMap<String, String>,
    /// Tên trên tờ rơi chưa ghép được mã nào.
    pub unresolved: Vec<String>,
    /// Tên khớp nhiều mã: (tên, các mã, mã đã chọn).
    pub ambiguous: Vec<(String, Vec<String>, String)>,
    pub notes: Vec<String>,
    /// Cảnh báo đọc ô chưa chắc (gộp từ các ô), hiện ở ②.
    pub warnings: Vec<String>,
    /// Khóa giới hạn cửa hàng đã áp (`store_limits`, ví dụ `IY3`); rỗng nếu tờ rơi không có giới hạn.
    pub limit: String,
    /// Tên đọc được nhưng bị bỏ vì ngoài giới hạn (để lưu vết trong báo cáo).
    pub limited_out: Vec<String>,
}

impl FlyerStores {
    pub fn codes(&self) -> BTreeSet<String> {
        self.resolved.keys().cloned().collect()
    }

    pub fn name_of(&self, code: &str) -> String {
        self.resolved.get(code).cloned().unwrap_or_default()
    }
}

fn strip_prefix_p(name: &str) -> &str {
    name.strip_prefix('p').unwrap_or(name)
}

/// Mã → tên in trên lưới, lấy tên xuất hiện nhiều nhất giữa các trang List.
pub fn grid_store_names(records: &[ListRecord]) -> BTreeMap<String, String> {
    let mut votes: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for record in records {
        for (code, name) in record.store_names() {
            *votes.entry(code).or_default().entry(name).or_default() += 1;
        }
    }
    votes
        .into_iter()
        .filter_map(|(code, names)| names.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|(n, _)| (code, n)))
        .collect()
}

/// Mức khớp giữa tên in trên lưới List (viết tắt) và tên trên tờ rơi; 0 = không khớp.
///
/// Lưới in tên rút gọn: cắt đuôi (`練馬高野` ↔ 練馬高野台), bỏ tiền tố (`東大宮` ↔
/// ハレノテラス東大宮, `成瀬` ↔ 伊勢原成瀬) hoặc bỏ chữ giữa (`柏葉公園` ↔ 柏の葉公園,
/// `ララ川口` ↔ ララガーデン川口).
fn match_tier(grid: &str, flyer: &str) -> u8 {
    let (g, f) = (strip_prefix_p(grid), strip_prefix_p(flyer));
    let (gl, fl) = (g.chars().count(), f.chars().count());
    if g == f {
        return 4;
    }
    if gl < 2 {
        return 0;
    }
    if f.starts_with(g) {
        return 3;
    }
    if f.ends_with(g) {
        return 2;
    }
    let mut rest = f.chars();
    let subsequence = g.chars().all(|c| rest.by_ref().any(|x| x == c));
    if subsequence && gl * 2 >= fl && g.chars().next() == f.chars().next() {
        return 1;
    }
    0
}

/// Ghép tên cửa hàng trên tờ rơi với mã của lưới List.
///
/// Ghép theo từng mức (khớp đúng → cắt đuôi → bỏ tiền tố → bỏ chữ giữa); một tên lưới đã
/// dùng cho một cửa hàng thì không dùng lại cho cửa hàng khác (伊勢原 và 伊勢原成瀬 là hai cửa
/// hàng). Trong cùng mức, tên lưới dài hơn thắng; cùng tên ở khối 2xx–3xx và khối 5xx thì ưu
/// tiên mã 201–399 và ghi vào `ambiguous`.
pub fn resolve_flyer_stores(boxes: &[StoreBox], grid_names: &BTreeMap<String, String>) -> FlyerStores {
    let mut out = FlyerStores { box_found: !boxes.is_empty(), ..Default::default() };
    let keyed: Vec<(String, String)> = grid_names.iter().map(|(code, name)| (code.clone(), compact_name(name))).filter(|(_, k)| !k.is_empty()).collect();
    let mut flyer_names: Vec<String> = Vec::new();
    for store_box in boxes {
        if !out.sources.contains(&(store_box.source_file.clone(), store_box.page)) {
            out.sources.push((store_box.source_file.clone(), store_box.page));
        }
        out.notes.extend(store_box.notes.iter().cloned());
        out.warnings.extend(store_box.warnings.iter().cloned());
        for entry in &store_box.entries {
            if !flyer_names.iter().any(|n| compact_name(n) == compact_name(&entry.name)) && !compact_name(&entry.name).is_empty() {
                flyer_names.push(entry.name.clone());
            }
        }
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<String> = flyer_names.clone();
    for tier in (1..=4u8).rev() {
        let mut still = Vec::new();
        for name in pending {
            let flyer = compact_name(&name);
            let candidates: Vec<&(String, String)> =
                keyed.iter().filter(|(_, grid)| !used.contains(grid) && match_tier(grid, &flyer) == tier).collect();
            let Some(longest) = candidates.iter().map(|(_, g)| g.chars().count()).max() else {
                still.push(name);
                continue;
            };
            let top: Vec<&String> = candidates.iter().filter(|(_, g)| g.chars().count() == longest).map(|(c, _)| c).collect();
            let grid = candidates.iter().find(|(_, g)| g.chars().count() == longest).map(|(_, g)| g.clone()).unwrap();
            let chosen = if top.len() == 1 {
                top[0].clone()
            } else {
                let main: Vec<&&String> = top.iter().filter(|c| c.parse::<i64>().is_ok_and(|n| (201..400).contains(&n))).collect();
                let pick = if main.len() == 1 { (*main[0]).clone() } else { String::new() };
                out.ambiguous.push((name.clone(), top.iter().map(|c| (*c).clone()).collect(), pick.clone()));
                if pick.is_empty() {
                    still.push(name);
                    continue;
                }
                pick
            };
            used.insert(grid);
            out.resolved.insert(chosen, name);
        }
        pending = still;
    }
    out.unresolved = flyer_names.into_iter().filter(|n| pending.contains(n)).collect();
    out
}

/// Bảng tên để đọc ô 広告実施店: tên lưới List cộng tên các cửa hàng đã xóa vĩnh viễn (lưới không còn các
/// mã này), để ô còn in tên cũ vẫn ghép được mã rồi bị `drop_removed_flyer_stores` bỏ đi.
pub fn box_store_names(grid_names: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut names = grid_names.clone();
    for (code, name) in crate::models::REMOVED_STORE_NAMES {
        names.entry(code.to_string()).or_insert_with(|| name.to_string());
    }
    names
}

/// Bỏ cửa hàng đã xóa vĩnh viễn khỏi danh sách cửa hàng của tờ rơi (người dùng chốt 2026-10-22).
pub fn drop_removed_flyer_stores(stores: &mut FlyerStores) {
    use crate::models::is_removed_store;
    stores.resolved.retain(|code, _| !is_removed_store(code));
    stores.ambiguous.retain_mut(|(_, codes, chosen)| {
        codes.retain(|c| !is_removed_store(c));
        !is_removed_store(chosen) && codes.len() > 1
    });
}

/// Tờ rơi có giới hạn cửa hàng (`store_limits`, ví dụ IY3 → 505/508/588; người dùng chốt 2026-10-23): chỉ giữ các mã
/// được phép, bỏ mọi tên khác đọc được (như cửa hàng trong câu 「…店では別チラシ…」) và ghi vào `limited_out`. Tên chưa
/// ghép mã mà giống tên một cửa hàng được phép thì giữ lại (đọc lệch chữ → báo ② "chưa ghép được mã" khi còn mã hợp lệ
/// khác). Không còn mã nào thì coi như không đọc được ô (`box_found = false`; khi đó báo cáo chỉ ghi "không đọc được ô")
/// để AI đọc từ ảnh, không để ô rỗng loại hết List.
pub fn limit_flyer_stores(stores: &mut FlyerStores, key: &str, allowed: &[(String, String)]) {
    let codes: BTreeSet<&str> = allowed.iter().map(|(code, _)| code.as_str()).collect();
    let names: Vec<String> = allowed.iter().map(|(_, name)| compact_name(name)).filter(|n| !n.is_empty()).collect();
    stores.limit = key.to_string();
    let dropped: Vec<String> = stores.resolved.iter().filter(|(code, _)| !codes.contains(code.as_str())).map(|(_, name)| name.clone()).collect();
    stores.limited_out.extend(dropped);
    stores.resolved.retain(|code, _| codes.contains(code.as_str()));
    stores.ambiguous.retain_mut(|(_, candidates, chosen)| {
        candidates.retain(|c| codes.contains(c.as_str()));
        codes.contains(chosen.as_str()) && candidates.len() > 1
    });
    let (keep, drop): (Vec<String>, Vec<String>) = std::mem::take(&mut stores.unresolved).into_iter().partition(|name| {
        let flyer = compact_name(name);
        !flyer.is_empty() && names.iter().any(|allowed| flyer.contains(allowed.as_str()) || allowed.contains(flyer.as_str()))
    });
    stores.unresolved = keep;
    stores.limited_out.extend(drop);
    if stores.resolved.is_empty() {
        stores.box_found = false;
    }
}

/// Số cửa hàng của tờ rơi còn bán mã List này (có trong lưới và ô không tô xám).
pub fn active_flyer_stores(record: &ListRecord, stores: &FlyerStores) -> Vec<String> {
    let grid: BTreeSet<&str> = record.stores_all.iter().map(String::as_str).collect();
    stores.resolved.keys().filter(|code| grid.contains(code.as_str()) && !record.stores_excluded.contains(*code)).cloned().collect()
}

/// Luật ghi vào JSON nội bộ cho khối chữ bị loại vì nằm trong ô 広告実施店.
pub const STORE_BOX_RULE: &str = "store_box:広告実施店";

fn inside(inner: &BBox, outer: &BBox) -> bool {
    let (cx, cy) = ((inner[0] + inner[2]) / 2.0, (inner[1] + inner[3]) / 2.0);
    outer[0] - 1.0 <= cx && cx <= outer[2] + 1.0 && outer[1] - 1.0 <= cy && cy <= outer[3] + 1.0
}

/// Tên cửa hàng trong ô 広告実施店 không phải sản phẩm: chuyển khỏi danh sách ứng viên
/// chiều tờ rơi → List sang `excluded_spans` (luật `store_box:広告実施店`).
pub fn exclude_store_box_products(inventory: &mut super::inventory::InventoryResult, boxes: &[StoreBox], source_file: &str) {
    let regions: Vec<(i64, BBox)> = boxes.iter().filter(|b| b.source_file == source_file).map(|b| (b.page, b.bbox)).collect();
    if regions.is_empty() {
        return;
    }
    let (kept, dropped): (Vec<_>, Vec<_>) =
        inventory.products.drain(..).partition(|p| !regions.iter().any(|(page, region)| *page == p.page && inside(&p.bbox, region)));
    inventory.products = kept;
    for product in dropped {
        inventory.excluded_spans.push(super::inventory::ExcludedSpan {
            page: product.page,
            bbox: product.bbox,
            text: product.raw_text.clone(),
            verdict: "boilerplate".into(),
            rule: STORE_BOX_RULE.into(),
        });
        inventory.excluded_non_product += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> StoreEntry {
        StoreEntry { name: name.into(), hint: String::new(), bbox: [0.0; 4] }
    }

    fn store_box(names: &[&str]) -> StoreBox {
        StoreBox { source_file: "f.pdf".into(), page: 1, bbox: [0.0; 4], entries: names.iter().map(|n| entry(n)).collect(), blocks: vec![], notes: vec![], warnings: vec![] }
    }

    /// Một ô bảng tên + số điện thoại: tên giãn chữ đều đúng bằng bề rộng số (như tờ rơi thật), số
    /// nằm ngay dưới tên. Trả về (chữ của các tên, bbox các số).
    fn phone_grid(rows: &[&[&str]], x_first: f64, pitch: f64, phone_w: f64, y_first: f64) -> (Vec<(char, BBox)>, Vec<BBox>) {
        let (mut chars, mut phones) = (Vec::new(), Vec::new());
        for (r, row) in rows.iter().enumerate() {
            let y = y_first + r as f64 * 17.6;
            for (c, name) in row.iter().enumerate() {
                let x0 = x_first + c as f64 * pitch;
                let letters: Vec<char> = name.chars().collect();
                // Tên dài (MARK IS 葛飾かなまち) xếp sát, tên ngắn giãn chữ ra hai mép.
                let (cw, step) = if letters.len() > 6 { (2.9, 2.9) } else { (5.6, (phone_w - 5.6) / (letters.len() - 1).max(1) as f64) };
                for (i, ch) in letters.iter().enumerate() {
                    let x = x0 + i as f64 * step;
                    chars.push((*ch, [x, y, x + cw, y + 8.0]));
                }
                phones.push([x0 + 0.3, y + 9.0, x0 + phone_w, y + 16.0]);
            }
        }
        (chars, phones)
    }

    fn read_names(rows: &[&[&str]], x_first: f64, pitch: f64, phone_w: f64) -> (Vec<String>, Vec<String>) {
        let (chars, phones) = phone_grid(rows, x_first, pitch, phone_w, 867.0);
        let (entries, warnings) = names_above_phones(&chars, &phones);
        (entries.into_iter().map(|e| e.name).collect(), warnings)
    }

    #[test]
    fn tight_phone_columns_do_not_borrow_neighbour_chars() {
        // 1017 最終 mặt B 日常型版: 6 cột cách 43pt, số rộng ~36pt → khe ~7pt (< 12pt đệm cũ).
        let rows: &[&[&str]] = &[&["下板橋", "小豆沢", "保谷", "MARKIS葛飾かなまち", "東村山", "東砂"], &["青戸", "中野", "八柱さくら通り"]];
        let (names, warnings) = read_names(rows, 1256.0, 43.0, 36.0);
        assert_eq!(names, ["下板橋", "小豆沢", "保谷", "MARKIS葛飾かなまち", "東村山", "東砂", "青戸", "中野", "八柱さくら通り"]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn roomy_phone_columns_unchanged() {
        // 1017 色校 mặt A: 5 cột cách 53pt, số rộng ~38pt → khe ~15pt; một cột đơn.
        let rows: &[&[&str]] = &[&["下板橋", "小豆沢", "保谷", "東村山", "東砂"], &["柏の葉公園"]];
        let (names, warnings) = read_names(rows, 1257.0, 53.0, 38.0);
        assert_eq!(names, ["下板橋", "小豆沢", "保谷", "東村山", "東砂", "柏の葉公園"]);
        assert!(warnings.is_empty(), "{warnings:?}");
        let (single, _) = read_names(&[&["千住"], &["八千代台"]], 900.0, 0.0, 38.0);
        assert_eq!(single, ["千住", "八千代台"]);
    }

    #[test]
    fn names_from_phone_and_spaced_text() {
        assert_eq!(store_name("千 住 "), Some(("千住".into(), String::new())));
        assert_eq!(store_name("平和台(千葉県)"), Some(("平和台".into(), "千葉県".into())));
        assert_eq!(store_name("八 千 代 台"), Some(("八千代台".into(), String::new())));
        assert_eq!(store_name("広告実施店をご確認の上、"), None);
        assert_eq!(store_name("¥398"), None);
        assert_eq!(store_name("の"), None);
        assert_eq!(store_name("願います"), None);
        assert_eq!(store_name("内容確認"), None);
    }

    #[test]
    fn removed_stores_dropped_from_store_box() {
        // Lưới List đã bỏ 201/209/302/312; ô 広告実施店 vẫn in tên cũ.
        let grid: BTreeMap<String, String> = [("202", "下板橋"), ("307", "石神井公")].iter().map(|(c, n)| (c.to_string(), n.to_string())).collect();
        let mut stores = resolve_flyer_stores(&[store_box(&["勝田台", "下板橋", "石神井", "石神井公園", "立石", "新宿富久"])], &box_store_names(&grid));
        drop_removed_flyer_stores(&mut stores);
        assert_eq!(stores.codes().into_iter().collect::<Vec<_>>(), ["202", "307"]);
        assert_eq!(stores.resolved.get("307").unwrap(), "石神井公園");
        assert!(stores.unresolved.is_empty(), "{:?}", stores.unresolved);
        assert!(stores.ambiguous.is_empty(), "{:?}", stores.ambiguous);
    }

    #[test]
    fn iy3_limit_keeps_only_allowed_stores() {
        let grid: BTreeMap<String, String> =
            [("505", "洋光台"), ("508", "桂台"), ("588", "新田"), ("273", "草加")].iter().map(|(c, n)| (c.to_string(), n.to_string())).collect();
        let allowed: Vec<(String, String)> =
            [("505", "洋光台"), ("508", "桂台"), ("588", "新田")].iter().map(|(c, n)| (c.to_string(), n.to_string())).collect();
        let mut stores = resolve_flyer_stores(&[store_box(&["洋光台", "桂台", "新田", "草加", "三郷"])], &grid);
        assert_eq!(stores.unresolved, vec!["三郷".to_string()]);
        limit_flyer_stores(&mut stores, "IY3", &allowed);
        assert_eq!(stores.codes().into_iter().collect::<Vec<_>>(), ["505", "508", "588"]);
        assert!(stores.unresolved.is_empty() && stores.box_found);
        assert_eq!((stores.limit.as_str(), stores.limited_out.clone()), ("IY3", vec!["草加".to_string(), "三郷".to_string()]));
        // Máy chỉ đọc được tên ngoài giới hạn → coi như không đọc được ô.
        let mut only_other = resolve_flyer_stores(&[store_box(&["草加", "三郷"])], &grid);
        limit_flyer_stores(&mut only_other, "IY3", &allowed);
        assert!(only_other.resolved.is_empty() && !only_other.box_found);
        // Tên của cửa hàng được phép nhưng in lệch (không ghép được mã) → vẫn báo chưa ghép, không bỏ im lặng.
        let only_505 = BTreeMap::from([("505".to_string(), "洋光台".to_string())]);
        let mut variant = resolve_flyer_stores(&[store_box(&["洋光台", "イトーヨーカドー桂台店"])], &only_505);
        limit_flyer_stores(&mut variant, "IY3", &allowed);
        assert_eq!(variant.unresolved, vec!["イトーヨーカドー桂台店".to_string()]);
        assert!(variant.box_found && variant.limited_out.is_empty());
    }

    #[test]
    fn truncated_grid_names_and_longest_prefix() {
        let grid: BTreeMap<String, String> = [("304", "練馬高野"), ("247", "八千代村"), ("551", "八千代"), ("282", "八千代台"), ("301", "千住")]
            .iter()
            .map(|(c, n)| (c.to_string(), n.to_string()))
            .collect();
        let stores = resolve_flyer_stores(&[store_box(&["練馬高野台", "八千代村上", "八千代台", "千住", "未知店"])], &grid);
        assert_eq!(stores.resolved.get("304").unwrap(), "練馬高野台");
        assert_eq!(stores.resolved.get("247").unwrap(), "八千代村上");
        assert_eq!(stores.resolved.get("282").unwrap(), "八千代台");
        assert_eq!(stores.resolved.get("301").unwrap(), "千住");
        assert_eq!(stores.unresolved, vec!["未知店".to_string()]);
    }

    #[test]
    fn abbreviated_grid_names() {
        let grid: BTreeMap<String, String> = [
            ("263", "伊勢原"),
            ("519", "伊勢原"),
            ("216", "成瀬"),
            ("219", "東大宮"),
            ("218", "柏葉公園"),
            ("276", "ララ川口"),
            ("277", "モラ菖蒲"),
            ("217", "二ツ家"),
            ("241", "横須賀"),
            ("266", "新柏"),
        ]
        .iter()
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect();
        let names = ["伊勢原", "伊勢原成瀬", "ハレノテラス東大宮", "柏の葉公園", "ララガーデン川口", "モラージュ菖蒲", "北本二ツ家", "さいか屋横須賀", "新柏"];
        let stores = resolve_flyer_stores(&[store_box(&names)], &grid);
        assert_eq!(stores.resolved.get("263").unwrap(), "伊勢原");
        assert_eq!(stores.resolved.get("216").unwrap(), "伊勢原成瀬");
        assert_eq!(stores.resolved.get("219").unwrap(), "ハレノテラス東大宮");
        assert_eq!(stores.resolved.get("218").unwrap(), "柏の葉公園");
        assert_eq!(stores.resolved.get("276").unwrap(), "ララガーデン川口");
        assert_eq!(stores.resolved.get("277").unwrap(), "モラージュ菖蒲");
        assert_eq!(stores.resolved.get("217").unwrap(), "北本二ツ家");
        assert_eq!(stores.resolved.get("241").unwrap(), "さいか屋横須賀");
        assert_eq!(stores.resolved.get("266").unwrap(), "新柏");
        assert!(stores.unresolved.is_empty(), "{:?}", stores.unresolved);
    }

    fn segment(text: &str, x0: f64, y: f64) -> Segment {
        let chars: Vec<char> = text.chars().collect();
        let boxes = (0..chars.len()).map(|i| [x0 + 8.0 * i as f64, y, x0 + 8.0 * (i + 1) as f64, y + 9.0]).collect();
        Segment { chars, boxes }
    }

    #[test]
    fn dictionary_hits_skip_note_mentions() {
        let grid: BTreeMap<String, String> =
            [("204", "磯子"), ("238", "大倉山"), ("301", "千住"), ("270", "中町"), ("317", "Ｐ五香")].iter().map(|(c, n)| (c.to_string(), n.to_string())).collect();
        let segments = vec![segment("中町千住五香", 0.0, 0.0), segment("※磯子・大倉山店では", 0.0, 40.0)];
        let codes: Vec<String> = dictionary_hits(&segments, &grid).into_iter().map(|(c, _)| c).collect();
        assert_eq!(codes, vec!["270", "301", "317"]);
    }

    #[test]
    fn densest_cluster_ignores_stray_names() {
        let hits: Vec<(String, BBox)> = vec![
            ("1".into(), [0.0, 0.0, 20.0, 9.0]),
            ("2".into(), [40.0, 0.0, 60.0, 9.0]),
            ("3".into(), [0.0, 20.0, 20.0, 29.0]),
            ("4".into(), [40.0, 20.0, 60.0, 29.0]),
            ("5".into(), [500.0, 500.0, 520.0, 509.0]),
        ];
        let (region, count) = densest_cluster(&hits).unwrap();
        assert_eq!(count, 4);
        assert!(region[2] < 100.0);
    }

    #[test]
    fn duplicate_names_prefer_main_block() {
        let grid: BTreeMap<String, String> = [("242", "立場"), ("554", "立場"), ("319", "P湘南台")].iter().map(|(c, n)| (c.to_string(), n.to_string())).collect();
        let stores = resolve_flyer_stores(&[store_box(&["立場", "Ｐ湘南台"])], &grid);
        assert!(stores.resolved.contains_key("242"));
        assert!(stores.resolved.contains_key("319"));
        assert_eq!(stores.ambiguous.len(), 1);
    }

    #[test]
    fn active_count_uses_grid_and_gray() {
        let mut record = ListRecord::new("0001".into(), 0, "x".into());
        record.stores_all = vec!["301".into(), "302".into(), "303".into()];
        record.stores_excluded = ["302".to_string()].into_iter().collect();
        let mut stores = FlyerStores::default();
        for code in ["301", "302", "999"] {
            stores.resolved.insert(code.into(), code.into());
        }
        assert_eq!(active_flyer_stores(&record, &stores), vec!["301".to_string()]);
    }
}
