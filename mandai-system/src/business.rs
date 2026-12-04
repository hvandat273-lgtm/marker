//! Đưa kết quả đối chiếu về **đúng nghiệp vụ của hệ kiểm tờ rơi** (người dùng chốt 2026-11-11): cùng 5 mục
//! ① 掲載漏れ / ② 要確認 / ③ 画像未配置 / ④ 誤掲載・重複掲載 / ⑤ 問題なし, cùng 5 màu, cùng mã kết luận và cùng vòng
//! AI kiểm chứng (`ai-review.json` → `--ai-review`). Dòng là `flyer_check::models::Finding`; việc chuyển mục theo
//! kết luận AI do chính `flyer_check::report::apply_ai_review` làm (chỉ gọi, không sửa), nên bảng chuyển mục và
//! `stats.ai_review` giống hệ kiểm tờ rơi.

use std::collections::{BTreeMap, HashSet};

use serde_json::{json, Map, Value};

use flyer_check::editions::Edition;
use flyer_check::hashing::sha256_bytes;
use flyer_check::models::{EvidenceRef, Finding as Row, PriceRequirement};
use flyer_check::report::{Report, Stats};

use crate::check::{Finding, Kind, SideRun};
use crate::parse::{ShuseiList, ShuseiRow};
use crate::scope::{is_category_frame, period_of, record_uid, scope_of, ListEdition, Scope, Side};

/// Nhãn ngày của mã kỳ bán (manual tr.1, 11–12).
pub fn period_label(code: &str) -> &'static str {
    match code {
        "01" => "初日",
        "02" => "2日目",
        "03" => "3日目",
        "13" => "初日～3日目",
        "23" => "2～3日目",
        "09" => "通し",
        "08" => "非掲載",
        _ => "",
    }
}

/// Lời của các kết luận riêng của 修正リスト (mã của hệ kiểm tờ rơi như `missing` dịch bằng nhãn của flyer-check).
pub fn text(lang: &str, key: &str) -> String {
    let ja = lang == "ja";
    let s = match key {
        "not_published" => if ja { "修正リストで掲載しない行（{scope}）がチラシに掲載されています" } else { "Dòng 修正リスト không đăng ({scope}) lại có trên tờ rơi" },
        "not_in_list" => if ja { "チラシにあるが修正リストにない商品" } else { "Có trên tờ rơi nhưng không có trong 修正リスト" },
        "price_mismatch" => if ja { "チラシの価格がリストと一致しない可能性（{detail}）" } else { "Giá trên tờ rơi có thể khác List ({detail})" },
        "price_unconfirmed" => if ja { "商品名は一致、枠の近くにリストの税込価格 {price} 円が見つからない" } else { "Tên khớp nhưng chưa thấy đúng giá 税込 {price}円 cạnh ô" },
        "name_uncertain" => if ja { "商品名の一致が不確か（スコア {score}）" } else { "Tên khớp chưa chắc (điểm {score})" },
        "flyer_uncertain" => if ja { "チラシ上の文字ブロックの一致が不確か" } else { "Khối chữ trên tờ rơi khớp chưa chắc" },
        "face_mismatch" => if ja { "面ズレ：リストの表裏は{listed}、チラシでは{printed}に掲載" } else { "Lệch mặt: List ghi {listed}, tờ rơi in ở {printed}" },
        "other_face_price" => if ja { "価格ズレの可能性：別の枠に掲載済み、{printed}の追加掲載枠でリスト価格 {price} が見つからない" } else { "Lệch giá: mã đã có ở ô khác, ô in thêm ở {printed} chưa thấy đúng giá List {price}" },
        "same_name" => if ja { "掲載しない行（{scope}）と同名の商品がチラシにある" } else { "Trên tờ rơi có hàng trùng tên với dòng không đăng ({scope})" },
        "gray_block" => if ja { "商品画像の位置にグレーのplaceholderが残っています" } else { "Còn khối xám thay ảnh sản phẩm" },
        "matched" => if ja { "チラシに掲載、商品名・価格が修正リストと一致" } else { "Có trên tờ rơi, tên và giá khớp 修正リスト" },
        "placeholder_hint" => if ja { "「未」枠あり：{label}" } else { "Có ô 「未」 giữ chỗ: {label}" },
        // Khung tên gộp còn 「未」 (`check`: `holder_above`): tờ rơi chỉ in tên gộp, chưa in tên riêng của mã.
        "placeholder_hint_frame" => if ja { "「未」枠あり：{label}（「{frame}」の枠に個別の商品名なし）" } else { "Có ô 「未」 giữ chỗ: {label} (khung 「{frame}」 chỉ in tên gộp, chưa in tên sản phẩm này)" },
        "list_price_zero" => if ja { "商品名は一致、リスト価格が0円のためチラシの価格と照合できない（リスト価格の確認が必要）" } else { "Tên khớp nhưng List ghi giá 0円 nên không đối chiếu được giá với tờ rơi (cần xác nhận giá List)" },
        // Dòng có セールスコピー mà kết luận cuối là ① → ② (`sales_copy_to_review`).
        "sales_copy_review" => if ja { "② 要確認：切り抜きを確認し、この商品のチラシ上の掲載方法を担当者が確認してください" } else { "② Cần xác nhận: người phụ trách xem ảnh cắt và xác nhận cách đăng của sản phẩm này trên tờ rơi" },
        // Dòng ① vì khung tên gộp còn 「未」 mà tên khung đúng まとめ表示名 của List → ② (`matome_frame_to_review`).
        "matome_frame_status" => if ja { "チラシは「{frame}」の枠のみ（リストのまとめ表示名「{matome}」と一致）、この商品の個別名なし・枠に「{holder}」が残る" } else { "Tờ rơi chỉ in khung 「{frame}」 (đúng まとめ表示名 「{matome}」 của List), chưa in tên riêng sản phẩm này; khung còn ô 「{holder}」" },
        "matome_frame_review" => if ja { "② 要確認：チラシの枠を確認し、この商品が掲載済みか担当者が確認してください" } else { "② Cần xác nhận: người kiểm xem khung trên tờ rơi và xác nhận sản phẩm này đã được đăng hay chưa" },
        "price_hold_phrase" => "giá trên tờ rơi chưa khớp List",
        _ => "",
    };
    s.to_string()
}

fn fill(template: String, pairs: &[(&str, String)]) -> String {
    pairs.iter().fold(template, |acc, (k, v)| acc.replace(&format!("{{{k}}}"), v))
}

pub fn scope_text(lang: &str, scope: Scope) -> String {
    let ja = lang == "ja";
    match scope {
        Scope::Hikeisai => "非掲載=1".into(),
        Scope::Deleted => "×削除".into(),
        Scope::Code08 => if ja { "販売期間08" } else { "mã kỳ bán 08" }.into(),
        Scope::NotInEdition => if ja { "この版の販売期間なし" } else { "không thuộc bản này" }.into(),
        Scope::UnknownSide => if ja { "表裏不明" } else { "không rõ mặt" }.into(),
        Scope::Publish(side) => side.label().into(),
    }
}

/// S12b: dòng sản phẩm thường mà List ghi giá 本体 0 (hoặc trống) — không phải khung giảm giá theo nhóm (S12). Giá 0
/// không đối chiếu được với tờ rơi (lượt 36ｗA: モナ王クランキー 0円, tờ rơi 98円均一, bản sửa sau ghi lại 98円).
fn list_price_zero(row: &ShuseiRow) -> bool {
    row.price_ex.unwrap_or(0) == 0 && !is_category_frame(row)
}

pub fn price_label(row: &ShuseiRow, lang: &str) -> String {
    if is_category_frame(row) {
        return if lang == "ja" { "—（カテゴリ割引枠）".into() } else { "— (khung giảm giá theo nhóm)".into() };
    }
    match row.price_ex {
        Some(ex) if !row.price_in_raw.is_empty() => format!("{ex}円 (税込：{}円)", row.price_in_raw),
        Some(ex) => format!("{ex}円"),
        None => String::new(),
    }
}

/// Khoá ổn định của một dòng kết luận: cùng đầu vào → cùng `finding_id` qua các lần chạy lại (cần cho
/// `--ai-review`), như `assign_finding_ids` của flyer-check (`<tiền tố>-<10 hex>`).
fn finding_id(section: &str, payload: &str, used: &mut HashSet<String>) -> String {
    let prefix = match section {
        "listing_omission" => "O",
        "erroneous_listing" => "E",
        "missing_image" => "M",
        "clean" => "C",
        _ => "R",
    };
    let hex = sha256_bytes(payload.as_bytes())[..10].to_uppercase();
    let base = format!("{prefix}-{hex}");
    let mut id = base.clone();
    let mut n = 2;
    while !used.insert(id.clone()) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

fn flyer_evidence(run: &SideRun, f: &Finding, extractor: &str, value: String) -> Vec<EvidenceRef> {
    match f.page {
        Some(page) => vec![EvidenceRef {
            bbox: f.bbox,
            extracted_value: value,
            extractor: extractor.into(),
            source_kind: "proof".into(),
            document_sha256: run.proof_sha256.clone(),
            ..EvidenceRef::new(run.proof_file.clone(), page)
        }],
        None => Vec::new(),
    }
}

pub fn coverage(runs: &[SideRun]) -> Vec<EvidenceRef> {
    runs.iter()
        .map(|r| EvidenceRef {
            extracted_value: format!("đã quét toàn bộ trang: {}", r.pages_checked.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")),
            extractor: "coverage".into(),
            source_kind: "proof".into(),
            document_sha256: r.proof_sha256.clone(),
            ..EvidenceRef::new(r.proof_file.clone(), r.pages_checked.first().copied().unwrap_or(1))
        })
        .collect()
}

fn fill_row(out: &mut Row, row: &ShuseiRow, list: &ShuseiList, edition: ListEdition, lang: &str) {
    out.list_key = Some(row.sima.clone());
    out.list_uid = Some(record_uid(row));
    out.product_name = Some(row.name.clone());
    out.price_ex = row.price_ex.filter(|_| !is_category_frame(row));
    out.price_in = row.price_in().filter(|_| !is_category_frame(row)).map(|v| v.floor() as i64);
    out.price_label = price_label(row, lang);
    out.dept_code = row.dept.clone();
    out.dept_name = row.dept_name.clone();
    out.dept_sub = if row.division.is_empty() { String::new() } else { format!("{} {}", row.division, row.division_name) };
    let period = period_of(row, edition);
    out.day_spec = if period.is_empty() { String::new() } else { format!("{period} ({})", period_label(period)) };
    out.list_source_file = if row.source_file.is_empty() { list.source_file.clone() } else { row.source_file.clone() };
    out.list_source_page = Some(row.page);
    out.issue = list.header.orikomi.clone();
    // `verified_match` của AI kiểm chứng soát giá 本体 (giá 税込 có số lẻ, ai-review.json chỉ giữ chữ số).
    out.price_required = row.price_ex.filter(|p| *p > 0 && !is_category_frame(row)).map(|p| PriceRequirement { numbers: vec![p], percent: None });
    let mut expected = Map::new();
    expected.insert("sima".into(), json!(row.sima));
    // Nhiều 修正リスト (A/B): dòng thuộc List nào (`A+B` = cùng yêu cầu ở cả hai List, xem `merge`).
    if list.sources.len() > 1 && !row.list_tag.is_empty() {
        expected.insert("list_tag".into(), json!(row.list_tag));
    }
    // Nhiều List: mã của dòng phải đăng này ở từng List (đăng mặt nào / không đăng / không có). Cột mặt của ① ghi chú
    // theo đây cho người kiểm (người dùng 2026-11-18), xem `note_lists`.
    if let Some((items, note)) = list_presence(row, list, edition, lang) {
        expected.insert("list_presence".into(), Value::Array(items));
        expected.insert("list_presence_note".into(), json!(note));
    }
    if !row.grouping_id.is_empty() {
        expected.insert("grouping_id".into(), json!(row.grouping_id));
    }
    if !row.size.is_empty() {
        expected.insert("size".into(), json!(row.size));
    }
    // Các cột còn lại của dòng List: cho AI kiểm chứng đọc trong JSON nội bộ (báo cáo không in).
    for (key, value) in [
        ("maker", &row.maker),
        ("mark", &row.mark),
        ("atsukai", &row.atsukai),
        ("tax_class", &row.tax_class),
        ("sales_copy", &row.sales_copy),
        ("purchase_cond", &row.purchase_cond),
        ("limit_info", &row.limit_info),
        ("matome_chirashi", &row.matome_chirashi),
        ("matome_kind", &row.matome_kind),
        ("priority", &row.priority),
        ("biko1", &row.biko1),
        ("biko2", &row.biko2),
        ("side_large", &row.side_large),
        ("side_small", &row.side_small),
        ("period_large", &row.period_large),
        ("period_small", &row.period_small),
    ] {
        if !value.is_empty() {
            expected.insert(key.into(), json!(value));
        }
    }
    if row.hikeisai {
        expected.insert("hikeisai".into(), json!(true));
    }
    // Phạm vi đăng của dòng: kết luận của Claude ở ② cần biết mã có phải đăng không (claude.rs).
    let scope = scope_of(row, edition);
    expected.insert("scope".into(), json!(scope.key()));
    if let Scope::Publish(side) = scope {
        expected.insert("publish_side".into(), json!(side.label()));
    }
    if is_category_frame(row) {
        expected.insert("category_frame".into(), json!(true));
    }
    expected.insert("scope_label".into(), json!(scope_text(lang, scope)));
    out.expected = expected;
}

/// Một mặt + kết luận đã đổi sang nghiệp vụ hệ kiểm tờ rơi. `None` = không thành dòng báo cáo (ô 「未」, khối không
/// phải sản phẩm: đi vào mục tham khảo).
fn to_row(f: &Finding, run: &SideRun, runs: &[SideRun], list: &ShuseiList, edition: ListEdition, lang: &str) -> Option<Row> {
    let row = f.rows.first().map(|i| &list.rows[*i]);
    let both = runs.len() > 1;
    let (level, code, section, message, extractor, recommendation): (&str, &str, &str, String, &str, &str) = match f.kind {
        Kind::Missing | Kind::PendingPlaceholder => {
            ("ORANGE", "not_on_flyer", "listing_omission", (if both { "missing_both_faces" } else { "missing" }).into(), "coverage", "rec_add_missing")
        }
        Kind::NotPublishedOnFlyer => {
            let scope = row.map(|r| scope_text(lang, scope_of(r, edition))).unwrap_or_default();
            ("RED", "not_applicable_to_job", "erroneous_listing", fill(text(lang, "not_published"), &[("scope", scope)]), "odl-text", "rec_fix_scope")
        }
        Kind::NotInList => ("RED", "not_in_active_list", "erroneous_listing", text(lang, "not_in_list"), "odl-text", "rec_remove_unknown"),
        Kind::GrayBlock => ("IMAGE", "gray_block", "missing_image", text(lang, "gray_block"), "odl-vector-fill", "rec_add_image"),
        Kind::PriceMismatch => {
            ("YELLOW", "uncertain_match", "review", fill(text(lang, "price_mismatch"), &[("detail", f.detail.clone())]), "fuzzy-match", "rec_review")
        }
        Kind::PriceInUnconfirmed => {
            let price = row.map(|r| r.price_in_raw.clone()).unwrap_or_default();
            ("YELLOW", "uncertain_match", "review", fill(text(lang, "price_unconfirmed"), &[("price", price)]), "fuzzy-match", "rec_review")
        }
        Kind::Review if row.is_some() => {
            let score = f.score.map(|s| format!("{s:.0}")).unwrap_or_else(|| "—".into());
            ("YELLOW", "uncertain_match", "review", fill(text(lang, "name_uncertain"), &[("score", score)]), "fuzzy-match", "rec_review")
        }
        Kind::Review => ("YELLOW", "uncertain_match", "review", text(lang, "flyer_uncertain"), "odl-text", "rec_review"),
        Kind::WrongSide => {
            let listed = row.map(|r| scope_text(lang, scope_of(r, edition))).unwrap_or_default();
            ("YELLOW", "face_mismatch", "review", fill(text(lang, "face_mismatch"), &[("listed", listed), ("printed", run.side.label().into())]), "odl-text", "rec_review")
        }
        Kind::OtherFacePrice => {
            let price = row.map(|r| price_label(r, lang)).unwrap_or_default();
            (
                "YELLOW",
                "uncertain_match",
                "review",
                fill(text(lang, "other_face_price"), &[("printed", run.side.label().into()), ("price", price)]),
                "fuzzy-match",
                "rec_review",
            )
        }
        Kind::NotPublishedSameName => {
            let scope = row.map(|r| scope_text(lang, scope_of(r, edition))).unwrap_or_default();
            ("YELLOW", "hikeisai_same_name", "review", fill(text(lang, "same_name"), &[("scope", scope)]), "odl-text", "rec_review")
        }
        // S12b: List ghi giá 0 cho một sản phẩm thường → không có giá để đối chiếu, luôn ② (không để AI quyết ⑤ / ②).
        Kind::Matched if row.is_some_and(list_price_zero) => ("YELLOW", "uncertain_match", "review", text(lang, "list_price_zero"), "fuzzy-match", "rec_review"),
        Kind::Matched => ("GREEN", "matched_on_flyer", "clean", text(lang, "matched"), "odl-text", ""),
        Kind::Placeholder | Kind::NonProduct => return None,
    };
    let mut out = Row::new(level, code, &message);
    out.business_section = section.into();
    out.recommendation = recommendation.into();
    out.needs_human = section == "review" || section == "listing_omission";
    out.face = if code == "not_on_flyer" && both { runs.iter().map(|r| r.side.label()).collect::<Vec<_>>().join(", ") } else { run.side.label().into() };
    if let Some(r) = row {
        fill_row(&mut out, r, list, edition, lang);
    } else {
        out.issue = list.header.orikomi.clone();
    }
    out.evidence = if code == "not_on_flyer" {
        coverage(runs)
    } else {
        // ② giá: câu cố định trong bằng chứng để `requires_ai_review` của flyer-check bắt buộc AI kiểm chứng dòng này.
        let mut value = f.flyer_text.split_whitespace().collect::<Vec<_>>().join(" ");
        if matches!(f.kind, Kind::PriceMismatch | Kind::PriceInUnconfirmed | Kind::OtherFacePrice) {
            value = format!("{value} — {} ({})", text(lang, "price_hold_phrase"), f.detail);
        } else if f.kind == Kind::Matched && section == "review" {
            value = format!("{value} — {} (List 0円)", text(lang, "price_hold_phrase"));
        }
        flyer_evidence(run, f, extractor, value)
    };
    if f.kind == Kind::PendingPlaceholder {
        out.hint.insert("code".into(), json!("placeholder_pending"));
        let label = if f.detail.is_empty() {
            fill(text(lang, "placeholder_hint"), &[("label", f.flyer_text.clone())])
        } else {
            fill(text(lang, "placeholder_hint_frame"), &[("label", f.flyer_text.clone()), ("frame", f.detail.clone())])
        };
        out.hint.insert("label".into(), json!(label));
        // Khung tên gộp mang đúng まとめ表示名 của dòng List (người dùng 2026-11-25): ghi lại để `matome_frame_to_review`
        // đưa dòng sang ② cho người kiểm xác nhận.
        if let Some(r) = row.filter(|r| matome_frame_matches(r, &f.detail)) {
            out.hint.insert("matome_frame".into(), json!(f.detail.split_whitespace().collect::<Vec<_>>().join(" ")));
            out.hint.insert("matome_holder".into(), json!(f.flyer_text.clone()));
            out.hint.insert("matome_name".into(), json!(r.matome_chirashi.split_whitespace().collect::<Vec<_>>().join(" ")));
        }
    }
    if matches!(f.kind, Kind::Matched | Kind::Review | Kind::PriceMismatch | Kind::PriceInUnconfirmed | Kind::OtherFacePrice) {
        let mut actual = Map::new();
        actual.insert("flyer_text".into(), json!(f.flyer_text.split_whitespace().collect::<Vec<_>>().join(" ")));
        if !f.detail.is_empty() && f.kind == Kind::Matched {
            actual.insert("match_method".into(), json!(f.detail));
        }
        out.actual = actual;
    }
    Some(out)
}

pub struct Built {
    pub report: Report,
    /// `finding_id` → (mặt, trang, bbox) để cắt ảnh.
    pub crops: Vec<(String, Side, i64, flyer_check::geometry::BBox)>,
    /// Ô 「未」 theo mặt: (mặt, nhãn, trang).
    pub placeholders: Vec<(Side, String, i64)>,
    /// Khối chữ không phải sản phẩm theo mặt: (mặt, trang, chữ).
    pub non_product: Vec<(Side, i64, String)>,
    /// Dòng rời báo cáo theo kết luận của Claude (claude.rs), liệt kê ở mục tham khảo: `ai_outcome` = `dropped` (ô
    /// không phải mã máy ghép), `superseded` (① của mã mà Claude đã thấy trên tờ rơi), `confirmed_extra` (ô in thêm
    /// của mã đã ⑤, Claude xác nhận đúng giá).
    pub ai_dropped: Vec<Row>,
    /// Ô nhóm thiếu 「各」 (mục ②-1, `kaku`): chỉ báo, không đổi mục ①–⑤.
    pub kaku: Vec<crate::kaku::KakuWarn>,
}

pub fn build(list: &ShuseiList, edition: ListEdition, runs: &[SideRun], lang: &str) -> Built {
    let faces: Vec<&str> = runs.iter().map(|r| r.side.label()).collect();
    let edition_tag = Edition::new(&list.header.orikomi, &faces.join("+"), &format!("{}版", edition.label()));
    let mut rows: Vec<Row> = Vec::new();
    let mut crops = Vec::new();
    let mut placeholders = Vec::new();
    let mut non_product = Vec::new();
    let mut used = HashSet::new();
    for run in runs {
        // Một kết luận cho mỗi dòng List ở mỗi mặt: dòng có ② giá thì không còn ⑤.
        let held: HashSet<usize> =
            run.findings.iter().filter(|f| matches!(f.kind, Kind::PriceInUnconfirmed | Kind::PriceMismatch)).flat_map(|f| f.rows.iter().copied()).collect();
        for f in &run.findings {
            match f.kind {
                Kind::Placeholder => {
                    placeholders.push((run.side, f.detail.clone(), f.page.unwrap_or(0)));
                    continue;
                }
                Kind::NonProduct => {
                    non_product.push((run.side, f.page.unwrap_or(0), f.flyer_text.split_whitespace().collect::<Vec<_>>().join(" ")));
                    continue;
                }
                Kind::Matched if f.rows.iter().any(|i| held.contains(i)) => continue,
                _ => {}
            }
            let Some(mut out) = to_row(f, run, runs, list, edition, lang) else { continue };
            let bbox = f.bbox.map(|b| b.iter().map(|v| format!("{v:.0}")).collect::<Vec<_>>().join(",")).unwrap_or_default();
            let row_key = f.rows.iter().map(|i| format!("{}#{i}", list.rows[*i].sima)).collect::<Vec<_>>().join("+");
            let side_key = if out.code == "not_on_flyer" { faces.join("+") } else { run.side.label().to_string() };
            let payload = format!("{}|{}|{row_key}|{side_key}|{}|{bbox}|{}", list.header.orikomi, out.code, f.page.unwrap_or(0), f.flyer_text.chars().take(40).collect::<String>());
            out.finding_id = finding_id(&out.business_section, &payload, &mut used);
            if let (Some(page), Some(b)) = (f.page, f.bbox) {
                if out.code != "not_on_flyer" {
                    crops.push((out.finding_id.clone(), run.side, page, b));
                }
            }
            rows.push(out);
        }
    }
    // ① của cả job: cùng một dòng List thiếu ở mặt của nó chỉ ghi một lần.
    let mut seen_missing = HashSet::new();
    rows.retain(|r| r.code != "not_on_flyer" || seen_missing.insert(r.list_uid.clone()));
    sort(&mut rows);

    let mut stats: Stats = Map::new();
    stats.insert("tool".into(), json!("shusei-check"));
    stats.insert("issue".into(), json!(list.header.orikomi));
    stats.insert("week".into(), json!(list.header.week));
    stats.insert("list_title".into(), json!(list.header.list_title));
    stats.insert("list_file".into(), json!(list.source_file));
    stats.insert("list_sha256".into(), json!(list.sha256));
    stats.insert("list_pages".into(), json!(list.pages));
    stats.insert("list_rows".into(), json!(list.rows.len()));
    stats.insert("sp".into(), json!(list.header.sp_now));
    stats.insert("sp_compare".into(), json!(list.header.sp_compare));
    stats.insert("period".into(), json!([list.header.period_start, list.header.period_end]));
    stats.insert("report_language".into(), json!(lang));
    let combined: Vec<Value> = runs
        .iter()
        .map(|r| json!({"face": r.side.label(), "proof_file": r.proof_file, "proof_sha256": r.proof_sha256, "pages_checked": r.pages_checked}))
        .collect();
    if let Some(first) = runs.first() {
        stats.insert("proof_file".into(), json!(first.proof_file));
        stats.insert("proof_sha256".into(), json!(first.proof_sha256));
        stats.insert("pages_checked".into(), json!(first.pages_checked));
    }
    if runs.len() > 1 {
        stats.insert("combined_faces".into(), Value::Array(combined));
    }
    let mut scope_counts: BTreeMap<String, usize> = BTreeMap::new();
    for row in &list.rows {
        let key = match scope_of(row, edition) {
            Scope::Publish(side) => format!("publish_{}", if side == Side::Omote { "omote" } else { "ura" }),
            other => other.key().to_string(),
        };
        *scope_counts.entry(key).or_insert(0) += 1;
    }
    stats.insert("scope_counts".into(), json!(scope_counts));
    let required: usize = runs.iter().map(|r| r.required_rows).sum();
    stats.insert("required".into(), json!(required));
    stats.insert("flyer_products".into(), json!(runs.iter().map(|r| r.flyer_blocks).sum::<usize>()));
    stats.insert("placeholders".into(), json!(placeholders.len()));
    stats.insert("non_product_blocks".into(), json!(non_product.len()));
    stats.insert("list_warnings".into(), json!(list.warnings));
    // Các file 修正リスト đã dùng (nhiều List khi tờ rơi dùng chung cho A/B, xem `merge`).
    let sources: Vec<Value> = list
        .sources
        .iter()
        .map(|s| {
            let chain: Vec<Value> = s
                .chain
                .iter()
                .map(|c| json!({ "name": c.name, "kind": if c.diff { "diff" } else { "base" }, "sp_now": c.sp_now, "sp_compare": c.sp_compare, "rows": c.rows, "add": c.add, "chg": c.chg, "del": c.del }))
                .collect();
            json!({ "tag": s.tag, "file": s.file, "sha256": s.sha256, "pages": s.pages, "rows": s.rows, "week": s.header.week, "list_title": s.header.list_title,
                "period": [s.header.period_start, s.header.period_end], "sp": s.header.sp_now, "sp_time": s.header.sp_time, "chain": chain })
        })
        .collect();
    stats.insert("lists".into(), Value::Array(sources));
    let report = Report {
        edition: edition_tag,
        language: lang.into(),
        findings: rows,
        stats,
        validation_errors: Vec::new(),
        run_status: if list.warnings.is_empty() { "COMPLETE".into() } else { "PARTIAL".into() },
        inventory: None,
        price_notes: Vec::new(),
    };
    let mut built = Built { report, crops, placeholders, non_product, ai_dropped: Vec::new(), kaku: Vec::new() };
    recount(&mut built.report);
    built
}

/// Số đếm theo mục, tính lại sau khi áp AI kiểm chứng.
pub fn recount(report: &mut Report) {
    let count = |section: &str| report.findings.iter().filter(|f| f.business_section == section).count();
    let counts = [
        ("listing_omissions", count("listing_omission")),
        ("review_findings", count("review")),
        ("missing_images", count("missing_image")),
        ("erroneous_listings", count("erroneous_listing")),
        ("found", count("clean")),
    ];
    for (k, v) in counts {
        report.stats.insert(k.into(), json!(v));
    }
}

fn section_order(section: &str) -> u8 {
    match section {
        "listing_omission" => 0,
        "review" => 1,
        "missing_image" => 2,
        "erroneous_listing" => 3,
        _ => 5,
    }
}

/// Nhiều List (A, B…): mã của dòng **phải đăng** `row` ở từng List của job, theo thứ tự List:
/// - `publish`: List đó đòi đăng dòng này (cột 非掲載 trống) — ghi `掲載` / "có đăng", không ghi "đăng ở mặt nào" (người dùng
///   2026-11-26: 「ウラに掲載」 dễ bị hiểu là tờ rơi đã in ở mặt sau; chữ 「非掲載=…」 chỉ hiện khi List ghi 非掲載=1);
/// - `non_publish`: List đó có cùng mã là dòng không đăng (lý do: 非掲載=1, ×削除, 08, ngoài bản) — `merge` đã bỏ dòng ấy;
/// - `other_row`: List đó đòi đăng cùng mã ở một dòng khác (khác giá / khác mặt, `merge` giữ cả hai);
/// - `absent`: List đó không có mã này. List chỉ là bản 「差分のみ」 chưa dựng đủ thì không kết luận "không có".
/// Trả về (`expected.list_presence`, câu ghi chú). Một List, dòng không phải đăng, dòng không có mã → `None`.
fn list_presence(row: &ShuseiRow, list: &ShuseiList, edition: ListEdition, lang: &str) -> Option<(Vec<Value>, String)> {
    let Scope::Publish(_) = scope_of(row, edition) else { return None };
    if list.sources.len() < 2 || row.sima.is_empty() {
        return None;
    }
    let ja = lang == "ja";
    let has = |r: &ShuseiRow, tag: &str| r.list_tag.split('+').any(|t| t == tag);
    let on = || if ja { "掲載".to_string() } else { "có đăng".to_string() };
    // Người dùng 2026-11-26: List ghi 非掲載=1 → 「掲載・非掲載=1」 (dòng có trong List, cột 非掲載 ghi 1). Lý do khác giữ nguyên.
    let off = |s: Scope| match s {
        Scope::Hikeisai => format!("{}{}", on(), if ja { "・非掲載=1" } else { ", 非掲載=1" }),
        s => scope_text(lang, s),
    };
    let (mut items, mut parts) = (Vec::new(), Vec::new());
    for src in &list.sources {
        let tag = src.tag.as_str();
        let (status, label) = if has(row, tag) {
            ("publish", on())
        } else if let Some((_, s)) = row.split.iter().find(|(t, _)| t == tag) {
            ("non_publish", off(*s))
        } else if let Some(other) = list.rows.iter().find(|r| r.index != row.index && r.sima == row.sima && has(r, tag)) {
            match scope_of(other, edition) {
                Scope::Publish(_) => ("other_row", format!("{}{}", on(), if ja { "（別の行）" } else { ", dòng khác" })),
                s => ("non_publish", off(s)),
            }
        } else if src.header.diff_only {
            continue;
        } else {
            ("absent", if ja { "記載なし".to_string() } else { "không có mã này".to_string() })
        };
        parts.push(if ja { format!("リスト{tag}：{label}") } else { format!("List {tag}: {label}") });
        items.push(json!({"list": tag, "status": status, "label": label}));
    }
    (!parts.is_empty()).then(|| (items, parts.join(if ja { "／" } else { " / " })))
}

/// Dòng đã được `sales_copy_to_review` chuyển từ ① sang ②.
pub fn moved_by_sales_copy(f: &Row) -> bool {
    f.hint.get("moved_by").and_then(Value::as_str) == Some("sales_copy")
}

/// Dòng đã được `matome_frame_to_review` chuyển từ ① sang ②.
pub fn moved_by_matome_frame(f: &Row) -> bool {
    f.hint.get("moved_by").and_then(Value::as_str) == Some("matome_frame")
}

/// Dòng chương trình tự chuyển ① → ② (セールスコピー hoặc khung まとめ), không phải AI chuyển.
pub fn moved_by_program(f: &Row) -> bool {
    moved_by_sales_copy(f) || moved_by_matome_frame(f)
}

/// Khung tên gộp (`frame`, chữ khối tên của khung còn 「未」) mang đúng まとめ表示名/チラシ của dòng List (khác tên hàng).
fn matome_frame_matches(row: &ShuseiRow, frame: &str) -> bool {
    let matome = crate::check::key(&row.matome_chirashi);
    !frame.trim().is_empty() && matome.chars().count() >= 2 && matome != crate::check::key(&row.name) && crate::check::key(frame).contains(&matome)
}

/// Khung まとめ (người dùng 2026-11-25, 36ｗ ウラ 「ピザガーデン（各種）」: "mục 2 để người check xác nhận lại"): dòng mà kết
/// luận cuối là ① vì khung tên gộp còn 「未」 (luật 2026-11-18), nhưng tên khung **đúng まとめ表示名/チラシ của List**
/// (`hint.matome_frame`, ghi ở `to_row`) → chuyển sang ② để người kiểm xác nhận (không ⑤: tên riêng chưa in, khung còn
/// 「未」). Gọi **sau** kết luận AI và sau `sales_copy_to_review`, trước `note_lists`. Đổi mục, màu, khuyến nghị, câu tình
/// trạng (câu cố định `matome_frame_status`), ghi `hint.moved_by` / `moved_note`; mã `not_on_flyer`, `finding_id`, bằng
/// chứng, kết luận AI giữ nguyên. Gọi lại không đổi lần hai. Trả số dòng đã chuyển.
pub fn matome_frame_to_review(report: &mut Report, lang: &str) -> usize {
    let mut moved = Vec::new();
    for f in report.findings.iter_mut().filter(|f| f.business_section == "listing_omission") {
        let part = |k: &str| f.hint.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let (frame, holder, matome) = (part("matome_frame"), part("matome_holder"), part("matome_name"));
        if frame.is_empty() {
            continue;
        }
        f.business_section = "review".into();
        f.level = "YELLOW".into();
        f.recommendation = "rec_review".into();
        f.needs_human = true;
        f.message = fill(text(lang, "matome_frame_status"), &[("frame", frame), ("matome", matome), ("holder", holder)]);
        f.hint.insert("moved_by".into(), json!("matome_frame"));
        f.hint.insert("moved_from".into(), json!("listing_omission"));
        f.hint.insert("moved_note".into(), json!(text(lang, "matome_frame_review")));
        moved.push(f.finding_id.clone());
    }
    if !moved.is_empty() {
        sort(&mut report.findings);
        recount(report);
        report.stats.insert("matome_frame_to_review".into(), json!(moved));
    }
    moved.len()
}

/// セールスコピー (người dùng 2026-11-25): dòng List **có dữ liệu ở cột セールスコピー** mà kết luận cuối là ① (List có, tờ rơi
/// không thấy) → chuyển sang ② để người phụ trách kiểm tra lại. セールスコピー thường là chỉ thị cách đăng (`※チラシ紙面<各種＞
/// まとめる`, `菓子パン厳選8品A画像あり`): tờ rơi gộp nhiều mã vào một khung nên tên riêng của mã không in. Gọi **sau** kết luận
/// AI (trạng thái cuối) và **trước** `note_lists`; dòng không có セールスコピー, dòng ②–⑤ giữ nguyên. Mã (`not_on_flyer`), câu
/// tình trạng, `finding_id`, bằng chứng và kết luận AI của dòng không đổi; chỉ đổi mục, màu, khuyến nghị và ghi
/// `hint.moved_by` / `hint.moved_note`. Gọi lại không đổi lần hai. Trả số dòng đã chuyển. Câu tình trạng (theo kết luận
/// AI kiểm chứng) và dẫn chứng của các dòng này do `sales_copy::add_evidence` ghi ngay sau đó.
pub fn sales_copy_to_review(report: &mut Report, lang: &str) -> usize {
    let mut moved = Vec::new();
    for f in report.findings.iter_mut().filter(|f| f.business_section == "listing_omission") {
        if !f.expected.get("sales_copy").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()) {
            continue;
        }
        f.business_section = "review".into();
        f.level = "YELLOW".into();
        f.recommendation = "rec_review".into();
        f.needs_human = true;
        f.hint.insert("moved_by".into(), json!("sales_copy"));
        f.hint.insert("moved_from".into(), json!("listing_omission"));
        f.hint.insert("moved_note".into(), json!(text(lang, "sales_copy_review")));
        moved.push(f.finding_id.clone());
    }
    if !moved.is_empty() {
        sort(&mut report.findings);
        recount(report);
        report.stats.insert("sales_copy_to_review".into(), json!(moved));
    }
    moved.len()
}

/// Cột mặt của ① khi job có nhiều List: thêm ghi chú mã được đăng ở List nào (`掲載`) và không đăng / không có ở List
/// nào (`表, ウラ（リストA：掲載／リストB：掲載・非掲載=1）`). Gọi sau cùng (sau `sort` và sau kết luận của Claude, vì cả hai
/// ghi lại `face`); gọi lại không thêm lần hai. Chỉ để hiển thị: không đổi mục, không đổi số đếm.
pub fn note_lists(rows: &mut [Row]) {
    // Dòng ① đã sang ② vì có セールスコピー (`sales_copy_to_review`) hoặc khung まとめ (`matome_frame_to_review`) vẫn giữ
    // ghi chú này.
    for f in rows.iter_mut().filter(|f| f.business_section == "listing_omission" || moved_by_program(f)) {
        let Some(note) = f.expected.get("list_presence_note").and_then(Value::as_str) else { continue };
        if !f.face.contains(note) {
            f.face = if f.face.is_empty() {
                note.to_string()
            } else if note.starts_with("リスト") {
                format!("{}（{note}）", f.face)
            } else {
                format!("{} ({note})", f.face)
            };
        }
    }
}

pub fn sort(rows: &mut [Row]) {
    rows.sort_by(|a, b| {
        section_order(&a.business_section)
            .cmp(&section_order(&b.business_section))
            .then(flyer_check::models::level_order(&a.level).cmp(&flyer_check::models::level_order(&b.level)))
            .then(a.face.cmp(&b.face))
            .then(a.list_source_page.cmp(&b.list_source_page))
            .then(a.list_key.as_deref().unwrap_or("").cmp(b.list_key.as_deref().unwrap_or("")))
            .then(a.code.cmp(&b.code))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(id: &str, section: &str, level: &str, code: &str, copy: Option<&str>) -> Row {
        let mut f = Row::new(level, code, "missing_both_faces");
        f.business_section = section.into();
        f.finding_id = id.into();
        f.list_key = Some("0003103820".into());
        f.recommendation = "rec_add_missing".into();
        if let Some(c) = copy {
            f.expected.insert("sales_copy".into(), json!(c));
        }
        f
    }

    fn report_of(findings: Vec<Row>) -> Report {
        Report {
            edition: Edition::new("1027", "表+ウラ", "大型版"),
            language: "ja".into(),
            findings,
            stats: Map::new(),
            validation_errors: Vec::new(),
            run_status: "COMPLETE".into(),
            inventory: None,
            price_notes: Vec::new(),
        }
    }

    /// セールスコピー (người dùng 2026-11-25): chỉ dòng ① có セールスコピー sang ②; ① không có セールスコピー (kể cả ô chỉ có
    /// khoảng trắng) và dòng ②–⑤ có セールスコピー giữ nguyên.
    #[test]
    fn sales_copy_moves_only_omissions_with_copy() {
        let mut report = report_of(vec![
            finding("O-1", "listing_omission", "ORANGE", "not_on_flyer", Some("※チラシ紙面<各種＞まとめる")),
            finding("O-2", "listing_omission", "ORANGE", "not_on_flyer", None),
            finding("O-3", "listing_omission", "ORANGE", "not_on_flyer", Some("  ")),
            finding("C-1", "clean", "GREEN", "matched_on_flyer", Some("菓子パン厳選8品A画像あり")),
            finding("E-1", "erroneous_listing", "RED", "not_applicable_to_job", Some("copy")),
        ]);
        recount(&mut report);
        assert_eq!(sales_copy_to_review(&mut report, "ja"), 1);
        let rows: Vec<(&str, &str, &str)> = report.findings.iter().map(|f| (f.finding_id.as_str(), f.business_section.as_str(), f.level.as_str())).collect();
        assert_eq!(
            rows,
            [
                ("O-2", "listing_omission", "ORANGE"),
                ("O-3", "listing_omission", "ORANGE"),
                ("O-1", "review", "YELLOW"),
                ("E-1", "erroneous_listing", "RED"),
                ("C-1", "clean", "GREEN"),
            ]
        );
        let moved = report.findings.iter().find(|f| moved_by_sales_copy(f)).unwrap();
        assert_eq!((moved.code.as_str(), moved.message.as_str(), moved.recommendation.as_str(), moved.needs_human), ("not_on_flyer", "missing_both_faces", "rec_review", true));
        assert!(moved.hint["moved_note"].as_str().unwrap().starts_with("② 要確認"));
        assert_eq!(report.stats["listing_omissions"], json!(2));
        assert_eq!(report.stats["review_findings"], json!(1));
        assert_eq!(report.stats["sales_copy_to_review"], json!(["O-1"]));
        // Gọi lại: không đổi lần hai.
        assert_eq!(sales_copy_to_review(&mut report, "ja"), 0);
        assert_eq!(report.stats["review_findings"], json!(1));
    }

    /// Khung まとめ (người dùng 2026-11-25): chỉ dòng ① có `hint.matome_frame` sang ②, câu tình trạng cố định; gọi lại không đổi.
    #[test]
    fn matome_frame_moves_only_marked_omissions() {
        let mut marked = finding("O-1", "listing_omission", "ORANGE", "not_on_flyer", None);
        marked.hint.insert("matome_frame".into(), json!("伊藤ハム ピザガーデン（各種）"));
        marked.hint.insert("matome_holder".into(), json!("商品 未"));
        marked.hint.insert("matome_name".into(), json!("ピザガーデン（各種）"));
        let mut report = report_of(vec![marked, finding("O-2", "listing_omission", "ORANGE", "not_on_flyer", None)]);
        recount(&mut report);
        assert_eq!(matome_frame_to_review(&mut report, "vi"), 1);
        let moved = report.findings.iter().find(|f| f.finding_id == "O-1").unwrap();
        assert!(moved_by_matome_frame(moved) && moved_by_program(moved) && !moved_by_sales_copy(moved));
        assert_eq!((moved.business_section.as_str(), moved.level.as_str(), moved.code.as_str()), ("review", "YELLOW", "not_on_flyer"));
        assert_eq!(
            moved.message,
            "Tờ rơi chỉ in khung 「伊藤ハム ピザガーデン（各種）」 (đúng まとめ表示名 「ピザガーデン（各種）」 của List), chưa in tên riêng sản phẩm này; khung còn ô 「商品 未」"
        );
        assert_eq!(report.stats["listing_omissions"], json!(1));
        assert_eq!(report.stats["review_findings"], json!(1));
        assert_eq!(matome_frame_to_review(&mut report, "vi"), 0);
    }

    /// Tên khung phải chứa まとめ表示名 (so theo khoá NFKC, bỏ ngoặc) và まとめ表示名 khác tên hàng.
    #[test]
    fn matome_frame_name_match() {
        let row = ShuseiRow { name: "おいしく果実キウイヨーグルト".into(), matome_chirashi: "おいしく果実ヨーグルト(各種)".into(), ..Default::default() };
        assert!(matome_frame_matches(&row, "明治 おいしく果実ヨーグルト（各種）"));
        assert!(!matome_frame_matches(&row, "ナチュレ恵フルーツヨーグルト（各種）"));
        assert!(!matome_frame_matches(&row, ""));
        assert!(!matome_frame_matches(&ShuseiRow { matome_chirashi: String::new(), ..row.clone() }, "おいしく果実ヨーグルト（各種）"));
        let same = ShuseiRow { name: "ピザ".into(), matome_chirashi: "ピザ".into(), ..Default::default() };
        assert!(!matome_frame_matches(&same, "ピザ"));
    }

    /// Không có dòng nào để chuyển: báo cáo và số đếm giữ nguyên, không thêm khoá `sales_copy_to_review`.
    #[test]
    fn sales_copy_leaves_other_reports_untouched() {
        let mut report = report_of(vec![
            finding("O-2", "listing_omission", "ORANGE", "not_on_flyer", None),
            finding("C-1", "clean", "GREEN", "matched_on_flyer", Some("copy")),
        ]);
        recount(&mut report);
        let before = report.stats.clone();
        assert_eq!(sales_copy_to_review(&mut report, "vi"), 0);
        assert_eq!(report.stats, before);
        assert!(report.findings.iter().all(|f| f.hint.is_empty()));
    }

    /// Nhiều List: dòng ① sang ② vì セールスコピー vẫn mang ghi chú List ở cột mặt.
    #[test]
    fn sales_copy_row_keeps_list_note() {
        let mut f = finding("O-1", "listing_omission", "ORANGE", "not_on_flyer", Some("copy"));
        f.face = "表, ウラ".into();
        f.expected.insert("list_presence_note".into(), json!("リストA：掲載／リストB：掲載・非掲載=1"));
        let mut report = report_of(vec![f]);
        sales_copy_to_review(&mut report, "ja");
        note_lists(&mut report.findings);
        note_lists(&mut report.findings);
        assert_eq!(report.findings[0].face, "表, ウラ（リストA：掲載／リストB：掲載・非掲載=1）");
    }
}
