//! Cắt ảnh crop cho từng ô nghi ngờ (bản Rust của `flyer/crops.py`).

use std::path::{Path, PathBuf};

use super::defects::Defect;
use super::parse::ProofDocument;
use super::render::{page_rect, render_clip};
use crate::geometry::{BBox, Rect};

/// Nới vùng cắt để nhìn được ngữ cảnh quanh ô.
pub const DEFAULT_PADDING: f64 = 24.0;
pub const DEFAULT_DPI: f64 = 200.0;

/// Cắt một vùng của trang ra file PNG.
pub fn crop_region(doc: &ProofDocument, page_no: i64, bbox: BBox, out: &Path, dpi: f64, padding: f64) -> Result<PathBuf, String> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let clip = (Rect::from_bbox(bbox) + [-padding, -padding, padding, padding]) & page_rect(&doc.odl, page_no)?;
    render_clip(&doc.odl, page_no, clip, dpi)?.save(out)?;
    Ok(out.to_path_buf())
}

/// Cắt crop cho mọi lỗi và gắn `crop_path` vào evidence của chúng.
pub fn export_crops(doc: &ProofDocument, defects: &mut [Defect], out_dir: &Path, dpi: f64) -> Result<(), String> {
    for (index, defect) in defects.iter_mut().enumerate() {
        let name = format!("page-{:02}-{}-{:02}.png", defect.page, defect.kind, index + 1);
        let path = crop_region(doc, defect.page, defect.bbox, &out_dir.join(name), dpi, DEFAULT_PADDING)?;
        for evidence in &mut defect.evidence {
            evidence.crop_path = Some(path.to_string_lossy().into_owned());
        }
    }
    Ok(())
}
