//! Stage 4 — parse bản in thử qua OpenDataLoader (bản Rust của `flyer/parse.py`).
//!
//! Text, từ, khối, ảnh và nét vector đều lấy từ JSON của ODL; ký tự của họ font giá lỗi
//! ToUnicode được sửa theo font (`odl::glyph_remap`) ngay khi nạp.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::Value;

use crate::editions::{parse_proof_name, Edition};
use crate::geometry::BBox;
use crate::glyph_audit::{audit_text, GlyphAudit};
use crate::models::{file_name, EvidenceRef};
use crate::odl::glyph_remap::{self, RemapReport};
use crate::odl::text::{line_words, stream_blocks, stream_lines, stream_text};
use crate::odl::{self, OdlDocument, OdlOptions};

/// DPI render trang: bằng DPI crop bằng chứng; crop nhỏ hơn co từ ảnh này.
pub const PROOF_RENDER_DPI: f64 = 200.0;

#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub bbox: BBox,
    pub block_no: i64,
    pub line_no: i64,
    pub word_no: i64,
}

#[derive(Clone, Debug)]
pub struct ProofPage {
    pub page_no: i64,
    pub width: f64,
    pub height: f64,
    pub text: String,
    pub words: Vec<Word>,
    pub image_boxes: Vec<BBox>,
    pub glyph: Option<GlyphAudit>,
    pub text_source: String,
    /// Khung xám 「未商提」 của trang (người dùng chốt 2026-10-23: không báo cáo gì liên quan); chữ dưới khung đã bị bỏ.
    pub mishoutei: Vec<BBox>,
}

impl ProofPage {
    pub fn rect(&self) -> BBox {
        [0.0, 0.0, self.width, self.height]
    }

    pub fn evidence(&self, bbox: Option<BBox>, value: &str, source_file: &str) -> EvidenceRef {
        EvidenceRef {
            bbox,
            extracted_value: value.to_string(),
            extractor: self.text_source.clone(),
            source_kind: "proof".into(),
            ..EvidenceRef::new(source_file, self.page_no)
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProofDocument {
    pub path: String,
    pub edition: Option<Edition>,
    pub pages: Vec<ProofPage>,
    pub backend: String,
    /// Tài liệu ODL đã sửa glyph — nguồn của ảnh trang và nét vector.
    pub odl: Arc<OdlDocument>,
    pub odl_json_path: PathBuf,
    pub document_sha256: String,
    pub glyph_remap: Value,
}

impl ProofDocument {
    pub fn name(&self) -> String {
        file_name(&self.path)
    }

    pub fn glyph_suspect(&self) -> bool {
        self.pages.iter().any(|p| p.glyph.as_ref().is_some_and(GlyphAudit::suspect))
    }

    pub fn sha256(&self) -> &str {
        &self.document_sha256
    }

    pub fn all_text(&self) -> String {
        self.pages.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

/// Chuyển mô hình ODL native sang mô hình nghiệp vụ, không mở lại PDF.
pub fn proof_pages_from_odl(document: &OdlDocument, remap: Option<&RemapReport>) -> Result<Vec<ProofPage>, String> {
    let mut unresolved: BTreeMap<usize, i64> = BTreeMap::new();
    for (page_no, _, _) in remap.map(|r| r.unresolved.as_slice()).unwrap_or_default() {
        *unresolved.entry(*page_no).or_default() += 1;
    }
    let source_tag = match remap {
        Some(r) if !r.remapped.is_empty() => format!("odl-native-text+glyph-remap:{}", r.version),
        _ => "odl-native-text".to_string(),
    };
    let mut pages = Vec::new();
    for source in &document.pages {
        let mut words = Vec::new();
        // Chữ vẽ dưới khung xám 「未商提」 không hiện trên tờ rơi: bỏ trước khi dựng từ / dòng / text của trang.
        let (visible, mishoutei) = super::mishoutei::visible_chunks(&source.chunks, &source.paths, source.width * source.height);
        let chunks: &[crate::odl::document::OdlChunk] = visible.as_deref().unwrap_or(&source.chunks);
        let lines = stream_lines(chunks).map_err(|e| e.to_string())?;
        let blocks = stream_blocks(&lines);
        for (line_no, (line, block_no)) in lines.iter().zip(blocks).enumerate() {
            for (word_no, (text, bbox)) in line_words(line).into_iter().enumerate() {
                words.push(Word { text, bbox, block_no: block_no as i64, line_no: line_no as i64, word_no: word_no as i64 });
            }
        }
        let text = stream_text(chunks).map_err(|e| e.to_string())?;
        let mut glyph = audit_text(&text, source.number as i64, 3);
        glyph.unresolved_glyphs = unresolved.get(&source.number).copied().unwrap_or(0);
        pages.push(ProofPage {
            page_no: source.number as i64,
            width: source.width,
            height: source.height,
            text,
            words,
            image_boxes: source.image_boxes(),
            glyph: Some(glyph),
            text_source: source_tag.clone(),
            mishoutei,
        });
    }
    Ok(pages)
}

static PARSED: LazyLock<Mutex<Vec<(PathBuf, String, Arc<ProofDocument>)>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Đọc một bản in thử `(mặt, 版)` qua ODL. Cùng file trong một tiến trình chỉ parse một lần.
pub fn parse_proof(path: &Path) -> Result<Arc<ProofDocument>, String> {
    let resolved = crate::hashing::resolve(path);
    let options = OdlOptions { text_chunks: true, vector_paths: true, render_dpi: Some(PROOF_RENDER_DPI), include_header_footer: true };
    let outputs = odl::convert(std::slice::from_ref(&resolved), &options).map_err(|e| e.to_string())?;
    let output = outputs.get(&resolved).ok_or("ODL không trả kết quả cho proof")?;
    let shown = path.to_string_lossy().into_owned();
    if let Some((_, _, doc)) = PARSED.lock().unwrap().iter().find(|(p, sha, _)| *p == resolved && *sha == output.sha256) {
        let mut doc = (**doc).clone();
        doc.path = shown;
        return Ok(Arc::new(doc));
    }
    let mut document = odl::load_document(&output.json_path, &resolved.to_string_lossy(), &output.sha256, output.pages_dir.as_deref(), options.render_dpi)
        .map_err(|e| e.to_string())?;
    let remap = glyph_remap::apply(&mut document)?;
    let pages = proof_pages_from_odl(&document, Some(&remap))?;
    let doc = Arc::new(ProofDocument {
        path: shown,
        edition: parse_proof_name(path),
        pages,
        backend: "odl".into(),
        odl: Arc::new(document),
        odl_json_path: output.json_path.clone(),
        document_sha256: output.sha256.clone(),
        glyph_remap: remap.as_dict(),
    });
    PARSED.lock().unwrap().push((resolved, output.sha256.clone(), doc.clone()));
    Ok(doc)
}

pub fn clear_parse_cache() {
    PARSED.lock().unwrap().clear();
}
