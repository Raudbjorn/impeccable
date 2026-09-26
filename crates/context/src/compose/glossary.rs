//! Glossary and vernacular candidates, ported from `extract/glossary.py`.
//!
//! Mines a source's already-extracted page text for recurring capitalised
//! phrases and all-caps labels, ranks them by frequency with the page they
//! first appear on, and proposes a term per vernacular slot by keyword
//! affinity. The brief author confirms or discards; nothing here is applied
//! unreviewed. Page extraction itself (`pages_text` in the Python) needs a
//! PDF backend and lands with the xberg-backed extraction lane.

use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const MAX_TERM: usize = 24;
const MIN_COUNT: usize = 3;

static STOP: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    "the a an and or of to in on for with by at from as is are was were be this that these those \
     it its into over under than then their there here you your we our not no"
        .split_whitespace()
        .collect()
});

static SLOT_KEYWORDS: LazyLock<Vec<(&'static str, Vec<&'static str>)>> = LazyLock::new(|| {
    vec![
        ("nav", vec!["index", "directory", "contents", "navigation", "table of contents", "sections"]),
        ("menu", vec!["contents", "menu", "applications", "sections", "chapters"]),
        ("search", vec!["search", "locate", "find", "query", "consult", "lookup"]),
        ("copy", vec!["copy", "reproduce", "duplicate", "download", "transcribe", "photocopy", "reproduction"]),
        ("copied", vec!["reproduced", "duplicated", "downloaded", "transcribed", "photocopied", "copied"]),
        ("index", vec!["index", "directory", "register", "catalog", "catalogue", "glossary", "gazetteer"]),
        ("section", vec!["section", "chapter", "part", "application", "exhibit", "plate", "unit"]),
        ("item", vec!["sheet", "template", "panel", "entry", "plate", "form", "page", "card", "record"]),
        ("home", vec!["cover", "introduction", "basic elements", "overview", "front", "welcome"]),
        ("settings", vec!["standards", "specifications", "guidelines", "style guide", "configuration", "preferences", "rules"]),
        ("error", vec!["incorrect", "prohibited", "not compliant", "not approved", "clutter", "violation", "misuse", "unacceptable"]),
        ("empty", vec!["not in effect", "no image", "blank", "none", "vacant"]),
        ("help", vec!["contact", "web site", "website", "support", "reference", "assistance", "questions"]),
        ("new", vec!["new", "generate", "create", "add"]),
        ("save", vec!["save", "file", "keep", "record"]),
        ("loading", vec!["processing", "rendering", "printing", "deriving", "loading"]),
    ]
});

static CAP_PHRASE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([A-Z][a-zA-Z'\x{2019}\-]+(?:\s+(?:of|and|the|for|in|on)?\s*[A-Z][a-zA-Z'\x{2019}\-]+){0,3})\b").unwrap()
});
static ALLCAPS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([A-Z][A-Z0-9\-]{2,}(?:\s+[A-Z][A-Z0-9\-]{2,}){0,3})\b").unwrap()
});
static LOWER_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-z]{3,}").unwrap());

#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub term: String,
    pub count: usize,
    pub first_page: usize,
    pub pages: usize,
}

/// Vertical or sliced type leaves suffixes of real words ("XPLORE" from
/// "EXPLORE"); drop an all-caps term when a longer word in the text ends
/// with it.
fn ocr_fragment(term: &str, vocab: &HashSet<&str>) -> bool {
    if term.chars().any(|c| c.is_alphabetic() && !c.is_uppercase()) {
        return false;
    }
    let Some(first_word) = term.split_whitespace().next() else { return false };
    let t = first_word.to_lowercase();
    vocab.iter().any(|w| {
        *w != t && w.ends_with(t.as_str()) && {
            let extra = w.len() - t.len();
            extra > 0 && extra <= 2
        }
    })
}

/// Frequency-ranked recurring terms, keyed by page-of-first-appearance and
/// page spread. Returns `(counts-in-first-seen order handled by caller,
/// first_page, page_spread)`.
pub fn mine(pages: &[&str]) -> (Vec<(String, usize)>, HashMap<String, usize>, HashMap<String, usize>) {
    let joined_lower = pages.join(" ").to_lowercase();
    let vocab: HashSet<&str> = LOWER_WORD.find_iter(&joined_lower).map(|m| m.as_str()).collect();

    let mut order: Vec<String> = Vec::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut first_page: HashMap<String, usize> = HashMap::new();
    let mut page_hits: HashMap<String, HashSet<usize>> = HashMap::new();

    for (pno0, page) in pages.iter().enumerate() {
        let pno = pno0 + 1;
        for line in page.lines() {
            let stripped = line.trim();
            let heading_like = stripped.split_whitespace().count() <= 3;
            let mut candidates: Vec<String> = Vec::new();
            for m in CAP_PHRASE.captures_iter(stripped) {
                let whole = m.get(0).unwrap();
                let group1 = m.get(1).unwrap().as_str();
                if whole.start() == 0 && group1.split_whitespace().count() == 1 && !heading_like {
                    continue;
                }
                candidates.push(group1.to_string());
            }
            for m in ALLCAPS.captures_iter(stripped) {
                candidates.push(m.get(1).unwrap().as_str().to_string());
            }
            for term in candidates {
                let words: Vec<&str> = term.split_whitespace().collect();
                if words.iter().all(|w| STOP.contains(w.to_lowercase().as_str()))
                    || term.chars().count() > MAX_TERM
                    || term.chars().count() < 3
                {
                    continue;
                }
                if ocr_fragment(&term, &vocab) {
                    continue;
                }
                let key = term.split_whitespace().collect::<Vec<_>>().join(" ");
                if !counts.contains_key(&key) {
                    order.push(key.clone());
                }
                *counts.entry(key.clone()).or_insert(0) += 1;
                first_page.entry(key.clone()).or_insert(pno);
                page_hits.entry(key).or_default().insert(pno);
            }
        }
    }
    // Python's Counter.most_common() sorts by count desc, ties in first-seen
    // insertion order.
    let mut ranked: Vec<(String, usize)> = order.into_iter().map(|k| {
        let c = counts[&k];
        (k, c)
    }).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let page_spread: HashMap<String, usize> = page_hits.into_iter().map(|(k, v)| (k, v.len())).collect();
    (ranked, first_page, page_spread)
}

/// Rank recurring terms into `Term` records, dropping anything under
/// `MIN_COUNT`. Mirrors the list comprehension in `main()`.
pub fn ranked_terms(pages: &[&str]) -> Vec<Term> {
    let (ranked, first_page, page_spread) = mine(pages);
    ranked
        .into_iter()
        .filter(|(_, n)| *n >= MIN_COUNT)
        .map(|(term, count)| Term {
            first_page: first_page[&term],
            pages: page_spread[&term],
            term,
            count,
        })
        .collect()
}

/// Up to 3 candidate terms per vernacular slot, by keyword affinity.
pub fn candidates_by_slot(ranked: &[Term]) -> Vec<(&'static str, Vec<Term>)> {
    let mut out = Vec::new();
    for (slot, keys) in SLOT_KEYWORDS.iter() {
        let hits: Vec<Term> = ranked
            .iter()
            .filter(|r| {
                let lower = r.term.to_lowercase();
                keys.iter().any(|k| super::text_match::contains(&lower, k))
            })
            .take(3)
            .cloned()
            .collect();
        if !hits.is_empty() {
            out.push((*slot, hits));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recurring_capitalised_phrase_is_counted_with_its_first_page() {
        let pages = ["Worm Logotype\nSome body text.\nWorm Logotype appears again.", "Worm Logotype once more."];
        let terms = ranked_terms(&pages);
        let worm = terms.iter().find(|t| t.term == "Worm Logotype").expect("term found");
        assert_eq!(worm.count, 3);
        assert_eq!(worm.first_page, 1);
        assert_eq!(worm.pages, 2);
    }

    #[test]
    fn a_term_seen_fewer_than_min_count_times_is_dropped() {
        let pages = ["Rare Term appears.\nNothing else repeats it."];
        let terms = ranked_terms(&pages);
        assert!(terms.iter().all(|t| t.term != "Rare Term"));
    }

    #[test]
    fn an_all_stopword_phrase_is_never_a_candidate() {
        // CAP_PHRASE only matches capitalised words, so this exercises the
        // all-caps path instead: an all-stopword ALLCAPS term is unusual but
        // the filter must still hold if one appears.
        let pages = ["THE AND OR. THE AND OR. THE AND OR."];
        let terms = ranked_terms(&pages);
        assert!(terms.iter().all(|t| t.term != "THE AND OR"));
    }

    #[test]
    fn an_ocr_sliced_allcaps_fragment_is_dropped_when_a_longer_word_ends_with_it() {
        // "XPLORE" is a plausible OCR slice of "EXPLORE", which appears in
        // lowercase form elsewhere in the source text.
        let pages = [
            "XPLORE XPLORE XPLORE this system to explore the archive further.",
        ];
        let terms = ranked_terms(&pages);
        assert!(terms.iter().all(|t| t.term != "XPLORE"));
    }

    #[test]
    fn a_genuine_allcaps_label_with_no_longer_match_survives() {
        // Separate lines, not repeated adjacently: ALLCAPS greedily combines
        // consecutive all-caps words into one multi-word term, so three
        // adjacent repeats would count as a single occurrence, not three.
        let pages = [
            "DANGER: high voltage.\nSee the DANGER placard on every panel.\nDANGER signs mark every exit.",
        ];
        let terms = ranked_terms(&pages);
        assert!(terms.iter().any(|t| t.term == "DANGER"));
    }

    #[test]
    fn candidates_by_slot_matches_on_word_boundaries_only() {
        let ranked = vec![
            Term { term: "Search Bar".into(), count: 5, first_page: 1, pages: 1 },
            Term { term: "Researching".into(), count: 5, first_page: 1, pages: 1 },
        ];
        let slots = candidates_by_slot(&ranked);
        let search_slot = slots.iter().find(|(s, _)| *s == "search").expect("search slot present");
        let terms: Vec<&str> = search_slot.1.iter().map(|t| t.term.as_str()).collect();
        assert!(terms.contains(&"Search Bar"));
        assert!(!terms.contains(&"Researching"), "'search' must not match inside 'Researching'");
    }

    #[test]
    fn slots_carry_at_most_three_candidates() {
        let mut ranked = Vec::new();
        for i in 0..5 {
            ranked.push(Term { term: format!("Search Term {i}"), count: (10 - i) as usize, first_page: 1, pages: 1 });
        }
        let slots = candidates_by_slot(&ranked);
        let (_, hits) = slots.iter().find(|(s, _)| *s == "search").unwrap();
        assert_eq!(hits.len(), 3);
    }
}
