//! Design-lineage detector, ported from `extract/lineage.py`.
//!
//! Scores 20 design traditions by strong (1.0) and weak (0.3) indicator terms
//! over a source's already-extracted text, `confidence = min(score / 3.0, 1.0)`.
//! Deterministic, no model. Output is a ranked list with matched evidence and
//! a ready-to-paste `## Wells` draft for the brief. Text extraction itself
//! (`load_text` in the Python) needs a PDF backend and lands with the
//! xberg-backed extraction lane.

use std::sync::LazyLock;

const STRONG: f64 = 1.0;
const WEAK: f64 = 0.3;
const CONFIDENCE_DIV: f64 = 3.0;

pub struct Tradition {
    pub id: &'static str,
    pub tier: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub strong: &'static [&'static str],
    pub weak: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraditionResult {
    pub id: &'static str,
    pub tier: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub score: f64,
    pub confidence: f64,
    /// Matched terms, strong before weak, each listed once -- mirrors the
    /// Python's iteration order over `[(t, STRONG) for t in strong] +
    /// [(t, WEAK) for t in weak]`.
    pub matched: Vec<&'static str>,
    pub counts: Vec<(&'static str, usize)>,
}

macro_rules! tradition {
    ($id:expr, $tier:expr, $label:expr, $desc:expr, [$($s:expr),* $(,)?], [$($w:expr),* $(,)?]) => {
        Tradition { id: $id, tier: $tier, label: $label, description: $desc, strong: &[$($s),*], weak: &[$($w),*] }
    };
}

pub static TRADITIONS: LazyLock<Vec<Tradition>> = LazyLock::new(|| vec![
    tradition!("swiss-international-typographic", "graphic", "Swiss International Typographic Style",
        "Helvetica and Akzidenz grotesks on a declared grid, flush-left ragged-right, red and black, the Basel and Zurich schools.",
        ["helvetica", "akzidenz", "grotesk", "grid system", "müller-brockmann", "muller-brockmann", "flush left", "ragged right", "univers", "typographic grid", "sans serif"],
        ["grid", "column", "modular", "hairline", "asymmetric", "lowercase"]),
    tradition!("federal-standards-manual", "graphic", "Federal Standards Manual",
        "Government identity programs: logotype, reproduction art, stationery, signage, and vehicle standards issued as a binder.",
        ["standards manual", "graphics standards", "reproduction art", "logotype", "identity program", "insignia", "letterhead", "stationery", "official use", "style guide", "identifier"],
        ["manual", "guidelines", "approved", "compliance", "specification", "standard"]),
    tradition!("risograph-zine-print", "graphic", "Risograph Zine Print",
        "Stencil-duplicator print with misregistered spot inks, fluorescent pink, and paper grain.",
        ["risograph", "riso", "zine", "misregistration", "misregistered", "overprint", "spot color", "spot colour", "fluorescent", "soy ink"],
        ["stencil", "duplicator", "grain", "halftone"]),
    tradition!("letterpress-fine-press", "graphic", "Letterpress and Fine Press",
        "Impressed type on cotton rag, broadsides, type specimens, and foundry conventions.",
        ["letterpress", "broadside", "cotton rag", "type specimen", "type foundry", "impression", "deckle", "hand-set", "hand set"],
        ["press", "sheet", "specimen"]),
    tradition!("editorial-magazine", "graphic", "Editorial Magazine",
        "Mastheads, spreads, pull quotes, deks, folios, and gutters; the magazine and newspaper page.",
        ["masthead", "spread", "pull quote", "dek", "folio", "gutter", "cover story", "editorial", "newsletter", "magazine", "brochure"],
        ["column", "caption", "byline", "headline", "issue"]),
    tradition!("information-graphics", "graphic", "Information Graphics",
        "Charts, diagrams, pictograms, isotype rows, and small multiples that argue with data.",
        ["infographic", "chart", "diagram", "pictogram", "isotype", "small multiples", "legend", "axis", "data visualization", "data visualisation"],
        ["data", "figure", "statistic", "graph", "table"]),
    tradition!("engineering-drawing", "graphic", "Engineering Drawing",
        "Title blocks, revision tables, dimension callouts, and drawing sets at stated scale.",
        ["title block", "revision", "tolerance", "drawing set", "blueprint", "drafting", "callout", "dimension", "1/8\"", "scale drawing"],
        ["drawing", "inch", "mm", "sheet", "plan"]),
    tradition!("wayfinding-signage", "interaction", "Wayfinding Signage",
        "Sign programs: directional, identification, and regulatory panels with arrows sized to type and DOT pictograms.",
        ["wayfinding", "signage", "directional", "sign panel", "trailblazer", "regulatory", "sign program", "site sign", "exit sign", "symbol signs"],
        ["sign", "exit", "directory", "corridor", "arrow", "post"]),
    tradition!("terminal-instrument-panel", "interaction", "Terminal and Instrument Panel",
        "Readouts, telemetry, toggles, dials, phosphor terminals, and scanlines; the operated fascia.",
        ["terminal", "readout", "telemetry", "console", "toggle switch", "dial", "phosphor", "crt", "scanline", "command line"],
        ["panel", "switch", "monitor", "display", "screen"]),
    tradition!("developer-documentation", "interaction", "Developer Documentation",
        "API references, code blocks, install strips, command palettes, and repositories.",
        ["api", "cli", "code block", "sdk", "endpoint", "install", "npm", "repository", "command palette", "readme"],
        ["documentation", "reference", "syntax", "version"]),
    tradition!("cartographic-atlas", "interaction", "Cartographic Atlas",
        "Atlases, basemaps, gazetteers, projections, legends, and addressable places.",
        ["atlas", "cartography", "basemap", "projection", "gazetteer", "plus code", "latitude", "longitude", "topographic", "contour"],
        ["map", "route", "scale bar", "compass", "legend", "terrain"]),
    tradition!("forms-and-stationery", "interaction", "Forms and Stationery",
        "Fill-in forms, envelopes, mailing labels, typing styles, and indicia.",
        ["envelope", "mailing label", "typing style", "indicia", "form design", "business form", "shipping form", "letterhead"],
        ["form", "field", "signature", "date", "label"]),
    tradition!("gothic-occult-folio", "atmosphere", "Gothic and Occult Folio",
        "Grimoires, sigils, illuminated initials, vellum and parchment, crypts and candlelight.",
        ["occult", "gothic", "grimoire", "sigil", "illuminated", "vellum", "parchment", "candlelit", "crypt", "ravenloft", "strahd", "necromancy"],
        ["mist", "night", "ancient", "dread", "shadow", "bone"]),
    tradition!("case-file-dossier", "atmosphere", "Case File and Dossier",
        "Classified case files: redactions, stamps, clearances, handlers, and typewritten reports.",
        ["dossier", "classified", "redacted", "top secret", "case file", "eyes only", "clearance", "delta green", "handler", "declassified", "need to know"],
        ["evidence", "report", "stamp", "file", "agent", "briefing"]),
    tradition!("space-age-cosmic", "atmosphere", "Space Age and Cosmic",
        "Spacecraft, orbiters, launches, mission patches, starfields, and nebulae.",
        ["spacecraft", "orbiter", "launch", "mission patch", "nasa", "orbit", "nebula", "starfield", "astronaut", "aerospace", "space shuttle", "satellite"],
        ["space", "star", "planet", "flight", "rocket", "moon"]),
    tradition!("aircraft-vehicle-livery", "atmosphere", "Aircraft and Vehicle Livery",
        "Liveries and fleet markings: fuselage stripes, tail numbers, door stacks, decals, enamels.",
        ["livery", "fuselage", "cheat line", "tail number", "aircraft marking", "vehicle marking", "door panel", "decal", "enamel", "registration number", "vinyl"],
        ["aircraft", "vehicle", "paint", "stripe", "truck", "fleet"]),
    tradition!("photographic-exhibition", "atmosphere", "Photographic Exhibition",
        "Full-bleed photography, lithographs, banner stands, gallery walls, close crops.",
        ["photograph", "exhibit", "banner stand", "full-bleed", "full bleed", "lithograph", "gallery", "close-up", "imagery", "photo essay"],
        ["photo", "image", "print", "wall"]),
    tradition!("industrial-workshop", "atmosphere", "Industrial Workshop",
        "Hangars, workshops, machinery, hardhats, uniforms, embroidered patches, mylar letters.",
        ["hangar", "workshop", "machinery", "hardhat", "hard hat", "uniform", "embroidered", "mylar", "coverall", "flight suit"],
        ["steel", "tool", "shop", "patch", "jacket"]),
]);

/// Score every tradition against already-extracted text.
pub fn detect(text: &str) -> Vec<TraditionResult> {
    let low = text.to_lowercase();
    let mut results: Vec<TraditionResult> = TRADITIONS
        .iter()
        .map(|t| {
            let mut matched = Vec::new();
            let mut counts = Vec::new();
            let mut score = 0.0;
            for (term, weight) in t.strong.iter().map(|s| (*s, STRONG)).chain(t.weak.iter().map(|w| (*w, WEAK))) {
                let n = super::text_match::count_matches(&low, term);
                if n > 0 {
                    matched.push(term);
                    counts.push((term, n));
                    score += weight;
                }
            }
            TraditionResult {
                id: t.id,
                tier: t.tier,
                label: t.label,
                description: t.description,
                score: round2(score),
                confidence: round2((score / CONFIDENCE_DIV).min(1.0)),
                matched,
                counts,
            }
        })
        .collect();
    results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap().then_with(|| a.id.cmp(b.id)));
    results
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A ready-to-paste `## Wells` draft naming any tier with no scored candidate.
pub fn wells_draft(prefix: &str, ranked: &[TraditionResult], top: usize) -> String {
    let mut lines = vec!["## Wells".to_string()];
    let mut seen_tiers: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for r in ranked.iter().take(top) {
        if r.score == 0.0 {
            continue;
        }
        let evidence = r
            .matched
            .iter()
            .take(6)
            .map(|t| {
                let n = r.counts.iter().find(|(term, _)| term == t).map(|(_, n)| *n).unwrap_or(0);
                format!("{t} x{n}")
            })
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!("- id: {prefix}-{}", r.id));
        lines.push(format!("  label: {}", r.label));
        lines.push(format!("  tier: {}", r.tier));
        lines.push(format!("  description: {} (evidence: {evidence})", r.description));
        seen_tiers.insert(r.tier);
    }
    let all_tiers = ["graphic", "interaction", "atmosphere"];
    let mut missing: Vec<&str> = all_tiers.iter().filter(|t| !seen_tiers.contains(*t)).copied().collect();
    missing.sort_unstable();
    if !missing.is_empty() {
        lines.push(format!(
            "# no candidate above zero for tier(s): {}; a roll needs all three, author one or import a shared well",
            missing.join(", ")
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_dense_in_swiss_terms_ranks_that_tradition_first() {
        let text = "Helvetica and Akzidenz grotesk on a declared grid system, flush left ragged right.";
        let ranked = detect(text);
        assert_eq!(ranked[0].id, "swiss-international-typographic");
        assert!(ranked[0].score > 0.0);
    }

    #[test]
    fn confidence_is_score_over_three_capped_at_one() {
        let text = "helvetica akzidenz grotesk grid system müller-brockmann flush left ragged right univers typographic grid sans serif";
        let ranked = detect(text);
        let swiss = ranked.iter().find(|r| r.id == "swiss-international-typographic").unwrap();
        // 11 strong terms all present -> score 11.0, confidence min(11/3, 1) = 1.0.
        assert_eq!(swiss.confidence, 1.0);
    }

    #[test]
    fn ties_break_by_id_ascending() {
        let ranked = detect("nothing in this text matches any tradition's vocabulary at all");
        assert!(ranked.iter().all(|r| r.score == 0.0));
        let ids: Vec<&str> = ranked.iter().map(|r| r.id).collect();
        let mut sorted_ids = ids.clone();
        sorted_ids.sort_unstable();
        assert_eq!(ids, sorted_ids);
    }

    #[test]
    fn wells_draft_names_every_missing_tier_when_nothing_scores() {
        let ranked = detect("nothing in this text matches any tradition's vocabulary at all");
        let draft = wells_draft("src", &ranked, 6);
        assert!(draft.contains("graphic"));
        assert!(draft.contains("interaction"));
        assert!(draft.contains("atmosphere"));
        assert!(draft.contains("no candidate above zero"));
    }

    #[test]
    fn wells_draft_omits_a_tier_once_it_has_a_scored_candidate() {
        let text = "helvetica akzidenz grotesk grid system flush left ragged right \
                    wayfinding signage directional sign panel trailblazer \
                    occult gothic grimoire sigil illuminated vellum";
        let ranked = detect(text);
        let draft = wells_draft("src", &ranked, 6);
        assert!(!draft.contains("no candidate above zero"), "{draft}");
    }
}
