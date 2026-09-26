//! Port of `catalog_db/claims.py`'s Layform-pattern import (the `claims`
//! CLI verb): reads attributed claims out of a Layform repo checkout and
//! writes `claims`/`claim_entries`/`claim_evidence` rows. The prescreen
//! path (`prescreen.py`, a paid MiniMax vision call) stays out of scope --
//! see `ancient-tumbling-riddle.md`'s Phase 5 scope note.
use super::{Db, Result};
use serde_json::Value;
use std::path::Path;

pub struct ClaimsArgs<'a> {
    pub layform_repo: &'a Path,
    pub commit: Option<&'a str>,
    pub patterns: Option<&'a str>,
}

/// TODO(Phase 5, wave 1): port `catalog_db/claims.py` minus its prescreen
/// call. The importer must refuse a changed claim rather than revise one in
/// place (`claim_history` has no writer yet in Python either -- see
/// `migration-5.sql`'s comment on `claim_history`); preserve that refusal.
pub fn import_claims(_db: &Db, _args: ClaimsArgs) -> Result<Value> {
    Err("catalog-db claims: not yet ported to Rust (Phase 5 in progress); use `uv run python -m catalog_db claims` in the private repo for now".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_pending_the_real_port() {}
}
