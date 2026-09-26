//! Shared word-boundary matching, emulating Python's
//! `(?<![a-z])term(?![a-z])`: no lowercase ASCII letter immediately before or
//! after the match. Digits, punctuation, and whitespace are fine on either
//! side, which is what lets `"api"` match inside `"API-2"` but not inside
//! `"rapid"`. Rust's `regex` crate has no lookaround, so triage's `_score`,
//! lineage's `detect`, and glossary's slot matching all need this rather than
//! a plain `str::contains`.

/// Count non-overlapping word-boundary matches of `term` in `haystack`.
pub fn count_matches(haystack: &str, term: &str) -> usize {
    let mut count = 0;
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(term) {
        let idx = start + pos;
        if is_match_boundary(haystack, idx, term.len()) {
            count += 1;
        }
        start = idx + term.len().max(1);
    }
    count
}

/// Whether any word-boundary match of `term` exists in `haystack`.
pub fn contains(haystack: &str, term: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(term) {
        let idx = start + pos;
        if is_match_boundary(haystack, idx, term.len()) {
            return true;
        }
        start = idx + term.len().max(1);
    }
    false
}

fn is_match_boundary(haystack: &str, idx: usize, term_len: usize) -> bool {
    let before_ok = haystack[..idx].chars().next_back().is_none_or(|c| !c.is_ascii_lowercase());
    let end = idx + term_len;
    let after_ok = haystack[end..].chars().next().is_none_or(|c| !c.is_ascii_lowercase());
    before_ok && after_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_a_term_surrounded_by_punctuation_and_digits() {
        assert!(contains("v2.api-3", "api"));
    }

    #[test]
    fn does_not_match_a_term_embedded_in_a_longer_lowercase_word() {
        assert!(!contains("rapid growth", "api"));
    }

    #[test]
    fn counts_non_overlapping_occurrences() {
        assert_eq!(count_matches("api api api", "api"), 3);
    }
}
