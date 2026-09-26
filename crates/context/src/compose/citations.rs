//! Page citations read out of `lineage` prose, ported from
//! `catalog_db/citations.py`.
//!
//! 88 concept and composition entries name the manual pages they came from in
//! a sentence rather than in a citation field, so `ingest.py` (which resolves
//! only `slug:pN` citations in the ingredients JSON) never linked any of
//! them. Prose is not a citation field, and this parser is deliberately
//! literal about that: it reads only numbers introduced by an explicit page
//! marker, and reports every fragment it declines rather than guessing --
//! the corpus puts grid field counts, poster dimensions in centimetres, year
//! ranges, and section numbers in the same sentences as real page numbers. A
//! citation this cannot read has to surface as unread: a wrong page becomes
//! evidence nobody checked.

use regex::Regex;
use std::sync::LazyLock;

const MAX_PAGE: u32 = 2000;
const MAX_RANGE: u32 = 60;

// A page marker: `p.10`, `pp.8, 18`, `p137`, `page 80`, `pages 12-14`. The
// number run stops at the first character that cannot continue a list or
// range. Python's version anchors the run with a `(?=\d)` lookahead;
// Rust's regex engine has none, but the run's own leading `[0-9]` already
// makes that lookahead redundant, so it is dropped rather than worked around.
static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bp(?:p|ages?|age)?\.?\s*([0-9][0-9,\s\u{2013}\u{2014}-]*)").unwrap());
// A run splits on commas into items, each a page or a range.
static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(\d+)\s*(?:[-\u{2013}\u{2014}]\s*(\d+)\s*)?$").unwrap());
// A page number followed by a dot and more digits is a section number.
static SECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\.\d").unwrap());

/// What a lineage sentence cited, and what it said that this could not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citations {
    pub pages: Vec<u32>,
    pub skipped: Vec<String>,
    /// The marker text exactly as written, so a reviewer checks the parse
    /// against the sentence rather than against this parser's opinion of it.
    /// Two markers can name different pages for one thing ("page 80 of the
    /// 1970 NYCTA manual (p86)" is a printed folio and the scan's own page)
    /// and nothing here knows which one a page record counts, so both
    /// travel and a person settles it.
    pub markers: Vec<String>,
}

/// Page numbers a person cited in prose. Never guesses; reports what it left.
pub fn parse_page_citations(text: &str) -> Citations {
    let mut found: Vec<u32> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut markers: Vec<String> = Vec::new();

    for m in MARKER.captures_iter(text) {
        let whole = m.get(0).unwrap();
        let run_match = m.get(1).unwrap();
        let run = run_match.as_str();
        let tail = &text[whole.end()..];
        let tail_chars: Vec<char> = tail.chars().take(3).collect();
        let is_section = SECTION.is_match(run)
            || (run.trim_end().chars().all(|c| c.is_ascii_digit())
                && !run.trim_end().is_empty()
                && tail_chars.first() == Some(&'.')
                && tail_chars.get(1).is_some_and(|c| c.is_ascii_digit()));
        if is_section {
            let tail3: String = tail_chars.into_iter().collect();
            skipped.push(format!("{run}{tail3}").trim().to_string());
            continue;
        }
        markers.push(whole.as_str().trim().to_string());
        for item in run.split(',') {
            if item.trim().is_empty() {
                continue;
            }
            let Some(parsed) = ITEM.captures(item) else {
                skipped.push(item.trim().to_string());
                continue;
            };
            let start: u32 = parsed[1].parse().unwrap();
            let stop: u32 = parsed.get(2).map(|m| m.as_str().parse().unwrap()).unwrap_or(start);
            if stop < start || stop - start + 1 > MAX_RANGE || stop > MAX_PAGE {
                skipped.push(item.trim().to_string());
                continue;
            }
            found.extend(start..=stop);
        }
    }
    found.sort_unstable();
    found.dedup();
    Citations { pages: found, skipped, markers }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(text: &str) -> Vec<u32> {
        parse_page_citations(text).pages
    }

    #[test]
    fn a_single_page_marker() {
        assert_eq!(pages("Animated Symbols, 1970 manual p.10; the bell adapted for television"), vec![10]);
    }

    #[test]
    fn a_parenthesised_marker() {
        assert_eq!(pages("IBM 2x Grid, IBM iX Brand Guidelines, October 2018 (p.32)"), vec![32]);
    }

    #[test]
    fn a_marker_with_no_dot() {
        // The corpus writes both `p137` and `p.137`.
        assert_eq!(pages("Swiss fairs of the fifties, p137; unit construction systems"), vec![137]);
    }

    #[test]
    fn a_list_of_pages() {
        assert_eq!(pages("Acceptable Arrangements pages, 1970 manual pp.8, 18, 20, 30, 32"), vec![8, 18, 20, 30, 32]);
    }

    #[test]
    fn a_range_expands() {
        assert_eq!(pages("Enclosure spread, Graphic Identification booklet pp.25-27"), vec![25, 26, 27]);
    }

    #[test]
    fn lists_and_ranges_mix() {
        assert_eq!(pages("Sketching the type area and grid, pp.42, 50-51, 54-55"), vec![42, 50, 51, 54, 55]);
    }

    #[test]
    fn several_markers_in_one_sentence() {
        assert_eq!(
            pages("Grid-form reproduction art in the 1970 manual (p.12) and its black cover (p.1)"),
            vec![1, 12]
        );
    }

    #[test]
    fn a_year_range_beside_a_page_is_not_a_page() {
        assert_eq!(pages("NASA center exterior signage standard, 2006-2009 (p.30)"), vec![30]);
    }

    #[test]
    fn field_counts_are_not_pages() {
        // "dimensioned grids for 8, 20 and 32 fields" sits in the same
        // clause as the real citation. Only the marked numbers count.
        assert_eq!(
            pages(
                "M\u{fc}ller-Brockmann's dimensioned grids for 8, 20 and 32 fields, \
                 Grid Systems in Graphic Design, Niggli, plates pp.65, 69, 80"
            ),
            vec![65, 69, 80]
        );
    }

    #[test]
    fn poster_dimensions_are_not_pages() {
        assert_eq!(pages("Poster The New Swiss Film, 72-field grid, 59.3 x 41.8 cm, p.121"), vec![121]);
    }

    #[test]
    fn a_section_number_is_declined_not_split() {
        // `p. 5.19` is a section, not page 5 and not page 19.
        let result = parse_page_citations("Quality publication interiors, p. 5.19, formats a and b");
        assert_eq!(result.pages, Vec::<u32>::new());
        assert!(result.skipped.iter().any(|s| s.contains("5.19")));
    }

    #[test]
    fn a_disagreeing_pair_yields_both_and_reports_what_it_read() {
        // "page 80 of the 1970 NYCTA manual (p86)" cites the printed folio
        // and the scan's own page. Nothing here can tell which one a page
        // record counts, so both travel, and the marker text travels with
        // them so a person can settle it against the sentence.
        let result = parse_page_citations("Mandatory Signs, page 80 of the 1970 NYCTA manual (p86)");
        assert_eq!(result.pages, vec![80, 86]);
        assert_eq!(result.markers, vec!["page 80".to_string(), "p86".to_string()]);
    }

    #[test]
    fn prose_with_no_citation_reads_as_none() {
        let result = parse_page_citations("Occult-ornate zine folios of Vermis I and II, 2020s");
        assert_eq!(result.pages, Vec::<u32>::new());
        assert_eq!(result.skipped, Vec::<String>::new());
        assert_eq!(result.markers, Vec::<String>::new());
    }

    #[test]
    fn an_absurd_page_number_is_declined() {
        let result = parse_page_citations("the 1970 manual p.99999");
        assert_eq!(result.pages, Vec::<u32>::new());
        assert!(result.skipped.iter().any(|s| s.contains("99999")));
    }

    #[test]
    fn a_reversed_range_is_declined_rather_than_reversed() {
        let result = parse_page_citations("plates pp.44-12");
        assert_eq!(result.pages, Vec::<u32>::new());
        assert!(result.skipped.iter().any(|s| s.contains("44-12")));
    }

    #[test]
    fn a_huge_range_is_declined() {
        // A range wider than a manual is a misparse, not a citation of 300 pages.
        let result = parse_page_citations("pp.1-400");
        assert_eq!(result.pages, Vec::<u32>::new());
        assert!(result.skipped.iter().any(|s| s.contains("1-400")));
    }
}
