//! Dựng text/từ/khối từ JSON ODL phải trùng bản Python trên proof và List thật.

use flyer_check::odl::{glyph_remap, load_document, text};
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(1.0)
}

#[test]
fn odl_text_matches_python() {
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/odl_text_vectors.json")).unwrap();
    let documents: Vec<Value> = serde_json::from_str(&raw).unwrap();
    let mut failures: Vec<String> = Vec::new();
    for expected in &documents {
        let json = expected["json"].as_str().unwrap();
        if !std::path::Path::new(json).is_file() {
            eprintln!("skip (ODL cache missing): {json}");
            continue;
        }
        let proof = expected["kind"] == "proof";
        let mut document = load_document(std::path::Path::new(json), "x.pdf", "sha", None, None).unwrap();
        if proof {
            let report = glyph_remap::apply(&mut document).unwrap();
            if report.as_dict() != expected["remap"] {
                failures.push(format!("remap: python={} rust={}", expected["remap"], report.as_dict()));
            }
        }
        for (page, want) in document.pages.iter().zip(expected["pages"].as_array().unwrap()) {
            let got_text = text::stream_text(&page.chunks).unwrap();
            if got_text != want["text"].as_str().unwrap() {
                let a: Vec<&str> = got_text.lines().collect();
                let b: Vec<&str> = want["text"].as_str().unwrap().lines().collect();
                let first = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                failures.push(format!("{json} p{} text line {first}: rust={:?} python={:?}", page.number, a.get(first), b.get(first)));
                continue;
            }
            let got_words: Vec<(String, [f64; 4], usize, usize, usize)> = if proof {
                let lines = text::stream_lines(&page.chunks).unwrap();
                let blocks = text::stream_blocks(&lines);
                let mut out = Vec::new();
                for (line_no, (line, block)) in lines.iter().zip(blocks).enumerate() {
                    for (word_no, (word, bbox)) in text::line_words(line).into_iter().enumerate() {
                        out.push((word, bbox, block, line_no, word_no));
                    }
                }
                out
            } else {
                page.chunks.iter().flat_map(text::chunk_words).map(|(w, b)| (w, b, 0, 0, 0)).collect()
            };
            let want_words = want["words"].as_array().unwrap();
            if got_words.len() != want_words.len() {
                failures.push(format!("{json} p{} words {} vs {}", page.number, got_words.len(), want_words.len()));
                continue;
            }
            for (got, want) in got_words.iter().zip(want_words) {
                let bbox: Vec<f64> = want[1].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
                let same_box = got.1.iter().zip(&bbox).all(|(a, b)| close(*a, *b));
                let same_numbers = !proof
                    || (got.2 as u64 == want[2].as_u64().unwrap() && got.3 as u64 == want[3].as_u64().unwrap() && got.4 as u64 == want[4].as_u64().unwrap());
                if got.0 != want[0].as_str().unwrap() || !same_box || !same_numbers {
                    failures.push(format!("{json} p{} word rust={:?} python={}", page.number, got, want));
                    break;
                }
            }
            let image_boxes: Vec<Vec<f64>> = page.image_boxes().iter().map(|b| b.to_vec()).collect();
            if Value::from(image_boxes.clone()) != want["image_boxes"] {
                failures.push(format!("{json} p{} image boxes differ", page.number));
            }
            if page.paths.len() as u64 != want["paths"].as_u64().unwrap() {
                failures.push(format!("{json} p{} paths {} vs {}", page.number, page.paths.len(), want["paths"]));
            }
        }
    }
    assert!(failures.is_empty(), "{} mismatches:\n{}", failures.len(), failures[..failures.len().min(12)].join("\n"));
}
