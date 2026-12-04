//! 版 (edition) và 実施店パターン№ — PLAN Stage 3 điều kiện 5 (bản Rust của `editions.py`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

static PROOF_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<issue>\d{4})_(?P<face>[AB])_(?P<edition>[^_]+)_(?P<kind>[^_]+)(?:_(?P<note>[^_.]+))?").unwrap()
});
static TEST_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^test\s+").unwrap());

pub fn face_theme(face: &str) -> &'static str {
    match face {
        "A" => "土日",
        "B" => "月火",
        _ => "",
    }
}

pub fn face_days(face: &str) -> BTreeSet<i64> {
    match face {
        "A" => [1, 2].into_iter().collect(),
        "B" => [3, 4].into_iter().collect(),
        _ => BTreeSet::new(),
    }
}

/// Một bản in cụ thể `(mặt, 版)` — đơn vị kiểm tra của Stage 4-7.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edition {
    pub issue: String,
    pub face: String,
    pub name: String,
    pub kind: String,
    pub source_file: String,
}

impl Edition {
    pub fn new(issue: &str, face: &str, name: &str) -> Self {
        Edition { issue: issue.into(), face: face.into(), name: name.into(), kind: String::new(), source_file: String::new() }
    }

    pub fn key(&self) -> String {
        format!("{}/{}", self.face, self.name)
    }

    pub fn theme(&self) -> &'static str {
        face_theme(&self.face)
    }

    pub fn days(&self) -> BTreeSet<i64> {
        face_days(&self.face)
    }

    /// Bản cuối (`最終`) hoặc bản in (`印刷用`), theo chữ thứ tư của tên file
    /// (`1017_A_日常型版_最終_キレイ.pdf`); `色校`/`色校07`/không rõ → `false`.
    pub fn is_final_stage(&self) -> bool {
        is_final_stage(&self.kind)
    }
}

/// `kind` của tên file bản in là 最終 hoặc 印刷用 (kể cả có hậu tố số như `最終2`).
pub fn is_final_stage(kind: &str) -> bool {
    kind.starts_with("最終") || kind.starts_with("印刷用")
}

/// `companion` là mặt mượn của 版 khác cho một 版 chỉ có một mặt ở bản 最終 hoặc 印刷用 (người dùng chốt
/// 2026-10-20 cho 最終, mở rộng sang 印刷用 2026-10-27; mặc định 日常型版 nhưng 版 nào cũng được): cùng kỳ, khác
/// mặt, cùng giai đoạn (cả hai 最終 hoặc cả hai 印刷用); 色校 không mượn.
pub fn is_borrowed_face(own: &Edition, companion: &Edition) -> bool {
    let stage = |kind: &str| {
        if kind.starts_with("最終") {
            "最終"
        } else if kind.starts_with("印刷用") {
            "印刷用"
        } else {
            ""
        }
    };
    !stage(&own.kind).is_empty()
        && stage(&own.kind) == stage(&companion.kind)
        && own.issue == companion.issue
        && own.face != companion.face
        && own.name != companion.name
}

/// Tên báo cáo của cặp hai 版 khác nhau: tên 版 mặt A rồi mặt B (`毎日来店型版・久里浜G版`; người dùng chốt
/// 2026-10-21).
pub fn pair_edition_name(one: &Edition, other: &Edition) -> String {
    let (a, b) = if one.face == "A" { (one, other) } else { (other, one) };
    format!("{}・{}", a.name, b.name)
}

/// Suy `(kỳ, mặt, 版)` từ tên file bản in thử.
pub fn parse_proof_name(path: &Path) -> Option<Edition> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let stripped = TEST_PREFIX_RE.replace(&name, "").into_owned();
    let m = PROOF_RE.captures(&stripped)?;
    Some(Edition {
        issue: m["issue"].to_string(),
        face: m["face"].to_string(),
        name: m["edition"].to_string(),
        kind: m["kind"].to_string(),
        source_file: name,
    })
}

/// Xác định một bản ghi List có thuộc 版 đang kiểm hay không (tập cửa hàng trước,
/// 実施店パターン№ sau).
#[derive(Clone, Debug, Default)]
pub struct EditionMap {
    pub pattern_to_edition: Option<BTreeMap<String, String>>,
    pub edition_to_stores: Option<BTreeMap<String, BTreeSet<String>>>,
    pub price_group_to_stores: Option<BTreeMap<String, BTreeSet<String>>>,
}

impl EditionMap {
    pub fn resolve(&self, store_pattern_no: &str) -> Option<String> {
        self.pattern_to_edition.as_ref().filter(|m| !m.is_empty())?.get(store_pattern_no).cloned()
    }

    pub fn verified(&self) -> bool {
        self.pattern_to_edition.as_ref().is_some_and(|m| !m.is_empty())
            || self.edition_to_stores.as_ref().is_some_and(|m| !m.is_empty())
    }

    pub fn stores_for(&self, edition: &Edition) -> Option<&BTreeSet<String>> {
        let map = self.edition_to_stores.as_ref()?;
        map.get(&edition.name).filter(|s| !s.is_empty()).or_else(|| map.get(&edition.key()))
    }

    /// True/False khi có bảng nhóm giá, None khi chưa cấu hình.
    pub fn store_in_price_group(&self, store_code: &str, group: &str) -> Option<bool> {
        let stores = self.price_group_to_stores.as_ref()?.get(group)?;
        Some(stores.contains(store_code))
    }

    /// True/False khi xác định được; None khi chưa có bảng nào.
    pub fn matches(&self, store_pattern_no: &str, edition: &Edition, active_stores: Option<&BTreeSet<String>>) -> Option<bool> {
        if self.edition_to_stores.is_some() {
            if let Some(stores) = self.stores_for(edition) {
                let active = active_stores?;
                return Some(active.intersection(stores).next().is_some());
            }
        }
        let resolved = self.resolve(store_pattern_no)?;
        Some(resolved == edition.name)
    }
}

fn store_sets(value: Option<&Value>) -> BTreeMap<String, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(map)) = value {
        for (key, stores) in map {
            if let Value::Array(items) = stores {
                out.insert(key.clone(), items.iter().map(crate::normalize::python_str).collect());
            }
        }
    }
    out
}

/// Đọc cấu hình JSON cho `版 ↔ cửa hàng` và nhóm giá đặc biệt.
pub fn load_edition_map(path: Option<&Path>) -> Result<EditionMap, String> {
    let Some(path) = path else { return Ok(EditionMap::default()) };
    let payload: Value = serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let field = |a: &str, b: &str| payload.get(a).or_else(|| payload.get(b));
    let editions = store_sets(field("editions", "edition_to_stores"));
    let groups = store_sets(field("price_groups", "price_group_to_stores"));
    let patterns = match field("patterns", "pattern_to_edition") {
        Some(Value::Object(map)) => {
            Some(map.iter().map(|(k, v)| (k.clone(), crate::normalize::python_str(v))).collect())
        }
        _ => None,
    };
    Ok(EditionMap {
        pattern_to_edition: patterns,
        edition_to_stores: (!editions.is_empty()).then_some(editions),
        price_group_to_stores: (!groups.is_empty()).then_some(groups),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrowed_face_any_other_edition_in_final_stage() {
        let borrowed = |own: &str, other: &str| {
            is_borrowed_face(&parse_proof_name(Path::new(own)).unwrap(), &parse_proof_name(Path::new(other)).unwrap())
        };
        assert!(borrowed("1017_A_藤原版_最終_キレイ.pdf", "1017_B_日常型版_最終_キレイ.pdf"));
        assert!(borrowed("1017_B_藤原版_最終_キレイ.pdf", "1017_A_日常型版_最終_キレイ.pdf"));
        assert!(borrowed("1017_A_藤原版_最終_キレイ.pdf", "1017_B_郊外小型版_最終_キレイ.pdf"));
        assert!(borrowed("1031_B_久里浜G版_最終_キレイ.pdf", "1031_A_日常型版_最終_キレイ.pdf"));
        // Cùng 版 là cặp A+B thường, không phải mượn.
        assert!(!borrowed("1017_A_日常型版_最終_キレイ.pdf", "1017_B_日常型版_最終_キレイ.pdf"));
        assert!(!borrowed("1017_A_藤原版_最終_キレイ.pdf", "1017_A_日常型版_最終_キレイ.pdf"));
        assert!(!borrowed("1017_A_藤原版_最終_キレイ.pdf", "1031_B_日常型版_最終_キレイ.pdf"));
        // 印刷用 (người dùng chốt 2026-10-27): ghép như 最終; khác giai đoạn thì không ghép.
        assert!(borrowed("1017_A_藤原版_印刷用_キレイ.pdf", "1017_B_日常型版_印刷用_キレイ.pdf"));
        assert!(borrowed("1031_A_藤原版_印刷用_検01.pdf", "1031_B_郊外小型版_印刷用_検01.pdf"));
        assert!(!borrowed("1017_A_藤原版_最終_キレイ.pdf", "1017_B_日常型版_印刷用_キレイ.pdf"));
        assert!(!borrowed("1017_A_藤原版_色校_キレイ.pdf", "1017_B_日常型版_色校_キレイ.pdf"));
        assert!(!borrowed("1017_A_藤原版_最終_キレイ.pdf", "1017_B_日常型版_色校_キレイ.pdf"));
    }

    #[test]
    fn pair_name_lists_face_a_edition_first() {
        let e = |name: &str| parse_proof_name(Path::new(name)).unwrap();
        let (a, b) = (e("1031_A_毎日来店型版_最終_キレイ.pdf"), e("1031_B_久里浜G版_最終_キレイ.pdf"));
        assert_eq!(pair_edition_name(&a, &b), "毎日来店型版・久里浜G版");
        assert_eq!(pair_edition_name(&b, &a), "毎日来店型版・久里浜G版");
    }

    #[test]
    fn final_stage_from_file_name() {
        let stage = |name: &str| parse_proof_name(Path::new(name)).map(|e| e.is_final_stage());
        assert_eq!(stage("1017_A_日常型版_最終_キレイ.pdf"), Some(true));
        assert_eq!(stage("1017_B_小手指版_印刷用_キレイ.pdf"), Some(true));
        assert_eq!(stage("1017_A_日常型版_色校_キレイ.pdf"), Some(false));
        assert_eq!(stage("1121_A_毎日来店型版_色校07.pdf"), Some(false));
        assert_eq!(stage("1114_A_日常型版_色校_検01.pdf"), Some(false));
    }
}
