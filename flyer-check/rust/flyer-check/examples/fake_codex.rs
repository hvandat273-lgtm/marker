//! Codex giả cho test đa luồng của `machine_judge` (không gọi mạng): đọc prompt từ stdin, trả lời cố định
//! theo `finding_id` và model, ngủ một lúc khác nhau mỗi lô để thứ tự hoàn tất bị xáo.

use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version") {
        println!("fake-codex 0.0.0");
        return;
    }
    let after = |flag: &str| args.iter().position(|a| a == flag).map(|i| args[i + 1].clone());
    let out = after("-o").expect("thiếu -o");
    let model = after("-m").unwrap_or_default();
    let mut prompt = String::new();
    std::io::stdin().read_to_string(&mut prompt).unwrap();
    let data = prompt.split("## DỮ LIỆU\n").nth(1).expect("thiếu DỮ LIỆU");
    let rows: serde_json::Value = serde_json::from_str(data.trim()).unwrap();
    let mut answers = Vec::new();
    let mut total: u64 = 0;
    for row in rows.as_array().unwrap() {
        let id = row["finding_id"].as_str().unwrap();
        let mut h: u64 = id.bytes().map(u64::from).sum();
        if model == "m2" {
            h += 1;
        }
        total += h;
        let (verdict, label) = match row["question"].as_str().unwrap() {
            "label" if h % 2 == 0 => ("agree", row["current_label"].as_str().unwrap_or("none").to_string()),
            "label" => ("disagree", "notice_text".to_string()),
            "identity" if h % 3 == 0 => ("disagree", "not_on_flyer".to_string()),
            "identity" if h % 3 == 1 => ("disagree", "wrong_match".to_string()),
            _ => ("agree", "none".to_string()),
        };
        answers.push(serde_json::json!({
            "finding_id": id, "verdict": verdict, "label": label, "list_code": "", "found_block": "",
            "checked_faces": ["A", "B"], "reason": format!("fake {model} {verdict}/{label}")
        }));
    }
    std::thread::sleep(std::time::Duration::from_millis((total % 7) * 60));
    std::fs::write(out, serde_json::json!({ "answers": answers }).to_string()).unwrap();
}
