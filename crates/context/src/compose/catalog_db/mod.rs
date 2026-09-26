//! Rust port of the private repo's `catalog_db` Python package: a design
//! catalog (manuals/pages/spans/entries/evidence/claims/proposals/rolls),
//! stored in its own SQLite file via `turso`. This is a SEPARATE database
//! from compose's own `compose.sqlite` (`super::state::Store`) -- that one
//! holds a single compose project's draft/revision history; this one holds
//! the shared design catalog `impeccable import` (Phase 6) lands entries
//! into. See `ancient-tumbling-riddle.md`'s Phase 4 scope-correction note.
//!
//! `schema.sql`/`migration-N.sql` under `sql/` are vendored verbatim from
//! `catalog_db/schema.sql` and `catalog_db/migration-{2..7}.sql` in the
//! private repo -- DDL only, no catalog content, so this does not touch
//! CLAUDE.md's "never add catalog data files back to this repo" rule (that
//! rule is about the manuals/entries/reviews themselves, the paid-service
//! moat; a `CREATE TABLE` statement is not catalog data any more than the
//! Python source already ported into `compose/*.rs` in Phase 2 was).
pub mod claims;
pub mod ingest;
pub mod proposals;
pub mod recovery;

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, String>;

/// The schema version this build writes and expects, mirroring
/// `catalog_db/db.py`'s `CURRENT_USER_VERSION`.
pub const CURRENT_USER_VERSION: i64 = 7;

const SCHEMA_SQL: &str = include_str!("sql/schema.sql");
const MIGRATIONS: &[(i64, &str)] = &[
    (2, include_str!("sql/migration-2.sql")),
    (3, include_str!("sql/migration-3.sql")),
    (4, include_str!("sql/migration-4.sql")),
    (5, include_str!("sql/migration-5.sql")),
    (6, include_str!("sql/migration-6.sql")),
    (7, include_str!("sql/migration-7.sql")),
];

/// `entry_key` from `catalog_db/db.py`: taxonomy nodes (`well`/`family`/
/// `composition_family`) are namespaced by kind since their external ids are
/// not globally unique on their own; leaf entries (`concept`/`composition`)
/// use their external id directly.
pub fn entry_key(kind: &str, external_id: &str) -> String {
    if matches!(kind, "well" | "family" | "composition_family") {
        format!("{kind}:{external_id}")
    } else {
        external_id.to_string()
    }
}

/// Splits a SQL script into individual statements, tracking `BEGIN`/`CASE`
/// (push) and `END` (pop) as whole words wherever they occur in the byte
/// stream, and skipping `--` line comments, `/* */` block comments, and
/// `'...'`/`"..."` literals when scanning for the terminating `;`.
///
/// Load-bearing (Phase 4 spike finding): `turso::Connection::execute` on a
/// multi-statement string silently runs only the first statement and
/// returns `Ok` regardless -- no error, no partial-application warning.
/// Never pass a whole script to `execute`; always split first with this
/// function and execute one statement at a time, checking every result.
pub fn split_statements(sql: &str) -> Vec<String> {
    let chars: Vec<char> = sql.chars().collect();
    let n = chars.len();
    let mut i = 0;
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut depth: i32 = 0;
    let mut word = String::new();

    fn flush_word(word: &mut String, depth: &mut i32) {
        match word.to_ascii_uppercase().as_str() {
            "BEGIN" | "CASE" => *depth += 1,
            "END" => *depth -= 1,
            _ => {}
        }
        word.clear();
    }
    fn is_meaningful(stmt: &str) -> bool {
        let mut without_comments = String::new();
        let mut rest = stmt;
        while let Some(pos) = rest.find("--") {
            without_comments.push_str(&rest[..pos]);
            rest = match rest[pos..].find('\n') {
                Some(nl) => &rest[pos + nl..],
                None => "",
            };
        }
        without_comments.push_str(rest);
        !without_comments.trim().is_empty()
    }

    while i < n {
        let c = chars[i];
        if c == '-' && i + 1 < n && chars[i + 1] == '-' {
            if !word.is_empty() {
                flush_word(&mut word, &mut depth);
            }
            let start = i;
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            current.extend(&chars[start..i]);
            continue;
        }
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            if !word.is_empty() {
                flush_word(&mut word, &mut depth);
            }
            let start = i;
            i += 2;
            while i + 1 < n && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(n);
            current.extend(&chars[start..i]);
            continue;
        }
        if c == '\'' {
            if !word.is_empty() {
                flush_word(&mut word, &mut depth);
            }
            let start = i;
            i += 1;
            loop {
                if i >= n {
                    break;
                }
                if chars[i] == '\'' {
                    if i + 1 < n && chars[i + 1] == '\'' {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            current.extend(&chars[start..i]);
            continue;
        }
        if c == '"' {
            if !word.is_empty() {
                flush_word(&mut word, &mut depth);
            }
            let start = i;
            i += 1;
            while i < n && chars[i] != '"' {
                i += 1;
            }
            i = (i + 1).min(n);
            current.extend(&chars[start..i]);
            continue;
        }
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            current.push(c);
            i += 1;
            continue;
        }
        if !word.is_empty() {
            flush_word(&mut word, &mut depth);
        }
        if c == ';' && depth == 0 {
            current.push(c);
            let stmt = current.trim().to_string();
            if is_meaningful(&stmt) {
                statements.push(stmt);
            }
            current.clear();
            i += 1;
            continue;
        }
        current.push(c);
        i += 1;
    }
    if !word.is_empty() {
        flush_word(&mut word, &mut depth);
    }
    let tail = current.trim().to_string();
    if is_meaningful(&tail) {
        statements.push(tail);
    }
    statements
}

async fn pragma_user_version(conn: &turso::Connection) -> Result<i64> {
    let mut rows = conn
        .query("PRAGMA user_version", ())
        .await
        .map_err(|e| e.to_string())?;
    let row = rows
        .next()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("PRAGMA user_version returned no row")?;
    row.get_value(0)
        .map_err(|e| e.to_string())?
        .as_integer()
        .copied()
        .ok_or_else(|| "PRAGMA user_version returned a non-integer value".to_string())
}

async fn run_statements(conn: &turso::Connection, statements: &[String]) -> Result<()> {
    for stmt in statements {
        conn.execute(stmt, ())
            .await
            .map_err(|e| format!("{e}: {stmt}"))?;
    }
    Ok(())
}

/// A pre-migration backup, mirroring `catalog_db/db.py`'s `db.backup(...)`
/// calls: a plain file copy, since `turso` has no proven page-level backup
/// API equivalent to `sqlite3.Connection.backup()` (not verified in the
/// Phase 4 spike -- flagged, not assumed). Taken only when the target file
/// already has content, exactly when Python's own `path.stat().st_size`
/// check fires; a freshly created empty file needs no backup. Runs before
/// any statement of the step it guards, matching Python's ordering, so
/// there is no WAL file yet to worry about copying out of sync.
fn backup_before(path: &Path, tag: Option<&str>) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    if fs::metadata(path).map_err(|e| e.to_string())?.len() == 0 {
        return Ok(());
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let suffix = match tag {
        Some(t) => format!(".backup-{t}-{ts}"),
        None => format!(".backup-{ts}"),
    };
    fs::copy(path, format!("{}{suffix}", path.display())).map_err(|e| e.to_string())?;
    Ok(())
}

/// `connect()` options, mirroring `catalog_db/db.py`'s `connect(path, *,
/// create, migrate, read_only)` keyword flags exactly.
#[derive(Clone, Copy)]
pub struct ConnectOptions {
    pub create: bool,
    pub migrate: bool,
    pub read_only: bool,
}
impl Default for ConnectOptions {
    fn default() -> Self {
        Self {
            create: false,
            migrate: true,
            read_only: false,
        }
    }
}

/// An open catalog database. `connection()`/`block_on` are the primitives
/// `ingest`/`claims`/`proposals`/`recovery` build on: this module owns the
/// schema and the connect/migrate contract, not every query those modules
/// need, so their own async bodies just run through the one shared runtime
/// every `turso`-backed store in this crate already uses
/// (`super::state`'s, reused rather than duplicated).
pub struct Db {
    conn: turso::Connection,
    rt: &'static tokio::runtime::Runtime,
    pub path: PathBuf,
}

impl Db {
    pub fn connection(&self) -> &turso::Connection {
        &self.conn
    }
    pub fn block_on<F: std::future::Future>(&self, fut: F) -> F::Output {
        self.rt.block_on(fut)
    }

    /// Opens (optionally creating) the catalog database, applying any
    /// pending migrations in order -- `catalog_db/db.py`'s `connect()`
    /// ported statement-for-statement in intent:
    ///
    /// - `read_only && create` is rejected (a read-only open cannot create).
    /// - Missing file with `create: false` is a named, explicit error, not a
    ///   silent empty catalog.
    /// - A schema newer than this build understands is a hard error either
    ///   way.
    /// - `migrate: false` on an older-but-nonzero schema refuses in place,
    ///   naming the file and both versions -- protects a frozen experiment
    ///   database from being silently upgraded by whoever next opens it.
    /// - `read_only: true` opens at whatever schema is on disk and never
    ///   migrates; write enforcement is at the SQLite/turso engine level in
    ///   Python (`mode=ro` URI) but is application-level here (no read-only
    ///   open mode verified in `turso` yet) -- flagged, not silently assumed
    ///   equivalent.
    ///
    /// One statement the schema declares cannot be created: `CREATE VIRTUAL
    /// TABLE vectors USING vec0(...)` (turso has no sqlite-vec extension,
    /// confirmed in the Phase 4 spike). It is skipped on fresh create with a
    /// loud `eprintln!`, not silently dropped -- embeddings/vector search
    /// are unavailable on a turso-backed catalog until a compatible engine
    /// or extension exists. Every other statement in schema.sql and every
    /// migration runs unmodified.
    pub fn connect(path: &Path, opts: ConnectOptions) -> Result<Self> {
        if opts.read_only && opts.create {
            return Err("A read-only open cannot create a database".into());
        }
        if !opts.create && !path.exists() {
            return Err(format!(
                "No catalog database at {}; run catalog-db import first",
                path.display()
            ));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let rt = super::state::shared_runtime()?;
        let path_owned = path.to_path_buf();
        let conn = rt.block_on(async {
            let db = turso::Builder::new_local(
                path_owned.to_str().ok_or("Non-UTF8 database path")?,
            )
            .build()
            .await
            .map_err(|e| format!("{}: {e}", path_owned.display()))?;
            let conn = db
                .connect()
                .map_err(|e| format!("{}: {e}", path_owned.display()))?;
            let version = pragma_user_version(&conn).await?;
            if version > CURRENT_USER_VERSION {
                return Err(format!(
                    "{} is at schema {version}, newer than this build's {CURRENT_USER_VERSION}",
                    path_owned.display()
                ));
            }
            if opts.read_only {
                return Ok::<_, String>(conn);
            }
            if !opts.migrate && version > 0 && version < CURRENT_USER_VERSION {
                return Err(format!(
                    "{} is at schema {version} and this build is at {CURRENT_USER_VERSION}. \
                     Refusing to migrate it in place: pass migrate:true deliberately, or open \
                     it read-only. Finished experiments are kept as they were.",
                    path_owned.display()
                ));
            }
            if version == 0 {
                backup_before(&path_owned, None)?;
                let statements: Vec<String> = split_statements(SCHEMA_SQL)
                    .into_iter()
                    .filter(|stmt| {
                        let skip = stmt.to_ascii_uppercase().contains("CREATE VIRTUAL TABLE");
                        if skip {
                            eprintln!(
                                "catalog-db: skipping `{stmt}` -- turso has no sqlite-vec \
                                 extension; embeddings and vector search are unavailable on \
                                 this catalog until a compatible engine or extension exists"
                            );
                        }
                        !skip
                    })
                    .collect();
                run_statements(&conn, &statements).await?;
            }
            for (target, sql) in MIGRATIONS {
                if version < *target {
                    backup_before(&path_owned, Some(&format!("v{}", target - 1)))?;
                    run_statements(&conn, &split_statements(sql)).await?;
                }
            }
            Ok::<_, String>(conn)
        })?;
        Ok(Self {
            conn,
            rt,
            path: path.to_path_buf(),
        })
    }
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}
fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

/// `impeccable catalog-db <verb>`: the Rust-ported subset of
/// `catalog_db/__main__.py`'s CLI surface (`import`, `claims`,
/// `propose-pages`, `confirm-page`, `proposal-ledger`, `propose-page`,
/// `resolve-citations`, `calibrate-pages`, `backup`, `verify-bundle`,
/// `restore`, `ownership`). Every other Python verb (`doctor`,
/// `describe-image`, `export`, `snapshot`, `evidence`, `provenance`,
/// `embed`, `search`, `review`, `save-roll`, `session`, `replay`, `status`)
/// is not ported this pass and returns a named, loud error rather than a
/// generic "unknown command" -- the private repo's Python CLI is still the
/// place to run those. `--db <path>` names the catalog explicitly; there is
/// no default and no auto-discovery (see `state.rs`'s doc comment for the
/// same rule applied to compose's own project store).
pub fn run(args: &[String], io: &mut impeccable_common::Io) -> i32 {
    if args.is_empty() || args[0] == "--help" {
        io.out(
            "impeccable catalog-db <import|claims|propose-pages|confirm-page|proposal-ledger|propose-page|resolve-citations|calibrate-pages|backup|verify-bundle|restore|ownership> --db <path> [flags]\n",
        );
        return 0;
    }
    let verb = args[0].as_str();
    let rest = &args[1..];
    let Some(db_path) = flag_value(rest, "--db") else {
        io.err("--db <path> is required\n");
        return 1;
    };
    let db_path = io.cwd.join(db_path);
    let result: Result<Value> = match verb {
        "import" => {
            let ingredients_dir = io.cwd.join(flag_value(rest, "--ingredients").unwrap_or("ingredients"));
            let manifest = io.cwd.join(flag_value(rest, "--manifest").unwrap_or("extract/sources.tsv"));
            let rolls = io.cwd.join(flag_value(rest, "--rolls").unwrap_or("examples.v3.json"));
            Db::connect(&db_path, ConnectOptions { create: true, ..Default::default() }).and_then(|db| {
                ingest::import_catalog(
                    &db,
                    ingest::ImportArgs { ingredients_dir: &ingredients_dir, manifest: &manifest, rolls: &rolls },
                )
            })
        }
        "claims" => {
            let Some(layform) = flag_value(rest, "--layform") else {
                return err_out(io, "--layform <path> is required");
            };
            Db::connect(&db_path, ConnectOptions::default()).and_then(|db| {
                claims::import_claims(
                    &db,
                    claims::ClaimsArgs {
                        layform_repo: &io.cwd.join(layform),
                        commit: flag_value(rest, "--commit"),
                        patterns: flag_value(rest, "--patterns"),
                    },
                )
            })
        }
        "propose-pages" => {
            let Some(source) = flag_value(rest, "--source") else {
                return err_out(io, "--source is required");
            };
            let top_k = flag_value(rest, "--top-k").and_then(|v| v.parse().ok()).unwrap_or(5);
            Db::connect(&db_path, ConnectOptions::default())
                .and_then(|db| proposals::propose_pages(&db, proposals::ProposePagesArgs { source, top_k }))
        }
        "confirm-page" => {
            let (Some(proposal), Some(by)) = (flag_value(rest, "--proposal"), flag_value(rest, "--by")) else {
                return err_out(io, "--proposal <id> and --by <name> are required");
            };
            let Ok(proposal_id) = proposal.parse() else {
                return err_out(io, "--proposal must be an integer");
            };
            Db::connect(&db_path, ConnectOptions::default()).and_then(|db| {
                proposals::confirm_page(
                    &db,
                    proposals::ConfirmPageArgs {
                        proposal_id,
                        by,
                        refute: has_flag(rest, "--refute"),
                        note: flag_value(rest, "--note").unwrap_or(""),
                    },
                )
            })
        }
        "proposal-ledger" => Db::connect(&db_path, ConnectOptions::default())
            .and_then(|db| proposals::proposal_ledger(&db, proposals::ProposalLedgerArgs { source: flag_value(rest, "--source") })),
        "propose-page" => {
            let (Some(entry), Some(page)) = (flag_value(rest, "--entry"), flag_value(rest, "--page")) else {
                return err_out(io, "--entry <id> and --page <id> are required");
            };
            let Ok(page_id) = page.parse() else {
                return err_out(io, "--page must be an integer");
            };
            Db::connect(&db_path, ConnectOptions::default())
                .and_then(|db| proposals::propose_page(&db, proposals::ProposePageArgs { entry_id: entry, page_id }))
        }
        "resolve-citations" => Db::connect(&db_path, ConnectOptions::default())
            .and_then(|db| proposals::resolve_citations(&db, proposals::ResolveCitationsArgs { source: flag_value(rest, "--source") })),
        "calibrate-pages" => {
            let top_k = flag_value(rest, "--top-k").and_then(|v| v.parse().ok()).unwrap_or(5);
            Db::connect(&db_path, ConnectOptions::default()).and_then(|db| {
                proposals::calibrate_pages(&db, proposals::CalibratePagesArgs { source: flag_value(rest, "--source"), top_k })
            })
        }
        "backup" => {
            let Some(out) = flag_value(rest, "--out") else {
                return err_out(io, "--out <dir> is required");
            };
            let external: Vec<PathBuf> = rest
                .iter()
                .zip(rest.iter().skip(1))
                .filter(|(a, _)| a.as_str() == "--asset")
                .map(|(_, p)| io.cwd.join(p))
                .collect();
            recovery::capture(recovery::CaptureArgs { db_path: &db_path, out_dir: &io.cwd.join(out), external: &external })
        }
        "verify-bundle" => {
            let Some(bundle) = flag_value(rest, "--bundle") else {
                return err_out(io, "--bundle <dir> is required");
            };
            recovery::verify(&io.cwd.join(bundle), true)
        }
        "restore" => {
            let (Some(bundle), Some(to)) = (flag_value(rest, "--bundle"), flag_value(rest, "--to")) else {
                return err_out(io, "--bundle <dir> and --to <path> are required");
            };
            recovery::restore(&io.cwd.join(bundle), &io.cwd.join(to))
        }
        "ownership" => Ok(Value::Array(recovery::ownership_matrix())),
        other => Err(format!(
            "catalog-db {other}: not ported to Rust this pass; use `uv run python -m catalog_db {other}` in the private repo"
        )),
    };
    match result {
        Ok(value) => {
            io.out(&format!("{}\n", serde_json::to_string_pretty(&value).unwrap()));
            0
        }
        Err(error) => {
            io.err(&format!("{}\n", Value::String(error)));
            1
        }
    }
}

fn err_out(io: &mut impeccable_common::Io, message: &str) -> i32 {
    io.err(&format!("{message}\n"));
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_single_line_trigger_and_a_nested_case_correctly() {
        let sql = "CREATE TRIGGER t BEFORE INSERT ON x BEGIN SELECT CASE WHEN 1=1 THEN RAISE(ABORT,'no;pe') END; END;\nCREATE TABLE y (id INTEGER);";
        let statements = split_statements(sql);
        assert_eq!(statements.len(), 2, "{statements:?}");
        assert!(statements[0].starts_with("CREATE TRIGGER"));
        assert!(statements[0].trim_end().ends_with("END;"));
        assert!(statements[1].starts_with("CREATE TABLE y"));
    }

    #[test]
    fn a_comment_containing_a_period_and_semicolon_does_not_split_a_statement() {
        let sql = "-- see the note; it matters.\nCREATE TABLE z (id INTEGER);";
        let statements = split_statements(sql);
        assert_eq!(statements.len(), 1, "{statements:?}");
    }

    #[test]
    fn schema_sql_and_every_migration_split_into_the_expected_statement_shape() {
        let schema_statements = split_statements(SCHEMA_SQL);
        assert!(
            schema_statements.iter().any(|s| s.contains("CREATE VIRTUAL TABLE")),
            "vec0 statement should still be present pre-filter"
        );
        assert!(schema_statements
            .iter()
            .any(|s| s.trim_start().starts_with("PRAGMA user_version")));
        for (target, sql) in MIGRATIONS {
            let statements = split_statements(sql);
            assert!(!statements.is_empty(), "migration {target} produced no statements");
            assert!(
                statements
                    .last()
                    .unwrap()
                    .trim_start()
                    .starts_with("PRAGMA user_version"),
                "migration {target} should end with its PRAGMA user_version bump: {statements:?}"
            );
        }
    }

    #[test]
    fn a_fresh_connect_creates_every_table_except_the_vec0_virtual_table() {
        let dir = std::env::temp_dir().join(format!(
            "catalog-db-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.sqlite");
        let db = Db::connect(&path, ConnectOptions { create: true, ..Default::default() }).unwrap();
        let names: Vec<String> = db.block_on(async {
            let mut rows = db
                .connection()
                .query("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name", ())
                .await
                .unwrap();
            let mut out = vec![];
            while let Some(row) = rows.next().await.unwrap() {
                out.push(row.get_value(0).unwrap().as_text().unwrap().to_string());
            }
            out
        });
        assert!(names.contains(&"entries".to_string()), "{names:?}");
        assert!(names.contains(&"claims".to_string()), "{names:?}");
        assert!(names.contains(&"page_proposals".to_string()), "{names:?}");
        assert!(!names.contains(&"vectors".to_string()), "{names:?}");
        let version: i64 = db.block_on(async { pragma_user_version(db.connection()).await.unwrap() });
        assert_eq!(version, CURRENT_USER_VERSION);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reopening_an_existing_database_does_not_error_and_keeps_its_version() {
        let dir = std::env::temp_dir().join(format!(
            "catalog-db-test-reopen-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.sqlite");
        Db::connect(&path, ConnectOptions { create: true, ..Default::default() }).unwrap();
        let db = Db::connect(&path, ConnectOptions { create: false, ..Default::default() }).unwrap();
        let version: i64 = db.block_on(async { pragma_user_version(db.connection()).await.unwrap() });
        assert_eq!(version, CURRENT_USER_VERSION);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_database_without_create_is_a_named_error() {
        let dir = std::env::temp_dir().join(format!(
            "catalog-db-test-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("catalog.sqlite");
        let err = match Db::connect(&path, ConnectOptions::default()) {
            Err(e) => e,
            Ok(_) => panic!("expected a missing-database error"),
        };
        assert!(err.contains(&path.display().to_string()), "{err}");
    }

    #[test]
    fn entry_key_namespaces_taxonomy_nodes_but_not_leaves() {
        assert_eq!(entry_key("well", "graphic"), "well:graphic");
        assert_eq!(entry_key("family", "abc"), "family:abc");
        assert_eq!(entry_key("composition_family", "abc"), "composition_family:abc");
        assert_eq!(entry_key("concept", "abc"), "abc");
        assert_eq!(entry_key("composition", "abc"), "abc");
    }
}
