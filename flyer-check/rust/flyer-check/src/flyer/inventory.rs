//! Stage 5b — kiểm kê mọi ứng viên sản phẩm trên tờ rơi (bản Rust của `flyer/inventory.py`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::Value;

use super::cells::{center_in, cmp_f64};
use super::parse::{ProofDocument, ProofPage};
use super::render::{page_rect, render_clip};
use super::templates::{NonProductZone, TemplatePage};
use crate::geometry::{BBox, Rect};
use crate::models::{FlyerCell, FlyerProduct};
use crate::non_product_rules::NonProductRules;
use crate::normalize::{compact_name, extract_product_attributes, nfkc};
use crate::pytime::PyDateTime;
use crate::pyvalue::object;

static HAS_NAME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-zぁ-んァ-ヶ一-龯々〆ヵヶ]").unwrap());
static PRICE_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?<!\d)(\d{1,3}(?:[,.]\d{3})*|\d+)\s*円").unwrap());
static BARCODE_RE: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?<!\d)(\d{8}|\d{13})(?!\d)").unwrap());
static DISCOUNT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([0-9]+(?:\.[0-9]+)?)\s*[%％]\s*引").unwrap());
const NOISE: &[&str] = &["税込", "税抜", "税別", "本体", "本体価格", "お一人様", "限り", "よりどり", "レジにて", "各", "円"];
const TAX_IN_LABELS: &[&str] = &["税込み", "税込", "込価格", "総額"];
const TAX_EX_LABELS: &[&str] = &["本体価格", "本体", "税抜き", "税抜", "税別"];
const LABEL_WINDOW: usize = 12;

/// Từng đoạn chữ trong ô là MỘT ứng viên tên độc lập.
pub fn name_candidates(parts: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        let normalized = nfkc(part);
        let clean = crate::pystr::strip(&normalized).to_string();
        if clean.is_empty() || !HAS_NAME_RE.is_match(&clean) {
            continue;
        }
        if NOISE.contains(&clean.as_str()) || clean.ends_with('円') {
            continue;
        }
        if PRICE_RE.is_match(&clean).unwrap_or(false) && !HAS_NAME_RE.is_match(&PRICE_RE.replace_all(&clean, "")) {
            continue;
        }
        if !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

/// Vị trí (theo ký tự) các nhãn thuế, không cho hai nhãn lồng nhau cùng được tính.
fn label_positions(chars: &[char]) -> Vec<(usize, usize, &'static str)> {
    let mut found = Vec::new();
    let mut taken: Vec<(usize, usize)> = Vec::new();
    for (kind, labels) in [("in", TAX_IN_LABELS), ("ex", TAX_EX_LABELS)] {
        for label in labels {
            let label: Vec<char> = label.chars().collect();
            let mut from = 0;
            while let Some(start) = find_chars(chars, &label, from) {
                let end = start + label.len();
                if !taken.iter().any(|&(a, b)| start < b && a < end) {
                    taken.push((start, end));
                    found.push((start, end, kind));
                }
                from = end;
            }
        }
    }
    found.sort();
    found
}

fn find_chars(haystack: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (from..=haystack.len() - needle.len()).find(|&i| haystack[i..i + needle.len()] == *needle)
}

/// Giá đọc từ một ô, tách rõ cái nào có nhãn thuế thật.
#[derive(Clone, Debug, Default)]
pub struct FlyerPrices {
    pub price_ex: Option<i64>,
    pub price_in: Option<i64>,
    pub unlabeled: Vec<i64>,
    pub discount_pct: Option<f64>,
}

impl FlyerPrices {
    pub fn values(&self) -> Vec<i64> {
        let mut out: Vec<i64> = [self.price_ex, self.price_in].into_iter().flatten().collect();
        out.extend(&self.unlabeled);
        out
    }

    pub fn observed(&self) -> bool {
        !self.values().is_empty() || self.discount_pct.is_some()
    }
}

/// `int(group.replace(",", "").replace(".", ""))`; text đã NFKC nên chữ số là ASCII.
fn digits_value(text: &str) -> i64 {
    text.chars().filter_map(|c| c.to_digit(10)).fold(0i64, |acc, d| acc.saturating_mul(10).saturating_add(i64::from(d)))
}

/// Gán vai trò giá theo nhãn thuế, không theo thứ tự xuất hiện.
pub fn read_prices(text: &str) -> FlyerPrices {
    let clean = nfkc(text);
    let char_index = |byte: usize| clean[..byte].chars().count();
    let matches: Vec<(usize, usize, i64)> = PRICE_RE
        .captures_iter(&clean)
        .flatten()
        .map(|c| {
            let whole = c.get(0).unwrap();
            (char_index(whole.start()), char_index(whole.end()), digits_value(c.get(1).unwrap().as_str()))
        })
        .collect();
    let chars: Vec<char> = clean.chars().collect();
    let mut roles: Vec<(usize, &str)> = Vec::new();
    for (start, end, kind) in label_positions(&chars) {
        let assigned = |index: usize| roles.iter().any(|(i, _)| *i == index);
        let forward: Vec<usize> =
            (0..matches.len()).filter(|&i| !assigned(i) && matches[i].0 >= end && matches[i].0 - end <= LABEL_WINDOW).collect();
        let backward: Vec<usize> =
            (0..matches.len()).filter(|&i| !assigned(i) && matches[i].1 <= start && start - matches[i].1 <= LABEL_WINDOW).collect();
        if let Some(chosen) = forward.first().or(backward.last()) {
            roles.push((*chosen, kind));
        }
    }
    let price_of = |wanted: &str| roles.iter().find(|(_, k)| *k == wanted).map(|(i, _)| matches[*i].2);
    let discount = DISCOUNT_RE.captures(&clean).and_then(|c| c[1].parse::<f64>().ok());
    FlyerPrices {
        price_ex: price_of("ex"),
        price_in: price_of("in"),
        unlabeled: (0..matches.len()).filter(|i| !roles.iter().any(|(j, _)| j == i)).map(|i| matches[i].2).collect(),
        discount_pct: discount,
    }
}

#[derive(Clone, Debug, Default)]
pub struct PublicationExemption {
    pub exemption_id: String,
    pub canonical_name: String,
    pub sku: String,
    pub issue: String,
    pub edition: String,
    pub pages: Vec<i64>,
    pub reason: String,
    pub approved_by: String,
    pub approved_at: String,
    pub expires_at: String,
}

fn as_utc(value: PyDateTime) -> chrono::NaiveDateTime {
    value.utc()
}

impl PublicationExemption {
    pub fn active(&self, at: Option<PyDateTime>) -> bool {
        let point = as_utc(at.unwrap_or_else(crate::pytime::now_utc));
        let Some(approved) = crate::pytime::fromisoformat(&self.approved_at.replace('Z', "+00:00")) else { return false };
        if point < as_utc(approved) {
            return false;
        }
        if self.expires_at.is_empty() {
            return true;
        }
        match crate::pytime::fromisoformat(&self.expires_at.replace('Z', "+00:00")) {
            Some(expiry) => point <= as_utc(expiry),
            None => false,
        }
    }

    pub fn matches(&self, product: &FlyerProduct, issue: &str, edition: &str, at: Option<PyDateTime>) -> bool {
        if !self.active(at) {
            return false;
        }
        if (!self.issue.is_empty() && self.issue != issue) || (!self.edition.is_empty() && self.edition != edition) {
            return false;
        }
        if !self.pages.is_empty() && !self.pages.contains(&product.page) {
            return false;
        }
        let name_match = !self.canonical_name.is_empty() && self.canonical_name == product.canonical_name;
        let sku_match = !self.sku.is_empty() && (self.sku == product.product_id || self.sku == product.barcode);
        name_match || sku_match
    }
}

fn text_of(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => crate::normalize::python_str(other),
    }
}

pub fn load_publication_exemptions(path: Option<&Path>) -> Result<Vec<PublicationExemption>, String> {
    let Some(path) = path else { return Ok(Vec::new()) };
    let payload: Value =
        serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| e.to_string())?;
    let rows = match &payload {
        Value::Object(map) => map.get("publication_exemptions").cloned().unwrap_or(payload.clone()),
        other => other.clone(),
    };
    let Value::Array(rows) = rows else { return Err("publication_exemptions phải là JSON array".into()) };
    let mut out = Vec::new();
    let empty = serde_json::Map::new();
    for row in &rows {
        let Value::Object(row) = row else { return Err(format!("Publication exemption không hợp lệ: {}", crate::normalize::python_str(row))) };
        let approved_by = crate::pystr::strip(&text_of(row.get("approved_by"))).to_string();
        let approved_at = crate::pystr::strip(&text_of(row.get("approved_at"))).to_string();
        if approved_by.is_empty() || approved_at.is_empty() {
            return Err("Publication exemption cần approved_by và approved_at".into());
        }
        let expires_at = text_of(row.get("expires_at"));
        if crate::pytime::fromisoformat(&approved_at.replace('Z', "+00:00")).is_none()
            || (!expires_at.is_empty() && crate::pytime::fromisoformat(&expires_at.replace('Z', "+00:00")).is_none())
        {
            return Err("approved_at/expires_at phải là ISO-8601".into());
        }
        let matcher = row.get("match").and_then(Value::as_object).unwrap_or(&empty);
        let scope = row.get("scope").and_then(Value::as_object).unwrap_or(&empty);
        let name = text_of(matcher.get("canonical_name"));
        let canonical = compact_name(&if name.is_empty() { text_of(matcher.get("name")) } else { name });
        let sku = crate::pystr::strip(&text_of(matcher.get("sku"))).to_string();
        if canonical.is_empty() && sku.is_empty() {
            return Err("Publication exemption cần canonical_name/name hoặc sku".into());
        }
        let pages = match scope.get("pages") {
            Some(Value::Array(items)) => items
                .iter()
                .map(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).ok_or("pages phải là số nguyên"))
                .collect::<Result<Vec<_>, _>>()?,
            _ => Vec::new(),
        };
        let exemption = PublicationExemption {
            exemption_id: crate::pystr::strip(&text_of(row.get("exemption_id"))).to_string(),
            canonical_name: canonical,
            sku,
            issue: text_of(scope.get("issue")),
            edition: text_of(scope.get("edition")),
            pages,
            reason: text_of(row.get("reason")),
            approved_by,
            approved_at,
            expires_at,
        };
        if exemption.exemption_id.is_empty() {
            return Err("Publication exemption cần exemption_id".into());
        }
        out.push(exemption);
    }
    Ok(out)
}

/// Đoạn văn bản bị loại trước khi đối chiếu, giữ lại để soát phụ lục.
#[derive(Clone, Debug)]
pub struct ExcludedSpan {
    pub page: i64,
    pub bbox: BBox,
    pub text: String,
    pub verdict: String,
    pub rule: String,
}

#[derive(Clone, Debug)]
pub struct InventoryResult {
    pub mode: String,
    pub products: Vec<FlyerProduct>,
    pub excluded_non_product: i64,
    pub pages_checked: Vec<i64>,
    pub coverage_complete: bool,
    pub has_non_product_allowlist: bool,
    pub attribute_alias_version: String,
    pub candidate_source: String,
    pub excluded_spans: Vec<ExcludedSpan>,
    pub rules_version: String,
}

impl InventoryResult {
    pub fn new(mode: &str, pages_checked: Vec<i64>, attribute_alias_version: &str) -> Self {
        InventoryResult {
            mode: mode.into(),
            products: Vec::new(),
            excluded_non_product: 0,
            pages_checked,
            coverage_complete: false,
            has_non_product_allowlist: false,
            attribute_alias_version: attribute_alias_version.into(),
            candidate_source: "cell".into(),
            excluded_spans: Vec::new(),
            rules_version: String::new(),
        }
    }

    pub fn boilerplate_spans(&self) -> Vec<&ExcludedSpan> {
        self.excluded_spans.iter().filter(|s| s.verdict == "boilerplate").collect()
    }

    pub fn fragment_spans(&self) -> Vec<&ExcludedSpan> {
        self.excluded_spans.iter().filter(|s| s.verdict != "boilerplate").collect()
    }

    pub fn stats(&self) -> Vec<(String, Value)> {
        vec![
            ("product_inventory_mode".into(), Value::from(self.mode.clone())),
            ("flyer_products".into(), Value::from(self.products.len())),
            ("excluded_non_product_zones".into(), Value::from(self.excluded_non_product)),
            ("inventory_pages_checked".into(), Value::from(self.pages_checked.clone())),
            ("inventory_coverage_complete".into(), Value::from(self.coverage_complete)),
            ("has_non_product_allowlist".into(), Value::from(self.has_non_product_allowlist)),
            ("attribute_alias_version".into(), Value::from(self.attribute_alias_version.clone())),
            ("candidate_source".into(), Value::from(self.candidate_source.clone())),
            ("excluded_boilerplate_spans".into(), Value::from(self.boilerplate_spans().len())),
            ("excluded_fragment_spans".into(), Value::from(self.fragment_spans().len())),
            ("non_product_rules_version".into(), Value::from(self.rules_version.clone())),
        ]
    }

    pub fn stats_value(&self) -> Value {
        object(self.stats())
    }
}

fn zone_for<'a>(cell: &FlyerCell, zones: &'a [NonProductZone]) -> Option<&'a NonProductZone> {
    if !cell.slot_id.is_empty() || cell.verified_product_zone || cell.geometry_review {
        return None;
    }
    zones.iter().find(|zone| center_in(&cell.bbox, &zone.bbox))
}

fn write_crop(doc: &ProofDocument, product: &FlyerProduct, target: &Path) -> Result<Option<String>, String> {
    let mut clip = Rect::from_bbox(product.bbox);
    if clip.width() < 1.0 || clip.height() < 1.0 {
        clip = Rect::new(clip.x0 - 2.0, clip.y0 - 2.0, clip.x1 + 2.0, clip.y1 + 2.0);
    }
    clip = clip & page_rect(&doc.odl, product.page)?;
    if clip.is_empty() || clip.width() < 1.0 || clip.height() < 1.0 {
        return Ok(None);
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    render_clip(&doc.odl, product.page, clip, 144.0)?.save(target)?;
    Ok(Some(target.to_string_lossy().into_owned()))
}

fn attributes(raw_text: &str, package_aliases: Option<&[(String, String)]>) -> serde_json::Map<String, Value> {
    extract_product_attributes(raw_text, package_aliases).into_iter().map(|(k, v)| (k.to_string(), v.as_dict())).collect()
}

fn barcode_of(raw_text: &str) -> Option<String> {
    BARCODE_RE.captures(raw_text).ok().flatten().map(|c| c.get(1).unwrap().as_str().to_string())
}

/// Tạo FlyerProduct từ ô; `defect_only` giữ hành vi cũ và không hứa coverage chiều A.
pub fn inventory_products(
    doc: &ProofDocument,
    cells: &mut [FlyerCell],
    mode: &str,
    template_pages: &BTreeMap<i64, TemplatePage>,
    crop_dir: Option<&Path>,
    package_aliases: Option<&[(String, String)]>,
    attribute_alias_version: &str,
) -> Result<InventoryResult, String> {
    let pages: Vec<i64> = doc.pages.iter().map(|p| p.page_no).collect();
    let mut result = InventoryResult::new(mode, pages.clone(), attribute_alias_version);
    if mode == "defect_only" {
        return Ok(result);
    }
    result.has_non_product_allowlist =
        !template_pages.is_empty() && pages.iter().all(|p| template_pages.get(p).is_some_and(TemplatePage::has_non_product_allowlist));
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by(|&a, &b| {
        cells[a].page.cmp(&cells[b].page).then(cmp_f64(cells[a].bbox[1], cells[b].bbox[1])).then(cmp_f64(cells[a].bbox[0], cells[b].bbox[0]))
    });
    let mut counters: BTreeMap<i64, i64> = BTreeMap::new();
    let name = doc.name();
    for index in order {
        let cell = &mut cells[index];
        let zones = template_pages.get(&cell.page).map(|t| t.non_product_zones.as_slice()).unwrap_or_default();
        if let Some(zone) = zone_for(cell, zones) {
            cell.non_product_zone_id = zone.zone_id.clone();
            result.excluded_non_product += 1;
            continue;
        }
        let counter = counters.entry(cell.page).or_default();
        *counter += 1;
        let sequence = *counter;
        let raw_text = cell.texts.iter().map(|p| crate::pystr::strip(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
        let candidates = name_candidates(&cell.texts);
        let product_name = candidates.join(" ");
        let prices = read_prices(&raw_text);
        let mut signals: Vec<String> = Vec::new();
        if !compact_name(&product_name).is_empty() {
            signals.push("name".into());
        }
        if prices.observed() {
            signals.push("price".into());
        }
        if cell.has_image {
            signals.push("image".into());
        }
        let barcode = barcode_of(&raw_text);
        if barcode.is_some() {
            signals.push("barcode".into());
        }
        let verified = cell.verified_product_zone && !cell.needs_review();
        let base = if verified { 0.96 } else if cell.method == "vector" { 0.82 } else { 0.72 };
        let confidence = (base + (signals.len() as i64 - 2).max(0) as f64 * 0.02).min(1.0);
        let mut product = FlyerProduct::new(format!("p{}-c{sequence:03}", cell.page), name.clone(), cell.page, cell.bbox, raw_text.clone());
        product.canonical_name = compact_name(&product_name);
        product.name = product_name;
        product.name_candidates = candidates;
        product.barcode = barcode.unwrap_or_default();
        product.attributes = attributes(&raw_text, package_aliases);
        product.price_ex = prices.price_ex;
        product.price_in = prices.price_in;
        product.unlabeled_prices = prices.unlabeled.clone();
        product.discount_pct = prices.discount_pct;
        product.has_valid_image = cell.has_image;
        product.image_boxes = cell.image_boxes.clone();
        product.slot_id = cell.slot_id.clone();
        product.expected_list_keys = cell.expected_list_keys.clone();
        product.expected_occurrences = cell.expected_occurrences;
        product.verified_product_zone = verified;
        product.product_confidence = confidence;
        product.needs_review = cell.needs_review() || signals.len() < 2;
        product.product_signals = signals;
        product.extractor =
            if verified { format!("{}-cell-inventory-verified", cell.method) } else { format!("{}-cell-inventory-candidate", cell.method) };
        if let Some(root) = crop_dir {
            let filename = format!("page-{:02}-{}.png", cell.page, product.flyer_product_id);
            product.crop_path = write_crop(doc, &product, &root.join(filename))?;
        }
        result.products.push(product);
    }
    result.coverage_complete = result.has_non_product_allowlist
        && pages.iter().all(|page| {
            let Some(template) = template_pages.get(page) else { return false };
            let count = cells.iter().filter(|c| c.page == *page && c.non_product_zone_id.is_empty()).count();
            template.review_notes.is_empty() && count == template.product_cells.len()
        });
    Ok(result)
}

const IMAGE_ATTACH_MAX_GAP: f64 = 30.0;
const IMAGE_CLUSTER_GAP: f64 = 2.0;

fn gap(a: &BBox, b: &BBox) -> f64 {
    let dx = (b[0] - a[2]).max(a[0] - b[2]).max(0.0);
    let dy = (b[1] - a[3]).max(a[1] - b[3]).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn min_gap(b: &BBox, others: &[BBox]) -> f64 {
    others.iter().map(|o| gap(b, o)).fold(f64::INFINITY, f64::min)
}

/// Gom ảnh chồng/chạm nhau thành cụm (ảnh ghép bị PDF cắt thành nhiều mảnh).
fn image_clusters(boxes: &[BBox]) -> Vec<Vec<BBox>> {
    let mut parent: Vec<usize> = (0..boxes.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            if gap(&boxes[i], &boxes[j]) <= IMAGE_CLUSTER_GAP {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut groups: Vec<(usize, Vec<BBox>)> = Vec::new();
    for (index, b) in boxes.iter().enumerate() {
        let root = find(&mut parent, index);
        match groups.iter_mut().find(|(r, _)| *r == root) {
            Some((_, g)) => g.push(*b),
            None => groups.push((root, vec![*b])),
        }
    }
    groups.into_iter().map(|(_, g)| g).collect()
}

fn cluster_bbox(boxes: &[BBox]) -> BBox {
    [
        boxes.iter().map(|b| b[0]).fold(f64::INFINITY, f64::min),
        boxes.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min),
        boxes.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max),
        boxes.iter().map(|b| b[3]).fold(f64::NEG_INFINITY, f64::max),
    ]
}

/// Gom `page.words` theo khối text của PDF.
pub(crate) fn block_units(page: &ProofPage) -> Vec<(BBox, Vec<String>)> {
    let mut blocks: Vec<(i64, Vec<&super::parse::Word>)> = Vec::new();
    for (index, word) in page.words.iter().enumerate() {
        let key = if word.block_no >= 0 { word.block_no } else { -(index as i64 + 1) };
        match blocks.iter_mut().find(|(k, _)| *k == key) {
            Some((_, members)) => members.push(word),
            None => blocks.push((key, vec![word])),
        }
    }
    let page_rect = Rect::from_bbox(page.rect());
    let mut units = Vec::new();
    for (_, mut members) in blocks {
        members.sort_by(|a, b| a.line_no.cmp(&b.line_no).then(a.word_no.cmp(&b.word_no)).then(cmp_f64(a.bbox[0], b.bbox[0])));
        let mut rect = Rect::from_bbox(members[0].bbox);
        for word in &members[1..] {
            rect = rect | Rect::from_bbox(word.bbox);
        }
        rect = rect & page_rect;
        if rect.is_empty() {
            continue;
        }
        let mut lines: Vec<(i64, Vec<&str>)> = Vec::new();
        for word in &members {
            match lines.iter_mut().find(|(l, _)| *l == word.line_no) {
                Some((_, parts)) => parts.push(&word.text),
                None => lines.push((word.line_no, vec![&word.text])),
            }
        }
        units.push((rect.bbox(), lines.into_iter().map(|(_, parts)| parts.join(" ")).collect()));
    }
    units
}

/// Dựng ứng viên chiều tờ rơi → List từ khối text, lọc qua hai tầng luật.
pub fn inventory_from_text_blocks(
    doc: &ProofDocument,
    rules: &NonProductRules,
    crop_dir: Option<&Path>,
    package_aliases: Option<&[(String, String)]>,
    attribute_alias_version: &str,
) -> Result<InventoryResult, String> {
    let pages: Vec<i64> = doc.pages.iter().map(|p| p.page_no).collect();
    let mut result = InventoryResult::new("full", pages, attribute_alias_version);
    result.candidate_source = "text_block".into();
    result.has_non_product_allowlist = true;
    result.coverage_complete = true;
    result.rules_version = rules.version.clone();
    let name = doc.name();
    let crop_target = |root: &Path, page: i64, id: &str| -> PathBuf { root.join(format!("page-{page:02}-{id}.png")) };
    for page in &doc.pages {
        let mut sequence = 0;
        for (bbox, lines) in block_units(page) {
            let raw_text = lines.iter().map(|l| crate::pystr::strip(l)).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
            let (verdict, rule) = rules.classify(&raw_text);
            if verdict != crate::non_product_rules::CANDIDATE {
                result.excluded_spans.push(ExcludedSpan { page: page.page_no, bbox, text: raw_text, verdict: verdict.into(), rule });
                result.excluded_non_product += 1;
                continue;
            }
            sequence += 1;
            let candidates = name_candidates(&lines);
            let joined = candidates.join(" ");
            let product_name = if joined.is_empty() { raw_text.clone() } else { joined };
            let prices = read_prices(&raw_text);
            let mut signals = vec!["name".to_string()];
            if prices.observed() {
                signals.push("price".into());
            }
            let barcode = barcode_of(&raw_text);
            if barcode.is_some() {
                signals.push("barcode".into());
            }
            let has_image = page.image_boxes.iter().any(|b| center_in(b, &bbox));
            if has_image {
                signals.push("image".into());
            }
            let mut product = FlyerProduct::new(format!("p{}-b{sequence:03}", page.page_no), name.clone(), page.page_no, bbox, raw_text.clone());
            product.canonical_name = compact_name(&product_name);
            product.name = product_name;
            product.name_candidates = candidates;
            product.barcode = barcode.unwrap_or_default();
            product.attributes = attributes(&raw_text, package_aliases);
            product.price_ex = prices.price_ex;
            product.price_in = prices.price_in;
            product.unlabeled_prices = prices.unlabeled.clone();
            product.discount_pct = prices.discount_pct;
            product.has_valid_image = has_image;
            product.verified_product_zone = false;
            product.product_confidence = 0.9;
            product.product_signals = signals;
            product.extractor = "text-block-inventory".into();
            if let Some(root) = crop_dir {
                product.crop_path = write_crop(doc, &product, &crop_target(root, page.page_no, &product.flyer_product_id))?;
            }
            result.products.push(product);
        }
        // Ảnh sản phẩm nằm CẠNH tên: gắn cụm ảnh vào khối gần nhất; chỉ cụm mồ côi thành ứng viên.
        let near: Vec<usize> = (0..result.products.len()).filter(|&i| result.products[i].page == page.page_no).collect();
        let mut near_boxes: Vec<BBox> = near.iter().map(|&i| result.products[i].bbox).collect();
        near_boxes.extend(result.excluded_spans.iter().filter(|s| s.page == page.page_no).map(|s| s.bbox));
        for cluster in image_clusters(&page.image_boxes) {
            let anchor = cluster_bbox(&cluster);
            let mut owner = None;
            let mut best_gap = IMAGE_ATTACH_MAX_GAP;
            for &i in &near {
                let g = gap(&anchor, &result.products[i].bbox);
                if g <= best_gap {
                    owner = Some(i);
                    best_gap = g;
                }
            }
            if let Some(i) = owner {
                let product = &mut result.products[i];
                product.has_valid_image = true;
                product.image_boxes.extend(cluster.iter().copied());
                if !product.product_signals.iter().any(|s| s == "image") {
                    product.product_signals.push("image".into());
                }
                continue;
            }
            if near_boxes.iter().any(|b| center_in(&anchor, b)) {
                continue;
            }
            if min_gap(&anchor, &near_boxes) <= IMAGE_ATTACH_MAX_GAP {
                continue;
            }
            sequence += 1;
            let mut product = FlyerProduct::new(format!("p{}-b{sequence:03}", page.page_no), name.clone(), page.page_no, anchor, String::new());
            product.has_valid_image = true;
            product.image_boxes = cluster.clone();
            product.product_signals = vec!["image".into()];
            product.product_confidence = 0.5;
            product.extractor = "text-block-inventory-image".into();
            product.needs_review = true;
            if let Some(root) = crop_dir {
                product.crop_path = write_crop(doc, &product, &crop_target(root, page.page_no, &product.flyer_product_id))?;
            }
            result.products.push(product);
        }
    }
    Ok(result)
}
