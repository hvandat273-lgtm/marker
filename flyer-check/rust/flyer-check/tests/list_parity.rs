//! Đọc List qua ODL + gộp 枝番 phải trùng bản Python trên 13 file List thật.

use std::path::PathBuf;

use flyer_check::list_parser::{parse_list_sources, validate_page_sequences};
use flyer_check::merge::merge_records;
use flyer_check::models::ListRecord;
use flyer_check::pyvalue::py_eq;
use serde_json::{json, Value};

fn record_dict(r: &ListRecord) -> Value {
    json!({
        "key": r.key(), "uid": r.uid(), "group_id": r.group_id(), "name": r.name, "dept_code": r.dept_code,
        "dept_name": r.dept_name, "dept_sub": r.dept_sub, "dept_theme": r.dept_theme,
        "maker_or_origin": r.maker_or_origin, "store_pattern_no": r.store_pattern_no,
        "day_spec": r.day_spec, "days": r.days.iter().collect::<Vec<_>>(), "period": r.period,
        "price_ex": r.price_ex, "price_in": r.price_in, "unit": r.unit,
        "multi_prices": r.multi_prices.iter().map(|(a, b, c)| vec![*a, *b, *c]).collect::<Vec<_>>(),
        "multi_price_units": r.multi_price_units, "variant_names": r.variant_names,
        "group_price": r.group_price, "discount_pct": r.discount_pct,
        "value_combination": r.value_combination, "stores_all": r.stores_all,
        "stores_excluded": r.stores_excluded.iter().collect::<Vec<_>>(), "image_ids": r.image_ids,
        "cancelled": r.cancelled, "cancel_reason": r.cancel_reason(), "source_file": r.source_file,
        "printed_at": r.printed_at.map(|d| d.isoformat()), "updated_at": r.updated_at.map(|d| d.isoformat()),
        "page_no": r.page_no, "page_total": r.page_total, "page_index": r.page_index,
        "raw_text": r.raw_text,
    })
}

#[test]
fn lists_match_python() {
    if std::env::var("FLYER_CHECK_JAVA_HOME").is_err() {
        eprintln!("skip: FLYER_CHECK_JAVA_HOME not set");
        return;
    }
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/list_vectors.json")).unwrap();
    let expected: Value = serde_json::from_str(&raw).unwrap();
    let mut failures = Vec::new();
    for (issue, want) in expected.as_object().unwrap() {
        let paths: Vec<PathBuf> = want["paths"].as_array().unwrap().iter().map(|p| PathBuf::from(p.as_str().unwrap())).collect();
        let records = parse_list_sources(&paths, true).unwrap();
        let want_records = want["records"].as_array().unwrap();
        if records.len() != want_records.len() {
            failures.push(format!("{issue}: {} records vs {}", records.len(), want_records.len()));
            continue;
        }
        for (record, want) in records.iter().zip(want_records) {
            let got = record_dict(record);
            for (key, value) in want.as_object().unwrap() {
                if !py_eq(&got[key], value) {
                    failures.push(format!("{issue} {} {key}: rust={} python={}", record.key(), got[key], value));
                }
            }
        }
        let issues = validate_page_sequences(&records);
        if Value::from(issues.clone()) != want["page_issues"] {
            failures.push(format!("{issue} page issues: {issues:?} vs {}", want["page_issues"]));
        }
        let merged = merge_records(&records);
        let uids: Vec<String> = merged.records().iter().map(|r| r.uid()).collect();
        if Value::from(uids) != want["merged"] {
            failures.push(format!("{issue} merged winners differ"));
        }
        if Value::from(merged.overridden_codes()) != want["overridden"] {
            failures.push(format!("{issue} overridden differ"));
        }
    }
    assert!(failures.is_empty(), "{} mismatches:\n{}", failures.len(), failures[..failures.len().min(15)].join("\n"));
}
