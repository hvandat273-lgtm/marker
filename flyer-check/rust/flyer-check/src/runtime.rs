//! Phát hiện runtime portable đi kèm OpenDataLoader client (bản Rust của `runtime.py`).

use std::path::{Path, PathBuf};

fn candidate_roots(extra_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(configured) = std::env::var("FLYER_CHECK_JAVA_HOME") {
        if !configured.is_empty() {
            roots.push(PathBuf::from(configured));
        }
    }
    if let Ok(client) = std::env::var("OPENDATALOADER_CLIENT_HOME") {
        if !client.is_empty() {
            roots.push(PathBuf::from(client));
        }
    }
    roots.extend(extra_roots.iter().cloned());
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
            roots.extend(dir.ancestors().skip(1).map(Path::to_path_buf));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    let mut unique: Vec<PathBuf> = Vec::new();
    for root in roots {
        let resolved = crate::hashing::resolve(&root);
        if !unique.contains(&resolved) {
            unique.push(resolved);
        }
    }
    unique
}

/// Tìm `java` trong gói client, không phụ thuộc PATH hệ thống.
pub fn find_bundled_java(extra_roots: &[PathBuf]) -> Option<PathBuf> {
    let executable = if cfg!(windows) { "java.exe" } else { "java" };
    for root in candidate_roots(extra_roots) {
        for candidate in [
            root.join("bin").join(executable),
            root.join("runtime").join("java").join("bin").join(executable),
            root.join("dist").join("opendataloader-client").join("runtime").join("java").join("bin").join(executable),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn which(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{program}.exe"), program.to_string()]
    } else {
        vec![program.to_string()]
    };
    for dir in std::env::split_paths(&path) {
        for name in &names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Ưu tiên Java portable đã kiểm thử, rồi mới dùng Java trong PATH hệ thống.
pub fn configure_java() -> Option<PathBuf> {
    find_bundled_java(&[]).or_else(|| which("java"))
}
