//! Mỗi kỳ List được đóng gói riêng vào `archive/<kỳ>.json` (cùng định dạng `products.json`);
//! nạp kỳ khác không xóa file của kỳ trước.

use flyer_check::models::ListRecord;
use flyer_check::product_catalog::{issue_archive_path, load_catalog, save_issue_archive};
use serde_json::Value;

fn record(list_no: &str, name: &str) -> ListRecord {
    let mut r = ListRecord::new(list_no.into(), 0, name.into());
    r.period = "10/10(土)～10/13(火)".into();
    r
}

fn names(path: &std::path::Path) -> Vec<String> {
    let catalog = load_catalog(path).expect("archive readable");
    let products = catalog.get("products").and_then(Value::as_object).expect("products");
    products.values().filter_map(|e| e.get("name").and_then(Value::as_str).map(String::from)).collect()
}

#[test]
fn each_issue_gets_its_own_file() {
    let dir = std::env::temp_dir().join(format!("flyer-check-archive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let catalog_path = dir.join("catalog").join("products.json");

    let (p1010, u1010) = save_issue_archive(&catalog_path, &[record("0001", "新米"), record("0002", "まぐろ")], "1010", "s1").unwrap().unwrap();
    let mut cancelled = record("0003", "取消");
    cancelled.cancelled = true;
    let (p1017, _) = save_issue_archive(&catalog_path, &[record("0001", "秋刀魚"), cancelled], "1017", "s2").unwrap().unwrap();

    assert_eq!(p1010, dir.join("catalog").join("archive").join("1010.json"));
    assert_eq!(p1017, dir.join("catalog").join("archive").join("1017.json"));
    assert_eq!(u1010.added, 2);
    // Kỳ 1010 vẫn còn nguyên sau khi nạp 1017; bản ghi X hủy không vào file kỳ.
    let mut n1010 = names(&p1010);
    n1010.sort();
    assert_eq!(n1010, vec!["まぐろ", "新米"]);
    assert_eq!(names(&p1017), vec!["秋刀魚"]);
    let meta = load_catalog(&p1017).unwrap();
    assert_eq!(meta.get("issue").and_then(Value::as_str), Some("1017"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn empty_or_unsafe_issue_is_not_archived() {
    let catalog_path = std::path::Path::new("store/catalog/products.json");
    assert!(issue_archive_path(catalog_path, "").is_none());
    assert_eq!(issue_archive_path(catalog_path, "../10:10").unwrap(), std::path::Path::new("store/catalog/archive/1010.json"));
}
