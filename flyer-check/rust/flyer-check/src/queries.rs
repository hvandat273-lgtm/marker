//! Câu hỏi sản phẩm chỉ đọc, dựa trên MỘT snapshot List đã chọn (bản Rust của `queries.py`).

use serde_json::Value;

use crate::models::{ListRecord, ListSnapshot};
use crate::normalize::{compact_name, name_aliases};
use crate::pyvalue::object;
use crate::reconcile::symmetric_name_similarity;

fn score(query: &str, record: &ListRecord) -> f64 {
    let or_compact = |text: &str| {
        let aliases = name_aliases(text);
        if aliases.is_empty() { vec![compact_name(text)] } else { aliases }
    };
    let left = or_compact(query);
    let right = or_compact(&record.name);
    left.iter().flat_map(|a| right.iter().map(move |b| symmetric_name_similarity(a, b))).fold(0.0, f64::max)
}

/// Trạng thái/giá kèm nguồn snapshot, nói rõ khi mơ hồ.
pub fn query_product(records: &[ListRecord], snapshot: &ListSnapshot, name: &str, include_price: bool) -> Value {
    let (threshold, margin) = (85.0, 5.0);
    let mut ranked: Vec<(f64, &ListRecord)> = records.iter().map(|r| (score(name, r), r)).collect();
    ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let matches: Vec<(f64, &ListRecord)> = ranked.into_iter().filter(|(s, _)| *s >= threshold).collect();
    let ambiguous = matches.len() > 1 && matches[0].0 - matches[1].0 < margin;
    let selected: &[(f64, &ListRecord)] = if matches.is_empty() {
        &[]
    } else if ambiguous {
        &matches[..matches.len().min(5)]
    } else {
        &matches[..1]
    };
    let rows: Vec<Value> = selected
        .iter()
        .map(|(s, record)| {
            let mut row = object([
                ("list_key", Value::from(record.key())),
                ("name", Value::from(record.name.clone())),
                ("score", Value::from(crate::pymath::round_to(*s, 2))),
                (
                    "scope",
                    object([
                        ("days", Value::from(record.days.iter().copied().collect::<Vec<_>>())),
                        ("period", Value::from(record.period.clone())),
                        ("department", Value::from(record.dept_name.clone())),
                        ("store_pattern_no", Value::from(record.store_pattern_no.clone())),
                        ("cancelled", Value::from(record.cancelled)),
                    ]),
                ),
                ("source", object([("file", Value::from(record.source_file.clone())), ("page", Value::from(record.page_index))])),
            ]);
            if include_price {
                row.as_object_mut().unwrap().insert(
                    "price".into(),
                    object([
                        ("price_ex", record.price_ex.map(Value::from).unwrap_or(Value::Null)),
                        ("price_in", record.price_in.map(Value::from).unwrap_or(Value::Null)),
                        ("unit", Value::from(record.unit.clone())),
                        ("multi_prices", Value::from(record.multi_prices.iter().map(|(a, b, c)| Value::from(vec![*a, *b, *c])).collect::<Vec<_>>())),
                        ("multi_price_units", Value::from(record.multi_price_units.clone())),
                        ("group_price", record.group_price.clone().unwrap_or(Value::Null)),
                        ("discount_pct", record.discount_pct.map(Value::from).unwrap_or(Value::Null)),
                    ]),
                );
            }
            row
        })
        .collect();
    let active = !matches.is_empty() && !ambiguous && selected.first().is_some_and(|(_, r)| !r.cancelled);
    object([
        ("query", Value::from(name)),
        ("active", Value::from(active)),
        ("ambiguous", Value::from(ambiguous)),
        ("issue", Value::from(snapshot.issue.clone())),
        ("snapshot_id", Value::from(snapshot.snapshot_id.clone())),
        ("revision", Value::from(snapshot.revision)),
        ("effective_at", Value::from(snapshot.effective_at.isoformat())),
        ("matches", Value::Array(rows)),
    ])
}

pub fn product_status(records: &[ListRecord], snapshot: &ListSnapshot, name: &str) -> Value {
    query_product(records, snapshot, name, false)
}

pub fn product_price(records: &[ListRecord], snapshot: &ListSnapshot, name: &str) -> Value {
    query_product(records, snapshot, name, true)
}
