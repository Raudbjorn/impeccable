//! Port of `catalog_db/ingest.py`'s `import_catalog`: a transactional,
//! idempotent import of the ingredient JSON files + `extract/sources.tsv`
//! manifest into the catalog database's relational tables (sources,
//! manuals, pages, spans, entries, entry_sources, evidence, reviews,
//! metadata). Re-running an unchanged input must be a no-op; re-running a
//! changed one must apply only the delta, never duplicate rows.
use super::{Db, Result};
use serde_json::Value;
use std::path::Path;

pub struct ImportArgs<'a> {
    pub ingredients_dir: &'a Path,
    pub manifest: &'a Path,
    pub rolls: &'a Path,
}

/// TODO(Phase 5, wave 1): port `catalog_db/ingest.py` in full, including
/// `docling_spans()` (walking a `DoclingDocument` v1.10.0 export's
/// `texts`/`pictures`/`tables` against `super::super::docling_reader`) and
/// the native-text fallback for any page with no active non-picture span
/// (`page.get_text("blocks")` in Python; the Rust equivalent is
/// `super::super::xberg_extract`'s own native path -- there is no separate
/// fallback function to write, `xberg_extract` already covers "the general
/// case", per `ancient-tumbling-riddle.md`'s Phase 3 write-up).
pub fn import_catalog(_db: &Db, _args: ImportArgs) -> Result<Value> {
    Err("catalog-db import: not yet ported to Rust (Phase 5 in progress); use `uv run python -m catalog_db import` in the private repo for now".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_pending_the_real_port() {}
}
