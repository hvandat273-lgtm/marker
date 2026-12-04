//! Dựng `ListRecord` dùng chung cho nguồn PDF, text và ZIP (bản Rust của `common.py`).

use std::collections::BTreeSet;

use super::fields::Fields;
use crate::models::ListRecord;

pub struct RecordSource<'a> {
    pub source_file: &'a str,
    pub page_index: i64,
    pub raw_text: &'a str,
    pub stores_all: Vec<String>,
    pub stores_excluded: BTreeSet<String>,
    pub cancelled: bool,
    /// Đọc List thô (R26, chỉ `list-alloc`): không áp luật đọc của hệ thống kiểm (`ListRecord::reader_rules`).
    pub raw: bool,
}

pub fn record_from_fields(fields: &Fields, source: RecordSource) -> ListRecord {
    ListRecord {
        list_no: fields.list_no.clone(),
        edaban: fields.edaban,
        name: fields.name.clone(),
        dept_code: fields.dept_code.clone().unwrap_or_default(),
        dept_name: fields.dept_name.clone().unwrap_or_default(),
        dept_sub: fields.dept_sub.clone().unwrap_or_default(),
        dept_theme: fields.dept_theme.clone().unwrap_or_default(),
        maker_or_origin: fields.maker_or_origin.clone(),
        store_pattern_no: fields.store_pattern_no.clone().unwrap_or_default(),
        day_spec: fields.day_spec.clone().unwrap_or_default(),
        days: fields.days.clone(),
        period: fields.period.clone().unwrap_or_default(),
        price_ex: fields.price_ex.flatten(),
        price_in: fields.price_in.flatten(),
        unit: fields.unit.clone().unwrap_or_default(),
        multi_prices: fields.multi_prices.clone().unwrap_or_default(),
        multi_price_units: fields.multi_price_units.clone().unwrap_or_default(),
        variant_names: fields.variant_names.clone().unwrap_or_default(),
        group_price: fields.group_price.clone(),
        discount_pct: fields.discount_pct,
        value_combination: fields.value_combination,
        stores_all: source.stores_all,
        stores_excluded: source.stores_excluded,
        image_ids: fields.image_ids.clone().unwrap_or_default(),
        cancelled: source.cancelled,
        source_file: source.source_file.to_string(),
        printed_at: fields.printed_at,
        updated_at: fields.updated_at,
        page_no: fields.page_no.unwrap_or(source.page_index),
        page_total: fields.page_total.unwrap_or(1),
        page_index: source.page_index,
        raw_text: source.raw_text.to_string(),
        expected_occurrences: 1,
        ..Default::default()
    }
    .reader_rules(source.raw)
}
