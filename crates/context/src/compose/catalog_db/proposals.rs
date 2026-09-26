//! Port of `catalog_db/proposals.py`: ranks source pages against an entry
//! (`propose-pages`), records a person's confirm/refute of one proposal
//! (`confirm-page`), reports confirmation rate (`proposal-ledger`), records
//! a reader-found link outside the ranking (`propose-page`), reads pages
//! named in lineage prose into proposals (`resolve-citations`), and scores
//! the ranker against hand-authored links (`calibrate-pages`).
//!
//! Inert without page embeddings (Voyage, out of scope this pass -- see
//! `ancient-tumbling-riddle.md`'s "Not claimed"): the ranking itself has no
//! real signal to rank on yet. Port the schema-facing plumbing (writing and
//! reading `page_proposals` rows, the confirm/refute state machine, the
//! ledger arithmetic) so the commands exist and behave correctly on
//! whatever proposals already exist; leave the actual similarity-ranking
//! call as a named, loud gap rather than a fabricated score.
use super::{Db, Result};
use serde_json::Value;

pub struct ProposePagesArgs<'a> {
    pub source: &'a str,
    pub top_k: u32,
}
pub struct ConfirmPageArgs<'a> {
    pub proposal_id: i64,
    pub by: &'a str,
    pub refute: bool,
    pub note: &'a str,
}
pub struct ProposalLedgerArgs<'a> {
    pub source: Option<&'a str>,
}
pub struct ProposePageArgs<'a> {
    pub entry_id: &'a str,
    pub page_id: i64,
}
pub struct ResolveCitationsArgs<'a> {
    pub source: Option<&'a str>,
}
pub struct CalibratePagesArgs<'a> {
    pub source: Option<&'a str>,
    pub top_k: u32,
}

/// TODO(Phase 5, wave 1): port the ranking plumbing; the similarity score
/// itself stays a named gap (no embeddings ported this pass).
pub fn propose_pages(_db: &Db, _args: ProposePagesArgs) -> Result<Value> {
    Err("catalog-db propose-pages: not yet ported to Rust (Phase 5 in progress)".into())
}
/// TODO(Phase 5, wave 1): port the confirm/refute state machine exactly,
/// including the schema's `CHECK((status = 'confirmed') = (evidence_id IS
/// NOT NULL))` and `CHECK((status = 'proposed') = (confirmed_by IS NULL))`
/// invariants (`migration-6.sql`) -- a confirmation must also write the
/// owning `evidence` row in the same transaction.
pub fn confirm_page(_db: &Db, _args: ConfirmPageArgs) -> Result<Value> {
    Err("catalog-db confirm-page: not yet ported to Rust (Phase 5 in progress)".into())
}
pub fn proposal_ledger(_db: &Db, _args: ProposalLedgerArgs) -> Result<Value> {
    Err("catalog-db proposal-ledger: not yet ported to Rust (Phase 5 in progress)".into())
}
pub fn propose_page(_db: &Db, _args: ProposePageArgs) -> Result<Value> {
    Err("catalog-db propose-page: not yet ported to Rust (Phase 5 in progress)".into())
}
pub fn resolve_citations(_db: &Db, _args: ResolveCitationsArgs) -> Result<Value> {
    Err("catalog-db resolve-citations: not yet ported to Rust (Phase 5 in progress)".into())
}
pub fn calibrate_pages(_db: &Db, _args: CalibratePagesArgs) -> Result<Value> {
    Err("catalog-db calibrate-pages: not yet ported to Rust (Phase 5 in progress)".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_pending_the_real_port() {}
}
