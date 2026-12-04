//! Luật 0 / 1 / ≥2 cửa hàng của ô 広告実施店 (người dùng chốt 2026-09-24): mã List chỉ bắt
//! buộc khi còn ít nhất 2 cửa hàng của tờ rơi không bị tô xám trên lưới List.

use flyer_check::editions::Edition;
use flyer_check::filters::{required_products, RequiredOptions};
use flyer_check::flyer::store_box::FlyerStores;
use flyer_check::models::ListRecord;

fn record(list_no: &str, crossed: &[&str]) -> ListRecord {
    let mut r = ListRecord::new(list_no.into(), 0, format!("商品{list_no}"));
    // Dải 201–304 còn cửa hàng không bị gạch → không phải lệnh hủy toàn chuỗi.
    r.stores_all = ["201", "202", "203", "204", "205", "301", "302", "303"].iter().map(|s| s.to_string()).collect();
    r.stores_excluded = crossed.iter().map(|s| s.to_string()).collect();
    r
}

fn flyer(codes: &[&str], unresolved: &[&str]) -> FlyerStores {
    FlyerStores {
        box_found: true,
        resolved: codes.iter().map(|c| (c.to_string(), format!("店{c}"))).collect(),
        unresolved: unresolved.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

fn run(records: &[ListRecord], stores: &FlyerStores) -> flyer_check::filters::RequiredList {
    run_stage(records, stores, false)
}

fn run_stage(records: &[ListRecord], stores: &FlyerStores, accept_single_store: bool) -> flyer_check::filters::RequiredList {
    required_products(
        records,
        &Edition::new("1010", "A", "毎日来店型版"),
        RequiredOptions {
            store_code: None,
            days: None,
            edition_map: None,
            day_overrides: None,
            provided_list_required: true,
            flyer_stores: Some(stores),
            accept_single_store,
        },
    )
}

/// Bản 最終/印刷用 (người dùng chốt 2026-10-19): mã chỉ còn 1 cửa hàng của tờ rơi là bắt buộc; luật
/// "1 cửa hàng → ② nghi lỗi nhập" chỉ cho bản 色校. 0 cửa hàng vẫn loại, tên chưa ghép vẫn ②.
#[test]
fn final_stage_accepts_single_store() {
    let records = vec![
        record("0001", &["301", "302", "303"]), // 0 cửa hàng của tờ rơi còn bán
        record("0002", &["301", "302"]),        // chỉ còn 303
        record("0003", &["301"]),               // còn 302, 303
    ];
    let out = run_stage(&records, &flyer(&["301", "302", "303"], &[]), true);
    assert_eq!(out.not_for_flyer_stores.iter().map(|o| o.record.list_no.clone()).collect::<Vec<_>>(), vec!["0001"]);
    assert!(out.store_scope_review.is_empty());
    assert_eq!(out.required.iter().map(|r| r.list_no.clone()).collect::<Vec<_>>(), vec!["0002", "0003"]);
    assert_eq!(out.single_store_accepted.iter().cloned().collect::<Vec<_>>(), vec![records[1].uid()]);
    // Tờ rơi 1 cửa hàng (小手指版 最終): mã cửa hàng đó bán → bắt buộc; bị tô xám → loại.
    let single = run_stage(&[record("0010", &[]), record("0011", &["303"])], &flyer(&["303"], &[]), true);
    assert_eq!(single.required.iter().map(|r| r.list_no.clone()).collect::<Vec<_>>(), vec!["0010"]);
    assert_eq!(single.not_for_flyer_stores.iter().map(|o| o.record.list_no.clone()).collect::<Vec<_>>(), vec!["0011"]);
    // Cùng tờ rơi ở bản 色校/再校: ô chỉ có 1 cửa hàng → vẫn bắt buộc (người dùng chốt 2026-11-05, 1121 青葉台版).
    let proof = run_stage(&[record("0010", &[]), record("0011", &["303"])], &flyer(&["303"], &[]), false);
    assert!(proof.store_scope_review.is_empty());
    assert_eq!(proof.required.iter().map(|r| r.list_no.clone()).collect::<Vec<_>>(), vec!["0010"]);
    assert_eq!(proof.not_for_flyer_stores.iter().map(|o| o.record.list_no.clone()).collect::<Vec<_>>(), vec!["0011"]);
    assert_eq!(proof.single_store_accepted.iter().cloned().collect::<Vec<_>>(), vec![record("0010", &[]).uid()]);
    assert!(!proof.final_stage);
    // Ô 1 cửa hàng nhưng còn tên chưa ghép mã: không chắc là tờ rơi 1 cửa hàng → luật 色校 (②).
    let unsure = run_stage(&[record("0010", &[])], &flyer(&["303"], &["未知店"]), false);
    assert_eq!(unsure.store_scope_review.len(), 1);
    assert!(unsure.required.is_empty());
    // Còn tên chưa ghép mã: 0 cửa hàng đã ghép vẫn ② ở mọi bản.
    let pending = run_stage(&[record("0001", &["301", "302", "303"])], &flyer(&["301", "302", "303"], &["未知店"]), true);
    assert_eq!(pending.store_scope_review.len(), 1);
}

#[test]
fn zero_one_many_active_flyer_stores() {
    let records = vec![
        record("0001", &["301", "302", "303"]), // 0 cửa hàng của tờ rơi còn bán
        record("0002", &["301", "302"]),        // chỉ còn 303
        record("0003", &["301"]),               // còn 302, 303
    ];
    let out = run(&records, &flyer(&["301", "302", "303"], &[]));
    assert_eq!(out.not_for_flyer_stores.iter().map(|o| o.record.list_no.clone()).collect::<Vec<_>>(), vec!["0001"]);
    assert_eq!(out.store_scope_review.iter().map(|o| o.record.list_no.clone()).collect::<Vec<_>>(), vec!["0002"]);
    assert!(out.store_scope_review[0].reasons[0].contains("303"));
    assert_eq!(out.required.iter().map(|r| r.list_no.clone()).collect::<Vec<_>>(), vec!["0003"]);
    // Mã chỉ cần xác nhận không làm lần chạy thành INCOMPLETE.
    assert!(out.ready_for_reconcile());
}

#[test]
fn unresolved_store_names_never_auto_exclude() {
    let records = vec![record("0001", &["301", "302", "303"])];
    let out = run(&records, &flyer(&["301", "302", "303"], &["未知店"]));
    assert!(out.not_for_flyer_stores.is_empty());
    assert_eq!(out.store_scope_review.len(), 1);
}

#[test]
fn no_store_box_keeps_every_record_required() {
    let records = vec![record("0001", &["301", "302", "303"])];
    let out = run(&records, &FlyerStores::default());
    assert_eq!(out.required.len(), 1);
    assert!(out.flyer_stores.is_none());
}
