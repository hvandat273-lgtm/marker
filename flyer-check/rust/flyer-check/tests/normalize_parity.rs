//! `normalize` phải cho đúng kết quả Python trên chuỗi thật (tên List, text proof).

use flyer_check::normalize as n;
use flyer_check::pyvalue::py_eq;
use serde_json::Value;

#[test]
fn normalize_matches_python() {
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/normalize_vectors.json")).unwrap();
    let rows: Vec<Value> = serde_json::from_str(&raw).unwrap();
    let mut failures = Vec::new();
    for row in &rows {
        let text = row["text"].as_str().unwrap();
        let mut check = |name: &str, actual: Value| {
            if !py_eq(&actual, &row[name]) || actual.to_string() != row[name].to_string() {
                failures.push(format!("{name}({text:?}): python={} rust={}", row[name], actual));
            }
        };
        check("nfkc", Value::from(n::nfkc(text)));
        check("normalize_name", Value::from(n::normalize_name(text)));
        check("compact_name", Value::from(n::compact_name(text)));
        // Tên có nhãn 7PF: bí danh so tên cố ý khác bản Python cũ (bỏ nhãn trước khi so) — kiểm theo
        // quy tắc mới thay vì so với vector Python.
        let stripped = n::match_name(text);
        if stripped == text {
            check("name_aliases", Value::from(n::name_aliases(text)));
        } else {
            let aliases = n::name_aliases(text);
            let ok = aliases == n::name_aliases(&stripped) && !aliases.iter().any(|a| a.contains("7pf"));
            check("name_aliases", if ok { row["name_aliases"].clone() } else { Value::from(aliases) });
        }
        check("brand_suffix_name", Value::from(n::brand_suffix_name(text)));
        check("normalize_dept", Value::from(n::normalize_dept(text)));
        check("to_int", n::to_int(Some(text)).map(Value::from).unwrap_or(Value::Null));
        check("squeeze_spaces", Value::from(n::squeeze_spaces(text)));
        let attributes: serde_json::Map<String, Value> = n::extract_product_attributes(text, None)
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.as_dict()))
            .collect();
        check("attributes", Value::Object(attributes));
    }
    assert!(failures.is_empty(), "{} mismatches of {} strings:\n{}", failures.len(), rows.len(), failures[..failures.len().min(15)].join("\n"));
}
