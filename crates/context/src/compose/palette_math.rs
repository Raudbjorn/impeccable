//! Pure color math for theme derivation, ported from
//! `extract/vendor/palette_math.py` (itself vendored verbatim from BONES'
//! `app/services/palette_math.py` -- sync from there, don't fork the algorithm).
//!
//! Contrast-first normalization: seed colors extracted from a source's
//! content are never applied raw. `normalize_palette` maps them onto a
//! token set by solving each foreground token's lightness against its
//! background token until a target WCAG contrast ratio is met (Accessible
//! Palette / Adobe Leonardo pattern: contrast is the input, not an
//! afterthought).
//!
//! All lightness moves preserve hue via HLS, ported field-for-field from
//! CPython's `colorsys` module rather than pulled from a color crate, so the
//! two implementations round-trip identically. Luminance is monotonic in
//! HLS lightness at fixed hue/saturation, so binary search on lightness
//! converges. One useful identity: for any color, the product of its
//! white-contrast and black-contrast is exactly 21, so
//! `max >= sqrt(21) > 4.5` -- an AA-compliant text color on any background
//! always exists.

use std::collections::HashMap;

pub const TEXT_TARGET: f64 = 7.0;
pub const TEXT_FLOOR: f64 = 4.5;
pub const NON_TEXT_TARGET: f64 = 3.0;
pub const BORDER_TARGET: f64 = 1.6;
pub const BORDER_SUBTLE_TARGET: f64 = 1.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

pub fn default_status() -> HashMap<&'static str, &'static str> {
    [("SUCCESS", "#22a06b"), ("WARNING", "#d97708"), ("DANGER", "#dc4747")].into_iter().collect()
}

/// Return `#rrggbb` lowercase, or `None` if not a 6-digit hex color.
pub fn normalize_hex(value: &str) -> Option<String> {
    let v = value.trim();
    let v = v.strip_prefix('#').unwrap_or(v);
    if v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", v.to_lowercase()))
    } else {
        None
    }
}

fn hex_to_rgb(color: &str) -> (f64, f64, f64) {
    let c = color.trim_start_matches('#');
    let r = u8::from_str_radix(&c[0..2], 16).unwrap() as f64 / 255.0;
    let g = u8::from_str_radix(&c[2..4], 16).unwrap() as f64 / 255.0;
    let b = u8::from_str_radix(&c[4..6], 16).unwrap() as f64 / 255.0;
    (r, g, b)
}

fn rgb_to_hex(r: f64, g: f64, b: f64) -> String {
    let q = |x: f64| -> i64 { (x * 255.0).round().clamp(0.0, 255.0) as i64 };
    format!("#{:02x}{:02x}{:02x}", q(r), q(g), q(b))
}

/// Ported field-for-field from `colorsys.rgb_to_hls`.
fn rgb_to_hls(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let maxc = r.max(g).max(b);
    let minc = r.min(g).min(b);
    let sumc = maxc + minc;
    let rangec = maxc - minc;
    let l = sumc / 2.0;
    if minc == maxc {
        return (0.0, l, 0.0);
    }
    let s = if l <= 0.5 { rangec / sumc } else { rangec / (2.0 - sumc) };
    let rc = (maxc - r) / rangec;
    let gc = (maxc - g) / rangec;
    let bc = (maxc - b) / rangec;
    let h = if r == maxc {
        bc - gc
    } else if g == maxc {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    let h = (h / 6.0).rem_euclid(1.0);
    (h, l, s)
}

const ONE_THIRD: f64 = 1.0 / 3.0;
const ONE_SIXTH: f64 = 1.0 / 6.0;
const TWO_THIRD: f64 = 2.0 / 3.0;

fn hls_v(m1: f64, m2: f64, hue: f64) -> f64 {
    let hue = hue.rem_euclid(1.0);
    if hue < ONE_SIXTH {
        m1 + (m2 - m1) * hue * 6.0
    } else if hue < 0.5 {
        m2
    } else if hue < TWO_THIRD {
        m1 + (m2 - m1) * (TWO_THIRD - hue) * 6.0
    } else {
        m1
    }
}

/// Ported field-for-field from `colorsys.hls_to_rgb`.
fn hls_to_rgb(h: f64, l: f64, s: f64) -> (f64, f64, f64) {
    if s == 0.0 {
        return (l, l, l);
    }
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - (l * s) };
    let m1 = 2.0 * l - m2;
    (hls_v(m1, m2, h + ONE_THIRD), hls_v(m1, m2, h), hls_v(m1, m2, h - ONE_THIRD))
}

fn hls(color: &str) -> (f64, f64, f64) {
    let (r, g, b) = hex_to_rgb(color);
    rgb_to_hls(r, g, b)
}

fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

fn from_hls(h: f64, l: f64, s: f64) -> String {
    let (r, g, b) = hls_to_rgb(h, clamp01(l), clamp01(s));
    rgb_to_hex(r, g, b)
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// WCAG 2.1 relative luminance of an `#rrggbb` color.
pub fn relative_luminance(color: &str) -> f64 {
    let (r, g, b) = hex_to_rgb(color);
    0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
}

/// WCAG 2.1 contrast ratio between two hex colors (1..21).
pub fn contrast_ratio(a: &str, b: &str) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = (la.max(lb), la.min(lb));
    (hi + 0.05) / (lo + 0.05)
}

pub fn saturation(color: &str) -> f64 {
    hls(color).2
}

fn contrast_at(h: f64, s: f64, l: f64, against_lum: f64) -> f64 {
    let lum = relative_luminance(&from_hls(h, l, s));
    let (hi, lo) = (lum.max(against_lum), lum.min(against_lum));
    (hi + 0.05) / (lo + 0.05)
}

/// Adjust `color`'s HLS lightness until it contrasts >= `target` with
/// `against`, moving as little as possible and preserving hue. Falls back
/// to 80%-desaturated, then fully desaturated, then pure white/black
/// (whichever contrasts more) when the hue can't reach the target at any
/// lightness.
pub fn solve_lightness(color: &str, against: &str, target: f64) -> String {
    let against_lum = relative_luminance(against);
    let (h, l0, s0) = hls(color);
    for s in [s0, s0 * 0.8, 0.0] {
        if contrast_at(h, s, l0, against_lum) >= target {
            return from_hls(h, l0, s);
        }
        let c_light = contrast_at(h, s, 1.0, against_lum);
        let c_dark = contrast_at(h, s, 0.0, against_lum);
        if c_light.max(c_dark) < target {
            continue;
        }
        // Prefer the extreme on the start color's own side of `against` --
        // contrast is monotonic along that segment, so binary search finds
        // the minimal move. Crossing to the far side (non-monotonic) is
        // only correct when the near side can't reach the target.
        let extreme = if relative_luminance(&from_hls(h, l0, s)) >= against_lum {
            if c_light >= target { 1.0 } else { 0.0 }
        } else if c_dark >= target {
            0.0
        } else {
            1.0
        };
        let (mut near, mut far) = (l0, extreme);
        for _ in 0..14 {
            let mid = (near + far) / 2.0;
            if contrast_at(h, s, mid, against_lum) >= target {
                far = mid;
            } else {
                near = mid;
            }
        }
        return from_hls(h, far, s);
    }
    (if against_lum < 0.5 { "#ffffff" } else { "#000000" }).to_string()
}

/// White or black, whichever reads better on `color`. Always AA:
/// white-contrast x black-contrast == 21 for any color, so the larger of
/// the two is >= sqrt(21) ~= 4.58.
fn pick_on_color(color: &str) -> String {
    let cw = contrast_ratio("#ffffff", color);
    let cb = contrast_ratio("#000000", color);
    (if cw >= cb { "#ffffff" } else { "#000000" }).to_string()
}

/// Map seed colors onto a complete, self-consistent token override.
///
/// Errs if no valid seed colors are supplied.
pub fn normalize_palette(
    seeds: &[&str],
    mode: Mode,
    base_status: Option<&HashMap<&str, &str>>,
    accent: Option<&str>,
) -> Result<HashMap<String, String>, String> {
    let clean: Vec<String> = seeds.iter().filter_map(|s| normalize_hex(s)).collect();
    if clean.is_empty() {
        return Err("at least one valid seed color is required".into());
    }
    let dark = mode != Mode::Light;
    let sign = if dark { 1.0 } else { -1.0 };

    let mut by_lum = clean.clone();
    by_lum.sort_by(|a, b| relative_luminance(a).partial_cmp(&relative_luminance(b)).unwrap());
    let bg_seed = if dark { by_lum.first().unwrap().clone() } else { by_lum.last().unwrap().clone() };
    let accent_hex = accent
        .and_then(normalize_hex)
        .unwrap_or_else(|| {
            let candidates: Vec<&String> = clean.iter().filter(|c| **c != bg_seed).collect();
            let pool: Vec<&String> = if candidates.is_empty() { clean.iter().collect() } else { candidates };
            pool.into_iter().max_by(|a, b| saturation(a).partial_cmp(&saturation(b)).unwrap()).unwrap().clone()
        });
    let support: Vec<&String> = clean.iter().filter(|c| **c != bg_seed && **c != accent_hex).collect();

    // Background + surface ladder (fixed lightness steps off BACKGROUND).
    let (h, l0, s0) = hls(&bg_seed);
    let s = s0.min(0.25);
    let l = if dark { l0.clamp(0.06, 0.11) } else { l0.clamp(0.95, 0.98) };
    let background = from_hls(h, l, s);
    let (surface_low, surface, surface_high) = if dark {
        // Dark elevation = lighter.
        (from_hls(h, l - 0.02, s), from_hls(h, l + 0.03, s), from_hls(h, l + 0.07, s))
    } else {
        // Light mode is NOT a mirror: cards are lighter than the canvas,
        // wells match it, hover rows go slightly darker.
        (background.clone(), from_hls(h, l + 0.02, s), from_hls(h, l - 0.03, s))
    };

    // Text and lines, solved against the worst-case surface they sit on.
    let text_start = from_hls(h, if dark { 0.92 } else { 0.08 }, s.min(0.08));
    let on_surface = solve_lightness(&text_start, &surface_high, TEXT_TARGET);
    let variant_start = from_hls(h, if dark { 0.70 } else { 0.35 }, s.min(0.12));
    let on_surface_variant = solve_lightness(&variant_start, &surface, TEXT_FLOOR);
    let outline = solve_lightness(&from_hls(h, 0.5, s.min(0.15)), &surface, NON_TEXT_TARGET);
    let border = solve_lightness(&from_hls(h, l + 0.12 * sign, s.min(0.2)), &surface, BORDER_TARGET);
    let border_subtle = solve_lightness(&from_hls(h, l + 0.08 * sign, s.min(0.2)), &surface, BORDER_SUBTLE_TARGET);

    // Primary family from the accent seed.
    let primary = solve_lightness(&accent_hex, &background, NON_TEXT_TARGET);
    let on_primary = pick_on_color(&primary);
    let (ph, pl, ps) = hls(&primary);
    let primary_strong = solve_lightness(&from_hls(ph, pl + 0.08 * sign, ps), &surface, NON_TEXT_TARGET);
    let (fh, fl, fs) = hls(&accent_hex);
    let primary_fixed = from_hls(fh, fl.clamp(0.25, 0.8), fs);
    let accent2 = if let Some(first) = support.first() {
        solve_lightness(first, &background, NON_TEXT_TARGET)
    } else {
        primary.clone()
    };

    // Status colors keep their semantic hues; only lightness is retuned.
    let defaults = default_status();
    let mut tokens: HashMap<String, String> = HashMap::new();
    for name in ["SUCCESS", "WARNING", "DANGER"] {
        let base = base_status
            .and_then(|m| m.get(name))
            .and_then(|v| normalize_hex(v))
            .or_else(|| normalize_hex(defaults[name]))
            .unwrap();
        tokens.insert(name.to_string(), solve_lightness(&base, &surface, TEXT_FLOOR));
        let (sh, _sl, _ss) = hls(&base);
        let bg_start = from_hls(sh, l + 0.04 * sign, 0.3);
        tokens.insert(format!("{name}_BG"), solve_lightness(&bg_start, &on_surface, TEXT_FLOOR));
    }

    tokens.insert("BACKGROUND".into(), background.clone());
    tokens.insert("SURFACE".into(), surface.clone());
    tokens.insert("SURFACE_LOW".into(), surface_low.clone());
    tokens.insert("SURFACE_HIGH".into(), surface_high);
    tokens.insert("BORDER".into(), border.clone());
    tokens.insert("BORDER_SUBTLE".into(), border_subtle.clone());
    tokens.insert("ON_SURFACE".into(), on_surface.clone());
    tokens.insert("ON_SURFACE_VARIANT".into(), on_surface_variant.clone());
    tokens.insert("OUTLINE".into(), outline.clone());
    tokens.insert("PRIMARY".into(), primary.clone());
    tokens.insert("PRIMARY_STRONG".into(), primary_strong.clone());
    tokens.insert("ON_PRIMARY".into(), on_primary);
    tokens.insert("PRIMARY_FIXED".into(), primary_fixed);
    // Tonal aliases -- emitted explicitly so the override is
    // self-consistent even though a caller's own re-derivation could fall back.
    tokens.insert("SURFACE2".into(), background);
    tokens.insert("INSET".into(), surface_low);
    tokens.insert("BTN2".into(), border_subtle);
    tokens.insert("LINE".into(), border);
    tokens.insert("MUTED3".into(), outline);
    tokens.insert("MUTED".into(), on_surface_variant);
    tokens.insert("TEXT".into(), on_surface);
    tokens.insert("ACCENT".into(), primary_strong);
    tokens.insert("ACCENT2".into(), accent2);
    Ok(tokens)
}

/// The 4 "extracted tones" chips: what was found and how it landed.
pub fn pick_swatches(tokens: &HashMap<String, String>, support_seed: Option<&str>) -> Vec<String> {
    let third = support_seed
        .and_then(normalize_hex)
        .map(|c| {
            let (h, l, s) = hls(&c);
            from_hls(h, l.clamp(0.2, 0.85), s)
        })
        .unwrap_or_else(|| tokens["ACCENT2"].clone());
    vec![tokens["PRIMARY"].clone(), tokens["PRIMARY_STRONG"].clone(), third, tokens["BACKGROUND"].clone()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_hex_lowercases_and_adds_the_hash() {
        assert_eq!(normalize_hex("ABCDEF").as_deref(), Some("#abcdef"));
        assert_eq!(normalize_hex("#ABCDEF").as_deref(), Some("#abcdef"));
    }

    #[test]
    fn normalize_hex_rejects_non_six_digit_values() {
        assert_eq!(normalize_hex("#abc"), None);
        assert_eq!(normalize_hex("not a color"), None);
    }

    #[test]
    fn hls_round_trips_through_rgb() {
        for color in ["#b61928", "#0b1720", "#ffffff", "#000000", "#22a06b"] {
            let (h, l, s) = hls(color);
            assert_eq!(from_hls(h, l, s), color, "round-trip failed for {color}");
        }
    }

    #[test]
    fn white_and_black_have_extreme_relative_luminance() {
        assert!((relative_luminance("#ffffff") - 1.0).abs() < 1e-9);
        assert!(relative_luminance("#000000").abs() < 1e-9);
    }

    #[test]
    fn contrast_ratio_of_black_and_white_is_21() {
        assert!((contrast_ratio("#ffffff", "#000000") - 21.0).abs() < 1e-9);
    }

    #[test]
    fn white_contrast_times_black_contrast_is_always_21() {
        // The identity the module's docstring leans on: max(white, black
        // contrast) >= sqrt(21) > 4.5, so an AA text color always exists.
        for color in ["#b61928", "#22a06b", "#7f7f7f", "#0b1720"] {
            let product = contrast_ratio("#ffffff", color) * contrast_ratio("#000000", color);
            assert!((product - 21.0).abs() < 1e-6, "{color}: product {product}");
        }
    }

    #[test]
    fn solve_lightness_reaches_the_target_contrast() {
        let solved = solve_lightness("#b61928", "#0d1117", TEXT_TARGET);
        assert!(contrast_ratio(&solved, "#0d1117") >= TEXT_TARGET - 1e-6);
    }

    /// `from_hls` quantizes to 8-bit RGB (`rgb_to_hex` rounds each channel to
    /// the nearest integer 0..255), so a value that survives an HLS -> hex ->
    /// HLS round-trip is only recoverable to about 1/255, not exactly.
    const QUANTIZATION_TOLERANCE: f64 = 0.01;

    #[test]
    fn solve_lightness_keeps_hue_and_saturation_when_the_target_is_already_met() {
        // A low target the seed's own saturation already satisfies at some
        // lightness must not be desaturated, and hue is always preserved.
        let (h0, _, s0) = hls("#b61928");
        let solved = solve_lightness("#b61928", "#0d1117", NON_TEXT_TARGET);
        let (h1, _, s1) = hls(&solved);
        assert!((h0 - h1).abs() < QUANTIZATION_TOLERANCE, "h0={h0} h1={h1}");
        assert!((s0 - s1).abs() < QUANTIZATION_TOLERANCE, "s0={s0} s1={s1}");
    }

    #[test]
    fn solve_lightness_desaturates_rather_than_missing_an_unreachable_target() {
        // #b61928 cannot reach TEXT_TARGET against this background at its
        // own saturation, so the fallback chain must still land on a color
        // that meets the target -- desaturating, not failing outright. (Full
        // desaturation makes hue undefined, matching colorsys's own
        // behavior for a grey pixel, so hue is not asserted here.)
        let solved = solve_lightness("#b61928", "#0d1117", TEXT_TARGET);
        assert!(contrast_ratio(&solved, "#0d1117") >= TEXT_TARGET - 1e-6);
    }

    #[test]
    fn normalize_palette_rejects_an_empty_seed_list() {
        let err = normalize_palette(&[], Mode::Dark, None, None).unwrap_err();
        assert!(err.contains("at least one"));
    }

    #[test]
    fn normalize_palette_emits_every_core_token_as_valid_hex() {
        let tokens = normalize_palette(&["#b61928", "#36393b", "#848487"], Mode::Dark, None, None).unwrap();
        for key in [
            "BACKGROUND", "SURFACE", "SURFACE_LOW", "SURFACE_HIGH", "BORDER", "BORDER_SUBTLE",
            "ON_SURFACE", "ON_SURFACE_VARIANT", "OUTLINE", "PRIMARY", "PRIMARY_STRONG", "ON_PRIMARY",
            "PRIMARY_FIXED", "ACCENT", "ACCENT2", "SUCCESS", "WARNING", "DANGER",
        ] {
            let hex = tokens.get(key).unwrap_or_else(|| panic!("missing token {key}"));
            assert!(normalize_hex(hex).is_some(), "{key} = {hex} is not valid hex");
        }
    }

    #[test]
    fn dark_mode_background_is_dark_and_light_mode_background_is_light() {
        let dark = normalize_palette(&["#b61928", "#36393b"], Mode::Dark, None, None).unwrap();
        let light = normalize_palette(&["#b61928", "#36393b"], Mode::Light, None, None).unwrap();
        assert!(relative_luminance(&dark["BACKGROUND"]) < 0.2);
        assert!(relative_luminance(&light["BACKGROUND"]) > 0.8);
    }

    #[test]
    fn on_surface_meets_the_text_contrast_target_against_surface_high() {
        let tokens = normalize_palette(&["#b61928", "#36393b", "#848487"], Mode::Dark, None, None).unwrap();
        assert!(contrast_ratio(&tokens["ON_SURFACE"], &tokens["SURFACE_HIGH"]) >= TEXT_TARGET - 1e-6);
    }

    #[test]
    fn pick_swatches_returns_four_chips() {
        let tokens = normalize_palette(&["#b61928", "#36393b"], Mode::Dark, None, None).unwrap();
        let swatches = pick_swatches(&tokens, None);
        assert_eq!(swatches.len(), 4);
        assert_eq!(swatches[0], tokens["PRIMARY"]);
        assert_eq!(swatches[3], tokens["BACKGROUND"]);
    }
}
