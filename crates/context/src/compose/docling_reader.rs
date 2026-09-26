//! Reader for the `DoclingDocument` JSON schema that `extract/out/docling/<slug>/*.json`
//! holds for the 22 already-ingested manuals, ported from `docling_spans()` in
//! `catalog_db/ingest.py`.
//!
//! This is a **reader**, not a re-extractor: those 22 manuals were extracted by
//! the Python Docling pipeline once, and their spans/evidence/claims/proposals
//! are keyed to the exact span shape that extraction produced. New sources
//! never produce a Docling JSON file again -- they go through
//! `xberg_extract.rs` instead -- but re-running import on an old source must
//! reproduce the same spans byte-for-byte, or 23,948 spans' worth of evidence
//! silently moves out from under itself.
//!
//! Every span, Docling-derived or not, shares one shape: `{page_no,
//! source_ref, kind, bbox, content, data, ordinal}`. `kind` is one of `text |
//! heading | caption | picture | table | ocr` (schema-enforced in
//! `catalog_db/schema.sql`).

use serde_json::{json, Map, Value};
use std::collections::HashSet;

/// Normalize a Docling `prov.bbox` to `[x0, y0, x1, y1]` in top-left-origin,
/// 0..1 page-fraction coordinates, clamped and rounded to 6 decimals.
/// Docling's own bbox can be bottom-left-origin (`coord_origin:
/// "BOTTOMLEFT"`), which flips `t`/`b` relative to the page height before
/// normalizing.
fn bbox(prov: &Value, width: f64, height: f64) -> Option<Vec<f64>> {
    let b = prov.get("bbox")?;
    let get = |k: &str| b.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (left, mut t, r, mut bottom) = (get("l"), get("t"), get("r"), get("b"));
    if b.get("coord_origin").and_then(Value::as_str).unwrap_or("").to_uppercase().starts_with("BOTTOM") {
        (t, bottom) = (height - t, height - bottom);
    }
    let clamp01 = |x: f64| x.max(0.0).min(1.0);
    let round6 = |x: f64| (x * 1_000_000.0).round() / 1_000_000.0;
    Some(vec![
        round6(clamp01(left / width)),
        round6(clamp01(t.min(bottom) / height)),
        round6(clamp01(r / width)),
        round6(clamp01(t.max(bottom) / height)),
    ])
}

/// One entry in the depth-first walk: the item's own `$ref` string, and the
/// item `Value` itself.
struct Walked<'a> {
    reference: String,
    item: &'a Value,
}

/// Ported field-for-field from `docling_spans(doc, namespace, offset)`.
/// Returns spans as `Value` objects (this codebase's existing convention for
/// compose documents, e.g. `compose/extract.rs`), in the same order Python
/// produces them, ready for `catalog_db`-equivalent ingest.
pub fn docling_spans(doc: &Value, namespace: &str, offset: i64) -> Result<Vec<Value>, String> {
    let mut index: std::collections::HashMap<String, &Value> = std::collections::HashMap::new();
    for key in ["texts", "pictures", "tables", "groups"] {
        if let Some(items) = doc.get(key).and_then(Value::as_array) {
            for (i, item) in items.iter().enumerate() {
                let reference = item.get("self_ref").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("#/{key}/{i}"));
                index.insert(reference, item);
            }
        }
    }

    let mut ordered: Vec<Walked> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();

    fn walk<'a>(
        item: &'a Value,
        index: &std::collections::HashMap<String, &'a Value>,
        visited: &mut HashSet<String>,
        ordered: &mut Vec<Walked<'a>>,
    ) {
        let mut node = item;
        if let Some(reference) = item.get("$ref").and_then(Value::as_str) {
            if visited.contains(reference) {
                return;
            }
            visited.insert(reference.to_string());
            let Some(resolved) = index.get(reference) else { return };
            node = resolved;
            if reference.starts_with("#/texts/") || reference.starts_with("#/pictures/") || reference.starts_with("#/tables/") {
                ordered.push(Walked { reference: reference.to_string(), item: node });
            }
        }
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for child in children {
                walk(child, index, visited, ordered);
            }
        }
    }

    let body = doc.get("body").cloned().unwrap_or(Value::Null);
    walk(&body, &index, &mut visited, &mut ordered);
    // Order matches Python's dict-insertion order: texts, then pictures, then
    // tables, then groups, each in list order.
    let mut leftover_refs: Vec<String> = Vec::new();
    for key in ["texts", "pictures", "tables", "groups"] {
        if let Some(items) = doc.get(key).and_then(Value::as_array) {
            for (i, item) in items.iter().enumerate() {
                let reference = item.get("self_ref").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("#/{key}/{i}"));
                leftover_refs.push(reference);
            }
        }
    }
    let leftover_synthetics: Vec<Value> = leftover_refs.iter().map(|r| json!({"$ref": r})).collect();
    for synthetic in &leftover_synthetics {
        walk(synthetic, &index, &mut visited, &mut ordered);
    }

    let mut spans = Vec::new();
    for (ordinal, walked) in ordered.iter().enumerate() {
        let reference = &walked.reference;
        let item = walked.item;
        let label = item.get("label").and_then(Value::as_str).unwrap_or("text");
        let kind = if reference.starts_with("#/pictures/") {
            "picture"
        } else if reference.starts_with("#/tables/") {
            "table"
        } else if label == "title" || label == "section_header" {
            "heading"
        } else if label == "caption" {
            "caption"
        } else {
            "text"
        };
        let mut content = item.get("text").and_then(Value::as_str).unwrap_or("").to_string();
        if kind == "picture" {
            content = item
                .get("captions")
                .and_then(Value::as_array)
                .map(|caps| {
                    caps.iter()
                        .filter_map(|c| c.get("$ref").and_then(Value::as_str))
                        .filter_map(|r| index.get(r))
                        .map(|t| t.get("text").and_then(Value::as_str).unwrap_or(""))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
        }
        if kind == "table" {
            let cells = item.get("data").and_then(|d| d.get("table_cells")).and_then(Value::as_array).cloned().unwrap_or_default();
            content = cells
                .iter()
                .map(|c| {
                    let row = c.get("start_row_offset_idx").and_then(Value::as_i64).unwrap_or(0);
                    let col = c.get("start_col_offset_idx").and_then(Value::as_i64).unwrap_or(0);
                    let text = c.get("text").and_then(Value::as_str).unwrap_or("");
                    format!("{row},{col}: {text}")
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        let Some(prov_list) = item.get("prov").and_then(Value::as_array) else { continue };
        for (i, prov) in prov_list.iter().enumerate() {
            let Some(page) = prov.get("page_no").and_then(Value::as_i64) else {
                return Err(format!("{namespace}: span with no page_no"));
            };
            let size = doc.get("pages").and_then(|p| p.get(page.to_string())).and_then(|p| p.get("size")).cloned().unwrap_or(json!({}));
            let w = size.get("width").and_then(Value::as_f64).unwrap_or(1.0);
            let h = size.get("height").and_then(Value::as_f64).unwrap_or(1.0);
            let span_content = if matches!(kind, "text" | "heading" | "caption") {
                if let Some(span_range) = prov.get("charspan").and_then(Value::as_array) {
                    let start = span_range.first().and_then(Value::as_u64).unwrap_or(0) as usize;
                    let end = span_range.get(1).and_then(Value::as_u64).unwrap_or(0) as usize;
                    content.chars().skip(start).take(end.saturating_sub(start)).collect::<String>()
                } else {
                    content.clone()
                }
            } else {
                content.clone()
            };
            let mut data = if let Value::Object(m) = item.clone() { m } else { Map::new() };
            data.insert("chunk".into(), json!(namespace));
            data.insert("label".into(), json!(label));
            spans.push(json!({
                "page_no": page + offset,
                "source_ref": format!("{namespace}:{reference}:{i}"),
                "kind": kind,
                "bbox": bbox(prov, w, h),
                "content": span_content,
                "data": Value::Object(data),
                "ordinal": ordinal,
            }));
        }
    }
    Ok(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fixture(slug: &str, file: &str) -> Option<Value> {
        let path = Path::new("/home/svnbjrn/dev/design/compose/extract/out/docling").join(slug).join(file);
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    #[test]
    fn reads_a_real_docling_document_and_produces_page_addressable_spans() {
        let Some(doc) = fixture("bell-system", "Graphic Standards Manual 1970-03_text.json") else {
            eprintln!("skipping: fixture not present on this machine");
            return;
        };
        assert_eq!(doc["schema_name"], "DoclingDocument");
        let spans = docling_spans(&doc, "bell-system.json", 0).unwrap();
        assert!(!spans.is_empty());
        // Every span must be page-addressable and carry one of the five kinds
        // the schema enforces.
        for span in &spans {
            assert!(span["page_no"].as_i64().unwrap() >= 1);
            let kind = span["kind"].as_str().unwrap();
            assert!(["text", "heading", "caption", "picture", "table"].contains(&kind), "{kind}");
        }
        // Picture count must match the source document's own picture list --
        // one prov entry per picture in this fixture (pictures here are all
        // single-page).
        let picture_count = doc["pictures"].as_array().unwrap().len();
        let picture_spans = spans.iter().filter(|s| s["kind"] == "picture").count();
        assert_eq!(picture_spans, picture_count);
    }

    #[test]
    fn a_picture_span_bbox_is_normalized_to_0_1_top_left_origin() {
        let Some(doc) = fixture("bell-system", "Graphic Standards Manual 1970-03_text.json") else {
            eprintln!("skipping: fixture not present on this machine");
            return;
        };
        let spans = docling_spans(&doc, "bell-system.json", 0).unwrap();
        let picture = spans.iter().find(|s| s["kind"] == "picture").expect("at least one picture span");
        let bbox = picture["bbox"].as_array().expect("bbox present");
        assert_eq!(bbox.len(), 4);
        for v in bbox {
            let v = v.as_f64().unwrap();
            assert!((0.0..=1.0).contains(&v), "{v} out of range");
        }
        // Top-left origin: y0 <= y1 regardless of the source's own coord_origin.
        assert!(bbox[1].as_f64().unwrap() <= bbox[3].as_f64().unwrap());
    }

    #[test]
    fn a_text_spans_content_is_sliced_by_its_charspan() {
        let Some(doc) = fixture("bell-system", "Graphic Standards Manual 1970-03_text.json") else {
            eprintln!("skipping: fixture not present on this machine");
            return;
        };
        let spans = docling_spans(&doc, "bell-system.json", 0).unwrap();
        // texts[5] in the fixture is the single character "E" with
        // charspan [0, 1] -- content must come out exactly "E", not the
        // parent picture's full caption text.
        let e = spans.iter().find(|s| s["source_ref"].as_str().unwrap().contains("#/texts/5:")).expect("texts/5 span present");
        assert_eq!(e["content"], "E");
    }

    #[test]
    fn a_page_offset_shifts_every_span() {
        let Some(doc) = fixture("bell-system", "Graphic Standards Manual 1970-03_text.json") else {
            eprintln!("skipping: fixture not present on this machine");
            return;
        };
        let unshifted = docling_spans(&doc, "ns", 0).unwrap();
        let shifted = docling_spans(&doc, "ns", 10).unwrap();
        for (a, b) in unshifted.iter().zip(shifted.iter()) {
            assert_eq!(a["page_no"].as_i64().unwrap() + 10, b["page_no"].as_i64().unwrap());
        }
    }

    #[test]
    fn bbox_flips_a_bottom_left_origin_to_top_left() {
        let prov = json!({"page_no": 1, "bbox": {"l": 10.0, "t": 90.0, "r": 20.0, "b": 80.0, "coord_origin": "BOTTOMLEFT"}});
        let result = bbox(&prov, 100.0, 100.0).unwrap();
        // page height 100: BOTTOMLEFT t=90 -> top-left t'=100-90=10;
        // b=80 -> b'=100-80=20. min/max keeps y0=0.10, y1=0.20.
        assert_eq!(result, vec![0.1, 0.1, 0.2, 0.2]);
    }

    #[test]
    fn bbox_leaves_a_top_left_origin_unchanged() {
        let prov = json!({"page_no": 1, "bbox": {"l": 10.0, "t": 10.0, "r": 20.0, "b": 20.0, "coord_origin": "TOPLEFT"}});
        let result = bbox(&prov, 100.0, 100.0).unwrap();
        assert_eq!(result, vec![0.1, 0.1, 0.2, 0.2]);
    }

    #[test]
    fn bbox_is_none_when_prov_has_no_bbox() {
        let prov = json!({"page_no": 1});
        assert!(bbox(&prov, 100.0, 100.0).is_none());
    }
}
