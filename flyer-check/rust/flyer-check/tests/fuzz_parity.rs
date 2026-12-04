//! Điểm fuzzy phải trùng từng bit với rapidfuzz của Python trên chuỗi thật.

use flyer_check::fuzz;
use serde_json::Value;

fn vectors() -> Value {
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fuzz_vectors.json"))
        .expect("fuzz vectors");
    serde_json::from_str(&raw).expect("json")
}

fn check(name: &str, scorer: fn(&str, &str) -> f64) {
    let data = vectors();
    let mut failures = Vec::new();
    let cases = data[name].as_array().unwrap();
    for case in cases {
        let a = case[0].as_str().unwrap();
        let b = case[1].as_str().unwrap();
        let expected = case[2].as_f64().unwrap();
        let actual = scorer(a, b);
        if actual.to_bits() != expected.to_bits() {
            failures.push(format!("{a:?} | {b:?}: python={expected} rust={actual}"));
        }
    }
    assert!(failures.is_empty(), "{} / {} mismatches:\n{}", failures.len(), cases.len(), failures[..failures.len().min(10)].join("\n"));
}

#[test]
fn ratio_matches_python() {
    check("ratio", fuzz::ratio);
}

#[test]
fn partial_ratio_matches_python() {
    check("partial_ratio", fuzz::partial_ratio);
}

#[test]
fn token_set_ratio_matches_python() {
    check("token_set_ratio", fuzz::token_set_ratio);
}
