//! `--accept-partial-list` (người dùng chốt 2026-11-02, 1107 YO202610291800 20/200 trang): chỉ lỗi `N of M` của đúng file
//! được chấp nhận thôi chặn lần kiểm; lỗi của file khác vẫn giữ. Báo cáo gộp danh sách trang thiếu thành dải.

use flyer_check::list_parser::split_accepted_page_issues;
use flyer_check::report::compact_page_lists;

#[test]
fn only_named_file_issues_are_accepted() {
    let issues = vec![
        "1107号YO202610291800.pdf: thiếu trang [1, 2, 3], số trang trùng=0".to_string(),
        "1107号YO202610231200まとめ.pdf (lượt in of 43): thiếu trang [8], số trang trùng=0".to_string(),
        "1107号YO202610291800.pdf (lượt in of 9): thiếu trang [4], số trang trùng=0".to_string(),
        // Tên dài hơn có cùng tiền tố không được tính là file đã chấp nhận.
        "1107号YO202610291800済.pdf: thiếu trang [5], số trang trùng=0".to_string(),
    ];
    let (kept, accepted) = split_accepted_page_issues(issues.clone(), &["1107号YO202610291800.pdf".to_string()]);
    assert_eq!(accepted, vec![issues[0].clone(), issues[2].clone()]);
    assert_eq!(kept, vec![issues[1].clone(), issues[3].clone()]);

    // Không có file nào được chấp nhận → giữ nguyên mọi lỗi (mặc định không đổi).
    let (kept, accepted) = split_accepted_page_issues(issues.clone(), &[]);
    assert_eq!(kept, issues);
    assert!(accepted.is_empty());
}

#[test]
fn page_lists_are_compacted_to_ranges() {
    assert_eq!(
        compact_page_lists("a.pdf: thiếu trang [1, 2, 3, 5, 7, 8], số trang trùng=0"),
        "a.pdf: thiếu trang [1–3, 5, 7–8], số trang trùng=0"
    );
    assert_eq!(compact_page_lists("thiếu trang [2], x"), "thiếu trang [2], x");
}
