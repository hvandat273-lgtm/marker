//! Đa luồng của Codex (phán đoán của máy) không được làm lệch kết quả: cùng đáp án thì 1 luồng hay 4 luồng,
//! có hay không có model so sánh, chạy lại dùng bộ nhớ đệm — báo cáo phải giống hệt. Dùng Codex giả
//! (`examples/fake_codex.rs`), không gọi mạng.

use std::path::{Path, PathBuf};

use serde_json::Value;

use flyer_check::editions::Edition;
use flyer_check::machine_judge;
use flyer_check::models::{EvidenceRef, Finding};
use flyer_check::report::{render_json, Report};

fn fake_codex() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let debug = exe.parent().unwrap().parent().unwrap();
    let fake = debug.join("examples").join(if cfg!(windows) { "fake_codex.exe" } else { "fake_codex" });
    assert!(fake.is_file(), "cần build example fake_codex trước: {}", fake.display());
    fake
}

fn finding(id: &str, level: &str, code: &str, section: &str, list_key: Option<&str>) -> Finding {
    let mut f = Finding::new(level, code, code);
    f.finding_id = id.into();
    f.business_section = section.into();
    f.list_key = list_key.map(str::to_string);
    f.face = "A".into();
    f.evidence = vec![EvidenceRef { extractor: "name-axis-match".into(), ..EvidenceRef::new("1099_A.pdf", 1) }];
    if code == "not_in_active_list" {
        f.hint.insert("code".into(), Value::from("unknown_product"));
    }
    f
}

fn report() -> Report {
    let mut stats = serde_json::Map::new();
    for (key, value) in [("found", 30), ("missing", 5), ("listing_omissions", 5), ("not_in_active_list", 12), ("erroneous_listings", 12)] {
        stats.insert(key.into(), Value::from(value));
    }
    let mut findings = Vec::new();
    for n in 0..12 {
        findings.push(finding(&format!("E-{n:03}"), "RED", "not_in_active_list", "erroneous_listing", None));
    }
    for n in 0..14 {
        findings.push(finding(&format!("C-{n:03}"), "GREEN", "matched_on_flyer", "clean", Some(&format!("{:04}-00", n + 1))));
    }
    for n in 0..5 {
        findings.push(finding(&format!("O-{n:03}"), "ORANGE", "not_on_flyer", "listing_omission", Some(&format!("{:04}-00", n + 100))));
    }
    Report {
        edition: Edition::new("1099", "A+B", "日常型版"),
        language: "vi".into(),
        findings,
        stats,
        validation_errors: Vec::new(),
        run_status: "COMPLETE".into(),
        inventory: None,
        price_notes: Vec::new(),
    }
}

/// Báo cáo sau Codex, bỏ phần thống kê phụ thuộc lịch chạy (thời gian, số luồng, thư mục, số lần dùng đệm).
fn run(config: &Path, workers: usize, compare: Option<&str>, job: &Path) -> Value {
    std::fs::write(
        config,
        serde_json::json!({"mode": "sync", "model": "m1", "compare_model": compare, "batch": 3, "workers": workers, "timeout_s": 60}).to_string(),
    )
    .unwrap();
    let mut r = report();
    let judged = machine_judge::run(&mut r, &[], &[], "vi", job).expect("Codex giả phải chạy");
    judged.write_compare(&r);
    let mut value: Value = serde_json::from_str(&render_json(&r)).unwrap();
    let stats = value["stats"]["machine_judge"].as_object_mut().unwrap();
    for key in ["duration_ms", "workers", "output_dir", "cache_hits", "compare_model", "config"] {
        stats.remove(key);
    }
    value
}

#[test]
fn workers_compare_model_and_cache_never_change_the_report() {
    let tmp = std::env::temp_dir().join(format!("flyer-check-mj-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let config = tmp.join("machine-judge.json");
    // SAFETY: file test này chỉ có một test, đặt biến trước khi tạo luồng nào; mọi lần chạy nằm trong test này.
    unsafe {
        std::env::set_var("FLYER_CHECK_MACHINE_JUDGE_CONFIG", &config);
        std::env::set_var("FLYER_CHECK_CODEX", fake_codex());
        for key in ["FLYER_CHECK_MACHINE_JUDGE", "FLYER_CHECK_MACHINE_JUDGE_MODEL", "FLYER_CHECK_MACHINE_JUDGE_COMPARE_MODEL", "FLYER_CHECK_MACHINE_JUDGE_WORKERS"] {
            std::env::remove_var(key);
        }
    }

    let one = run(&config, 1, None, &tmp.join("w1"));
    let four = run(&config, 4, None, &tmp.join("w4"));
    assert_eq!(one, four, "1 luồng và 4 luồng phải cho cùng báo cáo");

    let compared = run(&config, 4, Some("m2"), &tmp.join("cmp"));
    assert_eq!(one, compared, "model so sánh không được chạm vào báo cáo");
    let table = std::fs::read_to_string(tmp.join("cmp").join("内部データ").join("machine-judge").join("compare.md")).unwrap();
    assert!(table.contains("Model chính (dùng cho báo cáo): **m1**") && table.contains("≠ "), "{table}");

    // Chạy lại cùng thư mục job: dùng lại đáp án đã lưu, kết quả y hệt.
    let again = run(&config, 2, None, &tmp.join("w4"));
    assert_eq!(one, again);
    let summary: Value =
        serde_json::from_str(&std::fs::read_to_string(tmp.join("w4").join("内部データ").join("machine-judge").join("machine-judge.json")).unwrap()).unwrap();
    assert_eq!(summary["summary"]["cache_hits"], summary["summary"]["batches"]);

    // Codex thực sự đã trả lời (không phải test rỗng) nhưng chỉ để tham khảo (2026-10-12): không chuyển mục,
    // không đổi nhãn; ý kiến khác máy vẫn gắn vào dòng; finding_id giữ nguyên.
    let stats = &one["stats"]["machine_judge"];
    assert_eq!(stats["reference_only"], true);
    assert!(stats["moved_to_review"].as_array().unwrap().is_empty());
    assert!(stats["relabeled"].as_array().unwrap().is_empty());
    assert_eq!(stats["asked"], 31);
    let disagreeing = one["findings"].as_array().unwrap().iter().filter(|f| f["machine_judge"]["verdict"] == "disagree").count();
    assert!(disagreeing > 0, "Codex giả phải có ý kiến khác máy");
    let ids: Vec<&str> = one["findings"].as_array().unwrap().iter().map(|f| f["finding_id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 31);
    let _ = std::fs::remove_dir_all(&tmp);
}
