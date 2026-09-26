//! `impeccable import <files...>` (Phase 6): the command that turns "run
//! five scripts by hand" into one invocation. For each file (already
//! shell-glob-expanded before this binary ever sees argv):
//!
//! 1. `super::xberg_extract` (Phase 3) extracts text + picture-region spans.
//! 2. `super::triage` (Phase 2) scores the source (identity manual /
//!    guidance / undetermined) unless `--kind` overrides it explicitly (the
//!    5 survey books in `/home/svnbjrn/dev/manuals` need `--kind survey`,
//!    since `triage.rs` deliberately does not invent a route the Python
//!    scorer never produces -- see the Phase 2 write-up).
//! 3. Draft candidate catalog entries from the extracted spans.
//! 4. `super::catalog::validate` (existing, unchanged) checks the draft.
//! 5. Land via `super::catalog_db::ingest` into the database named by
//!    `--db <path>` (required to target an existing catalog; omitted means
//!    a fresh project-local catalog, matching current single-project
//!    compose behavior).
//!
//! `--dry-run` prints the draft without writing -- this is the mode every
//! call against the real 638-entry catalog must use first (see the plan's
//! Phase 6 verification note: never land into the live catalog from an
//! agent or an unattended run without a human reviewing the draft first).
use super::state;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct ImportArgs<'a> {
    pub files: &'a [PathBuf],
    pub db: Option<&'a std::path::Path>,
    pub kind: Option<&'a str>,
    pub dry_run: bool,
}

/// TODO(Phase 6, wave 1, after catalog_db::ingest lands): implement the
/// pipeline described above. Until then this returns a named, loud error
/// rather than silently doing nothing or landing a half-implemented draft.
pub fn import(_cwd: &std::path::Path, _args: ImportArgs) -> state::Result<Value> {
    Err("impeccable import: not yet implemented (Phase 6 in progress)".into())
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

pub fn run(args: &[String], io: &mut impeccable_common::Io) -> i32 {
    if args.first().is_some_and(|a| a == "--help") {
        io.out("impeccable import <files...> [--db <path>] [--kind <survey|identity|guidance>] [--dry-run]\n");
        return 0;
    }
    let db = flag_value(args, "--db").map(|p| io.cwd.join(p));
    let kind = flag_value(args, "--kind");
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let mut files: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--db" | "--kind" => i += 2,
            "--dry-run" => i += 1,
            other => {
                files.push(io.cwd.join(other));
                i += 1;
            }
        }
    }
    let result = import(
        &io.cwd.clone(),
        ImportArgs { files: &files, db: db.as_deref(), kind, dry_run },
    );
    match result {
        Ok(value) => {
            io.out(&format!("{}\n", serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())));
            0
        }
        Err(error) => {
            io.err(&format!("{}\n", json!({"error": error})));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn placeholder_pending_the_real_port() {}
}
