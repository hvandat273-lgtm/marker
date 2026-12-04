//! Kiểm toán hoàn tất cả hai chiều (bản Rust của `completion.py`); coverage không phải
//! kết luận.

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::filters::RequiredList;
use crate::flyer::parse::ProofDocument;
use crate::pyvalue::object;
use crate::reconcile::ReconcileResult;

pub fn audit_completion(required: &RequiredList, result: &ReconcileResult, doc: &ProofDocument) -> Value {
    let mut reasons: Vec<&str> = Vec::new();
    let pages: Vec<i64> = doc.pages.iter().map(|p| p.page_no).collect();
    let mut sorted_pages = pages.clone();
    sorted_pages.sort();
    if pages.is_empty() || sorted_pages != (1..=pages.len() as i64).collect::<Vec<_>>() {
        reasons.push("proof_pages_incomplete");
    }
    let mut checked = result.pages_checked.clone();
    checked.sort();
    if checked != sorted_pages {
        reasons.push("forward_pages_incomplete");
    }
    if required.snapshot_id.is_empty() {
        reasons.push("snapshot_missing");
    }
    if !required.ready_for_reconcile() {
        reasons.push("list_scope_unresolved");
    }
    let mut forward: BTreeMap<String, i64> = BTreeMap::new();
    for collection in [&result.matches, &result.missing, &result.price_mismatches, &result.review, &result.found_on_companion] {
        for item in collection {
            *forward.entry(item.borrow().record.uid()).or_default() += 1;
        }
    }
    let mut expected: BTreeMap<String, i64> = BTreeMap::new();
    for record in &required.required {
        *expected.entry(record.uid()).or_default() += 1;
    }
    if forward != expected {
        reasons.push("forward_records_unaccounted");
    }
    let mut resolved: HashSet<String> = HashSet::new();
    match &result.inventory {
        Some(inventory) if inventory.mode == "full" => {
            let name_axis = inventory.candidate_source == "text_block";
            let mut inventory_pages = inventory.pages_checked.clone();
            inventory_pages.sort();
            if inventory_pages != sorted_pages {
                reasons.push("reverse_pages_incomplete");
            }
            if !name_axis && !inventory.has_non_product_allowlist {
                reasons.push("non_product_zones_unverified");
            }
            if !name_axis && !inventory.coverage_complete {
                reasons.push("product_coverage_incomplete");
            }
            for collection in [
                &result.reverse_matches,
                &result.not_in_active_list,
                &result.not_applicable_to_job,
                &result.attribute_mismatches,
                &result.duplicates,
                &result.exemptions,
                &result.reverse_review,
            ] {
                for item in collection {
                    resolved.insert(item.borrow().product.flyer_product_id.clone());
                }
            }
            let ids: Vec<&String> = inventory.products.iter().map(|p| &p.flyer_product_id).collect();
            let unique: HashSet<&String> = ids.iter().copied().collect();
            if ids.len() != unique.len() {
                reasons.push("duplicate_inventory_ids");
            }
            let unique: HashSet<String> = unique.into_iter().cloned().collect();
            if unique != resolved {
                reasons.push("reverse_products_unaccounted");
            }
        }
        _ => reasons.push("full_inventory_required"),
    }
    if result.unclassified_by_page.iter().any(|(_, items)| !items.is_empty()) {
        reasons.push("unclassified_products");
    }
    if !result.reverse_shadow.is_empty() {
        reasons.push("reverse_matches_unresolved");
    }
    // Lỗi ToUnicode chỉ nằm trong font giá; kết luận chạy trên trục tên nên glyph hỏng
    // không chặn việc coi lần chạy là đã kiểm hết khi ứng viên là khối text.
    let name_axis = result.inventory.as_ref().is_some_and(|i| i.candidate_source == "text_block");
    if doc.glyph_suspect() && !name_axis {
        reasons.push("glyph_evidence_unresolved");
    }
    let full = result.inventory.as_ref().is_some_and(|i| i.mode == "full");
    object([
        ("complete", Value::from(reasons.is_empty())),
        ("blockers", Value::from(reasons.iter().map(|r| r.to_string()).collect::<Vec<_>>())),
        ("forward_records_expected", Value::from(required.required.len())),
        ("forward_records_accounted", Value::from(forward.values().sum::<i64>())),
        ("reverse_products_expected", Value::from(result.inventory.as_ref().map(|i| i.products.len()).unwrap_or(0))),
        ("reverse_products_resolved", Value::from(if full { resolved.len() } else { 0 })),
        ("business_reviews", Value::from(result.review.len() + result.reverse_review.len())),
    ])
}
