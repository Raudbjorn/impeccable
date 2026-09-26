//! Layform pattern-file grammar, ported from `catalog_db/layform.py`.
//!
//! A pattern records a human judgement about a printed source: whether a
//! device was actually seen on a sampled page, whether the digital treatment
//! carries it into a role no page shows, and how sure the author was.
//! Claim-level provenance exists to keep those apart, so this parser refuses
//! to guess. The grammar is strictly regular -- five labelled sections in
//! fixed order -- and anything else raises.
//!
//! Two rules carry the weight, unchanged from the Python:
//!
//! The verdict's leading token is not enough. "Alive, with a role
//! substitution" quotes a real page and would read as an observation to any
//! quote-first rule, while the pattern it justifies extends that device onto
//! a role the source never shows. Every qualifying clause is therefore
//! mapped by hand in `QUALIFIER_KINDS`, and a clause this table does not know
//! fails loudly rather than defaulting.
//!
//! A cited page is a string a person wrote, not a row in this corpus.
//! `cited_page` stays attributed text; no page identity is invented from it.

use regex::Regex;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

const SECTIONS: [&str; 5] = ["Problem", "Forces", "Solution", "Aliveness verdict", "Confidence"];
const CONFIDENCE_LABELS: [&str; 3] = ["High", "Medium", "Low"];

static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^### Pattern (\d+): (.+)$").unwrap());
static LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\*\*([^*]+?)\.\*\*[ \n]").unwrap());
static CITATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Vermis (I{1,2}) p\.(\d+)").unwrap());
static LOCAL_GROUNDING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(field-of-forces|scope)\.md\b").unwrap());
static VERDICT_DASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*—\s*|\s+--\s+").unwrap());
static VERDICT_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)^(Alive|Dead|Unsupported)\b(.*)$").unwrap());

/// Every qualifying clause that appears on an "Alive" verdict, mapped by
/// reading the verdict in full. The clause says what kind of claim the
/// pattern really is; the leading "Alive" only says the author did not
/// reject it.
static QUALIFIER_KINDS: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| vec![
    ("narrowly", "observed"),
    ("with internal disagreement", "observed"),
    ("and the evidence overturned the naive premise rather than confirming it", "observed"),
    ("with an inferred equivalence", "inferred"),
    ("as an inferred governance rule rather than a directly observed source page", "inferred"),
    ("as a converging (not directly causal) observation", "inferred"),
    ("as a directional cue only", "inferred"),
    ("with a role substitution", "adapted"),
    ("with an explicit extrapolation flagged", "adapted"),
    ("with an important caveat", "adapted"),
    ("(color-family choice only)", "adapted"),
    ("for the underlying requirement only", "adapted"),
    ("for the binary distinction only", "adapted"),
    ("for the layering concept", "adapted"),
    ("for the ornament's existence, unsupported for the specific construction technique", "adapted"),
    ("for the motif, dead for any specific rendering technique", "adapted"),
    ("for the glyph choice, unsupported for the rotation", "adapted"),
    ("for the glyphs' existence and co-occurrence", "adapted"),
    ("(as a fixed-canvas requirement)", "adapted"),
    ("(as to the existence of a small, finite icon vocabulary needing systemization)", "adapted"),
    ("(container shape only)", "adapted"),
    ("(loosely)", "adapted"),
]);

#[derive(Debug, PartialEq, Eq)]
pub struct LayformError(pub String);
impl std::fmt::Display for LayformError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for LayformError {}

#[derive(Debug, Clone, PartialEq)]
pub struct Claim {
    pub number: u32,
    pub title: String,
    pub statement: String,
    pub kind: &'static str,
    pub attribution: String,
    pub confidence_label: &'static str,
    pub confidence_rationale: String,
    pub cited_page: Option<String>,
    pub source_locator: String,
    /// The pattern's own text, not its file's: a typo fix elsewhere in the
    /// file must not read as a change to every claim that file produced.
    pub source_hash: String,
}

/// Join the physical lines of one field, keeping list items apart.
fn unwrap_field(text: &str) -> String {
    let joined = Regex::new(r"\s*\n\s*").unwrap().replace_all(text.trim(), " ").into_owned();
    joined.trim().to_string()
}

/// Split one pattern body into its five labelled fields, in order.
fn sections(number: u32, body: &str) -> Result<Vec<(String, String)>, LayformError> {
    let found: Vec<(String, usize, usize)> =
        LABEL.captures_iter(body).map(|m| (m.get(1).unwrap().as_str().trim().to_string(), m.get(0).unwrap().start(), m.get(0).unwrap().end())).collect();
    let labels: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
    if labels != SECTIONS.to_vec() {
        let missing: Vec<&str> = SECTIONS.iter().filter(|s| !labels.contains(s)).copied().collect();
        let detail = if !missing.is_empty() {
            format!("missing {}", missing.join(", "))
        } else {
            format!("found {}", labels.join(", "))
        };
        return Err(LayformError(format!(
            "Pattern {number}: expected sections {} in order, {detail}",
            SECTIONS.join(", ")
        )));
    }
    let mut out = Vec::new();
    for (index, (name, _, end)) in found.iter().enumerate() {
        let stop = if index + 1 < found.len() { found[index + 1].1 } else { body.len() };
        out.push((name.clone(), unwrap_field(&body[*end..stop])));
    }
    Ok(out)
}

fn field<'a>(fields: &'a [(String, String)], name: &str) -> &'a str {
    fields.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str()).unwrap()
}

/// The attributed page string, exactly as the author wrote it.
fn citation(verdict: &str) -> Option<String> {
    let mut cited: Vec<String> = Vec::new();
    for c in CITATION.captures_iter(verdict) {
        cited.push(format!("Vermis {} p.{}", &c[1], &c[2]));
    }
    for c in LOCAL_GROUNDING.captures_iter(verdict) {
        cited.push(format!("{}.md", &c[1]));
    }
    // dict.fromkeys: dedupe, keep first-seen order.
    let mut seen = Vec::new();
    for c in cited {
        if !seen.contains(&c) {
            seen.push(c);
        }
    }
    if seen.is_empty() { None } else { Some(seen.join("; ")) }
}

fn kind(number: u32, verdict: &str, cited_page: &Option<String>) -> Result<&'static str, LayformError> {
    let head_input = VERDICT_DASH.splitn(verdict, 2).next().unwrap();
    let Some(head) = VERDICT_HEAD.captures(head_input) else {
        let preview: String = verdict.chars().take(60).collect();
        return Err(LayformError(format!(
            "Pattern {number}: verdict must start with Alive, Dead or Unsupported: {preview:?}"
        )));
    };
    let token = &head[1];
    let qualifier = head.get(2).map(|m| m.as_str()).unwrap_or("").trim_start_matches([',', ' ']).trim();
    if token == "Dead" || token == "Unsupported" {
        return Ok("unsupported");
    }
    if !qualifier.is_empty() {
        let normalized = qualifier.trim_end_matches(['.', ',', ';']).to_lowercase();
        return QUALIFIER_KINDS
            .iter()
            .find(|(k, _)| *k == normalized)
            .map(|(_, v)| *v)
            .ok_or_else(|| LayformError(format!(
                "Pattern {number}: unmapped verdict qualifier {qualifier:?}. Read the verdict \
                 and add it to QUALIFIER_KINDS rather than letting it default."
            )));
    }
    if cited_page.is_none() {
        return Ok("inferred");
    }
    Ok(if verdict.contains('"') { "observed" } else { "inferred" })
}

fn confidence(number: u32, text: &str) -> Result<(&'static str, String), LayformError> {
    let label_raw = text.split_whitespace().next().unwrap_or("");
    let label_trimmed = label_raw.trim_end_matches(['.', ',', ';', '—', '-']);
    let Some(label) = CONFIDENCE_LABELS.iter().find(|l| **l == label_trimmed) else {
        return Err(LayformError(format!(
            "Pattern {number}: confidence must be one of {}, got {label_trimmed:?}",
            CONFIDENCE_LABELS.join(", ")
        )));
    };
    let rationale = text[label_raw.len()..].trim_start_matches([' ', '—', '-']).trim().to_string();
    Ok((label, rationale))
}

/// Parse every `### Pattern N:` block in `text`. Errs on any deviation.
pub fn parse_patterns(text: &str, artifact: &str) -> Result<Vec<Claim>, LayformError> {
    let headings: Vec<_> = HEADING.captures_iter(text).collect();
    let mut claims = Vec::new();
    for (index, heading) in headings.iter().enumerate() {
        let whole = heading.get(0).unwrap();
        let number: u32 = heading[1].parse().unwrap();
        let title = heading[2].trim().to_string();
        let stop = if index + 1 < headings.len() { headings[index + 1].get(0).unwrap().start() } else { text.len() };
        let block = text[whole.start()..stop].trim_end().trim_end_matches('-').trim_end();
        let fields = sections(number, &text[whole.end()..stop])?;
        let verdict = field(&fields, "Aliveness verdict").to_string();
        let cited_page = citation(&verdict);
        let (label, rationale) = confidence(number, field(&fields, "Confidence"))?;
        let source_locator = if artifact.is_empty() {
            format!("### Pattern {number}")
        } else {
            format!("{artifact}:### Pattern {number}")
        };
        claims.push(Claim {
            number,
            title,
            statement: field(&fields, "Solution").to_string(),
            kind: kind(number, &verdict, &cited_page)?,
            attribution: verdict,
            confidence_label: label,
            confidence_rationale: rationale,
            cited_page,
            source_locator,
            source_hash: format!("{:x}", Sha256::digest(block.as_bytes())),
        });
    }
    Ok(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLE_SUBSTITUTION: &str = "### Pattern 97: Tapered-End Rule\n\
\n\
**Problem.** A document needs a lightweight divider.\n\
\n\
**Forces.**\n\
- Global force 1: ornament everywhere is a failure mode.\n\
\n\
**Solution.** Implement `.layform-rule--tapered` as an inline SVG path.\n\
\n\
**Aliveness verdict.** Alive, with a role substitution -- Vermis I p.45: \"Section-title bars are\n\
horizontal dark bands with tapered/pointed ends\" directly confirms the tapered-terminal device\n\
exists in the source. The observed instance is a filled band, not a bare line; this pattern\n\
extrapolates the same taper geometry onto a lighter role that no sampled page shows directly.\n\
\n\
**Confidence.** Low -- applying it to a categorically different treatment than what was actually\n\
observed is this drafting pass's own extension.\n";

    const UNCITED: &str = "### Pattern 78: Line Height\n\
\n\
**Problem.** Text needs vertical rhythm.\n\
\n\
**Forces.**\n\
- Global force 2: hand irregularity vs. tokens.\n\
\n\
**Solution.** Set `--layform-leading` to 1.5.\n\
\n\
**Aliveness verdict.** Unsupported as a direct measurement -- a print scan carries no measurable\n\
leading, so the value is an engineering answer to a problem the source never had to solve.\n\
\n\
**Confidence.** Low -- pure buildability.\n";

    #[test]
    fn a_role_substitution_verdict_is_adapted_not_observed() {
        // Pattern 97 quotes a page, so a quote-first rule would call it observed.
        let claims = parse_patterns(ROLE_SUBSTITUTION, "").unwrap();
        assert_eq!(claims.len(), 1);
        let claim = &claims[0];
        assert_eq!(claim.number, 97);
        assert_eq!(claim.kind, "adapted");
        assert_eq!(claim.cited_page.as_deref(), Some("Vermis I p.45"));
        assert_eq!(claim.confidence_label, "Low");
    }

    #[test]
    fn the_full_verdict_text_is_kept_as_attribution() {
        let claim = &parse_patterns(ROLE_SUBSTITUTION, "").unwrap()[0];
        assert!(claim.attribution.starts_with("Alive, with a role substitution"));
        assert!(claim.attribution.contains("extrapolates"));
    }

    #[test]
    fn a_missing_section_fails_loudly_with_the_pattern_number() {
        let broken = ROLE_SUBSTITUTION.replace("**Confidence.**", "**Certainty.**");
        let err = parse_patterns(&broken, "").unwrap_err();
        assert!(err.0.contains("97"));
        assert!(err.0.contains("Confidence"));
    }

    #[test]
    fn a_verdict_with_no_page_citation_keeps_cited_page_null() {
        let claim = &parse_patterns(UNCITED, "").unwrap()[0];
        assert!(claim.cited_page.is_none());
        assert_eq!(claim.kind, "unsupported");
    }

    #[test]
    fn a_rejected_verdict_does_not_need_a_mapped_qualifier() {
        // Dead and Unsupported resolve without consulting the Alive clause table.
        let text = UNCITED.replace("Unsupported as a direct measurement", "Dead (as a literal source convention)");
        assert_eq!(parse_patterns(&text, "").unwrap()[0].kind, "unsupported");
    }

    #[test]
    fn an_unmapped_alive_qualifier_refuses_to_default() {
        let text = ROLE_SUBSTITUTION.replace("Alive, with a role substitution", "Alive, in a way nobody has classified yet");
        let err = parse_patterns(&text, "").unwrap_err();
        assert!(err.0.contains("in a way nobody has classified yet"));
    }

    #[test]
    fn a_confidence_outside_the_three_labels_fails() {
        let text = ROLE_SUBSTITUTION.replace("**Confidence.** Low", "**Confidence.** 0.4");
        let err = parse_patterns(&text, "").unwrap_err();
        assert!(err.0.to_lowercase().contains("confidence"));
    }

    #[test]
    fn sections_out_of_order_fail_rather_than_being_reordered() {
        // The verdict follows the solution it judges. A parser that accepts
        // any order would happily read a file whose fields were shuffled by
        // an edit.
        let swapped = ROLE_SUBSTITUTION.replace("**Solution.**", "**PLACEHOLDER.**");
        let swapped = swapped.replace("**Problem.**", "**Solution.**");
        let swapped = swapped.replace("**PLACEHOLDER.**", "**Problem.**");
        let err = parse_patterns(&swapped, "").unwrap_err();
        assert!(err.0.contains("in order"));
    }

    #[test]
    fn each_claim_hashes_its_own_block_not_its_file() {
        // A typo fix in one pattern must not read as a change to every claim
        // the same file produced, or a 30-pattern file collides wholesale on
        // any edit.
        let two = format!("{ROLE_SUBSTITUTION}\n---\n\n{UNCITED}");
        let before: std::collections::HashMap<u32, String> =
            parse_patterns(&two, "").unwrap().into_iter().map(|c| (c.number, c.source_hash)).collect();
        let edited = two.replace("Text needs vertical rhythm.", "Text needs a vertical rhythm.");
        let after: std::collections::HashMap<u32, String> =
            parse_patterns(&edited, "").unwrap().into_iter().map(|c| (c.number, c.source_hash)).collect();
        assert_ne!(after[&78], before[&78]);
        assert_eq!(after[&97], before[&97]);
    }
}
