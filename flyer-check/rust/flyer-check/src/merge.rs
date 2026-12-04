//! Stage 2 — hợp nhất phiên bản 枝番 (bản Rust của `merge.py`).
//!
//! Với mỗi nhóm `実施店パターン№/list_no` giữ bản có `edaban` lớn nhất; hòa thì giữ bản
//! có `printed_at` mới hơn. Bản thua được giữ lại làm bằng chứng.

use std::collections::BTreeMap;

use crate::models::ListRecord;

#[derive(Clone, Debug, Default)]
pub struct MergeResult {
    pub winners: BTreeMap<String, ListRecord>,
    /// Thứ tự nhóm như dict Python (theo lần gặp đầu tiên).
    pub superseded: Vec<(String, Vec<ListRecord>)>,
}

impl MergeResult {
    pub fn records(&self) -> Vec<ListRecord> {
        self.winners.values().cloned().collect()
    }

    pub fn unique_count(&self) -> usize {
        self.winners.len()
    }

    pub fn superseded_of(&self, group: &str) -> &[ListRecord] {
        self.superseded.iter().find(|(g, _)| g == group).map(|(_, v)| v.as_slice()).unwrap_or(&[])
    }

    /// Các nhóm có nhiều hơn một phiên bản.
    pub fn overridden_codes(&self) -> Vec<String> {
        let mut out: Vec<String> = self.superseded.iter().filter(|(_, v)| !v.is_empty()).map(|(k, _)| k.clone()).collect();
        out.sort();
        out
    }

    pub fn dropped_count(&self) -> usize {
        self.superseded.iter().map(|(_, v)| v.len()).sum()
    }

    pub fn stats(&self) -> Vec<(&'static str, usize)> {
        vec![
            ("input", self.unique_count() + self.dropped_count()),
            ("unique", self.unique_count()),
            ("overridden", self.overridden_codes().len()),
            ("dropped", self.dropped_count()),
        ]
    }
}

/// Hợp nhất theo `(edaban, printed_at)`.
pub fn merge_records(records: &[ListRecord]) -> MergeResult {
    let mut result = MergeResult::default();
    for record in records {
        let group = record.group_id();
        match result.winners.get(&group) {
            None => {
                result.winners.insert(group.clone(), record.clone());
                if !result.superseded.iter().any(|(g, _)| *g == group) {
                    result.superseded.push((group, Vec::new()));
                }
            }
            Some(current) => {
                let entry = result.superseded.iter_mut().find(|(g, _)| *g == group).unwrap();
                if record.merge_key() > current.merge_key() {
                    entry.1.push(current.clone());
                    result.winners.insert(group, record.clone());
                } else {
                    entry.1.push(record.clone());
                }
            }
        }
    }
    result
}

/// `6448/0002-01` → `6448/0002`: khóa nhóm của một uid.
pub fn group_of_uid(uid: &str) -> String {
    match uid.rsplit_once('-') {
        Some((group, _)) => group.to_string(),
        None => uid.to_string(),
    }
}

/// Invariant đúng cho MỌI kỳ.
pub fn check_invariants(result: &MergeResult) -> Vec<String> {
    let mut problems = Vec::new();
    for (list_no, winner) in &result.winners {
        for loser in result.superseded_of(list_no) {
            if loser.merge_key() >= winner.merge_key() {
                problems.push(format!("{list_no}: bản bị loại {} không thua bản thắng {}", loser.key(), winner.key()));
            }
        }
    }
    problems
}
