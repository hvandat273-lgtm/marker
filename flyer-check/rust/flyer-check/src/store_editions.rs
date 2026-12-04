//! Bảng phân loại cửa hàng ↔ 版 (`store-editions.json`) — chỉ để lọc cột 非実施店 của ① theo bản của tờ rơi.
//!
//! Bảng thay đổi theo chỉ đạo của khách hàng nên đọc từ file lúc chạy, không viết cứng. Không dùng
//! để lọc cửa hàng, đổi kết luận hay số đếm (căn cứ lọc vẫn là ô 「広告実施店」 / `edition_map`).
//! Ngoại lệ: mục `store_limits` (người dùng chốt 2026-10-23) giới hạn cửa hàng đọc từ ô 広告実施店 theo dạng tờ rơi.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde_json::Value;

pub const STORE_EDITIONS_NAME: &str = "store-editions.json";
/// Bảng cửa hàng riêng của 掲載商品リスト (người dùng 2026-11-27: tách khỏi bảng của hệ thống kiểm tờ rơi). Cùng cấu trúc
/// với `store-editions.json`; chỉ lệnh `list-alloc` đọc, hệ thống kiểm tờ rơi không đọc.
pub const LIST_ALLOC_STORES_NAME: &str = "list-alloc-stores.json";

/// Các bản theo đúng thứ tự trong file, mỗi bản kèm danh sách mã cửa hàng.
#[derive(Debug, Default, Clone)]
pub struct StoreEditions {
    pub editions: Vec<(String, Vec<String>)>,
    /// `store_limits`: dạng tờ rơi (chuỗi nằm trong tên 版, ví dụ `IY3`) → chỉ các mã cửa hàng này được đọc từ ô
    /// 広告実施店 (người dùng chốt 2026-10-23). Khác phần còn lại của bảng: đây là nghiệp vụ, đổi phạm vi kiểm.
    pub limits: Vec<(String, Vec<(String, String)>)>,
    /// `not_in_use`: cửa hàng có trong bảng nhưng chưa hoạt động (người dùng 2026-11-11: 259 藤原) — 掲載商品リスト bỏ khỏi
    /// lưới List và khỏi các bản; hệ thống kiểm tờ rơi không dùng mục này.
    pub not_in_use: Vec<String>,
}

impl StoreEditions {
    pub fn parse(text: &str) -> Option<Self> {
        let root: Value = serde_json::from_str(text).ok()?;
        let editions = root.get("editions")?.as_object()?;
        let editions = editions
            .iter()
            .map(|(name, body)| {
                let stores = body.get("stores").and_then(Value::as_object).map(|s| s.keys().cloned().collect()).unwrap_or_default();
                (name.clone(), stores)
            })
            .collect();
        let limits = root
            .get("store_limits")
            .and_then(Value::as_object)
            .map(|limits| {
                limits
                    .iter()
                    .filter(|(key, _)| !key.is_empty())
                    .map(|(key, body)| {
                        let stores = body
                            .get("stores")
                            .and_then(Value::as_object)
                            .map(|s| s.iter().map(|(code, name)| (code.clone(), name.as_str().unwrap_or("").to_string())).collect())
                            .unwrap_or_default();
                        (key.clone(), stores)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let not_in_use = root
            .get("not_in_use")
            .and_then(|n| n.get("stores"))
            .and_then(Value::as_object)
            .map(|s| s.keys().cloned().collect())
            .unwrap_or_default();
        Some(StoreEditions { editions, limits, not_in_use })
    }

    /// Giới hạn cửa hàng cho tờ rơi có tên 版 chứa khóa của `store_limits` (kể cả tên ghép `A版・IY3店舗版`).
    pub fn store_limit(&self, edition: &str) -> Option<(&str, &[(String, String)])> {
        self.limits.iter().find(|(key, _)| edition.contains(key.as_str())).map(|(key, codes)| (key.as_str(), codes.as_slice()))
    }

    /// Bản của bảng ứng với 版 đọc từ tên file tờ rơi, kèm mã cửa hàng: trùng tên trước, không thì
    /// đúng một bản của bảng nằm trong tên (`郊外小型版欄外` → `郊外小型版`). None nếu không xác định được.
    pub fn resolve(&self, edition: &str) -> Option<(&str, &[String])> {
        fn found((name, codes): &(String, Vec<String>)) -> (&str, &[String]) {
            (name.as_str(), codes.as_slice())
        }
        if let Some(exact) = self.editions.iter().find(|(name, _)| name == edition) {
            return Some(found(exact));
        }
        match self.editions.iter().filter(|(name, _)| edition.contains(name.as_str())).collect::<Vec<_>>().as_slice() {
            [only] => Some(found(only)),
            _ => None,
        }
    }
}

/// `FLYER_CHECK_STORE_EDITIONS`, không thì tìm `store-editions.json` cạnh exe, các thư mục cha của exe
/// (bản repo: gốc repo) và thư mục hiện tại.
pub fn store_editions_path() -> Option<PathBuf> {
    find_table("FLYER_CHECK_STORE_EDITIONS", STORE_EDITIONS_NAME)
}

/// Bảng riêng của 掲載商品リスト: `FLYER_CHECK_LIST_ALLOC_STORES`, không thì tìm `list-alloc-stores.json` như
/// `store_editions_path`. Không có file thì không dùng bảng của kiểm tờ rơi thay (hai bảng đã tách, người dùng 2026-11-27).
pub fn list_alloc_stores_path() -> Option<PathBuf> {
    find_table("FLYER_CHECK_LIST_ALLOC_STORES", LIST_ALLOC_STORES_NAME)
}

fn find_table(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        roots.extend(dir.ancestors().map(Path::to_path_buf));
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    roots.into_iter().map(|root| root.join(name)).find(|p| p.is_file())
}

static TABLE: LazyLock<Option<StoreEditions>> =
    LazyLock::new(|| store_editions_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| StoreEditions::parse(&t)));

/// Bảng đã nạp, hoặc None nếu không tìm thấy / không đọc được file.
pub fn table() -> Option<&'static StoreEditions> {
    TABLE.as_ref()
}

static LIST_ALLOC_TABLE: LazyLock<Option<StoreEditions>> =
    LazyLock::new(|| list_alloc_stores_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| StoreEditions::parse(&t)));

/// Bảng cửa hàng của 掲載商品リスト (`list-alloc-stores.json`) đã nạp, hoặc None nếu không tìm thấy / không đọc được.
pub fn list_alloc_table() -> Option<&'static StoreEditions> {
    LIST_ALLOC_TABLE.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"editions": {
        "日常型版": {"count": 2, "stores": {"201": "勝田台", "312": "新宿富久"}},
        "毎日来店型版": {"count": 1, "stores": {"275": "妙蓮寺"}},
        "郊外小型版": {"count": 1, "stores": {"203": "習志野台"}}
    }, "store_limits": {"IY3": {"stores": {"505": "洋光台", "508": "桂台", "588": "新田"}}},
    "not_in_use": {"stores": {"259": "藤原"}}}"#;

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn resolves_flyer_edition() {
        let table = StoreEditions::parse(SAMPLE).unwrap();
        assert_eq!(table.resolve("毎日来店型版"), Some(("毎日来店型版", codes(&["275"]).as_slice())));
        assert_eq!(table.resolve("郊外小型版欄外").map(|(name, _)| name), Some("郊外小型版"));
        assert_eq!(table.resolve("IY関西"), None);
    }

    #[test]
    fn store_limit_by_flyer_kind() {
        let table = StoreEditions::parse(SAMPLE).unwrap();
        let (key, stores) = table.store_limit("IY3店舗版").unwrap();
        assert_eq!(key, "IY3");
        assert_eq!(stores.iter().map(|(c, n)| format!("{c}{n}")).collect::<Vec<_>>(), ["505洋光台", "508桂台", "588新田"]);
        assert_eq!(table.store_limit("日常型版・IY3店舗版").map(|(key, _)| key), Some("IY3"));
        assert_eq!(table.store_limit("日常型版"), None);
        assert_eq!(table.store_limit("IY関西"), None);
        assert!(StoreEditions::parse(r#"{"editions": {}}"#).unwrap().store_limit("IY3店舗版").is_none());
    }

    #[test]
    fn not_in_use_stores() {
        assert_eq!(StoreEditions::parse(SAMPLE).unwrap().not_in_use, codes(&["259"]));
        assert!(StoreEditions::parse(r#"{"editions": {}}"#).unwrap().not_in_use.is_empty());
    }
}
