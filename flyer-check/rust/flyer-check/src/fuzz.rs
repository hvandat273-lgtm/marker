//! Điểm fuzzy trùng khít `rapidfuzz` 3.x của Python (`fuzz.ratio`, `partial_ratio`,
//! `token_set_ratio`).
//!
//! Ngưỡng nghiệp vụ (97, 85, …) nằm sát biên, nên mọi phép tính dùng đúng công thức
//! số thực của rapidfuzz: `ratio = (1 − d/L) × 100`, `token_set` dùng `100 − 100·d/L`.
//! `partial_ratio` duyệt mọi cửa sổ có thể tối ưu (đã đối chiếu: bản C++ 3.14 cho cùng kết
//! quả với cách duyệt này cả khi kim dài hơn 64 ký tự). Chuỗi xử lý theo code point.

use std::collections::{BTreeSet, HashSet};

/// `str.isspace()` của Python: gồm cả U+001C…U+001F mà `char::is_whitespace` bỏ qua.
pub fn py_isspace(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{1c}'..='\u{1f}')
}

/// Độ dài chuỗi con chung dài nhất (LCS subsequence) — phép đo gốc của Indel.
fn lcs_len(a: &[char], b: &[char]) -> usize {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let mut prev = vec![0usize; b.len() + 1];
    let mut cur = vec![0usize; b.len() + 1];
    for &ca in a {
        for (j, &cb) in b.iter().enumerate() {
            cur[j + 1] = if ca == cb { prev[j] + 1 } else { cur[j].max(prev[j + 1]) };
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn indel_distance(a: &[char], b: &[char]) -> usize {
    a.len() + b.len() - 2 * lcs_len(a, b)
}

/// `Indel.normalized_similarity` ∈ [0, 1].
fn indel_normalized_similarity(a: &[char], b: &[char]) -> f64 {
    let maximum = a.len() + b.len();
    if maximum == 0 {
        return 1.0;
    }
    let dist = indel_distance(a, b);
    1.0 - dist as f64 / maximum as f64
}

pub fn ratio(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    ratio_chars(&a, &b)
}

fn ratio_chars(a: &[char], b: &[char]) -> f64 {
    indel_normalized_similarity(a, b) * 100.0
}

#[derive(Clone, Copy, Debug)]
struct Alignment {
    score: f64,
    src_start: usize,
    src_end: usize,
    dest_start: usize,
    dest_end: usize,
}

/// Tối ưu toàn cục trên mọi cửa sổ có thể tốt nhất; giả định `s1.len() <= s2.len()`.
fn partial_impl(s1: &[char], s2: &[char], mut cutoff: f64) -> Alignment {
    let set: HashSet<char> = s1.iter().copied().collect();
    let len1 = s1.len();
    let len2 = s2.len();
    let mut res = Alignment { score: 0.0, src_start: 0, src_end: len1, dest_start: 0, dest_end: len1 };
    let consider = |start: usize, end: usize, res: &mut Alignment, cutoff: &mut f64| -> bool {
        let score = indel_normalized_similarity(s1, &s2[start..end]);
        if score >= *cutoff && score > res.score {
            res.score = score;
            *cutoff = score;
            res.dest_start = start;
            res.dest_end = end;
            if score == 1.0 {
                res.score = 100.0;
                return true;
            }
        }
        false
    };
    for i in 1..len1 {
        if !set.contains(&s2[i - 1]) {
            continue;
        }
        if consider(0, i, &mut res, &mut cutoff) {
            return res;
        }
    }
    for i in 0..len2.saturating_sub(len1) {
        if !set.contains(&s2[i + len1 - 1]) {
            continue;
        }
        if consider(i, i + len1, &mut res, &mut cutoff) {
            return res;
        }
    }
    for i in len2.saturating_sub(len1)..len2 {
        if !set.contains(&s2[i]) {
            continue;
        }
        if consider(i, len2, &mut res, &mut cutoff) {
            return res;
        }
    }
    res.score *= 100.0;
    res
}

pub fn partial_ratio(a: &str, b: &str) -> f64 {
    let s1: Vec<char> = a.chars().collect();
    let s2: Vec<char> = b.chars().collect();
    if s1.is_empty() && s2.is_empty() {
        return 100.0;
    }
    if s1.is_empty() || s2.is_empty() {
        return 0.0;
    }
    let (shorter, longer) = if s1.len() <= s2.len() { (&s1, &s2) } else { (&s2, &s1) };
    let mut res = partial_impl(shorter, longer, 0.0);
    if res.score != 100.0 && s1.len() == s2.len() {
        let res2 = partial_impl(longer, shorter, res.score / 100.0);
        if res2.score > res.score {
            res = Alignment {
                score: res2.score,
                src_start: res2.dest_start,
                src_end: res2.dest_end,
                dest_start: res2.src_start,
                dest_end: res2.src_end,
            };
        }
    }
    res.score
}

fn norm_distance(dist: usize, lensum: usize) -> f64 {
    if lensum == 0 {
        100.0
    } else {
        100.0 - 100.0 * dist as f64 / lensum as f64
    }
}

fn split_tokens(s: &str) -> BTreeSet<String> {
    s.split(py_isspace).filter(|t| !t.is_empty()).map(str::to_string).collect()
}

fn joined_len(tokens: &[&String]) -> usize {
    if tokens.is_empty() {
        return 0;
    }
    tokens.iter().map(|t| t.chars().count()).sum::<usize>() + tokens.len() - 1
}

pub fn token_set_ratio(a: &str, b: &str) -> f64 {
    let tokens_a = split_tokens(a);
    let tokens_b = split_tokens(b);
    if tokens_a.is_empty() || tokens_b.is_empty() {
        return 0.0;
    }
    let intersect: Vec<&String> = tokens_a.intersection(&tokens_b).collect();
    // BTreeSet: thứ tự code point như `sorted()` của Python.
    let diff_ab: Vec<&String> = tokens_a.difference(&tokens_b).collect();
    let diff_ba: Vec<&String> = tokens_b.difference(&tokens_a).collect();
    if !intersect.is_empty() && (diff_ab.is_empty() || diff_ba.is_empty()) {
        return 100.0;
    }
    let ab_joined: Vec<char> = diff_ab.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ").chars().collect();
    let ba_joined: Vec<char> = diff_ba.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ").chars().collect();
    let ab_len = ab_joined.len();
    let ba_len = ba_joined.len();
    let sect_len = joined_len(&intersect);
    let has_sect = usize::from(sect_len != 0);
    let sect_ab_len = sect_len + has_sect + ab_len;
    let sect_ba_len = sect_len + has_sect + ba_len;
    let dist = indel_distance(&ab_joined, &ba_joined);
    let result = norm_distance(dist, sect_ab_len + sect_ba_len);
    if sect_len == 0 {
        return result;
    }
    let sect_ab_ratio = norm_distance(has_sect + ab_len, sect_len + sect_ab_len);
    let sect_ba_ratio = norm_distance(has_sect + ba_len, sect_len + sect_ba_len);
    result.max(sect_ab_ratio).max(sect_ba_ratio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documented_examples() {
        assert_eq!(ratio("this is a test", "this is a test!"), 96.55172413793103);
        assert_eq!(partial_ratio("this is a test", "this is a test!"), 100.0);
        assert_eq!(token_set_ratio("fuzzy was a bear", "fuzzy fuzzy was a bear"), 100.0);
        assert_eq!(
            token_set_ratio("fuzzy was a bear but not a dog", "fuzzy was a bear but not a cat"),
            92.3076923076923
        );
    }
}
