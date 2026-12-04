//! セールスコピー — dẫn chứng "dùng chung một ô giá" cho các dòng `business::sales_copy_to_review` đã chuyển từ ① sang ②
//! (người dùng 2026-11-25: "các sản phẩm có chung 1 ô giá trên tờ rơi sẽ có chung 1 text ở List … hãy đưa ra dẫn chứng
//! cho người check biết, không dùng lý do như trên báo cáo cũ").
//!
//! Một **nhóm ô giá** = các dòng phải đăng của cùng List gốc có cùng セールスコピー, cùng giá 本体, cùng mặt và cùng mã kỳ bán
//! (36ｗA: 「菓子パン厳選8品A画像あり」 có 24 dòng = 3 nhóm 8 sản phẩm: 表 98円 初日 / ウラ 108円 初日 / ウラ 108円 2日目). Tờ rơi in
//! một ô giá cho cả nhóm, không in tên riêng từng mã, nên chương trình không tìm thấy tên.
//!
//! Với mỗi dòng đã chuyển, module này:
//! - đổi câu tình trạng ("không tìm thấy trên tờ rơi") thành câu nêu nhóm dùng chung ô giá;
//! - ghi dẫn chứng phía List (các mã của nhóm) và phía tờ rơi (chỗ in đúng giá 税込 của List, kèm ảnh cắt quanh chỗ đó);
//! - ghi `hint.sales_copy_group` (JSON cho AI kiểm chứng) và `hint.sales_copy_lines` (dòng dẫn chứng của báo cáo).
//!
//! **Tình trạng theo kết quả AI kiểm chứng** (người dùng 2026-11-25, lượt 3: 消臭力（各種） không phải "dùng chung ô giá" mà
//! là khung tên gộp còn 「商品 未」 — AI đúng, câu của máy làm rối người kiểm): máy **không khẳng định** cách đăng. Chưa có kết
//! luận AI thì câu tình trạng chỉ nêu dữ kiện của List; có rồi thì câu tình trạng **là nội dung kết luận AI** của dòng
//! (`status_from_ai`), dòng `AI kiểm chứng` của báo cáo chỉ còn chữ kết luận (`hint.sales_copy_status_from_ai`).
//!
//! Cùng một giá 税込 có thể in ở nhiều ô (36ｗA 表: 105.84円 ở 4 chỗ — ô 菓子パン, khung 98円均一, hai sản phẩm lẻ). Lượt đầu
//! báo cáo đưa mọi chỗ làm ứng viên; AI kiểm chứng xem ảnh cắt và ghi `price_box` (tên file ảnh của ô giá dùng chung) trong
//! ai-review.json, lượt chạy lại `--ai-review` chỉ giữ ô đó (`load_price_boxes`).
//! Không đổi mục, màu, mã, `finding_id`, kết luận AI, số đếm. Dòng khác không bị đụng tới.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

use flyer_check::flyer::crops::{crop_region, DEFAULT_DPI};
use flyer_check::geometry::BBox;
use flyer_check::hashing::sha256_bytes;
use flyer_check::models::EvidenceRef;
use flyer_check::normalize::nfkc;
use flyer_check::report::Report;

use crate::business::{moved_by_sales_copy, period_label};
use crate::check::SideRun;
use crate::parse::{ShuseiList, ShuseiRow};
use crate::scope::{period_of, record_uid, scope_of, ListEdition, Scope, Side};

static NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d[\d,]*(?:\.\d+)?").unwrap());

/// `extractor` của bằng chứng "chỗ in giá của nhóm" (báo cáo in ảnh cắt của các bằng chứng này).
pub const PRICE_BOX_EXTRACTOR: &str = "sales-copy-price-box";
/// Vùng cắt quanh chỗ in giá: đủ thấy cả ô giá và ảnh sản phẩm quanh đó.
const REACH_X: f64 = 180.0;
const REACH_Y: f64 = 150.0;
/// Số chỗ in giá tối đa đưa vào dẫn chứng của một nhóm.
const MAX_SPOTS: usize = 6;

/// Khoá nhóm ô giá.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupKey {
    pub copy: String,
    pub side: Side,
    pub price_ex: Option<i64>,
    pub period: String,
    /// List gốc của dòng (`A`, `B`): như Grouping ID, chỉ so trong cùng một List.
    pub origin: String,
}

/// Nhóm ô giá của một dòng **phải đăng** có セールスコピー; `None` cho dòng không đăng / không có セールスコピー.
pub fn group_key(row: &ShuseiRow, edition: ListEdition) -> Option<GroupKey> {
    let copy = row.sales_copy.trim();
    let Scope::Publish(side) = scope_of(row, edition) else { return None };
    if copy.is_empty() {
        return None;
    }
    Some(GroupKey { copy: copy.to_string(), side, price_ex: row.price_ex, period: period_of(row, edition).to_string(), origin: row.origin.clone() })
}

/// Các số trong một chữ của tờ rơi (`税込（107.80円）` → 107.8; `1,080` → 1080).
fn numbers(text: &str) -> Vec<f64> {
    NUMBER_RE.find_iter(&nfkc(text)).filter_map(|m| m.as_str().replace(',', "").parse::<f64>().ok()).collect()
}

/// Một chỗ trên tờ rơi in đúng giá 税込 của List.
#[derive(Clone, Debug)]
struct Spot {
    run: usize,
    page: i64,
    word: BBox,
    region: BBox,
    text: String,
}

/// Mọi chỗ in đúng giá 税込 `want` (so theo giá trị, như S7), mặt List ghi trước. Giá 税込 chẵn (`110`) không định vị
/// được bằng chữ (trùng với giá 本体 của hàng khác) → rỗng.
fn price_spots(runs: &[SideRun], want: f64, first: Side) -> Vec<Spot> {
    if want <= 0.0 || (want - want.round()).abs() < 0.005 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by_key(|i| (runs[*i].side != first, *i));
    let mut out: Vec<Spot> = Vec::new();
    for i in order {
        for page in &runs[i].doc.pages {
            for w in &page.words {
                if !numbers(&w.text).iter().any(|v| (v - want).abs() < 0.005) {
                    continue;
                }
                let (cx, cy) = ((w.bbox[0] + w.bbox[2]) / 2.0, (w.bbox[1] + w.bbox[3]) / 2.0);
                // ODL có thể trả cùng một chữ hai lần (chồng nhau): chỉ lấy một.
                if out.iter().any(|s| s.run == i && s.page == page.page_no && cx >= s.word[0] - 5.0 && cx <= s.word[2] + 5.0 && cy >= s.word[1] - 5.0 && cy <= s.word[3] + 5.0) {
                    continue;
                }
                let region = [
                    (w.bbox[0] - REACH_X).max(0.0),
                    (w.bbox[1] - REACH_Y).max(0.0),
                    (w.bbox[2] + REACH_X).min(page.width),
                    (w.bbox[3] + REACH_Y).min(page.height),
                ];
                let text: String = w.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
                out.push(Spot { run: i, page: page.page_no, word: w.bbox, region, text });
            }
        }
    }
    out
}

fn fill(template: &str, pairs: &[(&str, String)]) -> String {
    pairs.iter().fold(template.to_string(), |acc, (k, v)| acc.replace(&format!("{{{k}}}"), v))
}

fn msg(lang: &str, key: &str) -> &'static str {
    let ja = lang == "ja";
    match key {
        "shared" => if ja { "リストにセールスコピー「{copy}」あり（同じセールスコピーの商品 {n} 点、{price}・{side}・販売期間 {period}）。チラシ上の掲載方法はAI検証で確認（未検証）" } else { "List có セールスコピー 「{copy}」 ({n} sản phẩm cùng セールスコピー, {price} · {side} · kỳ bán {period}); cách đăng trên tờ rơi do AI kiểm chứng xác định (chưa kiểm chứng)" },
        "single" => if ja { "リストにセールスコピー「{copy}」あり（同じセールスコピー・同じ価格・同じ面・同じ販売期間の商品は他になし）。チラシ上の掲載方法はAI検証で確認（未検証）" } else { "List có セールスコピー 「{copy}」 (không có sản phẩm khác cùng セールスコピー, cùng giá, cùng mặt, cùng kỳ bán); cách đăng trên tờ rơi do AI kiểm chứng xác định (chưa kiểm chứng)" },
        // Câu tình trạng cố định cho dòng AI kết luận chưa có trên tờ rơi (người dùng 2026-11-25, lượt 7: "viết lại lời có
        // nghĩa chung セールスコピー nhưng chưa đưa vào tờ rơi thôi").
        "nl_shared" => if ja { "セールスコピー「{copy}」は{others}と同じですが、この商品はまだチラシに掲載されていません" } else { "Cùng セールスコピー 「{copy}」 với {others}, nhưng sản phẩm này chưa được đưa vào tờ rơi" },
        "nl_single" => if ja { "セールスコピー「{copy}」（同じセールスコピーの商品はほかになし）。この商品はまだチラシに掲載されていません" } else { "Có セールスコピー 「{copy}」 (không chung với sản phẩm nào khác); sản phẩm này chưa được đưa vào tờ rơi" },
        "nl_many" => if ja { "ほか{k}商品" } else { "{k} sản phẩm khác" },
        "nl_many_found" => if ja { "ほか{k}商品（うち{m}商品はチラシに掲載済み）" } else { "{k} sản phẩm khác ({m} sản phẩm đã có trên tờ rơi)" },
        "nl_name_found" => if ja { "（掲載済み）" } else { " (đã có trên tờ rơi)" },
        "list_label" => if ja { "根拠（リスト）" } else { "Dẫn chứng (List)" },
        "flyer_label" => if ja { "根拠（チラシ）" } else { "Dẫn chứng (tờ rơi)" },
        "list_line" => if ja { "同じセールスコピー・同じ価格・同じ面・同じ販売期間の商品 {n} 点：{members}" } else { "{n} sản phẩm cùng セールスコピー, cùng giá, cùng mặt, cùng kỳ bán: {members}" },
        "found_mark" => if ja { "（チラシに掲載済み）" } else { " (đã có trên tờ rơi)" },
        "this_mark" => if ja { "（この行）" } else { " (dòng này)" },
        "spots_here" => if ja { "リストの税込{price}円が{side}に {k} か所" } else { "giá 税込{price}円 của List in ở {k} chỗ trên {side}" },
        "spots_many" => if ja { "（候補。該当する枠はAI検証で確認）" } else { " (ứng viên; ô nào thuộc sản phẩm này do AI kiểm chứng xác nhận)" },
        "spots_other" => if ja { "リストの税込{price}円が{side}（リストの面）に見つからず、{other}に {k} か所" } else { "không thấy giá 税込{price}円 của List trên {side} (mặt List ghi); thấy {k} chỗ trên {other}" },
        "spots_none" => if ja { "リストの税込{price}円が{faces}に見つからない（価格枠の価格をご確認ください）" } else { "không thấy giá 税込{price}円 của List trên {faces} (cần xem giá của ô giá)" },
        "spot_confirmed" => if ja { "AIが切り抜きで確認した価格枠（{side}）：リストの税込{price}円を表示（この価格は{side}に {k} か所）" } else { "ô giá AI xác nhận trên ảnh cắt ({side}): in đúng giá 税込{price}円 của List (giá này in ở {k} chỗ trên {side})" },
        "spots_skip" => if ja { "税込価格の文字では価格枠の位置を特定できない（リスト価格 {price}）" } else { "không định vị được ô giá bằng chữ giá 税込 (giá List {price})" },
        "spot_value" => if ja { "リストの税込{price}円の印字箇所：「{text}」" } else { "chỗ in giá 税込{price}円 của List: 「{text}」" },
        _ => "",
    }
}

/// Nội dung kết luận AI của dòng, bỏ chữ kết luận đứng đầu (`Không chắc → …`, `Đồng ý — …`, `判断不能 → …`): dùng làm câu
/// tình trạng của dòng có セールスコピー. Rỗng khi AI chỉ ghi chữ kết luận.
pub fn status_from_ai(text: &str) -> String {
    let text = text.trim();
    const HEADS: [&str; 12] = ["Không đồng ý", "không đồng ý", "Không chắc", "không chắc", "Đồng ý", "đồng ý", "不同意", "判断不能", "同意", "Disagree", "Unsure", "Agree"];
    let rest = HEADS.iter().find_map(|h| text.strip_prefix(h)).unwrap_or(text);
    rest.trim_start_matches(|c: char| c.is_whitespace() || "→⇒➡—–-:：>、,".contains(c)).trim().to_string()
}

/// Số tên sản phẩm cùng nhóm liệt kê trong câu tình trạng; nhiều hơn thì ghi số lượng.
const NL_MAX_NAMES: usize = 3;

/// Câu tình trạng của dòng có セールスコピー mà AI kết luận **chưa có trên tờ rơi** (`agree` / `unsure`): chỉ nói cùng
/// セールスコピー với sản phẩm nào và sản phẩm này chưa được đưa vào tờ rơi. `others`: (tên, đã có trên tờ rơi) của các
/// sản phẩm phải đăng khác có cùng chữ セールスコピー trong List.
pub fn not_listed_status(lang: &str, copy: &str, others: &[(String, bool)]) -> String {
    let ja = lang == "ja";
    if others.is_empty() {
        return fill(msg(lang, "nl_single"), &[("copy", copy.to_string())]);
    }
    let text = if others.len() <= NL_MAX_NAMES {
        let names: Vec<String> = others.iter().map(|(n, found)| format!("{n}{}", if *found { msg(lang, "nl_name_found") } else { "" })).collect();
        names.join(if ja { "、" } else { ", " })
    } else {
        let m = others.iter().filter(|(_, found)| *found).count();
        let pairs = [("k", others.len().to_string()), ("m", m.to_string())];
        fill(msg(lang, if m > 0 { "nl_many_found" } else { "nl_many" }), &pairs)
    };
    fill(msg(lang, "nl_shared"), &[("copy", copy.to_string()), ("others", text)])
}

fn price_text(row: &ShuseiRow) -> String {
    match row.price_ex {
        Some(ex) if ex > 0 => format!("本体{ex}円"),
        _ => "本体—".into(),
    }
}

/// `price_box` trong ai-review.json: ảnh cắt (tên file `SC-…-N.png`) mà AI xác nhận là ô giá dùng chung của dòng
/// (`finding_id` → tên file). Trường riêng của hệ 修正リスト, như `found_faces`. File hỏng / thiếu trường → rỗng.
pub fn load_price_boxes(path: &Path) -> HashMap<String, String> {
    let Ok(text) = std::fs::read_to_string(path) else { return HashMap::new() };
    let Ok(payload) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return HashMap::new() };
    let mut out = HashMap::new();
    for row in payload.get("reviews").and_then(Value::as_array).into_iter().flatten() {
        let (Some(id), Some(name)) = (row.get("finding_id").and_then(Value::as_str), row.get("price_box").and_then(Value::as_str)) else { continue };
        let name = name.trim().rsplit(['/', '\\']).next().unwrap_or("").to_string();
        if !name.is_empty() {
            out.insert(id.trim().to_string(), name);
        }
    }
    out
}

/// Ghi câu tình trạng + dẫn chứng nhóm ô giá cho mọi dòng đã chuyển vì セールスコピー. Trả lỗi cắt ảnh (chỉ cảnh báo).
/// `picks` = `load_price_boxes` (rỗng ở lượt đầu). Gọi sau `business::sales_copy_to_review`; gọi lại không thêm lần hai.
pub fn add_evidence(report: &mut Report, list: &ShuseiList, edition: ListEdition, runs: &[SideRun], out_dir: &Path, lang: &str, picks: &HashMap<String, String>) -> Vec<String> {
    let ja = lang == "ja";
    let by_uid: HashMap<String, usize> = list.rows.iter().enumerate().map(|(i, r)| (record_uid(r), i)).collect();
    let mut groups: BTreeMap<GroupKey, Vec<usize>> = BTreeMap::new();
    for (i, row) in list.rows.iter().enumerate() {
        if let Some(key) = group_key(row, edition) {
            groups.entry(key).or_default().push(i);
        }
    }
    // Mọi dòng phải đăng có cùng chữ セールスコピー (không xét giá / mặt / kỳ bán): câu tình trạng "cùng セールスコピー với …"
    // nói theo đúng chữ trong List.
    let mut by_copy: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, row) in list.rows.iter().enumerate() {
        if let Some(key) = group_key(row, edition) {
            by_copy.entry(key.copy).or_default().push(i);
        }
    }
    // Mã đã có ô riêng trên tờ rơi (⑤).
    let found: HashSet<String> = report.findings.iter().filter(|f| f.business_section == "clean").filter_map(|f| f.list_uid.clone()).collect();
    let faces: Vec<&str> = runs.iter().map(|r| r.side.label()).collect();
    let mut errors = Vec::new();
    // Ô giá AI xác nhận cho một dòng dùng cho cả nhóm của dòng đó.
    let mut picked: HashMap<GroupKey, String> = HashMap::new();
    for f in report.findings.iter().filter(|f| moved_by_sales_copy(f)) {
        let key = f.list_uid.as_ref().and_then(|uid| by_uid.get(uid)).and_then(|i| group_key(&list.rows[*i], edition));
        if let (Some(key), Some(name)) = (key, picks.get(&f.finding_id)) {
            picked.entry(key).or_insert_with(|| name.clone());
        }
    }
    // Chỗ in giá + ảnh cắt của từng nhóm: làm một lần cho cả nhóm.
    let mut spot_cache: HashMap<GroupKey, Vec<(Spot, Option<String>)>> = HashMap::new();

    for f in report.findings.iter_mut().filter(|f| moved_by_sales_copy(f) && !f.hint.contains_key("sales_copy_group")) {
        let Some(row) = f.list_uid.as_ref().and_then(|uid| by_uid.get(uid)).map(|i| &list.rows[*i]) else { continue };
        let Some(key) = group_key(row, edition) else { continue };
        let members: Vec<&ShuseiRow> = groups.get(&key).map(|idx| idx.iter().map(|i| &list.rows[*i]).collect()).unwrap_or_default();
        let period = if key.period.is_empty() { "—".to_string() } else { format!("{} ({})", key.period, period_label(&key.period)) };
        let pairs = [
            ("copy", key.copy.clone()),
            ("n", members.len().to_string()),
            ("price", price_text(row)),
            ("side", key.side.label().to_string()),
            ("period", period),
        ];
        // Máy chỉ nêu dữ kiện của List; đã có kết luận AI thì tình trạng là nội dung kết luận đó.
        let machine_status = fill(msg(lang, if members.len() > 1 { "shared" } else { "single" }), &pairs);
        let ai_status = status_from_ai(&f.ai_review);
        if !ai_status.is_empty() && (f.ai_verdict == "agree" || f.ai_verdict == "unsure") {
            // AI kết luận chưa có trên tờ rơi (dòng vẫn ở ②): câu tình trạng cố định, dễ hiểu; nhận xét chi tiết của AI vẫn
            // in đủ ở dòng `AI kiểm chứng` của báo cáo.
            let mut seen = HashSet::from([row.sima.clone()]);
            let others: Vec<(String, bool)> = by_copy
                .get(&key.copy)
                .into_iter()
                .flatten()
                .map(|i| &list.rows[*i])
                .filter(|m| seen.insert(m.sima.clone()))
                .map(|m| (m.name.clone(), found.contains(&record_uid(m))))
                .collect();
            f.message = not_listed_status(lang, &key.copy, &others);
            f.hint.insert("sales_copy_status".into(), json!("not_listed"));
            f.hint.insert("sales_copy_machine_status".into(), json!(machine_status));
        } else if ai_status.is_empty() {
            f.message = machine_status;
        } else {
            f.message = ai_status;
            f.hint.insert("sales_copy_status_from_ai".into(), json!(true));
            f.hint.insert("sales_copy_machine_status".into(), json!(machine_status));
        }

        let mut lines: Vec<Value> = Vec::new();
        if members.len() > 1 {
            let names: Vec<String> = members
                .iter()
                .map(|m| {
                    let mark = if m.index == row.index {
                        msg(lang, "this_mark")
                    } else if found.contains(&record_uid(m)) {
                        msg(lang, "found_mark")
                    } else {
                        ""
                    };
                    format!("{} {}{mark}", m.sima, m.name)
                })
                .collect();
            let line = fill(msg(lang, "list_line"), &[("n", members.len().to_string()), ("members", names.join(if ja { "／" } else { " / " }))]);
            lines.push(json!({ "label": msg(lang, "list_label"), "text": line }));
        }

        let price_in = row.price_in_raw.clone();
        let spots = spot_cache.entry(key.clone()).or_insert_with(|| {
            let hash = sha256_bytes(format!("{}|{}|{}|{:?}|{}|{}", list.header.orikomi, key.copy, key.side.label(), key.price_ex, key.period, key.origin).as_bytes())[..10].to_uppercase();
            let all = row.price_in().map(|want| price_spots(runs, want, key.side)).unwrap_or_default();
            all.into_iter()
                .take(MAX_SPOTS)
                .enumerate()
                .map(|(n, s)| {
                    let run = &runs[s.run];
                    let rel = format!("{}/{}/SC-{hash}-{}.png", flyer_check::datapaths::CROPS_DIR, run.side.label(), n + 1);
                    let crop = match crop_region(&run.doc, s.page, s.region, &out_dir.join(&rel), DEFAULT_DPI, 0.0) {
                        Ok(_) => Some(rel),
                        Err(e) => {
                            errors.push(format!("SC-{hash}-{}: {e}", n + 1));
                            None
                        }
                    };
                    (s, crop)
                })
                .collect()
        });
        let here = spots.iter().filter(|(s, _)| runs[s.run].side == key.side).count();
        let other_faces: Vec<&str> = runs.iter().filter(|r| r.side != key.side).map(|r| r.side.label()).collect();
        // Ô AI xác nhận (phải là một trong các ảnh cắt ứng viên của nhóm; tên lạ thì bỏ qua).
        let confirmed = picked.get(&key).and_then(|name| spots.iter().position(|(_, crop)| crop.as_deref().and_then(|c| c.rsplit('/').next()) == Some(name.as_str())));
        let flyer_line = if let Some(ci) = confirmed {
            let side = runs[spots[ci].0.run].side;
            let k = spots.iter().filter(|(s, _)| runs[s.run].side == side).count();
            fill(msg(lang, "spot_confirmed"), &[("price", price_in.clone()), ("side", side.label().into()), ("k", k.to_string())])
        } else if row.price_in().is_none_or(|p| (p - p.round()).abs() < 0.005) {
            fill(msg(lang, "spots_skip"), &[("price", f.price_label.clone())])
        } else if here > 0 {
            let mut t = fill(msg(lang, "spots_here"), &[("price", price_in.clone()), ("side", key.side.label().into()), ("k", here.to_string())]);
            if here > 1 {
                t += msg(lang, "spots_many");
            }
            t
        } else if !spots.is_empty() {
            fill(msg(lang, "spots_other"), &[("price", price_in.clone()), ("side", key.side.label().into()), ("other", other_faces.join(", ")), ("k", spots.len().to_string())])
        } else {
            fill(msg(lang, "spots_none"), &[("price", price_in.clone()), ("faces", faces.join(", "))])
        };
        lines.push(json!({ "label": msg(lang, "flyer_label"), "text": flyer_line }));

        // Mặt List ghi có chỗ in giá thì chỉ đưa các chỗ đó; không thì các chỗ ở mặt kia.
        let shown: Vec<&(Spot, Option<String>)> = match confirmed {
            Some(ci) => vec![&spots[ci]],
            None => spots.iter().filter(|(s, _)| here == 0 || runs[s.run].side == key.side).collect(),
        };
        let confirmed_crop: Option<String> = confirmed.and_then(|ci| spots[ci].1.clone());
        let mut spot_json = Vec::new();
        for (s, crop) in shown {
            let run = &runs[s.run];
            f.evidence.push(EvidenceRef {
                bbox: Some(s.region),
                crop_path: crop.clone(),
                extracted_value: fill(msg(lang, "spot_value"), &[("price", price_in.clone()), ("text", s.text.clone())]),
                extractor: PRICE_BOX_EXTRACTOR.into(),
                source_kind: "proof".into(),
                document_sha256: run.proof_sha256.clone(),
                ..EvidenceRef::new(run.proof_file.clone(), s.page)
            });
            spot_json.push(json!({ "face": run.side.label(), "page": s.page, "bbox": s.region, "text": s.text, "crop_path": crop }));
        }
        let member_json: Vec<Value> = members
            .iter()
            .map(|m| json!({ "sima": m.sima, "name": m.name, "found_individually": found.contains(&record_uid(m)), "this_row": m.index == row.index }))
            .collect();
        f.hint.insert(
            "sales_copy_group".into(),
            json!({
                "copy": key.copy, "side": key.side.label(), "price_ex": key.price_ex, "price_in": price_in, "period": key.period, "list": key.origin,
                "members": member_json, "price_spots": spot_json, "confirmed_price_box": confirmed_crop,
            }),
        );
        f.hint.insert("sales_copy_lines".into(), Value::Array(lines));
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(index: usize, sima: &str, copy: &str, price: i64, side: &str, period: &str) -> ShuseiRow {
        ShuseiRow {
            index,
            sima: sima.into(),
            name: format!("商品{index}"),
            sales_copy: copy.into(),
            price_ex: Some(price),
            period_large: period.into(),
            side_large: side.into(),
            origin: "A".into(),
            ..Default::default()
        }
    }

    /// 36ｗA 「菓子パン厳選8品A画像あり」: cùng セールスコピー nhưng khác mặt / giá / kỳ bán là các ô giá khác nhau.
    #[test]
    fn group_is_copy_price_side_period() {
        let a = row(0, "0001745030", "菓子パン厳選8品A画像あり", 98, "1", "01");
        let b = row(1, "0001783700", "菓子パン厳選8品A画像あり", 98, "1", "01");
        let ura = row(2, "0001673410", "菓子パン厳選8品A画像あり", 108, "2", "01");
        let day2 = row(3, "0001831280", "菓子パン厳選8品A画像あり", 108, "2", "02");
        let e = ListEdition::Large;
        assert_eq!(group_key(&a, e), group_key(&b, e));
        assert_ne!(group_key(&a, e), group_key(&ura, e));
        assert_ne!(group_key(&ura, e), group_key(&day2, e));
        // Không có セールスコピー / dòng không đăng: không thuộc nhóm nào.
        assert_eq!(group_key(&row(4, "0001", "  ", 98, "1", "01"), e), None);
        let mut hidden = row(5, "0002", "菓子パン厳選8品A画像あり", 98, "1", "01");
        hidden.hikeisai = true;
        assert_eq!(group_key(&hidden, e), None);
        // List khác (B) là nhóm khác.
        let mut other = row(6, "0003", "菓子パン厳選8品A画像あり", 98, "1", "01");
        other.origin = "B".into();
        assert_ne!(group_key(&a, e), group_key(&other, e));
    }

    #[test]
    fn not_listed_status_names_group_or_counts() {
        let o = |n: &str, f: bool| (n.to_string(), f);
        assert_eq!(
            not_listed_status("vi", "驚きの９８円均一", &[o("馬鈴薯（Ｌサイズ）", false), o("メークイン（Ｌサイズ）", false)]),
            "Cùng セールスコピー 「驚きの９８円均一」 với 馬鈴薯（Ｌサイズ）, メークイン（Ｌサイズ）, nhưng sản phẩm này chưa được đưa vào tờ rơi"
        );
        assert_eq!(not_listed_status("vi", "均一以外", &[]), "Có セールスコピー 「均一以外」 (không chung với sản phẩm nào khác); sản phẩm này chưa được đưa vào tờ rơi");
        let seven: Vec<(String, bool)> = (0..7).map(|i| o(&format!("P{i}"), i < 6)).collect();
        assert_eq!(
            not_listed_status("vi", "菓子パン厳選8品A画像あり", &seven),
            "Cùng セールスコピー 「菓子パン厳選8品A画像あり」 với 7 sản phẩm khác (6 sản phẩm đã có trên tờ rơi), nhưng sản phẩm này chưa được đưa vào tờ rơi"
        );
        assert_eq!(
            not_listed_status("ja", "万代カップ", &[o("A", true)]),
            "セールスコピー「万代カップ」はA（掲載済み）と同じですが、この商品はまだチラシに掲載されていません"
        );
    }

    #[test]
    fn status_is_ai_text_without_verdict_word() {
        assert_eq!(status_from_ai("Không chắc → khung 消臭力（各種） chỉ in tên gộp, còn 「商品 未」"), "khung 消臭力（各種） chỉ in tên gộp, còn 「商品 未」");
        assert_eq!(status_from_ai("Đồng ý — ウラ 31日: ô 菓子パン厳選8品 có 6 ảnh bao bì"), "ウラ 31日: ô 菓子パン厳選8品 có 6 ảnh bao bì");
        assert_eq!(status_from_ai("判断不能 → 「消臭力（各種）」の枠はまとめ名のみ、「商品 未」あり"), "「消臭力（各種）」の枠はまとめ名のみ、「商品 未」あり");
        assert_eq!(status_from_ai("同意：表・ウラのどちらにもない"), "表・ウラのどちらにもない");
        assert_eq!(status_from_ai("不同意 → 価格が違う"), "価格が違う");
        // Chỉ có chữ kết luận / chưa có kết luận: rỗng → giữ câu của máy.
        assert_eq!(status_from_ai("Không chắc"), "");
        assert_eq!(status_from_ai(""), "");
        // Không có chữ kết luận đứng đầu: giữ nguyên.
        assert_eq!(status_from_ai("khung chỉ in tên gộp"), "khung chỉ in tên gộp");
    }

    #[test]
    fn price_box_pick_is_read_as_file_name() {
        let path = std::env::temp_dir().join(format!("shusei-price-box-{}.json", std::process::id()));
        std::fs::write(&path, r#"{"reviews":[{"finding_id":"O-1","verdict":"agree","price_box":"切り抜き画像/表/SC-AB12-2.png"},{"finding_id":"O-2","price_box":" SC-AB12-1.png "},{"finding_id":"O-3"},{"finding_id":"O-4","price_box":""}]}"#).unwrap();
        let picks = load_price_boxes(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(picks.len(), 2);
        assert_eq!(picks["O-1"], "SC-AB12-2.png");
        assert_eq!(picks["O-2"], "SC-AB12-1.png");
    }

    #[test]
    fn numbers_read_flyer_price_text() {
        assert_eq!(numbers("105.84"), [105.84]);
        assert_eq!(numbers("\u{3000}税込（107.80円）になります。"), [107.8]);
        assert_eq!(numbers("税込1,080円"), [1080.0]);
        assert!(numbers("商品 未").is_empty());
    }
}
