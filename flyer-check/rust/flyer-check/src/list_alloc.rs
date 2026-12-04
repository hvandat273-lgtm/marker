//! 掲載商品リスト — lệnh `list-alloc`, bản 2 「差分リスト（DPT分類付き）」 (người dùng chốt 2026-11-02 theo file mẫu
//! `1107号_差分リスト_DPT分類付き 1.xlsx` của khách; hợp đồng `tmp\list_alloc_impl\diff_v2\CONTRACT-v2.md`).
//!
//! Bảng chung cho cả 号 (差分リスト): mỗi mã có trong các List được dùng hiện đúng MỘT dòng — 追加 (số đầu tiên của mã
//! là 枝番 00), 変更 (số đầu tiên ≥ 01) hoặc 削除 (lưới cửa hàng của số mới nhất xám hết) — trong mục ngày của số mới
//! nhất (mỗi giá trị 日替 một mục: 1日目, 1,2日目, 3,4日目…; trống = 通し), rồi mục 削除 và mục 「枝番のみ更新」 (変更 mà
//! mọi số đều có dấu ×印 lớn = 内容変更なし, chỉ đổi 枝番). 変更内容 ghi theo ô 「変更 内容」 in trên List + 枝番 của từng
//! số (`change_text`). Thêm cột DPT / 分類 và bảng đếm theo DPT (`DptSummary`). Ghi `result.json` (schema 2, màn hình
//! web-ui) và file Excel (`alloc_xlsx.rs`); màn hình và Excel dùng đúng các chuỗi trong `result.json`.
//!
//! Bên cạnh bảng chung giữ lại 3 bản 日常版 / 郊外小型版 / 毎日来店型版 như bản 1 (người dùng 2026-11-02: 「giữ lại check
//! 【日常版（IY3店舗含む）】,【郊外小型版】,【毎日来店型版】 như cũ」; `CONTRACT-v2b-editions.md`, `editions`): cùng dòng như
//! bảng chung nhưng chỉ mã có cửa hàng của bản còn bán (`belongs`), 金額 là giá của nhóm cửa hàng của bản (`price_for`)
//! và 変更内容 thêm 「実施店」 của bản (`store_change_text`).
//!
//! Nguyên tắc (người dùng chốt 2026-10-26): chức năng này KHÔNG dùng luật của hệ thống kiểm tờ rơi, chỉ dùng lại phần
//! đọc PDF List. List được đọc thô (R26, `models::set_raw_list_reading`): giữ các cửa hàng đã xoá; hàng 酒 513 vẫn tô xám
//! 203. Ô 「変更 内容」, ô giá (売価) và 「前回出力枝番」 đọc từ chữ trích của trang (`ListRecord.raw_text`) ngay ở đây,
//! không sửa bộ đọc: đổi bộ đọc làm hệ thống kiểm phải đọc lại mọi List đã lưu.
//!
//! Mặc định chỉ tính trên file đính kèm (người dùng chốt 2026-10-27: 「chỉ lấy kết quả của file đã add vào」). Bật
//! `--list-db` (người dùng 2026-11-02, nút trong ô chat): gộp thêm List đã lưu của kỳ như hệ thống kiểm cũ
//! (`list_db.rs`), tính xong thì lưu các file đính kèm được dùng vào kho — kho RIÊNG của trang này (`--store-dir` do
//! server truyền), không bao giờ là kho của hệ thống kiểm.
//!
//! Đầu vào Excel (người dùng 2026-11-02: 「thay đổi file đầu vào, sẽ sử dụng file excel…」, `CONTRACT-v3-excel.md`): nhận
//! cả List Excel (`.xlsx`, bộ đọc `list_xlsx.rs`) lẫn List PDF, một lượt có thể trộn; PDF tính như trước. Mỗi file Excel
//! là bản chụp cả List của 実施店パターン; sau khi gộp mọi file của lượt, chỉ giữ dòng Excel đổi trong lần xuất của file
//! (`list_xlsx::keep_changed`) — mỗi dòng còn lại ≡ một trang của một lượt in PDF, mọi luật ở đây áp như cũ. Riêng bản
//! ghi Excel: 変更内容 theo màu ô (`list_xlsx::change_desc`), 金額 = 売価 + giá 差替 như Excel ghi (`list_xlsx::price`),
//! 「リスト」 ghi 「{file}・{dòng}行」, lượt in theo 作成日時 của file. Bảng DPT (`DPT_CLASSES`) cho 分類 / 部門 của mã
//! DPT (Excel chỉ ghi mã; bản ghi PDF thiếu 分類 / 部門 cũng lấy từ bảng).
//!
//! Chỉ dùng Excel, bỏ mọi thứ theo 号 (người dùng 2026-11-02: 「file excel k có kì nên bỏ chức năng lưu kì, tắt chức năng
//! đọc theo kì và file pdf đầu vào. chỉ dùng file excel」, `CONTRACT-v4-excel-only.md` §A): `--issue` không bắt buộc. Không
//! có `--issue` thì không kiểm file thuộc 号; ngày 1 của 日替 = ngày 日替 sớm nhất của các file Excel (`list_xlsx::set_days`),
//! 号 nội bộ = `MMDD` của ngày đó (chỉ ghi `result.json.issue`). Tiêu đề / tên sheet / ô G2 / tên file đặt theo
//! セール指定コード của file Excel (`３６土`, `Meta::label`) thay cho 号; một lượt chỉ một mã. List PDF / List đã lưu vẫn chạy
//! được từ dòng lệnh như trước (cần `--issue`).
//!
//! So trực tiếp các file Excel (người dùng 2026-11-02 hỏi 「tại sao lại ít sản phẩm hơn so với file excel đầu vào」 rồi dán
//! bản thiết kế phía Nhật: 「mỗi file Excel là bản đầy đủ; so 2 file cũ/mới theo từng cột」, `CONTRACT-v5-excel-compare.md`):
//! file Excel của lượt gom theo 実施店パターン (`compare_groups`); nhóm ≥ 2 file (bỏ file trùng 作成日時, `same_created`) không
//! dùng màu ô nữa mà so GIÁ TRỊ ô giữa các file theo 作成日時 (`compare_codes`: 追加 / 削除 / 変更 / 枝番のみ, 変更内容
//! 「枝番 01→03：金額 198円→178円／…」); nhóm 1 file giữ đúng cách màu ô ở trên (`keep_changed`). Hai cách cùng ra `Code`
//! (`Code::History` / `Code::Compared`) rồi lập bảng chung, 3 bản và dữ liệu Claude review như nhau.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDateTime};
use regex::Regex;
use serde_json::Value;

use crate::hashing::sha256_file;
use crate::list_db::{print_key, Expansion, ListDb, SaveOutcome};
use crate::list_xlsx::{self, is_excel, is_xlsx_name, Item, SheetCells};
use crate::models::{file_name, ListRecord};
use crate::normalize::nfkc;
use crate::pyfmt::{format_g, thousands};
use crate::pyjson::dumps_indent;
use crate::pytime::PyDateTime;
use crate::pyvalue::object;
use crate::snapshots::SnapshotStore;
use crate::store_editions::StoreEditions;

pub const SCHEMA: i64 = 2;
/// `format` của result.json schema 2 (màn hình phân biệt với kết quả chia 3 bản cũ).
pub const FORMAT: &str = "diff";
/// `format` của 「リスト分析」 (người dùng 2026-11-06): một file Excel, liệt kê mọi mã của file theo 3 bản / mục ngày như
/// 差分リスト nhưng không so sánh hai file.
pub const FORMAT_ANALYSIS: &str = "analysis";
/// Tên báo cáo リスト分析 (tiêu đề / tên file / tên sheet) thay 「差分リスト」.
pub const ANALYSIS_NAME: &str = "リスト分析";
const DIFF_NAME: &str = "差分リスト";
/// Loại dòng của リスト分析 = 状態 của số mới nhất trong file: 追加 / 変更 như trên, 「なし」 (file ghi không đổi); dòng
/// 対象外 của file → 「削除」 (mục 削除; người dùng 2026-11-06 đổi tên 対象外 → 削除 trong báo cáo).
pub const KIND_NONE: &str = list_xlsx::STATE_NONE;
/// Loại 「対象外」 của kết quả リスト分析 trước 2026-11-06 (đọc lại result.json cũ như 削除).
const KIND_EXCLUDED: &str = list_xlsx::STATE_EXCLUDED;
pub const KIND_ADDED: &str = "追加";
pub const KIND_CHANGED: &str = "変更";
pub const KIND_DELETED: &str = "削除";
/// Khoá đếm của mục 枝番のみ更新 (`counts`, `dpt_summary`, cột của sheet DPT分類まとめ).
pub const BRANCH_ONLY: &str = "枝番のみ";
/// Tên mục của dòng 変更 chỉ đổi 枝番 (chỉ để tham khảo, dòng không tô màu): mọi số đều 対象外 / ×印, hoặc so trực tiếp
/// các file Excel không thấy trường nào khác. Bỏ 「×印・」 vì app chỉ còn Excel (CONTRACT-v5 §4); result.json chỉ ghi khoá
/// `branch_only` nên kết quả cũ vẫn đọc được.
pub const BRANCH_ONLY_SECTION: &str = "枝番のみ更新（内容変更なし／参考）";
/// `result.json.mode`: có nhóm file Excel so trực tiếp (CONTRACT-v5 §5) hay chỉ theo màu ô / trang PDF.
pub const MODE_COMPARE: &str = "compare";
pub const MODE_COLOR: &str = "color";
pub const MODE_ANALYSIS: &str = "analysis";
/// リスト分析 chỉ nhận đúng một file Excel.
const ANALYSIS_ONE_FILE: &str = "リスト分析 chỉ nhận đúng 1 file List Excel (.xlsx)";
/// Mô tả của số Excel tô 対象外データ (CONTRACT-v3 §2.1, v5 §4).
const EXCLUDED_DATA: &str = "対象外データ";
pub const TOTAL: &str = "合計";
pub const THROUGH: &str = "通し";
pub const RESULT_JSON: &str = "result.json";
/// Dữ liệu chương trình đọc từ List cho Claude review (`review_input_value`), ghi cạnh result.json.
pub const REVIEW_INPUT_JSON: &str = "review-input.json";

/// 3 bản xuất (R1, giữ lại ở v2b) theo thứ tự: (khoá, tiêu đề, tên sheet) — đúng file mẫu cũ của khách.
pub const PATTERNS: [(&str, &str, &str); 3] = [
    ("日常版", "【日常版（IY3店舗含む）】", "出力_日常版"),
    ("郊外小型版", "【郊外小型版】", "出力_郊外小型版"),
    ("毎日来店型版", "【毎日来店型版】", "出力_毎日来店型版"),
];
/// Bản trong `store-editions.json` ứng với từng bản xuất (R2), cùng thứ tự `PATTERNS`.
const TABLE_EDITIONS: [&str; 3] = ["日常型版", "郊外小型版", "毎日来店型版"];
/// 日常版 gồm thêm 3 cửa hàng IY (R1/R2): lấy từ `store_limits.IY3` của bảng; bảng không có mục này thì dùng đúng
/// 3 mã R2 ghi (505 洋光台, 508 桂台, 588 新田).
const IY3_KEY: &str = "IY3";
const IY3_FALLBACK: [&str; 3] = ["505", "508", "588"];

/// Một bản xuất và các cửa hàng của bản (R2).
#[derive(Clone, Debug)]
pub struct Pattern {
    pub key: String,
    pub title: String,
    pub sheet: String,
    pub stores: BTreeSet<String>,
    /// Tên cửa hàng (mã → tên) cho 変更内容 「実施店」; thiếu tên thì chỉ ghi mã.
    pub names: BTreeMap<String, String>,
}

/// Dựng 3 bản từ bảng cửa hàng: 日常版 = 日常型版 ∪ IY3; 郊外小型版; 毎日来店型版.
pub fn patterns_from(table: &StoreEditions) -> Result<Vec<Pattern>, String> {
    let mut out = Vec::new();
    for ((key, title, sheet), edition) in PATTERNS.iter().zip(TABLE_EDITIONS) {
        let Some((_, codes)) = table.editions.iter().find(|(name, _)| name == edition) else {
            return Err(format!("list-alloc-stores.json không có bản {edition}"));
        };
        let mut stores: BTreeSet<String> = codes.iter().cloned().collect();
        let mut names = BTreeMap::new();
        if edition == TABLE_EDITIONS[0] {
            match table.limits.iter().find(|(name, _)| name == IY3_KEY) {
                Some((_, iy)) => {
                    stores.extend(iy.iter().map(|(code, _)| code.clone()));
                    names.extend(iy.iter().filter(|(_, name)| !name.is_empty()).map(|(code, name)| (code.clone(), name.clone())));
                }
                None => stores.extend(IY3_FALLBACK.iter().map(|code| code.to_string())),
            }
        }
        out.push(Pattern { key: key.to_string(), title: title.to_string(), sheet: sheet.to_string(), stores, names });
    }
    Ok(out)
}

/// Tên cửa hàng theo mã từ `list-alloc-stores.json` (`editions.*.stores` + `store_limits.*.stores`). Đọc riêng ở đây vì
/// `StoreEditions` (dùng chung với hệ thống kiểm tờ rơi) chỉ giữ mã; không đọc được thì rỗng (変更内容 chỉ ghi mã).
pub fn store_names() -> BTreeMap<String, String> {
    crate::store_editions::list_alloc_stores_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|root| store_names_in(&root))
        .unwrap_or_default()
}

/// Tên cửa hàng của một bảng `store-editions.json` đã đọc (mã gặp lần đầu giữ tên đầu tiên).
fn store_names_in(root: &Value) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for group in ["editions", "store_limits"] {
        for body in root.get(group).and_then(Value::as_object).into_iter().flat_map(|o| o.values()) {
            for (code, name) in body.get("stores").and_then(Value::as_object).into_iter().flatten() {
                if let Some(name) = name.as_str().filter(|n| !n.is_empty()) {
                    names.entry(code.clone()).or_insert_with(|| name.to_string());
                }
            }
        }
    }
    names
}

/// Thêm tên cửa hàng (`store_names`) cho các cửa hàng của bản chưa có tên.
fn name_stores(patterns: &mut [Pattern], names: &BTreeMap<String, String>) {
    for pattern in patterns {
        for code in &pattern.stores {
            if let Some(name) = names.get(code) {
                pattern.names.entry(code.clone()).or_insert_with(|| name.clone());
            }
        }
    }
}

/// Một dòng của bảng (mục ngày, 削除 hoặc 枝番のみ更新), các cột như file mẫu (CONTRACT-v2 §2.3).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// リスト番号 của số mới nhất (`0386-01`).
    pub no: String,
    /// Khoá của mã trong review-input.json: 「<リスト番号>｜<リスト（ファイル・ページ）của số mới nhất>」.
    pub key: String,
    pub kind: &'static str,
    /// DPT (`553`), 分類 (`鶏肉`) và 部門 (`精肉部`, không hiện ở sheet 1, dùng cho DPT分類まとめ) của số mới nhất.
    pub dpt: String,
    pub cls: String,
    pub dept: String,
    /// 部門テーマ và メーカー／ブランド／産地 của số mới nhất (người dùng 2026-11-09: hiện ở cả 振り分け lẫn リスト分析).
    pub theme: String,
    pub maker: String,
    pub name: String,
    pub price: String,
    /// 変更内容: mỗi số một dòng (nhiều số thì kèm 【giờ in】), nối bằng `\n`.
    pub change: String,
    /// 「リスト（ファイル・ページ）」 của mọi số (một số một dòng, nối bằng `\n`).
    pub list: String,
    /// File + trang của số ngay trước (không có thì rỗng): chỉ ghi vào result.json cho Claude review.
    pub prev_list: String,
    /// Nhãn mục ngày của số mới nhất (`section_of`), có cả ở dòng 削除 / 枝番のみ.
    pub section: String,
    /// Ô cột B–AL của dòng List Excel của số mới nhất, thẳng hàng với `DiffList::field_columns` (`list_xlsx::row_fields`,
    /// người dùng 2026-11-11): chỉ hiện trên màn hình (result.json), không ghi Excel; List PDF → rỗng.
    pub fields: Vec<String>,
    /// Khoá xếp (R23): (リスト番号, 実施店パターン№).
    order: (String, String),
}

#[cfg(test)]
impl Row {
    /// Dòng dựng sẵn cho test của file Excel.
    pub(crate) fn for_test(no: &str, kind: &'static str, name: &str, price: &str, change: &str) -> Self {
        Row {
            no: no.into(),
            key: no.into(),
            kind,
            dpt: "553".into(),
            cls: "鶏肉".into(),
            dept: "精肉部".into(),
            theme: String::new(),
            maker: String::new(),
            name: name.into(),
            price: price.into(),
            change: change.into(),
            list: String::new(),
            prev_list: String::new(),
            section: String::new(),
            fields: Vec::new(),
            order: (no.into(), String::new()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Section {
    pub label: String,
    pub rows: Vec<Row>,
}

/// Một dòng của bảng 「DPT分類まとめ」: số dòng 追加 / 変更 (mục ngày), 削除, 枝番のみ của một DPT.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DptRow {
    pub dpt: String,
    pub cls: String,
    pub dept: String,
    pub added: usize,
    pub changed: usize,
    pub deleted: usize,
    pub branch_only: usize,
    /// Dòng 「なし」 ở mục ngày (chỉ リスト分析).
    pub unchanged: usize,
}

impl DptRow {
    pub fn total(&self) -> usize {
        self.added + self.changed + self.unchanged + self.deleted + self.branch_only
    }

    /// Số đếm theo khoá: 差分リスト {追加, 変更, 削除, 枝番のみ, 合計}; リスト分析 {追加, 変更, なし, 削除, 合計}.
    fn counts_value(&self, analysis: bool) -> Vec<(&'static str, Value)> {
        if analysis {
            return vec![
                (KIND_ADDED, Value::from(self.added)),
                (KIND_CHANGED, Value::from(self.changed)),
                (KIND_NONE, Value::from(self.unchanged)),
                (KIND_DELETED, Value::from(self.deleted)),
                (TOTAL, Value::from(self.total())),
            ];
        }
        vec![
            (KIND_ADDED, Value::from(self.added)),
            (KIND_CHANGED, Value::from(self.changed)),
            (KIND_DELETED, Value::from(self.deleted)),
            (BRANCH_ONLY, Value::from(self.branch_only)),
            (TOTAL, Value::from(self.total())),
        ]
    }
}

/// Bảng 「DPT分類まとめ」 (CONTRACT-v2 §2.7): mỗi DPT một dòng, xếp theo mã DPT tăng dần.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DptSummary {
    pub rows: Vec<DptRow>,
    /// Bảng của リスト分析 (cột なし / 対象外 thay 枝番のみ / 削除).
    pub analysis: bool,
}

impl DptSummary {
    /// Đếm từ các dòng của bảng: 追加 / 変更 ở mục ngày, dòng mục 削除, dòng mục 枝番のみ. 分類 / 部門 lấy của dòng đầu tiên
    /// gặp có chữ (mục ngày → 削除 → 枝番のみ).
    pub fn of(sections: &[Section], deleted: &[Row], branch_only: &[Row]) -> Self {
        let mut rows: Vec<DptRow> = Vec::new();
        let mut count = |row: &Row, bump: fn(&mut DptRow)| {
            let index = match rows.iter().position(|r| r.dpt == row.dpt) {
                Some(index) => index,
                None => {
                    rows.push(DptRow { dpt: row.dpt.clone(), ..Default::default() });
                    rows.len() - 1
                }
            };
            let entry = &mut rows[index];
            if entry.cls.is_empty() {
                entry.cls = row.cls.clone();
            }
            if entry.dept.is_empty() {
                entry.dept = row.dept.clone();
            }
            bump(entry);
        };
        for row in sections.iter().flat_map(|s| &s.rows) {
            match row.kind {
                KIND_ADDED => count(row, |r| r.added += 1),
                KIND_NONE => count(row, |r| r.unchanged += 1),
                _ => count(row, |r| r.changed += 1),
            }
        }
        for row in deleted {
            count(row, |r| r.deleted += 1);
        }
        for row in branch_only {
            count(row, |r| r.branch_only += 1);
        }
        rows.sort_by_key(|r| dpt_order(&r.dpt));
        DptSummary { rows, analysis: false }
    }

    /// Dòng 合計: tổng từng cột.
    pub fn total(&self) -> DptRow {
        let mut total = DptRow { dpt: TOTAL.into(), ..Default::default() };
        for row in &self.rows {
            total.added += row.added;
            total.changed += row.changed;
            total.deleted += row.deleted;
            total.branch_only += row.branch_only;
            total.unchanged += row.unchanged;
        }
        total
    }

    fn as_value(&self) -> Value {
        let row = |r: &DptRow| {
            let mut pairs = vec![("dpt", Value::from(r.dpt.clone())), ("cls", Value::from(r.cls.clone())), ("dept", Value::from(r.dept.clone()))];
            pairs.extend(r.counts_value(self.analysis));
            object(pairs)
        };
        object([("rows", Value::Array(self.rows.iter().map(row).collect())), ("total", object(self.total().counts_value(self.analysis)))])
    }

    /// Đọc lại từ `dpt_summary` của result.json (dựng lại Excel sau Claude review); dòng 合計 có khoá なし → bảng của
    /// リスト分析.
    fn from_value(value: &Value) -> Self {
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let count = |v: &Value, key: &str| v.get(key).and_then(Value::as_u64).unwrap_or(0) as usize;
        let rows = value.get("rows").and_then(Value::as_array).into_iter().flatten();
        let analysis = value.get("total").is_some_and(|t| t.get(KIND_NONE).is_some());
        DptSummary {
            analysis,
            rows: rows
                .map(|r| DptRow {
                    dpt: text(r, "dpt"),
                    cls: text(r, "cls"),
                    dept: text(r, "dept"),
                    added: count(r, KIND_ADDED),
                    changed: count(r, KIND_CHANGED),
                    deleted: count(r, KIND_DELETED) + if analysis { count(r, KIND_EXCLUDED) } else { 0 },
                    branch_only: count(r, BRANCH_ONLY),
                    unchanged: count(r, KIND_NONE),
                })
                .collect(),
        }
    }
}

/// Thứ tự DPT: mã số so theo số (cùng 3 chữ số thì như so chuỗi); mã không phải số đứng cuối.
fn dpt_order(dpt: &str) -> (u64, String) {
    (dpt.parse::<u64>().unwrap_or(u64::MAX), dpt.to_string())
}

/// Bảng DPT → (分類, 部門) (người dùng gửi ảnh 2026-11-02 「bổ sung dpt tương ứng」; 330 / 519 / 554 / 572 lấy từ List cũ,
/// ảnh không có). Dùng cho bản ghi List Excel (Excel chỉ ghi mã DPT) và bản ghi PDF mà bộ đọc không lấy được 分類 / 部門;
/// mã không có trong bảng → để trống.
pub const DPT_CLASSES: [(&str, &str, &str); 34] = [
    ("330", "家事用品", "生活雑貨部"),
    ("332", "日用品", "生活雑貨部"),
    ("342", "ヘルスケア", "生活雑貨部"),
    ("510", "乾物", "加工食品部"),
    ("511", "調味料", "加工食品部"),
    ("512", "飲料・嗜好品", "加工食品部"),
    ("513", "酒", "加工食品部"),
    ("514", "菓子", "加工食品部"),
    ("516", "銘店・イベント", "銘店ギフト部"),
    ("519", "ノンアルコール飲料", "加工食品部"),
    ("520", "パン・軽食", "デイリー食品部"),
    ("521", "デザート", "デイリー食品部"),
    ("522", "飲料・乳製品", "デイリー食品部"),
    ("523", "和風素材", "デイリー食品部"),
    ("524", "冷凍食品", "デイリー食品部"),
    ("528", "おかず惣菜", "デイリー食品部"),
    ("551", "牛肉", "精肉部"),
    ("552", "豚肉", "精肉部"),
    ("553", "鶏肉", "精肉部"),
    ("554", "生食・デリカ", "精肉部"),
    ("555", "加工肉", "精肉部"),
    ("561", "果実", "青果部"),
    ("563", "野菜", "青果部"),
    ("571", "刺身", "鮮魚部"),
    ("572", "丸物", "鮮魚部"),
    ("573", "切身", "鮮魚部"),
    ("574", "シーフード", "鮮魚部"),
    ("575", "生食加工品", "鮮魚部"),
    ("576", "調理加工品", "鮮魚部"),
    ("577", "塩干", "鮮魚部"),
    ("582", "冷惣菜", "惣菜部"),
    ("583", "温惣菜", "惣菜部"),
    ("584", "弁当", "惣菜部"),
    ("585", "寿司", "惣菜部"),
];

/// (分類, 部門) của mã DPT theo `DPT_CLASSES` (mã sau NFKC, bỏ khoảng trắng); không có → None.
pub fn dpt_class(code: &str) -> Option<(&'static str, &'static str)> {
    let code = compact(&nfkc(code));
    DPT_CLASSES.iter().find(|(dpt, _, _)| *dpt == code).map(|(_, cls, dept)| (*cls, *dept))
}

/// (分類, 部門) của một số: chữ bộ đọc lấy từ List; thiếu thì theo bảng DPT (`dpt_class`).
fn dept_of(record: &ListRecord) -> (String, String) {
    let table = dpt_class(&record.dept_code);
    let pick = |own: &str, other: Option<&str>| if own.trim().is_empty() { other.unwrap_or("").to_string() } else { own.trim().to_string() };
    (pick(&record.dept_sub, table.map(|t| t.0)), pick(&record.dept_name, table.map(|t| t.1)))
}

/// Mã chỉ để cảnh báo: `uid` (`6530/0044-00`), số hiển thị và tên của số mới nhất.
#[derive(Clone, Debug, PartialEq)]
pub struct Unplaced {
    pub uid: String,
    pub no: String,
    pub name: String,
}

impl Unplaced {
    fn of(record: &ListRecord) -> Self {
        Unplaced { uid: record.uid(), no: record.key(), name: display_name(record) }
    }
}

/// 差分リスト của cả 号: các mục ngày (theo `day_key`, chỉ mục có dòng), mục 削除, mục 枝番のみ更新 và bảng DPT.
#[derive(Clone, Debug, Default)]
pub struct DiffList {
    pub sections: Vec<Section>,
    pub deleted: Vec<Row>,
    pub branch_only: Vec<Row>,
    pub dpt: DptSummary,
    /// 実施店パターン№ có trong các List (khác rỗng, xếp tăng) — cho tiêu đề.
    pub store_patterns: Vec<String>,
    /// Mã (số mới nhất) có lưới cửa hàng trống: vẫn hiện một dòng nhưng không xét được 削除 — `unread_grid` để cảnh báo.
    pub unread_grid: Vec<Unplaced>,
    /// Tên cột B–AL của List Excel (`fill_fields`; ô của từng dòng: `Row::fields`), chung cho bảng chung và 3 bản; không có
    /// file Excel → rỗng.
    pub field_columns: Vec<String>,
}

impl DiffList {
    /// (追加, 変更, 削除, 枝番のみ): 追加 / 変更 đếm ở các mục ngày.
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let total = self.dpt.total();
        (total.added, total.changed, total.deleted, total.branch_only)
    }
}

/// Một bản (日常版 / 郊外小型版 / 毎日来店型版) của 差分リスト (CONTRACT-v2b): bố cục như bảng chung — các mục ngày (chỉ
/// mục có dòng), mục 削除, mục 枝番のみ更新 — nhưng chỉ các mã của bản, 金額 và 「実施店」 theo bản (`editions`).
#[derive(Clone, Debug)]
pub struct Edition {
    pub key: String,
    pub title: String,
    pub sheet: String,
    /// Cửa hàng của bản (mã, tên), ghi vào result.json cho Claude review / màn hình biết mã nào thuộc bản này.
    pub stores: Vec<(String, String)>,
    pub sections: Vec<Section>,
    pub deleted: Vec<Row>,
    pub branch_only: Vec<Row>,
}

impl Edition {
    fn empty(pattern: &Pattern) -> Self {
        Edition {
            key: pattern.key.clone(),
            title: pattern.title.clone(),
            sheet: pattern.sheet.clone(),
            stores: pattern.stores.iter().map(|c| (c.clone(), pattern.names.get(c).cloned().unwrap_or_default())).collect(),
            sections: Vec::new(),
            deleted: Vec::new(),
            branch_only: Vec::new(),
        }
    }

    /// (追加, 変更, 削除, 枝番のみ): 追加 / 変更 đếm ở các mục ngày (như bảng chung).
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let rows = || self.sections.iter().flat_map(|s| &s.rows);
        (rows().filter(|r| r.kind == KIND_ADDED).count(), rows().filter(|r| r.kind != KIND_ADDED).count(), self.deleted.len(), self.branch_only.len())
    }

    fn as_value(&self, analysis: bool) -> Value {
        let rows = |rows: &[Row]| Value::Array(rows.iter().map(row_value).collect());
        let counts = if analysis { analysis_counts(&self.sections, &self.deleted) } else { counts_value(self.counts()) };
        object([
            ("key", Value::from(self.key.clone())),
            ("title", Value::from(self.title.clone())),
            ("sheet", Value::from(self.sheet.clone())),
            ("stores", Value::Array(self.stores.iter().map(|(code, name)| object([("code", Value::from(code.clone())), ("name", Value::from(name.clone()))])).collect())),
            ("counts", counts),
            ("sections", sections_value(&self.sections)),
            ("deleted", rows(&self.deleted)),
            ("branch_only", rows(&self.branch_only)),
        ])
    }
}

/// Lịch sử từng mã (R4/R5): nhóm theo `実施店パターン№/リスト番号` (hai List cùng 号 dùng trùng リスト番号 vẫn tách),
/// xếp theo (枝番, giờ in); cùng 枝番 gặp ở nhiều file là một số — giữ bản in sau cùng. Bản cuối = số mới nhất.
pub fn histories(records: &[ListRecord]) -> Vec<Vec<&ListRecord>> {
    let mut groups: BTreeMap<String, Vec<&ListRecord>> = BTreeMap::new();
    for record in records.iter().filter(|r| !r.list_no.is_empty()) {
        groups.entry(record.group_id()).or_default().push(record);
    }
    groups
        .into_values()
        .map(|mut versions| {
            versions.sort_by_key(|r| r.merge_key());
            let mut out: Vec<&ListRecord> = Vec::new();
            for record in versions {
                if out.last().is_some_and(|last| last.edaban == record.edaban) {
                    out.pop();
                }
                out.push(record);
            }
            out
        })
        .collect()
}

/// Lưới cửa hàng tô xám hết: lưới có cửa hàng và mọi ô đều xám → 削除.
fn all_gray(record: &ListRecord) -> bool {
    !record.stores_all.is_empty() && record.stores_all.iter().all(|store| record.stores_excluded.contains(store))
}

/// Số thuộc bản khi ít nhất một cửa hàng của bản có trên lưới và không tô xám (R3).
fn belongs(record: &ListRecord, pattern: &Pattern) -> bool {
    record.stores_all.iter().any(|store| pattern.stores.contains(store) && !record.stores_excluded.contains(store))
}

/// Cửa hàng của bản còn bán số này: có trên lưới và ô không tô xám.
fn selling<'a>(record: &'a ListRecord, pattern: &'a Pattern) -> BTreeSet<&'a str> {
    record.stores_all.iter().filter(|s| pattern.stores.contains(*s) && !record.stores_excluded.contains(*s)).map(String::as_str).collect()
}

/// Mục ngày theo ô 日替 của List (R9–R11, người dùng chốt lại 2026-10-27): mỗi giá trị một mục, ghi đúng như List
/// (`1日目`, `1,2日目`, `3,4日目`, `1,2,3日目`…); trống → 通し. Không gộp ngày (3日目 không về 1日目), không xét
/// 部門テーマ / 日程変更.
pub fn section_of(days: &BTreeSet<i64>) -> String {
    if days.is_empty() {
        return THROUGH.to_string();
    }
    format!("{}日目", days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(","))
}

/// Thứ tự mục ngày (người dùng 2026-11-11, thay R20): số ngày ít trước, cùng số ngày theo ngày — 1日目, 2日目, 3日目, 4日目,
/// 1,2日目, 2,3日目, 3,4日目, 1,2,3日目…; 通し cuối.
type DayKey = (bool, usize, BTreeSet<i64>);

fn day_key(days: &BTreeSet<i64>) -> DayKey {
    (days.is_empty(), days.len(), days.clone())
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 商品名 hiển thị: bộ đọc List nối các dòng của ô tên bằng một khoảng trắng, nên tên xuống dòng giữa chữ thành
/// 「し ゃぶしゃぶ」, 「ブラックフライ デー」. Khoảng trắng nằm đúng chỗ ô tên xuống dòng (trong chữ trích từ trang là
/// dấu xuống dòng) và ít nhất một bên là chữ toàn角 thì bỏ — file mẫu 差分リスト của khách (2026-11-02) cũng bỏ khi một
/// bên là chữ ASCII: 「早ゆで3\n分ペンネ」 → 「早ゆで3分ペンネ」, 「…ブレンド\nSAP」 → 「…ブレンドSAP」. Khoảng trắng có
/// thật trên List (cùng dòng, 「230 g」) và chỗ xuống dòng giữa hai chữ ASCII (có thể là khoảng trắng thật) giữ nguyên.
/// Bản ghi Excel: tên đã chuẩn hoá lúc đọc (ô một dòng, không có chữ trang để xét) — giữ nguyên.
pub fn display_name(record: &ListRecord) -> String {
    let name = record.name.trim();
    if is_excel(record) {
        return name.to_string();
    }
    let mut words = name.split(' ');
    let Some(first) = words.next() else { return String::new() };
    let wide = |c: Option<char>| c.is_some_and(|c| !c.is_ascii());
    let (mut out, mut left) = (first.to_string(), first);
    for right in words {
        if !((wide(left.chars().last()) || wide(right.chars().next())) && wrapped_in(&record.raw_text, left, right)) {
            out.push(' ');
        }
        out.push_str(right);
        left = right;
    }
    out
}

/// `left` và `right` đứng hai bên một dấu xuống dòng trong chữ trích từ trang (bỏ khoảng trắng quanh dấu đó).
fn wrapped_in(raw: &str, left: &str, right: &str) -> bool {
    let blank = |c: char| c != '\n' && c.is_whitespace();
    raw.match_indices(left).any(|(at, _)| {
        let rest = raw[at + left.len()..].trim_start_matches(blank);
        rest.strip_prefix('\n').is_some_and(|rest| rest.trim_start_matches(blank).starts_with(right))
    })
}

/// Các dòng của chữ trang (đã trim, bỏ dòng trống).
fn page_lines(raw: &str) -> Vec<&str> {
    raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// Ô 「変更 内容」 của trang (CONTRACT-v2 §2.4): nhãn in thành hai dòng 「変更」 / 「内容」 ngay sau chữ của ô, vd
/// 「…\nUCC\n部門テーマ\n変更\n内容\n11/07(土)…」 → 「部門テーマ」. List chỉ in nhãn khi ô có chữ, nên không có cặp nhãn
/// → rỗng. Nhãn 「日 程 変 更」 là một dòng có khoảng trắng, không nhầm.
pub fn change_box(raw: &str) -> String {
    page_lines(raw).windows(3).find(|w| w[1] == "変更" && w[2] == "内容").map(|w| w[0].to_string()).unwrap_or_default()
}

/// 「前回出力枝番 = 01」 in trên trang (sau NFKC): giữ nguyên chữ số in (`00`, `01`).
static PREV_EDABAN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"前回出力枝番\s*=\s*(\d+)").unwrap());

pub fn prev_edaban(raw: &str) -> Option<String> {
    PREV_EDABAN_RE.captures(&nfkc(raw)).map(|m| m[1].to_string())
}

/// Giờ của lượt in của một số (`10/21 14:00`): dấu `YO<yyyymmddHHMM>` trong tên file; không có thì giờ cập nhật, rồi
/// giờ in in trên trang (List Excel: cả hai là 作成日時 của file); không có gì → rỗng.
pub fn print_time(record: &ListRecord) -> String {
    if let Some(key) = print_key(&record.source_file) {
        return format!("{}/{} {}:{}", &key[4..6], &key[6..8], &key[8..10], &key[10..12]);
    }
    record.updated_at.or(record.printed_at).map(|t| t.naive.format("%m/%d %H:%M").to_string()).unwrap_or_default()
}

/// Mô tả một số trong 変更内容: `新規（枝番00）` hoặc `枝番 {trước}→{số}：{ô 変更内容 | 内容変更なし（×印） |
/// （変更箇所の記載なし）}`; số trước = 「前回出力枝番」 in trên trang, không có thì 枝番 của số liền trước; không có nữa
/// (List kiểu cũ không in 前回出力枝番) thì không đoán: `枝番 {số}：…`.
/// Số đến từ List Excel (CONTRACT-v3 §2.1): số trước = 枝番 của mã ở file Excel của lần xuất trước nếu lượt có file đó
/// (`list_xlsx::previous_edaban`), mô tả theo màu ô (`list_xlsx::change_desc`: 対象外データ, tên cột đổi, 追加データ…).
/// `gone` = số cuối của dòng 削除: thêm 「（全店舗グレー）」.
fn version_change(record: &ListRecord, previous: Option<&ListRecord>, gone: bool) -> String {
    let gray = if gone { "（全店舗グレー）" } else { "" };
    if record.edaban == 0 {
        return format!("新規（枝番00）{gray}");
    }
    let excel = is_excel(record);
    let printed = if excel { list_xlsx::previous_edaban(record) } else { prev_edaban(&record.raw_text) };
    let from = printed.or_else(|| previous.map(|p| format!("{:02}", p.edaban)));
    let desc = if excel {
        list_xlsx::change_desc(record)
    } else if record.cancelled {
        "内容変更なし（×印）".to_string()
    } else {
        Some(change_box(&record.raw_text)).filter(|text| !text.is_empty()).unwrap_or_else(|| "（変更箇所の記載なし）".to_string())
    };
    match from {
        Some(from) => format!("枝番 {from}→{:02}：{desc}{gray}", record.edaban),
        None => format!("枝番 {:02}：{desc}{gray}", record.edaban),
    }
}

/// 変更内容 (CONTRACT-v2 §2.4): một dòng mô tả cho mỗi số của mã (`version_change`). Một số: 追加 (chỉ số 00) để trống,
/// còn lại đúng dòng đó; nhiều số: mỗi dòng thêm 【giờ in】 (`print_time`), nối bằng `\n`. Vd 0305-07 =
/// 「【10/21 14:00】枝番 01→06：部門テーマ、価格差替\n【10/22 12:00】枝番 06→07：チラシ商品名変更」.
pub fn change_text(versions: &[&ListRecord], deleted: bool) -> String {
    change_text_in(versions, deleted, None)
}

/// 変更内容 của dòng trong bản `pattern` (CONTRACT-v2b; `None` = bảng chung, đúng `change_text`): dòng mô tả của mỗi
/// số sau số đầu thêm 「／」 + 「実施店」 của bản so với số liền trước (`store_change_text`) khi cửa hàng của bản đổi, vd
/// 「【10/22 12:00】枝番 01→02：価格差替／実施店：追加 505洋光台」. Số đầu không có số trước nên không có phần 実施店.
fn change_text_in(versions: &[&ListRecord], deleted: bool, pattern: Option<&Pattern>) -> String {
    let line = |index: usize| {
        let previous = index.checked_sub(1).map(|p| versions[p]);
        let text = version_change(versions[index], previous, deleted && index + 1 == versions.len());
        let stores = match (pattern, previous) {
            (Some(pattern), Some(previous)) => store_change_text(previous, versions[index], pattern),
            _ => String::new(),
        };
        if stores.is_empty() { text } else { format!("{text}／{stores}") }
    };
    match versions {
        [] => String::new(),
        [only] if only.edaban == 0 && !deleted => String::new(),
        [_] => line(0),
        _ => (0..versions.len())
            .map(|index| match print_time(versions[index]) {
                time if time.is_empty() => line(index),
                time => format!("【{time}】{}", line(index)),
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// Ô 売価 in 「N%引」 mà bộ đọc List không lấy (bộ đọc chỉ nhận %引 khi có 「レジにて」 / 「メーカー希望小売価格」
/// đứng trước): số %引 đầu tiên ngay sau nhãn 売価 (chữ dọc `売` / `価`) của chữ trích từ trang. Vd 1121 0233-00
/// 「日替り 20.0%引」, 1017 0286-00 「今ついているお値段より 10.0%引」.
static PRICE_CELL_DISCOUNT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\n)[ \t]*売\s*価[ \t]*\n[\s\S]{0,60}?(?P<pct>\d+(?:\.\d+)?)\s*%\s*引").unwrap());

fn price_cell_discount(raw: &str) -> Option<f64> {
    PRICE_CELL_DISCOUNT_RE.captures(&nfkc(raw)).and_then(|m| m["pct"].parse::<f64>().ok())
}

/// Chữ lẻ của mẫu List nằm trong ô 売価 (chữ dọc 日替り, đơn vị 円, nhãn ポイント), không phải nội dung ô.
const PRICE_CELL_NOISE: [&str; 5] = ["日", "替", "り", "円", "ポイント"];

/// Các dòng của ô giá (CONTRACT-v2 §2.6): giữa nhãn dọc 売価 (dòng 「売」 rồi 「価」) và nhãn 「複 数 売 価」, bỏ chữ lẻ
/// của mẫu (`PRICE_CELL_NOISE`). Vd 0232-01 → 「プロパー / 899 / (税込：970円) / 1パック」. Không thấy nhãn → rỗng.
pub fn price_cell_lines(raw: &str) -> Vec<String> {
    let lines = page_lines(raw);
    let Some(start) = lines.windows(2).position(|w| w[0] == "売" && w[1] == "価").map(|i| i + 2) else { return Vec::new() };
    let Some(end) = lines[start..].iter().position(|l| compact(l) == "複数売価").map(|k| start + k) else { return Vec::new() };
    lines[start..end].iter().filter(|l| !PRICE_CELL_NOISE.contains(l)).map(|l| l.to_string()).collect()
}

/// Dòng giảm giá của ô giá (sau NFKC, bỏ khoảng trắng): `20.0%引`, `2.0割引`.
static CELL_DISCOUNT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?P<num>\d+(?:\.\d+)?)(?P<mark>%引|割引)$").unwrap());

/// `20.0%引` → `20%引`, `2.0割引` → `2割引`.
fn cell_discount(line: &str) -> Option<String> {
    let text = compact(&nfkc(line));
    let m = CELL_DISCOUNT_RE.captures(&text)?;
    Some(format!("{}{}", format_g(m["num"].parse().ok()?), &m["mark"]))
}

/// Dòng nhóm cửa hàng của ô giá `①店のみ` … `⑳店のみ` → `①` (không NFKC: NFKC đổi ① thành 1).
fn group_mark(line: &str) -> Option<String> {
    let text = compact(line);
    let mut chars = text.strip_suffix("店のみ")?.chars();
    let mark = chars.next()?;
    (chars.next().is_none() && ('①'..='⑳').contains(&mark)).then(|| mark.to_string())
}

/// Nhãn nhóm của bảng 差替え価格 (`①`) → `①店のみ`.
fn group_label(group: &str) -> String {
    let group = group.trim();
    format!("{}店のみ", group.strip_suffix("店のみ").unwrap_or(group).trim())
}

/// Số tiền chiếm trọn một dòng (`1,280`) và số tiền gồm thuế trong ngoặc (`(1,382)円`, `(税込:1,382円)`), sau NFKC.
static TIER_EX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\d{1,3}(?:,\d{3})+|\d+)$").unwrap());
static TIER_INC_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\((?:税込:?)?\s*(?P<inc>[\d,]+)\s*円?\)\s*円?$").unwrap());
/// Chữ của mẫu List quanh ô giá, không phải nhãn bậc giá.
const PRICE_FORM_WORDS: [&str; 8] = ["ポイント", "プロパー", "日替", "日替り", "売価", "複数売価", "差替え価格", "差替えポイント"];

fn amount(text: &str) -> Option<i64> {
    TIER_EX_RE.is_match(text).then(|| text.replace(',', "").parse().ok()).flatten()
}

/// Dòng giống nhãn bậc giá của bảng 複数売価 (`大袋`, `よりどり２パック`): không phải số tiền, chữ mẫu List, chữ lẻ
/// (`り` của 日替り) hay dòng giá nhóm (`①店のみ`).
fn tier_like(line: &str) -> bool {
    let text = compact(&nfkc(line));
    text.chars().count() >= 2
        && !line.contains("店のみ")
        && !line.chars().any(|c| ('①'..='⑳').contains(&c))
        && !text.contains(['円', '(', ')'])
        && amount(&text).is_none()
        && !PRICE_FORM_WORDS.contains(&text.as_str())
}

/// Nhãn bậc giá in trên List cho bảng 複数売価 một dòng: dòng ngay trên cặp số tiền `ex` / `(inc)円`.
fn printed_tier_label(raw: &str, ex: i64, inc: i64) -> Option<String> {
    let lines: Vec<&str> = raw.lines().map(str::trim).collect();
    lines.windows(3).find_map(|w| {
        let paid = TIER_INC_RE.captures(&nfkc(w[2])).and_then(|m| m["inc"].replace(',', "").parse::<i64>().ok());
        (amount(&nfkc(w[1])) == Some(ex) && paid == Some(inc) && tier_like(w[0])).then(|| w[0].split_whitespace().collect::<Vec<_>>().join(" "))
    })
}

/// Nhãn bậc giá: như bộ đọc ghi (`{qty}{unit}`, qty 0 → `unit`), trừ khi nhãn in trên List (bảng một dòng) không chứa
/// nhãn đó thì ghi đúng chữ List. Vd 1121 0254-01: List in 「大袋 1,280円」, bộ đọc ghi 「1パック」.
fn tier_label(record: &ListRecord, qty: i64, unit: &str, ex: i64, inc: i64) -> String {
    let parsed = if qty > 0 { format!("{qty}{unit}") } else { unit.to_string() };
    match printed_tier_label(&record.raw_text, ex, inc) {
        Some(printed) if !compact(&nfkc(&printed)).contains(&compact(&nfkc(&parsed))) => printed,
        _ => parsed,
    }
}

/// 金額 (CONTRACT-v2 §2.5): giá chưa thuế, dấu phẩy hàng nghìn, `円`.
/// 1. 複数売価: mọi mức cùng giá với 売価 → 「{単位} {売価}円」 (0451-00 `1パック 241円`); không thì mọi mức như List
///    (`1パック 1人前 999円／1パック 2人前 1,990円`).
/// 2. Có 売価: ô giá in 「プロパー」 → 「プロパー {単位} {売価}円」; giá theo nhóm của bảng 差替え価格 ghi kèm trong ngoặc
///    (`108円（①店のみ 98円／②店のみ 108円）`, giá nhóm bằng 売価 vẫn ghi).
/// 3. Không có 売価: dòng giảm giá của ô giá (`20%引`, `2割引`; dòng ngay sau là `①店のみ` → giảm giá của nhóm:
///    `20%引（①店のみ 30%引）`); không có thì %引 của bộ đọc / chữ trang, rồi giá nhóm (`①店のみ 298円／②店のみ 318円`),
///    rồi 「レジにて」; không có gì → rỗng.
///
/// Bản ghi Excel: 金額 tính lúc đọc từ các ô (CONTRACT-v3 §2.2, `list_xlsx::price`: 売価 + giá 差替 như Excel ghi); 3 bản
/// cũng dùng giá này (`price_for` rơi về đây vì Excel không có dấu nhóm cửa hàng).
pub fn price_text(record: &ListRecord) -> String {
    if is_excel(record) {
        return list_xlsx::price(record);
    }
    let yen = |value: i64| format!("{}円", thousands(value));
    let unit = record.unit.trim();
    let with_unit = |text: String| if unit.is_empty() { text } else { format!("{unit} {text}") };
    let cell = price_cell_lines(&record.raw_text);
    // Ô giá in 「プロパー」 (giá thường): ghi trước giá, cả khi có 複数売価 (vd 1205 0075-01).
    let proper = |text: String| if cell.iter().any(|l| compact(l) == "プロパー") { format!("プロパー {text}") } else { text };
    if !record.multi_prices.is_empty() {
        if let Some(price) = record.price_ex.filter(|price| record.multi_prices.iter().all(|(_, ex, _)| ex == price)) {
            return proper(with_unit(yen(price)));
        }
        return proper(record
            .multi_prices
            .iter()
            .enumerate()
            .map(|(index, (qty, ex, inc))| {
                let unit = record.multi_price_units.get(index).map(|u| u.trim()).unwrap_or("");
                let label = tier_label(record, *qty, unit, *ex, *inc);
                if label.is_empty() { yen(*ex) } else { format!("{label} {}", yen(*ex)) }
            })
            .collect::<Vec<_>>()
            .join("／"));
    }
    let group_yen: Vec<String> = record.group_prices.iter().filter_map(|(group, ex, _)| ex.map(|ex| format!("{} {}", group_label(group), yen(ex)))).collect();
    if let Some(price) = record.price_ex {
        let base = if cell.iter().any(|l| compact(l) == "プロパー") { proper(with_unit(yen(price))) } else { yen(price) };
        let mut groups = group_yen;
        if groups.is_empty() {
            if let Some(single) = record.group_price.as_ref().and_then(Value::as_object) {
                let group = single.get("group").and_then(Value::as_str).unwrap_or("").trim();
                if let (false, Some(ex)) = (group.is_empty(), single.get("ex").and_then(Value::as_i64)) {
                    groups.push(format!("{} {}", group_label(group), yen(ex)));
                }
            }
        }
        return if groups.is_empty() { base } else { format!("{base}（{}）", groups.join("／")) };
    }
    let (mut base, mut groups) = (String::new(), Vec::new());
    for (index, line) in cell.iter().enumerate() {
        let Some(off) = cell_discount(line) else { continue };
        match cell.get(index + 1).and_then(|next| group_mark(next)) {
            Some(mark) => groups.push(format!("{mark}店のみ {off}")),
            None if base.is_empty() => base = off,
            None => {}
        }
    }
    match (base.is_empty(), groups.is_empty()) {
        (false, true) => return base,
        (false, false) => return format!("{base}（{}）", groups.join("／")),
        (true, false) => return groups.join("／"),
        (true, true) => {}
    }
    if let Some(pct) = record.discount_pct.or_else(|| price_cell_discount(&record.raw_text)) {
        return format!("{}%引", format_g(pct));
    }
    if !group_yen.is_empty() {
        return group_yen.join("／");
    }
    if cell.iter().any(|l| compact(l) == "レジにて") {
        return "レジにて".to_string();
    }
    String::new()
}

/// Giá theo nhóm cửa hàng của một bản (luật của hệ thống kiểm, người dùng 2026-10-27 「áp dụng quy luật lấy giá ở hệ
/// thống cũ」; giữ ở v2b): khi lưới có dấu nhóm (`①Ａ` / `①`) và List có bảng 差替え価格 (`①店のみ`), giá của bản là giá
/// của nhóm có NHIỀU cửa hàng của bản còn bán nhất (cửa hàng không dấu = 売価). Chỉ một giá; nhiều nhóm bằng số cửa hàng
/// mà khác giá thì ghi 「価格未確定（同数グループ）」 kèm các giá. None (dùng `price_text`) khi không có nhóm / bảng giá
/// nhóm, có 複数売価, không cửa hàng nào của bản còn bán (lưới xám hết), hoặc nhóm được chọn không có giá bằng 円.
fn group_price_for(record: &ListRecord, pattern: &Pattern) -> Option<String> {
    if record.store_groups.is_empty() || !record.multi_prices.is_empty() {
        return None;
    }
    let mut prices: BTreeMap<String, i64> = record.group_prices.iter().filter_map(|(group, ex, _)| ex.map(|ex| (group.trim().to_string(), ex))).collect();
    if let Some(single) = record.group_price.as_ref().and_then(Value::as_object) {
        let group = single.get("group").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if let (false, Some(ex)) = (group.is_empty(), single.get("ex").and_then(Value::as_i64)) {
            prices.entry(group).or_insert(ex);
        }
    }
    if prices.is_empty() {
        return None;
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for store in selling(record, pattern) {
        let group: String = record.store_groups.get(store).map(|mark| mark.chars().take(1).collect()).unwrap_or_default();
        *counts.entry(group).or_default() += 1;
    }
    let top = *counts.values().max()?;
    let yen = |group: &str| -> Option<String> {
        if group.is_empty() {
            record.price_ex.map(|ex| format!("{}円", thousands(ex)))
        } else {
            prices.get(group).map(|ex| format!("{}円（{group}店のみ）", thousands(*ex)))
        }
    };
    let winners: Vec<Option<String>> = counts.iter().filter(|(_, n)| **n == top).map(|(group, _)| yen(group)).collect();
    let distinct: BTreeSet<String> = winners.iter().flatten().cloned().collect();
    match (winners.iter().all(Option::is_some), distinct.len()) {
        (true, 1) => distinct.into_iter().next(),
        (true, _) => Some(format!("価格未確定（同数グループ）：{}", distinct.into_iter().collect::<Vec<_>>().join("／"))),
        _ => None,
    }
}

/// 金額 của bản: giá theo nhóm cửa hàng (`group_price_for`) nếu áp được, không thì 金額 của bảng chung (`price_text`).
pub fn price_for(record: &ListRecord, pattern: &Pattern) -> String {
    group_price_for(record, pattern).unwrap_or_else(|| price_text(record))
}

/// Số cửa hàng tối đa ghi từng tên trong 「実施店」; nhiều hơn thì ghi số cửa hàng.
const STORES_LISTED: usize = 10;

/// 「実施店」 của bản (người dùng chốt 2026-10-27; giữ ở v2b): cửa hàng CỦA BẢN NÀY bắt đầu bán (ô hết xám / thêm vào
/// lưới) hoặc thôi bán so với số ngay trước: 「実施店：追加 505洋光台・508桂台・588新田」, 「実施店：削除 202下板橋」, cả hai
/// thì nối bằng 「、」. Quá `STORES_LISTED` cửa hàng thì ghi số cửa hàng (「追加 23店舗」). Không đổi thì rỗng.
pub fn store_change_text(previous: &ListRecord, latest: &ListRecord, pattern: &Pattern) -> String {
    let (old, new) = (selling(previous, pattern), selling(latest, pattern));
    let label = |stores: Vec<&str>| {
        if stores.len() > STORES_LISTED {
            format!("{}店舗", stores.len())
        } else {
            stores.iter().map(|code| format!("{code}{}", pattern.names.get(*code).map_or("", String::as_str))).collect::<Vec<_>>().join("・")
        }
    };
    let mut parts = Vec::new();
    let added: Vec<&str> = new.difference(&old).copied().collect();
    let removed: Vec<&str> = old.difference(&new).copied().collect();
    if !added.is_empty() {
        parts.push(format!("追加 {}", label(added)));
    }
    if !removed.is_empty() {
        parts.push(format!("削除 {}", label(removed)));
    }
    if parts.is_empty() { String::new() } else { format!("実施店：{}", parts.join("、")) }
}

/// 「リスト（ファイル・ページ）」: `1121号YO202610121200.pdf・86ページ` — trang thứ mấy TRONG FILE PDF (`page_index`), như
/// file mẫu 差分リスト của khách (2026-11-02): List 6511 ghép sau List 6510 trong cùng file in 「1 of 2」 nhưng mẫu ghi
/// 「・44ページ」. Bộ đọc không có trang trong file thì dùng số trang in trên List (`page_no`); không biết trang thì chỉ
/// tên file. List Excel: dòng của sheet (`３６土6510102213 1.xlsx・121行`, CONTRACT-v3 §3).
pub fn list_ref(record: &ListRecord) -> String {
    let file = record.source_file.trim();
    if is_excel(record) {
        return if record.page_index > 0 { format!("{file}・{}行", record.page_index) } else { file.to_string() };
    }
    let page = if record.page_index > 0 { record.page_index } else { record.page_no };
    if page > 0 { format!("{file}・{page}ページ") } else { file.to_string() }
}

fn order_of(record: &ListRecord) -> (String, String) {
    (record.list_no.clone(), record.store_pattern_no.clone())
}

/// Dòng của một mã (`versions` = các số theo thứ tự, số cuối là số mới nhất).
fn row_of(versions: &[&ListRecord], kind: &'static str) -> Row {
    let latest = versions[versions.len() - 1];
    let (cls, dept) = dept_of(latest);
    Row {
        no: latest.key(),
        key: format!("{}｜{}", latest.key(), list_ref(latest)),
        kind,
        dpt: latest.dept_code.trim().to_string(),
        cls,
        dept,
        theme: latest.dept_theme.trim().to_string(),
        maker: latest.maker_or_origin.trim().to_string(),
        name: display_name(latest),
        price: price_text(latest),
        change: change_text(versions, kind == KIND_DELETED),
        list: versions.iter().map(|v| list_ref(v)).collect::<Vec<_>>().join("\n"),
        prev_list: versions.len().checked_sub(2).map(|i| list_ref(versions[i])).unwrap_or_default(),
        section: section_of(&latest.days),
        fields: Vec::new(),
        order: order_of(latest),
    }
}

/// Loại dòng của một mã (CONTRACT-v2 §2.2): lưới của số mới nhất xám hết → 削除; số đầu tiên là 枝番 00 → 追加, không
/// thì 変更.
fn kind_of(versions: &[&ListRecord]) -> &'static str {
    match versions {
        [.., latest] if all_gray(latest) => KIND_DELETED,
        [first, ..] if first.edaban == 0 => KIND_ADDED,
        _ => KIND_CHANGED,
    }
}

/// Loại dòng của một mã ở リスト分析 (`Code::Listed`): 状態 của số mới nhất trong file — 対象外 (hoặc lưới ×印 hết) →
/// 削除, 追加 / 変更 giữ nguyên, còn lại → なし.
/// Dòng 変更 chỉ vì 実施G数 (mọi cột tô 変更 ngoài 枝番 đều là 実施G数) → なし: リスト分析 không đọc cột này (người dùng
/// 2026-11-06, như 振り分け không so nó).
fn listed_kind(latest: &ListRecord) -> &'static str {
    match list_xlsx::state_of(latest) {
        _ if latest.cancelled || all_gray(latest) => KIND_DELETED,
        list_xlsx::STATE_EXCLUDED => KIND_DELETED,
        list_xlsx::STATE_ADDED => KIND_ADDED,
        list_xlsx::STATE_CHANGED if g_count_only(latest) => KIND_NONE,
        list_xlsx::STATE_CHANGED => KIND_CHANGED,
        _ => KIND_NONE,
    }
}

/// Cột tô 変更 của dòng (bỏ 枝番) có và chỉ toàn 実施G数.
fn g_count_only(latest: &ListRecord) -> bool {
    let cells = list_xlsx::changed_cells(latest);
    !cells.is_empty() && cells.iter().all(|c| list_xlsx::is_g_count(c))
}

/// 変更内容 của リスト分析: 変更箇所 file ghi (`list_xlsx::change_desc`, bỏ 枝番 và 実施G数); dòng なし / file không ghi gì
/// → trống.
fn listed_change(latest: &ListRecord, kind: &str) -> String {
    if kind == KIND_NONE {
        return String::new();
    }
    let cells = list_xlsx::changed_cells(latest).into_iter().filter(|c| !list_xlsx::is_g_count(c)).collect();
    let desc = list_xlsx::change_desc_with(latest, cells);
    if desc == list_xlsx::NO_CHANGE_NOTE { String::new() } else { desc }
}

/// Mục của một dòng: mục ngày (`day_key` của số mới nhất), 削除 hoặc 枝番のみ更新.
enum Spot {
    Day(DayKey),
    Deleted,
    BranchOnly,
}

/// Một mã của bảng (CONTRACT-v5): lịch sử các số theo màu ô / trang PDF (`histories`: List PDF, file Excel một mình trong
/// 実施店パターン của nó) hoặc kết quả so trực tiếp các file Excel cùng 実施店パターン (`Compared`).
enum Code<'a> {
    History(Vec<&'a ListRecord>),
    Compared(Compared<'a>),
    /// リスト分析: các số của mã trong một file (không so sánh), số cuối là số mới nhất.
    Listed(Vec<&'a ListRecord>),
}

impl<'a> Code<'a> {
    /// Số mới nhất (dòng 削除 vì mã không còn trong file Excel mới nhất: số cuối có).
    fn latest(&self) -> &'a ListRecord {
        match self {
            Code::History(versions) | Code::Listed(versions) => versions[versions.len() - 1],
            Code::Compared(code) => code.latest,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Code::History(versions) => kind_of(versions),
            Code::Compared(code) => code.kind,
            Code::Listed(versions) => listed_kind(versions[versions.len() - 1]),
        }
    }

    /// Mục của dòng: 削除 → mục 削除; 枝番のみ (lịch sử: 変更 mà mọi số đều ×印 / 対象外; so trực tiếp: chỉ 枝番 đổi) →
    /// mục 枝番のみ更新; còn lại → mục ngày của số mới nhất.
    fn spot(&self) -> Spot {
        let branch_only = match self {
            Code::History(versions) => self.kind() == KIND_CHANGED && versions.iter().all(|v| v.cancelled),
            Code::Compared(code) => code.branch_only,
            Code::Listed(_) => false,
        };
        match self.kind() {
            KIND_DELETED => Spot::Deleted,
            _ if branch_only => Spot::BranchOnly,
            _ => Spot::Day(day_key(&self.latest().days)),
        }
    }

    /// Dòng của mã trong bảng chung (`pattern` None) hoặc trong bản `pattern`: 金額 của bản (`price_for`) và 変更内容 thêm /
    /// chỉ xét 「実施店」 của bản.
    fn row(&self, pattern: Option<&Pattern>) -> Row {
        match self {
            Code::History(versions) => {
                let kind = kind_of(versions);
                let common = row_of(versions, kind);
                match pattern {
                    None => common,
                    Some(pattern) => Row { price: price_for(self.latest(), pattern), change: change_text_in(versions, kind == KIND_DELETED, Some(pattern)), ..common },
                }
            }
            Code::Compared(code) => code.row(pattern),
            Code::Listed(_) => {
                let (latest, kind) = (self.latest(), self.kind());
                let common = Row { change: listed_change(latest, kind), ..row_of(&[latest], kind) };
                match pattern {
                    None => common,
                    Some(pattern) => Row { price: price_for(latest, pattern), ..common },
                }
            }
        }
    }

    /// Số quyết định mã thuộc bản nào (`belongs`): dòng 削除 → số gần nhất trước đó còn cửa hàng bán; còn lại → số mới
    /// nhất. None → mã không ở bản nào.
    fn deciding(&self) -> Option<&'a ListRecord> {
        match self {
            Code::History(versions) if self.kind() == KIND_DELETED => versions[..versions.len() - 1].iter().rev().find(|v| !all_gray(v)).copied(),
            Code::History(_) | Code::Listed(_) => Some(self.latest()),
            Code::Compared(code) => code.deciding,
        }
    }

    /// Số liền trước: lịch sử → số ngay trước số mới nhất; so trực tiếp → số của file liền trước có mã; リスト分析 → None.
    fn previous(&self) -> Option<&'a ListRecord> {
        match self {
            Code::History(versions) => versions.len().checked_sub(2).map(|i| versions[i]),
            Code::Compared(code) => code.previous,
            Code::Listed(_) => None,
        }
    }

    /// (số liền trước, các số) cho review-input.json: lịch sử → số ngay trước + mọi số; so trực tiếp → số của file liền
    /// trước có mã + các số dùng trong 変更内容 (CONTRACT-v5 §5).
    fn review(&self) -> (Option<&'a ListRecord>, Vec<&'a ListRecord>) {
        match self {
            Code::History(versions) | Code::Listed(versions) => (self.previous(), versions.clone()),
            Code::Compared(code) => (code.previous, code.used.clone()),
        }
    }
}

/// Các mã theo luật màu ô / trang PDF (`histories`).
fn history_codes(records: &[ListRecord]) -> Vec<Code<'_>> {
    histories(records).into_iter().map(Code::History).collect()
}

/// Một nhóm file Excel so trực tiếp (CONTRACT-v5 §1): cùng 実施店パターン, ≥ 2 file (đã bỏ file trùng 作成日時), xếp theo
/// 作成日時 — file đầu là gốc so sánh (`base`), file cuối là bản mới nhất (`latest`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompareGroup {
    pub pattern: String,
    pub files: Vec<String>,
}

/// Gom các file Excel của lượt (`names`: file được dùng) theo 実施店パターン (CONTRACT-v5 §1); nhóm ≥ 2 file → so trực tiếp,
/// file trong nhóm xếp theo 作成日時 (KHÔNG theo thứ tự đính kèm; không có 作成日時 thì đứng đầu, cùng thì theo tên). Nhóm
/// 1 file giữ cách màu ô.
fn compare_groups(names: &[String], records: &[ListRecord]) -> Vec<CompareGroup> {
    let mut groups: BTreeMap<String, Vec<(Option<NaiveDateTime>, String)>> = BTreeMap::new();
    for name in names.iter().filter(|name| is_xlsx_name(name)) {
        let Some(r) = records.iter().find(|r| r.source_file == *name) else { continue };
        let files = groups.entry(r.store_pattern_no.trim().to_string()).or_default();
        if !files.iter().any(|(_, seen)| seen == name) {
            files.push((r.printed_at.map(|t| t.naive), name.clone()));
        }
    }
    groups
        .into_iter()
        .filter(|(_, files)| files.len() >= 2)
        .map(|(pattern, mut files)| {
            files.sort();
            CompareGroup { pattern, files: files.into_iter().map(|(_, name)| name).collect() }
        })
        .collect()
}

/// File Excel trùng lần xuất (CONTRACT-v5 §1): cùng 実施店パターン và cùng 作成日時 với một file đứng trước trong `names` →
/// (file bỏ, file giữ, 作成日時). File không có 作成日時 không xét; khác セール指定コード là hai lần xuất khác (để lượt báo lỗi
/// 「nhiều セール指定コード」 như v4).
fn same_created(names: &[String], records: &[ListRecord]) -> Vec<(String, String, NaiveDateTime)> {
    let mut seen: BTreeMap<(String, String, NaiveDateTime), String> = BTreeMap::new();
    let mut out = Vec::new();
    for name in names.iter().filter(|name| is_xlsx_name(name)) {
        let Some(r) = records.iter().find(|r| r.source_file == *name) else { continue };
        let Some(created) = r.printed_at.map(|t| t.naive) else { continue };
        let key = (r.store_pattern_no.trim().to_string(), list_xlsx::sale_code(r).to_string(), created);
        match seen.get(&key) {
            Some(kept) => out.push((name.clone(), kept.clone(), created)),
            None => {
                seen.insert(key, name.clone());
            }
        }
    }
    out
}

/// Bỏ cửa hàng chưa hoạt động (`store-editions.json` `not_in_use`, người dùng 2026-11-11: 259 藤原 chưa dùng) khỏi lưới
/// của bản ghi: ô của cửa hàng đó không tính ○ hay × (vd ４１土 0141: × hết 郊外小型版 trừ 259 → rời bản, 削除 của bản).
/// Cửa hàng chưa hoạt động còn ○ ghi vào `raw_text` (`UNUSED_SOLD`): bước so trực tiếp chỉ khác ở đó thì 「実施店舗数」 đổi
/// là do cửa hàng này, không báo. Hai dòng 「実施店」 của `raw_text` (số ○ / × và tên cửa hàng ×) ghi lại theo các cửa hàng
/// còn đọc (`list_xlsx::recount_stores`, người dùng 2026-11-30): dữ liệu gửi người kiểm tra không còn ○ / × của cửa hàng bỏ.
fn drop_unused_stores(records: &mut [ListRecord], unused: &[String]) {
    for record in records {
        let sold: Vec<String> = record.stores_all.iter().filter(|s| unused.contains(s) && !record.stores_excluded.contains(*s)).cloned().collect();
        let dropped = record.stores_all.iter().any(|store| unused.contains(store));
        record.stores_all.retain(|store| !unused.contains(store));
        record.stores_excluded.retain(|store| !unused.contains(store));
        if dropped {
            list_xlsx::recount_stores(record, unused);
        }
        if !sold.is_empty() {
            record.raw_text.push_str(&format!("\n{} {UNUSED_SOLD}: {}", list_xlsx::MARK, sold.join("・")));
        }
    }
}

/// Dòng đánh dấu cửa hàng chưa hoạt động còn ○ (`drop_unused_stores`).
const UNUSED_SOLD: &str = "未使用店○";

/// 変更内容 của dòng 削除 vì lưới số mới nhất không còn ô ○ (`compare_codes`): mọi cửa hàng của file đều × → `ALL_GRAY`; còn
/// cửa hàng không đọc (bỏ tích / chưa hoạt động) vẫn ○ trong file → `READ_GRAY` (người dùng 2026-11-30: chỉ đọc 271, một ô
/// × mà ghi 「全店舗×」 là sai — 101 cửa hàng khác của file còn ○).
const ALL_GRAY: &str = "（全店舗×）";
const READ_GRAY: &str = "（読込店舗すべて×）";

/// Mọi cửa hàng của các file trong nhóm (mã → tên theo tiêu đề cột Excel; thiếu tên thì theo `store-editions.json`): 「実施店」
/// của bảng chung xét MỌI cửa hàng của file (CONTRACT-v5 §4), trừ cửa hàng chưa hoạt động (`unused`).
fn group_stores(group: &CompareGroup, cells: &BTreeMap<String, SheetCells>, names: &BTreeMap<String, String>, unused: &[String]) -> Pattern {
    let mut pattern = Pattern { key: String::new(), title: String::new(), sheet: String::new(), stores: BTreeSet::new(), names: BTreeMap::new() };
    for sheet in group.files.iter().filter_map(|name| cells.get(name)) {
        for (code, name) in sheet.stores.iter().filter(|(code, _)| !unused.contains(code)) {
            pattern.stores.insert(code.clone());
            if !name.is_empty() {
                pattern.names.entry(code.clone()).or_insert_with(|| name.clone());
            }
        }
    }
    name_stores(std::slice::from_mut(&mut pattern), names);
    pattern
}

/// Một dòng của 変更内容 khi so trực tiếp (CONTRACT-v5 §4): chữ cố định (追加 「対象外データ」, 削除) hoặc một bước giữa hai
/// file liền nhau có mã (số cũ → số mới, các mục `list_xlsx::compare_items`).
enum Step<'a> {
    Fixed(String),
    Change { previous: &'a ListRecord, current: &'a ListRecord, items: Vec<Item> },
}

impl Step<'_> {
    /// 「枝番 {cũ}→{mới}：{mô tả}」: các mục nối 「／」 (số mới tô 対象外 mà số cũ không → 「対象外データ」 đứng đầu); mục
    /// 「実施店」 theo cửa hàng của `stores` (bảng chung: mọi cửa hàng; bản: cửa hàng của bản — không đổi thì bỏ mục, bỏ xong
    /// không còn mục nào → 「他の版の実施店のみ変更」); không mục nào → 「内容変更なし」.
    fn text(&self, stores: &Pattern) -> String {
        let (previous, current, items) = match self {
            Step::Fixed(text) => return text.clone(),
            Step::Change { previous, current, items } => (*previous, *current, items),
        };
        let mut parts: Vec<String> = Vec::new();
        if current.cancelled && !previous.cancelled {
            parts.push(EXCLUDED_DATA.to_string());
        }
        let mut other_stores = false;
        for item in items {
            match item {
                Item::Text(text) => parts.push(text.clone()),
                Item::Stores => match store_change_text(previous, current, stores) {
                    text if text.is_empty() => other_stores = true,
                    text => parts.push(text),
                },
            }
        }
        let desc = match (parts.is_empty(), other_stores) {
            (false, _) => parts.join("／"),
            (true, true) => "他の版の実施店のみ変更".to_string(),
            (true, false) => "内容変更なし".to_string(),
        };
        format!("枝番 {:02}→{:02}：{desc}", previous.edaban, current.edaban)
    }

    /// Giờ của dòng khi 変更内容 có nhiều dòng: 作成日時 của file mới hơn (`print_time`).
    fn time(&self) -> String {
        match self {
            Step::Change { current, .. } => print_time(current),
            Step::Fixed(_) => String::new(),
        }
    }
}

/// Một mã của nhóm file Excel so trực tiếp (CONTRACT-v5 §3–§5).
struct Compared<'a> {
    kind: &'static str,
    /// 変更 mà không bước nào khác trường, chỉ 枝番 đổi → mục 枝番のみ更新.
    branch_only: bool,
    /// Số mới nhất (削除 vì mã không còn trong file mới nhất: số cuối có) và số của file liền trước có mã.
    latest: &'a ListRecord,
    previous: Option<&'a ListRecord>,
    /// Các số dùng trong 変更内容, cũ → mới (cột リスト, `versions` của review-input).
    used: Vec<&'a ListRecord>,
    lines: Vec<Step<'a>>,
    /// Số quyết định bản (`belongs`): số mới nhất; 削除 → số cuối còn cửa hàng ○ (không có → không ở bản nào).
    deciding: Option<&'a ListRecord>,
    /// Mọi cửa hàng của nhóm (`group_stores`): 「実施店」 của bảng chung.
    stores: &'a Pattern,
}

impl Compared<'_> {
    /// 変更内容 (CONTRACT-v5 §4): một dòng → đúng dòng đó (không giờ); nhiều dòng → mỗi dòng thêm 【MM/DD HH:MM】 (作成日時
    /// của file mới hơn), nối `\n`. `pattern` = bản (mục 実施店 chỉ xét cửa hàng của bản), None = bảng chung.
    fn change(&self, pattern: Option<&Pattern>) -> String {
        let stores = pattern.unwrap_or(self.stores);
        match self.lines.as_slice() {
            [] => String::new(),
            [only] => only.text(stores),
            lines => lines
                .iter()
                .map(|line| match line.time() {
                    time if time.is_empty() => line.text(stores),
                    time => format!("【{time}】{}", line.text(stores)),
                })
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }

    /// Dòng của mã (CONTRACT-v5 §4): các cột theo số mới nhất như `row_of`; リスト = các số dùng trong 変更内容 (cũ trước).
    fn row(&self, pattern: Option<&Pattern>) -> Row {
        let latest = self.latest;
        let (cls, dept) = dept_of(latest);
        Row {
            no: latest.key(),
            key: format!("{}｜{}", latest.key(), list_ref(latest)),
            kind: self.kind,
            dpt: latest.dept_code.trim().to_string(),
            cls,
            dept,
            theme: latest.dept_theme.trim().to_string(),
            maker: latest.maker_or_origin.trim().to_string(),
            name: display_name(latest),
            price: match pattern {
                Some(pattern) => price_for(latest, pattern),
                None => price_text(latest),
            },
            change: self.change(pattern),
            list: self.used.iter().map(|v| list_ref(v)).collect::<Vec<_>>().join("\n"),
            prev_list: self.previous.map(list_ref).unwrap_or_default(),
            section: section_of(&latest.days),
            fields: Vec::new(),
            order: order_of(latest),
        }
    }
}

/// Số Excel còn cửa hàng bán (ít nhất một ô 「○」).
fn sold(record: &ListRecord) -> bool {
    record.stores_all.iter().any(|store| !record.stores_excluded.contains(store))
}

/// Các mã của một nhóm file Excel so trực tiếp (CONTRACT-v5 §3; `records` = bản ghi của các file trong nhóm, mọi dòng;
/// `cells` = giá trị ô của các file, `list_xlsx::read_cells`). Mỗi file một số cho mỗi mã (mã trùng trong một file: dòng
/// sau). Với f1 … fn theo 作成日時:
/// - có ở fn, không có ở f1 → 追加 (変更内容 rỗng); số mới nhất tô 対象外 → 削除 「枝番 {b}：対象外データ」 (người dùng
///   2026-11-04: mã mới mà đã 対象外 cũng là bị xoá; ví dụ 0449, 0456 của 36土);
/// - có ở f1, không có ở fn → 削除 「枝番 {số cuối}：最新のリスト（{作成日時 của fn}）に記載なし」;
/// - có ở cả hai: số của fn tô 対象外 mà một file trước có số không 対象外 → 削除 「枝番 {a}→{b}：対象外データ」 (người
///   dùng 2026-11-04, ví dụ 0181: 00 ở file cũ, 01 対象外 ở file mới); lưới của fn có cửa hàng mà không còn ô ○ (`all_gray`,
///   luật 全店舗グレー của v2) và một file trước có ○ → 削除 「枝番 {a}→{b}：（全店舗×）」 (còn cửa hàng không đọc vẫn ○ trong
///   file → 「（読込店舗すべて×）」, `READ_GRAY`); có bước nào (hai file liền nhau
///   trong các file có mã) khác trường → 変更 — riêng khi MỌI file trước lưới có cửa hàng mà không ô ○ nào còn số mới nhất có ○
///   (không 対象外) → 追加, 変更内容 vẫn ghi các bước (người dùng 2026-11-30: × hết → có ○ là 「追加」, ngược với 「全店舗×」);
///   không bước nào khác trường nhưng 枝番 đổi → 枝番のみ; không gì → không lên bảng;
/// - chỉ có ở file giữa → không lên bảng.
///
/// Ngoài hai luật 削除 theo 対象外 trên, màu ô không đổi loại. Lưới cửa hàng của fn trống hết (không ô ○ / × nào) là
/// lưới không đọc được như v2 — KHÔNG phải 「全店舗×」: mã so như thường (ô trống ≡ × nên ra mục 「実施店：削除 …」) và vào
/// `unread_grid` (「không xét được 削除」) để người dùng kiểm.
fn compare_codes<'a>(group: &CompareGroup, records: &'a [ListRecord], cells: &'a BTreeMap<String, SheetCells>, stores: &'a Pattern) -> Vec<Compared<'a>> {
    let by_file: Vec<BTreeMap<&str, &ListRecord>> =
        group.files.iter().map(|name| records.iter().filter(|r| r.source_file == *name).map(|r| (r.list_no.as_str(), r)).collect()).collect();
    let Some(last_file) = by_file.len().checked_sub(1) else { return Vec::new() };
    let newest = by_file[last_file].values().next().map(|r| print_time(r)).unwrap_or_default();
    let cells_of = |r: &ListRecord| cells.get(&r.source_file).and_then(|sheet| sheet.rows.get(&(r.page_index as u32))).unwrap_or(&list_xlsx::NO_CELLS);
    let codes: BTreeSet<&str> = by_file.iter().flat_map(|file| file.keys().copied()).collect();
    let mut out = Vec::new();
    for code in codes {
        let chain: Vec<(usize, &ListRecord)> = by_file.iter().enumerate().filter_map(|(i, file)| file.get(code).map(|r| (i, *r))).collect();
        let versions: Vec<&ListRecord> = chain.iter().map(|(_, r)| *r).collect();
        let (in_first, in_last) = (chain[0].0 == 0, chain[chain.len() - 1].0 == last_file);
        let latest = versions[versions.len() - 1];
        let previous = versions.len().checked_sub(2).map(|i| versions[i]);
        let base = Compared { kind: KIND_CHANGED, branch_only: false, latest, previous, used: Vec::new(), lines: Vec::new(), deciding: Some(latest), stores };
        let entry = match (in_first, in_last) {
            (false, false) => continue,
            (false, true) if latest.cancelled => Compared {
                kind: KIND_DELETED,
                used: vec![latest],
                lines: vec![Step::Fixed(format!("枝番 {:02}：{EXCLUDED_DATA}", latest.edaban))],
                deciding: versions.iter().rev().find(|v| sold(v)).copied(),
                ..base
            },
            (false, true) => Compared { kind: KIND_ADDED, used: versions.clone(), ..base },
            (true, false) => Compared {
                kind: KIND_DELETED,
                used: vec![latest],
                lines: vec![Step::Fixed(format!("枝番 {:02}：最新のリスト（{newest}）に記載なし", latest.edaban))],
                deciding: versions.iter().rev().find(|v| sold(v)).copied(),
                ..base
            },
            (true, true) if latest.cancelled && versions[..versions.len() - 1].iter().any(|v| !v.cancelled) => {
                let before = previous.unwrap_or(latest);
                Compared {
                    kind: KIND_DELETED,
                    used: vec![before, latest],
                    lines: vec![Step::Fixed(format!("枝番 {:02}→{:02}：{EXCLUDED_DATA}", before.edaban, latest.edaban))],
                    deciding: versions[..versions.len() - 1].iter().rev().find(|v| !v.cancelled && sold(v)).copied(),
                    ..base
                }
            }
            (true, true) if all_gray(latest) && versions[..versions.len() - 1].iter().any(|v| sold(v)) => {
                let before = previous.unwrap_or(latest);
                let reason = if list_xlsx::mark(&latest.raw_text, UNUSED_SOLD).is_some() { READ_GRAY } else { ALL_GRAY };
                Compared {
                    kind: KIND_DELETED,
                    used: vec![before, latest],
                    lines: vec![Step::Fixed(format!("枝番 {:02}→{:02}：{reason}", before.edaban, latest.edaban))],
                    deciding: versions[..versions.len() - 1].iter().rev().find(|v| sold(v)).copied(),
                    ..base
                }
            }
            (true, true) => {
                let (mut lines, mut used, mut fields) = (Vec::new(), Vec::<&ListRecord>::new(), false);
                for pair in versions.windows(2) {
                    let (old, new) = (pair[0], pair[1]);
                    let mut items = list_xlsx::compare_items(old, cells_of(old), new, cells_of(new));
                    if list_xlsx::mark(&old.raw_text, UNUSED_SOLD) != list_xlsx::mark(&new.raw_text, UNUSED_SOLD) {
                        items.retain(|item| !matches!(item, Item::Text(text) if text.starts_with("実施店舗数 ")));
                    }
                    if items.is_empty() && old.edaban == new.edaban {
                        continue;
                    }
                    fields |= !items.is_empty();
                    for v in [old, new] {
                        if !used.iter().any(|u| std::ptr::eq(*u, v)) {
                            used.push(v);
                        }
                    }
                    lines.push(Step::Change { previous: old, current: new, items });
                }
                if lines.is_empty() {
                    continue;
                }
                // Mọi file trước lưới có cửa hàng mà không ô ○ nào, số mới nhất có ○ (không 対象外) → 追加 (ngược với 「全店舗×」).
                let revived = !latest.cancelled && sold(latest) && versions[..versions.len() - 1].iter().all(|v| all_gray(v));
                Compared { kind: if revived { KIND_ADDED } else { KIND_CHANGED }, branch_only: !fields, used, lines, ..base }
            }
        };
        out.push(entry);
    }
    out
}

/// Các dòng của một bảng đang dựng (bảng chung hoặc một bản): mục ngày theo `day_key`, mục 削除, mục 枝番のみ更新.
#[derive(Default)]
struct Placing {
    by_day: BTreeMap<DayKey, Vec<Row>>,
    deleted: Vec<Row>,
    branch_only: Vec<Row>,
}

impl Placing {
    /// Dòng của một mã vào mục của nó (`Code::spot`).
    fn put(&mut self, spot: Spot, row: Row) {
        match spot {
            Spot::Deleted => self.deleted.push(row),
            Spot::BranchOnly => self.branch_only.push(row),
            Spot::Day(key) => self.by_day.entry(key).or_default().push(row),
        }
    }

    /// (mục ngày có dòng theo thứ tự `day_key`, 削除, 枝番のみ更新); trong mỗi mục, dòng xếp theo (リスト番号, 実施店パターン№).
    fn finish(self) -> (Vec<Section>, Vec<Row>, Vec<Row>) {
        let Placing { by_day, mut deleted, mut branch_only } = self;
        let sections: Vec<Section> = by_day
            .into_iter()
            .map(|((_, _, days), mut rows)| {
                rows.sort_by(|a, b| a.order.cmp(&b.order));
                Section { label: section_of(&days), rows }
            })
            .collect();
        deleted.sort_by(|a, b| a.order.cmp(&b.order));
        branch_only.sort_by(|a, b| a.order.cmp(&b.order));
        (sections, deleted, branch_only)
    }
}

/// 差分リスト của mọi bản ghi thô của một 号 (CONTRACT-v2 §2.2): lưới của số mới nhất xám hết → 削除; số đầu tiên là
/// 枝番 00 → 追加, không thì 変更; 変更 mà mọi số đều ×印 → mục 枝番のみ更新; còn lại → mục ngày của số mới nhất. Trong
/// mỗi mục, dòng xếp theo (リスト番号, 実施店パターン№).
pub fn diff_list(records: &[ListRecord]) -> DiffList {
    diff_of(&history_codes(records), store_patterns_of(records.iter()))
}

/// 実施店パターン№ của các bản ghi, xếp theo số mã nhiều → ít (bằng nhau: số nhỏ trước); tiêu đề chỉ ghi số đầu (mẫu 1107:
/// 6510 có 55 mã, 6511 có 2 mã 住 → 「実施店パターン6510」).
fn store_patterns_of<'a>(records: impl Iterator<Item = &'a ListRecord>) -> Vec<String> {
    let mut codes: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for r in records.filter(|r| !r.list_no.is_empty() && !r.store_pattern_no.trim().is_empty()) {
        codes.entry(r.store_pattern_no.trim().to_string()).or_default().insert(r.list_no.as_str());
    }
    let mut store_patterns: Vec<(String, usize)> = codes.into_iter().map(|(p, set)| (p, set.len())).collect();
    store_patterns.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    store_patterns.into_iter().map(|(p, _)| p).collect()
}

/// Bảng chung của các mã (lịch sử theo màu ô / trang PDF và / hoặc so trực tiếp, CONTRACT-v5): mỗi mã một dòng ở mục của
/// nó (`Code::spot`); mã còn hiệu lực mà lưới cửa hàng trống → `unread_grid` (không xét được 削除). Dòng 削除 không vào
/// `unread_grid`: lịch sử chỉ 削除 khi lưới có cửa hàng (`all_gray`); so trực tiếp thì 削除 vì mã không còn trong file Excel
/// mới nhất (không phụ thuộc lưới) hoặc 「全店舗×」 (lưới có cửa hàng).
fn diff_of(codes: &[Code], store_patterns: Vec<String>) -> DiffList {
    let mut table = Placing::default();
    let mut unread_grid = Vec::new();
    for code in codes {
        let latest = code.latest();
        if latest.stores_all.is_empty() && !matches!(code.spot(), Spot::Deleted) {
            unread_grid.push(Unplaced::of(latest));
        }
        table.put(code.spot(), code.row(None));
    }
    let (sections, deleted, branch_only) = table.finish();
    let dpt = DptSummary { analysis: codes.iter().any(|c| matches!(c, Code::Listed(_))), ..DptSummary::of(&sections, &deleted, &branch_only) };
    DiffList { sections, deleted, branch_only, dpt, store_patterns, unread_grid, field_columns: Vec::new() }
}

/// 3 bản của 差分リスト (CONTRACT-v2b: luật chia bản của bản 1, chỉnh theo v2). Mỗi mã (lịch sử như bảng chung) có ở bản P
/// khi:
/// - số mới nhất xám hết (削除): số gần nhất trước đó mà lưới chưa xám hết thuộc P (`belongs`); không có số đó thì mã
///   không có ở bản nào (×印 không còn là 削除, như bảng chung);
/// - còn lại: số mới nhất thuộc P; số liền trước thuộc P mà số mới nhất có cửa hàng của P trên lưới nhưng × hết → mục
///   削除 của P (`left_row`; người dùng 2026-11-10, ví dụ ３７土 0035: × cả 21 cửa hàng 郊外小型版, bản khác vẫn bán).
///
/// Loại / mục / các cột như dòng bảng chung, trừ 金額 = giá của bản (`price_for` trên số mới nhất; dòng 削除: lưới xám hết
/// nên rơi về `price_text`) và 変更内容 thêm 「実施店」 của bản (`change_text_in`).
pub fn editions(records: &[ListRecord], patterns: &[Pattern]) -> Vec<Edition> {
    editions_of(&history_codes(records), patterns)
}

/// Dòng 削除 của bản `pattern` cho mã rời bản (mã không 削除 ở bảng chung): số liền trước thuộc bản, số mới nhất có cửa
/// hàng của bản trên lưới nhưng × hết. 金額 = giá của bản ở số liền trước; 変更内容 「枝番 {trước}→{mới}：実施店（{bản}）全店×」.
/// Lưới số mới nhất không có cửa hàng của bản (lưới chưa đọc được…) → không xét. リスト分析 (không so sánh) → None.
fn left_row(code: &Code, pattern: &Pattern) -> Option<Row> {
    let previous = code.previous()?;
    let latest = code.latest();
    let on_grid = latest.stores_all.iter().any(|store| pattern.stores.contains(store));
    if matches!(code.spot(), Spot::Deleted) || !on_grid || belongs(latest, pattern) || !belongs(previous, pattern) {
        return None;
    }
    Some(Row {
        kind: KIND_DELETED,
        price: price_for(previous, pattern),
        change: format!("枝番 {:02}→{:02}：実施店（{}）全店×", previous.edaban, latest.edaban, pattern.key),
        ..code.row(Some(pattern))
    })
}

/// 3 bản của các mã (CONTRACT-v2b; mã so trực tiếp: CONTRACT-v5 §4 — thành viên / giá như trên, 変更内容 như bảng chung
/// nhưng mục 実施店 chỉ xét cửa hàng của bản).
fn editions_of(codes: &[Code], patterns: &[Pattern]) -> Vec<Edition> {
    let mut tables: Vec<Placing> = patterns.iter().map(|_| Placing::default()).collect();
    for code in codes {
        // Số quyết định bản: dòng 削除 → số gần nhất trước đó còn cửa hàng chưa xám; còn lại → số mới nhất.
        let Some(deciding) = code.deciding() else { continue };
        for (pattern, table) in patterns.iter().zip(tables.iter_mut()) {
            if belongs(deciding, pattern) {
                table.put(code.spot(), code.row(Some(pattern)));
            } else if let Some(row) = left_row(code, pattern) {
                table.put(Spot::Deleted, row);
            }
        }
    }
    patterns
        .iter()
        .zip(tables)
        .map(|(pattern, table)| {
            let (sections, deleted, branch_only) = table.finish();
            Edition { sections, deleted, branch_only, ..Edition::empty(pattern) }
        })
        .collect()
}

/// File đính kèm có vẻ thiếu trang (`list_parser::validate_page_sequences`): vẫn dùng, chỉ cảnh báo. Một mục mỗi file.
#[derive(Clone, Debug, PartialEq)]
pub struct PageWarning {
    pub file: String,
    /// Chữ kiểm `N of M` (tiếng Việt) không kèm tên file, vd 「thiếu trang [2], số trang trùng=0」; file gồm nhiều lượt
    /// in (List ghép tay) thì mỗi lượt thiếu một đoạn 「lượt in of 17: thiếu trang […], …」, nối bằng 「; 」.
    pub detail: String,
}

/// Một file đính kèm không dùng (`inputs.skipped` của result.json): tên file, lý do (tiếng Việt), mã lý do + tham số để
/// màn hình dịch theo ngôn ngữ. Mã: `other_issue` {named} / `page_issue` {printed} / `no_issue` {} / `duplicate_in_batch`
/// {same} / `no_pages` {} / `unreadable` {} / `same_created` {same, created} (file Excel cùng 実施店パターン + 作成日時 với
/// file đính kèm trước, CONTRACT-v5 §1).
#[derive(Clone, Debug, PartialEq)]
pub struct Skip {
    pub file: String,
    pub reason: String,
    pub code: &'static str,
    pub params: Value,
}

impl Skip {
    pub fn new(file: String, reason: String, code: &'static str, params: Value) -> Self {
        Skip { file, reason, code, params }
    }
}

/// Thông tin chung của lần xuất (đầu `result.json`, dòng 1–2 của Excel).
#[derive(Clone, Debug, Default)]
pub struct Meta {
    /// 号: `--issue`, không có thì 号 nội bộ = `MMDD` của ngày 日替 sớm nhất của List Excel (`1107`); rỗng nếu không biết.
    pub issue: String,
    /// セール指定コード của List Excel (`３６土`, đúng chữ của ô); rỗng khi lượt chỉ có List PDF.
    pub sale_code: String,
    pub period: String,
    /// Giờ xuất `YYYY/MM/DD HH:MM` (giờ máy).
    pub generated_at: String,
    /// Mọi file được dùng (file đính kèm theo thứ tự đính kèm, rồi file lấy từ List đã lưu) — `lists.files`.
    pub files: Vec<String>,
    /// File đính kèm được dùng, theo thứ tự đính kèm — `inputs.used`.
    pub attached: Vec<String>,
    /// Lượt in cũ nhất / mới nhất của các file được dùng (`print_span`): nhãn `YO202610211400` của List PDF hoặc
    /// `Excel 10/22 13:04` (作成日時) của List Excel; rỗng nếu không file nào có lượt in.
    pub first: String,
    pub latest: String,
    /// Dấu của lượt in mới nhất trong tên file Excel kết quả (`YO202610231200`, List Excel: `202610301220`); rỗng thì
    /// dùng `latest`.
    pub stamp: String,
    /// File đính kèm không dùng (`inputs.skipped`), theo thứ tự đính kèm.
    pub skipped: Vec<Skip>,
    /// File được dùng nhưng có vẻ thiếu trang (`inputs.page_warnings`).
    pub page_warnings: Vec<PageWarning>,
    /// Các nhóm file Excel so trực tiếp (CONTRACT-v5 §5: `mode` / `compare` của result.json); rỗng = chỉ theo màu ô.
    pub compare: Vec<CompareGroup>,
    /// Lượt リスト分析 (một file, không so sánh): tên báo cáo 「リスト分析」, `format` / `mode` 「analysis」.
    pub analysis: bool,
}

impl Meta {
    /// Tên báo cáo: 「リスト分析」 hoặc 「差分リスト」.
    pub fn report_name(&self) -> &'static str {
        if self.analysis { ANALYSIS_NAME } else { DIFF_NAME }
    }

    /// Tiêu đề A1 (`title_named` với tên báo cáo).
    pub fn title(&self, store_patterns: &[String]) -> String {
        title_named(self.report_name(), &self.label(), store_patterns)
    }

    /// Tên của lượt trong tiêu đề / tên sheet / ô G2 / tên file: セール指定コード của List Excel (`３６土`, CONTRACT-v4
    /// §A.3), không có thì 号 (`1107号`) như trước; không có cả hai (List PDF chạy không `--issue`) → rỗng.
    pub fn label(&self) -> String {
        match (self.sale_code.as_str(), self.issue.as_str()) {
            ("", "") => String::new(),
            ("", issue) => format!("{issue}号"),
            (code, _) => code.to_string(),
        }
    }

    /// `<tên>_差分リスト_<lượt in mới nhất>.xlsx` (`３６土_差分リスト_202610301220.xlsx`, `1107号_差分リスト_YO….xlsx`: dấu
    /// `YO…` của PDF hoặc `yyyymmddHHMM` của Excel; không có lượt in nào: `<tên>_差分リスト.xlsx`; không có tên:
    /// `差分リスト_….xlsx`).
    pub fn xlsx_name(&self) -> String {
        let stamp = if self.stamp.is_empty() { &self.latest } else { &self.stamp };
        let base = match safe_name(&self.label()) {
            label if label.is_empty() => self.report_name().to_string(),
            label => format!("{label}_{}", self.report_name()),
        };
        if stamp.is_empty() { format!("{base}.xlsx") } else { format!("{base}_{stamp}.xlsx") }
    }

    /// Tên sheet 1: `出力_３６土` / `出力_1107号` (không có tên: `出力_差分リスト`), tối đa 31 ký tự như Excel cho phép.
    pub fn sheet(&self) -> String {
        let label = safe_name(&self.label());
        let name = format!("出力_{}", if label.is_empty() { self.report_name() } else { &label });
        name.chars().take(SHEET_NAME_MAX).collect()
    }

    /// Ô G2: 「３６土｜リスト Excel 10/22 13:04 ～ Excel 10/30 12:20（2 ファイル）｜出力 2026/11/02 15:04」 (List PDF:
    /// 「1107号｜リスト YO202610211400 ～ YO202610231200…」; một lượt in → 「リスト YO…」, không có lượt in nào → 「リスト —」;
    /// không có tên → bắt đầu bằng 「リスト」).
    pub fn info_line(&self) -> String {
        let span = match (self.first.as_str(), self.latest.as_str()) {
            ("", "") => "—".to_string(),
            (first, latest) if first == latest || first.is_empty() => latest.to_string(),
            (first, "") => first.to_string(),
            (first, latest) => format!("{first} ～ {latest}"),
        };
        let label = self.label();
        let head = if label.is_empty() { String::new() } else { format!("{label}｜") };
        format!("{head}リスト {span}（{} ファイル）｜出力 {}", self.files.len(), self.generated_at)
    }
}

/// Số ký tự tối đa của tên sheet Excel.
const SHEET_NAME_MAX: usize = 31;

/// Chữ dùng được trong tên file / tên sheet (セール指定コード lấy từ ô của file người dùng): ký tự Windows / Excel không
/// cho (`\ / : * ? " < > | [ ]`, ký tự điều khiển) → `_`.
fn safe_name(text: &str) -> String {
    text.chars().map(|c| if c.is_control() || r#"\/:*?"<>|[]"#.contains(c) { '_' } else { c }).collect()
}

/// Tiêu đề (A1): 「【３６土 差分リスト（実施店パターン6510）】」 / 「【1107号 差分リスト（実施店パターン6510）】」 (`label` =
/// `Meta::label`) — chỉ 実施店パターン№ chính (nhiều mã nhất, số đầu của `store_patterns`) như mẫu của khách; không có số
/// nào → 「【1107号 差分リスト】」; không có tên → 「【差分リスト…】」.
pub fn title_of(label: &str, store_patterns: &[String]) -> String {
    title_named(DIFF_NAME, label, store_patterns)
}

/// `title_of` với tên báo cáo `report` (「差分リスト」 / 「リスト分析」: 「【３６土 リスト分析（実施店パターン6510）】」).
fn title_named(report: &str, label: &str, store_patterns: &[String]) -> String {
    let name = if label.is_empty() { report.to_string() } else { format!("{label} {report}") };
    match store_patterns.first() {
        Some(main) => format!("【{name}（実施店パターン{main}）】"),
        None => format!("【{name}】"),
    }
}

fn row_value(r: &Row) -> Value {
    object([
        ("no", Value::from(r.no.clone())),
        ("key", Value::from(r.key.clone())),
        ("kind", Value::from(r.kind)),
        ("dpt", Value::from(r.dpt.clone())),
        ("cls", Value::from(r.cls.clone())),
        ("dept", Value::from(r.dept.clone())),
        ("theme", Value::from(r.theme.clone())),
        ("maker", Value::from(r.maker.clone())),
        ("name", Value::from(r.name.clone())),
        ("price", Value::from(r.price.clone())),
        ("change", Value::from(r.change.clone())),
        ("list", Value::from(r.list.clone())),
        ("prev_list", Value::from(r.prev_list.clone())),
        ("section", Value::from(r.section.clone())),
        ("fields", Value::from(r.fields.clone())),
    ])
}

/// Điền ô B–AL (`Row::fields`) cho mọi dòng của bảng chung và 3 bản, và tên cột (`DiffList::field_columns`): dòng của file
/// Excel (khoá 「<no>｜<file>・<n>行」) lấy từ dòng đó của file (`paths`: tên file → đường dẫn; mỗi file đọc một lần). Tên
/// cột theo file đầu tiên gặp; file khác tiêu đề → xếp lại theo tên cột (cột không có → trống). File không đọc được → trống
/// (không làm hỏng lượt).
fn fill_fields(diff: &mut DiffList, editions: &mut [Edition], paths: &BTreeMap<String, PathBuf>) {
    let at = |row: &Row| -> Option<(String, u32)> {
        let (file, line) = row.key.split_once('｜')?.1.rsplit_once('・')?;
        Some((file.to_string(), line.strip_suffix('行')?.parse().ok()?))
    };
    let mut books: BTreeMap<String, list_xlsx::FieldTable> = BTreeMap::new();
    let mut columns: Vec<String> = Vec::new();
    let tables = std::iter::once((&mut diff.sections, &mut diff.deleted, &mut diff.branch_only))
        .chain(editions.iter_mut().map(|e| (&mut e.sections, &mut e.deleted, &mut e.branch_only)));
    for (sections, deleted, branch_only) in tables {
        for row in sections.iter_mut().flat_map(|s| s.rows.iter_mut()).chain(deleted.iter_mut()).chain(branch_only.iter_mut()) {
            let Some((file, line)) = at(row).filter(|(file, _)| is_xlsx_name(file)) else { continue };
            let book = books.entry(file.clone()).or_insert_with(|| paths.get(&file).and_then(|p| list_xlsx::row_fields(p).ok()).unwrap_or_default());
            let Some(cells) = book.rows.get(&line) else { continue };
            if columns.is_empty() {
                columns = book.labels.clone();
            }
            row.fields = if book.labels == columns {
                cells.clone()
            } else {
                columns.iter().map(|label| book.labels.iter().position(|l| l == label).map(|i| cells[i].clone()).unwrap_or_default()).collect()
            };
        }
    }
    diff.field_columns = columns;
}

/// `counts` của リスト分析 (bảng chung / một bản): {追加, 変更, なし, 削除, 合計} — 合計 = số dòng ở các mục ngày.
fn analysis_counts(sections: &[Section], deleted: &[Row]) -> Value {
    let rows = || sections.iter().flat_map(|s| &s.rows);
    let n = |kind: &str| Value::from(rows().filter(|r| r.kind == kind).count());
    object([(KIND_ADDED, n(KIND_ADDED)), (KIND_CHANGED, n(KIND_CHANGED)), (KIND_NONE, n(KIND_NONE)), (KIND_DELETED, Value::from(deleted.len())), (TOTAL, Value::from(rows().count()))])
}

/// `counts` của bảng chung / một bản: {追加, 変更, 削除, 枝番のみ}.
fn counts_value((added, changed, deleted, branch_only): (usize, usize, usize, usize)) -> Value {
    object([(KIND_ADDED, Value::from(added)), (KIND_CHANGED, Value::from(changed)), (KIND_DELETED, Value::from(deleted)), (BRANCH_ONLY, Value::from(branch_only))])
}

fn sections_value(sections: &[Section]) -> Value {
    Value::Array(sections.iter().map(|s| object([("label", Value::from(s.label.clone())), ("rows", Value::Array(s.rows.iter().map(row_value).collect()))])).collect())
}

/// `result.json` schema 2 (CONTRACT-v2 §4): thông tin chung (+ `sale_code`, CONTRACT-v4), `lists` (mọi file được dùng),
/// `inputs` (file đính kèm), `mode` + `compare` (CONTRACT-v5 §5: `compare` khi có nhóm file Excel so trực tiếp, không thì
/// `color`; mỗi nhóm `pattern`, `files` theo 作成日時, `base`, `latest`), `list_db` (null khi tắt), `counts`, các mục ngày
/// có dòng, `deleted`, `branch_only`, `dpt_summary`, 3 bản (`editions`, CONTRACT-v2b), `unread_grid` (luôn có, thường
/// rỗng) và tên file Excel.
pub fn result_value(meta: &Meta, diff: &DiffList, editions: &[Edition], list_db: Value) -> Value {
    let rows = |rows: &[Row]| Value::Array(rows.iter().map(row_value).collect());
    let group = |g: &CompareGroup| {
        let end = |name: Option<&String>| Value::from(name.cloned().unwrap_or_default());
        object([("pattern", Value::from(g.pattern.clone())), ("files", Value::from(g.files.clone())), ("base", end(g.files.first())), ("latest", end(g.files.last()))])
    };
    object([
        ("schema", Value::from(SCHEMA)),
        ("format", Value::from(if meta.analysis { FORMAT_ANALYSIS } else { FORMAT })),
        ("issue", Value::from(meta.issue.clone())),
        ("sale_code", Value::from(meta.sale_code.clone())),
        ("period", Value::from(meta.period.clone())),
        ("generated_at", Value::from(meta.generated_at.clone())),
        ("title", Value::from(meta.title(&diff.store_patterns))),
        ("sheet", Value::from(meta.sheet())),
        ("store_patterns", Value::from(diff.store_patterns.clone())),
        (
            "lists",
            object([
                ("sources", Value::from(meta.files.len())),
                ("first", Value::from(meta.first.clone())),
                ("latest", Value::from(meta.latest.clone())),
                ("files", Value::from(meta.files.clone())),
            ]),
        ),
        ("inputs", inputs_value(meta)),
        ("mode", Value::from(if meta.analysis { MODE_ANALYSIS } else if meta.compare.is_empty() { MODE_COLOR } else { MODE_COMPARE })),
        ("compare", Value::Array(meta.compare.iter().map(group).collect())),
        ("list_db", list_db),
        ("counts", if meta.analysis { analysis_counts(&diff.sections, &diff.deleted) } else { counts_value(diff.counts()) }),
        ("sections", sections_value(&diff.sections)),
        ("deleted", rows(&diff.deleted)),
        ("branch_only", rows(&diff.branch_only)),
        ("dpt_summary", diff.dpt.as_value()),
        ("editions", Value::Array(editions.iter().map(|e| e.as_value(meta.analysis)).collect())),
        ("unread_grid", Value::Array(diff.unread_grid.iter().map(|u| object([("no", Value::from(u.no.clone())), ("name", Value::from(u.name.clone()))])).collect())),
        ("xlsx", Value::from(meta.xlsx_name())),
        ("field_columns", Value::from(diff.field_columns.clone())),
    ])
}

/// `inputs` của result.json: `used` = tên file đính kèm được dùng (theo thứ tự đính kèm); `skipped` = file không dùng,
/// mỗi file `name`, `reason` (tiếng Việt), `code` + `params` để màn hình dịch (`other_issue` {named} / `page_issue`
/// {printed} / `no_issue` {} / `duplicate_in_batch` {same} / `no_pages` {} / `unreadable` {} / `same_created` {same,
/// created}); `page_warnings` = file vẫn dùng nhưng có vẻ thiếu trang (`file`, `detail`).
fn inputs_value(meta: &Meta) -> Value {
    object([
        ("used", Value::from(meta.attached.clone())),
        (
            "skipped",
            Value::Array(
                meta.skipped
                    .iter()
                    .map(|s| object([("name", Value::from(s.file.clone())), ("reason", Value::from(s.reason.clone())), ("code", Value::from(s.code)), ("params", s.params.clone())]))
                    .collect(),
            ),
        ),
        (
            "page_warnings",
            Value::Array(meta.page_warnings.iter().map(|w| object([("file", Value::from(w.file.clone())), ("detail", Value::from(w.detail.clone()))])).collect()),
        ),
    ])
}

/// `--issue`: chỉ nhận 3–5 chữ số.
pub fn valid_issue(issue: &str) -> bool {
    (3..=5).contains(&issue.len()) && issue.chars().all(|c| c.is_ascii_digit())
}

/// Kỳ in trên mỗi trang List (`１１／２１号土曜セール食` → 11/21), sau NFKC.
static PAGE_ISSUE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(?P<month>\d{1,2})/(?P<day>\d{1,2})号").unwrap());

/// Các kỳ (tháng, ngày) in trên trang List của các bản ghi.
fn printed_issues<'a>(records: impl Iterator<Item = &'a ListRecord>) -> BTreeSet<(u32, u32)> {
    records
        .filter_map(|r| PAGE_ISSUE_RE.captures(&nfkc(&r.raw_text)).and_then(|m| Some((m["month"].parse().ok()?, m["day"].parse().ok()?))))
        .collect()
}

/// `1121` ↔ 11/21, `1017` ↔ 10/17 (hai số cuối là ngày).
fn issue_is(issue: &str, (month, day): (u32, u32)) -> bool {
    let split = issue.len().saturating_sub(2);
    issue[..split].parse::<u32>().ok() == Some(month) && issue[split..].parse::<u32>().ok() == Some(day)
}

/// File List Excel có thuộc 号 không (CONTRACT-v3 §3; Excel không in 号, tên file không mang 号): ngày 日替 sớm nhất của
/// các dòng phải là ngày của 号 (ngày 1); khác → `page_issue` 「日替 trong file bắt đầu 11/14, không phải kỳ 1107」. Không
/// dòng nào có 日替 → không kiểm được, vẫn dùng.
fn excel_belongs<'a>(issue: &str, records: impl Iterator<Item = &'a ListRecord>) -> Result<(), (String, &'static str, Value)> {
    let Some(first) = list_xlsx::first_day(records) else { return Ok(()) };
    if issue_is(issue, (first.month(), first.day())) {
        return Ok(());
    }
    let shown = format!("{}/{}", first.month(), first.day());
    let reason = format!("日替 trong file bắt đầu {shown}, không phải kỳ {issue}");
    Err((reason, "page_issue", object([("printed", Value::from(vec![format!("日替 {shown}")]))])))
}

/// File đính kèm có thuộc 号 không, theo tên file (`1121号YO…`) và kỳ in trên trang List; Err = (lý do, mã, tham số).
/// File mà cả tên lẫn trang không cho thấy đúng 号, hoặc trang in 号 khác, thì không dùng (kết quả chỉ tính trên List
/// của đúng 号).
fn upload_belongs(issue: &str, named: &str, printed: &BTreeSet<(u32, u32)>) -> Result<(), (String, &'static str, Value)> {
    let on_page = printed.iter().any(|&p| issue_is(issue, p));
    if !printed.is_empty() && !on_page {
        let shown: Vec<String> = printed.iter().map(|(m, d)| format!("{m}/{d}号")).collect();
        let reason = format!("trang List ghi kỳ {}, không phải kỳ {issue}", shown.join("・"));
        return Err((reason, "page_issue", object([("printed", Value::from(shown))])));
    }
    if named.is_empty() && !on_page {
        let reason = format!("không xác định được kỳ: tên file không có 「{issue}号YO…」 và trang List không ghi kỳ");
        return Err((reason, "no_issue", Value::Object(Default::default())));
    }
    Ok(())
}

/// Lượt không có file đính kèm (và không bật List đã lưu) thì không chạy (người dùng chốt 2026-10-27).
pub const NO_FILES: &str = "Cần ít nhất một file List (PDF / Excel) đính kèm";

/// `--list-db` mà không có `--issue`: List đã lưu theo kỳ cần biết kỳ.
pub const LIST_DB_NEEDS_ISSUE: &str = "--list-db cần --issue (List đã lưu theo kỳ)";

/// `--list-db` mà kỳ chưa có List đã lưu và không có file đính kèm.
fn no_saved_lists(issue: &str) -> String {
    format!("Chưa có List đã lưu cho kỳ {issue} và không có file List đính kèm")
}

/// Một file đính kèm còn lại sau bước lọc: thứ tự đính kèm, đường dẫn, tên file (= `source_file` của bản ghi), 号 trong
/// tên file (rỗng nếu tên không mang 号).
#[derive(Clone, Debug, PartialEq)]
struct Attached {
    index: usize,
    path: PathBuf,
    name: String,
    named: String,
}

/// Bước 1, chưa đọc PDF: tên file mang 号 khác `issue` → không đọc (`other_issue` {named}; không có `--issue` thì không
/// kiểm); cùng nội dung (sha256) với một
/// file đính kèm trước đó trong lượt → bỏ bản sau (`duplicate_in_batch` {same: tên file đã dùng}). Hai file khác nội
/// dung mà cùng tên thì báo lỗi: tên file là `source_file` của bản ghi nên không tách được bản ghi của hai file.
/// 号 trong tên qua NFKC (「１１０７号YO….pdf」 → 1107) để so được với `--issue` (chữ số ASCII); màn hình cũng NFKC tên.
/// File Excel không mang 号 trong tên (`３６土6510102213 1.xlsx`) là bình thường: kiểm 号 sau khi đọc (`excel_belongs`).
fn screen_files(issue: Option<&str>, files: &[PathBuf]) -> Result<(Vec<Attached>, Vec<(usize, Skip)>), String> {
    let mut kept: Vec<(Attached, String)> = Vec::new();
    let mut skipped: Vec<(usize, Skip)> = Vec::new();
    for (index, path) in files.iter().enumerate() {
        let name = file_name(&path.to_string_lossy());
        let named = nfkc(&crate::datapaths::list_file_issue(path));
        if let Some(issue) = issue
            && !named.is_empty()
            && named != issue
        {
            skipped.push((index, Skip::new(name, format!("tên file không thuộc kỳ {issue}"), "other_issue", object([("named", Value::from(named))]))));
            continue;
        }
        let sha = sha256_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some((first, _)) = kept.iter().find(|(_, seen)| *seen == sha) {
            let reason = format!("trùng nội dung với {} trong lượt này", first.name);
            skipped.push((index, Skip::new(name, reason, "duplicate_in_batch", object([("same", Value::from(first.name.clone()))]))));
            continue;
        }
        if kept.iter().any(|(other, _)| other.name == name) {
            return Err(format!("Hai file List đính kèm cùng tên {name} nhưng khác nội dung; đổi tên một file rồi chạy lại"));
        }
        kept.push((Attached { index, path: path.clone(), name, named }, sha));
    }
    Ok((kept.into_iter().map(|(attached, _)| attached).collect(), skipped))
}

/// Các file đính kèm được dùng của lượt và bản ghi của chúng.
#[derive(Debug, Default)]
struct Selection {
    used: Vec<Attached>,
    skipped: Vec<(usize, Skip)>,
    records: Vec<ListRecord>,
    page_warnings: Vec<PageWarning>,
}

/// Bộ đọc List: đường dẫn → bản ghi thô (`read_lists`: PDF qua `parse_list_sources`, Excel qua `list_xlsx`; test thay
/// bằng bản ghi dựng sẵn).
type Reader<'a> = &'a dyn Fn(&[PathBuf]) -> Result<Vec<ListRecord>, String>;

/// Bộ đọc của lượt (CONTRACT-v3 §3): file `.xlsx` → bộ đọc Excel (`list_xlsx::read_list_xlsx`, không cần 号: ngày 日替 tính
/// sau, `list_xlsx::set_days`), file khác → `parse_list_sources` như trước (cả lô PDF một lần ODL).
fn read_lists(paths: &[PathBuf]) -> Result<Vec<ListRecord>, String> {
    let (excel, pdf): (Vec<PathBuf>, Vec<PathBuf>) = paths.iter().cloned().partition(|p| is_xlsx_name(&p.to_string_lossy()));
    let mut records = if pdf.is_empty() { Vec::new() } else { crate::list_parser::parse_list_sources(&pdf, true)? };
    for path in &excel {
        records.extend(list_xlsx::read_list_xlsx(path)?);
    }
    Ok(records)
}

/// Bản ghi đọc từ List PDF (kiểm `N of M` chỉ có nghĩa với trang PDF; bản ghi Excel là dòng của sheet).
fn pdf_records(records: &[ListRecord]) -> Vec<ListRecord> {
    records.iter().filter(|r| !is_excel(r)).cloned().collect()
}

/// Đọc List của các file còn lại sau bước lọc (`read` = `read_lists`): các file PDF đọc chung một lần ODL. Một PDF hỏng
/// làm cả lần đó lỗi (ODL chỉ nêu tên tạm `doc-00N.pdf`) thì đọc lại từng file: file đọc lỗi → `unreadable` mang tên
/// file của người dùng, các file khác vẫn dùng. File Excel đọc riêng từng file (không qua ODL, một file Excel hỏng không
/// làm đọc lại cả lô PDF). Trả (file đọc được theo thứ tự đính kèm, file bỏ, bản ghi).
fn read_attached(kept: Vec<Attached>, read: Reader) -> (Vec<Attached>, Vec<(usize, Skip)>, Vec<ListRecord>) {
    let (excel, kept): (Vec<Attached>, Vec<Attached>) = kept.into_iter().partition(|a| is_xlsx_name(&a.name));
    let (mut ok, mut skipped, mut records) = (Vec::new(), Vec::new(), Vec::new());
    let mut batch_read = false;
    if kept.len() > 1 {
        let paths: Vec<PathBuf> = kept.iter().map(|a| a.path.clone()).collect();
        if let Ok(own) = read(&paths) {
            records = own;
            batch_read = true;
        }
    }
    let one_by_one = if batch_read {
        ok.extend(kept);
        excel
    } else {
        kept.into_iter().chain(excel).collect()
    };
    for attached in one_by_one {
        match read(std::slice::from_ref(&attached.path)) {
            Ok(own) => {
                records.extend(own);
                ok.push(attached);
            }
            Err(e) => {
                // Đọc riêng một file nên tên tạm của ODL là doc-001.pdf; đường dẫn của máy chủ cũng thay bằng tên file.
                let detail = e.replace(&attached.path.display().to_string(), &attached.name).replace("doc-001.pdf", &attached.name);
                let reason = if is_xlsx_name(&attached.name) {
                    format!("không đọc được file Excel (hỏng hoặc không phải List Excel CEMGCSVXLS): {detail}")
                } else {
                    format!("không đọc được file PDF (hỏng hoặc không phải List): {detail}")
                };
                skipped.push((attached.index, Skip::new(attached.name, reason, "unreadable", Value::Object(Default::default()))));
            }
        }
    }
    ok.sort_by_key(|a| a.index);
    (ok, skipped, records)
}

/// Bước 2, sau khi đọc: file không có bản ghi List nào → `no_pages` (xét trước, nên file không phải List mà tên không
/// mang 号 vẫn báo đúng lý do này); file mà trang List in 号 khác / không xác định được 号 (`upload_belongs`) →
/// `page_issue` / `no_issue` (file Excel: theo ngày 日替, `excel_belongs`; không có `--issue` thì không kiểm). Chỉ giữ bản
/// ghi của file được dùng; file PDF được dùng mà kiểm `N of M` thấy thiếu trang vẫn dùng, chỉ cảnh báo (`page_warnings`;
/// file Excel không kiểm).
fn select_used(issue: Option<&str>, kept: Vec<Attached>, mut records: Vec<ListRecord>) -> Selection {
    let mut selection = Selection::default();
    for attached in kept {
        let own = || records.iter().filter(|r| r.source_file == attached.name);
        let belongs = || match issue {
            None => Ok(()),
            Some(issue) if is_xlsx_name(&attached.name) => excel_belongs(issue, own()),
            Some(issue) => upload_belongs(issue, &attached.named, &printed_issues(own())),
        };
        if own().next().is_none() {
            selection.skipped.push((attached.index, Skip::new(attached.name, "không đọc được trang List nào".into(), "no_pages", Value::Object(Default::default()))));
        } else if let Err((reason, code, params)) = belongs() {
            selection.skipped.push((attached.index, Skip::new(attached.name, reason, code, params)));
        } else {
            selection.used.push(attached);
        }
    }
    let used: BTreeSet<&str> = selection.used.iter().map(|a| a.name.as_str()).collect();
    records.retain(|r| used.contains(r.source_file.as_str()));
    let checks = crate::list_parser::validate_page_sequences(&pdf_records(&records));
    for attached in &selection.used {
        let details: Vec<String> = checks.iter().filter_map(|check| page_check_detail(check, &attached.name)).collect();
        if !details.is_empty() {
            selection.page_warnings.push(PageWarning { file: attached.name.clone(), detail: details.join("; ") });
        }
    }
    selection.records = records;
    selection
}

/// Bước 3 (CONTRACT-v5 §1): file Excel đính kèm cùng 実施店パターン + cùng 作成日時 với một file đính kèm trước (cùng một
/// lần xuất) → coi là một: giữ file trước, bỏ file sau (`same_created` {same, created}) cùng bản ghi / cảnh báo của nó.
fn drop_same_created(selection: &mut Selection) -> Vec<(usize, Skip)> {
    let names: Vec<String> = selection.used.iter().map(|a| a.name.clone()).collect();
    let mut skipped = Vec::new();
    for (dropped, kept, created) in same_created(&names, &selection.records) {
        let Some(index) = selection.used.iter().find(|a| a.name == dropped).map(|a| a.index) else { continue };
        let time = created.format("%m/%d %H:%M").to_string();
        let reason = format!("cùng 作成日時 {time} và 実施店パターン với {kept} (cùng một lần xuất): chỉ dùng một file");
        skipped.push((index, Skip::new(dropped.clone(), reason, "same_created", object([("same", Value::from(kept)), ("created", Value::from(time))]))));
        selection.used.retain(|a| a.name != dropped);
        selection.records.retain(|r| r.source_file != dropped);
        selection.page_warnings.retain(|w| w.file != dropped);
    }
    skipped
}

/// Một dòng kiểm `N of M` của file `name` (`<tên>: thiếu trang [2], …` hoặc `<tên> (lượt in of 9): thiếu trang …`) bỏ
/// tên file: `thiếu trang [2], …` / `lượt in of 9: thiếu trang …`; dòng của file khác → None.
fn page_check_detail(check: &str, name: &str) -> Option<String> {
    let rest = check.strip_prefix(name)?;
    if let Some(text) = rest.strip_prefix(':') {
        return Some(text.trim().to_string());
    }
    let (batch, text) = rest.strip_prefix(" (")?.split_once("):")?;
    Some(format!("{batch}: {}", text.trim()))
}

/// File không dùng của các bước (lọc tên / nội dung, đọc, sau khi đọc) xếp lại theo thứ tự đính kèm.
fn in_attach_order(parts: impl IntoIterator<Item = Vec<(usize, Skip)>>) -> Vec<Skip> {
    let mut all: Vec<(usize, Skip)> = parts.into_iter().flatten().collect();
    all.sort_by_key(|(index, _)| *index);
    all.into_iter().map(|(_, skip)| skip).collect()
}

/// Lượt in của một file được dùng (CONTRACT-v3 §3): (khoá xếp `yyyymmddHHMM`, nhãn ở ô G2 / `lists.first|latest`, dấu
/// trong tên file Excel kết quả). List PDF: dấu `YO<yyyymmddHHMM>` trong tên file (`list_db::print_key`) → nhãn và dấu
/// `YO202610221200`; List Excel: 作成日時 của file (`created`) → nhãn `Excel 10/22 13:04`, dấu `202610221304`. Không có
/// → None.
fn lot(name: &str, created: &BTreeMap<String, PyDateTime>) -> Option<(String, String, String)> {
    if is_xlsx_name(name) {
        let time = created.get(name)?.naive;
        let key = time.format("%Y%m%d%H%M").to_string();
        return Some((key.clone(), format!("Excel {}", time.format("%m/%d %H:%M")), key));
    }
    print_key(name).map(|key| (key.clone(), format!("YO{key}"), format!("YO{key}")))
}

/// Lượt in cũ nhất và mới nhất của các file được dùng (`lot`): (nhãn đầu, nhãn cuối, dấu của lượt mới nhất cho tên file
/// Excel); rỗng nếu không file nào có lượt in.
fn print_span(names: &[String], created: &BTreeMap<String, PyDateTime>) -> (String, String, String) {
    let lots: BTreeSet<(String, String, String)> = names.iter().filter_map(|name| lot(name, created)).collect();
    let first = lots.first().map(|(_, label, _)| label.clone()).unwrap_or_default();
    match lots.last() {
        Some((_, label, stamp)) => (first, label.clone(), stamp.clone()),
        None => (first, String::new(), String::new()),
    }
}

/// Kỳ thường gặp nhất (`11/21(土)～11/24(火)`) trong các bản ghi; hoà thì lấy kỳ gặp sau cùng.
fn issue_period(records: &[ListRecord]) -> String {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (index, record) in records.iter().enumerate() {
        let period = record.period.trim();
        if !period.is_empty() {
            let entry = counts.entry(period).or_insert((0, 0));
            *entry = (entry.0 + 1, index);
        }
    }
    counts.into_iter().max_by_key(|(_, rank)| *rank).map(|(period, _)| period.to_string()).unwrap_or_default()
}

/// Kết quả một lần chạy `list-alloc`.
#[derive(Debug)]
pub struct RunOutput {
    pub result: Value,
    pub json_path: PathBuf,
    pub xlsx_path: PathBuf,
    pub diff: DiffList,
    /// 3 bản (日常版 / 郊外小型版 / 毎日来店型版), thứ tự `PATTERNS`.
    pub editions: Vec<Edition>,
    /// Trang List (PDF) không dùng vì mã thuộc một nhóm file Excel so trực tiếp (lượt trộn, chỉ từ dòng lệnh; CONTRACT-v5):
    /// 「6510/0024-03（1107号YO202610221200.pdf・12ページ）」. Lệnh `list-alloc` in cảnh báo; không ghi vào result.json.
    pub replaced_by_excel: Vec<String>,
}

/// List đã lưu dùng thêm trong lượt `--list-db`: kết quả gộp (`list_db::expand_with`), tên + bản ghi của các file lấy
/// từ kho.
struct Stored {
    expansion: Expansion,
    names: Vec<String>,
    records: Vec<ListRecord>,
}

/// `result.json.list_db` (CONTRACT-v2 §5): những gì lượt này dùng từ kho và lưu vào kho. `replaced` gộp file đã lưu bị
/// file đính kèm cùng lượt in thay (lúc gộp và lúc lưu, bỏ trùng); lỗi lưu không làm hỏng kết quả, ghi ở `error`.
fn list_db_value(expansion: &Expansion, saved: &Result<SaveOutcome, String>, sources: usize) -> Value {
    let pairs = |items: &[(String, String)], a: &str, b: &str| Value::Array(items.iter().map(|(x, y)| object([(a, Value::from(x.clone())), (b, Value::from(y.clone()))])).collect());
    let mut replaced = expansion.replaced.clone();
    let (added, skipped, error) = match saved {
        Ok(outcome) => {
            for pair in &outcome.replaced {
                if !replaced.contains(pair) {
                    replaced.push(pair.clone());
                }
            }
            (outcome.added.clone(), outcome.skipped.clone(), Value::Null)
        }
        Err(e) => (Vec::new(), Vec::new(), Value::from(e.clone())),
    };
    object([
        ("enabled", Value::from(true)),
        ("empty_before", Value::from(expansion.empty_db)),
        ("from_db", Value::from(expansion.from_db.clone())),
        ("attached_already_saved", Value::from(expansion.attached_already_saved.clone())),
        ("replaced", pairs(&replaced, "old", "new")),
        ("kept_over_partial", pairs(&expansion.kept_over_partial, "kept", "dropped")),
        ("saved", Value::from(added)),
        ("save_skipped", pairs(&skipped, "file", "reason")),
        ("rejected", pairs(&expansion.rejected, "file", "reason")),
        ("sources", Value::from(sources)),
        ("error", error),
    ])
}

/// `list-alloc`: lọc file đính kèm (tên mang 号 khác, trùng nội dung) → đọc List (PDF thô, R26, hoặc Excel; file đọc lỗi
/// bỏ riêng) → bỏ file không có trang List / không thuộc 号 → ngày 日替 của List Excel (`list_xlsx::set_days`) → (`store`
/// có, tức `--list-db`) gộp List đã lưu của kỳ → セール指定コード (một mã mỗi lượt) → file Excel cùng 実施店パターン ≥ 2 file
/// (bỏ file trùng 作成日時) so trực tiếp giá trị ô (`compare_codes`, CONTRACT-v5), còn lại lọc dòng Excel không đổi trong
/// lần xuất (`list_xlsx::keep_changed`) → tính 差分リスト (`diff_of`) và 3 bản (`editions_of`, cửa hàng theo bản từ `table` =
/// `store-editions.json`) → (`--list-db`) lưu file đính kèm được dùng vào kho → ghi `result.json` + Excel vào `out_dir`.
/// `issue` = `--issue` (không bắt buộc, CONTRACT-v4 §A.1): không có thì không kiểm file thuộc 号, ngày 1 của 日替 = ngày 日替
/// sớm nhất của các file Excel; `--list-db` cần `issue`. Không `--list-db` thì không đọc / ghi kho; chạy lại cùng các file
/// cho cùng kết quả.
pub fn run(table: Option<&StoreEditions>, issue: Option<&str>, files: &[PathBuf], out_dir: &Path, store: Option<&SnapshotStore>) -> Result<RunOutput, String> {
    run_with(table, issue, files, out_dir, store, &read_lists)
}

/// `run` với bộ đọc List truyền vào (test thay ODL bằng bản ghi dựng sẵn).
fn run_with(table: Option<&StoreEditions>, issue: Option<&str>, files: &[PathBuf], out_dir: &Path, store: Option<&SnapshotStore>, read: Reader) -> Result<RunOutput, String> {
    run_in(table, issue, files, out_dir, store, read, false)
}

/// 「リスト分析」 (người dùng 2026-11-06): đúng một file List Excel, không 号 / không kho; mọi mã của file (số mới nhất
/// của mỗi mã, KHÔNG bỏ dòng không đổi như cách màu ô) chia vào mục ngày / 3 bản như 差分リスト, loại dòng = 状態 của
/// file (`listed_kind`), số mới nhất 対象外 → mục 対象外. Ghi result.json (`format` 「analysis」) + Excel như `run`.
pub fn analyze(table: Option<&StoreEditions>, files: &[PathBuf], out_dir: &Path) -> Result<RunOutput, String> {
    analyze_with(table, files, out_dir, &read_lists)
}

fn analyze_with(table: Option<&StoreEditions>, files: &[PathBuf], out_dir: &Path, read: Reader) -> Result<RunOutput, String> {
    match files {
        [file] if is_xlsx_name(&file_name(&file.to_string_lossy())) => run_in(table, None, files, out_dir, None, read, true),
        _ => Err(ANALYSIS_ONE_FILE.to_string()),
    }
}

/// `run_with` / `analyze_with` (`analyze` = リスト分析).
fn run_in(table: Option<&StoreEditions>, issue: Option<&str>, files: &[PathBuf], out_dir: &Path, store: Option<&SnapshotStore>, read: Reader, analyze: bool) -> Result<RunOutput, String> {
    if let Some(issue) = issue
        && !valid_issue(issue)
    {
        return Err(format!("号 không hợp lệ: {issue:?} (chỉ nhận 3–5 chữ số)"));
    }
    let has_saved = match (store, issue) {
        (Some(store), Some(issue)) => ListDb::load(store, issue)?.is_some_and(|db| !db.sources.is_empty()),
        (Some(_), None) => return Err(LIST_DB_NEEDS_ISSUE.to_string()),
        (None, _) => false,
    };
    // Không file đính kèm: chỉ chạy được khi bật List đã lưu và kỳ đã có file trong kho.
    match (files.is_empty(), store.is_some(), has_saved) {
        (true, false, _) => return Err(NO_FILES.to_string()),
        (true, true, false) => return Err(no_saved_lists(issue.unwrap_or_default())),
        _ => {}
    }
    // Bảng cửa hàng theo bản bắt buộc như bản 1: thiếu bảng thì không chạy (không ra kết quả thiếu 3 bản mà không báo).
    let table = table.ok_or_else(|| "Không tìm thấy list-alloc-stores.json (bảng cửa hàng của 掲載商品リスト)".to_string())?;
    let mut patterns = patterns_from(table)?;
    for pattern in &mut patterns {
        pattern.stores.retain(|store| !table.not_in_use.contains(store));
    }
    let shop_names = store_names();
    name_stores(&mut patterns, &shop_names);
    if let Some(missing) = files.iter().find(|p| !p.is_file()) {
        return Err(format!("Không thấy file List: {}", missing.display()));
    }
    let (kept, screened) = screen_files(issue, files)?;
    let (read_ok, unreadable, records) = read_attached(kept, read);
    let mut selection = select_used(issue, read_ok, records);
    let same_time = drop_same_created(&mut selection);
    let skipped = in_attach_order([screened, unreadable, std::mem::take(&mut selection.skipped), same_time]);
    // Ngày 日替 của List Excel: ngày 1 = ngày của 号; không có `--issue` thì ngày 日替 sớm nhất của các file Excel được dùng
    // (không có List đã lưu khi không có 号), `MMDD` của ngày đó là 号 nội bộ (rỗng: không có ngày nào, mọi dòng 通し).
    let first_day = list_xlsx::set_days(&mut selection.records, issue);
    let issue_code = match issue {
        Some(issue) => issue.to_string(),
        None => first_day.map(|day| day.format("%m%d").to_string()).unwrap_or_default(),
    };
    let mut stored: Option<Stored> = None;
    if let (Some(store), Some(issue), true) = (store, issue, has_saved || !selection.used.is_empty()) {
        // File đính kèm đã đọc rồi: bộ đọc của bước gộp (chỉ để kiểm `N of M`) trả lại đúng các bản ghi đó — chỉ bản ghi
        // PDF (file Excel không có `N of M`, không bao giờ là file thiếu trang).
        let attached: Vec<PathBuf> = selection.used.iter().map(|a| a.path.clone()).collect();
        let own = &selection.records;
        let again = |paths: &[PathBuf]| -> Result<Vec<ListRecord>, String> {
            let names: BTreeSet<String> = paths.iter().map(|p| file_name(&p.to_string_lossy())).collect();
            Ok(own.iter().filter(|r| names.contains(&r.source_file) && !is_excel(r)).cloned().collect())
        };
        let mut expansion = crate::list_db::expand_with(store, issue, &attached, &again)?;
        // Kho chưa có file nào (expand trả sớm) vẫn có thể còn file từng bị loại vì thiếu trang: báo lại như khi kho có file.
        if expansion.empty_db {
            if let Ok(Some(db)) = ListDb::load(store, issue) {
                expansion.rejected = db.rejected.iter().map(|m| (m.name.clone(), m.reason.clone())).collect();
            }
        }
        // File đính kèm thiếu trang là phần con của file đủ trang đã lưu cùng lượt in: dùng file đã lưu thay.
        let dropped: BTreeSet<&str> = expansion.kept_over_partial.iter().map(|(_, dropped)| dropped.as_str()).collect();
        selection.used.retain(|a| !dropped.contains(a.name.as_str()));
        selection.records.retain(|r| !dropped.contains(r.source_file.as_str()));
        selection.page_warnings.retain(|w| !dropped.contains(w.file.as_str()));
        let from_db: Vec<PathBuf> = expansion.files.iter().filter(|p| !attached.contains(p)).cloned().collect();
        let mut records = if from_db.is_empty() { Vec::new() } else { read(&from_db).map_err(|e| format!("Không đọc được List đã lưu của kỳ {issue}: {e}"))? };
        list_xlsx::set_days(&mut records, Some(issue));
        let names = from_db.iter().map(|p| file_name(&p.to_string_lossy())).collect();
        stored = Some(Stored { expansion, names, records });
    }
    let mut db_names: Vec<String> = stored.as_ref().map(|s| s.names.clone()).unwrap_or_default();
    if selection.used.is_empty() && db_names.is_empty() {
        let reasons: Vec<String> = skipped.iter().map(|s| format!("{} — {}", s.file, s.reason)).collect();
        let scope = issue.map(|issue| format!(" cho kỳ {issue}")).unwrap_or_default();
        return Err(format!("Không có file List nào dùng được{scope}: {}", reasons.join("; ")));
    }
    let attached: Vec<String> = selection.used.iter().map(|a| a.name.clone()).collect();
    let mut records = selection.records.clone();
    records.extend(stored.as_ref().map(|s| s.records.clone()).unwrap_or_default());
    drop_unused_stores(&mut records, &table.not_in_use);
    // File đã lưu cùng lần xuất (実施店パターン + 作成日時) với một file đứng trước (CONTRACT-v5 §1; file đính kèm trùng đã
    // bỏ ở bước 3): bỏ.
    let names: Vec<String> = attached.iter().chain(&db_names).cloned().collect();
    for (dropped, _, _) in same_created(&names, &records) {
        records.retain(|r| r.source_file != dropped);
        db_names.retain(|name| *name != dropped);
    }
    // セール指定コード của các file Excel được dùng đặt tên kết quả (CONTRACT-v4 §A.2–3): mỗi lượt chỉ một mã.
    let codes = list_xlsx::sale_codes(&records);
    if codes.len() > 1 {
        return Err(format!("Các file Excel thuộc nhiều セール指定コード ({}): mỗi lượt chỉ tính một mã", codes.join("、")));
    }
    // List Excel (CONTRACT-v3 §2.1, §3), trên mọi file của lượt (đính kèm + từ kho): 作成日時 của từng file (lượt in).
    let created = list_xlsx::created_times(&records);
    let files: Vec<String> = attached.iter().chain(&db_names).cloned().collect();
    // CONTRACT-v5 §1: file Excel gom theo 実施店パターン; nhóm ≥ 2 file so trực tiếp giá trị ô (`compare_codes`), còn lại
    // (List PDF, file Excel một mình trong nhóm) theo màu ô như trước: 枝番 của lần xuất trước lấy khi còn đủ dòng, rồi bỏ
    // dòng không đổi trong lần xuất của file. Lượt trộn List PDF (chỉ từ dòng lệnh; app chỉ nhận Excel từ v4, hợp đồng v5
    // không nói tới): trang PDF cùng mã (実施店パターン/リスト番号) với nhóm so trực tiếp không dùng — mỗi file Excel là bản
    // đầy đủ, mã lấy theo so các file Excel (không ra hai dòng cùng mã) — và được báo (`RunOutput::replaced_by_excel`, cảnh báo
    // của lệnh) thay vì bỏ im lặng.
    // リスト分析: không nhóm so trực tiếp, giữ mọi dòng của file (không `keep_changed`).
    let groups = if analyze { Vec::new() } else { compare_groups(&files, &records) };
    let compared: BTreeSet<&str> = groups.iter().flat_map(|g| g.files.iter().map(String::as_str)).collect();
    let (excel, mut records): (Vec<ListRecord>, Vec<ListRecord>) = records.into_iter().partition(|r| is_excel(r) && compared.contains(r.source_file.as_str()));
    list_xlsx::link_previous(&mut records);
    let compared_ids: BTreeSet<String> = excel.iter().map(ListRecord::group_id).collect();
    let kept = if analyze { records } else { list_xlsx::keep_changed(records) };
    let (replaced, records): (Vec<ListRecord>, Vec<ListRecord>) = kept.into_iter().partition(|r| compared_ids.contains(&r.group_id()));
    let replaced_by_excel: Vec<String> = replaced.iter().map(|r| format!("{}（{}）", r.uid(), list_ref(r))).collect();
    // Giá trị ô của các file so trực tiếp: đọc lại file (bản ghi không giữ giá trị ô, `list_xlsx::read_cells`).
    let mut paths: BTreeMap<String, PathBuf> = selection.used.iter().map(|a| (a.name.clone(), a.path.clone())).collect();
    for path in stored.iter().flat_map(|s| &s.expansion.files) {
        paths.entry(file_name(&path.to_string_lossy())).or_insert_with(|| path.clone());
    }
    let mut cells: BTreeMap<String, SheetCells> = BTreeMap::new();
    for name in groups.iter().flat_map(|g| &g.files) {
        let path = paths.get(name).ok_or_else(|| format!("Không thấy file List Excel {name}"))?;
        cells.insert(name.clone(), list_xlsx::read_cells(path)?);
    }
    let group_patterns: Vec<Pattern> = groups.iter().map(|g| group_stores(g, &cells, &shop_names, &table.not_in_use)).collect();
    let mut list_codes = if analyze { histories(&records).into_iter().map(Code::Listed).collect() } else { history_codes(&records) };
    for (group, stores) in groups.iter().zip(&group_patterns) {
        list_codes.extend(compare_codes(group, &excel, &cells, stores).into_iter().map(Code::Compared));
    }
    list_codes.sort_by_cached_key(|code| code.latest().group_id());
    let mut diff = diff_of(&list_codes, store_patterns_of(records.iter().chain(&excel)));
    let mut editions = editions_of(&list_codes, &patterns);
    fill_fields(&mut diff, &mut editions, &paths);
    let mut list_db = Value::Null;
    if let (Some(store), Some(stored), Some(issue)) = (store, &stored, issue) {
        let paths: Vec<PathBuf> = selection.used.iter().map(|a| a.path.clone()).collect();
        // Kho lưu mọi dòng của file Excel (bản ghi thô chưa lọc); kiểm `N of M` chỉ trên bản ghi PDF.
        let checks = crate::list_parser::validate_page_sequences(&pdf_records(&selection.records));
        let saved = crate::list_db::save(store, issue, &paths, &selection.records, &checks);
        let sources = match &saved {
            Ok(outcome) => outcome.sources,
            Err(_) => ListDb::load(store, issue).ok().flatten().map_or(0, |db| db.sources.len()),
        };
        list_db = list_db_value(&stored.expansion, &saved, sources);
    }
    drop(stored);
    let (first, latest, stamp) = print_span(&files, &created);
    let meta = Meta {
        issue: issue_code,
        sale_code: codes.into_iter().next().unwrap_or_default(),
        period: issue_period(&records),
        generated_at: chrono::Local::now().format("%Y/%m/%d %H:%M").to_string(),
        files,
        attached,
        first,
        latest,
        stamp,
        skipped,
        page_warnings: selection.page_warnings,
        compare: groups,
        analysis: analyze,
    };
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let xlsx_path = out_dir.join(meta.xlsx_name());
    let heading = crate::alloc_xlsx::Heading { label: &meta.label(), title: &meta.title(&diff.store_patterns), sheet: &meta.sheet(), info: &meta.info_line(), analysis: analyze };
    crate::alloc_xlsx::write_workbook(&xlsx_path, &heading, &diff, &editions)?;
    let result = result_value(&meta, &diff, &editions, list_db);
    let review_path = out_dir.join(REVIEW_INPUT_JSON);
    std::fs::write(&review_path, dumps_indent(&review_of(&list_codes), 1) + "\n").map_err(|e| format!("{}: {e}", review_path.display()))?;
    let json_path = out_dir.join(RESULT_JSON);
    std::fs::write(&json_path, dumps_indent(&result, 2) + "\n").map_err(|e| format!("{}: {e}", json_path.display()))?;
    Ok(RunOutput { result, json_path, xlsx_path, diff, editions, replaced_by_excel })
}

/// Chữ của trang List cho Claude review: bỏ lưới cửa hàng (chuỗi ≥ 10 cặp dòng 「mã 3 chữ số」 + 「tên」 liền nhau; ô xám
/// đã có ở `gray`) và dòng trống, gộp khoảng trắng, cắt ở `PAGE_TEXT_MAX` ký tự.
const PAGE_TEXT_MAX: usize = 2500;
fn page_text(raw: &str) -> String {
    let lines: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let code = |i: usize| lines.get(i).is_some_and(|l| l.len() == 3 && l.chars().all(|c| c.is_ascii_digit()));
    let mut keep = vec![true; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        let mut j = i;
        while code(j) && j + 1 < lines.len() {
            j += 2;
        }
        if (j - i) / 2 >= 10 {
            keep[i..j].iter_mut().for_each(|k| *k = false);
            i = j;
        } else {
            i += 1;
        }
    }
    let text = lines.iter().zip(keep).filter(|(_, k)| *k).map(|(l, _)| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n");
    text.chars().take(PAGE_TEXT_MAX).collect()
}

/// Một số của mã như chương trình đọc từ List (Claude review đối chiếu dạng chữ, như hệ thống kiểm tờ rơi: chương trình
/// đọc PDF — cả ô cửa hàng tô xám theo màu tô và dấu ×印 —, Claude chỉ đọc dữ liệu đã trích, không mở ảnh trang).
/// Thêm cho 差分リスト: `dpt`, `cls`, ô 「変更 内容」 (`change_box`), chữ số 「前回出力枝番」 (`prev_edaban`) và giờ lượt in
/// (`print_time`). Bản ghi Excel: `change_box` = mô tả theo màu ô (`list_xlsx::change_desc`), `prev_edaban` = 枝番 ở file
/// của lần xuất trước (nếu lượt có), `page_text` = các dòng 「[Excel] …」 + chữ các ô.
fn record_view(record: &ListRecord) -> Value {
    let excel = is_excel(record);
    let (cls, dept) = dept_of(record);
    let tiers: Vec<Value> = record
        .multi_prices
        .iter()
        .enumerate()
        .map(|(i, (qty, ex, inc))| serde_json::json!({"qty": qty, "ex": ex, "inc": inc, "unit": record.multi_price_units.get(i).map(|u| u.trim()).unwrap_or("")}))
        .collect();
    let groups: Vec<Value> = record.group_prices.iter().map(|(group, ex, inc)| serde_json::json!({"group": group.trim(), "ex": ex, "inc": inc})).collect();
    serde_json::json!({
        "no": record.key(),
        "list": list_ref(record),
        "name": display_name(record),
        "dept": format!("{} {dept}", record.dept_code).trim(),
        "dpt": record.dept_code.trim(),
        "cls": cls,
        "dept_theme": record.dept_theme,
        "maker_or_origin": record.maker_or_origin,
        "day_spec": record.day_spec,
        "section": section_of(&record.days),
        "price_ex": record.price_ex,
        "price_in": record.price_in,
        "unit": record.unit,
        "multi_prices": tiers,
        "group_prices": groups,
        "group_price": record.group_price,
        "discount_pct": record.discount_pct,
        "cancelled": record.cancelled,
        "change_box": if excel { list_xlsx::change_desc(record) } else { change_box(&record.raw_text) },
        "prev_edaban": if excel { list_xlsx::previous_edaban(record) } else { prev_edaban(&record.raw_text) }.unwrap_or_default(),
        "print_time": print_time(record),
        "stores_on_grid": record.stores_all.len(),
        "gray": record.stores_excluded.iter().collect::<Vec<_>>(),
        "store_groups": record.store_groups,
        "page_text": page_text(&record.raw_text),
    })
}

/// `review-input.json`: mỗi mã (khoá 「<リスト番号>｜<リスト（ファイル・ページ）>」 như `key` của dòng result.json) với số
/// mới nhất (`latest`), số ngay trước (`previous`) và mọi số theo thứ tự (`versions`).
pub fn review_input_value(records: &[ListRecord]) -> Value {
    review_of(&history_codes(records))
}

/// `review-input.json` của các mã (`Code::review`): mã so trực tiếp (CONTRACT-v5 §5) → `previous` = số của file liền trước
/// có mã, `versions` = các số dùng trong 変更内容.
fn review_of(list_codes: &[Code]) -> Value {
    let mut codes = serde_json::Map::new();
    for code in list_codes {
        let latest = code.latest();
        let (previous, versions) = code.review();
        let mut entry = serde_json::Map::new();
        entry.insert("latest".into(), record_view(latest));
        entry.insert("previous".into(), previous.map_or(Value::Null, record_view));
        entry.insert("versions".into(), Value::Array(versions.iter().map(|v| record_view(v)).collect()));
        codes.insert(format!("{}｜{}", latest.key(), list_ref(latest)), Value::Object(entry));
    }
    serde_json::json!({ "codes": codes })
}

/// Dựng lại file Excel từ `result.json` schema 2 đã sửa (Claude review, người dùng 2026-10-28): đọc các mục ngày,
/// 削除, 枝番のみ更新, bảng DPT, 3 bản (`editions`, CONTRACT-v2b) và thông tin chung như `result_value` ghi (tên theo
/// `sale_code`, không có thì `issue` — CONTRACT-v4), rồi ghi đè
/// file Excel cùng tên (`xlsx`) cạnh result.json — đủ 5 sheet; result.json không có `editions` (chạy trước v2b) → chỉ
/// bảng chung + DPT分類まとめ. Dòng giữ đúng thứ tự trong result.json; kind khác 追加 / 削除 thì coi là 変更. result.json
/// schema 1 (kết quả chia 3 bản kiểu cũ) → lỗi.
pub fn rebuild_xlsx(result_path: &Path) -> Result<PathBuf, String> {
    let fail = |e: String| format!("{}: {e}", result_path.display());
    let text = std::fs::read_to_string(result_path).map_err(|e| fail(e.to_string()))?;
    let result: Value = serde_json::from_str(&text).map_err(|e| fail(e.to_string()))?;
    let schema = result.get("schema").and_then(Value::as_i64).unwrap_or(0);
    if schema < SCHEMA || !result.get("sections").is_some_and(Value::is_array) {
        return Err(fail(format!("result.json schema {schema} (掲載商品リスト cũ chia 3 bản) không dựng lại được thành 差分リスト; chạy lại lượt này")));
    }
    let text_of = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let items = |v: &Value, key: &str| v.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let name = text_of(&result, "xlsx");
    if !name.ends_with(".xlsx") || name.contains(['/', '\\']) || name.contains("..") {
        return Err(fail(format!("tên file Excel không hợp lệ: {name:?}")));
    }
    let analysis = text_of(&result, "format") == FORMAT_ANALYSIS;
    let row = |r: &Value| {
        let no = text_of(r, "no");
        let kind = match text_of(r, "kind").as_str() {
            KIND_ADDED => KIND_ADDED,
            KIND_DELETED => KIND_DELETED,
            KIND_NONE if analysis => KIND_NONE,
            KIND_EXCLUDED if analysis => KIND_DELETED,
            _ => KIND_CHANGED,
        };
        Row {
            key: text_of(r, "key"),
            kind,
            dpt: text_of(r, "dpt"),
            cls: text_of(r, "cls"),
            dept: text_of(r, "dept"),
            theme: text_of(r, "theme"),
            maker: text_of(r, "maker"),
            name: text_of(r, "name"),
            price: text_of(r, "price"),
            change: text_of(r, "change"),
            list: text_of(r, "list"),
            prev_list: text_of(r, "prev_list"),
            section: text_of(r, "section"),
            fields: Vec::new(),
            order: (no.clone(), String::new()),
            no,
        }
    };
    let sections = |v: &Value| items(v, "sections").iter().map(|s| Section { label: text_of(s, "label"), rows: items(s, "rows").iter().map(row).collect() }).collect::<Vec<_>>();
    let diff = DiffList {
        sections: sections(&result),
        deleted: items(&result, "deleted").iter().map(row).collect(),
        branch_only: items(&result, "branch_only").iter().map(row).collect(),
        dpt: DptSummary::from_value(result.get("dpt_summary").unwrap_or(&Value::Null)),
        ..Default::default()
    };
    let editions: Vec<Edition> = items(&result, "editions")
        .iter()
        .map(|e| {
            let key = text_of(e, "key");
            let sheet = Some(text_of(e, "sheet")).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("出力_{key}"));
            Edition {
                title: text_of(e, "title"),
                sheet,
                stores: items(e, "stores").iter().map(|s| (text_of(s, "code"), text_of(s, "name"))).collect(),
                sections: sections(e),
                deleted: items(e, "deleted").iter().map(row).collect(),
                branch_only: items(e, "branch_only").iter().map(row).collect(),
                key,
            }
        })
        .collect();
    let lists = result.get("lists").cloned().unwrap_or(Value::Null);
    let meta = Meta {
        issue: text_of(&result, "issue"),
        sale_code: text_of(&result, "sale_code"),
        generated_at: text_of(&result, "generated_at"),
        files: items(&lists, "files").iter().map(|f| f.as_str().unwrap_or("").to_string()).collect(),
        first: text_of(&lists, "first"),
        latest: text_of(&lists, "latest"),
        analysis,
        ..Default::default()
    };
    let (title, sheet) = (text_of(&result, "title"), text_of(&result, "sheet"));
    let sheet = if sheet.is_empty() { meta.sheet() } else { sheet };
    let xlsx_path = result_path.with_file_name(name);
    crate::alloc_xlsx::write_workbook(&xlsx_path, &crate::alloc_xlsx::Heading { label: &meta.label(), title: &title, sheet: &sheet, info: &meta.info_line(), analysis }, &diff, &editions)?;
    Ok(xlsx_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list_xlsx::sample;
    use crate::pytime::fromisoformat;

    /// 4 file List của 1107 (đúng lượt in của file mẫu).
    const F1: &str = "1107号YO202610211400.pdf";
    const F2: &str = "1107号YO202610221200.pdf";
    const F3: &str = "1107号YO202610221400.pdf";
    const F4: &str = "1107号YO202610231200.pdf";

    /// Chữ trang mẫu: 「前回出力枝番」 (nếu có), ô 「変更 内容」 (nếu có chữ), ô giá giữa nhãn 売価 và 複数売価.
    fn raw(prev: Option<&str>, change: &str, cell: &[&str]) -> String {
        let mut lines: Vec<String> = vec!["販促商品リスト(チラシ)".into(), "日 程 変 更".into(), "商提リスト№".into()];
        if let Some(prev) = prev {
            lines.push(format!("前回出力枝番 = {prev}"));
        }
        lines.extend(["6510", "加工食品部", "UCC"].map(String::from));
        if !change.is_empty() {
            lines.extend([change.to_string(), "変更".into(), "内容".into()]);
        }
        lines.extend(["11/07(土)～11/10(火)", "ポイント", "売", "価", "日", "替", "り"].map(String::from));
        lines.extend(cell.iter().map(|l| l.to_string()));
        lines.extend(["円", "複 数 売 価", "差", "替", "え", "価", "格"].map(String::from));
        lines.join("\n")
    }

    /// Bản ghi mẫu (実施店パターン 6510, DPT 561 果実 青果部): lưới 202/203/204, trang `page` của `file`, giờ in theo dấu
    /// YO của tên file; chữ trang có 「前回出力枝番」 = 枝番 trước (số ≥ 01) và ô giá 「{price}」.
    fn rec(list_no: &str, edaban: i64, name: &str, price: i64, days: &[i64], file: &str, page: i64) -> ListRecord {
        let mut r = ListRecord::new(list_no.into(), edaban, name.into());
        r.store_pattern_no = "6510".into();
        (r.dept_code, r.dept_name, r.dept_sub) = ("561".into(), "青果部".into(), "果実".into());
        r.price_ex = Some(price);
        r.price_in = Some(price + price / 10);
        r.unit = "1パック".into();
        r.days = days.iter().copied().collect();
        r.day_spec = if days.is_empty() { String::new() } else { section_of(&r.days) };
        r.period = "11/07(土)～11/10(火)".into();
        r.stores_all = ["202", "203", "204"].map(String::from).to_vec();
        r.source_file = file.into();
        (r.page_no, r.page_total, r.page_index) = (page, 50, page);
        let key = print_key(file).unwrap_or_else(|| "202610010000".into());
        r.printed_at = fromisoformat(&format!("{}-{}-{}T{}:{}:00", &key[..4], &key[4..6], &key[6..8], &key[8..10], &key[10..12]));
        let prev = (edaban > 0).then(|| format!("{:02}", edaban - 1));
        r.raw_text = raw(prev.as_deref(), "", &[&price.to_string(), "(税込：100円)", "1パック"]);
        r
    }

    fn gray_all(mut r: ListRecord) -> ListRecord {
        r.stores_excluded = r.stores_all.iter().cloned().collect();
        r
    }

    fn crossed(mut r: ListRecord) -> ListRecord {
        r.cancelled = true;
        r
    }

    fn with_raw(mut r: ListRecord, prev: Option<&str>, change: &str) -> ListRecord {
        r.raw_text = raw(prev, change, &[&r.price_ex.unwrap_or(0).to_string()]);
        r
    }

    fn day_rows(diff: &DiffList) -> Vec<(&str, &str, &str)> {
        diff.sections.iter().flat_map(|s| s.rows.iter().map(move |r| (s.label.as_str(), r.no.as_str(), r.kind))).collect()
    }

    /// Bảng cửa hàng theo bản mẫu: 日常型版 202/204 (+ IY3 505/508/588), 郊外小型版 203, 毎日来店型版 275.
    const TABLE: &str = r#"{"editions": {
        "日常型版": {"count": 2, "stores": {"202": "下板橋", "204": "磯子"}},
        "毎日来店型版": {"count": 1, "stores": {"275": "妙蓮寺"}},
        "郊外小型版": {"count": 1, "stores": {"203": "習志野台"}}
    }, "store_limits": {"IY3": {"stores": {"505": "洋光台", "508": "桂台", "588": "新田"}}}}"#;

    fn table() -> StoreEditions {
        StoreEditions::parse(TABLE).unwrap()
    }

    /// 3 bản của bảng mẫu, tên cửa hàng lấy từ chính bảng mẫu (như `run` lấy từ store-editions.json).
    fn patterns() -> Vec<Pattern> {
        let mut patterns = patterns_from(&table()).unwrap();
        name_stores(&mut patterns, &store_names_in(&serde_json::from_str(TABLE).unwrap()));
        patterns
    }

    /// Lưới cửa hàng 202/203/204/275/505/999, `gray` là các ô xám.
    fn grid(mut r: ListRecord, gray: &[&str]) -> ListRecord {
        r.stores_all = ["202", "203", "204", "275", "505", "999"].map(String::from).to_vec();
        r.stores_excluded = gray.iter().map(|s| s.to_string()).collect();
        r
    }

    /// Các ô của lưới `grid` trừ `keep` (xám hết trừ các cửa hàng này).
    fn gray_except(keep: &[&str]) -> Vec<&'static str> {
        ["202", "203", "204", "275", "505", "999"].into_iter().filter(|s| !keep.contains(s)).collect()
    }

    /// (mục, リスト番号, loại, 金額, 変更内容) của các mục ngày của một bản.
    fn edition_rows(edition: &Edition) -> Vec<(&str, &str, &'static str, &str, &str)> {
        edition.sections.iter().flat_map(|s| s.rows.iter().map(move |r| (s.label.as_str(), r.no.as_str(), r.kind, r.price.as_str(), r.change.as_str()))).collect()
    }

    /// Loại dòng / mục (CONTRACT-v2 §2.2): số đầu tiên 00 → 追加 (kể cả khi số sau bị ×), số đầu tiên ≥ 01 → 変更; 変更 mà
    /// mọi số đều × → 枝番のみ更新; lưới số mới nhất xám hết → 削除; 変更 có số × nhưng có số khác không × → mục ngày.
    /// Mỗi mã đúng một dòng; mục ngày theo số mới nhất, xếp theo số ngày rồi ngày (1日目, 2日目, 1,2日目…), 通し cuối.
    #[test]
    fn kinds_and_sections() {
        let records = vec![
            rec("0388", 0, "キムチ", 178, &[1], F1, 43),
            rec("0386", 0, "早生ふじ", 580, &[1], F1, 8),
            crossed(rec("0386", 1, "早生ふじ", 580, &[1], F3, 3)),
            rec("0222", 1, "若鶏モモ肉", 108, &[1], F1, 4),
            crossed(rec("0249", 1, "サンふじりんご", 790, &[1, 2], F3, 1)),
            crossed(rec("0302", 1, "みかん", 399, &[1], F2, 9)),
            crossed(rec("0302", 2, "みかん", 399, &[1], F3, 2)),
            rec("0355", 3, "ハッシュドポテト", 180, &[1, 2], F1, 23),
            crossed(rec("0355", 4, "ハッシュドポテト", 180, &[1, 2], F4, 1)),
            rec("0019", 0, "炭火焼鳥", 100, &[3, 4], F1, 20),
            gray_all(rec("0019", 1, "炭火焼鳥", 100, &[3, 4], F2, 2)),
            rec("0014", 2, "肉じゃが", 399, &[], F1, 16),
            rec("0003", 0, "乾電池", 300, &[2], F1, 44),
        ];
        let diff = diff_list(&records);
        assert_eq!(
            day_rows(&diff),
            vec![
                ("1日目", "0222-01", KIND_CHANGED),
                ("1日目", "0386-01", KIND_ADDED),
                ("1日目", "0388-00", KIND_ADDED),
                ("2日目", "0003-00", KIND_ADDED),
                ("1,2日目", "0355-04", KIND_CHANGED),
                (THROUGH, "0014-02", KIND_CHANGED),
            ]
        );
        assert_eq!(diff.deleted.iter().map(|r| (r.no.as_str(), r.kind, r.section.as_str())).collect::<Vec<_>>(), [("0019-01", KIND_DELETED, "3,4日目")]);
        assert_eq!(diff.branch_only.iter().map(|r| (r.no.as_str(), r.kind)).collect::<Vec<_>>(), [("0249-01", KIND_CHANGED), ("0302-02", KIND_CHANGED)]);
        assert_eq!(diff.counts(), (3, 3, 1, 2));
        assert_eq!(diff.store_patterns, ["6510"]);
        // Cột 「リスト」: mọi số của mã, mỗi số một dòng; prev_list = số ngay trước; key = khoá review-input.json.
        let row = diff.sections[0].rows.iter().find(|r| r.no == "0386-01").unwrap();
        assert_eq!(row.list, format!("{F1}・8ページ\n{F3}・3ページ"));
        assert_eq!((row.prev_list.as_str(), row.key.as_str()), ("1107号YO202610211400.pdf・8ページ", "0386-01｜1107号YO202610221400.pdf・3ページ"));
        assert_eq!((row.dpt.as_str(), row.cls.as_str(), row.dept.as_str()), ("561", "果実", "青果部"));
        // Lưới trống: vẫn một dòng, chỉ cảnh báo `unread_grid`.
        let mut blind = rec("0044", 0, "E", 100, &[1], F1, 5);
        blind.stores_all.clear();
        let diff = diff_list(&[blind]);
        assert_eq!(day_rows(&diff), [("1日目", "0044-00", KIND_ADDED)]);
        assert_eq!(diff.unread_grid.iter().map(|u| (u.uid.as_str(), u.no.as_str())).collect::<Vec<_>>(), [("6510/0044-00", "0044-00")]);
    }

    /// Cùng 枝番 ở hai file = một số, giữ bản in sau cùng; hai List cùng 号 dùng trùng リスト番号 → hai dòng riêng, xếp theo
    /// (リスト番号, 実施店パターン№).
    #[test]
    fn same_edaban_and_reused_list_no() {
        let records = vec![rec("0010", 0, "鮭", 120, &[1], F1, 1), rec("0010", 0, "鮭", 100, &[1], F2, 1)];
        let diff = diff_list(&records);
        let rows = &diff.sections[0].rows;
        assert_eq!((rows.len(), rows[0].kind, rows[0].price.as_str(), rows[0].list.as_str()), (1, KIND_ADDED, "100円", "1107号YO202610221200.pdf・1ページ"));
        let mut gas = rec("0001", 1, "カセットガスストーブ", 9800, &[], F1, 44);
        gas.store_pattern_no = "6511".into();
        let records = vec![rec("0012", 0, "まぐろ", 398, &[], F1, 2), gas, rec("0001", 0, "ワイン", 980, &[], F1, 1)];
        let diff = diff_list(&records);
        let rows: Vec<(&str, &str, &str)> = diff.sections[0].rows.iter().map(|r| (r.no.as_str(), r.name.as_str(), r.kind)).collect();
        assert_eq!(rows, [("0001-00", "ワイン", KIND_ADDED), ("0001-01", "カセットガスストーブ", KIND_CHANGED), ("0012-00", "まぐろ", KIND_ADDED)]);
        assert_eq!(diff.store_patterns, ["6510", "6511"]);
        assert_eq!(title_of("1107号", &diff.store_patterns), "【1107号 差分リスト（実施店パターン6510）】");
        // Pattern có nhiều mã hơn đứng đầu (tiêu đề ghi pattern đó).
        assert_eq!(title_of("1107号", &["6511".to_string(), "6510".to_string()]), "【1107号 差分リスト（実施店パターン6511）】");
        assert_eq!(title_of("1107号", &[]), "【1107号 差分リスト】");
    }

    /// 変更内容 (CONTRACT-v2 §2.4): một số thì không có giờ; nhiều số thì 【giờ in】 theo dấu YO; 枝番 trước lấy 「前回出力枝番」
    /// in trên trang, không có thì 枝番 của số liền trước, rồi 00; ô 「変更 内容」 / ×印 / （変更箇所の記載なし）; số cuối của
    /// dòng 削除 thêm （全店舗グレー）; 追加 chỉ có số 00 → trống.
    #[test]
    fn change_text_rules() {
        let only_new = rec("0388", 0, "キムチ", 178, &[1], F1, 43);
        assert_eq!(change_text(&[&only_new], false), "");
        assert_eq!(change_text(&[&only_new], true), "新規（枝番00）（全店舗グレー）");
        // 0293-06: chỉ số 06, trang in 「前回出力枝番 = 01」 + ô 部門テーマ.
        let blend = with_raw(rec("0293", 6, "ザ・ブレンド117 瓶", 498, &[1], F1, 36), Some("01"), "部門テーマ");
        assert_eq!(change_text(&[&blend], false), "枝番 01→06：部門テーマ");
        // 0305-07: hai số, mỗi số một dòng kèm giờ lượt in.
        let a = with_raw(rec("0305", 6, "サーモン", 999, &[1], F1, 30), Some("01"), "部門テーマ、価格差替");
        let b = with_raw(rec("0305", 7, "サーモン", 999, &[1], F2, 1), Some("06"), "チラシ商品名変更");
        assert_eq!(change_text(&[&a, &b], false), "【10/21 14:00】枝番 01→06：部門テーマ、価格差替\n【10/22 12:00】枝番 06→07：チラシ商品名変更");
        // 0386-01: 00 rồi số × (内容変更なし, ô 変更内容 không xét).
        let new = rec("0386", 0, "早生ふじ", 580, &[1], F1, 8);
        let cross = crossed(with_raw(rec("0386", 1, "早生ふじ", 580, &[1], F3, 3), Some("00"), "部門テーマ"));
        assert_eq!(change_text(&[&new, &cross], false), "【10/21 14:00】新規（枝番00）\n【10/22 14:00】枝番 00→01：内容変更なし（×印）");
        // Không in 「前回出力枝番」: 枝番 của số liền trước, không có thì không đoán (「枝番 02」); ô trống → （変更箇所の記載なし）.
        let c = with_raw(rec("0009", 2, "握り", 999, &[1], F1, 27), None, "");
        let d = with_raw(rec("0009", 7, "握り", 999, &[1], F3, 5), None, "");
        assert_eq!(change_text(&[&c], false), "枝番 02：（変更箇所の記載なし）");
        assert_eq!(change_text(&[&c, &d], false), "【10/21 14:00】枝番 02：（変更箇所の記載なし）\n【10/22 14:00】枝番 02→07：（変更箇所の記載なし）");
        // Dòng 削除: số cuối thêm （全店舗グレー）.
        let gone = gray_all(with_raw(rec("0009", 8, "握り", 999, &[1], F4, 6), Some("07"), ""));
        assert_eq!(change_text(&[&c, &gone], true), "【10/21 14:00】枝番 02：（変更箇所の記載なし）\n【10/23 12:00】枝番 07→08：（変更箇所の記載なし）（全店舗グレー）");
        // Tên file không có dấu YO: giờ cập nhật, rồi giờ in; không có gì → không có 【】.
        let mut e = c.clone();
        e.source_file = "list.pdf".into();
        e.updated_at = fromisoformat("2026-10-20T09:05:00");
        let mut f = d.clone();
        f.source_file = "list2.pdf".into();
        f.printed_at = None;
        assert_eq!(print_time(&e), "10/20 09:05");
        assert_eq!(change_text(&[&e, &f], false), "【10/20 09:05】枝番 02：（変更箇所の記載なし）\n枝番 02→07：（変更箇所の記載なし）");
        assert_eq!(print_time(&c), "10/21 14:00");
    }

    /// Ô 「変更 内容」: chữ ngay trên cặp nhãn 「変更」/「内容」; không có cặp nhãn → rỗng; 「日 程 変 更」 không phải nhãn.
    #[test]
    fn change_box_reads_labelled_cell() {
        let page = "＜撮影方法＞\n前回出力枝番 = 01\n0293-06 202610211400\n6510\n１１／７号土曜セール食品\n加工食品部\n512\n飲料・嗜好品\nUCC\n 部門テーマ \n\n変更\n内容\n11/07(土)～11/10(火)";
        assert_eq!(change_box(page), "部門テーマ");
        assert_eq!(prev_edaban(page).as_deref(), Some("01"));
        assert_eq!(change_box("日 程 変 更\nUCC\n11/07(土)"), "");
        assert_eq!(change_box("変更\n内容\nx"), "");
        assert_eq!(change_box("商品機能、撮影方法\n変更\n内容"), "商品機能、撮影方法");
        assert_eq!(prev_edaban("前回出力枝番　＝　０４"), Some("04".into()));
        assert_eq!(prev_edaban("前回差分最終枝番"), None);
    }

    /// Ô giá: các dòng giữa nhãn dọc 売価 và 「複 数 売 価」, bỏ chữ lẻ 日 / 替 / り / 円 / ポイント; thiếu nhãn → rỗng.
    #[test]
    fn price_cell_lines_between_labels() {
        let proper = "＜提出物＞\nポイント\n売\n価\n日\n替\nり\nプロパー\n899\n(税込：970円)\n1パック\n円\n複 数 売 価\n差\n替\nえ\n価\n格";
        assert_eq!(price_cell_lines(proper), ["プロパー", "899", "(税込：970円)", "1パック"]);
        let register = "売\n価\n日\n替\nり\nレジにて\n今ついている価格から\n20.0%引\n30.0%引\n①店のみ\n複 数 売 価";
        assert_eq!(price_cell_lines(register), ["レジにて", "今ついている価格から", "20.0%引", "30.0%引", "①店のみ"]);
        assert!(price_cell_lines("売\n価\n899").is_empty());
        assert!(price_cell_lines("差\n替\nえ\n価\n格\n複 数 売 価").is_empty());
    }

    /// 金額 (CONTRACT-v2 §2.5), từng luật với chữ trang dựng sẵn.
    #[test]
    fn price_rules() {
        let mut r = ListRecord::new("0451".into(), 0, "たい焼".into());
        r.unit = "1パック".into();
        r.price_ex = Some(241);
        // 1a. Mọi mức 複数売価 cùng giá với 売価 → 「{単位} {売価}円」.
        r.multi_prices = vec![(1, 241, 260), (1, 241, 260)];
        r.multi_price_units = vec!["パック".into(), "パック".into()];
        assert_eq!(price_text(&r), "1パック 241円");
        // 1b. Các mức khác giá (hoặc không có 売価) → mọi mức như List.
        r.price_ex = Some(999);
        r.multi_prices = vec![(1, 999, 1078), (1, 1990, 2149)];
        r.multi_price_units = vec!["パック 1人前".into(), "パック 2人前".into()];
        assert_eq!(price_text(&r), "1パック 1人前 999円／1パック 2人前 1,990円");
        r.price_ex = None;
        assert_eq!(price_text(&r), "1パック 1人前 999円／1パック 2人前 1,990円");
        // Ô giá in 「プロパー」 cũng ghi trước các mức 複数売価 (1205 0075-01).
        r.raw_text = raw(None, "", &["プロパー", "1本"]);
        assert_eq!(price_text(&r), "プロパー 1パック 1人前 999円／1パック 2人前 1,990円");
        r.raw_text.clear();
        r.multi_prices.clear();
        r.multi_price_units.clear();
        // 2. 売価 + 「プロパー」 trong ô giá.
        r.price_ex = Some(899);
        r.raw_text = raw(None, "", &["プロパー", "899", "(税込：970円)", "1パック"]);
        assert_eq!(price_text(&r), "プロパー 1パック 899円");
        r.unit.clear();
        assert_eq!(price_text(&r), "プロパー 899円");
        // 2. Giá nhóm của bảng 差替え価格 (kể cả bằng 売価; nhóm không có giá thì bỏ).
        r.raw_text = raw(None, "", &["108", "(税込：116円)"]);
        r.price_ex = Some(108);
        r.group_prices = vec![("①".into(), Some(98), Some(105)), ("②".into(), Some(108), Some(116)), ("③".into(), None, None)];
        assert_eq!(price_text(&r), "108円（①店のみ 98円／②店のみ 108円）");
        r.price_ex = Some(2198);
        r.group_prices = vec![("①".into(), Some(1980), None), ("②".into(), Some(1998), None)];
        assert_eq!(price_text(&r), "2,198円（①店のみ 1,980円／②店のみ 1,998円）");
        r.price_ex = Some(580);
        r.group_prices = vec![("①".into(), Some(580), Some(626))];
        assert_eq!(price_text(&r), "580円（①店のみ 580円）");
        // Bảng nhóm trống mà có `group_price` một nhóm → dùng nó.
        r.price_ex = Some(238);
        r.group_prices.clear();
        r.group_price = Some(object([("ex", Value::from(218)), ("group", Value::from("①")), ("in", Value::from(235))]));
        assert_eq!(price_text(&r), "238円（①店のみ 218円）");
        r.group_price = None;
        assert_eq!(price_text(&r), "238円");
        r.price_ex = Some(1000);
        assert_eq!(price_text(&r), "1,000円");
        // 3. Không có 売価: dòng giảm giá của ô giá; dòng sau là 「①店のみ」 → giảm giá của nhóm.
        r.price_ex = None;
        r.raw_text = raw(None, "", &["レジにて", "今ついている価格から", "20.0%引", "30.0%引", "①店のみ"]);
        assert_eq!(price_text(&r), "20%引（①店のみ 30%引）");
        r.raw_text = raw(None, "", &["レジにて", "今ついている価格から", "2.0割引"]);
        assert_eq!(price_text(&r), "2割引");
        r.raw_text = raw(None, "", &["30.0％引", "①店のみ"]);
        assert_eq!(price_text(&r), "①店のみ 30%引");
        // Không có dòng giảm giá: %引 của bộ đọc, rồi %引 trong chữ ô 売価, rồi giá nhóm, rồi レジにて, rồi rỗng.
        r.raw_text = raw(None, "", &["レジにて"]);
        r.discount_pct = Some(30.0);
        assert_eq!(price_text(&r), "30%引");
        r.discount_pct = None;
        r.raw_text = raw(None, "", &["日替り 20.0%引"]);
        assert_eq!(price_text(&r), "20%引");
        r.raw_text = raw(None, "", &["レジにて"]);
        r.group_prices = vec![("①".into(), Some(298), None), ("②".into(), Some(318), None)];
        assert_eq!(price_text(&r), "①店のみ 298円／②店のみ 318円");
        r.group_prices.clear();
        assert_eq!(price_text(&r), "レジにて");
        r.raw_text = raw(None, "", &[]);
        assert_eq!(price_text(&r), "");
        r.discount_pct = Some(7.5);
        assert_eq!(price_text(&r), "7.5%引");
    }

    /// Ô 売価 in 「N%引」 mà bộ đọc không lấy và ô không có nhãn 複数売価: đọc từ chữ trích; %引 trong tên thì không lấy.
    #[test]
    fn price_cell_discount_without_register_label() {
        let mut r = ListRecord::new("0233".into(), 0, "タン塩レモンスライス".into());
        r.raw_text = "売\n価\n日\n替\nり\n今ついているお値段よ\nり\n10.0％引\n".into();
        assert_eq!(price_text(&r), "10%引");
        r.raw_text = "販促商品リスト(チラシ)\nおでん・はんぺん20%引き\n売\n価\n日\n替\nり\n".into();
        assert_eq!(price_text(&r), "");
        r.raw_text = "複 数 売 価\n30%引\n".into();
        assert_eq!(price_text(&r), "");
    }

    /// Nhãn bậc giá: bảng 複数売価 một dòng in nhãn khác nhãn bộ đọc ghi → ghi đúng chữ List (1121 0254-01 大袋);
    /// nhãn List chứa nhãn bộ đọc (よりどり２パック ⊃ 2パック) hoặc dòng trên số tiền không giống nhãn (り) → giữ nhãn bộ đọc.
    #[test]
    fn tier_label_follows_printed_list() {
        let mut r = ListRecord::new("0254".into(), 1, "7PF真穴みかん".into());
        r.price_ex = Some(680);
        r.multi_prices = vec![(1, 680, 734), (1, 1280, 1382)];
        r.multi_price_units = vec!["パック".into(), "パック".into()];
        r.raw_text = "売\n価\n日\n替\nり\n680\n(税込：734円)\n1パック\n円\n大袋\n1,280\n(1,382)円\n複 数 売 価\n".into();
        assert_eq!(price_text(&r), "1パック 680円／大袋 1,280円");
        r.multi_prices = vec![(1, 598, 645), (2, 1000, 1080)];
        r.raw_text = "り\n598\n(税込：645円)\n1パック\n円\nよりどり２パック\n1,000\n(1,080)円\n複 数 売 価\n".into();
        assert_eq!(price_text(&r), "1パック 598円／2パック 1,000円");
        r.multi_prices = vec![(1, 399, 430), (2, 780, 842)];
        r.raw_text = "1パック\n2パック\n399\n780\n(430)\n(842)\n複 数 売 価\n".into();
        assert_eq!(price_text(&r), "1パック 399円／2パック 780円");
        assert!(!tier_like("①店のみ") && !tier_like("(1,382)円") && !tier_like("1,280") && !tier_like("日替り") && tier_like("大袋"));
    }

    /// Bảng DPT分類まとめ: mỗi DPT một dòng xếp theo mã (số), 追加 / 変更 đếm ở mục ngày, 削除, 枝番のみ; 分類 / 部門 của
    /// dòng đầu tiên có chữ; dòng 合計 = tổng từng cột; đọc lại từ result.json ra đúng bảng.
    #[test]
    fn dpt_summary_counts_and_order() {
        let dept = |mut r: ListRecord, code: &str, sub: &str, name: &str| {
            (r.dept_code, r.dept_sub, r.dept_name) = (code.into(), sub.into(), name.into());
            r
        };
        let records = vec![
            dept(rec("0001", 0, "a", 100, &[1], F1, 1), "561", "", "青果部"),
            dept(rec("0002", 1, "b", 100, &[1], F1, 2), "561", "果実", "青果部"),
            dept(crossed(rec("0003", 1, "c", 100, &[1], F1, 3)), "561", "果実", "青果部"),
            dept(rec("0004", 0, "d", 100, &[], F1, 4), "332", "日用品", "生活雑貨部"),
            dept(gray_all(rec("0005", 2, "e", 100, &[2], F1, 5)), "1000", "x", "y"),
            dept(rec("0006", 0, "f", 100, &[2], F1, 6), "", "", ""),
        ];
        let diff = diff_list(&records);
        let rows: Vec<(&str, &str, &str, usize, usize, usize, usize, usize)> =
            diff.dpt.rows.iter().map(|r| (r.dpt.as_str(), r.cls.as_str(), r.dept.as_str(), r.added, r.changed, r.deleted, r.branch_only, r.total())).collect();
        assert_eq!(
            rows,
            [("332", "日用品", "生活雑貨部", 1, 0, 0, 0, 1), ("561", "果実", "青果部", 1, 1, 0, 1, 3), ("1000", "x", "y", 0, 0, 1, 0, 1), ("", "", "", 1, 0, 0, 0, 1)]
        );
        let total = diff.dpt.total();
        assert_eq!((total.dpt.as_str(), total.added, total.changed, total.deleted, total.branch_only, total.total()), (TOTAL, 3, 1, 1, 1, 6));
        assert_eq!(DptSummary::from_value(&diff.dpt.as_value()), diff.dpt);
    }

    #[test]
    fn sections_from_days() {
        let s = |days: &[i64]| section_of(&days.iter().copied().collect());
        assert_eq!([s(&[]), s(&[1]), s(&[3]), s(&[2]), s(&[4])], [THROUGH, "1日目", "3日目", "2日目", "4日目"]);
        assert_eq!([s(&[1, 2]), s(&[3, 4]), s(&[1, 2, 3]), s(&[1, 2, 3, 4])], ["1,2日目", "3,4日目", "1,2,3日目", "1,2,3,4日目"]);
        let records = vec![
            rec("0001", 0, "A", 100, &[3, 4], F1, 1),
            rec("0002", 0, "B", 100, &[], F1, 2),
            rec("0003", 0, "C", 100, &[1, 2, 3], F1, 3),
            rec("0004", 0, "D", 100, &[1, 2], F1, 4),
            rec("0005", 0, "E", 100, &[3], F1, 5),
            rec("0006", 0, "F", 100, &[1], F1, 6),
            rec("0006", 1, "F", 100, &[1, 2], F2, 1),
        ];
        let diff = diff_list(&records);
        assert_eq!(diff.sections.iter().map(|s| (s.label.as_str(), s.rows.len())).collect::<Vec<_>>(), [("3日目", 1), ("1,2日目", 2), ("3,4日目", 1), ("1,2,3日目", 1), ("通し", 1)]);
        assert!(diff_list(&[]).sections.is_empty());
    }

    /// result.json schema 2 (CONTRACT-v2 §4): khoá theo thứ tự, đếm, các mục, dòng đủ trường, bảng DPT, tên file Excel,
    /// tiêu đề / sheet / ô G2; `list_db` null khi tắt.
    #[test]
    fn result_json_schema_2() {
        let records = vec![rec("0388", 0, "キムチ", 178, &[1], F1, 43), rec("0222", 1, "若鶏モモ肉", 108, &[], F1, 4), crossed(rec("0249", 1, "サンふじりんご", 790, &[1], F3, 1))];
        let diff = diff_list(&records);
        let mut meta = Meta {
            issue: "1107".into(),
            period: "11/07(土)～11/10(火)".into(),
            generated_at: "2026/11/02 15:04".into(),
            files: vec![F1.into(), F3.into()],
            attached: vec![F1.into()],
            first: "YO202610211400".into(),
            latest: "YO202610221400".into(),
            ..Default::default()
        };
        let value = result_value(&meta, &diff, &[], Value::Null);
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "schema", "format", "issue", "sale_code", "period", "generated_at", "title", "sheet", "store_patterns", "lists", "inputs", "mode", "compare", "list_db",
                "counts", "sections", "deleted", "branch_only", "dpt_summary", "editions", "unread_grid", "xlsx",
                "field_columns"
            ]
        );
        assert_eq!((value["schema"].as_i64(), value["format"].as_str(), value["sale_code"].as_str()), (Some(2), Some("diff"), Some("")));
        // Không có nhóm file Excel so trực tiếp (CONTRACT-v5 §5) → 「color」, `compare` rỗng.
        assert_eq!((value["mode"].as_str(), value["compare"].clone()), (Some(MODE_COLOR), serde_json::json!([])));
        assert_eq!(value["title"], "【1107号 差分リスト（実施店パターン6510）】");
        assert_eq!(value["sheet"], "出力_1107号");
        assert_eq!(value["xlsx"], "1107号_差分リスト_YO202610221400.xlsx");
        assert_eq!(value["lists"], serde_json::json!({"sources": 2, "first": "YO202610211400", "latest": "YO202610221400", "files": [F1, F3]}));
        assert_eq!(value["inputs"]["used"], serde_json::json!([F1]));
        assert!(value["list_db"].is_null());
        assert_eq!(value["counts"], serde_json::json!({"追加": 1, "変更": 1, "削除": 0, "枝番のみ": 1}));
        assert_eq!(value["sections"].as_array().unwrap().iter().map(|s| s["label"].as_str().unwrap()).collect::<Vec<_>>(), ["1日目", THROUGH]);
        let row = &value["sections"][1]["rows"][0];
        assert_eq!(
            row.as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>(),
            ["no", "key", "kind", "dpt", "cls", "dept", "theme", "maker", "name", "price", "change", "list", "prev_list", "section", "fields"]
        );
        assert_eq!(
            (row["no"].as_str(), row["kind"].as_str(), row["change"].as_str(), row["section"].as_str()),
            (Some("0222-01"), Some("変更"), Some("枝番 00→01：（変更箇所の記載なし）"), Some(THROUGH))
        );
        assert_eq!(value["branch_only"][0]["change"], "枝番 00→01：内容変更なし（×印）");
        assert_eq!(value["branch_only"][0]["section"], "1日目");
        assert_eq!(value["deleted"], Value::Array(Vec::new()));
        assert_eq!(value["dpt_summary"]["rows"][0], serde_json::json!({"dpt": "561", "cls": "果実", "dept": "青果部", "追加": 1, "変更": 1, "削除": 0, "枝番のみ": 1, "合計": 3}));
        assert_eq!(value["dpt_summary"]["total"]["合計"], 3);
        assert_eq!(value["unread_grid"], Value::Array(Vec::new()));
        assert_eq!(meta.info_line(), "1107号｜リスト YO202610211400 ～ YO202610221400（2 ファイル）｜出力 2026/11/02 15:04");
        meta.first = meta.latest.clone();
        assert_eq!(meta.info_line(), "1107号｜リスト YO202610221400（2 ファイル）｜出力 2026/11/02 15:04");
        (meta.first, meta.latest) = (String::new(), String::new());
        assert_eq!(meta.info_line(), "1107号｜リスト —（2 ファイル）｜出力 2026/11/02 15:04");
        assert_eq!(meta.xlsx_name(), "1107号_差分リスト.xlsx");
        let none = BTreeMap::new();
        assert_eq!(
            print_span(&[F3.into(), "x.pdf".into(), F1.into(), "1107号YO202610231200済.pdf".into()], &none),
            ("YO202610211400".into(), "YO202610231200".into(), "YO202610231200".into())
        );
        assert_eq!(print_span(&["x.pdf".into()], &none), (String::new(), String::new(), String::new()));
        // List Excel: lượt in theo 作成日時 của file (nhãn 「Excel MM/DD HH:MM」, dấu yyyymmddHHMM); file Excel không biết
        // 作成日時 thì bỏ qua như PDF không có dấu YO.
        let created = BTreeMap::from([("a.xlsx".to_string(), fromisoformat("2026-10-30T12:20:01").unwrap()), ("b.xlsx".to_string(), fromisoformat("2026-10-21T09:00:00").unwrap())]);
        assert_eq!(
            print_span(&[F2.into(), "a.xlsx".into(), "b.xlsx".into(), "c.xlsx".into()], &created),
            ("Excel 10/21 09:00".into(), "Excel 10/30 12:20".into(), "202610301220".into())
        );
        meta.stamp = "202610301220".into();
        assert_eq!(meta.xlsx_name(), "1107号_差分リスト_202610301220.xlsx");
        // List Excel: tên theo セール指定コード (CONTRACT-v4 §A.3) ở tiêu đề / sheet / ô G2 / tên file; không có cả mã lẫn 号
        // (List PDF chạy không --issue) → bỏ phần tên.
        meta.sale_code = "３６土".into();
        assert_eq!((meta.label(), meta.sheet(), meta.xlsx_name()), ("３６土".to_string(), "出力_３６土".to_string(), "３６土_差分リスト_202610301220.xlsx".to_string()));
        assert_eq!(meta.info_line(), "３６土｜リスト —（2 ファイル）｜出力 2026/11/02 15:04");
        assert_eq!(result_value(&meta, &diff, &[], Value::Null)["title"], "【３６土 差分リスト（実施店パターン6510）】");
        (meta.sale_code, meta.issue) = (String::new(), String::new());
        assert_eq!((meta.sheet(), meta.xlsx_name(), title_of(&meta.label(), &[])), ("出力_差分リスト".to_string(), "差分リスト_202610301220.xlsx".to_string(), "【差分リスト】".to_string()));
        assert_eq!(meta.info_line(), "リスト —（2 ファイル）｜出力 2026/11/02 15:04");
        // Ký tự không dùng được trong tên file / tên sheet → `_` (ô G2 / tiêu đề giữ đúng chữ); tên sheet tối đa 31 ký tự.
        meta.sale_code = "36/土:".into();
        assert_eq!((meta.sheet(), meta.xlsx_name(), meta.info_line()), ("出力_36_土_".to_string(), "36_土__差分リスト_202610301220.xlsx".to_string(), "36/土:｜リスト —（2 ファイル）｜出力 2026/11/02 15:04".to_string()));
        meta.sale_code = "あ".repeat(40);
        assert_eq!(meta.sheet().chars().count(), 31);
        assert!(valid_issue("1121") && valid_issue("815") && !valid_issue("12") && !valid_issue("11a1") && !valid_issue("123456"));
    }

    #[test]
    fn page_text_drops_store_grid() {
        let grid: String = (201..215).map(|c| format!("{c}\n店{c}\n")).collect();
        let text = page_text(&format!("しらす・鮪丼\n\n585\n寿司\n  500 円\n{grid}末尾"));
        assert_eq!(text, "しらす・鮪丼\n585\n寿司\n500 円\n末尾");
    }

    /// Tên xuống dòng (bộ đọc nối bằng khoảng trắng) → bỏ khoảng trắng khi ít nhất một bên là chữ toàn角 (như file mẫu);
    /// khoảng trắng thật cùng dòng và chỗ xuống dòng giữa hai chữ ASCII giữ.
    #[test]
    fn display_name_rejoins_wrapped_name_lines() {
        let mut r = ListRecord::new("0241".into(), 0, "豚肉 <一例として> ・国産豚肉肩ロースし ゃぶしゃぶ用 230 g".into());
        r.raw_text = "販促商品リスト(チラシ)\n豚肉 <一例として> ・国産豚肉肩ロースし\nゃぶしゃぶ用 230 g\n更新されてません\n".into();
        assert_eq!(display_name(&r), "豚肉 <一例として> ・国産豚肉肩ロースしゃぶしゃぶ用 230 g");
        r.name = "刺身用 本まぐろ".into();
        r.raw_text = "刺身用 本まぐろ\n".into();
        assert_eq!(display_name(&r), "刺身用 本まぐろ");
        r.name = "ブラックフライ デー".into();
        r.raw_text = "x\nブラックフライ \n デー\n".into();
        assert_eq!(display_name(&r), "ブラックフライデー");
        // Một bên ASCII (file mẫu 0026-01 / 0241-02 / 0289-03): bỏ khoảng trắng.
        r.name = "●早ゆで3 分ペンネ(150g) ●グラタン".into();
        r.raw_text = "●早ゆで3\n分ペンネ(150g) ●グラタン".into();
        assert_eq!(display_name(&r), "●早ゆで3分ペンネ(150g) ●グラタン");
        r.name = "袋(1 5枚) ●ホームパイ(38枚)".into();
        r.raw_text = "袋(1 5枚)\n●ホームパイ(38枚)".into();
        assert_eq!(display_name(&r), "袋(1 5枚)●ホームパイ(38枚)");
        r.name = "スぺシャルブレンド SAP ●リッチブレンド SAP".into();
        r.raw_text = "スぺシャルブレンド\nSAP ●リッチブレンド SAP".into();
        assert_eq!(display_name(&r), "スぺシャルブレンドSAP ●リッチブレンド SAP");
        // Hai bên đều ASCII: giữ.
        r.name = "Premium 1 .7mm".into();
        r.raw_text = "Premium 1\n.7mm".into();
        assert_eq!(display_name(&r), "Premium 1 .7mm");
        r.name = "  ".into();
        assert_eq!(display_name(&r), "");
    }

    /// 「リスト（ファイル・ページ）」: trang trong file PDF (`page_index`; List 6511 ghép sau List 6510 in 「1 of 2」 → trang
    /// 44 của file); bộ đọc không có thì số trang in; không biết trang thì chỉ tên file.
    #[test]
    fn list_ref_uses_page_in_file() {
        let mut r = rec("0003", 1, "乾電池", 300, &[1], F1, 44);
        r.page_no = 1;
        assert_eq!(list_ref(&r), "1107号YO202610211400.pdf・44ページ");
        r.page_index = 0;
        assert_eq!(list_ref(&r), "1107号YO202610211400.pdf・1ページ");
        r.page_no = 0;
        assert_eq!(list_ref(&r), F1);
    }

    /// File đính kèm: thuộc 号 theo tên file hoặc kỳ in trên trang; trang in 号 khác hoặc không xác định được → không dùng.
    #[test]
    fn upload_must_belong_to_issue() {
        let mut page = ListRecord::new("0001".into(), 0, "x".into());
        page.raw_text = "0001-00 202610121200\n6530\n１１／２１号土曜セール食\n".into();
        let printed = printed_issues([&page].into_iter());
        assert_eq!(printed, BTreeSet::from([(11, 21)]));
        assert!(issue_is("1121", (11, 21)) && issue_is("815", (8, 15)) && issue_is("0905", (9, 5)) && !issue_is("1121", (11, 14)));
        assert!(upload_belongs("1121", "1121", &printed).is_ok());
        assert!(upload_belongs("1121", "", &printed).is_ok());
        assert!(upload_belongs("1121", "1121", &BTreeSet::new()).is_ok());
        let unknown = upload_belongs("1121", "", &BTreeSet::new()).unwrap_err();
        assert!(unknown.0.contains("không xác định được kỳ") && unknown.1 == "no_issue", "{unknown:?}");
        let other = upload_belongs("1114", "", &printed).unwrap_err();
        assert_eq!((other.0.as_str(), other.1), ("trang List ghi kỳ 11/21号, không phải kỳ 1114", "page_issue"));
        assert_eq!(other.2["printed"][0], "11/21号");
        assert!(upload_belongs("1114", "1114", &printed).is_err());
    }

    /// `inputs` của result.json: `used` = file đính kèm được dùng theo thứ tự đính kèm; mỗi file bỏ có đúng `name` /
    /// `reason` / `code` / `params`; cảnh báo thiếu trang có `file` / `detail`.
    #[test]
    fn inputs_field_shape() {
        let diff = diff_list(&[rec("0001", 0, "まぐろ", 398, &[1], F1, 1)]);
        let meta = Meta {
            issue: "1107".into(),
            files: vec![F1.into(), F2.into()],
            attached: vec![F1.into(), F2.into()],
            latest: "YO202610221200".into(),
            skipped: vec![
                Skip::new("1121号YO202610121200.pdf".into(), "tên file không thuộc kỳ 1107".into(), "other_issue", object([("named", Value::from("1121"))])),
                Skip::new("コピー.pdf".into(), format!("trùng nội dung với {F1} trong lượt này"), "duplicate_in_batch", object([("same", Value::from(F1))])),
            ],
            page_warnings: vec![PageWarning { file: F2.into(), detail: "thiếu trang [2], số trang trùng=0".into() }],
            ..Default::default()
        };
        let value = result_value(&meta, &diff, &[], Value::Null);
        let inputs = value["inputs"].as_object().unwrap();
        assert_eq!(inputs.keys().map(String::as_str).collect::<Vec<_>>(), ["used", "skipped", "page_warnings"]);
        assert_eq!(value["inputs"]["used"], value["lists"]["files"]);
        let skipped = value["inputs"]["skipped"].as_array().unwrap();
        for s in skipped {
            assert_eq!(s.as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>(), ["name", "reason", "code", "params"]);
        }
        assert_eq!((skipped[0]["code"].as_str(), skipped[0]["params"]["named"].as_str()), (Some("other_issue"), Some("1121")));
        assert_eq!((skipped[1]["code"].as_str(), skipped[1]["params"]["same"].as_str()), (Some("duplicate_in_batch"), Some(F1)));
        assert_eq!(value["inputs"]["page_warnings"][0]["file"], F2);
        let bare = result_value(&Meta { issue: "1107".into(), files: vec!["a.pdf".into()], ..Default::default() }, &diff, &[], Value::Null);
        assert_eq!((bare["inputs"]["skipped"].clone(), bare["inputs"]["page_warnings"].clone()), (Value::Array(Vec::new()), Value::Array(Vec::new())));
    }

    /// 3 bản từ bảng cửa hàng: 日常版 = 日常型版 ∪ IY3 (bảng thiếu store_limits.IY3 → 3 mã của R2); bảng thiếu bản → lỗi.
    #[test]
    fn patterns_include_iy3_in_daily_only() {
        let p = patterns();
        assert_eq!(p.iter().map(|p| p.sheet.as_str()).collect::<Vec<_>>(), ["出力_日常版", "出力_郊外小型版", "出力_毎日来店型版"]);
        assert_eq!(p.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["【日常版（IY3店舗含む）】", "【郊外小型版】", "【毎日来店型版】"]);
        assert_eq!(p[0].stores, ["202", "204", "505", "508", "588"].map(String::from).into_iter().collect::<BTreeSet<String>>());
        assert_eq!(p[1].stores, BTreeSet::from(["203".to_string()]));
        assert_eq!(p[2].stores, BTreeSet::from(["275".to_string()]));
        assert_eq!((p[0].names.get("202").map(String::as_str), p[0].names.get("588").map(String::as_str)), (Some("下板橋"), Some("新田")));
        let bare = StoreEditions::parse(&TABLE.replace("\"IY3\"", "\"IY9\"")).unwrap();
        assert!(patterns_from(&bare).unwrap()[0].stores.contains("588"));
        assert!(patterns_from(&StoreEditions::parse(r#"{"editions": {"日常型版": {"stores": {}}}}"#).unwrap()).is_err());
    }

    /// Chia bản (CONTRACT-v2b): mã ở bản khi số mới nhất có cửa hàng của bản còn bán (IY 505 chỉ thuộc 日常版; cửa hàng
    /// ngoài bảng không thuộc bản nào); mất hết cửa hàng của bản (0070: 505 ×) → mục 削除 của bản đó (bảng chung vẫn ở mục
    /// ngày, người dùng 2026-11-10); 削除
    /// (xám hết) ở các bản của số gần nhất trước đó chưa xám hết — không phải số đầu; mã chỉ có một số xám hết → không ở
    /// bản nào; ×印 không phải 削除 (追加 có số × ở mục ngày, 変更 mọi số × ở 枝番のみ của bản).
    #[test]
    fn editions_membership_and_deleted() {
        let records = vec![
            grid(rec("0040", 0, "A", 100, &[1], F1, 1), &gray_except(&["204"])),
            grid(rec("0041", 0, "B", 100, &[1], F1, 2), &gray_except(&["505"])),
            grid(rec("0042", 0, "C", 100, &[1], F1, 3), &gray_except(&["999"])),
            grid(rec("0043", 0, "D", 100, &[1], F1, 4), &gray_except(&["203", "275"])),
            grid(rec("0019", 0, "冷凍うどん", 258, &[2], F1, 5), &["275"]),
            grid(rec("0019", 1, "冷凍うどん", 268, &[2], F2, 1), &gray_except(&[])),
            grid(rec("0020", 0, "ぶどう", 498, &[1], F1, 6), &gray_except(&[])),
            grid(rec("0021", 0, "玉ねぎ", 138, &[1], F1, 7), &gray_except(&["275"])),
            grid(rec("0021", 1, "玉ねぎ", 158, &[1], F2, 2), &gray_except(&["203"])),
            grid(rec("0021", 2, "玉ねぎ", 158, &[1], F3, 1), &gray_except(&[])),
            grid(rec("0030", 0, "早生ふじ", 580, &[1], F1, 8), &[]),
            crossed(grid(rec("0030", 1, "早生ふじ", 580, &[1], F2, 3), &[])),
            crossed(grid(rec("0031", 1, "みかん", 399, &[1], F2, 4), &gray_except(&["202"]))),
            grid(rec("0070", 0, "レタス", 158, &[1], F1, 9), &gray_except(&["505", "999"])),
            grid(rec("0070", 1, "レタス", 158, &[1], F2, 5), &gray_except(&["999"])),
        ];
        let out = editions(&records, &patterns());
        assert_eq!(out.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(), ["日常版", "郊外小型版", "毎日来店型版"]);
        let nos = |rows: &[Row]| rows.iter().map(|r| r.no.clone()).collect::<Vec<_>>();
        let days = |e: &Edition| edition_rows(e).into_iter().map(|(label, no, kind, _, _)| (label.to_string(), no.to_string(), kind)).collect::<Vec<_>>();
        let day = |no: &str, kind: &'static str| ("1日目".to_string(), no.to_string(), kind);
        assert_eq!(days(&out[0]), [day("0030-01", KIND_ADDED), day("0040-00", KIND_ADDED), day("0041-00", KIND_ADDED)]);
        assert_eq!((nos(&out[0].deleted), nos(&out[0].branch_only)), (vec!["0019-01".to_string(), "0070-01".to_string()], vec!["0031-01".to_string()]));
        assert_eq!((out[0].deleted[1].kind, out[0].deleted[1].change.as_str()), (KIND_DELETED, "枝番 00→01：実施店（日常版）全店×"));
        assert_eq!(days(&out[1]), [day("0030-01", KIND_ADDED), day("0043-00", KIND_ADDED)]);
        assert_eq!((nos(&out[1].deleted), nos(&out[1].branch_only)), (vec!["0019-01".to_string(), "0021-02".to_string()], Vec::<String>::new()));
        assert_eq!(days(&out[2]), [day("0030-01", KIND_ADDED), day("0043-00", KIND_ADDED)]);
        assert!(out[2].deleted.is_empty() && out[2].branch_only.is_empty());
        assert_eq!(out.iter().map(Edition::counts).collect::<Vec<_>>(), [(3, 0, 2, 1), (2, 0, 2, 0), (2, 0, 0, 0)]);
        // Bảng chung không đổi: mọi mã một dòng (0042 / 0070 không thuộc bản nào vẫn ở đây; 0020 xám hết ngay số đầu → 削除).
        let diff = diff_list(&records);
        assert_eq!(nos(&diff.deleted), ["0019-01", "0020-00", "0021-02"]);
        assert_eq!(nos(&diff.sections[0].rows), ["0030-01", "0040-00", "0041-00", "0042-00", "0043-00", "0070-01"]);
        // Dòng 削除 của bản: cột như bảng chung, 変更内容 thêm 「実施店」 của bản; 金額 rơi về giá chung (lưới xám hết).
        let gone = &out[1].deleted[1];
        let common = diff.deleted.iter().find(|r| r.no == "0021-02").unwrap();
        assert_eq!((gone.kind, gone.section.as_str(), gone.list.as_str(), gone.price.as_str()), (KIND_DELETED, "1日目", common.list.as_str(), "158円"));
        assert_eq!(
            gone.change,
            "【10/21 14:00】新規（枝番00）\n【10/22 12:00】枝番 00→01：（変更箇所の記載なし）／実施店：追加 203習志野台\n【10/22 14:00】枝番 01→02：（変更箇所の記載なし）（全店舗グレー）／実施店：削除 203習志野台"
        );
        assert!(common.change.ends_with("枝番 01→02：（変更箇所の記載なし）（全店舗グレー）"), "{}", common.change);
        // ×印: 変更内容 như bảng chung (cửa hàng không đổi → không có 実施店).
        let crossed_row = &out[0].sections[0].rows[0];
        assert_eq!(crossed_row.change, "【10/21 14:00】新規（枝番00）\n【10/22 12:00】枝番 00→01：内容変更なし（×印）");
        assert_eq!(out[0].branch_only[0].change, "枝番 00→01：内容変更なし（×印）");
    }

    /// 金額 của bản (luật hệ thống cũ, 1114 0006-01): 売価 358円, 差替え価格 ①店のみ 348円; cửa hàng của 郊外小型版 phần lớn
    /// mang dấu ① → 「348円（①店のみ）」, bản khác 358円; hai nhóm bằng số cửa hàng khác giá → 価格未確定; không có dấu nhóm
    /// / có 複数売価 / lưới xám hết → 金額 của bảng chung (`price_text`).
    #[test]
    fn edition_price_follows_majority_group() {
        let p = patterns();
        let a = grid(rec("0006", 0, "炒飯", 358, &[2], F1, 1), &[]);
        let mut b = grid(rec("0006", 1, "炒飯", 358, &[2], F2, 1), &[]);
        b.group_price = Some(object([("ex", Value::from(348)), ("group", Value::from("①")), ("in", Value::from(375))]));
        b.store_groups = [("203", "①Ａ")].map(|(s, m)| (s.to_string(), m.to_string())).into_iter().collect();
        assert_eq!(price_for(&b, &p[1]), "348円（①店のみ）");
        assert_eq!(price_for(&b, &p[0]), "358円");
        assert_eq!(price_text(&b), "358円（①店のみ 348円）");
        let out = editions(&[a, b.clone()], &p);
        let prices: Vec<&str> = out.iter().map(|e| e.sections[0].rows[0].price.as_str()).collect();
        assert_eq!(prices, ["358円", "348円（①店のみ）", "358円"]);
        assert_eq!(diff_list(&[b.clone()]).sections[0].rows[0].price, "358円（①店のみ 348円）");
        // Hai nhóm bằng số cửa hàng, khác giá → không chọn bừa.
        b.store_groups.insert("202".into(), "①".into());
        let mut tie = p[0].clone();
        tie.stores = ["202", "204"].map(String::from).into_iter().collect();
        assert_eq!(price_for(&b, &tie), "価格未確定（同数グループ）：348円（①店のみ）／358円");
        // Nhóm của bảng giá theo dòng (group_prices) cũng dùng được; nhóm thắng không có giá bằng 円 → giá chung.
        let mut c = b.clone();
        c.group_price = None;
        c.group_prices = vec![("①".into(), Some(338), Some(365)), ("②".into(), None, None)];
        assert_eq!(price_for(&c, &p[1]), "338円（①店のみ）");
        c.store_groups.insert("203".into(), "②".into());
        assert_eq!(price_for(&c, &p[1]), price_text(&c));
        // Không áp được: có 複数売価; lưới xám hết (không cửa hàng nào của bản còn bán); không có dấu nhóm.
        let mut multi = b.clone();
        multi.multi_prices = vec![(1, 358, 386), (2, 680, 734)];
        multi.multi_price_units = vec!["パック".into(), "パック".into()];
        assert_eq!(price_for(&multi, &p[1]), price_text(&multi));
        let gone = grid(b.clone(), &gray_except(&[]));
        assert_eq!(price_for(&gone, &p[1]), "358円（①店のみ 348円）");
        let mut plain = b;
        plain.store_groups.clear();
        assert_eq!(price_for(&plain, &p[1]), price_text(&plain));
    }

    /// 変更内容 của bản: các dòng như bảng chung; số sau số đầu thêm 「／実施店：…」 khi cửa hàng của bản đổi so với số
    /// liền trước (1024 0079: 00 xám 505, 01 hết xám 505 nhưng xám 204 → chỉ 日常版 ghi); số đầu (kể cả mã chỉ có một
    /// số ≥ 01) không có 実施店; quá 10 cửa hàng ghi số cửa hàng.
    #[test]
    fn edition_change_adds_store_change() {
        let p = patterns();
        let a = grid(rec("0079", 0, "かつおたたき", 238, &[1, 2], F1, 1), &["505"]);
        let b = grid(rec("0079", 1, "かつおたたき", 238, &[1, 2], F2, 1), &["204"]);
        let c = grid(rec("0079", 2, "かつおたたき", 238, &[1, 2], F3, 1), &["202", "204"]);
        assert_eq!(store_change_text(&a, &b, &p[0]), "実施店：追加 505洋光台、削除 204磯子");
        assert_eq!(store_change_text(&a, &b, &p[1]), "");
        let out = editions(&[a.clone(), b.clone(), c.clone()], &p);
        assert_eq!(
            edition_rows(&out[0]),
            [(
                "1,2日目",
                "0079-02",
                KIND_ADDED,
                "238円",
                "【10/21 14:00】新規（枝番00）\n【10/22 12:00】枝番 00→01：（変更箇所の記載なし）／実施店：追加 505洋光台、削除 204磯子\n【10/22 14:00】枝番 01→02：（変更箇所の記載なし）／実施店：削除 202下板橋"
            )]
        );
        // Bản không đổi cửa hàng: đúng 変更内容 của bảng chung (không còn 「実施店（他版）」).
        let common = &diff_list(&[a.clone(), b.clone(), c.clone()]).sections[0].rows[0];
        assert_eq!(out[1].sections[0].rows[0].change, common.change);
        assert!(!out.iter().flat_map(|e| e.sections.iter().flat_map(|s| &s.rows)).any(|r| r.change.contains("他版")));
        // Chỉ có số 01 (số đầu, không có số trước): không có 実施店.
        let only = editions(std::slice::from_ref(&b), &p);
        assert_eq!(edition_rows(&only[0]), [("1,2日目", "0079-01", KIND_CHANGED, "238円", "枝番 00→01：（変更箇所の記載なし）")]);
        // Quá 10 cửa hàng → số cửa hàng.
        let mut many = p[0].clone();
        many.stores = (0..12).map(|i| format!("{}", 700 + i)).collect();
        let mut e = b.clone();
        e.stores_all = many.stores.iter().cloned().collect();
        e.stores_excluded.clear();
        let mut f = e.clone();
        f.stores_excluded = e.stores_all.iter().cloned().collect();
        assert_eq!(store_change_text(&f, &e, &many), "実施店：追加 12店舗");
        assert_eq!(store_change_text(&e, &f, &many), "実施店：削除 12店舗");
    }

    /// result.json: `editions` = 3 bản theo thứ tự `PATTERNS`, mỗi bản key / title / sheet / stores / counts / các mục
    /// ngày có dòng / deleted / branch_only; dòng đủ trường như dòng bảng chung.
    #[test]
    fn result_json_editions() {
        let records = vec![
            grid(rec("0388", 0, "キムチ", 178, &[1], F1, 43), &gray_except(&["203"])),
            grid(rec("0222", 1, "若鶏モモ肉", 108, &[], F1, 4), &["275"]),
            crossed(grid(rec("0249", 1, "サンふじりんご", 790, &[1], F3, 1), &gray_except(&["202"]))),
        ];
        let diff = diff_list(&records);
        let out = editions(&records, &patterns());
        let value = result_value(&Meta { issue: "1107".into(), ..Default::default() }, &diff, &out, Value::Null);
        let editions = value["editions"].as_array().unwrap();
        assert_eq!(editions.len(), 3);
        assert_eq!(
            editions[0].as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>(),
            ["key", "title", "sheet", "stores", "counts", "sections", "deleted", "branch_only"]
        );
        assert_eq!(editions.iter().map(|e| e["sheet"].as_str().unwrap()).collect::<Vec<_>>(), ["出力_日常版", "出力_郊外小型版", "出力_毎日来店型版"]);
        assert_eq!(editions[0]["title"], "【日常版（IY3店舗含む）】");
        assert_eq!(editions[0]["stores"][0], serde_json::json!({"code": "202", "name": "下板橋"}));
        assert_eq!(editions[0]["counts"], serde_json::json!({"追加": 0, "変更": 1, "削除": 0, "枝番のみ": 1}));
        assert_eq!(editions[1]["counts"], serde_json::json!({"追加": 1, "変更": 1, "削除": 0, "枝番のみ": 0}));
        assert_eq!(editions[2]["counts"], serde_json::json!({"追加": 0, "変更": 0, "削除": 0, "枝番のみ": 0}));
        assert_eq!(editions[1]["sections"].as_array().unwrap().iter().map(|s| s["label"].as_str().unwrap()).collect::<Vec<_>>(), ["1日目", THROUGH]);
        assert_eq!((editions[2]["sections"].clone(), editions[2]["deleted"].clone()), (Value::Array(Vec::new()), Value::Array(Vec::new())));
        let row = &editions[0]["branch_only"][0];
        assert_eq!(row.as_object().unwrap().keys().collect::<Vec<_>>(), value["branch_only"][0].as_object().unwrap().keys().collect::<Vec<_>>());
        assert_eq!(row, &value["branch_only"][0]);
    }

    /// Thư mục tạm riêng của một test.
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("flyer-check-list-alloc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Bước lọc trước khi đọc: tên mang 号 khác → `other_issue` mà không mở file (file không cần tồn tại); cùng nội dung
    /// (kể cả cùng một file đính kèm hai lần) → `duplicate_in_batch` {same}; hai file khác nội dung cùng tên → lỗi.
    #[test]
    fn screen_files_other_issue_by_name_and_duplicate_in_batch() {
        let dir = scratch("screen");
        let write = |name: &str, body: &str| {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            path
        };
        let a = write("1107号YO202609281200.pdf", "%PDF-a");
        let b = write("1107号YO202609281800.pdf", "%PDF-b");
        let copy = write("コピー.pdf", "%PDF-a");
        let other = dir.join("1121号YO202610121200.pdf");
        let (kept, skipped) = screen_files(Some("1107"), &[a.clone(), b, copy, other, a.clone()]).unwrap();
        assert_eq!(
            kept.iter().map(|k| (k.index, k.name.as_str(), k.named.as_str())).collect::<Vec<_>>(),
            [(0, "1107号YO202609281200.pdf", "1107"), (1, "1107号YO202609281800.pdf", "1107")]
        );
        let shown: Vec<(usize, &str, &str)> = skipped.iter().map(|(i, s)| (*i, s.file.as_str(), s.code)).collect();
        assert_eq!(shown, [(2, "コピー.pdf", "duplicate_in_batch"), (3, "1121号YO202610121200.pdf", "other_issue"), (4, "1107号YO202609281200.pdf", "duplicate_in_batch")]);
        assert_eq!(skipped[0].1.params["same"], "1107号YO202609281200.pdf");
        assert_eq!(skipped[1].1.params["named"], "1121");
        assert_eq!(skipped[1].1.reason, "tên file không thuộc kỳ 1107");
        let wide = write("１１０７号YO202609291200.pdf", "%PDF-c");
        let wide_other = dir.join("１１２１号YO202610121200.pdf");
        let (kept, skipped) = screen_files(Some("1107"), &[wide, wide_other]).unwrap();
        assert_eq!(kept.iter().map(|k| (k.index, k.named.as_str())).collect::<Vec<_>>(), [(0, "1107")]);
        assert_eq!((skipped[0].0, skipped[0].1.code, skipped[0].1.params["named"].as_str()), (1, "other_issue", Some("1121")));
        // Không có --issue: không kiểm 号 trong tên file (chỉ bỏ trùng nội dung).
        let named_other = write("1121号YO202610121800.pdf", "%PDF-d");
        let (kept, skipped) = screen_files(None, &[a.clone(), named_other, a.clone()]).unwrap();
        assert_eq!((kept.len(), skipped.iter().map(|(i, s)| (*i, s.code)).collect::<Vec<_>>()), (2, vec![(2, "duplicate_in_batch")]));
        let twin = write("x/1107号YO202609281200.pdf", "%PDF-other");
        assert!(screen_files(Some("1107"), &[a, twin]).unwrap_err().contains("cùng tên"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lượt không có file (không bật List đã lưu) → từ chối; mọi file đều mang 号 khác → lỗi nêu từng file, không đọc PDF
    /// nào, không ghi gì.
    #[test]
    fn run_requires_usable_attached_files() {
        let dir = scratch("run");
        assert_eq!(run(Some(&table()), Some("1107"), &[], &dir, None).unwrap_err(), NO_FILES);
        let other = dir.join("1121号YO202610121200.pdf");
        std::fs::write(&other, "not a pdf").unwrap();
        let err = run(Some(&table()), Some("1107"), &[other], &dir.join("out"), None).unwrap_err();
        assert_eq!(err, "Không có file List nào dùng được cho kỳ 1107: 1121号YO202610121200.pdf — tên file không thuộc kỳ 1107");
        assert!(!dir.join("out").exists());
        assert_eq!(run(Some(&table()), None, &[], &dir, None).unwrap_err(), NO_FILES);
        assert_eq!(run(Some(&table()), Some("11a7"), &[], &dir, None).unwrap_err(), "号 không hợp lệ: \"11a7\" (chỉ nhận 3–5 chữ số)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Sau khi đọc: chỉ dùng file của đúng 号 có trang List; file thiếu trang vẫn dùng (cảnh báo). Kết quả chỉ tính trên
    /// bản ghi của file được dùng (mã chỉ có ở file bỏ thì không hiện).
    #[test]
    fn result_computed_only_from_used_files() {
        let file = |name: &str, named: &str, index: usize| Attached { index, path: PathBuf::from(name), name: name.into(), named: named.into() };
        let page = |mut r: ListRecord, page_no: i64, page_total: i64, issue_line: &str| {
            (r.page_no, r.page_total, r.page_index) = (page_no, page_total, page_no);
            r.raw_text = format!("{}-{:02} 202609281200\n6510\n{issue_line}\n", r.list_no, r.edaban);
            r
        };
        let (a, b, c, d, e, f) = (F1, F2, "list-1114.pdf", F4, "noname.pdf", "blank.pdf");
        let records = vec![
            page(rec("0001", 0, "まぐろ", 398, &[1], a, 1), 1, 2, "１１／０７号土曜セール食"),
            page(rec("0002", 0, "国産豚こま", 238, &[1], a, 2), 2, 2, "１１／０７号土曜セール食"),
            page(rec("0001", 1, "まぐろ", 380, &[1], b, 1), 1, 3, "１１／０７号土曜セール食"),
            page(gray_all(rec("0002", 1, "国産豚こま", 218, &[1], b, 2)), 2, 3, "１１／０７号土曜セール食"),
            page(rec("0003", 0, "鮭", 298, &[2], c, 1), 1, 1, "１１／１４号土曜セール食"),
            page(rec("0004", 0, "牛乳", 188, &[], e, 1), 1, 1, "販促商品リスト"),
        ];
        let kept = vec![file(a, "1107", 0), file(b, "1107", 1), file(c, "", 2), file(d, "1107", 3), file(e, "", 4), file(f, "", 5)];
        let selection = select_used(Some("1107"), kept, records.clone());
        assert_eq!(selection.used.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), [a, b]);
        let skipped: Vec<(usize, &str, &str)> = selection.skipped.iter().map(|(i, s)| (*i, s.file.as_str(), s.code)).collect();
        assert_eq!(skipped, [(2, c, "page_issue"), (3, d, "no_pages"), (4, e, "no_issue"), (5, f, "no_pages")]);
        assert_eq!(selection.skipped[0].1.params["printed"][0], "11/14号");
        assert_eq!(selection.page_warnings, [PageWarning { file: b.into(), detail: "thiếu trang [3], số trang trùng=0".into() }]);
        assert_eq!(
            page_check_detail(&format!("{b} (lượt in of 9): thiếu trang [6, 7], số trang trùng=0"), b).as_deref(),
            Some("lượt in of 9: thiếu trang [6, 7], số trang trùng=0")
        );
        assert_eq!(page_check_detail(&format!("{a}: thiếu trang [2], số trang trùng=0"), b), None);
        let diff = diff_list(&selection.records);
        assert_eq!(day_rows(&diff), [("1日目", "0001-01", KIND_ADDED)]);
        assert_eq!(diff.deleted.iter().map(|r| (r.no.as_str(), r.kind)).collect::<Vec<_>>(), [("0002-01", KIND_DELETED)]);
        // Không có --issue: không kiểm kỳ (file in 11/14号, file không xác định được kỳ vẫn dùng), chỉ bỏ file không có trang.
        let loose = select_used(None, vec![file(c, "", 0), file(d, "1107", 1), file(e, "", 2)], records.clone());
        assert_eq!(loose.used.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), [c, e]);
        assert_eq!(loose.skipped.iter().map(|(i, s)| (*i, s.code)).collect::<Vec<_>>(), [(1, "no_pages")]);
        // Chỉ đính kèm file sau: số đầu tiên 01 → 変更 (trang không in 前回出力枝番: 「枝番 01」), 0002-01 xám hết → 削除.
        let only_b = select_used(Some("1107"), vec![file(b, "1107", 0)], records);
        let diff = diff_list(&only_b.records);
        assert_eq!(day_rows(&diff), [("1日目", "0001-01", KIND_CHANGED)]);
        assert_eq!(diff.sections[0].rows[0].change, "枝番 01：（変更箇所の記載なし）");
        assert_eq!(diff.deleted[0].change, "枝番 01：（変更箇所の記載なし）（全店舗グレー）");
    }

    /// Đọc các phần của file xlsx (tên phần, nội dung).
    fn xlsx_parts(path: &Path) -> Vec<(String, String)> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        (0..zip.len())
            .map(|i| {
                let mut entry = zip.by_index(i).unwrap();
                let mut body = String::new();
                std::io::Read::read_to_string(&mut entry, &mut body).unwrap();
                (entry.name().to_string(), body)
            })
            .collect()
    }

    /// Bộ đọc giả: bản ghi dựng sẵn của các file có tên trong `paths` (bản sao file đã lưu mang đúng tên gốc); file tên
    /// `broken.pdf` làm cả lần đọc lỗi như ODL.
    fn fake_reader(records: &[ListRecord]) -> impl Fn(&[PathBuf]) -> Result<Vec<ListRecord>, String> + '_ {
        move |paths: &[PathBuf]| {
            let names: Vec<String> = paths.iter().map(|p| file_name(&p.to_string_lossy())).collect();
            if let Some(i) = names.iter().position(|n| n == "broken.pdf") {
                return Err(format!("ODL thất bại (exit 1): Error: 'doc-{:03}.pdf' is not a valid PDF file (corrupted or truncated content).", i + 1));
            }
            Ok(records.iter().filter(|r| names.contains(&r.source_file)).cloned().collect())
        }
    }

    /// Cả lượt với bộ đọc giả: file bỏ ở bước lọc (other_issue, duplicate_in_batch), bước đọc (unreadable: một PDF hỏng
    /// làm cả lô lỗi → đọc lại từng file, các file khác vẫn dùng) và sau khi đọc (page_issue, no_pages) xếp xen kẽ đúng
    /// thứ tự đính kèm trong `inputs.skipped`; kết quả chỉ tính trên hai file được dùng; dựng lại Excel từ result.json
    /// (`list-alloc-xlsx`) ra đúng các phần như lần đầu.
    #[test]
    fn run_skips_in_attach_order_and_rebuilds_xlsx() {
        let dir = scratch("run-order");
        let write = |name: &str, body: &str| {
            let path = dir.join(name);
            std::fs::write(&path, body).unwrap();
            path
        };
        let files = vec![
            write(F1, "%PDF-a"),
            write("1121号YO202610121200.pdf", "%PDF-a"),
            write("broken.pdf", "%PDF-1.4 garbage"),
            write("コピー.pdf", "%PDF-a"),
            write("list-1114.pdf", "%PDF-c"),
            write("blank.pdf", "%PDF-d"),
            write(F2, "%PDF-e"),
        ];
        let page = |mut r: ListRecord, issue_line: &str| {
            (r.page_no, r.page_total, r.page_index) = (1, 1, 1);
            r.raw_text = format!("{}\n{issue_line}\n", raw(Some("00"), "部門テーマ", &["380"]));
            r
        };
        let all_records = vec![
            page(rec("0001", 0, "まぐろ", 398, &[1], F1, 1), "１１／０７号土曜セール食"),
            page(rec("0003", 0, "鮭", 298, &[2], "list-1114.pdf", 1), "１１／１４号土曜セール食"),
            page(rec("0001", 1, "まぐろ", 380, &[1], F2, 1), "１１／０７号土曜セール食"),
        ];
        let calls = std::cell::RefCell::new(Vec::new());
        let inner = fake_reader(&all_records);
        let read = |paths: &[PathBuf]| {
            calls.borrow_mut().push(paths.len());
            inner(paths)
        };
        let out = run_with(Some(&table()), Some("1107"), &files, &dir.join("out"), None, &read).unwrap();
        assert_eq!(*calls.borrow(), [5, 1, 1, 1, 1, 1]);
        let inputs = &out.result["inputs"];
        assert_eq!(inputs["used"], serde_json::json!([F1, F2]));
        let skipped: Vec<(&str, &str)> = inputs["skipped"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap(), s["code"].as_str().unwrap())).collect();
        assert_eq!(
            skipped,
            [("1121号YO202610121200.pdf", "other_issue"), ("broken.pdf", "unreadable"), ("コピー.pdf", "duplicate_in_batch"), ("list-1114.pdf", "page_issue"), ("blank.pdf", "no_pages")]
        );
        let broken = inputs["skipped"][1]["reason"].as_str().unwrap();
        assert!(broken.contains("broken.pdf") && !broken.contains("doc-0"), "{broken}");
        assert_eq!((out.result["lists"]["first"].as_str(), out.result["lists"]["latest"].as_str()), (Some("YO202610211400"), Some("YO202610221200")));
        assert!(out.result["list_db"].is_null());
        assert_eq!(day_rows(&out.diff), [("1日目", "0001-01", KIND_ADDED)]);
        let row = &out.result["sections"][0]["rows"][0];
        assert_eq!(row["change"], "【10/21 14:00】新規（枝番00）\n【10/22 12:00】枝番 00→01：部門テーマ");
        assert_eq!(row["prev_list"], format!("{F1}・1ページ"));
        assert!(out.json_path.is_file() && out.xlsx_path.is_file());
        assert_eq!(out.xlsx_path.file_name().unwrap().to_string_lossy(), "1107号_差分リスト_YO202610221200.xlsx");
        let first = xlsx_parts(&out.xlsx_path);
        std::fs::remove_file(&out.xlsx_path).unwrap();
        assert_eq!(rebuild_xlsx(&out.json_path).unwrap(), out.xlsx_path);
        assert_eq!(xlsx_parts(&out.xlsx_path), first);
        // 5 sheet: bảng chung, 3 bản, DPT分類まとめ; result.json có 3 bản (lưới 202/203/204 → 日常版 + 郊外小型版).
        let workbook = first.iter().find(|(name, _)| name == "xl/workbook.xml").map(|(_, body)| body.clone()).unwrap();
        let sheets: Vec<&str> = workbook.split("<sheet name=\"").skip(1).map(|p| p.split('"').next().unwrap()).collect();
        assert_eq!(sheets, ["出力_1107号", "出力_日常版", "出力_郊外小型版", "出力_毎日来店型版", "DPT分類まとめ"]);
        assert_eq!(out.editions.iter().map(Edition::counts).collect::<Vec<_>>(), [(1, 0, 0, 0), (1, 0, 0, 0), (0, 0, 0, 0)]);
        assert_eq!(out.result["editions"][0]["sections"][0]["rows"][0]["change"], row["change"]);
        // Claude review sửa ô của bản → dựng lại theo result.json; result.json không có `editions` (chạy trước v2b) → chỉ
        // bảng chung + DPT分類まとめ.
        let mut edited = out.result.clone();
        edited["editions"][1]["sections"][0]["rows"][0]["name"] = Value::from("まぐろ（修正）");
        std::fs::write(&out.json_path, dumps_indent(&edited, 2)).unwrap();
        rebuild_xlsx(&out.json_path).unwrap();
        let parts = xlsx_parts(&out.xlsx_path);
        let sheet3 = &parts.iter().find(|(name, _)| name == "xl/worksheets/sheet3.xml").unwrap().1;
        assert!(sheet3.contains(">まぐろ（修正）<") && sheet3.contains(">【郊外小型版】<"), "{sheet3}");
        edited.as_object_mut().unwrap().remove("editions");
        std::fs::write(&out.json_path, dumps_indent(&edited, 2)).unwrap();
        rebuild_xlsx(&out.json_path).unwrap();
        let parts = xlsx_parts(&out.xlsx_path);
        let workbook = &parts.iter().find(|(name, _)| name == "xl/workbook.xml").unwrap().1;
        assert!(workbook.contains("name=\"出力_1107号\"") && workbook.contains("name=\"DPT分類まとめ\"") && !workbook.contains("出力_日常版"), "{workbook}");
        assert!(!parts.iter().any(|(name, _)| name == "xl/worksheets/sheet3.xml"));
        // Không có bảng cửa hàng của 掲載商品リスト (list-alloc-stores.json) → không chạy, như bản 1.
        let err = run_with(None, Some("1107"), &files, &dir.join("out3"), None, &read).unwrap_err();
        assert!(err.contains("list-alloc-stores.json"), "{err}");
        // Dữ liệu cho Claude review: mọi số của mã, cùng khoá với dòng của result.json; ô 変更内容 / 前回出力枝番 / giờ in.
        let input: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("out").join(REVIEW_INPUT_JSON)).unwrap()).unwrap();
        let code = &input["codes"][row["key"].as_str().unwrap()];
        assert_eq!((code["latest"]["price_ex"].as_i64(), code["previous"]["no"].as_str()), (Some(380), Some("0001-00")));
        assert_eq!(code["versions"].as_array().unwrap().len(), 2);
        assert_eq!(
            (code["latest"]["change_box"].as_str(), code["latest"]["prev_edaban"].as_str(), code["latest"]["print_time"].as_str()),
            (Some("部門テーマ"), Some("00"), Some("10/22 12:00"))
        );
        assert_eq!((code["latest"]["dpt"].as_str(), code["latest"]["cls"].as_str()), (Some("561"), Some("果実")));
        // Chỉ đính kèm file hỏng: không có file nào dùng được → lỗi nêu tên file của người dùng, không ghi kết quả.
        let err = run_with(Some(&table()), Some("1107"), &[dir.join("broken.pdf")], &dir.join("out2"), None, &read).unwrap_err();
        assert!(err.starts_with("Không có file List nào dùng được cho kỳ 1107: broken.pdf — không đọc được file PDF") && !err.contains("doc-0"), "{err}");
        assert!(!dir.join("out2").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `list-alloc-xlsx` chỉ nhận result.json schema 2: kết quả cũ chia 3 bản (schema 1) → lỗi rõ ràng, không ghi file.
    #[test]
    fn rebuild_rejects_schema_1() {
        let dir = scratch("rebuild-v1");
        let path = dir.join(RESULT_JSON);
        std::fs::write(&path, r#"{"schema": 1, "issue": "1107", "patterns": [], "xlsx": "1107号_掲載商品リスト.xlsx"}"#).unwrap();
        let err = rebuild_xlsx(&path).unwrap_err();
        assert!(err.contains("schema 1") && err.contains("chia 3 bản"), "{err}");
        assert!(!dir.join("1107号_掲載商品リスト.xlsx").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `--list-db` với bộ đọc giả (CONTRACT-v2 §5): lượt 1 (kho trống) chỉ tính trên file đính kèm rồi lưu cả hai; lượt 2
    /// đính kèm file mới → gộp 2 file đã lưu, kết quả như đính kèm cả 3 file, lưu thêm file mới; đính kèm lại file đã lưu
    /// → không lưu lại; lượt 3 không đính kèm → tính trên kho; file cùng lượt in (済) thay file đã lưu. Kho trống + không
    /// file → lỗi; tắt `--list-db` thì không đụng kho.
    #[test]
    fn list_db_expands_and_saves() {
        let dir = scratch("list-db");
        let store = SnapshotStore::new(&dir.join("store"));
        let write = |name: &str, body: &str| {
            let path = dir.join("in").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            path
        };
        let (a, b, c) = (write(F1, "%PDF-a"), write(F2, "%PDF-b"), write(F3, "%PDF-c"));
        // Mỗi file đủ trang (`N of M`): file thiếu trang không được lưu.
        let page = |mut r: ListRecord, page: i64, total: i64| {
            (r.page_no, r.page_total, r.page_index) = (page, total, page);
            r
        };
        let resaved = "1107号YO202610221200済.pdf";
        let records = vec![
            page(rec("0001", 0, "まぐろ", 398, &[1], F1, 1), 1, 2),
            page(rec("0002", 0, "鮭", 298, &[2], F1, 2), 2, 2),
            page(rec("0001", 1, "まぐろ", 380, &[1], F2, 1), 1, 1),
            page(crossed(rec("0003", 1, "鮭", 298, &[2], F3, 1)), 1, 1),
            page(rec("0001", 1, "まぐろ", 370, &[1], resaved, 1), 1, 1),
        ];
        let read = fake_reader(&records);
        assert_eq!(run_with(Some(&table()), Some("1107"), &[], &dir.join("o0"), Some(&store), &read).unwrap_err(), "Chưa có List đã lưu cho kỳ 1107 và không có file List đính kèm");
        // Tắt: không đọc / ghi kho.
        let off = run_with(Some(&table()), Some("1107"), &[a.clone()], &dir.join("off"), None, &read).unwrap();
        assert!(off.result["list_db"].is_null() && !crate::list_db::db_path(&store, "1107").exists());
        // Lượt 1: kho trống → chỉ file đính kèm, lưu cả hai.
        let first = run_with(Some(&table()), Some("1107"), &[a.clone(), b.clone()], &dir.join("o1"), Some(&store), &read).unwrap();
        let db = &first.result["list_db"];
        assert_eq!((db["enabled"].as_bool(), db["empty_before"].as_bool(), db["sources"].as_u64()), (Some(true), Some(true), Some(2)));
        assert_eq!(db["saved"], serde_json::json!([F1, F2]));
        assert!(db["error"].is_null() && db["from_db"].as_array().unwrap().is_empty());
        // Lượt 2: chỉ đính kèm file thứ 3 → gộp 2 file đã lưu; kết quả như đính kèm cả 3 file.
        let second = run_with(Some(&table()), Some("1107"), &[c.clone()], &dir.join("o2"), Some(&store), &read).unwrap();
        let all = run_with(Some(&table()), Some("1107"), &[a.clone(), b.clone(), c.clone()], &dir.join("oall"), None, &read).unwrap();
        let db = &second.result["list_db"];
        assert_eq!((db["empty_before"].as_bool(), db["sources"].as_u64()), (Some(false), Some(3)));
        assert_eq!(db["from_db"], serde_json::json!([F1, F2]));
        assert_eq!(db["saved"], serde_json::json!([F3]));
        assert_eq!(second.result["inputs"]["used"], serde_json::json!([F3]));
        assert_eq!(second.result["lists"]["files"], serde_json::json!([F3, F1, F2]));
        let comparable = |v: &Value| ["title", "counts", "sections", "deleted", "branch_only", "dpt_summary", "xlsx"].map(|k| v[k].clone());
        assert_eq!(comparable(&second.result), comparable(&all.result));
        assert_eq!(second.result["branch_only"][0]["no"], "0003-01");
        // Đính kèm lại file đã lưu (cùng nội dung): không lưu lại, ghi `attached_already_saved`.
        let again = run_with(Some(&table()), Some("1107"), &[c.clone()], &dir.join("o2b"), Some(&store), &read).unwrap();
        assert_eq!(again.result["list_db"]["attached_already_saved"], serde_json::json!([F3]));
        assert_eq!(again.result["list_db"]["saved"], serde_json::json!([]));
        // Lượt 3: không đính kèm → tính trên kho (3 file).
        let third = run_with(Some(&table()), Some("1107"), &[], &dir.join("o3"), Some(&store), &read).unwrap();
        assert_eq!(third.result["list_db"]["from_db"], serde_json::json!([F1, F2, F3]));
        assert_eq!(third.result["inputs"]["used"], serde_json::json!([]));
        assert_eq!(comparable(&third.result), comparable(&all.result));
        // File cùng lượt in với file đã lưu (済, đủ trang) → thay file đã lưu, giá mới.
        let fresh = write(resaved, "%PDF-b2");
        let fourth = run_with(Some(&table()), Some("1107"), &[fresh], &dir.join("o4"), Some(&store), &read).unwrap();
        let db = &fourth.result["list_db"];
        assert_eq!(db["replaced"], serde_json::json!([{"old": F2, "new": resaved}]));
        assert_eq!(db["from_db"], serde_json::json!([F1, F3]));
        assert_eq!((db["saved"].clone(), db["sources"].as_u64()), (serde_json::json!([resaved]), Some(3)));
        assert_eq!(fourth.result["sections"][0]["rows"][0]["price"], "370円");
        // Kho chỉ có file từng bị loại (thiếu trang), chưa lưu được file nào: lượt sau vẫn báo `rejected` của kho.
        let store2 = SnapshotStore::new(&dir.join("store2"));
        let d = write(F4, "%PDF-d");
        let partial = vec![page(rec("0005", 0, "牛乳", 188, &[1], F4, 1), 1, 2), records[0].clone(), records[1].clone()];
        let read2 = fake_reader(&partial);
        let p1 = run_with(Some(&table()), Some("1107"), &[d], &dir.join("p1"), Some(&store2), &read2).unwrap();
        assert_eq!(p1.result["list_db"]["saved"], serde_json::json!([]));
        let p2 = run_with(Some(&table()), Some("1107"), &[a.clone()], &dir.join("p2"), Some(&store2), &read2).unwrap();
        assert_eq!((p2.result["list_db"]["empty_before"].as_bool(), p2.result["list_db"]["rejected"][0]["file"].as_str()), (Some(true), Some(F4)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Bảng DPT (CONTRACT-v3 §4): mỗi mã một lần; mã sau NFKC; mã ngoài bảng → trống. Bản ghi PDF thiếu 分類 / 部門 lấy từ
    /// bảng; có chữ của List thì giữ chữ đó.
    #[test]
    fn dpt_table_fills_missing_class() {
        let codes: BTreeSet<&str> = DPT_CLASSES.iter().map(|(code, _, _)| *code).collect();
        assert_eq!((codes.len(), DPT_CLASSES.len()), (34, 34));
        assert_eq!((dpt_class("585"), dpt_class("５１３"), dpt_class(" 330 "), dpt_class("999"), dpt_class("")), (Some(("寿司", "惣菜部")), Some(("酒", "加工食品部")), Some(("家事用品", "生活雑貨部")), None, None));
        let mut r = rec("0001", 0, "x", 100, &[1], F1, 1);
        (r.dept_code, r.dept_sub, r.dept_name) = ("572".into(), String::new(), " ".into());
        let row = diff_list(std::slice::from_ref(&r)).sections[0].rows[0].clone();
        assert_eq!((row.dpt.as_str(), row.cls.as_str(), row.dept.as_str()), ("572", "丸物", "鮮魚部"));
        assert_eq!((record_view(&r)["cls"].as_str(), record_view(&r)["dept"].as_str()), (Some("丸物"), Some("572 鮮魚部")));
        r.dept_sub = "鮮魚".into();
        assert_eq!(diff_list(std::slice::from_ref(&r)).sections[0].rows[0].cls, "鮮魚");
        r.dept_code = "998".into();
        r.dept_sub.clear();
        assert_eq!(diff_list(&[r]).sections[0].rows[0].cls, "");
    }

    /// File thử 10/30 (như 「３６土6510103012 1.xlsx」): 作成 10-30 12:20:01, 前回 10-29 18:42. 0305-07 không đổi; 0226-04
    /// đổi 枝番 + 日替; 0497-00 追加.
    fn sheet_1030() -> sample::Sheet {
        use sample::{layout, row, s, t, V, ADDED, CHANGED, DATE_TIME, PLAIN, STORE, WHITE};
        let mut sh = layout("6510", t("2026-10-30 12:20:01"), Some(t("2026-10-29 18:42:00")));
        row(&mut sh, 12, &[("商提リストNo.", s("0305"), WHITE), ("枝番", s("07"), WHITE), ("DPT", s("585"), WHITE), ("日替", s("11/7（土）・8（日）"), WHITE), ("チラシ商品名", s("青森サーモン入りサーモンづくし寿司"), WHITE), ("更新", V::T(t("2026-10-22 11:47:51")), DATE_TIME)]);
        row(
            &mut sh,
            13,
            &[
                ("商提リストNo.", s("0226"), WHITE),
                ("枝番", s("04"), CHANGED),
                ("DPT", s("552"), WHITE),
                ("日替", s("11/7（土）・8（日）"), CHANGED),
                ("チラシ商品名", s("豚小間切"), WHITE),
                ("販売単位", s("100g"), WHITE),
                ("販売売価（本体価格）", s("108"), WHITE),
                ("更新", V::T(t("2026-10-30 11:47:34")), DATE_TIME),
                ("S09下板橋202", s("○"), STORE),
                ("S09磯子204", s("×"), PLAIN),
            ],
        );
        row(&mut sh, 14, &[("商提リストNo.", s("0497"), ADDED), ("枝番", s("00"), ADDED), ("DPT", s("563"), ADDED), ("日替", s("11/7（土）"), ADDED), ("チラシ商品名", s("嬬恋高原きゃべつ"), ADDED), ("販売単位", s("1コ"), ADDED), ("販売売価（本体価格）", s("108"), ADDED), ("S09下板橋202", s("○"), ADDED)]);
        sh
    }

    /// (mục, リスト番号, loại, 金額, 変更内容, リスト) của mọi dòng của bảng chung trong result.json.
    fn result_rows(result: &Value) -> Vec<[String; 6]> {
        let text = |row: &Value, key: &str| row[key].as_str().unwrap_or("").to_string();
        let line = |label: &str, row: &Value| [label.to_string(), text(row, "no"), text(row, "kind"), text(row, "price"), text(row, "change"), text(row, "list")];
        let mut out: Vec<[String; 6]> = Vec::new();
        for section in result["sections"].as_array().into_iter().flatten() {
            out.extend(section["rows"].as_array().into_iter().flatten().map(|row| line(section["label"].as_str().unwrap_or(""), row)));
        }
        out.extend(result["deleted"].as_array().into_iter().flatten().map(|row| line(KIND_DELETED, row)));
        out.extend(result["branch_only"].as_array().into_iter().flatten().map(|row| line(BRANCH_ONLY, row)));
        out
    }

    fn expect(rows: &[[&str; 6]]) -> Vec<[String; 6]> {
        rows.iter().map(|r| (*r).map(String::from)).collect()
    }

    /// Phần của result.json phải giống nhau giữa chạy có và không có --issue (CONTRACT-v4 §A.5): mọi khoá trừ giờ xuất.
    fn without_time(result: &Value) -> Vec<(String, Value)> {
        result.as_object().unwrap().iter().filter(|(k, _)| *k != "generated_at").map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    /// Một file Excel (CONTRACT-v3 §2–§3): chỉ dòng đổi trong lần xuất; 追加 / 変更 / 削除 (mọi cửa hàng ×) / 枝番のみ (対象外);
    /// 変更内容 theo màu ô (không có file lần xuất trước → 「枝番 07：…」); 金額 như Excel ghi; 「リスト」 ・N行; lượt in theo
    /// 作成日時 (G2 「Excel 10/22 13:04」, tên file …_202610221304.xlsx); tên theo セール指定コード (CONTRACT-v4: tiêu đề, sheet,
    /// G2, DPT分類まとめ, tên file); chạy không --issue cho cùng kết quả (号 nội bộ 1107); 3 bản dùng cùng 金額; dữ liệu
    /// Claude review; dựng lại Excel từ result.json ra đúng các phần.
    #[test]
    fn excel_file_alone() {
        let dir = scratch("excel-alone");
        let name = "３６土6510102213 1.xlsx";
        let f22 = dir.join(name);
        sample::write(&f22, &sample::sheet_1022());
        let read = read_lists;
        let out = run_with(Some(&table()), Some("1107"), std::slice::from_ref(&f22), &dir.join("out"), None, &read).unwrap();
        let at = |row: u32| format!("{name}・{row}行");
        let (l12, l13, l15, l16, l17, l18, l21, l31) = (at(12), at(13), at(15), at(16), at(17), at(18), at(21), at(31));
        assert_eq!(
            result_rows(&out.result),
            expect(&[
                ["1日目", "0497-00", "追加", "108円", "", &l16],
                ["2日目", "0498-01", "変更", "", "枝番 01：追加データ", &l17],
                ["1,2日目", "0009-07", "変更", "1パック 1人前 999円／1パック 2人前 1,990円", "枝番 07：（変更箇所の記載なし）", &l21],
                ["1,2日目", "0305-07", "変更", "999円（差替 990円）", "枝番 07：チラシ商品名", &l12],
                ["通し", "0063-02", "変更", "398円", "枝番 02：（変更箇所の記載なし）", &l13],
                ["通し", "0451-02", "変更", "1パック 241円", "枝番 02：メーカー／ブランド／産地、チラシ商品名", &l18],
                ["削除", "0500-03", "削除", "", "枝番 03：撮影方法、実施店（全店舗グレー）", &l31],
                ["枝番のみ", "0177-02", "変更", "398円", "枝番 02：対象外データ", &l15],
            ])
        );
        let r = &out.result;
        assert_eq!(r["lists"], serde_json::json!({"sources": 1, "first": "Excel 10/22 13:04", "latest": "Excel 10/22 13:04", "files": [name]}));
        assert_eq!((r["xlsx"].as_str(), r["title"].as_str(), r["period"].as_str()), (Some("３６土_差分リスト_202610221304.xlsx"), Some("【３６土 差分リスト（実施店パターン6510）】"), Some("")));
        assert_eq!((r["issue"].as_str(), r["sale_code"].as_str(), r["sheet"].as_str()), (Some("1107"), Some("３６土"), Some("出力_３６土")));
        assert_eq!((r["inputs"]["used"].clone(), r["inputs"]["page_warnings"].clone()), (serde_json::json!([name]), serde_json::json!([])));
        assert_eq!(r["counts"], serde_json::json!({"追加": 1, "変更": 5, "削除": 1, "枝番のみ": 1}));
        let dpt: Vec<(&str, &str)> = r["dpt_summary"]["rows"].as_array().unwrap().iter().map(|d| (d["dpt"].as_str().unwrap(), d["cls"].as_str().unwrap())).collect();
        assert_eq!(dpt, [("510", "乾物"), ("561", "果実"), ("563", "野菜"), ("584", "弁当"), ("585", "寿司"), ("999", "")]);
        assert!(out.xlsx_path.ends_with("３６土_差分リスト_202610221304.xlsx") && out.xlsx_path.is_file());
        let parts = xlsx_parts(&out.xlsx_path);
        let part = |name: &str| parts.iter().find(|(n, _)| n == name).map(|(_, body)| body.clone()).unwrap();
        let sheets: Vec<String> = part("xl/workbook.xml").split("<sheet name=\"").skip(1).map(|p| p.split('"').next().unwrap().to_string()).collect();
        assert_eq!(sheets, ["出力_３６土", "出力_日常版", "出力_郊外小型版", "出力_毎日来店型版", "DPT分類まとめ"]);
        let sheet1 = part("xl/worksheets/sheet1.xml");
        assert!(sheet1.contains(">【３６土 差分リスト（実施店パターン6510）】<") && sheet1.contains(">３６土｜リスト Excel 10/22 13:04（1 ファイル）｜出力 "), "{sheet1}");
        assert!(part("xl/worksheets/sheet5.xml").contains(">【３６土 DPT・分類別まとめ】<"));
        // Không --issue (CONTRACT-v4 §A.1): ngày 1 = 11/7 (日替 sớm nhất của file) → cùng mục / dòng / 3 bản / tên; 号 nội bộ 1107.
        let bare = run_with(Some(&table()), None, std::slice::from_ref(&f22), &dir.join("bare"), None, &read).unwrap();
        assert_eq!(without_time(&bare.result), without_time(r));
        // 3 bản: cùng 金額 (Excel không có dấu nhóm cửa hàng); 0305-07 bán 202 / 203 → 日常版 + 郊外小型版.
        let salmon = |e: &Edition| e.sections.iter().flat_map(|s| &s.rows).find(|row| row.no == "0305-07").map(|row| row.price.clone());
        assert_eq!(out.editions.iter().map(salmon).collect::<Vec<_>>(), [Some("999円（差替 990円）".to_string()), Some("999円（差替 990円）".to_string()), None]);
        // Dữ liệu cho Claude review: khoá 「mã｜file・N行」, mô tả theo màu ô, giờ lượt in = 作成日時, chữ dòng.
        let input: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("out").join(REVIEW_INPUT_JSON)).unwrap()).unwrap();
        let code = &input["codes"][format!("0305-07｜{l12}").as_str()]["latest"];
        assert_eq!((code["change_box"].as_str(), code["prev_edaban"].as_str(), code["print_time"].as_str(), code["cls"].as_str()), (Some("チラシ商品名"), Some(""), Some("10/22 13:04"), Some("寿司")));
        assert!(code["page_text"].as_str().unwrap().starts_with(&format!("[Excel] ファイル: {name} 行12\n")));
        // Dựng lại Excel từ result.json cho cùng tên file, cùng các phần (tên theo sale_code đọc lại từ result.json).
        assert_eq!(rebuild_xlsx(&out.json_path).unwrap(), out.xlsx_path);
        assert_eq!(xlsx_parts(&out.xlsx_path), parts);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Nhiều file Excel cùng 実施店パターン trong một lượt → so trực tiếp (CONTRACT-v5): nhóm 3 file theo 作成日時 (10/22,
    /// 10/29, 10/30, không theo thứ tự đính kèm); mã không có ở file gốc mà có ở file mới nhất → 追加 (リスト = các file có
    /// mã); mã chỉ ở file gốc → 削除 「…最新のリスト（10/30 12:20）に記載なし」; mã ở cả hai → so giá trị ô. File Excel mà
    /// 日替 bắt đầu ngày khác → page_issue; file Excel hỏng → unreadable (các file khác vẫn dùng); lượt in đầu / cuối theo
    /// 作成日時. Các file thuộc nhiều セール指定コード → lỗi cả lượt; hai file 10/22 + 10/30 chạy không --issue cho cùng kết quả
    /// như --issue 1107.
    #[test]
    fn excel_files_together() {
        use sample::{layout, row, s, t, PLAIN, WHITE};
        let dir = scratch("excel-many");
        let (n22, n30, n29, n14) = ("３６土6510102213 1.xlsx", "３６土6510103012 1.xlsx", "３６土6510102918.xlsx", "３６土6510111412 1.xlsx");
        sample::write(&dir.join(n22), &sample::sheet_1022());
        sample::write(&dir.join(n30), &sheet_1030());
        let mut previous = layout("6510", t("2026-10-29 18:43:00"), None);
        row(&mut previous, 12, &[("商提リストNo.", s("0226"), WHITE), ("枝番", s("03"), WHITE), ("DPT", s("552"), WHITE), ("チラシ商品名", s("豚小間切"), WHITE)]);
        sample::write(&dir.join(n29), &previous);
        let mut other = layout("6510", t("2026-11-12 12:00:00"), Some(t("2026-11-11 12:00:00")));
        row(&mut other, 12, &[("商提リストNo.", s("0001"), WHITE), ("枝番", s("00"), WHITE), ("日替", s("11/14（土）"), WHITE)]);
        sample::write(&dir.join(n14), &other);
        std::fs::write(dir.join("broken.xlsx"), "PK\u{3}\u{4} not a zip").unwrap();
        let files: Vec<PathBuf> = [n22, n30, n29, n14, "broken.xlsx"].iter().map(|n| dir.join(n)).collect();
        let read = read_lists;
        let out = run_with(Some(&table()), Some("1107"), &files, &dir.join("out"), None, &read).unwrap();
        let r = &out.result;
        assert_eq!(r["inputs"]["used"], serde_json::json!([n22, n30, n29]));
        let skipped: Vec<(&str, &str, &str)> = r["inputs"]["skipped"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap(), s["code"].as_str().unwrap(), s["reason"].as_str().unwrap())).collect();
        assert_eq!((skipped[0].0, skipped[0].1, skipped[0].2), (n14, "page_issue", "日替 trong file bắt đầu 11/14, không phải kỳ 1107"));
        assert_eq!(r["inputs"]["skipped"][0]["params"]["printed"], serde_json::json!(["日替 11/14"]));
        assert!(skipped[1].0 == "broken.xlsx" && skipped[1].1 == "unreadable" && skipped[1].2.starts_with("không đọc được file Excel"), "{skipped:?}");
        assert_eq!((r["lists"]["first"].as_str(), r["lists"]["latest"].as_str(), r["xlsx"].as_str()), (Some("Excel 10/22 13:04"), Some("Excel 10/30 12:20"), Some("３６土_差分リスト_202610301220.xlsx")));
        assert_eq!((r["mode"].as_str(), r["compare"].clone()), (Some(MODE_COMPARE), serde_json::json!([{"pattern": "6510", "files": [n22, n29, n30], "base": n22, "latest": n30}])));
        let rows = result_rows(r);
        let find = |no: &str| rows.iter().find(|row| row[1] == no).cloned().unwrap_or_else(|| panic!("không có {no}"));
        assert_eq!(find("0226-04"), ["1,2日目", "0226-04", "追加", "108円", "", format!("{n29}・12行\n{n30}・13行").as_str()].map(String::from));
        // 0305-07 / 0497-00 có ở file gốc và file mới nhất (file 10/29 không có) → so hai số đó. 0305-07: lưới cửa hàng của
        // file 10/30 trống hết (không ô ○ / × nào) = lưới không đọc được như v2, KHÔNG phải 「全店舗×」 → 変更 (ô trống ≡ × nên
        // có mục 実施店) + `unread_grid`; 0497-00: 販売単位 thêm (chuỗi 金額 giống), mất cửa hàng 203.
        let sushi = "枝番 07→07：部門テーマ 11/8→（空欄）／セール セール→（空欄）／チラシ商品名 青森サーモン入り サーモンづくし寿司→青森サーモン入りサーモンづくし寿司／金額 999円（差替 990円）→（空欄）／撮影方法 (撮)10／13（火）撮影→（空欄）／実施店：削除 202下板橋・203習志野台";
        assert_eq!(find("0305-07"), ["1,2日目", "0305-07", "変更", "", sushi, format!("{n22}・12行\n{n30}・12行").as_str()].map(String::from));
        assert_eq!(out.diff.unread_grid.iter().map(|u| u.no.as_str()).collect::<Vec<_>>(), ["0305-07"]);
        assert_eq!((find("0497-00")[2].as_str(), find("0497-00")[4].as_str()), ("変更", "枝番 00→00：販売単位 （空欄）→1コ／実施店：削除 203習志野台"));
        assert_eq!(find("0451-02"), ["削除", "0451-02", "削除", "1パック 241円", "枝番 02：最新のリスト（10/30 12:20）に記載なし", format!("{n22}・18行").as_str()].map(String::from));
        // 3 mã có ở file mới nhất + 14 mã chỉ có ở file gốc (削除).
        assert_eq!((rows.len(), r["counts"].clone()), (17, serde_json::json!({"追加": 1, "変更": 2, "削除": 14, "枝番のみ": 0})));
        // Một file セール指定コード khác (３７土) cùng lượt → lỗi, không ghi kết quả (có hay không có --issue).
        let mut other_code = sample::sheet_1022();
        other_code.text("C1", "３７土", PLAIN);
        let n37 = "３７土6510102213.xlsx";
        sample::write(&dir.join(n37), &other_code);
        for issue in [None, Some("1107")] {
            let err = run_with(Some(&table()), issue, &[dir.join(n22), dir.join(n37)], &dir.join("mixed"), None, &read).unwrap_err();
            assert_eq!(err, "Các file Excel thuộc nhiều セール指定コード (３６土、３７土): mỗi lượt chỉ tính một mã");
        }
        assert!(!dir.join("mixed").exists());
        // Hai file 10/22 + 10/30 không --issue → giống hệt chạy --issue 1107 (ngày 1 = 11/7, 日替 sớm nhất).
        let pair = [dir.join(n22), dir.join(n30)];
        let with = run_with(Some(&table()), Some("1107"), &pair, &dir.join("pair-1107"), None, &read).unwrap();
        let bare = run_with(Some(&table()), None, &pair, &dir.join("pair"), None, &read).unwrap();
        assert_eq!(without_time(&bare.result), without_time(&with.result));
        assert_eq!((bare.result["issue"].as_str(), bare.result["xlsx"].as_str()), (Some("1107"), Some("３６土_差分リスト_202610301220.xlsx")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `--list-db` với List Excel (CONTRACT-v3 §3, §5.4): lượt 1 file 10/22 → lưu; lượt 2 file 10/30 → gộp file 10/22 đã
    /// lưu (đọc lại bản sao mang đúng tên gốc), kết quả có mã của cả hai file, lưu thêm file 10/30.
    #[test]
    fn excel_files_with_list_db() {
        let dir = scratch("excel-db");
        let store = SnapshotStore::new(&dir.join("store"));
        let (n22, n30) = ("３６土6510102213 1.xlsx", "３６土6510103012 1.xlsx");
        std::fs::create_dir_all(dir.join("in")).unwrap();
        let (f22, f30) = (dir.join("in").join(n22), dir.join("in").join(n30));
        sample::write(&f22, &sample::sheet_1022());
        sample::write(&f30, &sheet_1030());
        let read = read_lists;
        let first = run_with(Some(&table()), Some("1107"), std::slice::from_ref(&f22), &dir.join("o1"), Some(&store), &read).unwrap();
        assert_eq!((first.result["list_db"]["saved"].clone(), first.result["list_db"]["error"].clone()), (serde_json::json!([n22]), Value::Null));
        let second = run_with(Some(&table()), Some("1107"), std::slice::from_ref(&f30), &dir.join("o2"), Some(&store), &read).unwrap();
        let db = &second.result["list_db"];
        assert_eq!((db["from_db"].clone(), db["saved"].clone(), db["sources"].as_u64()), (serde_json::json!([n22]), serde_json::json!([n30]), Some(2)));
        assert_eq!((second.result["inputs"]["used"].clone(), second.result["lists"]["files"].clone()), (serde_json::json!([n30]), serde_json::json!([n30, n22])));
        let nos: BTreeSet<String> = result_rows(&second.result).into_iter().map(|row| row[1].clone()).collect();
        assert!(nos.contains("0305-07") && nos.contains("0226-04") && nos.contains("0451-02"), "{nos:?}");
        assert_eq!(second.result["lists"]["latest"], "Excel 10/30 12:20");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Không --issue, file Excel không có ngày 日替 nào (CONTRACT-v4 §A.1): 号 nội bộ rỗng, mọi dòng 通し, tên theo
    /// セール指定コード. `--list-db` cần --issue; không file nào dùng được → lỗi không nêu kỳ.
    #[test]
    fn excel_without_issue_or_days() {
        use sample::{layout, row, s, t, V, DATE_TIME, WHITE};
        let dir = scratch("excel-no-days");
        let name = "３６土6510110109.xlsx";
        let mut sh = layout("6510", t("2026-11-01 09:00:00"), Some(t("2026-10-31 09:00:00")));
        row(&mut sh, 12, &[("商提リストNo.", s("0001"), WHITE), ("枝番", s("00"), WHITE), ("DPT", s("561"), WHITE), ("チラシ商品名", s("りんご"), WHITE), ("販売売価（本体価格）", s("198"), WHITE), ("更新", V::T(t("2026-10-31 12:00:00")), DATE_TIME)]);
        sample::write(&dir.join(name), &sh);
        let out = run_with(Some(&table()), None, &[dir.join(name)], &dir.join("out"), None, &read_lists).unwrap();
        let r = &out.result;
        assert_eq!((r["issue"].as_str(), r["sale_code"].as_str(), r["title"].as_str()), (Some(""), Some("３６土"), Some("【３６土 差分リスト（実施店パターン6510）】")));
        assert_eq!(result_rows(r), expect(&[["通し", "0001-00", "追加", "198円", "", &format!("{name}・12行")]]));
        assert_eq!(r["xlsx"], "３６土_差分リスト_202611010900.xlsx");
        let store = SnapshotStore::new(&dir.join("store"));
        assert_eq!(run_with(Some(&table()), None, &[dir.join(name)], &dir.join("o2"), Some(&store), &read_lists).unwrap_err(), LIST_DB_NEEDS_ISSUE);
        let broken = dir.join("broken.xlsx");
        std::fs::write(&broken, "PK\u{3}\u{4} not a zip").unwrap();
        let err = run_with(Some(&table()), None, &[broken], &dir.join("o3"), None, &read_lists).unwrap_err();
        assert!(err.starts_with("Không có file List nào dùng được: broken.xlsx — không đọc được file Excel"), "{err}");
        assert!(!dir.join("o2").exists() && !dir.join("o3").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ô 商提リストNo. / 枝番 / DPT / チラシ商品名 / 販売売価（本体価格） của một dòng thử (style trắng).
    fn excel_line(no: &str, edaban: &str, name: &str, ex: &str) -> Vec<(&'static str, sample::V, u32)> {
        use sample::{s, WHITE};
        vec![("商提リストNo.", s(no), WHITE), ("枝番", s(edaban), WHITE), ("DPT", s("563"), WHITE), ("チラシ商品名", s(name), WHITE), ("販売売価（本体価格）", s(ex), WHITE)]
    }

    /// Ô cửa hàng 202 / 204 / 203 của một dòng thử.
    fn excel_grid(a: &str, b: &str, c: &str, style: u32) -> Vec<(&'static str, sample::V, u32)> {
        use sample::s;
        vec![("S09下板橋202", s(a), style), ("S09磯子204", s(b), style), ("S11習志野台203", s(c), style)]
    }

    /// リスト分析 (một file, không so sánh — người dùng 2026-11-06): mọi mã của file (kể cả dòng không đổi), loại = 状態 của
    /// file (追加 / 変更 / なし), 対象外 hoặc mọi cửa hàng × → mục 対象外; 変更内容 = 変更箇所 file ghi; counts / DPT theo
    /// khoá của リスト分析; Excel 「リスト分析」 với cột 状態 / 変更箇所 và mục 対象外; khác 1 file Excel → lỗi.
    #[test]
    fn excel_analysis_one_file() {
        use sample::{layout, row, s, t, ADDED, CHANGED, EXCLUDED, STORE, WHITE};
        let dir = scratch("excel-analysis");
        let name = "３６土6510103012.xlsx";
        let (line, grid) = (excel_line, excel_grid);
        let colored = |no: &str, edaban: &str, name: &str, ex: &str, style: u32| {
            vec![("商提リストNo.", s(no), style), ("枝番", s(edaban), style), ("DPT", s("563"), style), ("チラシ商品名", s(name), style), ("販売売価（本体価格）", s(ex), style)]
        };
        let mut b = layout("6510", t("2026-10-30 12:20:01"), Some(t("2026-10-29 18:42:00")));
        row(&mut b, 12, &[colored("0001", "00", "キャベツ", "108", ADDED), vec![("日替", s("11/7（土）"), ADDED)], grid("○", "○", "○", ADDED)].concat());
        row(&mut b, 13, &[colored("0002", "01", "柿", "", EXCLUDED), grid("○", "×", "×", EXCLUDED)].concat());
        row(&mut b, 14, &[line("0004", "02", "白菜", "198"), grid("×", "×", "×", STORE)].concat());
        row(&mut b, 15, &[line("0007", "03", "鶏もも", "178"), vec![("日替", s("11/7（土）・8（日）"), WHITE)], grid("○", "○", "○", STORE)].concat());
        row(&mut b, 16, &[line("0009", "01", "玉ねぎ", "158"), grid("○", "×", "○", STORE)].concat());
        row(&mut b, 17, &[colored("0010", "01", "ピーマン", "98", CHANGED), grid("○", "○", "×", STORE)].concat());
        // 実施G数 không đọc (người dùng 2026-11-06): chỉ đổi 実施G数 → なし; đổi cả 部門テーマ → 変更, 変更内容 bỏ 実施G数.
        b.text("AA9", "実施
G数", WHITE);
        row(&mut b, 18, &[line("0011", "01", "人参", "128"), grid("○", "○", "○", STORE)].concat());
        row(&mut b, 19, &[line("0012", "01", "大根", "148"), vec![("部門テーマ", s("鍋"), CHANGED)], grid("○", "○", "○", STORE)].concat());
        for r in [18, 19] {
            b.put(&format!("AA{r}"), s("4"), CHANGED);
        }
        sample::write(&dir.join(name), &b);
        let out = analyze_with(Some(&table()), &[dir.join(name)], &dir.join("out"), &read_lists).unwrap();
        let r = &out.result;
        let at = |row: u32| format!("{name}・{row}行");
        let rows = result_rows(r);
        assert_eq!(
            rows.iter().map(|x| [x[0].as_str(), x[1].as_str(), x[2].as_str(), x[3].as_str(), x[5].as_str()]).collect::<Vec<_>>(),
            [
                ["1日目", "0001-00", "追加", "108円", at(12).as_str()],
                ["1,2日目", "0007-03", "なし", "178円", at(15).as_str()],
                ["通し", "0009-01", "なし", "158円", at(16).as_str()],
                ["通し", "0010-01", "変更", "98円", at(17).as_str()],
                ["通し", "0011-01", "なし", "128円", at(18).as_str()],
                ["通し", "0012-01", "変更", "148円", at(19).as_str()],
                ["削除", "0002-01", "削除", "", at(13).as_str()],
                ["削除", "0004-02", "削除", "198円", at(14).as_str()],
            ]
        );
        // 変更内容: dòng なし / 追加 không ghi 変更箇所 → trống; 削除 (対象外 của file) → 「対象外データ」.
        assert_eq!((rows[0][4].as_str(), rows[1][4].as_str(), rows[6][4].as_str()), ("", "", "対象外データ"));
        assert_eq!((rows[4][4].as_str(), rows[5][4].as_str()), ("", "部門テーマ"));
        assert_eq!((r["format"].as_str(), r["mode"].as_str(), r["compare"].clone()), (Some(FORMAT_ANALYSIS), Some(MODE_ANALYSIS), serde_json::json!([])));
        assert_eq!(r["counts"], serde_json::json!({"追加": 1, "変更": 2, "なし": 3, "削除": 2, "合計": 6}));
        assert_eq!(r["dpt_summary"]["total"]["なし"], 3);
        assert_eq!((r["title"].as_str(), r["xlsx"].as_str()), (Some("【３６土 リスト分析（実施店パターン6510）】"), Some("３６土_リスト分析_202610301220.xlsx")));
        assert!(r["editions"].as_array().unwrap().iter().all(|e| e["counts"].get("なし").is_some()));
        // Excel: cột 状態 / 変更箇所, mục 削除 (không còn chữ 「■ 対象外」).
        let parts = xlsx_parts(&out.xlsx_path);
        let sheet1 = &parts.iter().find(|(n, _)| n == "xl/worksheets/sheet1.xml").unwrap().1;
        assert!(sheet1.contains(">■ 削除<") && !sheet1.contains(">■ 対象外<") && sheet1.contains(">状態<") && sheet1.contains(">変更箇所<"), "{sheet1}");
        // Dựng lại Excel từ result.json giữ loại なし / 削除 và bảng DPT của リスト分析.
        let rebuilt = rebuild_xlsx(&out.json_path).unwrap();
        let parts = xlsx_parts(&rebuilt);
        let sheet1 = &parts.iter().find(|(n, _)| n == "xl/worksheets/sheet1.xml").unwrap().1;
        assert!(sheet1.contains(">■ 削除<") && sheet1.contains(">なし<"), "{sheet1}");
        // Không đúng một file Excel → lỗi, không ghi gì.
        for files in [vec![], vec![dir.join(name), dir.join(name)], vec![dir.join("x.pdf")]] {
            assert_eq!(analyze_with(Some(&table()), &files, &dir.join("bad"), &read_lists).err().as_deref(), Some(ANALYSIS_ONE_FILE));
        }
        assert!(!dir.join("bad").exists());
    }

    /// Hai file Excel cùng 実施店パターン → so trực tiếp (CONTRACT-v5 §2–§5): 追加 (mã mới; mới mà 対象外 → 削除),
    /// 削除 (không còn trong file mới nhất; mọi cửa hàng × mà file trước có ○; chuyển sang 対象外), 変更 (日替 + 金額 một mục,
    /// dòng phụ, chỉ 販売売価, cửa hàng), 枝番のみ (giá trị như cũ — 部門テーマ cùng ngày khác định dạng), chỉ đổi màu
    /// → không lên bảng; リスト cũ trước; 3 bản: mục 実施店 chỉ xét cửa hàng của bản (「他の版の実施店のみ変更」); result.json
    /// `mode` / `compare`; review-input `previous` / `versions`; đảo thứ tự đính kèm → cùng kết quả; mục 枝番のみ ở Excel.
    #[test]
    fn excel_compare_two_files() {
        use sample::{layout, row, s, t, V, ADDED, CHANGED, DATE_TIME, EXCLUDED, MONTH_DAY, PLAIN, STORE, WHITE};
        let dir = scratch("excel-compare");
        let (na, nb) = ("３６土6510102213.xlsx", "３６土6510103012.xlsx");
        let (line, grid) = (excel_line, excel_grid);
        let mut a = layout("6510", t("2026-10-22 13:04:27"), Some(t("2026-10-21 14:40:00")));
        row(&mut a, 12, &[line("0003", "02", "大根", "98"), vec![("日替", s("11/7（土）"), WHITE)], grid("○", "○", "○", STORE)].concat());
        row(&mut a, 13, &[line("0004", "01", "白菜", "198"), grid("○", "○", "○", STORE)].concat());
        row(&mut a, 14, &[line("0005", "00", "人参", "158"), vec![("部門テーマ", V::T(t("2026-11-07 00:00:00")), MONTH_DAY)], grid("○", "×", "×", STORE)].concat());
        row(&mut a, 15, &[line("0006", "00", "牛蒡", "128"), grid("○", "○", "○", STORE)].concat());
        row(&mut a, 16, &[line("0007", "01", "鶏もも", "198"), vec![("日替", s("11/7（土）"), WHITE), ("販売売価", s("213"), WHITE)], grid("○", "○", "○", STORE)].concat());
        row(&mut a, 17, &[line("0008", "00", "豚こま", "598"), vec![("販売単位", s("1パック"), WHITE)], grid("○", "○", "○", STORE)].concat());
        row(&mut a, 18, &[("行番号", s("BM1"), WHITE), ("商提リストNo.", s("0008"), WHITE), ("枝番", s("00"), WHITE), ("商品説明", s("よりどり2パック"), WHITE), ("販売売価（本体価格）", s("1,000"), WHITE)]);
        row(&mut a, 19, &[line("0009", "00", "玉ねぎ", "158"), grid("○", "○", "○", STORE)].concat());
        row(&mut a, 20, &[line("0010", "01", "ピーマン", "98"), grid("○", "○", "×", STORE)].concat());
        row(&mut a, 21, &[line("0013", "00", "えのき", "198"), vec![("販売売価", s("213"), WHITE)]].concat());
        let mut b = layout("6510", t("2026-10-30 12:20:01"), Some(t("2026-10-29 18:42:00")));
        let colored = |no: &str, edaban: &str, dpt: &str, name: &str, ex: &str, style: u32| {
            vec![("商提リストNo.", s(no), style), ("枝番", s(edaban), style), ("DPT", s(dpt), style), ("チラシ商品名", s(name), style), ("販売売価（本体価格）", s(ex), style)]
        };
        row(&mut b, 12, &[colored("0001", "00", "563", "キャベツ", "108", ADDED), vec![("日替", s("11/7（土）"), ADDED)], grid("○", "○", "○", ADDED)].concat());
        row(&mut b, 13, &[colored("0002", "01", "561", "柿", "", EXCLUDED), grid("○", "×", "×", EXCLUDED)].concat());
        row(&mut b, 14, &[line("0004", "02", "白菜", "198"), grid("×", "×", "×", PLAIN)].concat());
        row(&mut b, 15, &[line("0005", "01", "人参", "158"), vec![("部門テーマ", V::T(t("2026-11-07 00:00:00")), DATE_TIME)], grid("○", "×", "×", STORE)].concat());
        row(&mut b, 16, &[colored("0006", "01", "563", "牛蒡", "128", EXCLUDED), grid("○", "○", "○", EXCLUDED)].concat());
        row(&mut b, 17, &[line("0007", "03", "鶏もも", "178"), vec![("日替", s("11/7（土）・8（日）"), CHANGED), ("販売売価", s("192"), WHITE)], grid("○", "○", "○", STORE)].concat());
        row(&mut b, 18, &[line("0008", "01", "豚こま", "598"), vec![("販売単位", s("1パック"), WHITE)], grid("○", "○", "○", STORE)].concat());
        row(&mut b, 19, &[("行番号", s("BM1"), WHITE), ("商提リストNo.", s("0008"), WHITE), ("枝番", s("01"), WHITE), ("商品説明", s("よりどり2パック"), WHITE), ("販売売価（本体価格）", s("980"), CHANGED)]);
        row(&mut b, 20, &[line("0009", "01", "玉ねぎ", "158"), grid("○", "×", "○", STORE)].concat());
        row(&mut b, 21, &[colored("0010", "01", "563", "ピーマン", "98", CHANGED), grid("○", "○", "×", STORE)].concat());
        row(&mut b, 22, &[line("0013", "01", "えのき", "198"), vec![("販売売価", s("214"), WHITE)]].concat());
        sample::write(&dir.join(na), &a);
        sample::write(&dir.join(nb), &b);
        let out = run_with(Some(&table()), None, &[dir.join(na), dir.join(nb)], &dir.join("out"), None, &read_lists).unwrap();
        let r = &out.result;
        let (at, bt) = (|row: u32| format!("{na}・{row}行"), |row: u32| format!("{nb}・{row}行"));
        let both = |x: u32, y: u32| format!("{}\n{}", at(x), bt(y));
        assert_eq!(
            result_rows(r),
            expect(&[
                ["1日目", "0001-00", "追加", "108円", "", &bt(12)],
                ["1,2日目", "0007-03", "変更", "178円", "枝番 01→03：日替 11/7（土）→11/7（土）・8（日）／金額 198円→178円", &both(16, 17)],
                ["通し", "0008-01", "変更", "1パック 598円／よりどり2パック 980円", "枝番 00→01：金額 1パック 598円／よりどり2パック 1,000円→1パック 598円／よりどり2パック 980円", &both(17, 18)],
                ["通し", "0009-01", "変更", "158円", "枝番 00→01：実施店：削除 204磯子", &both(19, 20)],
                ["通し", "0013-01", "変更", "198円", "枝番 00→01：販売売価 213→214", &both(21, 22)],
                ["削除", "0002-01", "削除", "", "枝番 01：対象外データ", &bt(13)],
                ["削除", "0003-02", "削除", "98円", "枝番 02：最新のリスト（10/30 12:20）に記載なし", &at(12)],
                ["削除", "0004-02", "削除", "198円", "枝番 01→02：（全店舗×）", &both(13, 14)],
                ["削除", "0006-01", "削除", "128円", "枝番 00→01：対象外データ", &both(15, 16)],
                ["枝番のみ", "0005-01", "変更", "158円", "枝番 00→01：内容変更なし", &both(14, 15)],
            ])
        );
        assert_eq!(r["counts"], serde_json::json!({"追加": 1, "変更": 4, "削除": 4, "枝番のみ": 1}));
        assert_eq!((r["mode"].as_str(), r["compare"].clone()), (Some(MODE_COMPARE), serde_json::json!([{"pattern": "6510", "files": [na, nb], "base": na, "latest": nb}])));
        assert_eq!((r["sections"][1]["rows"][0]["prev_list"].as_str(), r["sections"][0]["rows"][0]["prev_list"].as_str()), (Some(at(16).as_str()), Some("")));
        // 3 bản: 0009 thôi bán ở 204 (日常版) — 郊外小型版 (203) vẫn bán: 「他の版の実施店のみ変更」; mã 削除 theo số cuối còn ○.
        let change_in = |key: &str, no: &str| {
            let edition = out.editions.iter().find(|e| e.key == key).unwrap();
            edition.sections.iter().flat_map(|s| &s.rows).chain(&edition.deleted).chain(&edition.branch_only).find(|row| row.no == no).map(|row| row.change.clone())
        };
        assert!(change_in("日常版", "0009-01").unwrap().starts_with("枝番 00→01：実施店：削除 204"), "{:?}", change_in("日常版", "0009-01"));
        assert_eq!(change_in("郊外小型版", "0009-01").as_deref(), Some("枝番 00→01：他の版の実施店のみ変更"));
        assert_eq!((change_in("郊外小型版", "0004-02").as_deref(), change_in("郊外小型版", "0005-01")), (Some("枝番 01→02：（全店舗×）"), None));
        // 0013 không có lưới cửa hàng → không ở bản nào; 0002 / 0005 chỉ bán ở 202; 0006 (削除 対象外) theo số cũ còn ○.
        assert_eq!(out.editions.iter().map(|e| e.counts()).collect::<Vec<_>>(), [(1, 3, 4, 1), (1, 3, 3, 0), (0, 0, 0, 0)]);
        // review-input: số của file liền trước có mã + các số dùng trong 変更内容.
        let input: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("out").join(REVIEW_INPUT_JSON)).unwrap()).unwrap();
        let entry = &input["codes"][format!("0007-03｜{}", bt(17)).as_str()];
        assert_eq!((entry["previous"]["list"].as_str(), entry["versions"].as_array().unwrap().iter().map(|v| v["list"].as_str().unwrap().to_string()).collect::<Vec<_>>()), (Some(at(16).as_str()), vec![at(16), bt(17)]));
        let added = &input["codes"][format!("0001-00｜{}", bt(12)).as_str()];
        assert!(added["previous"].is_null() && added["versions"].as_array().unwrap().len() == 1);
        // Excel: mục 枝番のみ cuối với nhãn mới.
        let parts = xlsx_parts(&out.xlsx_path);
        let sheet1 = &parts.iter().find(|(n, _)| n == "xl/worksheets/sheet1.xml").unwrap().1;
        assert!(sheet1.contains(">■ 枝番のみ更新（内容変更なし／参考）<") && sheet1.contains(">枝番 00→01：対象外データ<"), "{sheet1}");
        // Đảo thứ tự đính kèm: nhóm vẫn theo 作成日時 → cùng kết quả.
        let reversed = run_with(Some(&table()), None, &[dir.join(nb), dir.join(na)], &dir.join("rev"), None, &read_lists).unwrap();
        assert_eq!((result_rows(&reversed.result), reversed.result["compare"].clone(), reversed.result["editions"].clone()), (result_rows(r), r["compare"].clone(), r["editions"].clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Mã × hết cửa hàng của một bản mà bản khác vẫn bán (người dùng 2026-11-10, ３７土 0035 ở 郊外小型版) → mục 削除 của bản
    /// đó (giá của bản ở số trước, 「実施店（郊外小型版）全店×」); bản khác vẫn 変更; bảng chung không đổi. Chỉ mất một cửa
    /// hàng của bản (0012: 202 × nhưng 204 còn bán) → không 削除.
    #[test]
    fn excel_compare_code_leaves_edition() {
        use sample::{layout, row, t, STORE};
        let dir = scratch("excel-leave");
        let (na, nb) = ("３７土6524110909.xlsx", "３７土6524110912.xlsx");
        let mut a = layout("6524", t("2026-11-09 09:42:10"), Some(t("2026-11-05 18:34:00")));
        row(&mut a, 12, &[excel_line("0035", "02", "ブロッコリー", "148"), excel_grid("○", "○", "○", STORE)].concat());
        row(&mut a, 13, &[excel_line("0012", "00", "白菜", "198"), excel_grid("○", "○", "○", STORE)].concat());
        let mut b = layout("6524", t("2026-11-09 12:45:06"), Some(t("2026-11-09 09:42:00")));
        row(&mut b, 12, &[excel_line("0035", "03", "ブロッコリー", "148"), excel_grid("○", "○", "×", STORE)].concat());
        row(&mut b, 13, &[excel_line("0012", "01", "白菜", "198"), excel_grid("×", "○", "○", STORE)].concat());
        sample::write(&dir.join(na), &a);
        sample::write(&dir.join(nb), &b);
        let out = run_with(Some(&table()), None, &[dir.join(na), dir.join(nb)], &dir.join("out"), None, &read_lists).unwrap();
        let rows_in = |key: &str| {
            let edition = out.editions.iter().find(|e| e.key == key).unwrap();
            let day = edition.sections.iter().flat_map(|s| &s.rows).map(|r| (r.no.clone(), r.kind, r.change.clone()));
            day.chain(edition.deleted.iter().map(|r| (r.no.clone(), r.kind, format!("[削除] {}｜{}", r.change, r.price)))).collect::<Vec<_>>()
        };
        assert_eq!(
            rows_in("郊外小型版"),
            [
                ("0012-01".to_string(), KIND_CHANGED, "枝番 00→01：他の版の実施店のみ変更".to_string()),
                ("0035-03".to_string(), KIND_DELETED, "[削除] 枝番 02→03：実施店（郊外小型版）全店×｜148円".to_string()),
            ]
        );
        assert_eq!(rows_in("日常版").iter().map(|(no, kind, _)| (no.as_str(), *kind)).collect::<Vec<_>>(), [("0012-01", KIND_CHANGED), ("0035-03", KIND_CHANGED)]);
        assert_eq!(rows_in("日常版")[1].2, "枝番 02→03：他の版の実施店のみ変更");
        assert_eq!(out.editions.iter().map(|e| e.counts()).collect::<Vec<_>>(), [(0, 2, 0, 0), (0, 1, 1, 0), (0, 0, 0, 0)]);
        assert_eq!(out.result["counts"], serde_json::json!({"追加": 0, "変更": 2, "削除": 0, "枝番のみ": 0}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Cửa hàng chưa hoạt động (`not_in_use`, người dùng 2026-11-11: 259 藤原; ở đây 204) không tính: 0141 × 202, chỉ còn 204
    /// ○ ở 日常版 → 削除 của 日常版 (bảng chung 「実施店：削除 202下板橋」, 郊外小型版 vẫn 変更); 204 không thuộc bản nào.
    /// Không có `not_in_use` → 204 còn bán, 日常版 vẫn 変更. 0150: chỉ 204 đổi ○→× (実施店舗数 3→2) → không báo 実施店舗数,
    /// còn 枝番 → 枝番のみ 「内容変更なし」.
    #[test]
    fn excel_compare_skips_unused_store() {
        use sample::{layout, row, t, V, STORE, WHITE};
        let dir = scratch("excel-unused");
        let (na, nb) = ("４１土6593111018.xlsx", "４１土6593111115.xlsx");
        let mut a = layout("6593", t("2026-11-10 18:50:10"), Some(t("2026-11-09 10:00:00")));
        row(&mut a, 12, &[excel_line("0141", "00", "たけのこ水煮", "698"), excel_grid("○", "○", "○", STORE)].concat());
        let mut b = layout("6593", t("2026-11-11 15:02:22"), Some(t("2026-11-10 18:50:00")));
        row(&mut b, 12, &[excel_line("0141", "01", "たけのこ水煮", "698"), excel_grid("×", "○", "○", STORE)].concat());
        row(&mut a, 13, &[excel_line("0150", "00", "白菜", "198"), excel_grid("○", "○", "○", STORE)].concat());
        row(&mut b, 13, &[excel_line("0150", "01", "白菜", "198"), excel_grid("○", "×", "○", STORE)].concat());
        a.put("Z13", V::N(3.0), WHITE);
        b.put("Z13", V::N(2.0), WHITE);
        sample::write(&dir.join(na), &a);
        sample::write(&dir.join(nb), &b);
        let unused = StoreEditions::parse(&TABLE.replacen('{', r#"{"not_in_use": {"stores": {"204": "磯子"}}, "#, 1)).unwrap();
        let rows_in = |out: &RunOutput, key: &str| {
            let edition = out.editions.iter().find(|e| e.key == key).unwrap();
            let day = edition.sections.iter().flat_map(|s| &s.rows).map(|r| (r.kind, r.change.clone()));
            day.chain(edition.deleted.iter().map(|r| ("[削除]", r.change.clone()))).collect::<Vec<_>>()
        };
        let out = run_with(Some(&unused), None, &[dir.join(na), dir.join(nb)], &dir.join("out"), None, &read_lists).unwrap();
        assert_eq!(rows_in(&out, "日常版"), [("[削除]", "枝番 00→01：実施店（日常版）全店×".to_string())]);
        assert_eq!(rows_in(&out, "郊外小型版"), [(KIND_CHANGED, "枝番 00→01：他の版の実施店のみ変更".to_string())]);
        let both = |row: u32| format!("{na}・{row}行\n{nb}・{row}行");
        assert_eq!(
            result_rows(&out.result),
            expect(&[["通し", "0141-01", "変更", "698円", "枝番 00→01：実施店：削除 202下板橋", &both(12)], ["枝番のみ", "0150-01", "変更", "198円", "枝番 00→01：内容変更なし", &both(13)]])
        );
        assert!(out.editions.iter().all(|e| e.stores.iter().all(|(code, _)| code != "204")));
        // Ô B–AL của dòng mới nhất (file nb dòng 12), thẳng hàng với field_columns (đủ cột, kể cả trống), ở bảng chung và ở
        // bản; không có cột cửa hàng.
        let columns: Vec<String> = serde_json::from_value(out.result["field_columns"].clone()).unwrap();
        let fields: Vec<String> = serde_json::from_value(out.result["sections"][0]["rows"][0]["fields"].clone()).unwrap();
        assert_eq!((columns.first().map(String::as_str), fields.len()), (Some("商提リストNo."), columns.len()));
        let cell = |label: &str| columns.iter().position(|c| c == label).map(|i| fields[i].as_str());
        assert_eq!([cell("商提リストNo."), cell("枝番"), cell("チラシ商品名"), cell("販売売価（本体価格）")], [Some("0141"), Some("01"), Some("たけのこ水煮"), Some("698")]);
        assert!(fields.iter().filter(|f| f.is_empty()).count() > 0 && !columns.iter().any(|c| c.contains("下板橋")));
        assert_eq!(out.editions[1].sections[0].rows[0].fields, fields);
        let plain = run_with(Some(&table()), None, &[dir.join(na), dir.join(nb)], &dir.join("plain"), None, &read_lists).unwrap();
        assert_eq!(rows_in(&plain, "日常版"), [(KIND_CHANGED, "枝番 00→01：実施店：削除 202下板橋".to_string()), (KIND_CHANGED, "枝番 00→01：実施店：削除 204磯子".to_string())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Chọn cửa hàng đọc (người dùng 2026-11-30; ở đây 204 không đọc), 枝番 không đổi như file thử của người dùng:
    /// - 0200: cửa hàng đọc × hết, 204 vẫn ○ → 削除 「（読込店舗すべて×）」 (không ghi 「全店舗×」); 0201: cả 204 cũng × → 「（全店舗×）」;
    /// - 0202: cửa hàng đọc × hết ở file cũ, file mới 202 ○ → 追加, 変更内容 ghi bước 実施店;
    /// - 0203 / 0204: chỉ ô của 204 đổi (○→× / ×→○) → không lên bảng;
    /// - review-input: hai dòng 「実施店」 của page_text chỉ đếm cửa hàng đọc (không còn 204).
    /// Đọc cả 204: 0202 có 204 ○ từ trước → 変更; 0200 còn 204 ○ → 変更 「実施店：削除 …」.
    #[test]
    fn excel_compare_read_stores_only() {
        use sample::{layout, row, t, STORE};
        let dir = scratch("excel-read-stores");
        let (na, nb) = ("３６土6510103012.xlsx", "３６土6510110313.xlsx");
        let mut a = layout("6510", t("2026-10-30 12:20:01"), Some(t("2026-10-29 18:42:00")));
        let mut b = layout("6510", t("2026-11-03 13:08:36"), Some(t("2026-11-02 12:43:00")));
        let codes = [("0200", "アボカド", ["○", "○", "○"], ["×", "○", "×"]), ("0201", "白菜", ["○", "○", "○"], ["×", "×", "×"]), ("0202", "人参", ["×", "○", "×"], ["○", "○", "×"]), ("0203", "牛蒡", ["○", "○", "○"], ["○", "×", "○"]), ("0204", "玉ねぎ", ["×", "×", "×"], ["×", "○", "×"])];
        for (i, (no, name, old, new)) in codes.iter().enumerate() {
            let at = 12 + i as u32;
            row(&mut a, at, &[excel_line(no, "00", name, "178"), excel_grid(old[0], old[1], old[2], STORE)].concat());
            row(&mut b, at, &[excel_line(no, "00", name, "178"), excel_grid(new[0], new[1], new[2], STORE)].concat());
        }
        sample::write(&dir.join(na), &a);
        sample::write(&dir.join(nb), &b);
        let unused = StoreEditions::parse(&TABLE.replacen('{', r#"{"not_in_use": {"stores": {"204": "磯子"}}, "#, 1)).unwrap();
        let out = run_with(Some(&unused), None, &[dir.join(na), dir.join(nb)], &dir.join("out"), None, &read_lists).unwrap();
        let both = |row: u32| format!("{na}・{row}行\n{nb}・{row}行");
        assert_eq!(
            result_rows(&out.result),
            expect(&[
                ["通し", "0202-00", "追加", "178円", "枝番 00→00：実施店：追加 202下板橋", &both(14)],
                ["削除", "0200-00", "削除", "178円", "枝番 00→00：（読込店舗すべて×）", &both(12)],
                ["削除", "0201-00", "削除", "178円", "枝番 00→00：（全店舗×）", &both(13)],
            ])
        );
        assert_eq!(out.result["counts"], serde_json::json!({"追加": 1, "変更": 0, "削除": 2, "枝番のみ": 0}));
        // 0202 vào 日常版 (202) là 追加; 郊外小型版 (203 × cả hai file) không có.
        let kinds_in = |key: &str| out.editions.iter().find(|e| e.key == key).unwrap().sections.iter().flat_map(|s| &s.rows).map(|r| (r.no.clone(), r.kind)).collect::<Vec<_>>();
        assert_eq!((kinds_in("日常版"), kinds_in("郊外小型版")), (vec![("0202-00".to_string(), KIND_ADDED)], vec![]));
        let input: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("out").join(REVIEW_INPUT_JSON)).unwrap()).unwrap();
        let text = |no: &str, row: u32, which: &str| input["codes"][format!("{no}｜{nb}・{row}行").as_str()][which]["page_text"].as_str().unwrap().to_string();
        let (old, new) = (text("0200-00", 12, "previous"), text("0200-00", 12, "latest"));
        assert!(old.contains("\n実施店: ○ 2店舗／× 0店舗") && !old.contains("実施店（×）") && old.ends_with("未使用店○: 204"), "{old}");
        assert!(new.contains("\n実施店: ○ 0店舗／× 2店舗\n実施店（×）: 202下板橋・203習志野台\n") && new.ends_with("未使用店○: 204"), "{new}");
        let revived = text("0202-00", 14, "previous");
        assert!(revived.contains("\n実施店: ○ 0店舗／× 2店舗\n実施店（×）: 202下板橋・203習志野台\n"), "{revived}");
        // Đọc cả 204: 0200 / 0202 là 変更 theo 実施店; 0203 / 0204 lên bảng vì ô của 204 đổi; 0204 (× hết → 204 ○) là 追加.
        let plain = run_with(Some(&table()), None, &[dir.join(na), dir.join(nb)], &dir.join("plain"), None, &read_lists).unwrap();
        assert_eq!(
            result_rows(&plain.result).iter().map(|r| (r[1].clone(), r[2].clone(), r[4].clone())).collect::<Vec<_>>(),
            [("0200-00", "変更", "枝番 00→00：実施店：削除 202下板橋・203習志野台"), ("0202-00", "変更", "枝番 00→00：実施店：追加 202下板橋"), ("0203-00", "変更", "枝番 00→00：実施店：削除 204磯子"), ("0204-00", "追加", "枝番 00→00：実施店：追加 204磯子"), ("0201-00", "削除", "枝番 00→00：（全店舗×）")]
                .map(|(no, kind, change)| (no.to_string(), kind.to_string(), change.to_string()))
        );
        let plain_input: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plain").join(REVIEW_INPUT_JSON)).unwrap()).unwrap();
        let plain_text = plain_input["codes"][format!("0200-00｜{nb}・12行").as_str()]["latest"]["page_text"].as_str().unwrap();
        assert!(plain_text.ends_with("実施店: ○ 1店舗／× 2店舗\n実施店（×）: 202下板橋・203習志野台"), "{plain_text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ba file Excel cùng 実施店パターン (CONTRACT-v5 §3–§4; đính kèm lệch thứ tự, nhóm theo 作成日時): A→B→A = 変更 hai dòng
    /// 【giờ】; bước không đổi gì bỏ, bước chỉ đổi 枝番 ghi 「内容変更なし」; một dòng thì không giờ; mã chỉ ở file giữa → không
    /// lên bảng; mã có từ file giữa → 追加 (リスト các file có mã); mã không còn ở file mới nhất → 削除 theo số cuối có; mã thiếu
    /// ở file giữa → so hai file có mã liền nhau.
    #[test]
    fn excel_compare_three_files() {
        use sample::{layout, row, t};
        let dir = scratch("excel-compare-3");
        let (n1, n2, n3) = ("３６土6510102010.xlsx", "３６土6510102510.xlsx", "３６土6510103010.xlsx");
        let mut sheets = [layout("6510", t("2026-10-20 10:00:00"), None), layout("6510", t("2026-10-25 10:00:00"), None), layout("6510", t("2026-10-30 10:00:00"), None)];
        let mut put = |file: usize, at: u32, no: &str, edaban: &str, name: &str, ex: &str| row(&mut sheets[file], at, &excel_line(no, edaban, name, ex));
        put(0, 12, "0001", "00", "りんご", "198");
        put(1, 12, "0001", "01", "りんご", "178");
        put(2, 12, "0001", "02", "りんご", "198");
        put(1, 13, "0002", "00", "梨", "298");
        put(0, 14, "0003", "00", "柿", "98");
        put(1, 14, "0003", "00", "柿", "98");
        put(2, 14, "0003", "01", "柿", "98");
        put(1, 15, "0004", "00", "栗", "398");
        put(2, 15, "0004", "00", "栗", "398");
        put(0, 16, "0005", "00", "桃", "498");
        put(1, 16, "0005", "01", "桃", "498");
        put(0, 17, "0006", "00", "苺", "598");
        put(2, 17, "0006", "01", "いちご", "598");
        put(0, 18, "0007", "00", "葡萄", "698");
        put(1, 18, "0007", "01", "葡萄", "698");
        put(2, 18, "0007", "02", "葡萄", "598");
        for (name, sheet) in [n1, n2, n3].iter().zip(&sheets) {
            sample::write(&dir.join(name), sheet);
        }
        let out = run_with(Some(&table()), None, &[dir.join(n3), dir.join(n1), dir.join(n2)], &dir.join("out"), None, &read_lists).unwrap();
        let r = &out.result;
        let at = |name: &str, row: u32| format!("{name}・{row}行");
        let lines = |parts: &[String]| parts.join("\n");
        assert_eq!(
            result_rows(r),
            expect(&[
                ["通し", "0001-02", "変更", "198円", "【10/25 10:00】枝番 00→01：金額 198円→178円\n【10/30 10:00】枝番 01→02：金額 178円→198円", &lines(&[at(n1, 12), at(n2, 12), at(n3, 12)])],
                ["通し", "0004-00", "追加", "398円", "", &lines(&[at(n2, 15), at(n3, 15)])],
                ["通し", "0006-01", "変更", "598円", "枝番 00→01：チラシ商品名 苺→いちご", &lines(&[at(n1, 17), at(n3, 17)])],
                ["通し", "0007-02", "変更", "598円", "【10/25 10:00】枝番 00→01：内容変更なし\n【10/30 10:00】枝番 01→02：金額 698円→598円", &lines(&[at(n1, 18), at(n2, 18), at(n3, 18)])],
                ["削除", "0005-01", "削除", "498円", "枝番 01：最新のリスト（10/30 10:00）に記載なし", &at(n2, 16)],
                ["枝番のみ", "0003-01", "変更", "98円", "枝番 00→01：内容変更なし", &lines(&[at(n2, 14), at(n3, 14)])],
            ])
        );
        assert_eq!(r["compare"][0]["files"], serde_json::json!([n1, n2, n3]));
        assert_eq!((r["lists"]["first"].as_str(), r["lists"]["latest"].as_str()), (Some("Excel 10/20 10:00"), Some("Excel 10/30 10:00")));
        let input: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("out").join(REVIEW_INPUT_JSON)).unwrap()).unwrap();
        let entry = &input["codes"][format!("0003-01｜{}", at(n3, 14)).as_str()];
        assert_eq!((entry["previous"]["list"].as_str(), entry["versions"].as_array().map(Vec::len)), (Some(at(n2, 14).as_str()), Some(2)));
        assert!(input["codes"].as_object().unwrap().keys().all(|k| !k.starts_with("0002-")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Hai 実施店パターン trong một lượt (CONTRACT-v5 §1): 6510 có 2 file → so trực tiếp; 6511 chỉ 1 file → theo màu ô như v4
    /// (dòng giống hệt chạy riêng file đó). File cùng 実施店パターン + cùng 作成日時 với file đính kèm trước (khác nội dung) → bỏ
    /// (`same_created`), kết quả như không có file đó.
    #[test]
    fn excel_compare_patterns_and_same_created() {
        use sample::{layout, row, s, t, V, CHANGED, DATE_TIME, PLAIN, WHITE};
        let dir = scratch("excel-compare-groups");
        let (p1, p2, copy, q) = ("３６土6510102213.xlsx", "３６土6510103012.xlsx", "３６土6510103012 (2).xlsx", "３６土6511103012.xlsx");
        let mut s1 = layout("6510", t("2026-10-22 13:04:27"), None);
        row(&mut s1, 12, &[("商提リストNo.", s("0001"), WHITE), ("枝番", s("00"), WHITE), ("DPT", s("563"), WHITE), ("チラシ商品名", s("キャベツ"), WHITE)]);
        let mut s2 = layout("6510", t("2026-10-30 12:20:01"), None);
        row(&mut s2, 12, &[("商提リストNo.", s("0001"), WHITE), ("枝番", s("01"), CHANGED), ("DPT", s("563"), WHITE), ("チラシ商品名", s("春キャベツ"), CHANGED)]);
        let mut again = s2.clone();
        again.text("AD1", "copy", PLAIN);
        let mut s3 = layout("6511", t("2026-10-30 12:00:00"), Some(t("2026-10-29 12:00:00")));
        row(&mut s3, 12, &[("商提リストNo.", s("0100"), WHITE), ("枝番", s("03"), CHANGED), ("DPT", s("552"), WHITE), ("チラシ商品名", s("豚バラ"), CHANGED), ("更新", V::T(t("2026-10-30 11:00:00")), DATE_TIME)]);
        row(&mut s3, 13, &[("商提リストNo.", s("0101"), WHITE), ("枝番", s("01"), WHITE), ("DPT", s("552"), WHITE), ("チラシ商品名", s("豚肩"), WHITE), ("更新", V::T(t("2026-10-01 11:00:00")), DATE_TIME)]);
        for (name, sheet) in [(p1, &s1), (p2, &s2), (copy, &again), (q, &s3)] {
            sample::write(&dir.join(name), sheet);
        }
        let read = read_lists;
        let out = run_with(Some(&table()), None, &[p1, p2, copy, q].map(|n| dir.join(n)), &dir.join("out"), None, &read).unwrap();
        let r = &out.result;
        assert_eq!(
            result_rows(r),
            expect(&[
                ["通し", "0001-01", "変更", "", "枝番 00→01：チラシ商品名 キャベツ→春キャベツ", &format!("{p1}・12行\n{p2}・12行")],
                ["通し", "0100-03", "変更", "", "枝番 03：チラシ商品名", &format!("{q}・12行")],
            ])
        );
        assert_eq!(r["inputs"]["used"], serde_json::json!([p1, p2, q]));
        assert_eq!(
            r["inputs"]["skipped"],
            serde_json::json!([{"name": copy, "reason": format!("cùng 作成日時 10/30 12:20 và 実施店パターン với {p2} (cùng một lần xuất): chỉ dùng một file"), "code": "same_created", "params": {"same": p2, "created": "10/30 12:20"}}])
        );
        assert_eq!((r["mode"].as_str(), r["compare"].clone()), (Some(MODE_COMPARE), serde_json::json!([{"pattern": "6510", "files": [p1, p2], "base": p1, "latest": p2}])));
        assert_eq!((r["store_patterns"].clone(), r["title"].as_str()), (serde_json::json!(["6510", "6511"]), Some("【３６土 差分リスト（実施店パターン6510）】")));
        // Không có file trùng → cùng các dòng; 6511 chạy riêng → cùng dòng của 6511 (cách màu ô, không có nhóm so trực tiếp).
        let without = run_with(Some(&table()), None, &[p1, p2, q].map(|n| dir.join(n)), &dir.join("without"), None, &read).unwrap();
        assert_eq!((result_rows(&without.result), without.result["inputs"]["skipped"].clone()), (result_rows(r), serde_json::json!([])));
        let alone = run_with(Some(&table()), None, &[dir.join(q)], &dir.join("alone"), None, &read).unwrap();
        assert_eq!((result_rows(&alone.result), alone.result["mode"].as_str()), (vec![result_rows(r)[1].clone()], Some(MODE_COLOR)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lượt trộn List PDF + nhóm file Excel so trực tiếp (chỉ từ dòng lệnh; CONTRACT-v5 không nói tới): trang PDF có mã thuộc
    /// nhóm Excel (cùng 実施店パターン/リスト番号) không dùng — mã theo so các file Excel, không ra hai dòng — và được báo
    /// (`replaced_by_excel`); mã chỉ có ở PDF vẫn theo trang PDF; file PDF vẫn ở `inputs.used`.
    #[test]
    fn excel_compare_with_pdf_pages() {
        use sample::{layout, row, s, t, CHANGED, WHITE};
        let dir = scratch("excel-compare-pdf");
        let (p1, p2) = ("３６土6510102213.xlsx", "３６土6510103012.xlsx");
        let mut s1 = layout("6510", t("2026-10-22 13:04:27"), None);
        row(&mut s1, 12, &[("商提リストNo.", s("0001"), WHITE), ("枝番", s("00"), WHITE), ("DPT", s("563"), WHITE), ("チラシ商品名", s("キャベツ"), WHITE)]);
        let mut s2 = layout("6510", t("2026-10-30 12:20:01"), None);
        row(&mut s2, 12, &[("商提リストNo.", s("0001"), WHITE), ("枝番", s("01"), CHANGED), ("DPT", s("563"), WHITE), ("チラシ商品名", s("春キャベツ"), CHANGED)]);
        sample::write(&dir.join(p1), &s1);
        sample::write(&dir.join(p2), &s2);
        std::fs::write(dir.join(F2), "%PDF-e").unwrap();
        let page = |mut r: ListRecord, n: i64| {
            (r.page_no, r.page_total, r.page_index) = (n, 2, n);
            r.raw_text = format!("{}\n１１／０７号土曜セール食\n", raw(Some("00"), "部門テーマ", &["380"]));
            r
        };
        let pages = vec![page(rec("0001", 1, "キャベツ", 98, &[1], F2, 1), 1), page(rec("0200", 1, "柿", 298, &[1], F2, 2), 2)];
        let pdf = fake_reader(&pages);
        let read = |paths: &[PathBuf]| -> Result<Vec<ListRecord>, String> {
            let excel: Vec<PathBuf> = paths.iter().filter(|p| is_xlsx_name(&p.to_string_lossy())).cloned().collect();
            let mut records = pdf(paths)?;
            records.extend(read_lists(&excel)?);
            Ok(records)
        };
        let out = run_with(Some(&table()), Some("1107"), &[dir.join(F2), dir.join(p1), dir.join(p2)], &dir.join("out"), None, &read).unwrap();
        let rows = result_rows(&out.result);
        let find = |no: &str| rows.iter().find(|row| row[1] == no).cloned().unwrap_or_else(|| panic!("không có {no}"));
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(find("0001-01"), ["通し", "0001-01", "変更", "", "枝番 00→01：チラシ商品名 キャベツ→春キャベツ", &format!("{p1}・12行\n{p2}・12行")].map(String::from));
        assert_eq!((find("0200-01")[0].as_str(), find("0200-01")[5].clone()), ("1日目", format!("{F2}・2ページ")));
        assert_eq!(out.replaced_by_excel, [format!("6510/0001-01（{F2}・1ページ）")]);
        assert_eq!((out.result["inputs"]["used"].clone(), out.result["mode"].as_str()), (serde_json::json!([F2, p1, p2]), Some(MODE_COMPARE)));
        // Không có nhóm so trực tiếp (một file Excel) → không trang PDF nào bị thay.
        let single = run_with(Some(&table()), Some("1107"), &[dir.join(F2), dir.join(p2)], &dir.join("single"), None, &read).unwrap();
        assert!(single.replaced_by_excel.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
