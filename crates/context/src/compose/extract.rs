//! Native text-source processing. Source observations never imply rendered-page behavior.
use super::{
    required, source_http,
    state::{self, Result},
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub fn text_source(source: &Value) -> Result<Value> {
    let mut pages = Vec::new();
    let hash;
    match required(source, "kind")? {
        "url" => {
            let raw = source_http::fetch(required(source, "url")?)?;
            hash = state::hash(&raw);
            let html = scraper::Html::parse_document(&String::from_utf8_lossy(&raw));
            let text = html
                .tree
                .nodes()
                .filter_map(|node| {
                    let value = node.value().as_text()?;
                    if node.ancestors().any(|a| {
                        a.value()
                            .as_element()
                            .is_some_and(|e| matches!(e.name(), "script" | "style"))
                    }) {
                        None
                    } else {
                        Some(value.text.to_string())
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            pages.push(json!({"page":1,"text":text,"spans":[],"geometry":null,"observation":"source-html; no computed styles or interaction claims"}));
        }
        "structured" => {
            let data = state::read(std::path::Path::new(required(source, "path")?))?;
            let supplied = data["pages"]
                .as_array()
                .ok_or("Structured source needs pages")?;
            if supplied.len() > 1000 {
                return Err("Structured source exceeds 1000 pages".into());
            }
            let mut numbers = BTreeSet::new();
            for (index, page) in supplied.iter().enumerate() {
                if !page.is_object() {
                    return Err("Structured pages must be objects".into());
                }
                let number = page.get("page").cloned().unwrap_or(json!(index + 1));
                if number.as_u64().is_none_or(|n| n == 0)
                    || !numbers.insert(number.as_u64().unwrap())
                {
                    return Err("Structured page numbers must be positive and unique".into());
                }
                let empty_text = json!("");
                let text = page.get("text").unwrap_or(&empty_text);
                if !text.is_string() {
                    return Err("Structured pages need string text".into());
                }
                let empty = json!([]);
                let spans = page.get("spans").unwrap_or(&empty);
                let mut ids = BTreeSet::new();
                for span in spans
                    .as_array()
                    .ok_or("Structured spans must be an array")?
                {
                    let id = required(span, "id")?;
                    if !ids.insert(id) || !span["text"].is_string() {
                        return Err("Structured spans need unique IDs and string text".into());
                    }
                    if !span["bbox"].is_null() {
                        let bbox = span["bbox"].as_array().ok_or("Invalid span bbox")?;
                        if bbox.len() != 4
                            || bbox.iter().any(|v| {
                                v.as_f64()
                                    .is_none_or(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
                            })
                            || bbox[0].as_f64() > bbox[2].as_f64()
                            || bbox[1].as_f64() > bbox[3].as_f64()
                        {
                            return Err(
                                "Structured span bbox must be ordered normalized coordinates"
                                    .into(),
                            );
                        }
                    }
                }
                pages.push(json!({"page":number,"text":text.as_str().unwrap_or(""),"spans":spans,"geometry":page["geometry"],"observation":"supplied-structured-input"}));
            }
            hash = required(source, "contentHash")?.to_owned();
        }
        _ => return Err("Unsupported text source".into()),
    }
    if pages.is_empty() {
        return Err("Source contains no supported pages".into());
    }
    Ok(
        json!({"schemaVersion":1,"extractor":"compose-native/1","dependencies":{},"sourceHash":hash,
        "triage":triage(&pages),"pages":pages,
        "palette":{"seeds":[],"accentSeed":{"abstained":true,"reason":"No supported chromatic accent in sampled source pixels"},
        "sampledPixels":0,"retainedPixels":0,"discardedPixels":0,"preprocessing":"thumbnail-160/rgb-histogram-16/v1","accentOrigin":"unassigned; any fallback is a product choice"}}),
    )
}

/// Delegates to the faithful ports of `extract/triage.py`, `extract/glossary.py`,
/// and `extract/lineage.py` (`triage.rs`, `glossary.rs`, `lineage.rs`), which
/// this function previously duplicated as a smaller, approximate inline
/// version (no strong/weak term weighting, no `MIN_COUNT` recurrence floor,
/// no OCR-fragment filtering, and `lineage` always reported "unassessed").
/// `routeApplied` stays `false`: this never changes a source's declared route
/// in `sources.tsv`, only reports what the scorer would guess.
fn triage(pages: &[Value]) -> Value {
    let texts: Vec<&str> = pages.iter().map(|p| p["text"].as_str().unwrap_or("")).collect();
    let verdict = super::triage::text_verdict(&texts);
    let route = super::triage::route_of(&texts);
    let terms = super::glossary::ranked_terms(&texts);
    let slots = super::glossary::candidates_by_slot(&terms);
    let joined = texts.join("\n");
    let lineage_ranked = super::lineage::detect(&joined);
    json!({
        "textAvailability": verdict.availability,
        "ocrCorrectness": verdict.ocr_correctness,
        "suspicion": verdict.suspicion,
        "routeOpinion": route.route_scored,
        "routeApplied": false,
        "routeCounts": {"identity": route.identity_score, "guidance": route.guidance_score},
        "glossary": terms.iter().take(30).map(|t| json!({
            "term": t.term, "count": t.count, "firstPage": t.first_page, "pages": t.pages,
            "qualification": "candidate",
        })).collect::<Vec<_>>(),
        "vernacularCandidates": slots.iter().map(|(slot, hits)| json!({
            "slot": slot,
            "candidates": hits.iter().map(|t| json!({"term": t.term, "count": t.count})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "lineage": lineage_ranked.iter().filter(|r| r.score > 0.0).take(3).map(|r| json!({
            "id": r.id, "tier": r.tier, "label": r.label,
            "score": r.score, "confidence": r.confidence, "matched": r.matched,
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn triage_retains_route_and_suspicion_without_claiming_approval() {
        let text = format!(
            "Visual Identity\nclear space wordmark {}\nVisual Identity again.\nVisual Identity once more.",
            "word ".repeat(60)
        );
        let report = triage(&[json!({"text":text})]);
        assert_eq!(report["routeOpinion"], "identity");
        assert_eq!(report["routeApplied"], false);
        assert_eq!(report["textAvailability"], "text-available");
        let suspicion = report["suspicion"][0].as_str().expect("one suspicion flag");
        assert!(suspicion.contains("\"word\""), "{suspicion}");
        assert_eq!(report["glossary"][0]["term"], "Visual Identity");
        assert_eq!(report["glossary"][0]["count"], 3);
    }

    #[test]
    fn a_source_with_no_lineage_vocabulary_reports_no_traditions() {
        let report = triage(&[json!({"text": "word ".repeat(60)})]);
        assert_eq!(report["lineage"], json!([]));
    }

    #[test]
    fn a_source_dense_in_a_traditions_vocabulary_names_it_in_lineage() {
        let text = "helvetica akzidenz grotesk grid system flush left ragged right univers typographic grid sans serif ".repeat(3);
        let report = triage(&[json!({"text": text})]);
        assert_eq!(report["lineage"][0]["id"], "swiss-international-typographic");
    }
}
