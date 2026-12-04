//! PLAN 4.4 — chọn ngôn ngữ báo cáo ja/vi (bản Rust của `language.py`).

use serde_json::Value;

use crate::pyvalue::object;

const VI_CHARS: &str = "ăâđêôơưàáảãạằắẳẵặầấẩẫậèéẻẽẹềếểễệìíỉĩịòóỏõọồốổỗộờớởỡợùúủũụừứửữựỳýỷỹỵ";
const MARGIN: i64 = 3;

#[derive(Clone, Debug)]
pub struct LanguageDecision {
    pub requested: String,
    pub detected: String,
    pub resolved: Option<String>,
}

impl LanguageDecision {
    pub fn needs_user_choice(&self) -> bool {
        self.resolved.is_none()
    }

    pub fn as_dict(&self) -> Value {
        object([
            ("requested_language", Value::from(self.requested.clone())),
            ("detected_language", Value::from(self.detected.clone())),
            ("resolved_language", self.resolved.clone().map(Value::from).unwrap_or(Value::Null)),
        ])
    }
}

pub fn detect_language(prompt: &str) -> String {
    let jp = prompt.chars().filter(|c| matches!(*c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}')).count() as i64;
    let vi = prompt
        .chars()
        .filter(|c| c.to_lowercase().any(|lower| VI_CHARS.contains(lower)))
        .count() as i64;
    if jp - vi >= MARGIN {
        "ja".into()
    } else if vi - jp >= MARGIN {
        "vi".into()
    } else if jp > 0 || vi > 0 {
        "mixed".into()
    } else {
        "unknown".into()
    }
}

/// 1) người dùng chỉ định thắng · 2) auto theo prompt · 3) trộn/không rõ → hỏi.
pub fn resolve_language(prompt: &str, requested: &str, tenant_default: Option<&str>) -> LanguageDecision {
    let detected = detect_language(prompt);
    if requested == "ja" || requested == "vi" {
        return LanguageDecision { requested: requested.into(), detected, resolved: Some(requested.into()) };
    }
    if detected == "ja" || detected == "vi" {
        let resolved = detected.clone();
        return LanguageDecision { requested: requested.into(), detected, resolved: Some(resolved) };
    }
    LanguageDecision { requested: requested.into(), detected, resolved: tenant_default.map(str::to_string) }
}
