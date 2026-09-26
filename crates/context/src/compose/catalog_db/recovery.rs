//! Port of `catalog_db/recovery.py`: recovery bundles for the catalog
//! database. A bundle is a consistent database copy plus a content-hashed
//! manifest of immutable files referenced by hash, published by writing a
//! `COMPLETE` marker last so a failed capture is never mistaken for a
//! finished one.
//!
//! **Preserve exactly**: recovery verbs never open the catalog through
//! `super::Db::connect` (which applies pending migrations on open --
//! reading a catalog that way while capturing it would rewrite the very
//! state being captured). Open the raw file read-only for hashing/copying
//! instead.
//!
//! **Two real deviations from Python to record loudly, not paper over**:
//! 1. Python's `capture()` uses `sqlite3.Connection.backup()`, a
//!    transactionally-consistent page-level copy that is safe even against
//!    a live WAL. `turso` has no proven equivalent (not verified in the
//!    Phase 4 spike). Check `turso`'s actual API for anything backup-like
//!    before assuming a plain `fs::copy` is safe; if none exists, checkpoint
//!    first (best-effort `PRAGMA wal_checkpoint(TRUNCATE)`, tolerant of the
//!    pragma not existing) and record in the manifest that the copy is a
//!    file copy, not an engine-level backup.
//! 2. Python's `_assert_queryable` after restore runs `SELECT count(*) FROM
//!    vectors`, refusing a bundle whose vector index cannot be queried. A
//!    turso-backed catalog never has a `vectors` table (vec0 is skipped on
//!    create, see `super::Db::connect`'s doc comment) -- so this check must
//!    become conditional (skip it, recording `"vectorsAvailable": false` in
//!    the manifest) rather than making every restore fail outright.
use super::Result;
use serde_json::Value;
use std::path::Path;

pub struct CaptureArgs<'a> {
    pub db_path: &'a Path,
    pub out_dir: &'a Path,
    pub external: &'a [std::path::PathBuf],
}

/// TODO(Phase 5, wave 1): port `capture()`.
pub fn capture(_args: CaptureArgs) -> Result<Value> {
    Err("catalog-db backup: not yet ported to Rust (Phase 5 in progress); use `uv run python -m catalog_db backup` in the private repo for now".into())
}

/// TODO(Phase 5, wave 1): port `verify()` / `read_manifest()` /
/// `_check_counts()`.
pub fn verify(_bundle: &Path, _strict: bool) -> Result<Value> {
    Err("catalog-db verify-bundle: not yet ported to Rust (Phase 5 in progress)".into())
}

/// TODO(Phase 5, wave 1): port `restore()`, with the vec0-queryability
/// caveat above.
pub fn restore(_bundle: &Path, _destination: &Path) -> Result<Value> {
    Err("catalog-db restore: not yet ported to Rust (Phase 5 in progress)".into())
}

/// `ownership_matrix()`: pure data, safe to port verbatim now (no I/O, no
/// turso dependency). Left as a TODO anyway so the agent keeps every row's
/// wording faithful to the Python source rather than re-summarizing it.
pub fn ownership_matrix() -> Vec<Value> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_pending_the_real_port() {}
}
