//! Báo cáo của shusei-check theo **đúng bố cục báo cáo của hệ kiểm tờ rơi** (`render_text` của flyer-check):
//! đầu báo cáo (Kết luận / Mức độ đã kiểm / thời gian chạy), tóm tắt cho người phụ trách, bảng Hạng mục / Số lượng,
//! chú thích màu, Manifest, rồi ① ② ③ ④ ⑤ (mỗi dòng một khối, có `AI kiểm chứng`), dòng tổng hợp AI ở cuối ①, ④,
//! ⑤ và các mục tham khảo. Nhãn dùng chung lấy thẳng từ bảng nhãn của flyer-check để chữ giống hệt; phần riêng của
//! 修正リスト (SIMA, kỳ bán, 表裏, 非掲載) có nhãn riêng ở đây.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use flyer_check::flyer::crops::{crop_region, DEFAULT_DPI, DEFAULT_PADDING};
use flyer_check::models::{level_icon, Finding as Row};
use flyer_check::report::{localize_text, Lang, Report};

use crate::business::{scope_text, Built};
use crate::check::SideRun;
use crate::parse::ShuseiList;
use crate::scope::{scope_of, ListEdition, Scope, Side};

/// Nhãn dùng chung với hệ kiểm tờ rơi (bảng nhãn của flyer-check), không có thì dùng `fallback`.
fn shared(lang: &str, key: &str, fallback: &str) -> String {
    Lang::of(lang).get(key).unwrap_or(fallback).to_string()
}

fn own(lang: &str, key: &str) -> &'static str {
    let ja = lang == "ja";
    match key {
        "title" => if ja { "修正リスト チラシ点検レポート" } else { "BÁO CÁO KIỂM TỜ RƠI VỚI 修正リスト" },
        "ov_list" => if ja { "修正リスト" } else { "修正リスト" },
        "ov_scope" => if ja { "掲載範囲" } else { "Phạm vi List" },
        "ov_scope_text" => if ja { "{total}行 · 掲載 表{omote}・ウラ{ura} · 非掲載=1 {hikeisai} · ×削除 {deleted} · 販売期間08 {code08} · この版の対象外 {other}" } else { "{total} dòng · phải đăng 表 {omote} · ウラ {ura} · 非掲載=1 {hikeisai} · ×削除 {deleted} · mã kỳ bán 08 {code08} · không thuộc bản này {other}" },
        "ov_edition" => if ja { "版" } else { "Bản" },
        "ov_faces_missing" => if ja { "{face}のチラシが添付されていないため、{face}の掲載行は照合していません" } else { "Không có tờ rơi mặt {face} nên các dòng phải đăng ở mặt {face} chưa được kiểm" },
        "cnt_required" => if ja { "修正リスト上の掲載必須商品" } else { "Sản phẩm phải đăng theo 修正リスト" },
        "cnt_found" => if ja { "チラシに掲載されリストと一致" } else { "Đã có trên tờ rơi và khớp List" },
        "cnt_missing" => if ja { "チラシに見つからない" } else { "Không tìm thấy trên tờ rơi" },
        "cnt_review" => if ja { "担当者確認が必要" } else { "Cần người phụ trách xác nhận" },
        "cnt_image" => if ja { "商品画像がない枠" } else { "Ô thiếu ảnh sản phẩm" },
        "cnt_erroneous" => if ja { "誤掲載（掲載しない行・リストにない商品）" } else { "Đăng sai/nhầm (dòng không đăng, hàng không có trong List)" },
        "cnt_flyer_products" => if ja { "チラシ上で認識した商品枠" } else { "Ô sản phẩm nhận diện được" },
        "cnt_placeholders" => if ja { "「未」枠（ラフの仮置き）" } else { "Ô 「未」 giữ chỗ (bản ラフ)" },
        "cnt_non_product" => if ja { "商品以外の文字ブロック（見出し等）" } else { "Khối chữ không phải sản phẩm (tiêu đề…)" },
        "list_label" => "List",
        "page" => if ja { "ページ" } else { "trang" },
        "sima" => "SIMA",
        "grouping" => "Grouping",
        "dept" => if ja { "部門" } else { "Bộ phận" },
        "period" => if ja { "販売期間" } else { "Kỳ bán" },
        "face" => if ja { "面" } else { "Mặt" },
        "evidence" => if ja { "根拠" } else { "Bằng chứng" },
        "crop" => if ja { "切り抜き" } else { "Ảnh cắt" },
        "flyer_text" => if ja { "チラシ上の文字" } else { "Chữ trên tờ rơi" },
        "unlinked" => if ja { "（リスト行と未紐付け）" } else { "(chưa gắn được dòng List)" },
        "info_excluded" => if ja { "この版で掲載しない修正リスト行（非掲載・×削除・販売期間08・版対象外）" } else { "Dòng 修正リスト không đăng ở bản này (非掲載 / × / 08 / ngoài bản)" },
        "info_excluded_note" => if ja { "非掲載=1 の行は件数のみ。×削除・販売期間08 の行は一覧。" } else { "Dòng 非掲載=1 chỉ ghi số lượng; dòng × và mã 08 liệt kê bên dưới." },
        "info_placeholders" => if ja { "チラシ上の「未」枠（ラフの仮置き、エラーではない）" } else { "Ô 「未」 trên tờ rơi (chỗ giữ của bản ラフ, không phải lỗi)" },
        "info_non_product" => if ja { "商品以外の文字ブロック（参考）" } else { "Khối chữ không phải sản phẩm (tham khảo)" },
        "count" => if ja { "件数" } else { "Số ô" },
        "warnings" => if ja { "修正リスト読取時の注意" } else { "Lưu ý khi đọc 修正リスト" },
        "claude_to_not_applicable" => if ja { "Claude：この枠はこのコードの商品（この版では掲載しない行）→ ④へ移動" } else { "Claude: ô đúng là mã này nhưng mã không đăng ở bản này → chuyển ④" },
        "claude_to_unknown" => if ja { "Claude：機械が紐付けたコードの商品ではなく、修正リストにない商品 → ④へ移動" } else { "Claude: ô không phải mã máy ghép mà là sản phẩm không có trong 修正リスト → chuyển ④" },
        "claude_to_omission" => if ja { "Claude：機械が紐付けた枠はこのコードではなく、表・ウラのどこにもない → ①へ移動" } else { "Claude: ô máy ghép không phải mã này, mã không có ở 表 và ウラ → chuyển ①" },
        "machine_pair" => if ja { "機械の紐付け" } else { "Máy đã ghép" },
        "info_dropped" => if ja { "②で機械の紐付けをClaudeが否定した行（参考）" } else { "Dòng ② Claude bỏ ghép của máy (tham khảo)" },
        "info_dropped_note" => if ja { "枠はこのコードの商品ではない。コードは他の行で結論済み、または掲載しない行。" } else { "Ô không phải sản phẩm của mã máy ghép; mã đã có kết luận ở dòng khác hoặc là dòng không đăng." },
        "ai_summary_review" => if ja { "AI検証（②）" } else { "AI kiểm chứng ②" },
        "ai_kept" => if ja { "②のまま" } else { "giữ ②" },
        "ai_to_erroneous" => if ja { "④へ" } else { "chuyển ④" },
        "ai_dropped" => if ja { "紐付け取消" } else { "bỏ ghép" },
        "ai_confirmed_extra" => if ja { "追加掲載・価格一致" } else { "ô in thêm đúng giá" },
        "info_confirmed_extra" => if ja { "追加掲載枠（価格一致をClaudeが確認、指摘なし）" } else { "Ô in thêm Claude xác nhận đúng giá (không phải lỗi)" },
        "info_superseded" => if ja { "①を取り消した行（Claudeがチラシ上で確認）" } else { "Dòng ① bị thay (Claude đã thấy mã trên tờ rơi)" },
        "sales_copy" => "セールスコピー",
        "ov_sales_copy" => if ja { "セールスコピーがあり、チラシに個別の商品名が見つからない {n} 件は ② 要確認 に表示しています（状態はAI検証の結果）" } else { "{n} sản phẩm có セールスコピー mà chương trình không thấy tên riêng trên tờ rơi được xếp vào ② Cần xác nhận (tình trạng ghi theo kết quả AI kiểm chứng)" },
        "ai_sales_copy" => if ja { "セールスコピーあり→②" } else { "có セールスコピー → ②" },
        "ai_matome_frame" => if ja { "まとめ表示名の枠→②" } else { "khung まとめ表示名 → ②" },
        "ov_matome_frame" => if ja { "チラシに個別の商品名がなく「未」が残る枠が、リストのまとめ表示名と一致する {n} 件は ② 要確認 に表示しています" } else { "{n} sản phẩm mà tờ rơi chỉ in khung tên gộp đúng まとめ表示名 của List (chưa in tên riêng, khung còn ô 「未」) được xếp vào ② Cần xác nhận" },
        _ => "",
    }
}

fn fill(template: &str, pairs: &[(&str, String)]) -> String {
    pairs.iter().fold(template.to_string(), |acc, (k, v)| acc.replace(&format!("{{{k}}}"), v))
}

fn one_line(text: &str, limit: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = flat.chars().take(limit).collect();
    if flat.chars().count() > limit { format!("{short}…") } else { short }
}

/// Câu kết luận của dòng: mã của hệ kiểm tờ rơi (`missing`…) dịch bằng nhãn flyer-check; câu riêng giữ nguyên.
fn message(lang: &str, f: &Row) -> String {
    Lang::of(lang).get(&f.message).map(str::to_string).unwrap_or_else(|| localize_text(&f.message, lang))
}

/// Cắt ảnh cho các dòng có vị trí trên tờ rơi (mọi mục, kể cả ⑤: AI kiểm chứng xem từng ô).
pub fn export_crops(built: &mut Built, runs: &[SideRun], out_dir: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    let mut paths: BTreeMap<String, String> = BTreeMap::new();
    for (id, side, page, bbox) in &built.crops {
        let Some(run) = runs.iter().find(|r| r.side == *side) else { continue };
        let rel = format!("{}/{}/{id}.png", flyer_check::datapaths::CROPS_DIR, side.label());
        match crop_region(&run.doc, *page, *bbox, &out_dir.join(&rel), DEFAULT_DPI, DEFAULT_PADDING) {
            Ok(_) => {
                paths.insert(id.clone(), rel);
            }
            Err(e) => errors.push(format!("{id}: {e}")),
        }
    }
    for f in built.report.findings.iter_mut() {
        if let Some(rel) = paths.get(&f.finding_id) {
            for e in f.evidence.iter_mut().filter(|e| e.bbox.is_some()) {
                e.crop_path = Some(rel.clone());
            }
        }
    }
    errors
}

fn verdict_key(report: &Report) -> &'static str {
    match report.status() {
        "FAIL" => "verdict_fail",
        "OK" => "verdict_ok",
        "INVALID" => "verdict_invalid",
        _ => "verdict_review",
    }
}

fn row_block(lang: &str, f: &Row, out: &mut Vec<String>) {
    let ja = lang == "ja";
    let head = match (&f.list_key, &f.product_name) {
        (Some(key), Some(name)) => format!("{key} | {name}"),
        _ => {
            let ev = f.evidence.first();
            format!("{} | {} p.{}", own(lang, "unlinked"), ev.map(|e| e.source_file.as_str()).unwrap_or(""), ev.map(|e| e.page).unwrap_or(0))
        }
    };
    out.push(format!("[{}] {} | {head}", level_icon(&f.level), f.finding_id));
    if let Some(page) = f.list_source_page {
        // Nhiều 修正リスト: ghi List của dòng (`List A`, `List A+B`).
        let tag = f.expected.get("list_tag").and_then(Value::as_str).map(|t| format!(" {t}")).unwrap_or_default();
        let mut line = format!("     {}{tag}: {} ({} {page})", own(lang, "list_label"), f.list_source_file, own(lang, "page"));
        if let Some(g) = f.expected.get("grouping_id").and_then(Value::as_str) {
            line += &format!(" · {} {g}", own(lang, "grouping"));
        }
        out.push(line);
    }
    if !f.dept_code.is_empty() {
        out.push(format!("     {}: {} {} {}", own(lang, "dept"), f.dept_code, f.dept_name, f.dept_sub).trim_end().to_string());
    }
    if !f.price_label.is_empty() {
        let size = f.expected.get("size").and_then(Value::as_str).map(|s| format!(" / {s}")).unwrap_or_default();
        out.push(format!("     {}: {}{size}", shared(lang, "price", if ja { "売価" } else { "Giá" }), f.price_label));
    }
    // セールスコピー của dòng List (người dùng 2026-11-25): in ở mọi mục khi List có dữ liệu ở cột này.
    if let Some(copy) = f.expected.get("sales_copy").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        out.push(format!("     {}: {copy}", own(lang, "sales_copy")));
    }
    if !f.day_spec.is_empty() || !f.face.is_empty() {
        out.push(format!("     {}: {} | {}: {}", own(lang, "period"), if f.day_spec.is_empty() { "—" } else { &f.day_spec }, own(lang, "face"), f.face));
    }
    out.push(format!("     {}: {}", shared(lang, "status", if ja { "状態" } else { "Tình trạng" }), message(lang, f)));
    // Dòng ① đã sang ② vì có セールスコピー (`business::sales_copy_to_review`) hoặc khung まとめ (`matome_frame_to_review`).
    if let Some(note) = f.hint.get("moved_note").and_then(Value::as_str).filter(|_| crate::business::moved_by_program(f)) {
        out.push(format!("     → {note}"));
    }
    if let Some(label) = f.hint.get("label").and_then(Value::as_str) {
        out.push(format!("     {}: {label}", shared(lang, "hint_label", if ja { "分類" } else { "Phân loại" })));
    } else if let Some(code) = f.hint.get("code").and_then(Value::as_str) {
        out.push(format!("     {}: {code}", shared(lang, "hint_label", if ja { "分類" } else { "Phân loại" })));
    }
    if !f.ai_review.is_empty() {
        // Dòng có セールスコピー: nội dung kết luận AI đã là câu tình trạng → ở đây chỉ còn chữ kết luận, không lặp lại.
        let from_ai = f.hint.get("sales_copy_status_from_ai").and_then(Value::as_bool).unwrap_or(false);
        let verdict_word = match f.ai_verdict.as_str() {
            "agree" => shared(lang, "ai_agree", "Đồng ý"),
            "disagree" => shared(lang, "ai_disagree", "Không đồng ý"),
            _ => shared(lang, "ai_unsure", "Không chắc"),
        };
        let ai_line = if from_ai { verdict_word } else { f.ai_review.clone() };
        out.push(format!("     {}: {ai_line}", shared(lang, "ai_review_label", "AI kiểm chứng")));
        if !f.ai_checked_faces.is_empty() {
            out.push(format!("     {}: {}", shared(lang, "ai_checked_faces", "Mặt AI đã tìm"), f.ai_checked_faces.join(", ")));
        }
        if f.recommendation == "rec_ai_disputed" {
            out.push(format!("     → {}", shared(lang, "ai_disputed_note", "")));
        }
        let machine = f.machine.as_ref().map(|m| m.code.as_str()).unwrap_or(&f.code);
        if f.ai_outcome == "moved_to_omission" && machine == "matched_on_flyer" {
            out.push(format!("     → {}", shared(lang, "ai_omission_from_clean_note", "")));
        }
        if f.ai_outcome == "moved_to_clean" {
            let note = if f.ai_label == "verified_match" { "ai_verified_clean_note" } else { "ai_moved_to_clean_note" };
            out.push(format!("     → {}", shared(lang, note, "")));
        }
        if f.recommendation == "rec_ai_price_unverified" {
            out.push(format!("     → {}", shared(lang, "ai_price_unverified_note", "")));
        }
        if crate::claude::is_machine_review(f) {
            match (f.ai_outcome.as_str(), f.code.as_str()) {
                ("moved_to_erroneous", "not_applicable_to_job") => out.push(format!("     → {}", own(lang, "claude_to_not_applicable"))),
                ("moved_to_erroneous", _) => out.push(format!("     → {}", own(lang, "claude_to_unknown"))),
                ("moved_to_omission", _) => out.push(format!("     → {}", own(lang, "claude_to_omission"))),
                _ => {}
            }
        }
    }
    if let Some(key) = f.expected.get("machine_list_key").and_then(Value::as_str) {
        let name = f.expected.get("machine_product_name").and_then(Value::as_str).unwrap_or("");
        out.push(format!("     {}: {key} {name}", own(lang, "machine_pair")));
    }
    if let Some(text) = f.actual.get("flyer_text").and_then(Value::as_str) {
        out.push(format!("     {}: {}", own(lang, "flyer_text"), one_line(text, 120)));
    }
    // Dòng dùng chung ô giá (セールスコピー): dẫn chứng của nhóm (`sales_copy::add_evidence`) thay cho "đã quét toàn bộ trang".
    let group_lines = f.hint.get("sales_copy_lines").and_then(Value::as_array).filter(|_| crate::business::moved_by_sales_copy(f));
    if let Some(lines) = group_lines {
        for line in lines {
            let part = |k: &str| line.get(k).and_then(Value::as_str).unwrap_or("");
            out.push(format!("     {}: {}", part("label"), part("text")));
        }
        for crop in f.evidence.iter().filter(|e| e.extractor == crate::sales_copy::PRICE_BOX_EXTRACTOR).filter_map(|e| e.crop_path.as_deref()) {
            out.push(format!("     {}: {crop}", own(lang, "crop")));
        }
    } else {
        for e in f.evidence.iter().filter(|e| e.page != 0) {
            let value = if e.extractor == "coverage" { localize_text(&e.extracted_value, lang) } else { one_line(&e.extracted_value, 160) };
            out.push(format!("     {}: {} p.{} → {value}", own(lang, "evidence"), e.source_file, e.page));
        }
        if let Some(crop) = f.evidence.iter().find_map(|e| e.crop_path.as_deref()) {
            out.push(format!("     {}: {crop}", own(lang, "crop")));
        }
    }
    if f.needs_human {
        out.push(format!("     → {}", shared(lang, "need_confirm", if ja { "担当者の確認が必要" } else { "Cần người phụ trách xác nhận" })));
    }
    if !f.recommendation.is_empty() {
        out.push(format!("     {}: {}", shared(lang, "rec_label", if ja { "推奨対応" } else { "Khuyến nghị" }), shared(lang, &f.recommendation, &f.recommendation)));
    }
}

/// Dòng tổng hợp AI kiểm chứng cuối ①, ④, ⑤ (cùng cách đếm với `ai_summary` của flyer-check: theo mã máy).
fn ai_summary(lang: &str, report: &Report, code: &str) -> Option<String> {
    let machine_code = |f: &Row| f.machine.as_ref().map(|m| m.code.clone()).unwrap_or_else(|| f.code.clone());
    let rows: Vec<&Row> = report.findings.iter().filter(|f| machine_code(f) == code).collect();
    let reviewed: Vec<&&Row> = rows.iter().filter(|f| !f.ai_review.is_empty()).collect();
    if reviewed.is_empty() {
        return None;
    }
    let count = |v: &str| reviewed.iter().filter(|f| f.ai_verdict == v).count();
    let title = match code {
        "not_on_flyer" => "ai_summary_omission",
        "matched_on_flyer" => "ai_summary_clean",
        _ => "ai_summary_erroneous",
    };
    let mut line = format!(
        "**{}:** {} {} · {} {} · {} {}",
        shared(lang, title, title),
        shared(lang, "ai_agree", "Đồng ý"),
        count("agree"),
        shared(lang, "ai_disagree", "Không đồng ý"),
        count("disagree"),
        shared(lang, "ai_unsure", "Không chắc"),
        count("unsure")
    );
    // Dòng sang ② vì có セールスコピー không phải dòng AI chuyển: đếm riêng.
    let by_copy = rows.iter().filter(|f| crate::business::moved_by_sales_copy(f)).count();
    let by_matome = rows.iter().filter(|f| crate::business::moved_by_matome_frame(f)).count();
    let moved = rows.iter().filter(|f| f.business_section == "review" && !crate::business::moved_by_program(f)).count();
    let to_omission = rows.iter().filter(|f| f.ai_outcome == "moved_to_omission").count();
    let to_clean = rows.iter().filter(|f| f.ai_outcome == "moved_to_clean").count();
    if moved > 0 && code != "uncertain_match" {
        line += &format!(" · {}: {moved}", shared(lang, "ai_moved", ""));
    }
    if to_omission > 0 {
        line += &format!(" · {}: {to_omission}", shared(lang, "ai_moved_to_omission", ""));
    }
    if to_clean > 0 {
        line += &format!(" · {}: {to_clean}", shared(lang, "ai_moved_to_clean_count", ""));
    }
    if by_copy > 0 {
        line += &format!(" · {}: {by_copy}", own(lang, "ai_sales_copy"));
    }
    if by_matome > 0 {
        line += &format!(" · {}: {by_matome}", own(lang, "ai_matome_frame"));
    }
    let missing = rows.len() - reviewed.len();
    if missing > 0 {
        line += &format!(" · {}: {missing}", shared(lang, "ai_missing", ""));
    }
    Some(line)
}

/// Dòng tổng hợp AI kiểm chứng của mục ② (Claude quyết ②): theo mọi dòng máy xếp ②, kể cả dòng đã chuyển mục / bỏ ghép.
fn review_summary(lang: &str, built: &Built) -> Option<String> {
    let rows: Vec<&Row> =
        built.report.findings.iter().chain(&built.ai_dropped).filter(|f| crate::claude::is_machine_review(f) && !crate::claude::is_derived(f)).collect();
    let reviewed: Vec<&&Row> = rows.iter().filter(|f| !f.ai_review.is_empty()).collect();
    if reviewed.is_empty() {
        return None;
    }
    let count = |v: &str| reviewed.iter().filter(|f| f.ai_verdict == v).count();
    let mut line = format!(
        "**{}:** {} {} · {} {} · {} {}",
        own(lang, "ai_summary_review"),
        shared(lang, "ai_agree", "Đồng ý"),
        count("agree"),
        shared(lang, "ai_disagree", "Không đồng ý"),
        count("disagree"),
        shared(lang, "ai_unsure", "Không chắc"),
        count("unsure")
    );
    let by_outcome = |o: &str| rows.iter().filter(|f| f.ai_outcome == o).count();
    for (n, label) in [
        (built.report.findings.iter().filter(|f| crate::claude::is_machine_review(f) && f.business_section == "review").count(), own(lang, "ai_kept").to_string()),
        (by_outcome("moved_to_clean"), shared(lang, "ai_moved_to_clean_count", "")),
        (by_outcome("moved_to_omission"), shared(lang, "ai_moved_to_omission", "")),
        (by_outcome("moved_to_erroneous"), own(lang, "ai_to_erroneous").to_string()),
        (by_outcome("confirmed_extra"), own(lang, "ai_confirmed_extra").to_string()),
        (by_outcome("dropped") + by_outcome("superseded"), own(lang, "ai_dropped").to_string()),
    ] {
        if n > 0 {
            line += &format!(" · {label}: {n}");
        }
    }
    let missing = rows.len() - reviewed.len();
    if missing > 0 {
        line += &format!(" · {}: {missing}", shared(lang, "ai_missing", ""));
    }
    Some(line)
}

const SECTIONS: [(&str, &str); 5] = [
    ("listing_omission", "section_omission"),
    ("review", "section_review"),
    ("missing_image", "section_missing_image"),
    ("erroneous_listing", "section_erroneous"),
    ("clean", "section_clean"),
];

/// Mục ②-1 「各」 (người dùng 2026-12-01: "các cảnh báo sẽ vào mục 2.2 để tránh vào mục 2"; 2026-12-02 đổi tên thành 2.1): bảng riêng sau ②, không cộng
/// vào số dòng của ②.
fn kaku_block(lang: &str, built: &Built, out: &mut Vec<String>) {
    let ja = lang == "ja";
    out.push(format!("## {} ({})", if ja { "②-1 「各」表記の確認" } else { "②-1 Kiểm tra lỗi mặt hàng trực thuộc 各" }, built.kaku.len()));
    out.push(format!(
        "- {}",
        if ja {
            "同じGroupingID・同じ売価の複数商品を1つの枠で掲載している枠：売価・まとめた容量・限定数に「各」がないもの、よりどり（バンドル）マークがあるのに売価に「各」が付いているもの（②の件数には含めない）"
        } else {
            "Ô in chung nhiều sản phẩm (cùng GroupingID, cùng giá): thiếu 「各」 ở giá, dung tích in gộp hoặc giới hạn số lượng; hoặc ô có dấu bó (よりどり) mà giá vẫn in 「各」 (không tính vào số dòng của ②)"
        }
    ));
    if built.kaku.is_empty() {
        out.push(format!("- {}", shared(lang, "none", if ja { "該当なし" } else { "Không có" })));
        out.push(String::new());
        return;
    }
    out.push(if ja { "| 面 | SIMA | 商品名 | リスト（ファイル・ページ） | 状態 |" } else { "| Mặt | Mã SIMA | Tên | List (file · trang) | Tình trạng |" }.into());
    out.push("|---|---|---|---|---|".into());
    for w in &built.kaku {
        // Giao diện chat không dựng `<br>` trong ô bảng (người dùng 2026-12-01 thấy chữ `<br>`): nối bằng dấu phẩy.
        let sep = if ja { "、" } else { ", " };
        out.push(format!("| {} | {} | {} | {} | {} |", w.side.label(), w.simas.join(sep), w.names.join(sep), crate::kaku::refs_text(lang, w).join(sep), crate::kaku::message(lang, w)));
    }
    out.push(String::new());
}

pub fn render_markdown(built: &Built, list: &ShuseiList, edition: ListEdition, runs: &[SideRun], lang: &str) -> String {
    let ja = lang == "ja";
    let report = &built.report;
    let stat = |k: &str| report.stats.get(k).cloned().unwrap_or(Value::Null);
    let mut out: Vec<String> = Vec::new();
    let faces: Vec<&str> = runs.iter().map(|r| r.side.label()).collect();
    out.push(format!("=== {} — {}/{}版 ===", own(lang, "title"), faces.join("+"), edition.label()));
    out.push(format!("{}: {}", shared(lang, "verdict", "Kết luận"), shared(lang, verdict_key(report), "")));
    let coverage_key = match report.run_status.as_str() {
        "COMPLETE" => "run_complete",
        "INVALID_INPUT" => "run_invalid",
        _ => "run_partial",
    };
    out.push(format!("{}: {}", shared(lang, "coverage", "Mức độ đã kiểm"), shared(lang, coverage_key, "")));
    if let Some(at) = report.stats.get("checked_at").and_then(Value::as_str) {
        out.push(format!("{}: {at}", shared(lang, "checked_at", "Thời gian chạy kiểm tra")));
    }
    out.push(String::new());

    // Tóm tắt cho người phụ trách.
    out.push(format!("## {}", shared(lang, "overview", "Tóm tắt cho người phụ trách")));
    for run in runs {
        out.push(format!("- {} {}: {} ({} {})", shared(lang, "ov_proof", "Bản in đã kiểm"), run.side.label(), run.proof_file, shared(lang, "ov_page", "trang"), run.pages_checked.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")));
    }
    // Mỗi file 修正リスト một dòng (tờ rơi dùng chung cho List A/B, xem `merge`).
    let multi = list.sources.len() > 1;
    let fallback = [crate::parse::ListSource { file: list.source_file.clone(), header: list.header.clone(), ..Default::default() }];
    let sources: &[crate::parse::ListSource] = if list.sources.is_empty() { &fallback } else { &list.sources };
    for s in sources {
        let h = &s.header;
        out.push(format!(
            "- {}{}: {} — {} (SP {} / 比較 SP {}){}",
            own(lang, "ov_list"),
            if multi { format!(" {}", s.tag) } else { String::new() },
            s.file,
            h.list_title,
            h.sp_now.map(|v| v.to_string()).unwrap_or("?".into()),
            h.sp_compare.map(|v| v.to_string()).unwrap_or("?".into()),
            if h.period_start.is_empty() { String::new() } else { format!(", {} ～ {}", h.period_start, h.period_end) }
        ));
        // List dựng từ kho theo tuần: ラフリスト + các bản sửa 「差分のみ」 đã áp.
        if s.chain.len() > 1 {
            let steps: Vec<String> = s
                .chain
                .iter()
                .map(|c| if c.diff { format!("SP{} (○{} △{} ×{})", c.sp_now, c.add, c.chg, c.del) } else { format!("ラフ SP{} ({} {})", c.sp_now, c.rows, if ja { "行" } else { "dòng" }) })
                .collect();
            out.push(if ja {
                format!("  - 適用した修正リスト {} 件: {} → 現在 {} 行", s.chain.len() - 1, steps.join(" → "), s.rows)
            } else {
                format!("  - Đã áp {} bản sửa: {} → hiện hành {} dòng", s.chain.len() - 1, steps.join(" → "), s.rows)
            });
        }
    }
    if let Some(db) = report.stats.get("list_db") {
        let attached = db.get("attached").and_then(Value::as_array).cloned().unwrap_or_default();
        let cnt = |p: &str| attached.iter().filter(|a| a.get("outcome").and_then(Value::as_str).is_some_and(|o| o.starts_with(p))).count();
        let key = db.get("key").and_then(Value::as_str).unwrap_or("");
        let week = db.get("week").and_then(Value::as_str).unwrap_or("");
        let files = db.get("files_in_store").and_then(Value::as_u64).unwrap_or(0);
        let snapshot = db.get("mode").and_then(Value::as_str) == Some("snapshot");
        let attached_mode = db.get("mode").and_then(Value::as_str) == Some("attached");
        let borrowed = db.get("borrowed").and_then(Value::as_object).is_some_and(|m| !m.is_empty());
        if attached_mode && borrowed {
            out.push(if ja {
                "- 照合に使ったリスト: 今回添付した修正リスト（ラフリストがないリストは週別保存リストのラフリストを土台に使用）".to_string()
            } else {
                "- List dùng để đối chiếu: các 修正リスト đính kèm lượt này (List nào không đính kèm ラフリスト thì lấy ラフリスト đã lưu theo tuần làm nền)".to_string()
            });
        }
        if attached_mode {
            if !borrowed {
                out.push(if ja {
                    "- 照合に使ったリスト: 今回添付した修正リストのみ（保存済みリストは使っていません）".to_string()
                } else {
                    "- List dùng để đối chiếu: chỉ các 修正リスト đính kèm lượt này (không lấy List đã lưu)".to_string()
                });
            }
            // Đính kèm chỉ có bản sửa 「差分のみ」: ラフリスト (và bản sửa trước đó) lấy từ kho tuần (người dùng 2026-11-26).
            for (t, names) in db.get("borrowed").and_then(Value::as_object).into_iter().flatten() {
                let names: Vec<&str> = names.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                out.push(if ja {
                    format!("  - リスト {t}: 添付は修正分（差分のみ）だけのため、週別保存リストの {} を土台に使用", names.join("・"))
                } else {
                    format!("  - List {t}: đính kèm chỉ có bản sửa 「差分のみ」 nên lấy {} từ List lưu theo tuần làm nền", names.join(", "))
                });
            }
        }
        out.push(if ja {
            format!(
                "- 週別保存リスト {week}（{key}）: 新規保存 {} 件、差し替え {} 件、保存済み {} 件、この週の保存数 {files} 件{}",
                cnt("saved"), cnt("replaced"), cnt("already"), if snapshot { "（AI検証の再実行: 初回と同じリストで照合）" } else { "" }
            )
        } else {
            format!(
                "- List lưu theo tuần {week} ({key}): lưu mới {} file, thay {} file, đã có sẵn {} file; kho tuần này có {files} file{}",
                cnt("saved"), cnt("replaced"), cnt("already"), if snapshot { " (chạy lại AI kiểm chứng: dùng đúng List của lần đầu)" } else { "" }
            )
        });
        for t in db.get("missing_tags").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            out.push(match (ja, attached_mode) {
                (true, false) => format!("- ⚠ リスト {t} は未保存のため照合していません（修正リスト {t} を添付してください）"),
                (true, true) => format!("- ⚠ リスト {t} の修正リストが添付されていないため照合していません（保存済みリストを使うチェックなら保存済みのリスト {t} を使います）"),
                (false, false) => format!("- ⚠ Chưa có List {t} trong kho: các dòng của List {t} chưa được đối chiếu — hãy đính kèm 修正リスト {t}"),
                (false, true) => format!("- ⚠ Lượt này không đính kèm 修正リスト {t}: các dòng của List {t} chưa được đối chiếu (chức năng kiểm với List đã lưu sẽ lấy List {t} đã lưu)"),
            });
        }
        let pending: usize = db.get("tags").and_then(Value::as_object).map(|m| m.values().map(|t| t.get("pending").and_then(Value::as_array).map_or(0, Vec::len)).sum()).unwrap_or(0);
        if pending > 0 {
            out.push(if ja {
                format!("- ⚠ 適用待ちの修正リスト {pending} 件（間の修正リストが未保存）: 末尾の注意を確認してください")
            } else {
                format!("- ⚠ {pending} bản sửa chưa áp được (thiếu 修正リスト ở giữa): xem mục lưu ý cuối báo cáo")
            });
        }
        // Bản sửa đã áp dù không nối liền SP (người dùng 2026-11-19): nói rõ ở đầu báo cáo, tên file và khoảng thiếu ở cuối.
        let gaps: usize = db.get("tags").and_then(Value::as_object).map(|m| m.values().map(|t| t.get("gaps").and_then(Value::as_array).map_or(0, Vec::len)).sum()).unwrap_or(0);
        if gaps > 0 {
            out.push(if ja {
                format!("- ⚠ 間の修正リストがないまま適用した修正リスト {gaps} 件: その間の変更はリストに反映されていません（末尾の注意を確認してください）")
            } else {
                format!("- ⚠ {gaps} bản sửa đã áp dù thiếu 修正リスト ở giữa: thay đổi trong khoảng thiếu chưa có trong List (xem mục lưu ý cuối báo cáo)")
            });
        }
    }
    if multi {
        let tags: Vec<&str> = list.sources.iter().map(|s| s.tag.as_str()).collect();
        let m = &built.report.stats;
        let merge = m.get("list_merge");
        let n = |k: &str| merge.and_then(|v| v.get(k)).and_then(Value::as_u64).unwrap_or(0);
        out.push(if ja {
            format!(
                "- 修正リスト {} 件を一つにまとめて照合: 同じ商品コード・同じ面・同じ価格は1行（{}）{} 行、掲載しない側を除外 {} 行、価格や面が違うため別々に照合 {} 行",
                tags.len(), tags.join("+"), n("merged_same"), n("dropped_non_publish"), n("kept_different")
            )
        } else {
            format!(
                "- Gộp {} 修正リスト để kiểm cùng lúc: cùng mã, cùng mặt, cùng giá tính là 1 dòng ({}) {} dòng; bỏ dòng không đăng của List kia {} dòng; khác giá hoặc khác mặt nên kiểm riêng {} dòng",
                tags.len(), tags.join("+"), n("merged_same"), n("dropped_non_publish"), n("kept_different")
            )
        });
    }
    out.push(format!("- {}: {}版", own(lang, "ov_edition"), edition.label()));
    let sc = |k: &str| stat("scope_counts").get(k).and_then(Value::as_u64).unwrap_or(0).to_string();
    out.push(format!(
        "- {}: {}",
        own(lang, "ov_scope"),
        fill(
            own(lang, "ov_scope_text"),
            &[
                ("total", list.rows.len().to_string()),
                ("omote", sc("publish_omote")),
                ("ura", sc("publish_ura")),
                ("hikeisai", sc("hikeisai")),
                ("deleted", sc("deleted")),
                ("code08", sc("code08")),
                ("other", (sc("not_in_edition").parse::<u64>().unwrap_or(0) + sc("unknown_side").parse::<u64>().unwrap_or(0)).to_string()),
            ]
        )
    ));
    for side in [Side::Omote, Side::Ura] {
        let key = if side == Side::Omote { "publish_omote" } else { "publish_ura" };
        if !faces.contains(&side.label()) && sc(key) != "0" {
            out.push(format!("- {}", fill(own(lang, "ov_faces_missing"), &[("face", side.label().into())])));
        }
    }
    let copy_moved = report.findings.iter().filter(|f| crate::business::moved_by_sales_copy(f)).count();
    if copy_moved > 0 {
        out.push(format!("- {}", fill(own(lang, "ov_sales_copy"), &[("n", copy_moved.to_string())])));
    }
    let matome_moved = report.findings.iter().filter(|f| crate::business::moved_by_matome_frame(f)).count();
    if matome_moved > 0 {
        out.push(format!("- {}", fill(own(lang, "ov_matome_frame"), &[("n", matome_moved.to_string())])));
    }
    out.push(String::new());

    // Bảng số lượng.
    out.push(format!("| {} | {} |", shared(lang, "col_item", "Hạng mục"), shared(lang, "col_count", "Số lượng")));
    out.push("|---|---:|".into());
    for (label, key) in [
        ("cnt_required", "required"),
        ("cnt_found", "found"),
        ("cnt_missing", "listing_omissions"),
        ("cnt_review", "review_findings"),
        ("cnt_image", "missing_images"),
        ("cnt_erroneous", "erroneous_listings"),
        ("cnt_flyer_products", "flyer_products"),
        ("cnt_placeholders", "placeholders"),
        ("cnt_non_product", "non_product_blocks"),
    ] {
        out.push(format!("| {} | {} |", own(lang, label), stat(key).as_u64().unwrap_or(0)));
    }
    out.push(String::new());

    // Chú thích màu (chữ của hệ kiểm tờ rơi).
    out.push(format!("### {}", shared(lang, "legend_title", if ja { "色の見方" } else { "Chú thích màu" })));
    out.push(format!("| {} | {} |", shared(lang, "legend_color", "Màu"), shared(lang, "legend_meaning", "Ý nghĩa nghiệp vụ")));
    out.push("|---|---|".into());
    for (icon, name_vi, name_ja, key) in [
        ("🟠", "Cam", "オレンジ", "legend_orange"),
        ("🔴", "Đỏ", "赤", "legend_red"),
        ("🖼️", "Xanh dương", "青", "legend_image"),
        ("🟡", "Vàng", "黄", "legend_yellow"),
        ("🟢", "Xanh lá", "緑", "legend_green"),
    ] {
        out.push(format!("| {icon} {} | {} |", if ja { name_ja } else { name_vi }, shared(lang, key, "")));
    }
    out.push(String::new());

    // Manifest.
    out.push("## Manifest".into());
    for run in runs {
        out.push(format!("- proof {}: {} | sha256={} | pages={}", run.side.label(), run.proof_file, &run.proof_sha256[..run.proof_sha256.len().min(16)], run.pages_checked.len()));
    }
    let chain_lines = |s: &crate::parse::ListSource, out: &mut Vec<String>| {
        if s.chain.len() > 1 {
            for c in &s.chain {
                out.push(format!("  - {} | SP {} / 比較 SP {} | rows={}{}", c.name, c.sp_now, c.sp_compare, c.rows, if c.diff { format!(" | ○{} △{} ×{}", c.add, c.chg, c.del) } else { String::new() }));
            }
        }
    };
    if list.sources.len() > 1 {
        for s in &list.sources {
            out.push(format!("- 修正リスト {}: {} | sha256={} | pages={} | rows={}", s.tag, s.file, &s.sha256[..s.sha256.len().min(16)], s.pages, s.rows));
            chain_lines(s, &mut out);
        }
        out.push(format!("- 修正リスト (gộp / 統合): rows={}", list.rows.len()));
    } else {
        out.push(format!("- 修正リスト: {} | sha256={} | pages={} | rows={}", list.source_file, &list.sha256[..list.sha256.len().min(16)], list.pages, list.rows.len()));
        if let Some(s) = list.sources.first() {
            chain_lines(s, &mut out);
        }
    }
    out.push(String::new());

    // ① ② ③ ④ ⑤.
    for (section, key) in SECTIONS {
        let rows: Vec<&Row> = report.findings.iter().filter(|f| f.business_section == section).collect();
        out.push(format!("## {} ({})", shared(lang, key, key), rows.len()));
        if rows.is_empty() {
            out.push(format!("- {}", shared(lang, "none", if ja { "該当なし" } else { "Không có" })));
        }
        for f in &rows {
            row_block(lang, f, &mut out);
        }
        let summary_code = match section {
            "listing_omission" => Some("not_on_flyer"),
            "erroneous_listing" => Some("not_in_active_list"),
            "clean" => Some("matched_on_flyer"),
            _ => None,
        };
        let line = if section == "review" { review_summary(lang, built) } else { summary_code.and_then(|c| ai_summary(lang, report, c)) };
        if let Some(line) = line {
            out.push(String::new());
            out.push(line);
        }
        out.push(String::new());
        if section == "review" {
            kaku_block(lang, built, &mut out);
        }
    }

    // Tham khảo: dòng List không đăng, ô 「未」, khối không phải sản phẩm.
    let excluded: Vec<(&crate::parse::ShuseiRow, Scope)> =
        list.rows.iter().map(|r| (r, scope_of(r, edition))).filter(|(_, s)| matches!(s, Scope::Deleted | Scope::Code08 | Scope::UnknownSide)).collect();
    out.push(format!("## {} ({})", own(lang, "info_excluded"), list.rows.iter().filter(|r| !scope_of(r, edition).is_publish()).count()));
    out.push(format!("- {}", own(lang, "info_excluded_note")));
    for (row, scope) in excluded {
        let file = if row.source_file.is_empty() { &list.source_file } else { &row.source_file };
        out.push(format!("- {} | {} | {} ({} {}) | {}", row.sima, row.name, file, own(lang, "page"), row.page, scope_text(lang, scope)));
    }
    out.push(String::new());
    let mut grouped: BTreeMap<(Side, String), (usize, std::collections::BTreeSet<i64>)> = BTreeMap::new();
    for (side, label, page) in &built.placeholders {
        let e = grouped.entry((*side, label.clone())).or_default();
        e.0 += 1;
        e.1.insert(*page);
    }
    out.push(format!("## {} ({})", own(lang, "info_placeholders"), built.placeholders.len()));
    if grouped.is_empty() {
        out.push(format!("- {}", shared(lang, "none", if ja { "該当なし" } else { "Không có" })));
    } else {
        out.push(format!("| {} | {} | {} | {} |", own(lang, "face"), own(lang, "flyer_text"), own(lang, "count"), own(lang, "page")));
        out.push("|---|---|---:|---|".into());
        for ((side, label), (n, pages)) in grouped {
            out.push(format!("| {} | {label} | {n} | {} |", side.label(), pages.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")));
        }
    }
    out.push(String::new());
    for (outcome, title, note) in [
        ("dropped", "info_dropped", Some("info_dropped_note")),
        ("confirmed_extra", "info_confirmed_extra", None),
        ("superseded", "info_superseded", None),
    ] {
        let group: Vec<&Row> = built.ai_dropped.iter().filter(|f| f.ai_outcome == outcome).collect();
        if group.is_empty() {
            continue;
        }
        out.push(format!("## {} ({})", own(lang, title), group.len()));
        if let Some(note) = note {
            out.push(format!("- {}", own(lang, note)));
        }
        for f in group {
            let crop = f.evidence.iter().find_map(|e| e.crop_path.as_deref()).unwrap_or("");
            out.push(format!(
                "- {} | {} | {} | {} | AI: {}{}",
                f.finding_id,
                f.list_key.as_deref().unwrap_or("—"),
                f.product_name.as_deref().unwrap_or(""),
                f.face,
                f.ai_review,
                if crop.is_empty() { String::new() } else { format!(" | {crop}") }
            ));
        }
        out.push(String::new());
    }
    out.push(format!("## {} ({})", own(lang, "info_non_product"), built.non_product.len()));
    for (side, page, text) in &built.non_product {
        out.push(format!("- {} p.{page}: {}", side.label(), one_line(text, 100)));
    }
    if !list.warnings.is_empty() {
        out.push(String::new());
        out.push(format!("## {}", own(lang, "warnings")));
        for w in &list.warnings {
            out.push(format!("- {w}"));
        }
    }
    out.push(String::new());
    out.join("\n")
}

/// JSON nội bộ: đúng dạng `render_json` của flyer-check (finding_id, business_section, ai_review, stats.ai_review…),
/// thêm danh sách ô 「未」 và khối không phải sản phẩm.
pub fn render_json(built: &Built) -> Value {
    let mut value: Value = serde_json::from_str(&flyer_check::report::render_json(&built.report)).unwrap_or(Value::Null);
    if let Some(obj) = value.as_object_mut() {
        obj.insert("tool".into(), json!("shusei-check"));
        obj.insert(
            "placeholders".into(),
            Value::Array(built.placeholders.iter().map(|(s, l, p)| json!({"face": s.label(), "label": l, "page": p})).collect()),
        );
        obj.insert(
            "ai_dropped".into(),
            Value::Array(
                built
                    .ai_dropped
                    .iter()
                    .map(|f| {
                        json!({
                            "finding_id": f.finding_id,
                            "ai_outcome": f.ai_outcome,
                            "machine_code": crate::claude::machine_code(f),
                            "message": f.machine.as_ref().map(|m| m.message.clone()).unwrap_or_else(|| f.message.clone()),
                            "list_key": f.list_key,
                            "product_name": f.product_name,
                            "face": f.face,
                            "ai_verdict": f.ai_verdict,
                            "ai_label": f.ai_label,
                            "ai_review": f.ai_review,
                            "crop_path": f.evidence.iter().find_map(|e| e.crop_path.clone()),
                        })
                    })
                    .collect(),
            ),
        );
        let lang = built.report.language.as_str();
        obj.insert("kaku_warnings".into(), Value::Array(built.kaku.iter().map(|w| crate::kaku::to_json(lang, w)).collect()));
        obj.insert(
            "non_product_blocks".into(),
            Value::Array(built.non_product.iter().map(|(s, p, t)| json!({"face": s.label(), "page": p, "text": t})).collect()),
        );
    }
    value
}
