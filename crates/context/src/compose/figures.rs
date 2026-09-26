//! Figure census: page-level image classification, ported from
//! `extract/figures.py`.
//!
//! Docling is not needed for the census part: it turns a per-page largest-
//! image area-fraction into one of `plate` / `illustrated` / `scan` /
//! `figure`, so the figure lane knows which pages to look at for
//! compositions. This stays page-granularity on purpose -- the existing
//! catalog cites sources at the manual+page level, never a sub-page
//! position (`lineage` prose citations, `catalog_db/citations.py`), so this
//! module does not need per-plate crop coordinates. Where sub-page detail
//! *is* wanted (a specific logo's bounding box), that's `picture`-kind spans
//! from `docling_reader.rs`/`xberg_extract.rs`, not this classifier.

use serde::Serialize;

/// One image covering this much of the page is a plate.
pub const PLATE_FRACTION: f64 = 0.45;
/// A single image covering nearly the whole page at 1 bit per component is a
/// scan (the document itself is an image).
pub const SCAN_FRACTION: f64 = 0.9;
/// Ignore icons and rules below this share of the page.
pub const SMALL_FRACTION: f64 = 0.004;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PageClass {
    /// A whole-page 1-bit raster: the document itself is an image.
    Scan,
    /// One image covering at least `PLATE_FRACTION` of the page.
    Plate,
    /// Three or more images on the page.
    Illustrated,
    /// One or two images, none large enough to be a plate.
    Figure,
}

/// One image on a page, the fields `figures.py`'s `SCAN_FRACTION`/`bpc`/
/// `color` check needs. `area_fraction` is already computed (image area in
/// page-inches / page area in inches) -- callers on the Docling path read it
/// from `pictures[].areaFraction`; callers on the xberg path compute it from
/// `ExtractedImage.width/height` against the page's own rendered dimensions.
pub struct PageImage {
    pub area_fraction: f64,
    /// 1 for a monochrome bilevel scan; `None` when the source (e.g. a
    /// Docling `pictures[]` entry) doesn't report bit depth.
    pub bits_per_component: Option<u32>,
    /// `true` for a grayscale or monochrome image; `None`/`false` otherwise.
    pub is_mono: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PageFigures {
    pub page_no: u32,
    pub class: PageClass,
    pub images: usize,
    pub largest_fraction: f64,
}

/// Classify one page from its images, largest-fraction first (mirrors
/// `figures.py`'s own `sorted(..., key=lambda i: -i["fraction"])`).
fn classify_page(page_no: u32, images: &[PageImage]) -> Option<PageFigures> {
    let images: Vec<&PageImage> = images.iter().filter(|i| i.area_fraction >= SMALL_FRACTION).collect();
    if images.is_empty() {
        return None;
    }
    let largest = images.iter().max_by(|a, b| a.area_fraction.partial_cmp(&b.area_fraction).unwrap())?;
    let class = if largest.area_fraction >= SCAN_FRACTION && largest.bits_per_component == Some(1) && largest.is_mono {
        PageClass::Scan
    } else if largest.area_fraction >= PLATE_FRACTION {
        PageClass::Plate
    } else if images.len() >= 3 {
        PageClass::Illustrated
    } else {
        PageClass::Figure
    };
    Some(PageFigures { page_no, class, images: images.len(), largest_fraction: largest.area_fraction })
}

/// Classify every page with at least one image above `SMALL_FRACTION`,
/// ordered by page number (mirrors `figures.py`'s `for pno in sorted(by_page)`).
pub fn classify_pages(pages: &[(u32, Vec<PageImage>)]) -> Vec<PageFigures> {
    let mut sorted: Vec<&(u32, Vec<PageImage>)> = pages.iter().collect();
    sorted.sort_by_key(|(page_no, _)| *page_no);
    sorted.into_iter().filter_map(|(page_no, images)| classify_page(*page_no, images)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(fraction: f64) -> PageImage {
        PageImage { area_fraction: fraction, bits_per_component: None, is_mono: false }
    }
    fn scan_image(fraction: f64) -> PageImage {
        PageImage { area_fraction: fraction, bits_per_component: Some(1), is_mono: true }
    }

    #[test]
    fn a_whole_page_monochrome_raster_is_a_scan() {
        let pages = vec![(1, vec![scan_image(0.95)])];
        let result = classify_pages(&pages);
        assert_eq!(result[0].class, PageClass::Scan);
    }

    #[test]
    fn a_large_color_image_at_scan_fraction_is_a_plate_not_a_scan() {
        // Same fraction as the scan case, but not monochrome bilevel --
        // scan requires bpc==1 AND mono, not just size.
        let pages = vec![(1, vec![image(0.95)])];
        let result = classify_pages(&pages);
        assert_eq!(result[0].class, PageClass::Plate);
    }

    #[test]
    fn one_image_over_plate_fraction_is_a_plate() {
        let pages = vec![(1, vec![image(0.5)])];
        assert_eq!(classify_pages(&pages)[0].class, PageClass::Plate);
    }

    #[test]
    fn three_or_more_small_images_is_illustrated() {
        let pages = vec![(1, vec![image(0.1), image(0.1), image(0.1)])];
        assert_eq!(classify_pages(&pages)[0].class, PageClass::Illustrated);
    }

    #[test]
    fn one_or_two_small_images_is_figure() {
        let pages = vec![(1, vec![image(0.1), image(0.1)])];
        assert_eq!(classify_pages(&pages)[0].class, PageClass::Figure);
    }

    #[test]
    fn images_below_small_fraction_are_ignored_entirely() {
        let pages = vec![(1, vec![image(0.001)])];
        assert!(classify_pages(&pages).is_empty());
    }

    #[test]
    fn a_page_with_no_images_above_the_floor_is_omitted_not_zero_classed() {
        let pages = vec![(1, vec![]), (2, vec![image(0.5)])];
        let result = classify_pages(&pages);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].page_no, 2);
    }

    #[test]
    fn pages_come_back_in_page_number_order_regardless_of_input_order() {
        let pages = vec![(3, vec![image(0.5)]), (1, vec![image(0.5)]), (2, vec![image(0.5)])];
        let result = classify_pages(&pages);
        assert_eq!(result.iter().map(|p| p.page_no).collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    #[test]
    fn classification_uses_the_largest_images_own_fraction_not_the_total() {
        let pages = vec![(1, vec![image(0.5), image(0.01), image(0.01)])];
        let result = classify_pages(&pages);
        assert_eq!(result[0].class, PageClass::Plate);
        assert_eq!(result[0].largest_fraction, 0.5);
        assert_eq!(result[0].images, 3);
    }
}
