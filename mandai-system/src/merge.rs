//! Gộp nhiều 修正リスト của cùng một tờ rơi (người dùng 2026-11-17): tờ rơi `A_36w_AB_…` dùng chung cho List
//! 36W-A (10/27～10/29, 折込-前) và 36W-B (10/30～10/31, 折込-後). Mỗi dòng của mỗi List là một yêu cầu riêng;
//! chỉ gộp khi cùng một mã ở hai List là **cùng một yêu cầu** (cùng phạm vi / mặt, cùng giá) → một dòng, nhãn `A+B`.
//!
//! - Mã có ở List này là dòng phải đăng, ở List kia là dòng không đăng (非掲載 / 削除 / ngoài bản) → bỏ dòng không đăng,
//!   vì ô trên tờ rơi đã là của List phải đăng (không báo S9 "trùng tên dòng không đăng" cho chính nó).
//! - Cùng mã, khác giá hoặc khác mặt → giữ cả hai dòng: tờ rơi phải có cả hai.
//! - Grouping ID chỉ có nghĩa trong một List: nhóm theo (List, Grouping ID) ở `check::groups`.
//! - Các List phải cùng 折込; không cùng → đầu vào sai.

use crate::parse::{ListSource, ShuseiList, ShuseiRow};
use crate::scope::{ListEdition, Scope, is_category_frame, scope_of};

#[derive(Debug, Default, Clone)]
pub struct MergeStats {
    /// Dòng cùng mã, cùng phạm vi, cùng giá ở List sau → gộp vào dòng của List trước (nhãn `A+B`).
    pub merged_same: usize,
    /// Dòng không đăng bị bỏ vì List khác có cùng mã là dòng phải đăng.
    pub dropped_non_publish: usize,
    /// Mã có ở nhiều List nhưng khác giá / khác mặt → giữ riêng.
    pub kept_different: usize,
}

impl MergeStats {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "merged_same": self.merged_same, "dropped_non_publish": self.dropped_non_publish, "kept_different": self.kept_different })
    }
}

/// Nhãn của một List: chữ sau `W-` trong tuần (`36W-A` → `A`), không thì `_A_` trong tên file, không thì số thứ tự.
pub fn list_tag(week: &str, file: &str, index: usize) -> String {
    if let Some((_, tail)) = week.rsplit_once('-') {
        let t = tail.trim();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric()) {
            return t.to_string();
        }
    }
    let upper: Vec<&str> = file.split(['_', '.', '-']).collect();
    for part in upper.iter().skip(1) {
        if part.len() == 1 && part.chars().all(|c| c.is_ascii_uppercase()) {
            return part.to_string();
        }
    }
    (index + 1).to_string()
}

fn same_requirement(a: &ShuseiRow, b: &ShuseiRow, edition: ListEdition) -> bool {
    scope_of(a, edition) == scope_of(b, edition)
        && a.price_ex == b.price_ex
        && a.price_in_raw == b.price_in_raw
        && is_category_frame(a) == is_category_frame(b)
}

fn add_tag(row: &mut ShuseiRow, tag: &str) {
    if !row.list_tag.split('+').any(|t| t == tag) {
        row.list_tag = format!("{}+{tag}", row.list_tag);
    }
}

/// Dòng phải đăng `row` có cùng mã là dòng không đăng ở List `tag` (lý do `scope`): mỗi List ghi một lần.
fn note_split(row: &mut ShuseiRow, tag: &str, scope: Scope) {
    if !row.split.iter().any(|(t, _)| t == tag) {
        row.split.push((tag.to_string(), scope));
    }
}

/// Một List thì trả nguyên (đã có `sources` và nhãn dòng từ `parse_list`). Nhiều List → một List gộp.
pub fn merge(lists: Vec<ShuseiList>, edition: ListEdition) -> Result<(ShuseiList, MergeStats), String> {
    let mut stats = MergeStats::default();
    if lists.len() <= 1 {
        let list = lists.into_iter().next().ok_or("thiếu 修正リスト")?;
        return Ok((list, stats));
    }
    let orikomi: Vec<&str> = lists.iter().map(|l| l.header.orikomi.as_str()).filter(|o| !o.is_empty()).collect();
    if orikomi.windows(2).any(|w| w[0] != w[1]) {
        let names: Vec<String> = lists.iter().map(|l| format!("{} (折込 {})", l.source_file, l.header.orikomi)).collect();
        return Err(format!("các 修正リスト không cùng 折込: {}", names.join(", ")));
    }
    for (i, a) in lists.iter().enumerate() {
        for b in &lists[i + 1..] {
            if a.sha256 == b.sha256 {
                return Err(format!("{} và {} là cùng một file 修正リスト", a.source_file, b.source_file));
            }
        }
    }
    let tags: Vec<String> = lists.iter().map(|l| l.sources.first().map(|s| s.tag.clone()).unwrap_or_default()).collect();
    for (i, t) in tags.iter().enumerate() {
        if tags[..i].contains(t) {
            return Err(format!("hai 修正リスト cùng nhãn {t} ({}): đưa nhầm cùng một bản?", lists[i].source_file));
        }
    }

    let mut out = ShuseiList { header: lists[0].header.clone(), ..Default::default() };
    let mut rows: Vec<ShuseiRow> = Vec::new();
    for list in &lists {
        for row in &list.rows {
            let earlier: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].sima == row.sima && !row.sima.is_empty()).collect();
            if earlier.is_empty() {
                rows.push(row.clone());
                continue;
            }
            if let Some(&i) = earlier.iter().find(|&&i| same_requirement(&rows[i], row, edition)) {
                add_tag(&mut rows[i], &row.list_tag);
                stats.merged_same += 1;
                continue;
            }
            let publishes = |r: &ShuseiRow| matches!(scope_of(r, edition), Scope::Publish(_));
            if !publishes(row) && earlier.iter().any(|&i| publishes(&rows[i])) {
                // Ghi ở dòng phải đăng của List khác: List này có cùng mã là dòng không đăng.
                let scope = scope_of(row, edition);
                for &i in &earlier {
                    if publishes(&rows[i]) && !rows[i].list_tag.split('+').any(|t| t == row.list_tag) {
                        note_split(&mut rows[i], &row.list_tag, scope);
                    }
                }
                stats.dropped_non_publish += 1;
                continue;
            }
            // List sau phải đăng, List trước chỉ có dòng không đăng → bỏ dòng không đăng của List trước.
            let mut split: Vec<(String, Scope)> = Vec::new();
            if publishes(row) {
                let before = rows.len();
                let drop: Vec<usize> = earlier.iter().copied().filter(|&i| !publishes(&rows[i]) && rows[i].list_tag != row.list_tag).collect();
                for i in drop.into_iter().rev() {
                    let gone = rows.remove(i);
                    split.insert(0, (gone.list_tag.clone(), scope_of(&gone, edition)));
                }
                stats.dropped_non_publish += before - rows.len();
            }
            // Chỉ đếm khi sau khi bỏ dòng không đăng vẫn còn dòng cùng mã và có dòng phải đăng (hai dòng không đăng
            // khác giá thì không có gì để kiểm; List sau thay dòng không đăng của List trước thì chỉ còn một dòng).
            let still: Vec<&ShuseiRow> = rows.iter().filter(|r| r.sima == row.sima).collect();
            if !still.is_empty() && (publishes(row) || still.iter().any(|r| publishes(r))) {
                stats.kept_different += 1;
            }
            let mut row = row.clone();
            for (tag, scope) in split {
                note_split(&mut row, &tag, scope);
            }
            rows.push(row);
        }
    }
    for (i, row) in rows.iter_mut().enumerate() {
        row.index = i;
    }
    out.rows = rows;
    out.sources = lists.iter().flat_map(|l| l.sources.clone()).collect::<Vec<ListSource>>();
    out.source_file = out.sources.iter().map(|s| s.file.as_str()).collect::<Vec<_>>().join(" + ");
    out.sha256 = out.sources.iter().map(|s| s.sha256.as_str()).collect::<Vec<_>>().join("+");
    out.pages = lists.iter().map(|l| l.pages).sum();
    out.warnings = lists.iter().flat_map(|l| l.warnings.iter().map(move |w| format!("[{}] {w}", l.source_file))).collect();
    // Đầu List gộp: tuần `36W-A+B`, kỳ từ ngày sớm nhất tới muộn nhất, tiêu đề nối bằng ` / `.
    let h = &mut out.header;
    let weeks: Vec<&str> = lists.iter().map(|l| l.header.week.as_str()).filter(|w| !w.is_empty()).collect();
    if let Some(first) = weeks.first() {
        let base = first.rsplit_once('-').map(|(b, _)| b).unwrap_or(first);
        h.week = format!("{base}-{}", tags.join("+"));
    }
    h.list_title = lists.iter().map(|l| l.header.list_title.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" / ");
    h.title = lists.iter().map(|l| l.header.title.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" / ");
    h.period_start = lists.iter().map(|l| l.header.period_start.clone()).filter(|p| !p.is_empty()).min().unwrap_or_default();
    h.period_end = lists.iter().map(|l| l.header.period_end.clone()).filter(|p| !p.is_empty()).max().unwrap_or_default();
    if lists.iter().any(|l| l.header.sp_now != h.sp_now) {
        h.sp_now = None;
    }
    if lists.iter().any(|l| l.header.sp_compare != h.sp_compare) {
        h.sp_compare = None;
    }
    Ok((out, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::ShuseiHeader;

    fn row(sima: &str, price: i64, side: &str, hikeisai: bool) -> ShuseiRow {
        ShuseiRow {
            sima: sima.into(),
            name: format!("商品{sima}"),
            price_ex: Some(price),
            price_in_raw: format!("{:.2}", price as f64 * 1.08),
            period_large: "01".into(),
            side_large: side.into(),
            hikeisai,
            ..Default::default()
        }
    }

    fn list(tag: &str, file: &str, rows: Vec<ShuseiRow>) -> ShuseiList {
        let header = ShuseiHeader { week: format!("36W-{tag}"), orikomi: "1027".into(), period_start: "2026/10/27".into(), period_end: "2026/10/29".into(), ..Default::default() };
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(i, mut r)| {
                r.index = i;
                r.list_tag = tag.into();
                r.source_file = file.into();
                r
            })
            .collect();
        ShuseiList {
            source_file: file.into(),
            sha256: format!("sha-{tag}"),
            pages: 1,
            sources: vec![ListSource { tag: tag.into(), file: file.into(), sha256: format!("sha-{tag}"), pages: 1, header: header.clone(), rows: 0, chain: Vec::new() }],
            header,
            rows,
            ..Default::default()
        }
    }

    #[test]
    fn tag_from_week_or_file() {
        assert_eq!(list_tag("36W-A", "x.pdf", 0), "A");
        assert_eq!(list_tag("36W", "36w_B_ラフリスト_1006.pdf", 0), "B");
        assert_eq!(list_tag("", "list.pdf", 1), "2");
    }

    #[test]
    fn merge_rules() {
        let a = list("A", "36w_A.pdf", vec![row("1", 98, "1", false), row("2", 158, "2", false), row("3", 428, "2", false), row("4", 298, "2", true)]);
        let b = list("B", "36w_B.pdf", vec![row("1", 98, "1", false), row("2", 158, "2", true), row("3", 398, "2", false), row("4", 298, "2", false), row("5", 128, "2", false)]);
        let (m, stats) = merge(vec![a, b], ListEdition::Large).unwrap();
        // 1: cùng yêu cầu → một dòng A+B. 2: B không đăng → bỏ. 3: khác giá → giữ hai. 4: A không đăng, B đăng → giữ B.
        let summary: Vec<(String, String)> = m.rows.iter().map(|r| (r.sima.clone(), r.list_tag.clone())).collect();
        assert_eq!(summary, vec![("1".into(), "A+B".into()), ("2".into(), "A".into()), ("3".into(), "A".into()), ("3".into(), "B".into()), ("4".into(), "B".into()), ("5".into(), "B".into())]);
        // kept_different: chỉ mã 3 (hai dòng phải đăng khác giá); mã 4 là B thay dòng không đăng của A.
        assert_eq!((stats.merged_same, stats.dropped_non_publish, stats.kept_different), (1, 2, 1));
        // Mã 2 (A đăng, B 非掲載) và mã 4 (A 非掲載, B đăng): dòng còn lại ghi List kia là dòng không đăng; dòng khác không ghi.
        let split: Vec<(String, Vec<(String, Scope)>)> = m.rows.iter().filter(|r| !r.split.is_empty()).map(|r| (r.sima.clone(), r.split.clone())).collect();
        assert_eq!(split, vec![("2".into(), vec![("B".into(), Scope::Hikeisai)]), ("4".into(), vec![("A".into(), Scope::Hikeisai)])]);
        assert_eq!(m.rows.iter().map(|r| r.index).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(m.header.week, "36W-A+B");
        assert_eq!(m.source_file, "36w_A.pdf + 36w_B.pdf");
        assert_eq!(m.sources.len(), 2);
    }

    #[test]
    fn reject_different_orikomi_or_same_file() {
        let a = list("A", "a.pdf", vec![]);
        let mut b = list("B", "b.pdf", vec![]);
        b.header.orikomi = "1101".into();
        assert!(merge(vec![a.clone(), b], ListEdition::Large).is_err());
        let mut c = list("B", "c.pdf", vec![]);
        c.sha256 = a.sha256.clone();
        assert!(merge(vec![a, c], ListEdition::Large).is_err());
    }
}
