//! Source triage: an advisory preflight, ported from `extract/triage.py` in the
//! design workspace. This module covers only the pure text-scoring half --
//! `text_verdict` and `route_of` -- which take already-extracted page text and
//! need no subprocess, no PDF library, and no network. The render-plan and
//! whole-source orchestration (which need a PDF backend) land with the
//! xberg-backed extraction lane.
//!
//! Two things this deliberately refuses to do, ported unchanged from the
//! Python docstring because the reasoning still applies:
//!
//! It does not assess OCR. Availability -- how much text a document carries --
//! and correctness -- whether that text says what the page says -- are
//! different questions, and only the first is measurable without reading the
//! pages. `ocr_correctness` is therefore always `"unassessed"`.
//!
//! It does not claim `mixed`. A score that cannot separate "the source does
//! both" from "the scorer could not tell" says `undetermined`, never `mixed`.

use serde::Serialize;
use std::collections::HashMap;

/// A page carrying fewer characters than this gives the text lane nothing: a
/// plate, a divider, or a failed scan. Not a statement about the text that
/// *is* there -- a 39-character caption is entirely valid.
pub const PAGE_TEXT_FLOOR: usize = 200;
const TEXT_AVAILABLE: f64 = 0.60;
const TEXT_SPARSE: f64 = 0.25;

const MIN_SUSPICION_CHARS: usize = 200;
const REPETITION_CEILING: f64 = 0.30;
const REPLACEMENT_CEILING: f64 = 0.02;

const STRONG: f64 = 1.0;
const WEAK: f64 = 0.3;
const ROUTE_MARGIN: f64 = 0.25;

/// A source that *issues* an identity: it specifies marks, spacing, and misuse.
const IDENTITY_STRONG: &[&str] = &[
    "clear space", "clearspace", "minimum size", "reproduction art", "logotype",
    "incorrect usage", "improper use", "misuse", "co-branding", "wordmark",
    "lockup", "trademark", "stationery", "letterhead", "business card",
    "signage", "livery", "insignia", "visual identity", "graphic standards",
    "standards manual", "brand architecture", "identity program", "identifier",
];
const IDENTITY_WEAK: &[&str] = &[
    "logo", "mark", "brand", "identity", "approved", "specification",
    "typeface", "pantone", "signature", "template",
];
/// A source that *teaches* a tradition: it argues, exemplifies, and cites.
const GUIDANCE_STRONG: &[&str] = &[
    "principle", "best practice", "rule of thumb", "case study", "exercise",
    "workshop", "further reading", "bibliography", "acknowledgements",
    "introduction to", "how to", "checklist", "chapter", "lesson",
    "technique", "theory", "history of", "foreword", "preface",
];
const GUIDANCE_WEAK: &[&str] = &[
    "should", "avoid", "consider", "example", "practice", "method",
    "approach", "learn", "reader", "author",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextVerdict {
    pub availability: &'static str,
    pub ocr_correctness: &'static str,
    pub pages: usize,
    pub full_pages: usize,
    pub sparse_pages: usize,
    pub blank_pages: usize,
    pub full_ratio: f64,
    pub chars_per_page: usize,
    pub suspicion: Vec<String>,
    pub suspicion_note: &'static str,
}

/// Flags a reader should look at. Never a verdict, never an exclusion.
fn suspicion(pages: &[&str]) -> Vec<String> {
    let joined: String = pages.concat();
    let mut flags = Vec::new();
    if joined.chars().count() < MIN_SUSPICION_CHARS {
        return flags;
    }
    let lower = joined.to_lowercase();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut total_tokens = 0usize;
    let mut start: Option<usize> = None;
    let bytes_len = lower.len();
    let is_word_char = |c: char| c.is_alphabetic() && !c.is_numeric();
    let char_indices: Vec<(usize, char)> = lower.char_indices().collect();
    for (i, &(byte_idx, ch)) in char_indices.iter().enumerate() {
        if is_word_char(ch) {
            if start.is_none() {
                start = Some(byte_idx);
            }
        } else if let Some(s) = start.take() {
            let end = byte_idx;
            push_token(&lower, s, end, &mut counts, &mut total_tokens);
        }
        if i == char_indices.len() - 1 {
            if let Some(s) = start.take() {
                push_token(&lower, s, bytes_len, &mut counts, &mut total_tokens);
            }
        }
    }
    if total_tokens > 0 {
        if let Some((&token, &count)) = counts.iter().max_by_key(|&(_, &c)| c) {
            let share = count as f64 / total_tokens as f64;
            if share > REPETITION_CEILING {
                flags.push(format!(
                    "one token is {:.0}% of the text ({token:?})",
                    share * 100.0
                ));
            }
        }
    }
    let replacements = joined.matches('\u{FFFD}').count() + joined.matches('\u{0}').count();
    let char_count = joined.chars().count();
    if char_count > 0 && replacements as f64 / char_count as f64 > REPLACEMENT_CEILING {
        flags.push(format!(
            "{replacements} replacement characters in {char_count} characters"
        ));
    }
    flags
}

fn push_token<'a>(
    s: &'a str,
    start: usize,
    end: usize,
    counts: &mut HashMap<&'a str, usize>,
    total: &mut usize,
) {
    let token = &s[start..end];
    if token.chars().count() >= 2 {
        *counts.entry(token).or_insert(0) += 1;
        *total += 1;
    }
}

/// How much text the document carries. Not whether that text is right.
pub fn text_verdict(pages: &[&str]) -> TextVerdict {
    let total = pages.len().max(1);
    let full: Vec<&&str> = pages.iter().filter(|p| p.trim().chars().count() >= PAGE_TEXT_FLOOR).collect();
    let blank: Vec<&&str> = pages.iter().filter(|p| p.trim().is_empty()).collect();
    let ratio = full.len() as f64 / total as f64;
    let availability = if ratio >= TEXT_AVAILABLE {
        "text-available"
    } else if ratio >= TEXT_SPARSE {
        "text-sparse"
    } else {
        "image-only"
    };
    let chars_per_page = pages.iter().map(|p| p.chars().count()).sum::<usize>() / total;
    TextVerdict {
        availability,
        ocr_correctness: "unassessed",
        pages: pages.len(),
        full_pages: full.len(),
        sparse_pages: total - full.len() - blank.len(),
        blank_pages: blank.len(),
        full_ratio: round3(ratio),
        chars_per_page,
        suspicion: suspicion(pages),
        suspicion_note: "flags for a reader; never a verdict and never grounds for exclusion",
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RouteScore {
    pub route_scored: &'static str,
    pub identity_score: f64,
    pub guidance_score: f64,
    pub margin: f64,
    pub identity_evidence: HashMap<String, usize>,
    pub guidance_evidence: HashMap<String, usize>,
    pub route_note: &'static str,
}

fn score(text: &str, strong: &[&str], weak: &[&str], per_kwords: f64) -> (f64, HashMap<String, usize>) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total = 0.0;
    for (group, weight) in [(strong, STRONG), (weak, WEAK)] {
        for term in group {
            let found = super::text_match::count_matches(text, term);
            if found > 0 {
                counts.insert((*term).to_string(), found);
                total += weight * (found.min(20) as f64);
            }
        }
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    ranked.truncate(10);
    (round2(total / per_kwords.max(1.0)), ranked.into_iter().collect())
}

/// Score the source's role in compose's vocabulary, or decline to.
pub fn route_of(pages: &[&str]) -> RouteScore {
    let text = pages.join("\n").to_lowercase();
    let kwords = (text.split_whitespace().count() as f64 / 1000.0).max(1.0);
    let (identity, identity_hits) = score(&text, IDENTITY_STRONG, IDENTITY_WEAK, kwords);
    let (guidance, guidance_hits) = score(&text, GUIDANCE_STRONG, GUIDANCE_WEAK, kwords);
    let top = identity.max(guidance);
    let margin = if top > 0.0 { (identity - guidance).abs() / top } else { 0.0 };
    let route_scored = if top == 0.0 || margin < ROUTE_MARGIN {
        // Not `mixed`: that is a person's judgement that the source does
        // both, and this only knows that the two scores are close.
        "undetermined"
    } else if identity > guidance {
        "identity"
    } else {
        "guidance"
    };
    RouteScore {
        route_scored,
        identity_score: identity,
        guidance_score: guidance,
        margin: round3(margin),
        identity_evidence: identity_hits,
        guidance_evidence: guidance_hits,
        route_note: "advisory; sources.tsv is authoritative and this never changes it",
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPTION: &str = "Plate 4. The wordmark at minimum size."; // 39 chars, entirely valid
    fn gibberish() -> String {
        vec!["xqzv"; 100].join(" ") // ~500 chars with a full text layer
    }
    fn bilingual() -> String {
        "Die Gestaltung der Rasterelemente folgt einer strengen Ordnung. \
         The grid modules follow a strict order, repeated across the spread. "
            .repeat(4)
    }

    #[test]
    fn a_short_caption_stays_available_text() {
        // 39 chars is below the page floor, but the text that is there is
        // real. The report must not describe it as a failure.
        let verdict = text_verdict(&[CAPTION]);
        assert_eq!(verdict.ocr_correctness, "unassessed");
        assert_eq!(verdict.chars_per_page, CAPTION.chars().count());
        assert_eq!(verdict.blank_pages, 0);
        assert!(CAPTION.len() < PAGE_TEXT_FLOOR);
    }

    #[test]
    fn a_page_of_gibberish_is_available_but_never_correct() {
        let g = gibberish();
        let verdict = text_verdict(&[&g]);
        assert_eq!(verdict.availability, "text-available");
        assert_eq!(verdict.ocr_correctness, "unassessed");
        assert!(!verdict.suspicion.is_empty(), "500 chars of one repeated token should raise suspicion");
    }

    #[test]
    fn suspicion_never_becomes_a_reason_to_exclude() {
        let g = gibberish();
        let verdict = text_verdict(&[&g]);
        let json = serde_json::to_string(&verdict).unwrap();
        assert!(!json.to_lowercase().contains("exclude"));
    }

    #[test]
    fn a_bilingual_page_raises_no_suspicion() {
        let b = bilingual();
        let verdict = text_verdict(&[&b, &b, &b]);
        assert_eq!(verdict.availability, "text-available");
        assert!(verdict.suspicion.is_empty(), "{:?}", verdict.suspicion);
    }

    #[test]
    fn a_blank_page_is_its_own_state_not_a_failure() {
        let b = bilingual();
        let verdict = text_verdict(&[&b, "", &b]);
        assert_eq!(verdict.blank_pages, 1);
        assert_eq!(verdict.availability, "text-available");
    }

    #[test]
    fn the_scored_route_uses_composes_vocabulary_and_never_claims_mixed() {
        // The donor scores identity/doctrine/ambiguous. Compose's third value
        // is `mixed`, a human judgement recorded in sources.tsv. A scorer
        // that cannot tell says `undetermined`.
        let identity_text = "clear space logotype wordmark reproduction art trademark lockup";
        let scored = route_of(&[identity_text, identity_text, identity_text]);
        assert_eq!(scored.route_scored, "identity");

        let unclear_text = "nothing in either vocabulary appears on this page";
        let unclear = route_of(&[unclear_text, unclear_text, unclear_text]);
        assert_eq!(unclear.route_scored, "undetermined");

        for text in ["chapter exercise bibliography case study", "x"] {
            let r = route_of(&[text, text, text]);
            assert_ne!(r.route_scored, "mixed");
        }
    }

    #[test]
    fn a_teaching_source_scores_guidance_not_doctrine() {
        let text = "principle best practice case study exercise bibliography further reading chapter";
        let scored = route_of(&[text, text, text]);
        assert_eq!(scored.route_scored, "guidance");
    }
}
