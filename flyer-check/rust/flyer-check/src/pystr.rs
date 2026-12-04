//! Phép chuỗi theo đúng ngữ nghĩa `str`/`re` của Python.
//!
//! Nghiệp vụ so tên chạy trên các phép chuẩn hoá của Python (`\w`, `str.split()`,
//! `str.strip()`, `isdigit`…). Lớp ký tự của Rust khác ở vài chỗ quan trọng: `\w`
//! của Python gồm chữ số dạng số khác (`①`, `½`) nhưng KHÔNG gồm dấu kết hợp; `\s`
//! và `isspace` của Python gồm U+001C…U+001F. Các hàm dưới đây tái tạo đúng các
//! khác biệt đó theo General Category của Unicode.

use unicode_general_category::{get_general_category, GeneralCategory as Gc};

pub use crate::fuzz::py_isspace as isspace;

/// `str.isalpha()` cho một ký tự: nhóm L*.
pub fn isalpha(ch: char) -> bool {
    matches!(
        get_general_category(ch),
        Gc::UppercaseLetter | Gc::LowercaseLetter | Gc::TitlecaseLetter | Gc::ModifierLetter | Gc::OtherLetter
    )
}

/// `str.isnumeric()` cho một ký tự: Nd, Nl, No (và chữ số CJK dạng Lo đã thuộc isalpha).
pub fn isnumeric(ch: char) -> bool {
    matches!(get_general_category(ch), Gc::DecimalNumber | Gc::LetterNumber | Gc::OtherNumber)
}

/// `str.isdecimal()`: Nd.
pub fn isdecimal(ch: char) -> bool {
    get_general_category(ch) == Gc::DecimalNumber
}

/// `str.isdigit()` cho một ký tự: Nd và chữ số có Numeric_Type=Digit (①, ¹…).
pub fn isdigit(ch: char) -> bool {
    if isdecimal(ch) {
        return true;
    }
    matches!(ch,
        '\u{00B2}' | '\u{00B3}' | '\u{00B9}'
        | '\u{2070}' | '\u{2074}'..='\u{2079}' | '\u{2080}'..='\u{2089}'
        | '\u{2460}'..='\u{2468}' | '\u{2474}'..='\u{247C}' | '\u{2488}'..='\u{2490}'
        | '\u{24EA}' | '\u{24F5}'..='\u{24FD}' | '\u{24FF}'
        | '\u{2776}'..='\u{277E}' | '\u{2780}'..='\u{2788}' | '\u{278A}'..='\u{2792}'
        | '\u{1369}'..='\u{1371}' | '\u{19DA}'
        | '\u{1F100}'..='\u{1F10A}')
}

/// `str.isalnum()` / lớp `\w` (trừ `_`) của `re` Python.
pub fn isalnum(ch: char) -> bool {
    isalpha(ch) || isnumeric(ch)
}

/// Ký tự thuộc `\w` của `re` Python.
pub fn is_word(ch: char) -> bool {
    ch == '_' || isalnum(ch)
}

/// `str.isdigit()` cho cả chuỗi (rỗng → False).
pub fn str_isdigit(text: &str) -> bool {
    !text.is_empty() && text.chars().all(isdigit)
}

/// `str.strip()`.
pub fn strip(text: &str) -> &str {
    text.trim_matches(isspace)
}

pub fn lstrip(text: &str) -> &str {
    text.trim_start_matches(isspace)
}

pub fn rstrip(text: &str) -> &str {
    text.trim_end_matches(isspace)
}

/// `str.split()` không tham số.
pub fn split_whitespace(text: &str) -> Vec<&str> {
    text.split(isspace).filter(|part| !part.is_empty()).collect()
}

/// `str.splitlines()` (giữ ngữ nghĩa các dấu xuống dòng của Python).
pub fn splitlines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes: Vec<(usize, char)> = text.char_indices().collect();
    let mut index = 0;
    while index < bytes.len() {
        let (pos, ch) = bytes[index];
        let is_break = matches!(
            ch,
            '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{1C}' | '\u{1D}' | '\u{1E}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        );
        if is_break {
            out.push(&text[start..pos]);
            let mut next = pos + ch.len_utf8();
            if ch == '\r' && index + 1 < bytes.len() && bytes[index + 1].1 == '\n' {
                next += 1;
                index += 1;
            }
            start = next;
        }
        index += 1;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// `str.lower()` (Unicode đầy đủ, kể cả sigma cuối từ như Python).
pub fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// `str.casefold()` cho các chuỗi nghiệp vụ (đơn vị, bí danh): lowercase + các
/// ánh xạ mở rộng thường gặp. Đủ cho đơn vị Latin/Nhật; không dùng cho văn bản tự do.
pub fn casefold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'ß' => out.push_str("ss"),
            'ſ' => out.push('s'),
            'ς' => out.push('σ'),
            _ => out.extend(ch.to_lowercase()),
        }
    }
    out
}

/// Số ký tự (code point) như `len(str)`.
pub fn len(text: &str) -> usize {
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_word_class() {
        assert!(is_word('①'));
        assert!(is_word('_'));
        assert!(is_word('ー'));
        assert!(!is_word('\u{3099}')); // dấu kết hợp: không thuộc \w của Python
        assert!(!is_word('・'));
    }

    #[test]
    fn python_split_and_strip() {
        assert_eq!(split_whitespace("a\u{3000}b  c\u{1c}d"), vec!["a", "b", "c", "d"]);
        assert_eq!(strip("\u{3000} x \n"), "x");
        assert_eq!(splitlines("a\r\nb\nc\n"), vec!["a", "b", "c"]);
        assert_eq!(splitlines("a\n\nb"), vec!["a", "", "b"]);
    }
}
