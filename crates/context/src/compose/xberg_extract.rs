//! Extraction backend for **new** sources (anything with no
//! `extract/out/docling/<slug>/*.json` on disk -- see `docling_reader.rs` for
//! the reader that covers the 22 already-ingested manuals instead).
//!
//! Two separate calls against the same PDF, not one: `xberg::extract()` for
//! text content, and a direct `ParsedDocument` + `LayoutEngine` call for
//! picture-region boxes. They're separate because `extract()`'s public API
//! does not expose `LayoutDetection` boxes at all -- verified in the
//! installed crate source: an `ElementType::Image` built from `doc.images`
//! always gets `coordinates: None`
//! (`xberg::extraction::transform::mod::process_flat_result_into_elements`),
//! and the one place a `LayoutDetection` becomes a positioned type
//! (`pixel_detection_to_layout_hints_pdf_space`) is `pub(crate)`, feeding
//! `apply_layout_overrides` for markdown reading order only. The
//! `ParsedDocument`/`LayoutEngine` route is the actual public path to real
//! detected boxes, and needs none of `extract()`'s DPI/`security_limits`
//! tuning -- that tuning worked around `extract()`'s own internal soft-fail,
//! which does not exist on this lower-level path.

use serde_json::{json, Value};
use std::sync::Arc;
use xberg::core::config::{OutputFormat, PdfBackend, PdfConfig};
use xberg::layout::{LayoutClass, LayoutEngine, LayoutEngineConfig};
use xberg::{extract, ExtractInput, ExtractionConfig};

/// Text content for a new source, as `{page_no, source_ref, kind, bbox: null,
/// content, data, ordinal}` spans -- matching `docling_reader::docling_spans`'s
/// shape so the rest of the pipeline (triage/glossary/lineage/ingest) never
/// needs to know which extractor produced a span.
///
/// Runs `xberg::extract()` through a minimal current-thread runtime: this
/// crate is otherwise synchronous, and `extract()` is the only async call in
/// it, so a full multi-threaded runtime would be pure overhead.
pub fn extract_text_spans(path: &str, namespace: &str) -> Result<Vec<Value>, String> {
    let config = ExtractionConfig {
        use_cache: false,
        output_format: OutputFormat::Plain,
        images: Some(Default::default()),
        pdf_options: Some(PdfConfig { backend: PdfBackend::Native, ..Default::default() }),
        ..Default::default()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("{namespace}: failed to start extraction runtime: {e}"))?;
    let output = runtime
        .block_on(extract(ExtractInput::from_uri(path), &config))
        .map_err(|e| format!("{namespace}: xberg extraction failed: {e}"))?;
    let doc = output.results.into_iter().next().ok_or_else(|| format!("{namespace}: extract() returned no result"))?;
    if !doc.processing_warnings.is_empty() {
        // Loud on purpose: a silent soft-fail here is exactly what made the
        // original layout-detection spike read as "the crate doesn't work"
        // when it was one unchecked field away from a plain explanation.
        return Err(format!(
            "{namespace}: extraction reported {} processing warning(s): {:?}",
            doc.processing_warnings.len(),
            doc.processing_warnings
        ));
    }

    let mut spans = Vec::new();
    let mut ordinal = 0usize;
    if let Some(pages) = &doc.pages {
        for page in pages {
            let page_no = page.page_number;
            if !page.content.trim().is_empty() {
                spans.push(json!({
                    "page_no": page_no,
                    "source_ref": format!("{namespace}:xberg:text:{page_no}"),
                    "kind": "text",
                    "bbox": Value::Null,
                    "content": page.content,
                    "data": {"source": "xberg"},
                    "ordinal": ordinal,
                }));
                ordinal += 1;
            }
        }
    } else if !doc.content.trim().is_empty() {
        // No per-page split available (non-paginated input): one span on
        // page 1, matching how the Python fallback treats a plain-text
        // source (`extract/glossary.py`'s own `pages_text` does the same).
        spans.push(json!({
            "page_no": 1,
            "source_ref": format!("{namespace}:xberg:text:1"),
            "kind": "text",
            "bbox": Value::Null,
            "content": doc.content,
            "data": {"source": "xberg"},
            "ordinal": 0,
        }));
    }
    Ok(spans)
}

/// A picture-class detection, already normalized to the page-fraction
/// convention `docling_reader::bbox` uses (`[x0, y0, x1, y1]`, 0..1,
/// top-left origin) -- pure, model-call-free, and unit-tested on its own so
/// the (network- and GPU/CPU-time-heavy) model call stays a thin, untested
/// integration point.
pub fn normalize_picture_bboxes(page_width: f32, page_height: f32, detections: &[xberg::layout::LayoutDetection]) -> Vec<Value> {
    detections
        .iter()
        .filter(|d| matches!(d.class_name, LayoutClass::Picture | LayoutClass::Chart))
        .map(|d| {
            // Divide in f64 throughout: dividing in f32 first and widening
            // the result afterward preserves f32 rounding noise (0.1f32 ->
            // 0.10000000149011612f64), which is real precision loss with no
            // purpose here, not a property of the detection itself.
            let (w, h) = (page_width as f64, page_height as f64);
            let clamp01 = |x: f64| x.max(0.0).min(1.0);
            json!({
                "bbox": [
                    clamp01(d.bbox.x1 as f64 / w),
                    clamp01(d.bbox.y1 as f64 / h),
                    clamp01(d.bbox.x2 as f64 / w),
                    clamp01(d.bbox.y2 as f64 / h),
                ],
                "confidence": d.confidence,
                "layoutClass": d.class_name.as_str(),
            })
        })
        .collect()
}

/// Picture-region spans for a new source's rendered pages.
///
/// Downloads and caches the RT-DETR layout model on first use (from
/// `hf-hub`, network required) -- not something a unit test should pay for
/// on every run, so this function itself is exercised by the Phase 3
/// verification pass (`impeccable import --dry-run` against a real survey
/// book) rather than by `cargo test`; `normalize_picture_bboxes` above
/// carries the unit-tested logic.
pub fn detect_picture_spans(pdf_bytes: &[u8], namespace: &str, dpi: u32) -> Result<Vec<Value>, String> {
    let parsed = xberg::engine::parsed::ParsedDocument::from_bytes(Arc::from(pdf_bytes))
        .map_err(|e| format!("{namespace}: could not parse PDF for rendering: {e}"))?;
    let pages = parsed.rendered_pages(dpi).map_err(|e| format!("{namespace}: could not render pages: {e}"))?;
    let mut engine = LayoutEngine::from_config(LayoutEngineConfig::default())
        .map_err(|e| format!("{namespace}: could not load layout model: {e}"))?;

    let mut spans = Vec::new();
    for page in pages {
        let image = image::load_from_memory(&page.png_bytes)
            .map_err(|e| format!("{namespace}: page {} PNG decode failed: {e}", page.page_number))?
            .to_rgb8();
        let detection = engine
            .detect(&image)
            .map_err(|e| format!("{namespace}: layout detection failed on page {}: {e}", page.page_number))?;
        for (i, picture) in normalize_picture_bboxes(detection.page_width as f32, detection.page_height as f32, &detection.detections).into_iter().enumerate() {
            spans.push(json!({
                "page_no": page.page_number,
                "source_ref": format!("{namespace}:xberg:picture:{}:{i}", page.page_number),
                "kind": "picture",
                "bbox": picture["bbox"],
                "content": "",
                "data": {"source": "xberg", "confidence": picture["confidence"], "layoutClass": picture["layoutClass"]},
                "ordinal": spans.len(),
            }));
        }
    }
    Ok(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xberg::layout::BBox;

    fn detection(class: LayoutClass, bbox: BBox, confidence: f32) -> xberg::layout::LayoutDetection {
        xberg::layout::LayoutDetection { class_name: class, confidence, bbox }
    }

    #[test]
    fn picture_and_chart_detections_survive_the_filter_others_do_not() {
        let detections = vec![
            detection(LayoutClass::Picture, BBox { x1: 10.0, y1: 20.0, x2: 110.0, y2: 220.0 }, 0.9),
            detection(LayoutClass::Chart, BBox { x1: 0.0, y1: 0.0, x2: 50.0, y2: 50.0 }, 0.8),
            detection(LayoutClass::Text, BBox { x1: 0.0, y1: 0.0, x2: 50.0, y2: 50.0 }, 0.95),
            detection(LayoutClass::Table, BBox { x1: 0.0, y1: 0.0, x2: 50.0, y2: 50.0 }, 0.7),
        ];
        let result = normalize_picture_bboxes(1000.0, 2000.0, &detections);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0]["layoutClass"], "picture");
        assert_eq!(result[1]["layoutClass"], "chart");
    }

    #[test]
    fn a_picture_bbox_is_normalized_to_0_1_page_fractions() {
        let detections = vec![detection(LayoutClass::Picture, BBox { x1: 100.0, y1: 200.0, x2: 300.0, y2: 800.0 }, 0.9)];
        let result = normalize_picture_bboxes(1000.0, 2000.0, &detections);
        assert_eq!(result[0]["bbox"], json!([0.1, 0.1, 0.3, 0.4]));
    }

    #[test]
    fn an_out_of_frame_bbox_clamps_into_0_1() {
        let detections = vec![detection(LayoutClass::Picture, BBox { x1: -10.0, y1: -10.0, x2: 1100.0, y2: 2200.0 }, 0.5)];
        let result = normalize_picture_bboxes(1000.0, 2000.0, &detections);
        assert_eq!(result[0]["bbox"], json!([0.0, 0.0, 1.0, 1.0]));
    }

    #[test]
    fn confidence_and_class_travel_with_the_normalized_box() {
        let detections = vec![detection(LayoutClass::Picture, BBox { x1: 0.0, y1: 0.0, x2: 10.0, y2: 10.0 }, 0.734)];
        let result = normalize_picture_bboxes(100.0, 100.0, &detections);
        // Confidence comes from the model as f32; serializing it through JSON
        // widens to f64, which does not reproduce an f64 literal exactly.
        let confidence = result[0]["confidence"].as_f64().unwrap();
        assert!((confidence - 0.734).abs() < 1e-6, "{confidence}");
        assert_eq!(result[0]["layoutClass"], "picture");
    }

    #[test]
    fn no_qualifying_detections_yields_an_empty_list() {
        let detections = vec![detection(LayoutClass::Text, BBox { x1: 0.0, y1: 0.0, x2: 10.0, y2: 10.0 }, 0.9)];
        assert!(normalize_picture_bboxes(100.0, 100.0, &detections).is_empty());
    }
}
