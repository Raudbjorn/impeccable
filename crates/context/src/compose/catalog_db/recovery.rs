//! Port of `catalog_db/recovery.py`: recovery bundles for the catalog
//! database. A bundle is a consistent database copy plus a content-hashed
//! manifest of immutable files referenced by hash, published by writing a
//! `COMPLETE` marker last so a failed capture is never mistaken for a
//! finished one.
//!
//! **Preserved exactly**: recovery verbs never open the catalog through
//! `super::Db::connect` (which applies pending migrations on open --
//! reading a catalog that way while capturing it would rewrite the very
//! state being captured). `raw_connect` below opens a plain connection with
//! no schema/migration step, used only for read-only introspection
//! (counts, table existence) before or after a plain file copy.
//!
//! **Two real deviations from Python, resolved and recorded rather than
//! papered over:**
//! 1. Python's `capture()` uses `sqlite3.Connection.backup()`, a
//!    transactionally-consistent page-level copy safe even against a live
//!    WAL. Checked the vendored `turso`/`turso_core` source: there is no
//!    public page-level backup API (only a `sync`-feature `checkpoint()`
//!    tied to remote sync, unrelated). `PRAGMA wal_checkpoint(TRUNCATE)` is
//!    implemented at the core level (`storage/wal.rs`, `vdbe/execute.rs`),
//!    so `capture()` here does a best-effort checkpoint (tolerant of the
//!    pragma failing) and then a plain `fs::copy`. The manifest records
//!    `database.backupMethod: "file-copy"` (vs. Python's implicit
//!    `"sqlite-backup-api"`) so a bundle's reader can tell which safety
//!    guarantee they actually got.
//! 2. Python's `_assert_queryable` after restore runs `SELECT count(*) FROM
//!    vectors`, refusing a bundle whose vector index cannot be queried. A
//!    turso-backed catalog never has a `vectors` table (vec0 is skipped on
//!    create -- see `Db::connect`'s doc comment in `mod.rs`). `capture()`
//!    and `restore()` both record `vectorsAvailable` explicitly: `false`
//!    when the table doesn't exist (the normal turso case, not a failure),
//!    and only fail loudly, as Python does, when the table exists but a
//!    query against it errors (a real corruption/incompatibility case,
//!    e.g. a bundle captured from a real sqlite-vec-backed Python catalog).
use super::Result;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const BUNDLE_VERSION: i64 = 1;
const MARKER: &str = "COMPLETE";
const MANIFEST: &str = "MANIFEST.json";
const DATABASE: &str = "catalog.sqlite";
const SUPPORTED_USER_VERSION: i64 = super::CURRENT_USER_VERSION;

/// `COUNTED_TABLES` from `recovery.py`: row counts whose identities a
/// restore is checked against. A table missing at an older schema reads as
/// `null`, not zero -- `_counts`' `try/except OperationalError` equivalent.
const COUNTED_TABLES: &[&str] = &[
    "sources",
    "manuals",
    "pages",
    "spans",
    "entries",
    "evidence",
    "reviews",
    "revisions",
    "rolls",
    "roll_items",
    "embeddings",
    "embedding_archive",
    "retrieval_sessions",
    "retrieval_rounds",
    "choices",
    "claims",
    "claim_entries",
    "claim_evidence",
    "claim_history",
    "claim_derivations",
    "page_proposals",
];

pub struct CaptureArgs<'a> {
    pub db_path: &'a Path,
    pub out_dir: &'a Path,
    pub external: &'a [PathBuf],
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Opens a raw connection with no schema/migration step -- never
/// `super::Db::connect`, which would migrate a database this module's job
/// is to observe or copy exactly as it is.
fn raw_connect(path: &Path) -> Result<(turso::Connection, &'static tokio::runtime::Runtime)> {
    let rt = super::super::state::shared_runtime()?;
    let path_owned = path.to_path_buf();
    let conn = rt.block_on(async {
        let db = turso::Builder::new_local(path_owned.to_str().ok_or("Non-UTF8 database path")?)
            .build()
            .await
            .map_err(|e| format!("{}: {e}", path_owned.display()))?;
        db.connect().map_err(|e| format!("{}: {e}", path_owned.display()))
    })?;
    Ok((conn, rt))
}

async fn table_count(conn: &turso::Connection, table: &str) -> Option<i64> {
    let mut rows = conn.query(&format!("SELECT count(*) FROM {table}"), ()).await.ok()?;
    let row = rows.next().await.ok()??;
    row.get_value(0).ok()?.as_integer().copied()
}

async fn table_exists(conn: &turso::Connection, table: &str) -> bool {
    let table_owned = table.to_string();
    (async {
        let mut rows = conn
            .query(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
                (table_owned,),
            )
            .await
            .ok()?;
        rows.next().await.ok()?
    })
    .await
    .is_some()
}

fn counted_table_snapshot(conn: &turso::Connection, rt: &tokio::runtime::Runtime) -> Value {
    let mut map = serde_json::Map::new();
    for table in COUNTED_TABLES {
        let value = rt.block_on(table_count(conn, table));
        map.insert((*table).to_string(), value.map(Value::from).unwrap_or(Value::Null));
    }
    Value::Object(map)
}

/// A dependency-free UTC `YYYY-MM-DDTHH:MM:SSZ` timestamp (Howard Hinnant's
/// `civil_from_days`, public domain), matching Python's
/// `time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())`. Avoids pulling in
/// `chrono`/`time` as a direct dependency for one field.
fn iso8601_utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// `capture()`: stage a bundle, then publish it with a completion marker.
pub fn capture(args: CaptureArgs) -> Result<Value> {
    if args.out_dir.exists() {
        let mut entries = fs::read_dir(args.out_dir).map_err(|e| e.to_string())?;
        if entries.next().is_some() {
            return Err(format!(
                "{} is not empty; bundles are written to a fresh directory",
                args.out_dir.display()
            ));
        }
    }
    if !args.db_path.exists() {
        return Err(format!("No catalog database at {}", args.db_path.display()));
    }
    fs::create_dir_all(args.out_dir).map_err(|e| e.to_string())?;
    let target = args.out_dir.join(DATABASE);

    let (conn, rt) = raw_connect(args.db_path)?;
    let user_version = rt.block_on(super::pragma_user_version(&conn))?;
    let table_counts = counted_table_snapshot(&conn, rt);
    let vectors_available = rt.block_on(table_exists(&conn, "vectors"));
    // Best-effort checkpoint before copying -- see the module doc comment's
    // deviation #1. Tolerant of the pragma being unavailable.
    let _ = rt.block_on(conn.execute("PRAGMA wal_checkpoint(TRUNCATE)", ()));
    drop(conn);
    fs::copy(args.db_path, &target).map_err(|e| e.to_string())?;

    let mut externals = vec![];
    for path in args.external {
        if !path.exists() {
            return Err(format!("External file does not exist: {}", path.display()));
        }
        let before = sha256_file(path)?;
        let after = sha256_file(path)?;
        if before != after {
            return Err(format!(
                "{} changed while the bundle was being captured; nothing was published",
                path.display()
            ));
        }
        externals.push(json!({
            "path": path.display().to_string(),
            "sha256": after,
            "bytes": fs::metadata(path).map_err(|e| e.to_string())?.len(),
            "captured": false,
        }));
    }

    let mut excluded = vec!["provider credentials (environment or helper command)".to_string()];
    if !externals.is_empty() {
        excluded.push("external files recorded by hash only".to_string());
    }

    let manifest = json!({
        "bundleVersion": BUNDLE_VERSION,
        "createdAt": iso8601_utc_now(),
        "tool": {"engine": "turso", "turso": "0.8.0-pre.13"},
        "database": {
            "file": DATABASE,
            "sourcePath": args.db_path.display().to_string(),
            "userVersion": user_version,
            "sha256": sha256_file(&target)?,
            "bytes": fs::metadata(&target).map_err(|e| e.to_string())?.len(),
            "counts": table_counts,
            "vectorsAvailable": vectors_available,
            "backupMethod": "file-copy",
        },
        "external": externals,
        "lossless": externals.is_empty(),
        "excluded": excluded,
    });

    fs::write(
        args.out_dir.join(MANIFEST),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    // Publish last: until this exists the directory is a staged, unusable bundle.
    fs::write(args.out_dir.join(MARKER), format!("{}\n", manifest["createdAt"].as_str().unwrap_or("")))
        .map_err(|e| e.to_string())?;
    Ok(manifest)
}

fn read_manifest(bundle: &Path) -> Result<Value> {
    if !bundle.join(MARKER).exists() {
        return Err(format!(
            "{} has no {MARKER} marker; its capture did not finish and it must not be restored",
            bundle.display()
        ));
    }
    let text = fs::read_to_string(bundle.join(MANIFEST)).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn check_counts(db_file: &Path, manifest: &Value) -> Result<Vec<String>> {
    let mut failures = vec![];
    let (conn, rt) = raw_connect(db_file)?;
    if let Some(expected_counts) = manifest["database"]["counts"].as_object() {
        for (table, expected) in expected_counts {
            if expected.is_null() {
                continue;
            }
            let expected_n = expected.as_i64().unwrap_or(0);
            match rt.block_on(table_count(&conn, table)) {
                Some(actual) if actual == expected_n => {}
                Some(actual) => {
                    failures.push(format!("{table} holds {actual} rows, manifest says {expected_n}"))
                }
                None => failures.push(format!("{table} is unreadable in the bundle")),
            }
        }
    }
    Ok(failures)
}

/// `verify()`: check a bundle against its own manifest. `strict` mirrors
/// Python's `strict` kwarg -- `true` returns `Err` on any failure, `false`
/// returns `Ok` with `{"ok": false, "failures": [...]}` so a caller (namely
/// `restore()`) can inspect every failure in one pass.
pub fn verify(bundle: &Path, strict: bool) -> Result<Value> {
    let manifest = read_manifest(bundle)?;
    let mut failures = vec![];

    let db_file = bundle.join(manifest["database"]["file"].as_str().unwrap_or(DATABASE));
    if !db_file.exists() {
        failures.push(format!("missing database file: {}", db_file.display()));
    } else {
        let actual = sha256_file(&db_file)?;
        let expected = manifest["database"]["sha256"].as_str().unwrap_or("");
        if actual != expected {
            failures.push(format!("database sha256 mismatch: {}", db_file.display()));
        } else {
            failures.extend(check_counts(&db_file, &manifest)?);
        }
    }

    for entry in manifest["external"].as_array().into_iter().flatten() {
        let path = PathBuf::from(entry["path"].as_str().unwrap_or(""));
        if !path.exists() {
            failures.push(format!("referenced external file is gone: {}", path.display()));
        } else {
            let actual = sha256_file(&path)?;
            if Some(actual.as_str()) != entry["sha256"].as_str() {
                failures.push(format!("referenced external file changed: {}", path.display()));
            }
        }
    }

    let ok = failures.is_empty();
    let result = json!({"ok": ok, "failures": failures, "manifest": manifest});
    if !ok && strict {
        return Err(failures.join("; "));
    }
    Ok(result)
}

/// `_assert_queryable`, made conditional on vec0's availability (deviation
/// #2 above). Returns whether vectors were queryable (`false` when the
/// table simply doesn't exist, which is the normal turso case).
fn assert_queryable(path: &Path) -> Result<bool> {
    let (conn, rt) = raw_connect(path)?;
    if !rt.block_on(table_exists(&conn, "vectors")) {
        return Ok(false);
    }
    let queryable = rt
        .block_on(async { conn.query("SELECT count(*) FROM vectors", ()).await })
        .is_ok();
    if !queryable {
        drop(conn);
        let _ = fs::remove_file(path);
        return Err(
            "restored database cannot query its vector index (sqlite-vec missing or incompatible)"
                .to_string(),
        );
    }
    Ok(true)
}

/// `restore()`: restore a verified bundle to a path that does not exist
/// yet. No overwrite -- rolling back means restoring an older bundle beside
/// the current database and switching over deliberately.
pub fn restore(bundle: &Path, destination: &Path) -> Result<Value> {
    if destination.exists() {
        return Err(format!(
            "{} already exists; restore to a new path and switch over deliberately",
            destination.display()
        ));
    }
    let manifest = read_manifest(bundle)?;
    let version = manifest["database"]["userVersion"].as_i64().unwrap_or(0);
    if version > SUPPORTED_USER_VERSION {
        return Err(format!(
            "bundle carries schema {version}, newer than the supported schema {SUPPORTED_USER_VERSION}"
        ));
    }
    let result = verify(bundle, false)?;
    if result["ok"] != Value::Bool(true) {
        let failures: Vec<String> = result["failures"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        return Err(format!(
            "refusing to restore an unverified bundle: {}",
            failures.join("; ")
        ));
    }

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let staged = PathBuf::from(format!("{}.restoring", destination.display()));
    fs::copy(
        bundle.join(manifest["database"]["file"].as_str().unwrap_or(DATABASE)),
        &staged,
    )
    .map_err(|e| e.to_string())?;
    let vectors_available = assert_queryable(&staged)?;
    fs::rename(&staged, destination).map_err(|e| e.to_string())?;
    Ok(json!({
        "destination": destination.display().to_string(),
        "userVersion": version,
        "counts": manifest["database"]["counts"],
        "vectorsAvailable": vectors_available,
    }))
}

/// `ownership_matrix()`: pure data, ported verbatim (wording kept faithful
/// to the Python source rather than re-summarized) with the "live vectors"
/// row's recovery note extended to name the turso caveat.
pub fn ownership_matrix() -> Vec<Value> {
    vec![
        json!({"asset": "editable drafts", "location": "ingredients/*.json", "authority": "file",
            "recovery": "source control; re-import to rebuild database rows"}),
        json!({"asset": "compatibility exports", "location": "catalog/*.json", "authority": "derived",
            "recovery": "regenerate with `catalog export`; never a recovery source"}),
        json!({"asset": "current catalog and reviews", "location": "SQLite: entries, reviews, revisions",
            "authority": "database", "recovery": "recovery bundle"}),
        json!({"asset": "evidence and provenance", "location": "SQLite: evidence, spans, pages",
            "authority": "database", "recovery": "recovery bundle"}),
        json!({"asset": "claims and their qualifications",
            "location": "SQLite: claims, claim_entries, claim_evidence, claim_history, claim_derivations",
            "authority": "database",
            "recovery": "recovery bundle; re-importable from the donor at its recorded commit"}),
        json!({"asset": "sessions and choices",
            "location": "SQLite: retrieval_sessions, retrieval_rounds, choices, rolls, roll_items",
            "authority": "database", "recovery": "recovery bundle; immutable once written"}),
        json!({"asset": "live vectors", "location": "SQLite: vectors (vec0), embeddings",
            "authority": "database",
            "recovery": "recovery bundle; needs sqlite-vec to query -- unavailable on a turso-backed catalog until a compatible engine or extension exists"}),
        json!({"asset": "archived vectors", "location": "SQLite: embedding_archive",
            "authority": "database", "recovery": "recovery bundle; append-only, never deleted"}),
        json!({"asset": "rendered assets", "location": "data/renders/**",
            "authority": "file, immutable per content hash",
            "recovery": "referenced by hash in the manifest; re-render from the source PDF"}),
        json!({"asset": "model and preprocessing identity",
            "location": "SQLite: embeddings.model, embeddings.preprocessing",
            "authority": "database", "recovery": "recovery bundle"}),
        json!({"asset": "provider credentials", "location": "environment or helper command",
            "authority": "out of scope", "recovery": "never captured; re-supply from the environment"}),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compose::catalog_db::{ConnectOptions, Db};

    fn tempdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "catalog-db-recovery-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fresh_catalog(dir: &Path) -> PathBuf {
        let path = dir.join("catalog.sqlite");
        let db = Db::connect(&path, ConnectOptions { create: true, ..Default::default() }).unwrap();
        db.block_on(async {
            db.connection()
                .execute(
                    "INSERT INTO sources(id,data) VALUES('s1','{}')",
                    (),
                )
                .await
                .unwrap();
        });
        path
    }

    #[test]
    fn capture_refuses_a_missing_source_database() {
        let dir = tempdir("missing-src");
        let err = capture(CaptureArgs {
            db_path: &dir.join("nope.sqlite"),
            out_dir: &dir.join("bundle"),
            external: &[],
        })
        .unwrap_err();
        assert!(err.contains("No catalog database"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_refuses_a_nonempty_destination() {
        let dir = tempdir("nonempty-dest");
        let db_path = fresh_catalog(&dir);
        let out_dir = dir.join("bundle");
        fs::create_dir_all(&out_dir).unwrap();
        fs::write(out_dir.join("junk"), "x").unwrap();
        let err = capture(CaptureArgs { db_path: &db_path, out_dir: &out_dir, external: &[] }).unwrap_err();
        assert!(err.contains("not empty"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_captured_bundle_verifies_clean_and_records_no_vectors_available() {
        let dir = tempdir("roundtrip");
        let db_path = fresh_catalog(&dir);
        let out_dir = dir.join("bundle");
        let manifest = capture(CaptureArgs { db_path: &db_path, out_dir: &out_dir, external: &[] }).unwrap();
        assert_eq!(manifest["database"]["vectorsAvailable"], false);
        assert_eq!(manifest["database"]["backupMethod"], "file-copy");
        let result = verify(&out_dir, true).unwrap();
        assert_eq!(result["ok"], true, "{result}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_catches_a_tampered_database_file() {
        let dir = tempdir("tampered");
        let db_path = fresh_catalog(&dir);
        let out_dir = dir.join("bundle");
        capture(CaptureArgs { db_path: &db_path, out_dir: &out_dir, external: &[] }).unwrap();
        fs::write(out_dir.join(DATABASE), b"corrupted").unwrap();
        let err = verify(&out_dir, true).unwrap_err();
        assert!(err.contains("sha256 mismatch"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_refuses_a_bundle_with_no_complete_marker() {
        let dir = tempdir("no-marker");
        let out_dir = dir.join("bundle");
        fs::create_dir_all(&out_dir).unwrap();
        fs::write(out_dir.join(MANIFEST), "{}").unwrap();
        let err = verify(&out_dir, true).unwrap_err();
        assert!(err.contains(MARKER), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_refuses_an_existing_destination() {
        let dir = tempdir("restore-exists");
        let db_path = fresh_catalog(&dir);
        let out_dir = dir.join("bundle");
        capture(CaptureArgs { db_path: &db_path, out_dir: &out_dir, external: &[] }).unwrap();
        let destination = dir.join("already-here.sqlite");
        fs::write(&destination, "x").unwrap();
        let err = restore(&out_dir, &destination).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_round_trips_a_clean_bundle_and_reports_vectors_unavailable() {
        let dir = tempdir("restore-clean");
        let db_path = fresh_catalog(&dir);
        let out_dir = dir.join("bundle");
        capture(CaptureArgs { db_path: &db_path, out_dir: &out_dir, external: &[] }).unwrap();
        let destination = dir.join("restored.sqlite");
        let result = restore(&out_dir, &destination).unwrap();
        assert!(destination.exists());
        assert_eq!(result["vectorsAvailable"], false);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_refuses_an_unverified_bundle() {
        let dir = tempdir("restore-unverified");
        let db_path = fresh_catalog(&dir);
        let out_dir = dir.join("bundle");
        capture(CaptureArgs { db_path: &db_path, out_dir: &out_dir, external: &[] }).unwrap();
        fs::write(out_dir.join(DATABASE), b"corrupted").unwrap();
        let destination = dir.join("restored.sqlite");
        let err = restore(&out_dir, &destination).unwrap_err();
        assert!(err.contains("refusing to restore"), "{err}");
        assert!(!destination.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ownership_matrix_has_eleven_rows_and_names_the_turso_vector_caveat() {
        let rows = ownership_matrix();
        assert_eq!(rows.len(), 11);
        let vectors_row = rows.iter().find(|r| r["asset"] == "live vectors").unwrap();
        assert!(vectors_row["recovery"].as_str().unwrap().contains("turso"));
    }
}
