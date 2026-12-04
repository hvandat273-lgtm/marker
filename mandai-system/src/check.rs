//! Đối chiếu một mặt tờ rơi với 修正リスト: đọc tờ rơi + reconcile của flyer-check (chỉ gọi, không sửa),
//! rồi phân loại kết quả theo luật S6–S12 của `PLAN.md`.
//!
//! Hai điều đã đo trên 38ｗA quyết định cách khớp phụ ở đây:
//! - Giá 本体 cỡ lớn trên tờ rơi Mandai không nằm trong lớp chữ của PDF (là nét vẽ); chỉ giá 税込 có số lẻ
//!   (`861.84円`) là chữ. Giá được xác nhận khi thấy đúng số 税込 (hoặc 本体) cạnh ô.
//! - Ô 「各」 in tên chung một lần rồi liệt kê vị (`スプーン印` / `(上白糖・三温糖・グラニュ糖)`, có khi ở hai khối
//!   chữ khác nhau), hoặc chỉ in phần đầu tên (`ホワイトバスサイズ（各種）`, `・トイレのスッキーリ！`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use regex::Regex;

use flyer_check::editions::Edition;
use flyer_check::flyer::cells::build_cells;
use flyer_check::flyer::defects::find_defects;
use flyer_check::flyer::inventory::inventory_from_text_blocks;
use flyer_check::flyer::parse::{parse_proof, ProofDocument};
use flyer_check::geometry::BBox;
use flyer_check::models::{FlyerCell, ListRecord};
use flyer_check::non_product_rules::load_non_product_rules;
use flyer_check::normalize::{compact_name, nfkc};
use flyer_check::reconcile::{reconcile, MatchResult, ReconcileOptions, AUTO_MATCH};

use crate::parse::{ShuseiList, ShuseiRow};
use crate::scope::{is_category_frame, record_uid, scope_of, to_record, variant_names, ListEdition, Scope, Side};

/// `X(A・B・C)` (có thể có khoảng trắng / xuống dòng giữa X và ngoặc): tách thành `XA XB XC`.
static GROUP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"((?:[^\s()（）・]+\s+)?[^\s()（）・]{2,})\s*[(（]([^()（）]*・[^()（）]*)[)）]").unwrap());
static NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d[\d,]*(?:\.\d+)?").unwrap());
/// Nhãn ô 未 chung theo ngành (không phải tên sản phẩm).
const GENERIC_PLACEHOLDERS: &[&str] = &["農産", "内容", "商品", "日配", "畜産", "水産", "惣菜", "食品", "住関", "日用品", "酒", "米", "菓子"];
/// Vùng tìm giá quanh ô (pt).
const PRICE_REACH: f64 = 150.0;
/// Vùng sát khối (pt): giá 税込 in ngay dưới tên trong cùng ô.
const CELL_REACH: f64 = 40.0;
/// Nhãn 「未」 nằm trên tên của khung tối đa bấy nhiêu pt (chiều cao một ảnh sản phẩm).
const HOLDER_REACH: f64 = 60.0;
/// Nhãn 「未」 nằm bên phải tên, cùng hàng, cách mép phải tên tối đa bấy nhiêu pt.
const HOLDER_SIDE: f64 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// S8: phải đăng ở mặt này mà không thấy.
    Missing,
    /// S9: hàng 非掲載 / × / 08 / không thuộc bản lại có trên tờ rơi.
    NotPublishedOnFlyer,
    /// S7: giá trên tờ rơi khác List.
    PriceMismatch,
    /// S10: hàng ghi mặt kia mà in ở mặt này (chỉ còn khi kiểm một mặt; kiểm cả hai mặt thì `link_sides` đổi).
    WrongSide,
    /// S10 (kiểm cả hai mặt): hàng đã có ở mặt List ghi, in thêm ở mặt kia mà giá ở ô đó chưa khớp List.
    OtherFacePrice,
    /// S9 (cảnh báo): hàng không đăng trùng tên với một hàng phải đăng.
    NotPublishedSameName,
    /// Tên khớp chưa chắc / giá chưa xác nhận được.
    Review,
    /// S7: tên khớp nhưng không thấy đúng giá 税込 cạnh ô.
    PriceInUnconfirmed,
    /// S11: hàng phải đăng chưa có, nhưng có ô 「未」 giữ chỗ khớp tên / ngành.
    PendingPlaceholder,
    /// S11: ô 「未」 trên tờ rơi.
    Placeholder,
    /// Khối chữ trên tờ rơi giống sản phẩm (có giá / dung lượng) mà không khớp dòng nào của List.
    NotInList,
    /// Khối chữ không giống sản phẩm (tiêu đề, khẩu hiệu, chữ ghi chú bản ラフ…): chỉ đếm, không phải lỗi.
    NonProduct,
    /// Ô sản phẩm còn khối xám thay ảnh (③, `find_defects` của flyer-check).
    GrayBlock,
    /// Đã khớp.
    Matched,
}

/// Khối chữ giống một ô sản phẩm: có giá (`円`, 税込, 本体) hoặc dung lượng / quy cách. Tiêu đề, khẩu hiệu, chữ ghi
/// chú bản ラフ (`38W 11/10折込 大 表 B4 1026 ラフ`) không có những thứ này.
static PRODUCT_LIKE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"円|税込|本体|\d\s*(?:g|kg|ml|l|L|個|コ|本|枚|袋|パック|入|尾|貫|切|缶|食|ロール)\b?").unwrap());

fn product_like(text: &str) -> bool {
    PRODUCT_LIKE_RE.is_match(&nfkc(text))
}

/// Khối xám có thật sự lộ ra trên trang không: ≥ 60% điểm ảnh của vùng (ảnh trang đã render) là xám trung tính.
/// Lớp bóng đổ phía sau banner (38ｗA ウラ, `mandai pay`) cũng là một hình xám trong PDF nhưng bị banner che gần hết.
fn visibly_gray(doc: &ProofDocument, page: i64, bbox: BBox) -> bool {
    let clip = flyer_check::geometry::Rect::new(bbox[0], bbox[1], bbox[2], bbox[3]);
    let Ok(raster) = flyer_check::flyer::render::render_clip(&doc.odl, page, clip, 50.0) else { return true };
    let pixels = raster.samples.chunks_exact(3);
    let total = pixels.len();
    if total == 0 {
        return true;
    }
    let gray = raster
        .samples
        .chunks_exact(3)
        .filter(|p| {
            let (mx, mn) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
            mx - mn <= 24 && (60..=225).contains(&mx)
        })
        .count();
    gray * 10 >= total * 6
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub kind: Kind,
    /// Chỉ số dòng List (`ShuseiRow::index`).
    pub rows: Vec<usize>,
    pub page: Option<i64>,
    pub bbox: Option<BBox>,
    pub flyer_text: String,
    pub detail: String,
    pub score: Option<f64>,
}

/// Một khối chữ trên tờ rơi (sản phẩm ứng viên hoặc khối bị loại vì không giống sản phẩm).
#[derive(Clone, Debug)]
struct Block {
    page: i64,
    bbox: BBox,
    text: String,
    lines: Vec<String>,
    compact: String,
    /// `compact` + các tên tách từ `X(A・B)` của chính khối.
    expanded: String,
}

/// Chỉ mục chữ của một mặt tờ rơi cho các bước khớp phụ.
pub struct FlyerIndex {
    blocks: Vec<Block>,
    /// Chữ cả trang (dạng khoá) + các tên tách từ `X(A・B)`, và chính các tên tách đó.
    pages: BTreeMap<i64, (String, Vec<Expansion>)>,
    /// Từ trên trang: (trang, bbox, chữ NFKC).
    words: Vec<(i64, BBox, String)>,
}

/// Một vị trí tìm được cho một dòng List.
#[derive(Clone, Debug)]
pub struct Located {
    pub page: i64,
    pub bbox: BBox,
    pub text: String,
    pub how: &'static str,
}

fn overlaps(a: BBox, b: BBox) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Hai khung là cùng một ô: phần giao ≥ 60% khung nhỏ và hai khung không chênh nhau quá 4 lần diện tích. Vùng khớp
/// của reconcile rộng hàng trăm pt nên `overlaps` chạm cả ô bên cạnh (38ｗA: ô 3 khung 全品 ở ウラ).
fn same_box(a: BBox, b: BBox) -> bool {
    let area = |r: BBox| ((r[2] - r[0]).max(0.0)) * ((r[3] - r[1]).max(0.0));
    let inter = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    let (aa, ab) = (area(a), area(b));
    let (small, big) = (aa.min(ab), aa.max(ab));
    small > 0.0 && area(inter) >= 0.6 * small && big <= 4.0 * small
}

/// Khoá so khớp: NFKC (`ＰＲＯ` → `PRO`) rồi compact (bỏ khoảng trắng, ngoặc, `・`, dấu câu).
pub(crate) fn key(text: &str) -> String {
    compact_name(&nfkc(text))
}

/// Một tên tách từ `X(A・B)`: (tên đầy đủ `XA`, phần đầu `X`, vị `A`).
struct Expansion {
    full: String,
    head: String,
    part: String,
}

/// Tách `X(A・B・C)`. Phần đầu lấy cả 1 và 2 từ trước ngoặc (`2倍巻 トイレロール (シングル・ダブル)` →
/// `トイレロールダブル` và `2倍巻トイレロールダブル`).
fn expansions(text: &str) -> Vec<Expansion> {
    let normalized = nfkc(text);
    let mut out = Vec::new();
    for m in GROUP_RE.captures_iter(&normalized) {
        let words: Vec<&str> = m[1].split_whitespace().collect();
        let mut heads = vec![words.last().copied().unwrap_or_default().to_string()];
        if words.len() > 1 {
            heads.push(words.concat());
        }
        for head in heads {
            for part in m[2].split('・').map(str::trim).filter(|p| !p.is_empty()) {
                out.push(Expansion { full: format!("{head}{part}"), head: head.clone(), part: part.to_string() });
            }
        }
    }
    out
}

fn expand_groups(text: &str) -> Vec<String> {
    expansions(text).into_iter().map(|e| e.full).collect()
}

/// セールスコピー của List chỉ thị gộp tên trên tờ rơi (`※チラシ紙面<各種＞まとめる`): khung tên gộp `…（各種）` chính là cách đăng
/// List yêu cầu, tên riêng của mã sẽ không in. Người dùng chốt 2026-11-25 (36ｗ ウラ 「トイレの消臭力（各種）」 + 「商品 未」):
/// tờ rơi in đúng tên gộp + đúng giá là **khớp với List** (⑤) dù trong khung còn 「未」 — luật "khung tên gộp còn 「未」
/// → mã chưa đăng" (2026-11-18) không áp cho các dòng này.
pub fn copy_says_collective(row: &ShuseiRow) -> bool {
    row.sales_copy.contains("まとめ")
}

fn placeholder_labels(text: &str) -> Vec<String> {
    let normalized = nfkc(text);
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    let mut out = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if *token == "未" {
            if let Some(prev) = i.checked_sub(1).map(|j| tokens[j]).filter(|p| !p.ends_with('未') && p.chars().count() <= 24) {
                out.push(prev.to_string());
            }
        } else if let Some(label) = token.strip_suffix('未').filter(|l| !l.is_empty() && l.chars().count() <= 24) {
            out.push(label.to_string());
        }
    }
    out
}

fn numbers(text: &str) -> Vec<f64> {
    NUMBER_RE.find_iter(&nfkc(text)).filter_map(|m| m.as_str().replace(',', "").parse::<f64>().ok()).collect()
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

/// Phần đầu tên in trên một dòng của ô: chữ trước dấu ngoặc đầu tiên (`レノア ハピネス夢ふわタッチ (つめかえ用)…`
/// → `レノアハピネス夢ふわタッチ`), bỏ `各種` và chấm đầu dòng.
fn line_head(line: &str) -> String {
    let n = nfkc(line);
    let n = n.trim_start().trim_start_matches(['・', '●', '○', '◆', '■', '★']);
    let before = n.split(['(', '（']).next().unwrap_or("");
    compact_name(&before.replace("各種", ""))
}

/// Hai khối đủ gần để là một ô (pt giữa hai mép).
const NEIGHBOR_GAP: f64 = 60.0;

/// Cùng hàng chữ (chồng nhau ≥ một nửa chiều cao khối thấp hơn) và cách nhau theo chiều ngang < 25pt.
fn same_line_adjacent(a: BBox, b: BBox) -> bool {
    let overlap = a[3].min(b[3]) - a[1].max(b[1]);
    let height = (a[3] - a[1]).min(b[3] - b[1]).max(1.0);
    let gap = (b[0] - a[2]).max(a[0] - b[2]);
    overlap >= height * 0.5 && gap < 25.0
}

fn near(a: BBox, b: BBox) -> bool {
    let grow = [a[0] - NEIGHBOR_GAP, a[1] - NEIGHBOR_GAP, a[2] + NEIGHBOR_GAP, a[3] + NEIGHBOR_GAP];
    overlaps(grow, b)
}

impl Block {
    fn new(page: i64, bbox: BBox, text: &str, lines: Vec<String>) -> Self {
        let compact = key(text);
        let mut expanded = compact.clone();
        for e in expansions(text) {
            expanded.push(' ');
            expanded.push_str(&key(&e.full));
        }
        Block { page, bbox, text: text.to_string(), lines, compact, expanded }
    }
}

impl FlyerIndex {
    fn new(doc: &ProofDocument, blocks: Vec<Block>) -> Self {
        let mut pages = BTreeMap::new();
        for page in &doc.pages {
            let mut text = key(&page.text);
            let found = expansions(&page.text);
            for e in &found {
                text.push(' ');
                text.push_str(&key(&e.full));
            }
            pages.insert(page.page_no, (text, found));
        }
        let words = doc.pages.iter().flat_map(|p| p.words.iter().map(move |w| (p.page_no, w.bbox, nfkc(&w.text)))).collect();
        FlyerIndex { blocks, pages, words }
    }

    /// Các từ (bbox, chữ NFKC) của một trang (dùng cho `kaku`).
    pub fn page_words(&self, page: i64) -> Vec<(BBox, &str)> {
        self.words.iter().filter(|(p, _, _)| *p == page).map(|(_, b, t)| (*b, t.as_str())).collect()
    }

    fn region_text(&self, page: i64, bbox: BBox) -> String {
        let region = [bbox[0] - PRICE_REACH, bbox[1] - PRICE_REACH, bbox[2] + PRICE_REACH, bbox[3] + PRICE_REACH];
        self.words.iter().filter(|(p, b, _)| *p == page && overlaps(*b, region)).map(|(_, _, t)| t.as_str()).collect::<Vec<_>>().join(" ")
    }

    /// Giá 税込 của List (đúng giá trị, kể cả số lẻ) có quanh ô không.
    pub fn price_in_near(&self, page: i64, bbox: BBox, row: &ShuseiRow) -> bool {
        let Some(want) = row.price_in() else { return false };
        numbers(&self.region_text(page, bbox)).iter().any(|v| (v - want).abs() < 0.005)
    }

    /// Như `price_in_near` nhưng chỉ sát khối (±`CELL_REACH`), không với sang ô bên cạnh: dùng để tự bỏ ô in thêm ở mặt
    /// kia mà không cần AI (lấy nhầm giá ô bên cạnh thì lệch giá thật bị mất).
    pub fn price_in_close(&self, page: i64, bbox: BBox, row: &ShuseiRow) -> bool {
        let Some(want) = row.price_in() else { return false };
        let region = [bbox[0] - CELL_REACH, bbox[1] - CELL_REACH, bbox[2] + CELL_REACH, bbox[3] + CELL_REACH];
        let text = self.words.iter().filter(|(p, b, _)| *p == page && overlaps(*b, region)).map(|(_, _, t)| t.as_str()).collect::<Vec<_>>().join(" ");
        numbers(&text).iter().any(|v| (v - want).abs() < 0.005)
    }

    /// Giá của dòng có quanh ô không: 税込 đúng giá trị, hoặc 本体 đứng trước `円`. Khung giảm giá (S12) luôn đạt.
    pub fn price_near(&self, page: i64, bbox: BBox, row: &ShuseiRow) -> bool {
        if is_category_frame(row) {
            return true;
        }
        if self.price_in_near(page, bbox, row) {
            return true;
        }
        let Some(ex) = row.price_ex else { return false };
        let text = self.region_text(page, bbox).replace(' ', "");
        text.contains(&format!("{ex}円")) || text.contains(&format!("{}円", group_thousands(ex)))
    }

    /// Tìm dòng List trên mặt này khi reconcile không khớp chắc: (a) tên đầy đủ nằm liền trong chữ trang sau khi
    /// tách `X(A・B)`; (b) một dòng của ô là phần đầu tên (ô 各種 / gạch đầu dòng). Cả hai đều cần giá quanh ô.
    pub fn locate(&self, row: &ShuseiRow, variants: &[String]) -> Option<Located> {
        let name = key(&row.name);
        if name.chars().count() < 2 {
            return None;
        }
        // (a) tên đầy đủ: trong một khối (kể cả sau khi tách `X(A・B)` của khối), hoặc trong chữ cả trang khi phần đầu
        // và danh sách vị nằm ở hai khối — khi đó lấy khối chứa phần đầu / vị.
        for (page, (text, found)) in &self.pages {
            // S6b: tên chỉ có trong ghi chú `※…を除く` không tính.
            if !present(text, &name) {
                continue;
            }
            let mut keys: Vec<String> = variants.iter().map(|v| key(v)).filter(|v| v.chars().count() >= 2).collect();
            keys.push(name.clone());
            for e in found.iter().filter(|e| key(&e.full) == name) {
                keys.push(key(&e.head));
                keys.push(key(&e.part));
            }
            let mut candidates: Vec<&Block> = self.blocks.iter().filter(|b| b.page == *page && present(&b.expanded, &name)).collect();
            candidates.extend(self.blocks.iter().filter(|b| b.page == *page && keys.iter().filter(|k| k.chars().count() >= 2).any(|k| present(&b.compact, k.as_str()))));
            if let Some(b) = candidates.iter().find(|b| self.price_near(b.page, b.bbox, row)) {
                return Some(Located { page: b.page, bbox: b.bbox, text: b.text.clone(), how: "full_name" });
            }
        }
        // (b) phần đầu tên. Phép thử ngược trên 38ｗA: dòng lẻ `アタック`, `北海道産`, `国産若鶏` khớp nhầm hàng khác
        // cùng giá. Vì vậy: ô 各種 thì chỉ cần phần đầu; ô khác thì phần còn lại của tên (6 ký tự đầu) phải nằm ở
        // một khối ngay cạnh (`サッポロ一番` + `(塩らーめん・みそラーメン)`). Khung giảm giá không có giá để chặn: bỏ.
        if is_category_frame(row) {
            return None;
        }
        let first3: String = name.chars().take(3).collect();
        let mut best: Option<(usize, &Block)> = None;
        for b in &self.blocks {
            // `(各種)` có khi là khối riêng ngay bên phải tên (`・トイレのスッキーリ!` | `(各種)`): xét cả khối cùng hàng sát cạnh.
            let grouped = b.compact.contains("各種") || self.blocks.iter().any(|o| o.page == b.page && same_line_adjacent(b.bbox, o.bbox) && o.compact.contains("各種"));
            // Dòng tự đủ (có ngoặc, 各種 hoặc chấm đầu dòng) thì lấy phần đầu theo dòng; còn lại lấy theo cả khối, để
            // dòng lẻ `アタック` của ô `アタック 高活性バイオパワー` không thành phần đầu `アタック`.
            let mut heads: Vec<&str> = b
                .lines
                .iter()
                .map(String::as_str)
                .filter(|l| {
                    let n = nfkc(l);
                    n.contains(['(', '（']) || n.contains("各種") || n.trim_start().starts_with(['・', '●', '○', '◆', '■', '★'])
                })
                .collect();
            heads.push(b.text.as_str());
            for line in heads {
                let head = line_head(line);
                // Bỏ phần đứng trước tên (hãng: `クラシエいち髪` → `いち髪`).
                let from_name = head.find(&first3).filter(|p| *p > 0).map(|p| head[p..].to_string()).unwrap_or_default();
                for (h, min_len) in [(head.clone(), if grouped { 3 } else { 4 }), (from_name, 3)] {
                    let len = h.chars().count();
                    if len < min_len {
                        continue;
                    }
                    let cp = common_prefix(&h, &name);
                    if cp < 3 || cp * 5 < len * 3 || best.as_ref().is_some_and(|(c, _)| cp <= *c) {
                        continue;
                    }
                    let rest: String = name.chars().skip(cp).take(6).collect();
                    let rest_nearby = rest.chars().count() < 2
                        || self.blocks.iter().any(|o| o.page == b.page && near(b.bbox, o.bbox) && o.compact.contains(&rest));
                    if std::env::var("SHUSEI_DEBUG_NAME").is_ok_and(|d| !d.is_empty() && name.contains(&d)) {
                        eprintln!("[locate] {name} line={line:?} h={h} cp={cp} grouped={grouped} rest={rest} near={rest_nearby} price={}", self.price_near(b.page, b.bbox, row));
                    }
                    if (grouped || rest_nearby) && self.price_near(b.page, b.bbox, row) {
                        best = Some((cp, b));
                    }
                }
            }
        }
        best.map(|(_, b)| Located { page: b.page, bbox: b.bbox, text: b.text.clone(), how: "name_head" })
    }

    /// Dòng thuộc một nhóm in gộp (cùng Grouping ID, まとめ表示名 khác tên hàng) mà trang này **không in tên riêng**
    /// của nó: không có tên đầy đủ, cũng không có phần vị (`キウイヨーグルト`) — chỉ có thể khớp qua tên gộp của khung.
    fn collective_only(&self, row: &ShuseiRow, variants: &[String], page: i64) -> bool {
        let (name, matome) = (key(&row.name), key(&row.matome_chirashi));
        if row.grouping_id.is_empty() || matome.is_empty() || matome == name || is_category_frame(row) {
            return false;
        }
        let Some((text, _)) = self.pages.get(&page) else { return false };
        !present(text, &name) && !variants.iter().map(|v| key(v)).filter(|v| v.chars().count() >= 2).any(|v| present(text, &v))
    }

    /// Khung tên gộp mang đúng まとめ表示名 của dòng (người dùng 2026-11-25, job 36ｗ 1013: nhóm おいしく果実ヨーグルト chỉ còn
    /// một mã phải đăng nên khớp tên / phần tên chung không ra khung): khối chữ chứa まとめ表示名, có giá của dòng ở gần, trang
    /// không in tên riêng của mã (`collective_only`) và khung còn nhãn 「未」 (`holder_above`). Trả (nhãn, trang, bbox nhãn,
    /// chữ khung) như luật khung tên gộp còn 「未」.
    fn matome_frame(&self, row: &ShuseiRow, variants: &[String], placeholders: &[(String, i64, BBox, String)]) -> Option<(String, i64, BBox, String)> {
        let matome = key(&row.matome_chirashi);
        if matome.chars().count() < 2 {
            return None;
        }
        self.blocks
            .iter()
            .filter(|b| key(&b.text).contains(&matome) && self.collective_only(row, variants, b.page) && self.price_near(b.page, b.bbox, row))
            .find_map(|b| self.holder_above(b.page, b.bbox, &b.text, placeholders).map(|(label, holder, frame)| (label, b.page, holder, frame)))
    }

    /// Nhãn 「未」 của khung có khối tên (khối trong vùng khớp mang chữ reconcile đã chọn). Hai vị trí: (a) ngay trên tên —
    /// tâm nhãn trong bề ngang khối tên, cách mép trên khối tên ≤ `HOLDER_REACH`, giữa hai bên không có khối giá (`円`)
    /// của ô khác; (b) bên phải tên, cùng hàng, cách ≤ `HOLDER_SIDE` (khung không có ảnh).
    /// Trả (nhãn, bbox nhãn, chữ khối tên). 36ｗA: 「商品 未」 của ô 菓子パン phía trên bị ô giá 188円 chắn nên không tính.
    fn holder_above(&self, page: i64, region: BBox, flyer_text: &str, placeholders: &[(String, i64, BBox, String)]) -> Option<(String, BBox, String)> {
        let want = key(flyer_text);
        if want.chars().count() < 2 {
            return None;
        }
        let area = |b: BBox| (b[2] - b[0]) * (b[3] - b[1]);
        let name = self
            .blocks
            .iter()
            .filter(|b| b.page == page && overlaps(b.bbox, region) && b.compact.contains(&want))
            .min_by(|a, b| area(a.bbox).total_cmp(&area(b.bbox)))?;
        let n = name.bbox;
        let blocked = |holder: BBox| {
            self.blocks.iter().any(|b| {
                let cy = (b.bbox[1] + b.bbox[3]) / 2.0;
                b.page == page && b.text.contains('円') && b.bbox[0] < n[2] && n[0] < b.bbox[2] && holder[3] < cy && cy < n[1]
            })
        };
        placeholders
            .iter()
            .filter(|(_, p, h, _)| {
                let cx = (h[0] + h[2]) / 2.0;
                let above = n[0] - 5.0 <= cx && cx <= n[2] + 5.0 && h[3] <= n[1] + 2.0 && n[1] - h[3] <= HOLDER_REACH && !blocked(*h);
                // Khung không có ảnh: nhãn nằm bên phải tên, cùng hàng (36ｗA ウラ `お部屋の消臭力（各種）`).
                let beside = h[1] < n[3] && n[1] < h[3] && h[2] > n[2] && h[0] - n[2] <= HOLDER_SIDE;
                *p == page && (above || beside)
            })
            .min_by(|a, b| (n[1] - a.2[3]).abs().total_cmp(&(n[1] - b.2[3]).abs()))
            .map(|(label, _, h, _)| (label.clone(), *h, name.text.split_whitespace().collect::<Vec<_>>().join(" ")))
    }
}

/// `needle` có trong `ctx` ở ít nhất một chỗ không thuộc ghi chú loại trừ (`…を除く` ngay sau).
fn present(ctx: &str, needle: &str) -> bool {
    !needle.is_empty() && ctx.match_indices(needle).any(|(pos, _)| !ctx[pos..].chars().take(needle.chars().count() + 12).collect::<String>().contains("を除く"))
}

/// Chữ reconcile chọn làm bằng chứng có thật sự mang tên hàng không. Đạt khi (ngoài ghi chú loại trừ `※…を除く`,
/// 38ｗA: `※ファンタグレープ1.5Lを除く` dưới ô ファンタオレンジ) có:
/// - phần đầu ≥ 60% tên (`ファンタ` có cả trong `ファンタオレンジ`, `ファンタグ` thì không); hoặc
/// - một vị (`variant_names`); hoặc
/// - tên tách được thành phần đầu ≥ 2 ký tự + phần sau ≥ 40% tên, cả hai đều có (ô liệt kê không ngoặc
///   `豚肉 ・ローススライス ・ローステキ・カツ用` → `豚肉` + `ローステキカツ用`).
///
/// Khung giảm giá (S12) chỉ cần 4 ký tự đầu.
fn name_evidence(m: &MatchResult, row: &ShuseiRow, variants: &[String]) -> bool {
    let ctx = key(&format!("{} {}", m.matched_text, m.context_text));
    let name = key(&row.name);
    let chars: Vec<char> = name.chars().collect();
    let len = chars.len();
    let head_len = if is_category_frame(row) { 4.min(len) } else { 4.max((len * 3).div_ceil(5)).min(len) };
    let head: String = chars[..head_len].iter().collect();
    if present(&ctx, &head) || variants.iter().map(|v| key(v)).filter(|v| v.chars().count() >= 2).any(|v| present(&ctx, &v)) {
        return true;
    }
    let min_tail = 3.max((len * 2).div_ceil(5));
    (2..len.saturating_sub(min_tail) + 1).any(|k| {
        let prefix: String = chars[..k].iter().collect();
        let suffix: String = chars[k..].iter().collect();
        present(&ctx, &prefix) && present(&ctx, &suffix)
    })
}

fn group_thousands(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub struct SideRun {
    pub side: Side,
    pub proof_file: String,
    pub proof_sha256: String,
    pub pages_checked: Vec<i64>,
    pub doc: Arc<ProofDocument>,
    pub index: FlyerIndex,
    pub findings: Vec<Finding>,
    pub required_rows: usize,
    pub flyer_blocks: usize,
    /// Khung ô sản phẩm (nét khung vector, `build_cells`) — `kaku` dùng để giới hạn tìm giá trong đúng ô.
    pub cells: Vec<FlyerCell>,
}

fn row_by_uid(list: &ShuseiList) -> HashMap<String, usize> {
    list.rows.iter().map(|r| (record_uid(r), r.index)).collect()
}

/// Các dòng cùng Grouping ID (khác rỗng), giữ thứ tự List. Khoá gồm cả List gốc (`origin`: A, B…): Grouping ID chỉ có nghĩa
/// trong một List (List gộp A+B, xem `merge`).
fn groups(list: &ShuseiList) -> BTreeMap<(String, String), Vec<&ShuseiRow>> {
    let mut out: BTreeMap<(String, String), Vec<&ShuseiRow>> = BTreeMap::new();
    for row in &list.rows {
        if !row.grouping_id.is_empty() {
            out.entry((row.origin.clone(), row.grouping_id.clone())).or_default().push(row);
        }
    }
    out
}

pub fn build_records(list: &ShuseiList) -> Vec<ListRecord> {
    let groups = groups(list);
    list.rows
        .iter()
        .map(|row| {
            let group: Vec<&ShuseiRow> = groups.get(&(row.origin.clone(), row.grouping_id.clone())).cloned().unwrap_or_default();
            let source = if row.source_file.is_empty() { &list.source_file } else { &row.source_file };
            to_record(row, source, variant_names(row, &group))
        })
        .collect()
}

pub fn run_side(list: &ShuseiList, edition: ListEdition, side: Side, proof: &Path, all_records: &[ListRecord]) -> Result<SideRun, String> {
    let mut doc = parse_proof(proof)?;
    let mut edition_tag = Edition::new(&list.header.orikomi, if side == Side::Omote { "A" } else { "B" }, &format!("{}版", edition.label()));
    edition_tag.kind = "修正リスト".into();
    edition_tag.source_file = doc.name();
    Arc::make_mut(&mut doc).edition = Some(edition_tag);

    let uid_row = row_by_uid(list);
    let scopes: Vec<Scope> = list.rows.iter().map(|r| scope_of(r, edition)).collect();
    let required: Vec<ListRecord> = all_records.iter().zip(&scopes).filter(|(_, s)| **s == Scope::Publish(side)).map(|(r, _)| r.clone()).collect();

    let mut cells: Vec<FlyerCell> = Vec::new();
    for page in &doc.pages {
        cells.extend(build_cells(&doc, page, None, None)?);
    }
    // Như `check` của flyer-check: ¥000 / ô trống / khối xám. ¥000 và ô trống chỉ dùng nội bộ (giữ giá), khối xám → ③.
    let defects = find_defects(&doc, &cells, true, true)?;
    let rules = load_non_product_rules(None)?;
    let mut inventory = inventory_from_text_blocks(&doc, &rules, None, None, "")?;
    let blocks: Vec<Block> = inventory
        .products
        .iter()
        .map(|p| Block::new(p.page, p.bbox, &p.raw_text, p.name_candidates.clone()))
        .chain(inventory.excluded_spans.iter().map(|s| Block::new(s.page, s.bbox, &s.text, vec![s.text.clone()])))
        .collect();
    let index = FlyerIndex::new(&doc, blocks);
    for product in &mut inventory.products {
        let extra = expand_groups(&product.raw_text);
        if !extra.is_empty() {
            product.raw_text = format!("{} {}", product.raw_text, extra.join(" "));
            product.name = format!("{} {}", product.name, extra.join(" "));
            product.name_candidates.extend(extra);
        }
    }
    let result = reconcile(
        &required,
        &doc,
        &defects,
        &ReconcileOptions {
            cells: &cells,
            store_code: None,
            edition_map: None,
            inventory: Some(&inventory),
            all_records: Some(all_records),
            exemptions: &[],
            snapshot_coverage: true,
            job_scope_resolved: true,
            review_uids: None,
            package_aliases: None,
            exemption_as_of: None,
        },
    );

    let mut findings: Vec<Finding> = Vec::new();
    let row_of = |record: &ListRecord| uid_row.get(&record.uid()).copied();
    let new = |kind: Kind, rows: Vec<usize>, page: Option<i64>, bbox: Option<BBox>, flyer_text: String, detail: String, score: Option<f64>| Finding {
        kind,
        rows,
        page,
        bbox,
        flyer_text,
        detail,
        score,
    };
    let located = |idx: usize, loc: Located| new(Kind::Matched, vec![idx], Some(loc.page), Some(loc.bbox), loc.text, loc.how.into(), None);

    // Ô 「未」 trên tờ rơi (S11).
    let mut placeholders: Vec<(String, i64, BBox, String)> = Vec::new();
    let mut seen_placeholder = BTreeSet::new();
    for b in &index.blocks {
        for label in placeholder_labels(&b.text) {
            if seen_placeholder.insert((b.page, b.bbox[0] as i64, b.bbox[1] as i64, label.clone())) {
                placeholders.push((label, b.page, b.bbox, b.text.clone()));
            }
        }
    }

    // Chiều List → tờ rơi.
    let mut matched_boxes: Vec<(i64, BBox)> = Vec::new();
    let mut unresolved: Vec<(usize, MatchResult)> = Vec::new();
    for m in result.matches.iter() {
        let m = m.borrow();
        let Some(idx) = row_of(&m.record) else { continue };
        let row = &list.rows[idx];
        if !name_evidence(&m, row, &all_records[idx].variant_names) {
            unresolved.push((idx, m.clone()));
            continue;
        }
        if let (Some(p), Some(b)) = (m.page, m.bbox) {
            matched_boxes.push((p, b));
            if !is_category_frame(row) && !index.price_in_near(p, b, row) && !index.price_near(p, b, row) {
                findings.push(new(Kind::PriceInUnconfirmed, vec![idx], m.page, m.bbox, m.matched_text.clone(), format!("税込 {}", row.price_in_raw), Some(m.score)));
            }
        }
        findings.push(new(Kind::Matched, vec![idx], m.page, m.bbox, m.matched_text.clone(), String::new(), Some(m.score)));
    }
    for m in result.review.iter() {
        let m = m.borrow();
        let Some(idx) = row_of(&m.record) else { continue };
        let row = &list.rows[idx];
        // Tên chắc, giá bị giữ vì không đọc được 本体 (nét vẽ): xác nhận bằng 税込 / 本体 quanh ô.
        if m.score >= AUTO_MATCH && name_evidence(&m, row, &all_records[idx].variant_names) {
            if let (Some(p), Some(b)) = (m.page, m.bbox) {
                if index.price_near(p, b, row) {
                    matched_boxes.push((p, b));
                    findings.push(new(Kind::Matched, vec![idx], m.page, m.bbox, m.matched_text.clone(), "price_by_tax_included".into(), Some(m.score)));
                    continue;
                }
            }
        }
        unresolved.push((idx, m.clone()));
    }
    for m in result.missing.iter() {
        let m = m.borrow();
        if let Some(idx) = row_of(&m.record) {
            unresolved.push((idx, m.clone()));
        }
    }

    // Khớp phụ (S6) cho dòng còn lại; không được thì phân loại.
    for (idx, m) in unresolved {
        let row = &list.rows[idx];
        if let Some(loc) = index.locate(row, &all_records[idx].variant_names) {
            matched_boxes.push((loc.page, loc.bbox));
            findings.push(located(idx, loc));
            continue;
        }
        if m.score >= AUTO_MATCH && m.page.is_some() {
            let kind = if m.price_crosscheck == "fail" { Kind::PriceMismatch } else { Kind::Review };
            let detail = if m.price_crosscheck_note.is_empty() { m.price_reason.clone() } else { m.price_crosscheck_note.clone() };
            findings.push(new(kind, vec![idx], m.page, m.bbox, m.matched_text.clone(), detail, Some(m.score)));
            continue;
        }
        if m.score >= 80.0 && m.page.is_some() {
            findings.push(new(Kind::Review, vec![idx], m.page, m.bbox, m.matched_text.clone(), "tên khớp chưa chắc".into(), Some(m.score)));
            continue;
        }
        // Khung tên gộp đúng まとめ表示名 còn 「未」 mà khớp tên không ra (nhóm chỉ còn một mã): như luật khung tên gộp còn
        // 「未」 bên dưới (sau đó `business::matome_frame_to_review` đưa sang ②). Dòng có セールスコピー 「まとめ」 không theo luật này.
        if !copy_says_collective(row) {
            if let Some((label, page, holder, frame)) = index.matome_frame(row, &all_records[idx].variant_names, &placeholders) {
                findings.push(new(Kind::PendingPlaceholder, vec![idx], Some(page), Some(holder), format!("{label} 未"), frame, None));
                continue;
            }
        }
        // S11: còn thiếu nhưng có ô 「未」 khớp tên (hoặc ô 未 chung của đúng ngành).
        let name = key(&row.name);
        let holder = placeholders.iter().find(|(label, ..)| {
            let label_c = key(label);
            if GENERIC_PLACEHOLDERS.contains(&label_c.as_str()) {
                row.dept_name.contains(&label_c) || row.division_name.contains(&label_c)
            } else {
                label_c.chars().count() >= 3 && (name.contains(&label_c) || label_c.contains(&name))
            }
        });
        match holder {
            Some((label, page, bbox, _)) => findings.push(new(Kind::PendingPlaceholder, vec![idx], Some(*page), Some(*bbox), format!("{label} 未"), String::new(), None)),
            None => findings.push(new(Kind::Missing, vec![idx], None, None, m.matched_text.clone(), m.name_decision.clone(), Some(m.score))),
        }
    }

    // Ngoại lệ (người dùng chốt 2026-11-25): dòng mà セールスコピー của List chỉ thị gộp tên (`copy_says_collective`) không
    // theo luật dưới đây — khung tên gộp là cách đăng List yêu cầu, đúng tên gộp + đúng giá là khớp dù khung còn 「未」.
    // Khung tên gộp còn nhãn 「未」 (người dùng chốt 2026-11-18; 36ｗA 表: `おいしく果実ヨーグルト（各種）` + 「商品 未」,
    // List có キウイ / マスカット cùng まとめ表示名): tờ rơi chưa in tên riêng của mã và khung còn 「未」 → mã chưa đăng,
    // vào ① như dòng thiếu có ô 「未」 giữ chỗ (không ② / ⑤). Các mã phải đăng cùng Grouping nhận cùng kết luận.
    let mut frames: BTreeMap<usize, (String, i64, BBox, String)> = BTreeMap::new();
    for f in &findings {
        if !matches!(f.kind, Kind::Matched | Kind::Review | Kind::PriceInUnconfirmed | Kind::PriceMismatch) {
            continue;
        }
        let (Some(p), Some(b), [idx]) = (f.page, f.bbox, f.rows.as_slice()) else { continue };
        if frames.contains_key(idx) || copy_says_collective(&list.rows[*idx]) || !index.collective_only(&list.rows[*idx], &all_records[*idx].variant_names, p) {
            continue;
        }
        if let Some((label, holder, frame)) = index.holder_above(p, b, &f.flyer_text, &placeholders) {
            frames.insert(*idx, (label, p, holder, frame));
        }
    }
    if !frames.is_empty() {
        let group_of = |idx: usize| (list.rows[idx].origin.clone(), list.rows[idx].grouping_id.clone());
        let by_group: BTreeMap<(String, String), (String, i64, BBox, String)> = frames.iter().map(|(idx, fr)| (group_of(*idx), fr.clone())).collect();
        findings.retain(|f| !(matches!(f.kind, Kind::Matched | Kind::Review | Kind::PriceInUnconfirmed | Kind::PriceMismatch) && f.rows.len() == 1 && frames.contains_key(&f.rows[0])));
        for f in findings.iter_mut().filter(|f| matches!(f.kind, Kind::Missing | Kind::PendingPlaceholder)) {
            let Some(&idx) = f.rows.first() else { continue };
            let Some((label, page, holder, frame)) = by_group.get(&group_of(idx)) else { continue };
            if !copy_says_collective(&list.rows[idx]) && index.collective_only(&list.rows[idx], &all_records[idx].variant_names, *page) {
                *f = new(Kind::PendingPlaceholder, vec![idx], Some(*page), Some(*holder), format!("{label} 未"), frame.clone(), None);
            }
        }
        for (idx, (label, page, holder, frame)) in &frames {
            findings.push(new(Kind::PendingPlaceholder, vec![*idx], Some(*page), Some(*holder), format!("{label} 未"), frame.clone(), None));
        }
    }

    // Chiều tờ rơi → List.
    let published_names: HashMap<String, Vec<usize>> = list
        .rows
        .iter()
        .zip(&scopes)
        .filter(|(_, s)| s.is_publish())
        .fold(HashMap::new(), |mut acc, (r, _)| {
            acc.entry(key(&r.name)).or_insert_with(Vec::new).push(r.index);
            acc
        });
    for r in result.not_applicable_to_job.iter() {
        let r = r.borrow();
        let Some(record) = r.record.as_ref() else { continue };
        let Some(idx) = row_of(record) else { continue };
        let product = &r.product;
        let same_name = published_names.contains_key(&key(&list.rows[idx].name));
        if !scopes[idx].is_publish() && same_name && matched_boxes.iter().any(|(p, b)| *p == product.page && overlaps(*b, product.bbox)) {
            // Ô đã là của hàng phải đăng cùng tên (ví dụ むぎ茶 2L đăng, 1ケース 非掲載).
            continue;
        }
        let kind = match scopes[idx] {
            Scope::Publish(other) if other != side => Kind::WrongSide,
            Scope::Publish(_) => continue,
            _ if same_name => Kind::NotPublishedSameName,
            _ => Kind::NotPublishedOnFlyer,
        };
        findings.push(new(kind, vec![idx], Some(product.page), Some(product.bbox), product.raw_text.clone(), scopes[idx].key().into(), Some(r.best_score)));
    }
    for r in result.reverse_review.iter() {
        let r = r.borrow();
        let p = &r.product;
        if matched_boxes.iter().any(|(page, b)| *page == p.page && overlaps(*b, p.bbox)) {
            continue;
        }
        let rows = r.record.as_ref().and_then(row_of).into_iter().collect();
        findings.push(new(Kind::Review, rows, Some(p.page), Some(p.bbox), p.raw_text.clone(), "khối trên tờ rơi khớp chưa chắc".into(), Some(r.best_score)));
    }
    let placeholder_boxes: Vec<(i64, BBox)> = placeholders.iter().map(|(_, p, b, _)| (*p, *b)).collect();
    for r in result.not_in_active_list.iter() {
        let r = r.borrow();
        let p = &r.product;
        if placeholder_boxes.iter().chain(&matched_boxes).any(|(page, b)| *page == p.page && overlaps(*b, p.bbox)) {
            continue;
        }
        let kind = if product_like(&p.raw_text) { Kind::NotInList } else { Kind::NonProduct };
        findings.push(new(kind, Vec::new(), Some(p.page), Some(p.bbox), p.raw_text.clone(), String::new(), Some(r.best_score)));
    }
    for (label, page, bbox, text) in placeholders {
        findings.push(new(Kind::Placeholder, Vec::new(), Some(page), Some(bbox), text, format!("{label} 未"), None));
    }
    // ③ Ô còn khối xám thay ảnh: gắn với dòng List đã khớp ở ô đó (nếu có).
    let matched_rows: Vec<(i64, BBox, usize)> =
        findings.iter().filter(|f| f.kind == Kind::Matched).filter_map(|f| Some((f.page?, f.bbox?, *f.rows.first()?))).collect();
    // Chỉ khối xám chồng lên ô đã khớp một dòng List (hệ kiểm tờ rơi cũng bỏ dòng ③ không gắn được mã khi trả lời):
    // 38ｗA ウラ có viền nâu của banner `mandai pay 100円分` bị nhận là khối xám.
    // Tâm khối xám phải nằm trong ô (nới 30pt): khung banner lớn chỉ chạm mép ô hàng bên cạnh (まきばの空).
    let grow = |b: BBox| [b[0] - 30.0, b[1] - 30.0, b[2] + 30.0, b[3] + 30.0];
    let center_in = |b: BBox, c: BBox| {
        let (x, y) = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0);
        b[0] <= x && x <= b[2] && b[1] <= y && y <= b[3]
    };
    // Ảnh giữ chỗ có dạng ảnh sản phẩm (gần vuông); mép banner là dải dẹt (38ｗA: 98 × 18pt).
    let image_shaped = |b: BBox| {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        w.min(h) >= 25.0 && w.max(h) <= 3.0 * w.min(h)
    };
    for d in defects.iter().filter(|d| d.kind == "gray_block" && image_shaped(d.bbox) && visibly_gray(&doc, d.page, d.bbox)) {
        let rows: Vec<usize> = matched_rows.iter().filter(|(p, b, _)| *p == d.page && center_in(grow(*b), d.bbox)).map(|(_, _, i)| *i).take(1).collect();
        if !rows.is_empty() {
            findings.push(new(Kind::GrayBlock, rows, Some(d.page), Some(d.bbox), d.value.clone(), d.note.clone(), None));
        }
    }

    let pages_checked = doc.pages.iter().map(|p| p.page_no).collect();
    Ok(SideRun {
        side,
        proof_file: doc.name(),
        proof_sha256: doc.sha256().to_string(),
        pages_checked,
        flyer_blocks: inventory.products.len(),
        doc,
        index,
        findings,
        required_rows: required.len(),
        cells,
    })
}

/// Hai mặt cùng kiểm (S10, người dùng chốt 2026-11-12: "đang check 2 mặt AB, lệch giá mới đúng"): như hệ kiểm tờ rơi
/// (`matched_on_other_face`), hàng có ở mặt nào của job cũng là đã đăng; chỉ còn kiểm giá.
/// - Dòng không có ở mặt List ghi mà có ở mặt kia → một ⑤ ở mặt kia khi thấy đúng giá (ô đúng giá thứ hai bỏ, ô sai
///   giá → ② lệch giá); không ô nào thấy giá → ② giá chưa xác nhận.
/// - Hàng đã có ở mặt List ghi, in thêm ở mặt kia: thấy đúng giá 税込 **sát ô** → không báo; không thì ② lệch giá
///   (`OtherFacePrice`) để Claude đọc giá trên ảnh. Khung giảm giá không có giá để so → không báo.
/// - Ô đã thành ⑤ / ② của dòng List thì không còn là ④ "không có trong List" hay ② khớp chưa chắc của chính dòng đó.
pub fn link_sides(runs: &mut [SideRun], list: &ShuseiList, records: &[ListRecord]) {
    flag_other_face(runs, list, records);
    if runs.len() < 2 {
        return;
    }
    // Dòng có mặt ở mặt List ghi (đã khớp, kể cả khi giá còn ở ②).
    let present: Vec<BTreeSet<usize>> = runs
        .iter()
        .map(|r| {
            r.findings
                .iter()
                .filter(|f| matches!(f.kind, Kind::Matched | Kind::PriceInUnconfirmed | Kind::PriceMismatch))
                .flat_map(|f| f.rows.iter().copied())
                .collect()
        })
        .collect();
    for i in 0..runs.len() {
        let own_present = &present[1 - i];
        let run = &mut runs[i];
        let index = &run.index;
        let (wrong, mut kept): (Vec<Finding>, Vec<Finding>) = std::mem::take(&mut run.findings).into_iter().partition(|f| f.kind == Kind::WrongSide);
        let mut by_row: BTreeMap<usize, Vec<Finding>> = BTreeMap::new();
        for f in wrong {
            if let (Some(&idx), Some(_), Some(_)) = (f.rows.first(), f.page, f.bbox) {
                by_row.entry(idx).or_default().push(f);
            }
        }
        // (trang, ô, dòng List) của mọi ô mặt kia đã gắn với một dòng.
        let mut taken: Vec<(i64, BBox, usize)> = Vec::new();
        for (idx, cells) in by_row {
            let row = &list.rows[idx];
            for f in &cells {
                taken.push((f.page.unwrap_or(0), f.bbox.unwrap_or([0.0; 4]), idx));
            }
            if own_present.contains(&idx) {
                for mut f in cells {
                    let (p, b) = (f.page.unwrap_or(0), f.bbox.unwrap_or([0.0; 4]));
                    if is_category_frame(row) || index.price_in_close(p, b, row) {
                        continue;
                    }
                    f.kind = Kind::OtherFacePrice;
                    f.detail = format!("税込 {}", row.price_in_raw);
                    kept.push(f);
                }
                continue;
            }
            let ok: Vec<bool> = cells.iter().map(|f| index.price_near(f.page.unwrap_or(0), f.bbox.unwrap_or([0.0; 4]), row)).collect();
            let any_ok = ok.iter().any(|v| *v);
            let mut clean_done = false;
            for (mut f, price_ok) in cells.into_iter().zip(ok) {
                if price_ok {
                    if clean_done {
                        continue;
                    }
                    clean_done = true;
                    f.kind = Kind::Matched;
                    f.detail = "other_face".into();
                } else {
                    f.kind = if any_ok { Kind::OtherFacePrice } else { Kind::PriceInUnconfirmed };
                    f.detail = format!("税込 {}", row.price_in_raw);
                }
                kept.push(f);
            }
        }
        // Ô đã gắn dòng List ở mặt kia: bỏ ④ / khối không phải sản phẩm / ② khớp chưa chắc (của chính dòng đó) chồng lên.
        kept.retain(|g| {
            let (Some(p), Some(b)) = (g.page, g.bbox) else { return true };
            let covered = |rows_ok: &dyn Fn(usize) -> bool| taken.iter().any(|(tp, tb, idx)| *tp == p && overlaps(*tb, b) && rows_ok(*idx));
            match g.kind {
                Kind::NotInList | Kind::NonProduct => !covered(&|_| true),
                Kind::Review => !covered(&|idx| g.rows.is_empty() || g.rows.iter().all(|r| *r == idx)),
                _ => true,
            }
        });
        run.findings = kept;
    }
}

/// Dòng thiếu ở mặt này (kể cả dòng thiếu có ô 「未」 giữ chỗ) mà tìm thấy ở mặt kia thành dòng "in ở mặt kia"
/// (`WrongSide`); dòng đã có ở mặt kia thì không còn tính thiếu ở mặt này. Ô mặt kia đã khớp một dòng khác thì không lấy.
fn flag_other_face(runs: &mut [SideRun], list: &ShuseiList, records: &[ListRecord]) {
    if runs.len() < 2 {
        return;
    }
    let missing = |f: &Finding| matches!(f.kind, Kind::Missing | Kind::PendingPlaceholder);
    let mut moved: Vec<(usize, Finding)> = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let other = &runs[1 - i];
        let flagged: BTreeSet<usize> = other.findings.iter().filter(|f| f.kind == Kind::WrongSide).flat_map(|f| f.rows.iter().copied()).collect();
        for f in run.findings.iter().filter(|f| missing(f)) {
            let Some(&idx) = f.rows.first() else { continue };
            if flagged.contains(&idx) {
                continue;
            }
            let Some(loc) = other.index.locate(&list.rows[idx], &records[idx].variant_names) else { continue };
            let owned_by_other_row = other.findings.iter().any(|g| {
                matches!(g.kind, Kind::Matched | Kind::PriceInUnconfirmed | Kind::PriceMismatch)
                    && g.page == Some(loc.page)
                    && g.bbox.is_some_and(|b| same_box(b, loc.bbox))
                    && !g.rows.contains(&idx)
            });
            if owned_by_other_row {
                continue;
            }
            moved.push((1 - i, Finding { kind: Kind::WrongSide, rows: vec![idx], page: Some(loc.page), bbox: Some(loc.bbox), flyer_text: loc.text, detail: loc.how.into(), score: None }));
        }
    }
    for (target, finding) in moved {
        runs[target].findings.push(finding);
    }
    let wrong: Vec<BTreeSet<usize>> = runs.iter().map(|r| r.findings.iter().filter(|f| f.kind == Kind::WrongSide).flat_map(|f| f.rows.iter().copied()).collect()).collect();
    for i in 0..runs.len() {
        let other = &wrong[1 - i];
        runs[i].findings.retain(|f| !(missing(f) && f.rows.iter().all(|r| other.contains(r))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_grouped_names() {
        assert_eq!(
            expand_groups("各320g果実実感(つぶつぶいちごジャム・つぶつぶブルーベリージャム) 明治屋"),
            vec!["各320g果実実感つぶつぶいちごジャム".to_string(), "各320g果実実感つぶつぶブルーベリージャム".to_string()]
        );
        assert_eq!(expand_groups("スプーン印\n(上白糖・三温糖)"), vec!["スプーン印上白糖".to_string(), "スプーン印三温糖".to_string()]);
        assert!(expand_groups("2倍巻 トイレロール （シングル・ダブル）").contains(&"2倍巻トイレロールダブル".to_string()));
        assert!(expand_groups("ビーフカレー（中辛・辛口）").contains(&"ビーフカレー辛口".to_string()));
        assert_eq!(key("クリニカＰＲＯハミガキ"), key("クリニカPROハミガキ"));
        assert!(expand_groups("ギョーザ(各種)").is_empty());
    }

    #[test]
    fn finds_placeholders() {
        assert_eq!(placeholder_labels("10日火 農産 未 農産 未 おすすめ品 内容 未"), vec!["農産", "農産", "内容"]);
        assert_eq!(placeholder_labels("カルピス(白) 未"), vec!["カルピス(白)"]);
        assert!(placeholder_labels("未来").is_empty());
    }

    /// 36ｗA 表: khung `おいしく果実 ヨーグルト（各種）` có 「商品 未」 ngay trên; 「商品 未」 của ô 菓子パン phía trên bị ô giá
    /// 188円 chắn, 「商品 未」 của ô カスタード bên trái lệch cột.
    #[test]
    fn collective_frame_with_placeholder() {
        let block = |bbox: BBox, text: &str| Block::new(1, bbox, text, vec![text.to_string()]);
        let blocks = vec![
            block([192.486, 748.885, 240.805, 766.203], "おいしく果実 ヨーグルト（各種）"),
            block([192.755, 744.213, 216.755, 750.493], "オハヨー乳業"),
            block([198.698, 760.511, 246.613, 782.687], "本体 各128円"),
            block([208.698, 699.745, 246.613, 709.249], "税込(203.04円)"),
            block([132.917, 741.248, 185.784, 758.566], "・ カスタード メロンデニッシュ"),
        ];
        let page_text = key("おいしく果実 ヨーグルト（各種） オハヨー乳業 本体 各128円 ・ カスタード メロンデニッシュ");
        let index = FlyerIndex { blocks, pages: BTreeMap::from([(1, (page_text, Vec::new()))]), words: Vec::new() };
        let region = [92.486, 631.085, 340.805, 878.74];
        let own = ("商品".to_string(), 1, [201.944, 714.778, 223.275, 723.758], "商品 未".to_string());
        let pan = ("商品".to_string(), 1, [186.408, 687.531, 203.473, 694.715], "商品 未".to_string());
        let left = ("商品".to_string(), 1, [164.797, 722.404, 184.88, 731.383], "商品 未".to_string());

        let found = index.holder_above(1, region, "ヨーグルト（各種）", &[pan.clone(), left.clone(), own.clone()]).unwrap();
        assert_eq!((found.1, found.2.as_str()), (own.2, "おいしく果実 ヨーグルト（各種）"));
        assert!(index.holder_above(1, region, "ヨーグルト（各種）", &[pan, left]).is_none());

        let row = |name: &str, matome: &str| ShuseiRow { name: name.into(), grouping_id: "326126".into(), matome_chirashi: matome.into(), price_ex: Some(128), ..Default::default() };
        let kiwi = row("おいしく果実キウイヨーグルト", "おいしく果実ヨーグルト(各種)");
        assert!(index.collective_only(&kiwi, &["キウイヨーグルト".to_string()], 1));
        // Tên riêng có in trên trang → không phải khung chỉ có tên gộp.
        let melon = row("カスタードメロンデニッシュ", "カスタードメロンデニッシュ他(各種)");
        assert!(!index.collective_only(&melon, &[], 1));
        // Không có まとめ表示名 / Grouping → không xét.
        assert!(!index.collective_only(&row("おいしく果実キウイヨーグルト", ""), &[], 1));
        // セールスコピー chỉ thị gộp tên → khung tên gộp là cách đăng đúng, không theo luật 「未」 (2026-11-25).
        assert!(!copy_says_collective(&kiwi));
        assert!(copy_says_collective(&ShuseiRow { sales_copy: "※チラシ紙面<各種＞まとめる".into(), ..kiwi.clone() }));
        assert!(copy_says_collective(&ShuseiRow { sales_copy: "※チラシ紙面<各種＞まとめる※ 98円均一枠".into(), ..kiwi.clone() }));
        assert!(!copy_says_collective(&ShuseiRow { sales_copy: "菓子パン厳選8品A画像あり".into(), ..kiwi }));
    }

    #[test]
    fn line_heads_and_numbers() {
        assert_eq!(line_head("ホワイトバスサイズ（各種）"), "ホワイトバスサイズ");
        assert_eq!(line_head("・トイレのスッキーリ！"), "トイレのスッキーリ");
        assert_eq!(numbers("税込各(1,274.40円)"), vec![1274.4]);
        assert_eq!(group_thousands(1180), "1,180");
    }
}
