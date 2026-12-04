//! Phạm vi phải đăng (luật S1–S5 trong `PLAN-kiem-to-roi-shusei-list.md`) và chuyển dòng 修正リスト
//! thành `ListRecord` cho reconcile dùng chung.

use flyer_check::models::ListRecord;
use flyer_check::normalize::compact_name;

use crate::parse::ShuseiRow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListEdition {
    Large,
    Small,
}

impl ListEdition {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "大型" | "大型版" | "large" | "L" => Some(Self::Large),
            "小型" | "小型版" | "small" | "S" => Some(Self::Small),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Large => "大型",
            Self::Small => "小型",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    Omote,
    Ura,
}

impl Side {
    /// Giá trị cột 表裏 (1 = 表, 2 = ウラ).
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "1" => Some(Self::Omote),
            "2" => Some(Self::Ura),
            _ => None,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "表" | "omote" | "o" | "1" => Some(Self::Omote),
            "ウラ" | "裏" | "うら" | "ura" | "u" | "2" => Some(Self::Ura),
            _ => None,
        }
    }

    /// Mặt lấy từ tên file tờ rơi: `…_o.pdf` / `…表…` / chữ `omo` = 表, `…_u.pdf` / `…ウラ…`/`…裏…` / chữ `ura` = ウラ.
    pub fn from_file_name(name: &str) -> Option<Self> {
        let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
        let lower = stem.to_lowercase();
        if lower.ends_with("_o") || lower.ends_with("-o") || stem.contains('表') {
            return Some(Self::Omote);
        }
        if lower.ends_with("_u") || lower.ends_with("-u") || stem.contains("ウラ") || stem.contains('裏') {
            return Some(Self::Ura);
        }
        // Tên kiểu mới `42w_B_omo_B3_4c_2026.pdf` / `42w_A_ura_B3_4c_2026.pdf` (người dùng 2026-11-30 trả lời trong chat:
        // 「omo」 = 表). Chỉ nhận cả chữ, tách bằng `_` / `-` / khoảng trắng; có cả hai chữ thì không đoán.
        let words: Vec<&str> = lower.split(|c: char| c == '_' || c == '-' || c.is_whitespace()).collect();
        let omo = words.iter().any(|w| *w == "omo" || *w == "omote");
        let ura = words.iter().any(|w| *w == "ura");
        match (omo, ura) {
            (true, false) => Some(Self::Omote),
            (false, true) => Some(Self::Ura),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Omote => "表",
            Self::Ura => "ウラ",
        }
    }
}

/// Vì sao một dòng không phải đăng ở bản đang kiểm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Phải đăng, ở mặt cho trong `Side`.
    Publish(Side),
    /// 非掲載 = 1 (S1).
    Hikeisai,
    /// Dòng đánh dấu × 削除 (S2).
    Deleted,
    /// Mã kỳ bán 08 (S3).
    Code08,
    /// Ô 販売期間 của bản này trống hoặc gạch chéo (S4).
    NotInEdition,
    /// Phải đăng nhưng 表裏 trống / lạ: không biết mặt.
    UnknownSide,
}

impl Scope {
    pub fn is_publish(self) -> bool {
        matches!(self, Self::Publish(_))
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Publish(_) => "publish",
            Self::Hikeisai => "hikeisai",
            Self::Deleted => "deleted",
            Self::Code08 => "code08",
            Self::NotInEdition => "not_in_edition",
            Self::UnknownSide => "unknown_side",
        }
    }
}

pub fn period_of(row: &ShuseiRow, edition: ListEdition) -> &str {
    match edition {
        ListEdition::Large => &row.period_large,
        ListEdition::Small => &row.period_small,
    }
}

fn side_code_of(row: &ShuseiRow, edition: ListEdition) -> &str {
    match edition {
        ListEdition::Large => &row.side_large,
        ListEdition::Small => &row.side_small,
    }
}

pub fn scope_of(row: &ShuseiRow, edition: ListEdition) -> Scope {
    if row.mark.contains('×') {
        return Scope::Deleted;
    }
    if row.hikeisai {
        return Scope::Hikeisai;
    }
    let period = period_of(row, edition);
    if period.is_empty() || !period.chars().all(|c| c.is_ascii_digit()) {
        return Scope::NotInEdition;
    }
    if period == "08" {
        return Scope::Code08;
    }
    match Side::from_code(side_code_of(row, edition)) {
        Some(side) => Scope::Publish(side),
        None => Scope::UnknownSide,
    }
}

/// Khung giảm giá theo nhóm hàng (S12): giá 0 và tên có 全品 / %引 → không kiểm giá.
pub fn is_category_frame(row: &ShuseiRow) -> bool {
    let name = flyer_check::normalize::nfkc(&row.name);
    row.price_ex.unwrap_or(0) == 0 && (name.contains("全品") || name.contains("%引") || name.contains("割引"))
}

/// Khoá duy nhất của dòng khi đưa vào reconcile: `SIMA-<thứ tự dòng>`.
pub fn record_uid(row: &ShuseiRow) -> String {
    ListRecord::new(row.sima.clone(), row.index as i64, String::new()).uid()
}

/// `ListRecord` cho reconcile: không có cửa hàng, ngày, nhóm giá; giá có thuế lấy phần nguyên
/// (khớp số `321` trong `321.84円`; phần lẻ được kiểm riêng ở `check`).
pub fn to_record(row: &ShuseiRow, source_file: &str, variants: Vec<String>) -> ListRecord {
    let mut record = ListRecord::new(row.sima.clone(), row.index as i64, row.name.clone());
    record.maker_or_origin = row.maker.clone();
    record.unit = row.size.clone();
    if !is_category_frame(row) {
        record.price_ex = row.price_ex;
        record.price_in = row.price_in().map(|v| v.floor() as i64);
    }
    record.variant_names = variants;
    record.dept_code = row.dept.clone();
    record.dept_name = row.dept_name.clone();
    record.dept_sub = row.division_name.clone();
    record.source_file = source_file.to_string();
    record.page_no = row.page;
    record
}

/// Phần tên sau phần đầu chung của các dòng cùng Grouping ID (`果実実感` + `つぶつぶいちごジャム`), hoặc sau
/// từ đầu tách bằng khoảng trắng (`職人の珈琲　無糖` → `無糖`). Chỉ giữ khi còn ≥2 ký tự.
pub fn variant_names(row: &ShuseiRow, group: &[&ShuseiRow]) -> Vec<String> {
    let mut out = Vec::new();
    let mine = compact_name(&row.name);
    if group.len() >= 2 {
        let names: Vec<Vec<char>> = group.iter().map(|r| compact_name(&r.name).chars().collect()).collect();
        let shortest = names.iter().map(Vec::len).min().unwrap_or(0);
        let mut prefix = 0;
        while prefix < shortest && names.iter().all(|n| n[prefix] == names[0][prefix]) {
            prefix += 1;
        }
        let chars: Vec<char> = mine.chars().collect();
        if prefix >= 2 && chars.len() >= prefix + 2 {
            out.push(chars[prefix..].iter().collect());
        }
    }
    let words: Vec<&str> = row.name.split(|c: char| c.is_whitespace()).filter(|w| !w.is_empty()).collect();
    if words.len() >= 2 {
        let tail = compact_name(&words[1..].join(""));
        if tail.chars().count() >= 2 && !out.contains(&tail) {
            out.push(tail);
        }
    }
    out.retain(|v| *v != mine);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str) -> ShuseiRow {
        ShuseiRow { name: name.into(), sima: "0000000001".into(), period_large: "01".into(), side_large: "1".into(), ..Default::default() }
    }

    #[test]
    fn scope_rules() {
        let mut r = row("x");
        assert_eq!(scope_of(&r, ListEdition::Large), Scope::Publish(Side::Omote));
        assert_eq!(scope_of(&r, ListEdition::Small), Scope::NotInEdition);
        r.period_large = "08".into();
        assert_eq!(scope_of(&r, ListEdition::Large), Scope::Code08);
        r.hikeisai = true;
        assert_eq!(scope_of(&r, ListEdition::Large), Scope::Hikeisai);
        r.mark = "×".into();
        assert_eq!(scope_of(&r, ListEdition::Large), Scope::Deleted);
    }

    #[test]
    fn side_from_file_name() {
        assert_eq!(Side::from_file_name("A_38w_A_AA_o.pdf"), Some(Side::Omote));
        assert_eq!(Side::from_file_name("A_38w_A_AA_u.pdf"), Some(Side::Ura));
        assert_eq!(Side::from_file_name("flyer.pdf"), None);
        assert_eq!(Side::from_file_name("42w_B_omo_B3_4c_2026.pdf"), Some(Side::Omote));
        assert_eq!(Side::from_file_name("42w_A_omo_B3_4c_2026【価格差替版】.pdf"), Some(Side::Omote));
        assert_eq!(Side::from_file_name("42w_A_ura_B3_4c_2026.pdf"), Some(Side::Ura));
        assert_eq!(Side::from_file_name("42w_BC_ura_B3_4c_2026.pdf"), Some(Side::Ura));
        assert_eq!(Side::from_file_name("omo_ura.pdf"), None);
        assert_eq!(Side::from_file_name("kuramoto.pdf"), None);
    }

    #[test]
    fn group_variants() {
        let a = row("果実実感つぶつぶいちごジャム");
        let b = row("果実実感つぶつぶブルーベリージャム");
        let c = row("果実実感ざくざくオレンジマーマレード");
        let group = [&a, &b, &c];
        assert_eq!(variant_names(&b, &group), vec!["つぶつぶブルーベリージャム".to_string()]);
        assert_eq!(variant_names(&row("職人の珈琲　無糖"), &[]), vec!["無糖".to_string()]);
    }
}
