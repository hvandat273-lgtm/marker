//! 「各」 trên tờ rơi (người dùng 2026-12-01, tờ 「バラ組注意点」 — 「各」の修正): ô in chung nhiều sản phẩm (nhiều dòng List cùng
//! Grouping ID, cùng giá, chung một chỗ in giá):
//! - dòng giới hạn 「お1人様…限り」 phải có 「各」 (「入稿データの限定数には「各」が入っていないので、複数の場合は必ず「各」イレル」);
//! - dung tích / khối lượng in gộp phải có 「各」 (「容量をまとめた場合 必ず「各」イレル」);
//! - ô **có dấu bó** (よりどり 2本 + giá 1本 in nhỏ): giá của bó **không được có** 「各」 (「このマークが入る場合 必ず「各」トル」);
//! - ô nhóm thường (không có dấu bó): giá 本体 / 税込 phải có 「各」.
//! Sai ở chỗ nào thì báo ở mục ②-1 (không đổi mục ①–⑤, không cộng vào số đếm). Ô một sản phẩm không xét.
//!
//! Đo trên 42w A 表: ô nhóm キユーピー マヨネーズ・ハーフ in 「お1人様各1本限り」「本体各278円」「税込各(300.24円)」; ô một sản phẩm
//! トマトケチャップ in 「お1人様1本限り」「本体158円」.

use std::collections::BTreeMap;

use flyer_check::geometry::BBox;
use flyer_check::normalize::nfkc;

use crate::check::{Kind, SideRun};
use crate::parse::ShuseiList;
use crate::scope::Side;

/// Vùng tìm giá quanh ô khớp (pt), như `PRICE_REACH` của `check`.
const REACH: f64 = 150.0;
/// Ô bó: giá lớn / 税込 của bó nằm sát giá 1本 (pt). 42w A ウラ: ô しょうが天 cách giá bó 350円 ~60pt, ô 中華まん bên dưới ~90pt.
const BUNDLE_REACH: f64 = 70.0;

#[derive(Clone, Debug)]
pub struct KakuWarn {
    pub side: Side,
    pub page: i64,
    /// Chỉ số dòng List (`ShuseiRow::index`) in chung ô.
    pub rows: Vec<usize>,
    /// Chỗ thiếu 「各」: `price_ex`, `price_in`, `size`, `limit`.
    pub missing: Vec<&'static str>,
    /// Chữ in trên tờ rơi ở các chỗ thiếu, vd `本体278円`, `税込(300.24円)`.
    pub printed: Vec<String>,
    /// Chỗ **thừa** 「各」 (ô có dấu bó mà giá bó vẫn in 各): `price_ex`, `price_in`; và chữ in ở đó.
    pub extra: Vec<&'static str>,
    pub extra_printed: Vec<String>,
    pub bbox: BBox,
    /// Mã SIMA, tên, List (file · trang) của các dòng (theo thứ tự List).
    pub simas: Vec<String>,
    pub names: Vec<String>,
    pub refs: Vec<(String, i64)>,
}

fn place(lang: &str, code: &str) -> &'static str {
    let ja = lang == "ja";
    match code {
        "price_ex" => if ja { "本体価格" } else { "giá 本体" },
        "price_in" => if ja { "税込価格" } else { "giá 税込" },
        "size" => if ja { "容量・重量" } else { "dung tích / khối lượng" },
        _ => if ja { "限定数（お1人様…限り）" } else { "giới hạn số lượng (お1人様…限り)" },
    }
}

/// Câu tình trạng của mục ②-1.
pub fn message(lang: &str, w: &KakuWarn) -> String {
    let ja = lang == "ja";
    let mut parts = Vec::new();
    if !w.missing.is_empty() {
        let places: Vec<&str> = w.missing.iter().map(|m| place(lang, m)).collect();
        parts.push(if ja {
            format!("複数商品を1つの枠で掲載していますが、{}に「各」がありません（チラシ：{}）", places.join("・"), w.printed.join("、"))
        } else {
            format!("Nhiều sản phẩm in chung một ô nhưng thiếu 「各」 ở {} (tờ rơi in: {})", places.join(", "), w.printed.join(", "))
        });
    }
    if !w.extra.is_empty() {
        let places: Vec<&str> = w.extra.iter().map(|m| place(lang, m)).collect();
        parts.push(if ja {
            format!("よりどり（バンドル）マークがある枠なのに、{}に「各」が付いています。「各」は取ります（チラシ：{}）", places.join("・"), w.extra_printed.join("、"))
        } else {
            format!("Ô có dấu bó (よりどり) nhưng {} vẫn in 「各」, phải bỏ 「各」 (tờ rơi in: {})", places.join(", "), w.extra_printed.join(", "))
        });
    }
    parts.join(if ja { "。" } else { "; " })
}

/// List (file · trang) theo ngôn ngữ báo cáo.
pub fn refs_text(lang: &str, w: &KakuWarn) -> Vec<String> {
    w.refs.iter().map(|(f, p)| if lang == "ja" { format!("{f}・ページ {p}") } else { format!("{f} · trang {p}") }).collect()
}

pub fn to_json(lang: &str, w: &KakuWarn) -> serde_json::Value {
    serde_json::json!({
        "face": w.side.label(),
        "page": w.page,
        "simas": w.simas,
        "names": w.names,
        "lists": refs_text(lang, w),
        "missing": w.missing,
        "printed": w.printed,
        "extra": w.extra,
        "extra_printed": w.extra_printed,
        "message": message(lang, w),
    })
}

fn compact(t: &str) -> String {
    nfkc(t).chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

fn center(b: BBox) -> (f64, f64) {
    ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
}

fn dist(a: BBox, b: BBox) -> f64 {
    let (ax, ay) = center(a);
    let (bx, by) = center(b);
    ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt()
}

/// Khoảng cách chọn giá của ô: chiều dọc nặng gấp 2.5 (giá in ngang hàng / ngay dưới tên; ô bên dưới cùng giá ở xa
/// theo chiều dọc — 42w A ウラ: ô 好きやねん 各358円 bên phải tên, ô 卓上味付海苔 358円 ngay dưới).
fn wdist(a: BBox, b: BBox) -> f64 {
    let (ax, ay) = center(a);
    let (bx, by) = center(b);
    (ax - bx).abs() + 2.5 * (ay - by).abs()
}

fn within(word: BBox, around: BBox, reach: f64) -> bool {
    word[0] < around[2] + reach && around[0] - reach < word[2] && word[1] < around[3] + reach && around[1] - reach < word[3]
}

fn union(a: BBox, b: BBox) -> BBox {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

pub fn thousands(n: i64) -> String {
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

/// `text` có số tiền `amount` đứng riêng (trước nó không phải chữ số / dấu phẩy / dấu chấm): `98円` không khớp `198円`.
fn has_amount(text: &str, amount: &str) -> bool {
    text.match_indices(amount).any(|(pos, _)| !text[..pos].chars().next_back().is_some_and(|c| c.is_ascii_digit() || c == ',' || c == '.'))
}

/// Số có đúng hai chữ số lẻ đầu tiên trong `text` (`税込(324` + `324.00` → 324.00; `税込246.24円` → 246.24).
fn decimal(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() && (i == 0 || !(chars[i - 1].is_ascii_digit() || chars[i - 1] == ',' || chars[i - 1] == '.')) {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == ',') {
                j += 1;
            }
            if j + 2 < chars.len() + 0 && chars[j] == '.' && chars[j + 1].is_ascii_digit() && chars[j + 2].is_ascii_digit() && chars.get(j + 3).map_or(true, |c| !c.is_ascii_digit()) {
                let n: String = chars[i..j + 3].iter().filter(|c| **c != ',').collect();
                return n.parse().ok();
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

/// Đơn vị của giá 1本 trong ô bó (`1本`, `1パック`, `1玉`…).
const UNITS: &[&str] = &["本", "パック", "p", "コ", "個", "袋", "枚", "缶", "箱", "束", "玉", "尾", "切", "ケース", "食", "組", "点", "セット"];

/// `1本` / `1玉` / `1コ`… — đơn vị của giá 1本, không phải dung tích.
fn unit_word(text: &str) -> bool {
    compact(text).strip_prefix('1').is_some_and(|u| UNITS.contains(&u))
}

/// Ô bó (よりどり 2本…): giá List in nhỏ sau 「1本」/「1パック」/「1コ」… hoặc 「…当り」 ngay bên trái, cùng hàng.
fn unit_price(words: &[(BBox, &str)], anchor: BBox, anchor_text: &str) -> bool {
    let unit = |t: &str| {
        let c = compact(t);
        let c = c.trim_end_matches("当たり").trim_end_matches("当り");
        compact(t).contains("当り") || compact(t).contains("当たり") || c.strip_prefix('1').is_some_and(|u| UNITS.contains(&u))
    };
    unit(anchor_text.split("本体").next().unwrap_or(""))
        || words.iter().any(|(b, t)| {
            let (_, cy) = center(*b);
            unit(t) && cy >= anchor[1] - 2.0 && cy <= anchor[3] + 2.0 && b[2] <= anchor[0] + 3.0 && anchor[0] - b[2] < 20.0
        })
}

/// Có chữ 「各」 ngay trước `anchor` không: trong cùng từ (`各278`, `各(300`), hoặc một từ chứa 各 nằm bên trái sát
/// anchor (cách mép trái ≤ `gap`), tâm dọc trong bề cao anchor.
fn kaku_before(words: &[(BBox, &str)], anchor: BBox, anchor_text: &str, gap: f64) -> bool {
    // 「各」 của giá: đứng riêng, `各(…`, `本体各`, hoặc dính số (`各278`); không tính 各 của dung tích (`各500ml`) / 各種.
    let price_kaku = |t: &str| {
        let c = compact(t);
        let rest = c.trim_start_matches("本体").trim_start_matches("税込");
        !c.contains("各種") && (rest == "各" || rest.starts_with("各(") || rest.strip_prefix('各').is_some_and(|r| r.chars().next().is_some_and(|ch| ch.is_ascii_digit()) && !r.chars().any(|ch| ch.is_alphabetic() && ch != '円')))
    };
    if price_kaku(anchor_text) {
        return true;
    }
    words.iter().any(|(b, t)| {
        let (cx, cy) = center(*b);
        price_kaku(t) && cy >= anchor[1] && cy <= anchor[3] && cx < anchor[0] + 15.0 && b[0] >= anchor[0] - gap
    })
}

/// Từ nằm trong dòng ghi chú 「※…」 (vd 「※レック「ダブルワイヤーマスク」(各種)は税込(107.80円)になります。」): không phải giá của ô.
fn in_note(words: &[(BBox, &str)], b: BBox) -> bool {
    let (_, cy) = center(b);
    words.iter().any(|(w, t)| {
        let c = compact(t);
        (c.starts_with('※') || c.contains("になります")) && w[1] <= cy && cy <= w[3] && w[0] <= b[0] + 1.0 && b[0] - w[0] < 300.0
    })
}

/// Vị trí chữ tên của dòng trong vùng khớp (vùng khớp của reconcile rộng hàng trăm pt, 42w A ウラ: ô カップヌードル
/// lấy nhầm giá 128円 của ô 豚肉ヘレブロック bên cạnh): từ chứa 4 (hoặc 3) ký tự đầu của tên, gần tâm vùng khớp nhất.
fn name_box(words: &[(BBox, &str)], name: &str, bbox: BBox) -> BBox {
    let key: String = compact(name).chars().filter(|c| !"()（）・".contains(*c)).collect();
    for n in [4, 3] {
        let head: String = key.chars().take(n).collect();
        if head.chars().count() < n {
            continue;
        }
        if let Some((b, _)) = words.iter().filter(|(b, t)| within(*b, bbox, 20.0) && compact(t).contains(&head)).min_by(|a, b| dist(a.0, bbox).total_cmp(&dist(b.0, bbox))) {
            return *b;
        }
    }
    bbox
}

pub fn check(list: &ShuseiList, runs: &[SideRun]) -> Vec<KakuWarn> {
    let debug = std::env::var("SHUSEI_DEBUG_KAKU").is_ok();
    let mut out = Vec::new();
    for run in runs {
        // Dòng khớp trên mặt này: (trang, bbox) — lần khớp đầu của mỗi dòng.
        let mut matched: BTreeMap<usize, (i64, BBox)> = BTreeMap::new();
        for f in run.findings.iter().filter(|f| f.kind == Kind::Matched) {
            if let (Some(p), Some(b), [idx]) = (f.page, f.bbox, f.rows.as_slice()) {
                matched.entry(*idx).or_insert((p, b));
            }
        }
        // Nhóm theo (List gốc, Grouping ID, trang, giá 本体).
        let mut groups: BTreeMap<(String, String, i64, i64), Vec<usize>> = BTreeMap::new();
        for (idx, (page, _)) in &matched {
            let row = &list.rows[*idx];
            let Some(ex) = row.price_ex else { continue };
            if row.grouping_id.is_empty() {
                continue;
            }
            groups.entry((row.origin.clone(), row.grouping_id.clone(), *page, ex)).or_default().push(*idx);
        }
        for ((_, gid, page, ex), idxs) in groups {
            if idxs.len() < 2 {
                continue;
            }
            let all_words = run.index.page_words(page);
            // Khung ô (nét khung vector) nhỏ nhất chứa tâm chữ tên của dòng đầu; chỉ tìm giá / 各 trong khung đó (giá lớn
            // của ô thường là nét vẽ, không giới hạn thì lấy nhầm giá cùng số của ô bên cạnh: 42w B 表 GOLD SPECIAL 598円
            // ↔ 弁当 598円 phía trên). Không có khung thì không kiểm nhóm này.
            let first_box = name_box(&all_words, &list.rows[idxs[0]].name, matched[&idxs[0]].1);
            let (fx, fy) = center(first_box);
            let frame = run
                .cells
                .iter()
                .filter(|c| c.page == page && c.bbox[0] <= fx && fx <= c.bbox[2] && c.bbox[1] <= fy && fy <= c.bbox[3])
                .min_by(|a, b| ((a.bbox[2] - a.bbox[0]) * (a.bbox[3] - a.bbox[1])).total_cmp(&((b.bbox[2] - b.bbox[0]) * (b.bbox[3] - b.bbox[1]))))
                .map(|c| c.bbox);
            if debug {
                let names: Vec<&str> = idxs.iter().map(|r| list.rows[*r].name.as_str()).collect();
                eprintln!("[kaku-frame] p{page} grp {gid} name={first_box:?} frame={frame:?} side={:?} ex={ex} names={names:?}", run.side);
            }
            let Some(frame) = frame else { continue };
            let words: Vec<(BBox, &str)> = all_words.iter().filter(|(b, _)| {
                let (cx, cy) = center(*b);
                frame[0] <= cx && cx <= frame[2] && frame[1] <= cy && cy <= frame[3]
            }).copied().collect();
            let in_key = list.rows[idxs[0]].price_in_raw.trim().to_string();
            let ex_keys = [format!("{ex}円"), format!("{}円", thousands(ex))];
            let nearest = |bbox: BBox, pred: &dyn Fn(&str) -> bool| -> Option<usize> {
                words
                    .iter()
                    .enumerate()
                    // Giá của một tên nằm bên phải hoặc bên dưới tên; giá nằm hẳn bên trái tên là của ô bên cạnh (36w B C/D
                    // ウラ: アクロン 「本体398円」 sát ngay trái tên ハミング, giá thật 「本体各398円」 của ハミング ở bên phải).
                    .filter(|(_, (b, t))| within(*b, bbox, REACH) && b[2] > bbox[0] - 2.0 && pred(&compact(t)) && !in_note(&words, *b))
                    .min_by(|a, b| wdist((a.1).0, bbox).total_cmp(&wdist((b.1).0, bbox)))
                    .map(|(i, _)| i)
            };
            // Anchor giá 本体 / 税込 gần nhất của từng dòng; các dòng chung anchor = in chung một ô.
            let mut clusters: BTreeMap<(Option<usize>, Option<usize>), Vec<usize>> = BTreeMap::new();
            let mut boxes: BTreeMap<usize, BBox> = BTreeMap::new();
            for idx in &idxs {
                let bbox = name_box(&words, &list.rows[*idx].name, matched[idx].1);
                boxes.insert(*idx, bbox);
                let a_ex = nearest(bbox, &|t: &str| ex_keys.iter().any(|k| has_amount(t, k)));
                let a_in = if in_key.is_empty() { None } else { nearest(bbox, &|t: &str| has_amount(t, &in_key)) };
                clusters.entry((a_ex, a_in)).or_default().push(*idx);
            }
            for ((a_ex, a_in), rows) in clusters {
                if rows.len() < 2 || (a_ex.is_none() && a_in.is_none()) {
                    continue;
                }
                let mut missing = Vec::new();
                let mut printed = Vec::new();
                let mut cell = boxes[&rows[0]];
                for r in &rows {
                    cell = union(cell, boxes[r]);
                }
                let bundle = a_ex.is_some_and(|i| unit_price(&words, words[i].0, words[i].1));
                let mut extra = Vec::new();
                let mut extra_printed = Vec::new();
                if bundle {
                    // Ô có dấu bó (よりどり 2本): giá List là giá 1本 in nhỏ. Giá của bó (本体300円 / 税込(324.00円)) **không được
                    // có 「各」** (「このマークが入る場合 必ず「各」トル」) → có 各 thì báo thừa. Không thấy 税込 của bó thì bỏ qua.
                    let (ab, _) = words[a_ex.unwrap()];
                    cell = union(cell, ab);
                    let h = ab[3] - ab[1];
                    // 税込 của bó: số `NNN.00` gần giá 1本, lớn hơn giá 1本, = 本体 × 1.08 (thực phẩm) hoặc × 1.10 (rượu,
                    // hàng khác — ほろよい 350円 → 385.00円).
                    let unit_in = in_key.replace(',', "").parse::<f64>().unwrap_or(0.0);
                    let tax = words
                        .iter()
                        .filter_map(|(b, t)| {
                            let v = decimal(&compact(t))?;
                            let base = [1.08, 1.10].iter().map(|r| v / r).find(|x| (x - x.round()).abs() < 0.01)?.round() as i64;
                            (within(*b, ab, BUNDLE_REACH) && v > unit_in + 0.5 && base > ex && base <= ex * 12).then_some((*b, *t, v, base))
                        })
                        .min_by(|a, b| dist(a.0, ab).total_cmp(&dist(b.0, ab)));
                    if let Some((tb, tt, v, total)) = tax {
                        cell = union(cell, tb);
                        if kaku_before(&words, tb, tt, 60.0) {
                            extra.push("price_in");
                            extra_printed.push(format!("税込 各({v:.2}円)"));
                        }
                        // Giá lớn của bó: chữ đúng số `total` (cao ≥ 1.8 lần giá 1本); là nét vẽ thì xét chữ 「各」 đứng riêng
                        // cạnh nhãn 「本体」 ngay trên dòng 税込 của bó.
                        let keys = [format!("{total}円"), format!("{}円", thousands(total))];
                        let big = words
                            .iter()
                            .filter(|(b, t)| within(*b, ab, BUNDLE_REACH) && b[3] - b[1] >= h * 1.8 && keys.iter().any(|k| has_amount(&compact(t), k)))
                            .min_by(|a, b| dist(a.0, ab).total_cmp(&dist(b.0, ab)));
                        let has = match big {
                            Some((bb, bt)) => {
                                cell = union(cell, *bb);
                                kaku_before(&words, *bb, bt, 60.0)
                            }
                            None => words.iter().any(|(w, t)| {
                                let (cx, cy) = center(*w);
                                let c = compact(t);
                                (c == "各" || c == "本体各") && cx >= tb[0] - 60.0 && cx <= tb[2] && cy < tb[1] + 2.0 && tb[1] - cy <= 45.0
                            }),
                        };
                        if has {
                            extra.push("price_ex");
                            extra_printed.push(format!("本体 各{}円", thousands(total)));
                        }
                    }
                } else {
                    if let Some(i) = a_ex {
                        let (b, t) = words[i];
                        cell = union(cell, b);
                        if !kaku_before(&words, b, t, 45.0) {
                            missing.push("price_ex");
                            printed.push(format!("本体{}円", thousands(ex)));
                        }
                    }
                    if let Some(i) = a_in {
                        let (b, t) = words[i];
                        cell = union(cell, b);
                        if !kaku_before(&words, b, t, 60.0) {
                            missing.push("price_in");
                            printed.push(format!("税込({in_key}円)"));
                        }
                    }
                }
                let cell_words: Vec<(BBox, &str)> = words.iter().filter(|(b, _)| within(*b, cell, 10.0)).copied().collect();
                // Dung tích in chung: ≥2 dòng cùng 容量 mà ô in chữ đó ít lần hơn số dòng.
                let mut sizes: BTreeMap<String, usize> = BTreeMap::new();
                for r in &rows {
                    let s = compact(&list.rows[*r].size);
                    // `1玉` / `1コ`… là đơn vị của giá (ô bó in 「1玉 本体38円」), không phải dung tích gộp.
                    if s.chars().count() >= 2 && !unit_word(&s) {
                        *sizes.entry(s).or_default() += 1;
                    }
                }
                for (size, n) in sizes.iter().filter(|(_, n)| **n >= 2) {
                    let hits: Vec<&(BBox, &str)> = cell_words.iter().filter(|(_, t)| compact(t).contains(size.as_str())).collect();
                    if hits.is_empty() || hits.len() >= *n {
                        continue;
                    }
                    let lone = |b: BBox| words.iter().any(|(w, t)| compact(t) == "各" && center(*w).1 >= b[1] && center(*w).1 <= b[3] && w[2] <= b[0] + 3.0 && b[0] - w[2] < 15.0);
                    if !hits.iter().any(|(b, t)| compact(t).contains(&format!("各{size}")) || lone(*b)) {
                        missing.push("size");
                        printed.push(nfkc(&list.rows[rows[0]].size));
                    }
                }
                // Giới hạn số lượng: ≥2 dòng có 限定情報 và ô có chữ お1人様.
                let limited = rows.iter().filter(|r| !list.rows[**r].limit_info.trim().is_empty()).count();
                if limited >= 2 {
                    // Dòng 「お1人様…限り」 in ở đầu ô: trong khung (cả dải tiêu đề sát trên mép khung, 36w 表 カゴメ
                    // 「お1人様各2本限り」), phía trên tên, gần tên nhất (42w A 表: ô マヨネーズ・ハーフ 「お1人様各1本限り」 trên tên,
                    // 「お1人様1本限り」 của ô bên dưới gần hơn nếu xét cả phía dưới).
                    let names = rows.iter().fold(boxes[&rows[0]], |acc, r| union(acc, boxes[r]));
                    let lim = all_words
                        .iter()
                        .filter(|(b, t)| {
                            let (cx, cy) = center(*b);
                            frame[0] <= cx && cx <= frame[2] && frame[1] - 25.0 <= cy && cy <= names[1] + 2.0 && compact(t).contains("お1人様")
                        })
                        .min_by(|a, b| wdist(a.0, names).total_cmp(&wdist(b.0, names)));
                    if let Some((b, _)) = lim {
                        let area = [b[0] - 5.0, b[1] - 2.0, b[2] + 40.0, b[3] + 25.0];
                        let ok = all_words.iter().any(|(w, t)| t.contains('各') && !t.contains("各種") && within(*w, area, 0.0) && !compact(t).ends_with("ml") && !compact(t).ends_with('g'));
                        if !ok {
                            missing.push("limit");
                            printed.push(nfkc(&list.rows[rows[0]].limit_info));
                        }
                    }
                }
                if debug {
                    let names: Vec<&str> = rows.iter().map(|r| list.rows[*r].name.as_str()).collect();
                    let cw: Vec<&str> = cell_words.iter().map(|(_, t)| *t).collect();
                    eprintln!("[kaku] {:?} p{page} grp {gid} {ex}円 bundle={bundle} {names:?} missing={missing:?} printed={printed:?} extra={extra:?} cell={cell:?}\n        words={cw:?}", run.side);
                }
                if !missing.is_empty() || !extra.is_empty() {
                    // Thứ tự cố định: 本体 → 税込 → 容量 → 限定数.
                    const ORDER: [&str; 4] = ["price_ex", "price_in", "size", "limit"];
                    let mut pairs: Vec<(&'static str, String)> = missing.into_iter().zip(printed).collect();
                    pairs.sort_by_key(|(m, _)| ORDER.iter().position(|o| o == m));
                    let (missing, printed): (Vec<&'static str>, Vec<String>) = pairs.into_iter().unzip();
                    let simas = rows.iter().map(|r| list.rows[*r].sima.clone()).collect();
                    let names = rows.iter().map(|r| list.rows[*r].name.clone()).collect();
                    let mut refs: Vec<(String, i64)> = Vec::new();
                    for r in &rows {
                        let row = &list.rows[*r];
                        let file = if row.source_file.is_empty() { list.source_file.clone() } else { row.source_file.clone() };
                        let one = (file, row.page);
                        if !refs.contains(&one) {
                            refs.push(one);
                        }
                    }
                    let mut ex_pairs: Vec<(&'static str, String)> = extra.into_iter().zip(extra_printed).collect();
                    ex_pairs.sort_by_key(|(m, _)| ORDER.iter().position(|o| o == m));
                    let (extra, extra_printed): (Vec<&'static str>, Vec<String>) = ex_pairs.into_iter().unzip();
                    out.push(KakuWarn { side: run.side, page, rows, missing, printed, extra, extra_printed, bbox: cell, simas, names, refs });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_stands_alone() {
        assert!(has_amount("98円", "98円"));
        assert!(has_amount("本体98円", "98円"));
        assert!(!has_amount("198円", "98円"));
        assert!(!has_amount("1,098円", "098円"));
        assert!(has_amount("各(105.84円)", "105.84"));
        assert!(!has_amount("1105.84", "105.84"));
    }

    #[test]
    fn decimal_reads_tax() {
        assert_eq!(decimal("324.00"), Some(324.0));
        assert_eq!(decimal("税込246.24円"), Some(246.24));
        assert_eq!(decimal("税込(324"), None);
        assert_eq!(decimal("1,166.40円"), Some(1166.4));
    }

    #[test]
    fn unit_price_needs_unit_word() {
        let anchor = [100.0, 10.0, 130.0, 20.0];
        assert!(unit_price(&[([90.0, 10.0, 99.0, 20.0], "1本")], anchor, "本体158円"));
        assert!(unit_price(&[([85.0, 10.0, 99.0, 20.0], "1パック")], anchor, "本体178円"));
        assert!(!unit_price(&[([80.0, 10.0, 99.0, 20.0], "105g")], anchor, "本体238円"));
        assert!(unit_price(&[], anchor, "1本当り本体158円"));
    }

    #[test]
    fn kaku_of_price_not_of_size() {
        let anchor = [100.0, 10.0, 140.0, 30.0];
        assert!(kaku_before(&[([90.0, 15.0, 99.0, 25.0], "各")], anchor, "350円", 60.0));
        assert!(kaku_before(&[], anchor, "各278", 60.0));
        assert!(!kaku_before(&[([60.0, 15.0, 99.0, 25.0], "各500ml")], anchor, "350円", 60.0));
        assert!(!kaku_before(&[([90.0, 15.0, 99.0, 25.0], "（各種）")], anchor, "350円", 60.0));
    }
}
