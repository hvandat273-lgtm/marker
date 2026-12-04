//! Trỏ tới dữ liệu và artifact — KHÔNG bao giờ nằm trong source tree (bản Rust của
//! `datapaths.py`).

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

pub const LIST_GLOB: &str = "*号YO*.pdf";
pub const PROOF_GLOB: &str = "[0-9][0-9][0-9][0-9]_[AB]_*.pdf";
pub const NON_PRODUCT_RULES_NAME: &str = "non-product-rules.json";

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn home() -> PathBuf {
    env_path("USERPROFILE").or_else(|| env_path("HOME")).unwrap_or_else(|| PathBuf::from("."))
}

fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    env_path("FLYER_CHECK_DATA").unwrap_or_else(|| home().join("Downloads"))
}

pub fn artifact_dir() -> PathBuf {
    env_path("FLYER_CHECK_OUTPUT").unwrap_or_else(|| cwd().join(".flyer-check").join("artifacts"))
}

/// Tên thư mục con (tiếng Nhật) trong thư mục kết quả của một job.
pub const REPORTS_DIR: &str = "レポート";
pub const CROPS_DIR: &str = "切り抜き画像";
pub const DEBUG_DIR: &str = "内部データ";
pub const DIAGNOSTICS_DIR: &str = "診断";
pub const TEMPLATES_DIR: &str = "テンプレート";
/// Thư mục gom kết quả `check` trên Desktop khi không chỉ định `--output-dir`.
pub const DESKTOP_RESULTS_DIR: &str = "チラシ点検結果";

/// Desktop thật của người dùng (kể cả khi OneDrive chuyển Desktop sang `OneDrive\Desktop`).
pub fn desktop_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(path) = known_folder_desktop() {
        return path;
    }
    let home = home();
    [home.join("OneDrive").join("Desktop"), home.join("Desktop")]
        .into_iter()
        .find(|p| p.is_dir())
        .unwrap_or_else(|| home.join("Desktop"))
}

#[cfg(windows)]
fn known_folder_desktop() -> Option<PathBuf> {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    // FOLDERID_Desktop {B4BFCC3A-DB2C-424C-B029-7FE99A87C641}
    const FOLDERID_DESKTOP: Guid = Guid { data1: 0xB4BF_CC3A, data2: 0xDB2C, data3: 0x424C, data4: [0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41] };
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(rfid: *const Guid, flags: u32, token: *mut c_void, path: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(pv: *mut c_void);
    }
    let mut raw: *mut u16 = std::ptr::null_mut();
    // SAFETY: tham số đúng chữ ký Win32; chuỗi trả về kết thúc bằng NUL và được giải phóng bằng CoTaskMemFree.
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_DESKTOP, 0, std::ptr::null_mut(), &mut raw) };
    let path = (hr >= 0 && !raw.is_null()).then(|| {
        // SAFETY: `raw` trỏ tới chuỗi UTF-16 kết thúc bằng NUL do shell cấp phát.
        let wide = unsafe {
            let len = (0..).take_while(|&i| *raw.add(i) != 0).count();
            std::slice::from_raw_parts(raw, len)
        };
        PathBuf::from(OsString::from_wide(wide))
    });
    if !raw.is_null() {
        // SAFETY: bộ nhớ do SHGetKnownFolderPath cấp phát, giải phóng đúng một lần.
        unsafe { CoTaskMemFree(raw.cast()) };
    }
    path.filter(|p| p.is_dir())
}

/// Thư mục job mới cho `check`, không ghi đè job cũ:
/// `<Desktop>\チラシ点検結果\<号>号_<面>面_<版>_<YYYYMMDD>_<NN>`, NN = số lớn nhất hiện có + 1.
pub fn new_check_output_dir(issue: &str, faces: &str, edition: &str) -> PathBuf {
    let root = desktop_dir().join(DESKTOP_RESULTS_DIR);
    let safe = |s: &str| s.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect::<String>();
    let mut parts = Vec::new();
    if !issue.is_empty() {
        parts.push(format!("{}号", safe(issue)));
    }
    if !faces.is_empty() {
        parts.push(format!("{}面", safe(faces)));
    }
    if !edition.is_empty() {
        parts.push(safe(edition));
    }
    parts.push(chrono::Local::now().format("%Y%m%d").to_string());
    let head = format!("{}_", parts.join("_"));
    let next = std::fs::read_dir(&root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_prefix(&head)?.parse::<u32>().ok())
        .max()
        .map_or(1, |n| n + 1);
    root.join(format!("{head}{next:02}"))
}

/// Kho snapshot bền vững; production nên cấu hình FLYER_CHECK_STORE.
pub fn snapshot_store_dir() -> PathBuf {
    env_path("FLYER_CHECK_STORE").unwrap_or_else(|| cwd().join(".flyer-check").join("store"))
}

/// Đường dẫn file luật khung, hoặc None để dùng bộ dựng sẵn.
pub fn non_product_rules_path() -> Option<PathBuf> {
    if let Some(path) = env_path("FLYER_CHECK_RULES") {
        return Some(path);
    }
    let candidate = data_dir().join(NON_PRODUCT_RULES_NAME);
    candidate.is_file().then_some(candidate)
}

static LIST_ISSUE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?P<issue>\d{4})号YO").unwrap());

/// Kỳ được mã hoá trong tên file List, rỗng nếu không đọc được.
pub fn list_file_issue(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    LIST_ISSUE_RE.captures(&name).map(|m| m["issue"].to_string()).unwrap_or_default()
}

/// `fnmatch` như `pathlib.glob` trên Windows: không phân biệt hoa thường, hỗ trợ `*`, `?`, `[...]`.
pub fn fnmatch(name: &str, pattern: &str) -> bool {
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    fn matches(name: &[char], pattern: &[char]) -> bool {
        match pattern.first() {
            None => name.is_empty(),
            Some('*') => (0..=name.len()).any(|i| matches(&name[i..], &pattern[1..])),
            Some('?') => !name.is_empty() && matches(&name[1..], &pattern[1..]),
            Some('[') => {
                let Some(close) = pattern.iter().skip(1).position(|&c| c == ']').map(|p| p + 1) else {
                    return name.first() == Some(&'[') && matches(&name[1..], &pattern[1..]);
                };
                let Some(&ch) = name.first() else { return false };
                let class = &pattern[1..close];
                let (negate, class) = match class.first() {
                    Some('!') => (true, &class[1..]),
                    _ => (false, class),
                };
                let mut hit = false;
                let mut i = 0;
                while i < class.len() {
                    if i + 2 < class.len() && class[i + 1] == '-' {
                        if class[i] <= ch && ch <= class[i + 2] {
                            hit = true;
                        }
                        i += 3;
                    } else {
                        if class[i] == ch {
                            hit = true;
                        }
                        i += 1;
                    }
                }
                hit != negate && matches(&name[1..], &pattern[close + 1..])
            }
            Some(&c) => name.first() == Some(&c) && matches(&name[1..], &pattern[1..]),
        }
    }
    matches(&name, &pattern)
}

/// `sorted(root.glob(pattern))` (không đệ quy).
pub fn glob_sorted(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| fnmatch(&entry.file_name().to_string_lossy(), pattern))
        .map(|entry| root.join(entry.file_name()))
        .collect();
    out.sort();
    out
}

pub fn list_files(directory: Option<&Path>, issue: Option<&str>) -> Vec<PathBuf> {
    let root = directory.map(Path::to_path_buf).unwrap_or_else(data_dir);
    let pattern = match issue {
        Some(issue) if !issue.is_empty() => format!("{issue}号YO*.pdf"),
        _ => LIST_GLOB.to_string(),
    };
    glob_sorted(&root, &pattern)
}

pub fn proof_files(directory: Option<&Path>, issue: Option<&str>) -> Vec<PathBuf> {
    let root = directory.map(Path::to_path_buf).unwrap_or_else(data_dir);
    let pattern = match issue {
        Some(issue) if !issue.is_empty() => format!("{issue}_[AB]_*.pdf"),
        _ => PROOF_GLOB.to_string(),
    };
    glob_sorted(&root, &pattern)
}

pub fn has_real_data() -> bool {
    !list_files(None, None).is_empty() && !proof_files(None, None).is_empty()
}

#[cfg(test)]
mod tests {
    use super::fnmatch;

    #[test]
    fn globbing() {
        assert!(fnmatch("1003_A_x.pdf", "[0-9][0-9][0-9][0-9]_[AB]_*.pdf"));
        assert!(fnmatch("1003_a_X.PDF", "1003_[AB]_*.pdf"));
        assert!(!fnmatch("test 1003_A_x.pdf", "[0-9][0-9][0-9][0-9]_[AB]_*.pdf"));
        assert!(fnmatch("0815号YO202607061200 2.pdf", "*号YO*.pdf"));
    }
}
