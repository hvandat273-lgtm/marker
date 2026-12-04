//! Gạch hết dải cửa hàng 201–304 hoặc có dấu X = lệnh hủy: không bắt buộc, không lưu kho.

use flyer_check::models::ListRecord;
use flyer_check::product_catalog::{empty_catalog, merge_into_catalog};
use serde_json::Value;

fn record(list_no: &str, name: &str, stores: &[&str], crossed: &[&str]) -> ListRecord {
    let mut r = ListRecord::new(list_no.into(), 0, name.into());
    r.period = "10/10(土)～10/13(火)".into();
    r.stores_all = stores.iter().map(|s| s.to_string()).collect();
    r.stores_excluded = crossed.iter().map(|s| s.to_string()).collect();
    r
}

const BLOCK: [&str; 6] = ["201", "210", "250", "280", "300", "304"];

#[test]
fn block_201_304_fully_crossed_is_cancelled() {
    let mut stores = BLOCK.to_vec();
    stores.extend(["312", "340", "500"]);
    // 305–340 và 5xx còn nguyên nhưng 201–304 bị gạch hết → hủy.
    let r = record("0001", "A", &stores, &BLOCK);
    assert!(r.store_block_cancelled());
    assert_eq!(r.cancel_reason(), "cancelled_by_store_grid");
}

#[test]
fn block_partially_crossed_is_kept() {
    let r = record("0002", "B", &BLOCK, &BLOCK[..5]);
    assert!(!r.store_block_cancelled());
    assert!(!r.cancelled_any());
}

#[test]
fn stores_305_340_do_not_count_toward_block() {
    // Chỉ gạch 305–340, dải 201–304 còn nguyên → không hủy.
    let mut stores = BLOCK.to_vec();
    stores.extend(["305", "312", "340"]);
    let r = record("0003", "C", &stores, &["305", "312", "340"]);
    assert!(!r.store_block_cancelled());
}

#[test]
fn catalog_skips_x_and_grid_cancelled_records() {
    let kept = record("0010", "残る商品", &BLOCK, &[]);
    let grid = record("0011", "グリッド全斜線", &BLOCK, &BLOCK);
    let mut x = record("0012", "取消X", &BLOCK, &[]);
    x.cancelled = true;

    let mut catalog = empty_catalog();
    let update = merge_into_catalog(&mut catalog, &[kept, grid, x], "1010", "snap");

    let products = catalog.get("products").and_then(Value::as_object).expect("products");
    let names: Vec<&str> = products.values().filter_map(|e| e.get("name").and_then(Value::as_str)).collect();
    assert_eq!(names, vec!["残る商品"]);
    assert_eq!(update.skipped_cancelled, 2);
}
