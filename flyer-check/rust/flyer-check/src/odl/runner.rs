//! Chạy OpenDataLoader (Java) cho nhiều PDF trong MỘT JVM (bản Rust của `odl/runner.py`).
//!
//! PDF luôn được đặt vào thư mục làm việc tên ASCII (`doc-001.pdf`…) vì tham số dòng lệnh
//! của Java trên Windows đi qua code page ANSI. Kết quả được cache theo SHA-256 nội dung +
//! tuỳ chọn ODL + bản JAR, cùng quy ước tên thư mục với bản Python nên dùng chung cache.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use serde_json::Value;

use crate::hashing::{mtime_ns, resolve, sha256_bytes, sha256_file};
use crate::pyvalue::object;

pub const REQUIRED_OPTIONS: [&str; 3] = ["export-text-chunks", "export-vector-paths", "render-pages"];
const JAR_NAME: &str = "opendataloader-pdf-cli";

#[derive(Debug)]
pub struct OdlError(pub String);

impl std::fmt::Display for OdlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OdlError {}

fn err<T>(message: impl Into<String>) -> Result<T, OdlError> {
    Err(OdlError(message.into()))
}

#[derive(Clone, Copy, Debug)]
pub struct OdlOptions {
    pub text_chunks: bool,
    pub vector_paths: bool,
    pub render_dpi: Option<f64>,
    pub include_header_footer: bool,
}

impl Default for OdlOptions {
    fn default() -> Self {
        OdlOptions { text_chunks: true, vector_paths: true, render_dpi: None, include_header_footer: true }
    }
}

/// `f"{value:g}"` của Python cho DPI.
fn format_g(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e16 {
        format!("{}", value as i64)
    } else {
        let text = format!("{value}");
        text
    }
}

impl OdlOptions {
    pub fn args(&self) -> Vec<String> {
        let mut out: Vec<String> = ["-f", "json", "--image-output", "off", "-q"].iter().map(|s| s.to_string()).collect();
        if self.text_chunks {
            out.push("--export-text-chunks".into());
        }
        if self.vector_paths {
            out.push("--export-vector-paths".into());
        }
        if let Some(dpi) = self.render_dpi.filter(|dpi| *dpi != 0.0) {
            out.push("--render-pages".into());
            out.push(format_g(dpi));
        }
        if self.include_header_footer {
            out.push("--include-header-footer".into());
        }
        out
    }

    pub fn key(&self) -> String {
        sha256_bytes(self.args().join(" ").as_bytes())[..8].to_string()
    }
}

#[derive(Clone, Debug)]
pub struct OdlOutput {
    pub source: PathBuf,
    pub sha256: String,
    pub json_path: PathBuf,
    pub pages_dir: Option<PathBuf>,
    pub jar: PathBuf,
}

fn repo_jars() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(exe) = std::env::current_exe() else { return out };
    for parent in exe.ancestors().skip(1) {
        let target = parent.join("java").join("opendataloader-pdf-cli").join("target");
        if target.is_dir() {
            let mut jars: Vec<PathBuf> = std::fs::read_dir(&target)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    name.starts_with(&format!("{JAR_NAME}-")) && name.ends_with(".jar")
                })
                .collect();
            jars.sort();
            out.extend(jars);
        }
    }
    for parent in exe.ancestors().skip(1) {
        for bundled in [
            parent.join("lib").join(format!("{JAR_NAME}.jar")),
            parent.join("dist").join("opendataloader-client").join("lib").join(format!("{JAR_NAME}.jar")),
        ] {
            if bundled.is_file() {
                out.push(bundled);
            }
        }
    }
    out
}

/// `FLYER_CHECK_ODL_JAR` nếu đặt; nếu không, JAR build trong repo hoặc bản portable.
pub fn locate_jar() -> Result<PathBuf, OdlError> {
    if let Ok(configured) = std::env::var("FLYER_CHECK_ODL_JAR") {
        if !configured.is_empty() {
            let path = PathBuf::from(&configured);
            if !path.is_file() {
                return err(format!("FLYER_CHECK_ODL_JAR không tồn tại: {configured}"));
            }
            return Ok(path);
        }
    }
    for candidate in repo_jars() {
        let name = candidate.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !name.starts_with("original-") {
            return Ok(candidate);
        }
    }
    err("Không tìm thấy JAR OpenDataLoader. Đặt FLYER_CHECK_ODL_JAR hoặc build java/opendataloader-pdf-cli.")
}

pub fn java() -> Result<PathBuf, OdlError> {
    crate::runtime::configure_java().ok_or_else(|| {
        OdlError("Không tìm thấy Java cho OpenDataLoader. Đặt FLYER_CHECK_JAVA_HOME hoặc giữ runtime/java cạnh opendataloader-client.".into())
    })
}

static CAPABILITY_CACHE: Mutex<BTreeMap<(String, u128), bool>> = Mutex::new(BTreeMap::new());

fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

pub fn check_capabilities(java: &Path, jar: &Path) -> Result<(), OdlError> {
    let key = (jar.to_string_lossy().into_owned(), mtime_ns(jar).unwrap_or(0));
    let cached = CAPABILITY_CACHE.lock().unwrap().get(&key).copied();
    let ok = match cached {
        Some(ok) => ok,
        None => {
            let output = hidden(Command::new(java).args(["-Djava.awt.headless=true", "-jar"]).arg(jar).arg("--export-options"))
                .output()
                .map_err(|e| OdlError(e.to_string()))?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            let names: Vec<String> = serde_json::from_str::<Value>(&stdout)
                .ok()
                .and_then(|value| value.get("options").and_then(Value::as_array).cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|item| item.get("name").and_then(Value::as_str).map(str::to_string))
                .collect();
            let ok = REQUIRED_OPTIONS.iter().all(|option| names.iter().any(|name| name == option));
            CAPABILITY_CACHE.lock().unwrap().insert(key, ok);
            ok
        }
    };
    if ok {
        Ok(())
    } else {
        err(format!(
            "JAR {} thiếu tuỳ chọn {}; cần bản ODL có export hình học trang.",
            jar.display(),
            REQUIRED_OPTIONS.join(", ")
        ))
    }
}

/// Thư mục cache ODL; phải là đường dẫn ASCII vì nó đi qua tham số của Java.
pub fn cache_root() -> Result<PathBuf, OdlError> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(configured) = std::env::var("FLYER_CHECK_ODL_CACHE") {
        if !configured.is_empty() {
            candidates.push(PathBuf::from(configured));
        }
    }
    candidates.push(std::env::temp_dir().join("flyer-check-odl"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("tmp").join("flyer-check-odl"));
    }
    for candidate in candidates {
        let _ = std::fs::create_dir_all(&candidate);
        let resolved = resolve(&candidate);
        if resolved.to_string_lossy().is_ascii() {
            std::fs::create_dir_all(&resolved).map_err(|e| OdlError(e.to_string()))?;
            return Ok(resolved);
        }
    }
    err("Cần một thư mục cache ASCII cho ODL: đặt FLYER_CHECK_ODL_CACHE")
}

fn jar_key(jar: &Path) -> String {
    let resolved = resolve(jar);
    let text = format!("{}|{}", resolved.to_string_lossy(), mtime_ns(jar).unwrap_or(0));
    sha256_bytes(text.as_bytes())[..8].to_string()
}

fn cached_output(folder: &Path, source: &Path, digest: &str, jar: &Path, options: &OdlOptions) -> Option<OdlOutput> {
    let manifest = folder.join("manifest.json");
    let json_path = folder.join("document.json");
    if !(manifest.is_file() && json_path.is_file()) {
        return None;
    }
    let payload: Value = serde_json::from_str(&std::fs::read_to_string(&manifest).ok()?).ok()?;
    if payload.get("source_sha256").and_then(Value::as_str) != Some(digest) {
        return None;
    }
    let pages = folder.join("pages");
    if options.render_dpi.is_some_and(|dpi| dpi != 0.0) && !pages.is_dir() {
        return None;
    }
    Some(OdlOutput {
        source: source.to_path_buf(),
        sha256: digest.to_string(),
        json_path,
        pages_dir: pages.is_dir().then_some(pages),
        jar: jar.to_path_buf(),
    })
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(root: &Path, prefix: &str) -> Result<TempDir, OdlError> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        for attempt in 0..100u32 {
            let path = root.join(format!("{prefix}{}-{nanos:x}-{attempt}", std::process::id()));
            if std::fs::create_dir(&path).is_ok() {
                return Ok(TempDir(path));
            }
        }
        err("Không tạo được thư mục tạm cho ODL")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn timeout_seconds() -> u64 {
    std::env::var("FLYER_CHECK_ODL_TIMEOUT").ok().and_then(|v| v.parse::<f64>().ok()).map(|v| v as u64).unwrap_or(1800)
}

fn run_with_timeout(command: &mut Command) -> Result<std::process::Output, OdlError> {
    use std::process::Stdio;
    let child = hidden(command.stdout(Stdio::piped()).stderr(Stdio::piped()))
        .spawn()
        .map_err(|e| OdlError(format!("Không chạy được Java: {e}")))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_seconds());
    let pid = child.id();
    let handle = std::thread::spawn(move || child.wait_with_output());
    while !handle.is_finished() {
        if std::time::Instant::now() > deadline {
            #[cfg(windows)]
            let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).output();
            #[cfg(not(windows))]
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
            return err("ODL quá thời gian chạy (FLYER_CHECK_ODL_TIMEOUT)");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    handle.join().map_err(|_| OdlError("ODL thread lỗi".into()))?.map_err(|e| OdlError(e.to_string()))
}

/// Chuyển các PDF sang JSON ODL; mọi file chưa có trong cache chạy trong một lần gọi Java.
pub fn convert(sources: &[PathBuf], options: &OdlOptions) -> Result<BTreeMap<PathBuf, OdlOutput>, OdlError> {
    let java = java()?;
    let jar = locate_jar()?;
    check_capabilities(&java, &jar)?;
    let jar_key = jar_key(&jar);
    let root = cache_root()?;
    let resolved: Vec<PathBuf> = sources.iter().map(|path| resolve(path)).collect();
    let mut digests: Vec<(PathBuf, String)> = Vec::new();
    for path in &resolved {
        let digest = sha256_file(path).map_err(|e| OdlError(format!("{}: {e}", path.display())))?;
        digests.push((path.clone(), digest));
    }
    let folder_of = |digest: &str| root.join(format!("{}-{}-{}", &digest[..24], options.key(), jar_key));
    let mut results: BTreeMap<PathBuf, OdlOutput> = BTreeMap::new();
    let mut pending: BTreeMap<String, PathBuf> = BTreeMap::new();
    for (path, digest) in &digests {
        match cached_output(&folder_of(digest), path, digest, &jar, options) {
            Some(output) => {
                results.insert(path.clone(), output);
            }
            None => {
                pending.entry(digest.clone()).or_insert_with(|| path.clone());
            }
        }
    }
    if !pending.is_empty() {
        let work = TempDir::new(&root, "run-")?;
        let stage = work.0.join("in");
        let out = work.0.join("out");
        std::fs::create_dir(&stage).map_err(|e| OdlError(e.to_string()))?;
        std::fs::create_dir(&out).map_err(|e| OdlError(e.to_string()))?;
        let mut staged: Vec<(String, String)> = Vec::new();
        for (index, (digest, path)) in pending.iter().enumerate() {
            let name = format!("doc-{:03}", index + 1);
            std::fs::copy(path, stage.join(format!("{name}.pdf"))).map_err(|e| OdlError(e.to_string()))?;
            staged.push((digest.clone(), name));
        }
        let mut command = Command::new(&java);
        command.args(["-Djava.awt.headless=true", "-jar"]).arg(&jar).arg("-o").arg(&out).args(options.args());
        for (_, name) in &staged {
            command.arg(stage.join(format!("{name}.pdf")));
        }
        let completed = run_with_timeout(&mut command)?;
        let stderr = String::from_utf8_lossy(&completed.stderr).into_owned();
        let stdout = String::from_utf8_lossy(&completed.stdout).into_owned();
        if !completed.status.success() {
            let detail = if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() };
            let tail: String = detail.chars().rev().take(4000).collect::<Vec<_>>().into_iter().rev().collect();
            return err(format!("ODL thất bại (exit {}): {tail}", completed.status.code().unwrap_or(-1)));
        }
        for (digest, name) in &staged {
            let source = &pending[digest];
            let folder = folder_of(digest);
            let json_path = out.join(format!("{name}.json"));
            if !json_path.is_file() {
                let tail: String = stderr.chars().rev().take(2000).collect::<Vec<_>>().into_iter().rev().collect();
                return err(format!("ODL không tạo JSON cho {}: {tail}", crate::models::file_name(&source.to_string_lossy())));
            }
            if folder.exists() {
                let _ = std::fs::remove_dir_all(&folder);
            }
            std::fs::create_dir_all(&folder).map_err(|e| OdlError(e.to_string()))?;
            move_path(&json_path, &folder.join("document.json"))?;
            let pages = out.join(format!("{name}_pages"));
            if pages.is_dir() {
                move_path(&pages, &folder.join("pages"))?;
            }
            let manifest = object([
                ("source_name", Value::from(crate::models::file_name(&source.to_string_lossy()))),
                ("source_sha256", Value::from(digest.clone())),
                ("staged_name", Value::from(name.clone())),
                ("jar", Value::from(jar.to_string_lossy().into_owned())),
                ("options", Value::from(options.args())),
            ]);
            std::fs::write(folder.join("manifest.json"), crate::pyjson::dumps_indent(&manifest, 2))
                .map_err(|e| OdlError(e.to_string()))?;
        }
        for (path, digest) in &digests {
            if results.contains_key(path) {
                continue;
            }
            let output = cached_output(&folder_of(digest), path, digest, &jar, options)
                .ok_or_else(|| OdlError(format!("Kết quả ODL không hợp lệ cho {}", path.display())))?;
            results.insert(path.clone(), output);
        }
    }
    for (path, digest) in &digests {
        if sha256_file(path).map_err(|e| OdlError(e.to_string()))? != *digest {
            return err(format!("PDF nguồn thay đổi trong khi chạy ODL: {}", path.display()));
        }
    }
    Ok(results)
}

fn move_path(from: &Path, to: &Path) -> Result<(), OdlError> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        std::fs::create_dir_all(to).map_err(|e| OdlError(e.to_string()))?;
        for entry in std::fs::read_dir(from).map_err(|e| OdlError(e.to_string()))?.flatten() {
            move_path(&entry.path(), &to.join(entry.file_name()))?;
        }
        let _ = std::fs::remove_dir_all(from);
        Ok(())
    } else {
        std::fs::copy(from, to).map_err(|e| OdlError(e.to_string()))?;
        let _ = std::fs::remove_file(from);
        Ok(())
    }
}
