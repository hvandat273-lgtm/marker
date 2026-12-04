//! Phát hiện text layer có `ToUnicode` sai (bản Rust của `glyph_audit.py`).
//!
//! Bản in thử 色校 dùng font Type0 subset: chữ số extract đúng nhưng ký hiệu bị ánh xạ
//! sai (`¥ → o`, `税込 → X`, `土 → j`, `日 → a`). Chỉ gắn cờ, không sửa dữ liệu.

use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::Value;

use crate::pyvalue::object;

/// Ánh xạ đã quan sát trực tiếp trên 4 bản in thử kỳ YO 8/15 (thứ tự như dict Python).
pub const KNOWN_MISMAPPINGS: [(&str, &str); 4] = [("o", "¥"), ("X", "税込"), ("j", "土"), ("a", "日")];

/// Ký hiệu tiền có thể xuất hiện dưới các dạng này.
pub const CURRENCY_GLYPHS: &str = "¥￥oO";

static JP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[぀-ヿ一-鿿]").unwrap());
static LATIN_GLUED_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?<![A-Za-z])[a-zA-Z](?=[0-9])").unwrap());
static LATIN_IN_JP_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r"[぀-ヿ一-鿿][a-zA-Z](?![a-zA-Z])|(?<![a-zA-Z])[a-zA-Z][぀-ヿ一-鿿]").unwrap()
});
static LEGIT_LATIN_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    FancyRegex::new(r"(?<![A-Za-z0-9])[AB][1-9](?![0-9,.])|[AB]面|(?<=[0-9])[a-zA-Z](?![a-zA-Z])").unwrap()
});
static SAMPLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-zA-Z][0-9][0-9,]*").unwrap());

/// Kết quả soát glyph của một trang.
#[derive(Clone, Debug, Default)]
pub struct GlyphAudit {
    pub page: i64,
    pub glued_latin: i64,
    pub latin_in_jp: i64,
    pub jp_chars: i64,
    pub samples: Vec<String>,
    pub threshold: i64,
    /// Chunk thuộc họ font đã biết lỗi mà bảng sửa glyph chưa phủ hết ký tự.
    pub unresolved_glyphs: i64,
}

impl GlyphAudit {
    pub fn suspect(&self) -> bool {
        self.unresolved_glyphs > 0 || (self.glued_latin + self.latin_in_jp) >= self.threshold
    }

    pub fn extractor_tag(&self) -> &'static str {
        if self.suspect() { "odl-text-glyph-suspect" } else { "odl-text" }
    }

    pub fn as_dict(&self) -> Value {
        object([
            ("page", Value::from(self.page)),
            ("suspect", Value::from(self.suspect())),
            ("glued_latin", Value::from(self.glued_latin)),
            ("latin_in_jp", Value::from(self.latin_in_jp)),
            ("jp_chars", Value::from(self.jp_chars)),
            ("samples", Value::from(self.samples.iter().take(10).cloned().collect::<Vec<_>>())),
            ("unresolved_glyphs", Value::from(self.unresolved_glyphs)),
        ])
    }
}

fn suspicious(pattern: &FancyRegex, text: &str) -> usize {
    let legit: Vec<(usize, usize)> = LEGIT_LATIN_RE.find_iter(text).flatten().map(|m| (m.start(), m.end())).collect();
    pattern
        .find_iter(text)
        .flatten()
        .filter(|m| {
            let letter = m.as_str().char_indices().find(|(_, c)| c.is_ascii_alphabetic()).map(|(i, _)| m.start() + i).unwrap();
            !legit.iter().any(|&(start, end)| start <= letter && letter < end)
        })
        .count()
}

/// Soát một trang text. Không sửa dữ liệu — chỉ gắn cờ.
pub fn audit_text(text: &str, page: i64, threshold: i64) -> GlyphAudit {
    GlyphAudit {
        page,
        glued_latin: suspicious(&LATIN_GLUED_RE, text) as i64,
        latin_in_jp: suspicious(&LATIN_IN_JP_RE, text) as i64,
        jp_chars: JP_RE.find_iter(text).count() as i64,
        samples: SAMPLE_RE.find_iter(text).take(10).map(|m| m.as_str().to_string()).collect(),
        threshold,
        unresolved_glyphs: 0,
    }
}

/// Diễn giải token nghi ngờ về dạng người đọc hiểu được (chỉ để hiển thị).
pub fn repair_hint(token: &str) -> String {
    let mut out = token.to_string();
    for (wrong, right) in KNOWN_MISMAPPINGS {
        out = out.replace(wrong, right);
    }
    out
}
