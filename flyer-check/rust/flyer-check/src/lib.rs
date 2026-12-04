//! flyer-check: kiểm tra tờ rơi khuyến mãi — đối chiếu 販促商品リスト với bản in thử.
//!
//! Bản Rust của `python/flyer-check` (PLAN-odl-rust-flyer-check.md Giai đoạn 4). PDF chỉ
//! được đọc qua JSON của OpenDataLoader; mọi quy tắc nghiệp vụ giữ nguyên hành vi Python.

pub mod alloc_xlsx;
pub mod completion;
pub mod datapaths;
pub mod difflib;
pub mod editions;
pub mod filters;
pub mod flyer;
pub mod fuzz;
pub mod geometry;
pub mod glyph_audit;
pub mod hashing;
pub mod ingest;
pub mod language;
pub mod list_alloc;
pub mod list_db;
pub mod list_parser;
pub mod list_xlsx;
pub mod machine_judge;
pub mod merge;
pub mod models;
pub mod non_product_rules;
pub mod normalize;
pub mod odl;
pub mod product_catalog;
pub mod pyfmt;
pub mod pyjson;
pub mod pymath;
pub mod pystr;
pub mod pytime;
pub mod pyvalue;
pub mod queries;
pub mod reconcile;
pub mod report;
pub mod report_labels;
pub mod runtime;
pub mod snapshots;
pub mod store_editions;
pub mod template_editor;
pub mod unlisted_hints;
pub mod vector_extractor;
