//! Giá theo nhóm ①Ａ/②Ａ/③Ａ của cửa hàng 広告実施店 (người dùng chốt 2026-10-08): cửa hàng tờ rơi mang `②Ａ`
//! dưới mã trên lưới List thì giá trên tờ rơi phải là giá `②店のみ` của bảng 差替え価格.

use flyer_check::filters::{apply_flyer_price_groups, flyer_price_groups};
use flyer_check::flyer::store_box::FlyerStores;
use flyer_check::models::ListRecord;
use flyer_check::reconcile::{check_expected_price, expected_price, flyer_group_price};
use flyer_check::snapshots::{record_from_row, record_row};

/// 0317-00 若鶏モモ肉 (1024号YO202609171200.pdf trang 1), rút gọn: 202/203 ②Ａ, 259 ①Ａ, 270/275 ③Ａ, 209 xám.
fn chicken_thigh() -> ListRecord {
    let mut r = ListRecord::new("0317".into(), 0, "若鶏モモ肉".into());
    r.price_ex = Some(99);
    r.price_in = Some(106);
    r.stores_all = ["202", "203", "209", "259", "270", "275", "283"].iter().map(|s| s.to_string()).collect();
    r.stores_excluded = ["209".to_string()].into_iter().collect();
    r.store_groups = [("202", "②Ａ"), ("203", "②Ａ"), ("259", "①Ａ"), ("270", "③Ａ"), ("275", "③Ａ")]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    r.group_prices = vec![("①".into(), Some(98), Some(105)), ("②".into(), Some(99), Some(106)), ("③".into(), Some(108), Some(116))];
    r
}

fn flyer(codes: &[&str]) -> FlyerStores {
    let names = [("202", "下板橋"), ("203", "習志野台"), ("209", "石神井"), ("259", "藤原"), ("270", "中町"), ("275", "妙蓮寺"), ("283", "東砂")];
    FlyerStores {
        box_found: true,
        resolved: codes.iter().map(|c| (c.to_string(), names.iter().find(|(k, _)| k == c).unwrap().1.to_string())).collect(),
        ..Default::default()
    }
}

fn with_groups(record: ListRecord, codes: &[&str]) -> ListRecord {
    let mut records = vec![record];
    apply_flyer_price_groups(&mut records, &flyer(codes));
    records.remove(0)
}

/// 1024 毎日来店型版: mọi cửa hàng tờ rơi là ③Ａ → giá đúng 108円 (税込116円), không phải giá chính 99/106.
#[test]
fn all_flyer_stores_in_group_three() {
    let record = with_groups(chicken_thigh(), &["270", "275", "209"]);
    let expected = expected_price(&record, None, None);
    assert_eq!(expected.kind, "flyer_group");
    assert_eq!(expected.numbers, vec![108, 116]);
    assert!(expected.label.starts_with("③店のみ 108円 (税込：116円) · 広告実施店 2店 ③Ａ"), "{}", expected.label);
    assert!(check_expected_price(&expected, "国産 若鶏 モモ肉 ¥108 （税込¥116） 100g").0);
    assert!(!check_expected_price(&expected, "国産 若鶏 モモ肉 ¥99 （税込¥106） 100g").0);
}

/// 1024 日常型版: mọi cửa hàng tờ rơi là ②Ａ → 99円 (税込106円).
#[test]
fn all_flyer_stores_in_group_two() {
    let record = with_groups(chicken_thigh(), &["202", "203"]);
    let expected = expected_price(&record, None, None);
    assert_eq!(expected.numbers, vec![99, 106]);
    assert!(expected.label.starts_with("②店のみ 99円 (税込：106円) · 広告実施店 2店 ②Ａ"));
}

/// Cửa hàng tờ rơi thuộc nhiều nhóm → tờ rơi chỉ có MỘT giá: giá nhóm đông cửa hàng nhất (người dùng chốt
/// 2026-10-12, 1114 0274-00 若鶏モモ肉: 62 cửa hàng ②Ａ 108円, 入間・入間扇台 ①Ａ 98円 → đúng là 108円). Nhóm ít cửa
/// hàng chỉ ghi chú, không đòi giá.
#[test]
fn mixed_groups_use_majority_price_only() {
    let record = with_groups(chicken_thigh(), &["202", "203", "270"]);
    let groups = &record.flyer_groups;
    assert_eq!(groups.iter().map(|g| g.group.as_str()).collect::<Vec<_>>(), vec!["②", "③"]);
    let expected = expected_price(&record, None, None);
    assert_eq!(expected.numbers, vec![99, 106]);
    assert!(expected.label.starts_with("②店のみ 99円 (税込：106円) · 広告実施店 2店 ②Ａ · 対象外（少数グループ）: 1店 ③Ａ（中町）"), "{}", expected.label);
    assert!(check_expected_price(&expected, "若鶏 モモ肉 ¥99 （税込¥106）").0);
    assert!(!check_expected_price(&expected, "若鶏 モモ肉 ¥108 （税込¥116）").0);
}

/// Nhóm ít cửa hàng không có giá 円 không ảnh hưởng: vẫn dùng giá nhóm đông nhất.
#[test]
fn minority_group_without_price_is_ignored() {
    let mut record = chicken_thigh();
    record.group_prices.retain(|(g, _, _)| g != "③");
    let record = with_groups(record, &["202", "203", "270"]);
    assert_eq!(expected_price(&record, None, None).numbers, vec![99, 106]);
}

/// Hai nhóm bằng số cửa hàng, khác giá → chưa chọn được một giá: không cho qua (giữ ② để người xem), nhãn liệt kê
/// mọi nhóm, không gọi nhóm nào là "thiểu số".
#[test]
fn tied_groups_need_confirmation() {
    let record = with_groups(chicken_thigh(), &["202", "270"]);
    assert!(flyer_check::reconcile::flyer_group_tied(&record));
    let expected = expected_price(&record, None, None);
    assert!(!expected.needs_confirmation.is_empty());
    assert_eq!(expected.label, "価格未確定（同数グループ）: 1店 ②Ａ（下板橋） 99円 (税込：106円) / 1店 ③Ａ（中町） 108円 (税込：116円)");
    assert!(!check_expected_price(&expected, "若鶏 モモ肉 ¥99 （税込¥106） ¥108 （税込¥116）").0);
}

/// Cửa hàng còn bán nhưng không có ký hiệu → giá chính 売価.
#[test]
fn unmarked_store_uses_main_price() {
    let record = with_groups(chicken_thigh(), &["283"]);
    assert_eq!(record.flyer_groups.len(), 1);
    assert_eq!(record.flyer_groups[0].group, "");
    let expected = expected_price(&record, None, None);
    assert_eq!(expected.numbers, vec![99, 106]);
    assert!(expected.label.starts_with("売価 99円 (税込：106円) · 広告実施店 1店 記号なし"));
}

/// Nhóm không có giá bằng 円 (vd `①店のみ 20.0%引`) → giữ cách kiểm cũ.
#[test]
fn group_without_yen_price_keeps_old_check() {
    let mut record = chicken_thigh();
    record.group_prices.retain(|(g, _, _)| g != "③");
    let record = with_groups(record, &["270"]);
    assert!(flyer_group_price(&record, "").is_none());
    let expected = expected_price(&record, None, None);
    assert_eq!(expected.kind, "standard");
    assert_eq!(expected.numbers, vec![99, 106]);
}

/// Không có danh sách cửa hàng của tờ rơi, hoặc lưới không có ký hiệu nhóm → không áp luật.
#[test]
fn no_store_box_or_no_marks_changes_nothing() {
    let mut records = vec![chicken_thigh()];
    apply_flyer_price_groups(&mut records, &FlyerStores::default());
    assert!(records[0].flyer_groups.is_empty());
    assert_eq!(expected_price(&records[0], None, None).numbers, vec![99, 106]);

    let mut plain = chicken_thigh();
    plain.store_groups.clear();
    assert!(flyer_price_groups(&plain, &flyer(&["270"])).is_empty());
}

/// Giảm phần trăm của List vẫn ưu tiên như cũ.
#[test]
fn discount_keeps_priority() {
    let mut record = chicken_thigh();
    record.discount_pct = Some(20.0);
    let record = with_groups(record, &["270"]);
    assert_eq!(expected_price(&record, None, None).kind, "discount");
}

/// Cache bản ghi (JSON) giữ được bảng giá nhóm và ký hiệu dưới cửa hàng.
#[test]
fn record_cache_round_trip() {
    let original = chicken_thigh();
    let back = record_from_row(&record_row(&original));
    assert_eq!(back.group_prices, original.group_prices);
    assert_eq!(back.store_groups, original.store_groups);
}
