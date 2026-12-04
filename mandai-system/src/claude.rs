//! Mục ② theo kết luận của Claude (người dùng chốt 2026-11-12: "bỏ quyết định khớp máy ở mục 2, ưu tiên quyết định
//! của Claude"). Dòng ② là chỗ máy ghép một ô trên tờ rơi với một mã 修正リスト mà chưa chắc (tên khớp chưa chắc, giá
//! chưa xác nhận, lệch giá ở ô in thêm, lệch mặt khi kiểm một mặt, trùng tên dòng không đăng). Kết luận khớp của máy ở
//! đó chỉ là gợi ý; Claude xem ảnh cắt và quyết dòng đi mục nào.
//!
//! Chạy **sau** `flyer_check::report::apply_ai_review` (bảng chuyển mục của hệ kiểm tờ rơi giữ nguyên, chỉ gọi không
//! sửa), gồm hai bước:
//! 1. Từng dòng máy xếp ②, theo `verdict` / `label` của Claude:
//!    - `verified_match`: ô đúng mã → ⑤ khi giá khớp (hệ kiểm tờ rơi làm); mã không đăng ở bản này → ④
//!      `not_applicable_to_job`; mã của mặt chưa đính kèm (kiểm một mặt) → giữ ② lệch mặt.
//!    - `wrong_match` / `not_on_flyer` / nhãn không phải sản phẩm: ô không phải mã máy ghép → bỏ ghép. Mã của job mà
//!      Claude đã tìm đủ mọi mặt của job → ① cho mã; chưa đủ mặt → bỏ ghép nếu mã đã có kết luận khác, không thì giữ ②.
//!    - `unknown_product`: ô là sản phẩm thật không có trong 修正リスト → ④ `not_in_active_list` (cộng ① cho mã khi
//!      mã của job chưa có kết luận nào và Claude đã tìm đủ mặt).
//!    - `agree` / `unsure` → giữ ②.
//! 2. Gom theo mã — **một mã một kết luận**: có ⑤ thì giữ một ⑤ (ô in thêm đúng giá → `confirmed_extra`, ① của mã →
//!    `superseded`); còn ② thì ① do Claude tạo bị bỏ; còn lại một ①. Dòng rời báo cáo vào `Built::ai_dropped`.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use flyer_check::hashing::sha256_bytes;
use flyer_check::models::Finding as Row;
use flyer_check::report::AiReviewEntry;

use crate::business::{self, Built};
use crate::check::SideRun;

/// Mã máy của mục ②.
const REVIEW_CODES: [&str; 3] = ["uncertain_match", "face_mismatch", "hikeisai_same_name"];
/// Nhãn ④ (Phân loại) Claude dùng cho chữ không phải sản phẩm.
const NON_PRODUCT_LABELS: [&str; 5] = ["dummy_text", "section_heading", "notice_text", "attribute_fragment", "list_fragment"];

pub fn machine_code(f: &Row) -> &str {
    f.machine.as_ref().map(|m| m.code.as_str()).unwrap_or(&f.code)
}

fn machine_section(f: &Row) -> &str {
    f.machine.as_ref().map(|m| m.business_section.as_str()).unwrap_or(&f.business_section)
}

/// Dòng máy xếp ② (trước khi áp kết luận AI).
pub fn is_machine_review(f: &Row) -> bool {
    machine_section(f) == "review" && REVIEW_CODES.contains(&machine_code(f))
}

/// Dòng ① tạo thêm từ một dòng ② (`unknown_product` của mã chưa có kết luận): không phải một kết luận AI riêng.
pub fn is_derived(f: &Row) -> bool {
    f.hint.contains_key("derived_from")
}

/// Dòng bắt buộc có kết luận AI: như hệ kiểm tờ rơi, cộng **mọi** dòng ② (Claude quyết ②).
pub fn requires_review(f: &Row) -> bool {
    !is_derived(f) && (flyer_check::report::requires_ai_review(f) || is_machine_review(f))
}

fn scope(f: &Row) -> &str {
    f.expected.get("scope").and_then(Value::as_str).unwrap_or("")
}

/// Dòng List phải đăng ở bản này (mặt nào cũng được).
fn publishable(f: &Row) -> bool {
    f.list_key.is_some() && scope(f) == "publish"
}

/// Dòng List phải đăng ở **một mặt có trong job** (kiểm một mặt thì mã của mặt kia không thuộc job).
fn in_job(f: &Row, faces: &[&str]) -> bool {
    publishable(f) && f.expected.get("publish_side").and_then(Value::as_str).is_some_and(|s| faces.contains(&s))
}

fn text(lang: &str, key: &str) -> &'static str {
    let ja = lang == "ja";
    match key {
        "not_published" => if ja { "修正リストで掲載しない行（{scope}）がチラシに掲載されています" } else { "Dòng 修正リスト không đăng ({scope}) lại có trên tờ rơi" },
        "not_in_list" => if ja { "チラシにあるが修正リストにない商品" } else { "Có trên tờ rơi nhưng không có trong 修正リスト" },
        _ => "",
    }
}

/// Claude đã ghi (trường có cấu trúc) là đã tìm trên mọi mặt của job (`表`, `ウラ`; `裏` = `ウラ`). Rỗng = chưa.
fn checked_all_faces(entry: &AiReviewEntry, faces: &[&str]) -> bool {
    let checked: Vec<String> = entry.checked_faces.iter().map(|f| flyer_check::normalize::nfkc(f.trim()).to_uppercase()).collect();
    !faces.is_empty() && faces.iter().all(|face| checked.iter().any(|c| c == face || (c == "裏" && *face == "ウラ")))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Keep,
    /// Về lại kết luận ② của máy (hệ kiểm tờ rơi đã chuyển mà không đủ căn cứ theo luật của 修正リスト).
    Restore,
    ToOmission,
    ToNotApplicable,
    ToUnknown,
    /// Ô là sản phẩm không có trong List, mã của job chưa có kết luận nào: ô → ④ và thêm một dòng ① cho mã.
    ToUnknownAndOmission,
    Drop,
}

/// Căn cứ cho một dòng ②.
struct Ctx {
    /// Mã phải đăng ở bản này.
    publishable: bool,
    /// Mã phải đăng ở một mặt có trong job.
    in_job: bool,
    /// Mã đã có kết luận ⑤ / ① ở một dòng không phải ②.
    concluded: bool,
    /// Claude đã tìm đủ mọi mặt của job.
    all_faces: bool,
}

fn decide(f: &Row, entry: &AiReviewEntry, c: &Ctx) -> Action {
    // Bảng chuyển mục của hệ kiểm tờ rơi đã chạy: sửa phần không hợp với phạm vi 修正リスト.
    match f.ai_outcome.as_str() {
        "moved_to_clean" => {
            return if !c.publishable {
                Action::ToNotApplicable
            } else if !c.in_job {
                // Mã của mặt chưa đính kèm: đúng mã, nhưng mặt List ghi chưa kiểm → giữ ② lệch mặt.
                Action::Restore
            } else {
                Action::Keep
            };
        }
        "moved_to_omission" => {
            return if !c.in_job {
                Action::Drop
            } else if !c.all_faces {
                Action::Restore
            } else {
                Action::Keep
            };
        }
        _ => {}
    }
    if entry.verdict != "disagree" {
        return Action::Keep;
    }
    let label = entry.label.as_str();
    let not_this_code = label == "wrong_match" || label == "not_on_flyer" || NON_PRODUCT_LABELS.contains(&label);
    if label == "verified_match" {
        if f.list_key.is_some() && (!c.publishable || machine_code(f) == "hikeisai_same_name") {
            Action::ToNotApplicable
        } else {
            // Giá chưa khớp (hệ kiểm tờ rơi giữ ②) hoặc lệch mặt khi kiểm một mặt.
            Action::Keep
        }
    } else if not_this_code {
        if f.list_key.is_none() || !c.in_job {
            Action::Drop
        } else if c.all_faces {
            Action::ToOmission
        } else if c.concluded {
            Action::Drop
        } else {
            Action::Keep
        }
    } else if label == "unknown_product" {
        if !c.in_job || c.concluded {
            Action::ToUnknown
        } else if c.all_faces {
            Action::ToUnknownAndOmission
        } else {
            Action::Keep
        }
    } else {
        Action::Keep
    }
}

fn restore(f: &mut Row) {
    let Some(m) = f.machine.as_ref() else { return };
    f.level = m.level.clone();
    f.code = m.code.clone();
    f.message = m.message.clone();
    f.business_section = m.business_section.clone();
    f.recommendation = m.recommendation.clone();
    f.face = m.face.clone();
    f.needs_human = m.needs_human;
    f.evidence = m.evidence.clone();
    f.hint = m.hint.clone();
    f.ai_outcome.clear();
}

fn to_omission(f: &mut Row, runs: &[SideRun]) {
    f.code = "not_on_flyer".into();
    f.level = "ORANGE".into();
    f.business_section = "listing_omission".into();
    f.message = if runs.len() > 1 { "missing_both_faces" } else { "missing" }.into();
    f.recommendation = "rec_add_missing".into();
    f.face = runs.iter().map(|r| r.side.label()).collect::<Vec<_>>().join(", ");
    f.needs_human = true;
    let mut evidence = business::coverage(runs);
    evidence.append(&mut f.evidence);
    f.evidence = evidence;
    f.ai_outcome = "moved_to_omission".into();
}

fn to_not_applicable(f: &mut Row, lang: &str) {
    let scope = f.expected.get("scope_label").and_then(Value::as_str).unwrap_or("").to_string();
    f.code = "not_applicable_to_job".into();
    f.level = "RED".into();
    f.business_section = "erroneous_listing".into();
    f.message = text(lang, "not_published").replace("{scope}", &scope);
    f.recommendation = "rec_fix_scope".into();
    f.needs_human = false;
    f.ai_outcome = "moved_to_erroneous".into();
}

/// Ô → ④ "không có trong 修正リスト": bỏ mã máy ghép nhầm (giữ trong `expected.machine_list_key` để truy vết).
fn to_unknown(f: &mut Row, lang: &str) {
    let mut expected = Map::new();
    if let Some(key) = &f.list_key {
        expected.insert("machine_list_key".into(), json!(key));
        expected.insert("machine_product_name".into(), json!(f.product_name.clone().unwrap_or_default()));
    }
    f.expected = expected;
    f.list_key = None;
    f.list_uid = None;
    f.product_name = None;
    f.price_ex = None;
    f.price_in = None;
    f.price_label.clear();
    f.price_required = None;
    f.dept_code.clear();
    f.dept_name.clear();
    f.dept_sub.clear();
    f.day_spec.clear();
    f.list_source_file.clear();
    f.list_source_page = None;
    f.code = "not_in_active_list".into();
    f.level = "RED".into();
    f.business_section = "erroneous_listing".into();
    f.message = text(lang, "not_in_list").into();
    f.recommendation = "rec_remove_unknown".into();
    f.needs_human = false;
    f.hint.insert("code".into(), json!("unknown_product"));
    f.hint.insert("source".into(), json!("ai_review"));
    f.ai_outcome = "moved_to_erroneous".into();
}

/// Khung giảm giá theo nhóm (S12): List không có giá để soát. Claude thấy đúng ô (`verified_match`) là đủ → ⑤ (hệ
/// kiểm tờ rơi giữ ② vì "chưa soát được giá").
fn frame_verified(f: &mut Row) {
    let frame = f.expected.get("category_frame").and_then(Value::as_bool).unwrap_or(false);
    if frame && f.ai_label == "verified_match" && f.ai_verdict == "disagree" && f.recommendation == "rec_ai_price_unverified" {
        f.code = "matched_on_flyer".into();
        f.message = "matched_on_flyer".into();
        f.level = "GREEN".into();
        f.business_section = "clean".into();
        f.recommendation.clear();
        f.needs_human = false;
        f.ai_outcome = "moved_to_clean".into();
    }
}

/// Dòng do Claude tạo / chuyển từ ② (được bỏ khi mâu thuẫn với kết luận khác của cùng mã).
fn from_claude(f: &Row) -> bool {
    is_machine_review(f) || is_derived(f)
}

/// Bước 2: một mã một kết luận. Trả (dòng giữ, dòng rời báo cáo).
fn consolidate(rows: Vec<Row>) -> (Vec<Row>, Vec<Row>) {
    let mut by_uid: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(uid) = &r.list_uid {
            if matches!(r.business_section.as_str(), "clean" | "review" | "listing_omission") {
                by_uid.entry(uid.clone()).or_default().push(i);
            }
        }
    }
    // chỉ số → ai_outcome mới khi rời báo cáo.
    let mut leave: HashMap<usize, &'static str> = HashMap::new();
    for idxs in by_uid.values() {
        let section = |i: &usize| rows[*i].business_section.as_str();
        let clean: Vec<usize> = idxs.iter().copied().filter(|i| section(i) == "clean").collect();
        let review = idxs.iter().any(|i| section(i) == "review");
        let omission: Vec<usize> = idxs.iter().copied().filter(|i| section(i) == "listing_omission").collect();
        if !clean.is_empty() {
            // Giữ ⑤ của máy nếu có, không thì ⑤ đầu tiên; ⑤ khác do Claude chuyển từ ② là ô in thêm đúng giá.
            let keep = clean.iter().copied().find(|i| !from_claude(&rows[*i])).unwrap_or(clean[0]);
            for i in clean.iter().copied().filter(|i| *i != keep && from_claude(&rows[*i])) {
                leave.insert(i, "confirmed_extra");
            }
            for i in omission {
                leave.insert(i, if from_claude(&rows[i]) { "dropped" } else { "superseded" });
            }
        } else if review {
            for i in omission.into_iter().filter(|i| from_claude(&rows[*i])) {
                leave.insert(i, "dropped");
            }
        } else {
            let keep = omission.iter().copied().find(|i| !from_claude(&rows[*i])).or(omission.first().copied());
            for i in omission.into_iter().filter(|i| Some(*i) != keep && from_claude(&rows[*i])) {
                leave.insert(i, "dropped");
            }
        }
    }
    let mut kept = Vec::with_capacity(rows.len());
    let mut gone = Vec::new();
    for (i, mut r) in rows.into_iter().enumerate() {
        match leave.get(&i) {
            Some(outcome) => {
                r.ai_outcome = (*outcome).into();
                gone.push(r);
            }
            None => kept.push(r),
        }
    }
    (kept, gone)
}

/// `found_faces` trong ai-review.json: mặt Claude **thật sự thấy** ô của mã (`finding_id` → mặt). Trường riêng của hệ
/// 修正リスト; `load_ai_review` của flyer-check bỏ qua trường lạ. File hỏng / thiếu trường → rỗng.
pub fn load_found_faces(path: &std::path::Path) -> HashMap<String, Vec<String>> {
    let Ok(text) = std::fs::read_to_string(path) else { return HashMap::new() };
    let Ok(payload) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return HashMap::new() };
    let mut out = HashMap::new();
    for row in payload.get("reviews").and_then(Value::as_array).into_iter().flatten() {
        let (Some(id), Some(faces)) = (row.get("finding_id").and_then(Value::as_str), row.get("found_faces").and_then(Value::as_array)) else { continue };
        let faces: Vec<String> = faces.iter().filter_map(Value::as_str).map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
        if !faces.is_empty() {
            out.insert(id.trim().to_string(), faces);
        }
    }
    out
}

/// Dòng Claude chuyển về ⑤ (máy xếp ① / ②, Claude thấy ô đúng tên, đúng giá): câu AI kiểm chứng bắt đầu bằng
/// 「Không đồng ý → …」 / 「不同意 → …」 bị người kiểm đọc thành "có lỗi" (người dùng 2026-11-18, hỏi hai lần). Đổi thành câu
/// kết quả: `AI xác nhận: <chi tiết>`. Không ghi mục chương trình xếp ban đầu (người dùng 2026-11-25: bỏ ghi chú
/// "chương trình ban đầu xếp …"). Chỉ đổi chữ hiển thị; `ai_verdict`,
/// `ai_label`, mục và số đếm giữ nguyên. Gọi lại không đổi lần hai.
pub fn reword_confirmed(rows: &mut [Row], lang: &str) {
    let ja = lang == "ja";
    let head = if ja { "AI確認：" } else { "AI xác nhận: " };
    for f in rows.iter_mut().filter(|f| f.business_section == "clean" && f.ai_outcome == "moved_to_clean") {
        let text = f.ai_review.trim();
        if text.starts_with(head.trim_end()) {
            continue;
        }
        let rest = ["Không đồng ý", "không đồng ý", "不同意", "Disagree", "disagree"]
            .iter()
            .find_map(|p| text.strip_prefix(p))
            .unwrap_or(text)
            .trim_start_matches(|c: char| c.is_whitespace() || "→⇒➡—–-:：>、,".contains(c));
        let rest = if rest.is_empty() { if ja { "チラシに掲載あり、リスト価格と一致" } else { "có trên tờ rơi, khớp giá List" } } else { rest };
        f.ai_review = format!("{head}{rest}");
    }
}

/// Dòng ① máy báo thiếu mà Claude thấy trên tờ rơi (→ ⑤): cột mặt còn ghi mọi mặt **đã tìm** (`表, ウラ`), đổi thành mặt
/// hàng thật sự nằm (người dùng 2026-11-18: カッシェロ ghi `表, ウラ` mà chỉ có ở ウラ). Lấy `found_faces` Claude ghi (chỉ
/// mặt có trong job; `裏` = `ウラ`); không có thì lấy mặt List ghi (`publish_side`) nếu mặt đó có trong job.
pub fn set_found_faces(rows: &mut [Row], found: &HashMap<String, Vec<String>>, faces: &[&str]) {
    for f in rows.iter_mut() {
        let from_omission = f.machine.as_ref().is_some_and(|m| m.code == "not_on_flyer");
        if !(from_omission && f.ai_outcome == "moved_to_clean" && f.business_section == "clean") {
            continue;
        }
        let seen: Vec<&str> = found
            .get(f.finding_id.as_str())
            .map(|list| {
                let norm: Vec<String> = list.iter().map(|x| flyer_check::normalize::nfkc(x.trim())).collect();
                faces.iter().copied().filter(|face| norm.iter().any(|n| n == face || (n == "裏" && *face == "ウラ"))).collect()
            })
            .unwrap_or_default();
        if !seen.is_empty() {
            f.face = seen.join(", ");
        } else if let Some(side) = f.expected.get("publish_side").and_then(Value::as_str).filter(|s| faces.contains(s)) {
            f.face = side.to_string();
        }
    }
}

/// Áp kết luận của Claude cho mục ②. Gọi sau `apply_ai_review`; trước `sort` / `recount`.
pub fn apply(built: &mut Built, entries: &[AiReviewEntry], runs: &[SideRun], lang: &str) {
    let by_id: HashMap<&str, &AiReviewEntry> = entries.iter().map(|e| (e.finding_id.as_str(), e)).collect();
    let faces: Vec<&str> = runs.iter().map(|r| r.side.label()).collect();
    let rows = &built.report.findings;
    let concluded = |uid: &Option<String>, skip: usize| {
        uid.is_some()
            && rows.iter().enumerate().any(|(j, r)| {
                j != skip && r.list_uid == *uid && !is_machine_review(r) && matches!(r.business_section.as_str(), "clean" | "listing_omission")
            })
    };
    let actions: Vec<Action> = rows
        .iter()
        .enumerate()
        .map(|(i, f)| match by_id.get(f.finding_id.as_str()) {
            Some(entry) if is_machine_review(f) => {
                let ctx = Ctx { publishable: publishable(f), in_job: in_job(f, &faces), concluded: concluded(&f.list_uid, i), all_faces: checked_all_faces(entry, &faces) };
                decide(f, entry, &ctx)
            }
            _ => Action::Keep,
        })
        .collect();

    let findings = std::mem::take(&mut built.report.findings);
    let mut kept = Vec::with_capacity(findings.len());
    let mut extra = Vec::new();
    for (mut f, action) in findings.into_iter().zip(actions) {
        match action {
            Action::Keep => {}
            Action::Restore => restore(&mut f),
            Action::ToOmission => to_omission(&mut f, runs),
            Action::ToNotApplicable => to_not_applicable(&mut f, lang),
            Action::ToUnknown => to_unknown(&mut f, lang),
            Action::ToUnknownAndOmission => {
                let mut omission = f.clone();
                to_omission(&mut omission, runs);
                let hex = sha256_bytes(format!("{}|claude_omission", f.finding_id).as_bytes())[..10].to_uppercase();
                omission.finding_id = format!("O-{hex}");
                omission.hint.insert("derived_from".into(), json!(f.finding_id));
                extra.push(omission);
                to_unknown(&mut f, lang);
            }
            Action::Drop => {
                f.ai_outcome = "dropped".into();
                built.ai_dropped.push(f);
                continue;
            }
        }
        frame_verified(&mut f);
        kept.push(f);
    }
    kept.extend(extra);
    let (kept, gone) = consolidate(kept);
    built.ai_dropped.extend(gone);
    built.report.findings = kept;

    // stats.ai_review theo trạng thái cuối, cùng khoá với hệ kiểm tờ rơi + `moved_to_erroneous`, các dòng rời báo cáo.
    let report = &mut built.report;
    let all: Vec<&Row> = report.findings.iter().chain(&built.ai_dropped).collect();
    let ids = |pred: &dyn Fn(&Row) -> bool| all.iter().filter(|f| pred(f)).map(|f| f.finding_id.clone()).collect::<Vec<_>>();
    let missing = ids(&|f| requires_review(f) && f.ai_review.trim().is_empty() && !["dropped", "superseded", "confirmed_extra"].contains(&f.ai_outcome.as_str()));
    let known: HashSet<&str> = all.iter().map(|f| f.finding_id.as_str()).collect();
    let unknown: Vec<String> = entries.iter().map(|e| e.finding_id.clone()).filter(|id| !known.contains(id.as_str())).collect();
    let summary = json!({
        "reviewed": all.iter().filter(|f| !f.ai_review.is_empty() && !is_derived(f)).count(),
        "moved_to_review": ids(&|f| f.ai_outcome == "moved_to_review"),
        "moved_to_omission": ids(&|f| f.ai_outcome == "moved_to_omission"),
        "moved_to_clean": ids(&|f| f.ai_outcome == "moved_to_clean"),
        "moved_to_erroneous": ids(&|f| f.ai_outcome == "moved_to_erroneous"),
        "dropped": ids(&|f| f.ai_outcome == "dropped"),
        "superseded": ids(&|f| f.ai_outcome == "superseded"),
        "confirmed_extra": ids(&|f| f.ai_outcome == "confirmed_extra"),
        "missing": missing,
        "unknown_finding_ids": unknown,
    });
    report.stats.insert("ai_review".into(), summary);
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [&str; 2] = ["表", "ウラ"];

    fn row(code: &str, scope: Option<(&str, &str)>) -> Row {
        let mut f = Row::new("YELLOW", code, "m");
        f.business_section = "review".into();
        if let Some((scope, side)) = scope {
            f.list_key = Some("0001110010".into());
            f.list_uid = Some("SIMA-1".into());
            f.expected.insert("scope".into(), json!(scope));
            if !side.is_empty() {
                f.expected.insert("publish_side".into(), json!(side));
            }
        }
        f
    }

    fn entry(verdict: &str, label: &str, faces: &[&str]) -> AiReviewEntry {
        AiReviewEntry {
            finding_id: "R-1".into(),
            verdict: verdict.into(),
            label: label.into(),
            text: "x".into(),
            checked_faces: faces.iter().map(|s| s.to_string()).collect(),
            flyer_prices: Vec::new(),
            flyer_discount_pct: None,
        }
    }

    fn ctx(f: &Row, e: &AiReviewEntry, concluded: bool, faces: &[&str]) -> Ctx {
        Ctx { publishable: publishable(f), in_job: in_job(f, faces), concluded, all_faces: checked_all_faces(e, faces) }
    }

    fn run(f: &Row, e: &AiReviewEntry, concluded: bool, faces: &[&str]) -> Action {
        decide(f, e, &ctx(f, e, concluded, faces))
    }

    /// ① → ⑤: cột mặt là mặt Claude thấy (`found_faces`), không có thì mặt List ghi; dòng khác giữ nguyên.
    #[test]
    fn mat_cua_dong_thieu_claude_da_thay() {
        let moved = |id: &str, side: &str| {
            let mut f = row("matched_on_flyer", Some(("publish", side)));
            f.finding_id = id.into();
            f.business_section = "clean".into();
            f.face = "表, ウラ".into();
            f.ai_outcome = "moved_to_clean".into();
            f.machine = Some(Box::new(flyer_check::models::MachineConclusion {
                level: "ORANGE".into(),
                code: "not_on_flyer".into(),
                message: String::new(),
                business_section: "listing_omission".into(),
                recommendation: String::new(),
                face: "表, ウラ".into(),
                needs_human: true,
                evidence: Vec::new(),
                hint: Map::new(),
                stats_delta: Vec::new(),
            }));
            f
        };
        let mut still_missing = row("not_on_flyer", Some(("publish", "表")));
        still_missing.business_section = "listing_omission".into();
        still_missing.face = "表, ウラ".into();
        let mut rows = vec![moved("O-1", "ウラ"), moved("O-2", "表"), moved("O-3", "表"), still_missing];
        let found = HashMap::from([("O-2".to_string(), vec!["裏".to_string()]), ("O-3".to_string(), vec!["C".to_string()])]);
        set_found_faces(&mut rows, &found, &BOTH);
        let faces: Vec<&str> = rows.iter().map(|f| f.face.as_str()).collect();
        // O-1: không có found_faces → mặt List ghi; O-2: Claude thấy ở ウラ; O-3: mặt lạ → mặt List ghi; ① giữ nguyên.
        assert_eq!(faces, vec!["ウラ", "ウラ", "表", "表, ウラ"]);

        // Câu AI của dòng chuyển về ⑤: ghi kết quả, không kèm mục chương trình xếp ban đầu; dòng ① và dòng "Đồng ý" giữ nguyên.
        rows[0].ai_review = "Không đồng ý → có trên 表, 本体298円, khớp List".into();
        rows[1].ai_review = "不同意 → 表の98円均一枠、リストと一致".into();
        rows[3].ai_review = "Đồng ý — không thấy trên 表 và ウラ".into();
        let mut vi = rows.clone();
        reword_confirmed(&mut vi, "vi");
        reword_confirmed(&mut vi, "vi");
        assert_eq!(vi[0].ai_review, "AI xác nhận: có trên 表, 本体298円, khớp List");
        assert_eq!(vi[2].ai_review, "AI xác nhận: có trên tờ rơi, khớp giá List");
        assert_eq!(vi[3].ai_review, "Đồng ý — không thấy trên 表 và ウラ");
        reword_confirmed(&mut rows, "ja");
        assert_eq!(rows[1].ai_review, "AI確認：表の98円均一枠、リストと一致");
    }

    #[test]
    fn o_khac_san_pham_khong_co_trong_list_sang_4() {
        // 36w_A: ごまドレ 1L ở ウラ bị máy ghép với mã 380ml đã ⑤ ở 表.
        let f = row("uncertain_match", Some(("publish", "表")));
        assert_eq!(run(&f, &entry("disagree", "unknown_product", &[]), true, &BOTH), Action::ToUnknown);
    }

    #[test]
    fn ghep_nham_ma_da_co_ket_luan_hoac_dong_khong_dang_thi_bo_ghep() {
        let f = row("uncertain_match", Some(("publish", "表")));
        assert_eq!(run(&f, &entry("disagree", "wrong_match", &[]), true, &BOTH), Action::Drop);
        let f = row("uncertain_match", Some(("hikeisai", "")));
        assert_eq!(run(&f, &entry("disagree", "wrong_match", &BOTH), false, &BOTH), Action::Drop);
    }

    #[test]
    fn ma_cua_job_chua_co_ket_luan_can_du_mat_moi_sang_1() {
        let f = row("uncertain_match", Some(("publish", "表")));
        assert_eq!(run(&f, &entry("disagree", "wrong_match", &["表"]), false, &BOTH), Action::Keep);
        assert_eq!(run(&f, &entry("disagree", "wrong_match", &["表", "裏"]), false, &BOTH), Action::ToOmission);
        assert_eq!(run(&f, &entry("disagree", "unknown_product", &BOTH), false, &BOTH), Action::ToUnknownAndOmission);
        // Hệ kiểm tờ rơi chuyển ① cả khi checked_faces rỗng: 修正リスト đòi đủ mặt.
        let mut f = f.clone();
        f.ai_outcome = "moved_to_omission".into();
        assert_eq!(run(&f, &entry("disagree", "not_on_flyer", &[]), false, &BOTH), Action::Restore);
        assert_eq!(run(&f, &entry("disagree", "not_on_flyer", &BOTH), false, &BOTH), Action::Keep);
    }

    #[test]
    fn kiem_mot_mat_ma_cua_mat_kia_khong_thanh_1() {
        // Job chỉ 表: dòng lệch mặt của mã ウラ, Claude thấy ô là hàng khác.
        let f = row("face_mismatch", Some(("publish", "ウラ")));
        assert_eq!(run(&f, &entry("disagree", "wrong_match", &BOTH), false, &["表"]), Action::Drop);
        assert_eq!(run(&f, &entry("disagree", "unknown_product", &BOTH), false, &["表"]), Action::ToUnknown);
        assert_eq!(run(&f, &entry("disagree", "verified_match", &[]), false, &["表"]), Action::Keep);
        let mut g = row("uncertain_match", Some(("publish", "ウラ")));
        g.ai_outcome = "moved_to_omission".into();
        assert_eq!(run(&g, &entry("disagree", "not_on_flyer", &BOTH), false, &["表"]), Action::Drop);
        g.ai_outcome = "moved_to_clean".into();
        assert_eq!(run(&g, &entry("disagree", "verified_match", &[]), false, &["表"]), Action::Restore);
    }

    #[test]
    fn dung_ma_khong_dang_sang_4_agree_unsure_giu_2() {
        let mut f = row("uncertain_match", Some(("hikeisai", "")));
        f.ai_outcome = "moved_to_clean".into();
        assert_eq!(run(&f, &entry("disagree", "verified_match", &[]), false, &BOTH), Action::ToNotApplicable);
        let f = row("hikeisai_same_name", Some(("hikeisai", "")));
        assert_eq!(run(&f, &entry("disagree", "verified_match", &[]), false, &BOTH), Action::ToNotApplicable);
        let f = row("uncertain_match", Some(("publish", "表")));
        assert_eq!(run(&f, &entry("agree", "", &[]), false, &BOTH), Action::Keep);
        assert_eq!(run(&f, &entry("unsure", "", &[]), false, &BOTH), Action::Keep);
    }

    #[test]
    fn khoi_khong_gan_ma() {
        let f = row("uncertain_match", None);
        assert_eq!(run(&f, &entry("disagree", "notice_text", &[]), false, &BOTH), Action::Drop);
        assert_eq!(run(&f, &entry("disagree", "unknown_product", &[]), false, &BOTH), Action::ToUnknown);
    }

    /// Dòng sau khi áp AI: `machine` giữ kết luận gốc của máy (② nếu `from_review`).
    fn concluded_row(section: &str, from_review: bool) -> Row {
        let mut f = row("matched_on_flyer", Some(("publish", "表")));
        f.machine = Some(Box::new(flyer_check::models::MachineConclusion {
            level: if from_review { "YELLOW" } else { "GREEN" }.into(),
            code: if from_review { "uncertain_match" } else { "matched_on_flyer" }.into(),
            message: String::new(),
            business_section: if from_review { "review" } else { "clean" }.into(),
            recommendation: String::new(),
            face: "表".into(),
            needs_human: false,
            evidence: Vec::new(),
            hint: Map::new(),
            stats_delta: Vec::new(),
        }));
        f.business_section = section.into();
        f
    }

    #[test]
    fn mot_ma_mot_ket_luan() {
        // ⑤ của máy + ô in thêm Claude xác nhận đúng giá (⑤ từ ②) + ① do Claude tạo → giữ một ⑤.
        let machine_clean = concluded_row("clean", false);
        let extra_clean = concluded_row("clean", true);
        let claude_omission = concluded_row("listing_omission", true);
        let (kept, gone) = consolidate(vec![machine_clean, extra_clean, claude_omission]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].code, "matched_on_flyer");
        let outcomes: Vec<&str> = gone.iter().map(|g| g.ai_outcome.as_str()).collect();
        assert_eq!(outcomes, vec!["confirmed_extra", "dropped"]);
        // ② lệch giá còn giữ + ① do Claude tạo từ ô khác → bỏ ①, giữ ②.
        let (kept, gone) = consolidate(vec![concluded_row("review", true), concluded_row("listing_omission", true)]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].business_section, "review");
        assert_eq!(gone.len(), 1);
    }

    #[test]
    fn moi_dong_2_bat_buoc_ai_tru_dong_tao_them() {
        assert!(requires_review(&row("face_mismatch", Some(("publish", "ウラ")))));
        assert!(requires_review(&row("hikeisai_same_name", Some(("hikeisai", "")))));
        assert!(requires_review(&row("uncertain_match", None)));
        let mut d = row("uncertain_match", Some(("publish", "表")));
        d.hint.insert("derived_from".into(), json!("R-1"));
        assert!(!requires_review(&d));
    }
}
