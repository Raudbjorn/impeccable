//! Palette abstention, ported from `extract/derive.py`'s `chroma_support` and
//! `accent_decision`. This is the whole-source k-means clustering pipeline's
//! abstention half only -- the pixel sampling and clustering themselves need
//! real page renders and land with the xberg-backed extraction lane.
//!
//! `derive.py` used to always return an accent: the most saturated of five
//! cluster seeds, which on a document with no colour is whichever grey
//! happens to be least grey. Abstention is reported as a value, never as
//! `null`, because `world-theme.mjs` dereferences `derived.accentSeed.hex`
//! unconditionally -- a crash is worse than a degrade.

use serde::Serialize;

/// A pixel below this chroma is dropped as paper or ink at the extremes. An
/// accent below the same floor is the pipeline contradicting itself.
pub const ACCENT_CHROMA_FLOOR: f64 = 12.0;
/// A seed can be chromatic while the cluster behind it is not. Three coloured
/// pixels in a thousand is not a document's chromatic identity.
pub const ACCENT_SUPPORT_FLOOR: f64 = 0.02;
const PAPER_MEAN: f64 = 232.0;
const INK_MEAN: f64 = 24.0;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChromaSupport {
    pub seed_chroma: i64,
    pub seed_mean: i64,
    pub chromatic_share: f64,
    pub pixels: usize,
    pub chromatic_pixels: usize,
}

/// How much chromatic evidence stands behind a seed. `seed_chroma` is the
/// seed colour's own chroma (max-min of the RGB mean): a grey seed cannot be
/// an accent whatever supports it. `chromatic_share` is the fraction of the
/// cluster's pixels that are themselves chromatic.
pub fn chroma_support(pixels: &[[f64; 3]]) -> ChromaSupport {
    if pixels.is_empty() {
        return ChromaSupport { seed_chroma: 0, seed_mean: 0, chromatic_share: 0.0, pixels: 0, chromatic_pixels: 0 };
    }
    let n = pixels.len();
    let chromatic_pixels = pixels
        .iter()
        .filter(|p| p.iter().cloned().fold(f64::MIN, f64::max) - p.iter().cloned().fold(f64::MAX, f64::min) >= ACCENT_CHROMA_FLOOR)
        .count();
    let mut centre = [0.0f64; 3];
    for p in pixels {
        for i in 0..3 {
            centre[i] += p[i];
        }
    }
    for c in &mut centre {
        *c /= n as f64;
    }
    let centre_max = centre.iter().cloned().fold(f64::MIN, f64::max);
    let centre_min = centre.iter().cloned().fold(f64::MAX, f64::min);
    let centre_mean = centre.iter().sum::<f64>() / 3.0;
    ChromaSupport {
        seed_chroma: (centre_max - centre_min).round() as i64,
        seed_mean: centre_mean.round() as i64,
        chromatic_share: round4(chromatic_pixels as f64 / n as f64),
        pixels: n,
        chromatic_pixels,
    }
}

#[derive(Debug, Clone)]
pub struct Seed {
    pub hex: String,
    pub page: Option<String>,
    pub support: ChromaSupport,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CandidateEvidence {
    pub hex: String,
    #[serde(flatten)]
    pub support: ChromaSupport,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccentDecision {
    pub abstained: bool,
    pub hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closest: Option<String>,
    pub chroma_support: Option<ChromaSupport>,
    pub candidates: Vec<CandidateEvidence>,
}

/// The first supported seed in the caller's own order, or a stated
/// abstention. Deliberately does not rank: the caller passes seeds already
/// ordered by its own policy, and this only filters, so abstention never
/// reorders or upgrades a pick that ranking did not already choose.
pub fn accent_decision(seeds: &[Seed]) -> AccentDecision {
    let candidates: Vec<CandidateEvidence> =
        seeds.iter().map(|s| CandidateEvidence { hex: s.hex.clone(), support: s.support.clone() }).collect();
    let supported = seeds.iter().find(|s| {
        s.support.seed_chroma as f64 >= ACCENT_CHROMA_FLOOR
            && s.support.chromatic_share >= ACCENT_SUPPORT_FLOOR
            && (INK_MEAN..=PAPER_MEAN).contains(&(s.support.seed_mean as f64))
    });
    match supported {
        Some(pick) => AccentDecision {
            abstained: false,
            hex: Some(pick.hex.clone()),
            page: pick.page.clone(),
            reason: None,
            closest: None,
            chroma_support: Some(pick.support.clone()),
            candidates,
        },
        None => {
            let best = seeds.iter().max_by_key(|s| s.support.seed_chroma);
            AccentDecision {
                abstained: true,
                hex: None,
                page: None,
                reason: Some(format!(
                    "no seed carries chromatic evidence: none reaches chroma {} with {:.0}% of its cluster chromatic \
                     while sitting between the ink and paper bands ({}-{})",
                    ACCENT_CHROMA_FLOOR as i64,
                    ACCENT_SUPPORT_FLOOR * 100.0,
                    INK_MEAN as i64,
                    PAPER_MEAN as i64
                )),
                closest: best.map(|s| s.hex.clone()),
                chroma_support: best.map(|s| s.support.clone()),
                candidates,
            }
        }
    }
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(rgb: [f64; 3], count: usize) -> Vec<[f64; 3]> {
        vec![rgb; count]
    }
    fn seed(hex: &str, support: ChromaSupport) -> Seed {
        Seed { hex: hex.to_string(), page: None, support }
    }

    #[test]
    fn a_grey_seed_has_no_chroma_support() {
        // #e0e0e0 is the accent ibmr-style derived before abstention existed.
        // Its own chroma is zero.
        let support = chroma_support(&block([224.0, 224.0, 224.0], 500));
        assert_eq!(support.seed_chroma, 0);
        assert_eq!(support.chromatic_share, 0.0);
    }

    #[test]
    fn a_printed_red_has_chroma_support() {
        let mut pixels = block([182.0, 25.0, 40.0], 450);
        pixels.extend(block([200.0, 200.0, 200.0], 50));
        let support = chroma_support(&pixels);
        assert!(support.seed_chroma as f64 >= ACCENT_CHROMA_FLOOR);
        assert!(support.chromatic_share > 0.8);
    }

    #[test]
    fn a_document_with_no_colour_abstains_rather_than_returning_a_grey() {
        let seeds = vec![
            seed("#e0e0e0", chroma_support(&block([224.0, 224.0, 224.0], 400))),
            seed("#cdcdcd", chroma_support(&block([205.0, 205.0, 205.0], 300))),
            seed("#ababab", chroma_support(&block([171.0, 171.0, 171.0], 300))),
        ];
        let decision = accent_decision(&seeds);
        assert!(decision.abstained);
        assert!(decision.hex.is_none());
        assert!(decision.reason.is_some());
    }

    #[test]
    fn a_supported_accent_is_returned_with_its_evidence() {
        let seeds = vec![
            seed("#dfdede", chroma_support(&block([223.0, 222.0, 222.0], 900))),
            seed("#b61928", chroma_support(&block([182.0, 25.0, 40.0], 300))),
        ];
        let decision = accent_decision(&seeds);
        assert!(!decision.abstained);
        assert_eq!(decision.hex.as_deref(), Some("#b61928"));
        assert!(decision.chroma_support.unwrap().seed_chroma as f64 >= ACCENT_CHROMA_FLOOR);
    }

    #[test]
    fn a_chromatic_seed_with_almost_no_support_abstains() {
        // A seed can be chromatic while the cluster behind it is not. One
        // stray coloured pixel per thousand is not a document's chromatic
        // identity.
        let mut thin = block([182.0, 25.0, 40.0], 3);
        thin.extend(block([200.0, 200.0, 200.0], 997));
        let decision = accent_decision(&[seed("#b61928", chroma_support(&thin))]);
        assert!(decision.abstained);
        assert!(chroma_support(&thin).chromatic_share < ACCENT_SUPPORT_FLOOR);
    }

    #[test]
    fn a_pixel_below_the_ink_band_abstains_even_with_chroma() {
        // #0b1720: chroma 21, mean 22 -- dark blue-black ink that happens to
        // carry enough chroma to escape the paper/ink filter upstream.
        let decision = accent_decision(&[seed("#0b1720", chroma_support(&block([11.0, 23.0, 32.0], 500)))]);
        assert!(decision.abstained);
    }

    #[test]
    fn a_pixel_between_the_ink_and_paper_bands_with_chroma_is_accepted() {
        let decision = accent_decision(&[seed("#b61928", chroma_support(&block([182.0, 25.0, 40.0], 500)))]);
        assert!(!decision.abstained);
    }

    #[test]
    fn a_supported_accent_survives_abstention_unchanged() {
        // Abstention filters; it must not rerank. These are NASA 1976's
        // seeds, ordered as the existing saturation rule orders them, and
        // the answer must stay the accent that rule already gave.
        let seeds = vec![
            seed("#b61928", chroma_support(&block([182.0, 25.0, 40.0], 322))),
            seed("#36393b", chroma_support(&block([54.0, 57.0, 59.0], 900))),
            seed("#848487", chroma_support(&block([132.0, 132.0, 135.0], 1200))),
        ];
        let decision = accent_decision(&seeds);
        assert!(!decision.abstained);
        assert_eq!(decision.hex.as_deref(), Some("#b61928"));
    }
}
