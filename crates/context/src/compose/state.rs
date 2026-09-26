//! Immutable project revisions and content-addressed artifacts, backed by
//! SQLite (via `turso`). No donor catalog is opened or migrated: an explicit
//! `--db <path>` naming an exact file is a deliberate action, never
//! auto-discovery of a pre-existing corpus.
//!
//! What lives here vs. what stays a real file, decided by what each thing
//! actually is: `revisions`/`drafts`/`runs`/`failures`/`sessions`/`choices`/
//! `selection responses`/`assessments` are JSON only compose itself writes
//! and reads back -- that is "compose storage" and lives in one SQLite
//! table. `tools/` (scripts `uv`/`node` exec), `exports/` (staged and
//! published trees a PDF-build subprocess reads), `renders/` (page images a
//! worker subprocess writes), binary asset snapshots, and `writer.lock`
//! cannot be rows in a database -- they are real files for reasons that have
//! nothing to do with which storage engine compose's own JSON uses, so
//! `bytes`/`read`/`file_hash`/`atomic`/`root` stay exactly what they were.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub type Result<T> = std::result::Result<T, String>;
pub const VERSION: u64 = crate::artifact_schema::COMPOSE_SCHEMA_VERSION;
pub const MAX_BYTES: u64 = 16 * 1024 * 1024;
pub fn root(cwd: &Path) -> PathBuf {
    cwd.join(".impeccable/compose")
}
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn canonical(value: &Value) -> Vec<u8> {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(m) => {
                let mut keys: Vec<_> = m.keys().collect();
                keys.sort();
                Value::Object(
                    keys.into_iter()
                        .map(|k| (k.clone(), sorted(&m[k])))
                        .collect(),
                )
            }
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            _ => v.clone(),
        }
    }
    serde_json::to_vec(&sorted(value)).expect("JSON value serializes")
}
pub fn digest(value: &Value) -> String {
    hash(&canonical(value))
}
pub fn id(value: &str) -> Result<&str> {
    if value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        Ok(value)
    } else {
        Err("Expected a lowercase SHA-256 identifier".into())
    }
}
pub fn bytes(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("{} exceeds 16 MiB", path.display()));
    }
    Ok(bytes)
}
pub fn read(path: &Path) -> Result<Value> {
    serde_json::from_slice(&bytes(path)?).map_err(|e| format!("{}: {e}", path.display()))
}
pub fn file_hash(path: &Path) -> Result<String> {
    let mut reader = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(format!("{:x}", sha.finalize()))
}
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or("Output needs a parent directory")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = parent.join(format!(".{}-{}.tmp", std::process::id(), super::nonce()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        fs::rename(&temp, path).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(temp);
    result
}
pub fn empty() -> Value {
    json!({"schemaVersion":VERSION,"sources":{},"drafts":{},"reviews":[],"adoptions":[],"proposals":[],"decisions":[]})
}

pub struct Lock(PathBuf);
impl Lock {
    pub fn acquire(cwd: &Path) -> Result<Self> {
        let base = root(cwd);
        fs::create_dir_all(&base).map_err(|e| e.to_string())?;
        let path = base.join("writer.lock");
        // ponytail: one writer per project; introduce finer locks only if parallel processing needs them.
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&path)
            .map_err(|e| format!("Cannot acquire {}: {e}. For an interrupted run, verify its recorded PID has exited before removing this lock.", path.display()))?;
        file.write_all(std::process::id().to_string().as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

const DB_SCHEMA: &[&str] = &[
    "CREATE TABLE artifacts (kind TEXT NOT NULL, key TEXT NOT NULL, content TEXT NOT NULL CHECK(json_valid(content)), PRIMARY KEY(kind, key))",
    "CREATE TRIGGER artifacts_immutable BEFORE UPDATE ON artifacts BEGIN SELECT RAISE(ABORT, 'immutable artifact'); END",
    "CREATE TABLE head (id INTEGER PRIMARY KEY CHECK(id = 1), revision TEXT NOT NULL)",
];
const DB_USER_VERSION: i64 = 1;

/// Compose's own JSON storage: the project revision/head, and every other
/// content-addressed or identity-keyed JSON record compose retains and reads
/// back (drafts, extraction run caches, failures, retrieval sessions and
/// choices, saved selection responses, assessment reports). One `artifacts`
/// table, keyed by `(kind, key)`, `kind` naming what used to be the
/// subdirectory (`"drafts"`, `"runs"`, ...).
pub struct Store {
    conn: turso::Connection,
    rt: &'static tokio::runtime::Runtime,
}

/// One current-thread runtime shared by every `Store` in the process:
/// `Store::open` may legitimately be called more than once per CLI
/// invocation (compose's top-level verbs each load their own project state
/// independently), and a fresh runtime per call would be pure overhead for
/// what is, underneath, always a local SQLite file with no real concurrency.
pub(crate) fn shared_runtime() -> Result<&'static tokio::runtime::Runtime> {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("failed to start storage runtime")
    });
    Ok(RT.get().unwrap())
}

impl Store {
    pub(crate) fn db_path(cwd: &Path) -> PathBuf {
        root(cwd).join("compose.sqlite")
    }

    /// Opens (creating if absent) the compose project database, applying the
    /// schema on a fresh file. Refuses loudly, naming the path, when a
    /// pre-swap JSON-file project (`current.json` or a `revisions/`
    /// directory) is found instead -- never silently starts an empty SQLite
    /// project beside untouched legacy files. No converter: this is a
    /// deliberate stop, not a migration.
    pub fn open(cwd: &Path) -> Result<Self> {
        let base = root(cwd);
        let legacy_pointer = base.join("current.json");
        let legacy_revisions = base.join("revisions");
        if legacy_pointer.exists() || legacy_revisions.exists() {
            return Err(format!(
                "{} is a pre-SQLite compose project (found {}); this version of compose no longer reads it. \
                 No automatic migration was performed. Start a fresh project, or migrate its JSON revisions by hand.",
                base.display(),
                if legacy_pointer.exists() { legacy_pointer.display() } else { legacy_revisions.display() }
            ));
        }
        fs::create_dir_all(&base).map_err(|e| e.to_string())?;
        let path = Self::db_path(cwd);
        let rt = shared_runtime()?;
        let conn = rt.block_on(async {
            let db = turso::Builder::new_local(path.to_str().ok_or("Non-UTF8 project path")?)
                .build()
                .await
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let conn = db.connect().map_err(|e| format!("{}: {e}", path.display()))?;
            let version = pragma_user_version(&conn).await?;
            if version == 0 {
                for stmt in DB_SCHEMA {
                    conn.execute(stmt, ()).await.map_err(|e| format!("{}: schema init: {e}: {stmt}", path.display()))?;
                }
                conn.execute(&format!("PRAGMA user_version={DB_USER_VERSION}"), ())
                    .await
                    .map_err(|e| e.to_string())?;
            } else if version != DB_USER_VERSION {
                return Err(format!(
                    "{} is at schema {version}, this build expects {DB_USER_VERSION}; no migration was performed",
                    path.display()
                ));
            }
            Ok::<_, String>(conn)
        })?;
        Ok(Self { conn, rt })
    }

    /// Content-addressed retain, matching the old file-based `retain`'s
    /// idempotent-write semantics exactly: identical content under an
    /// existing key is a no-op, mismatched content under an existing key is
    /// `Corrupt`, new content is inserted.
    pub fn retain(&self, kind: &str, value: &Value) -> Result<String> {
        let content = canonical(value);
        if content.len() as u64 > MAX_BYTES {
            return Err("JSON artifact exceeds 16 MiB; split this processing batch".into());
        }
        let key = hash(&content);
        self.put_if_absent(kind, &key, &content)?;
        Ok(key)
    }
    pub fn retained(&self, kind: &str, key: &str) -> Result<Value> {
        let value = self.get(kind, id(key)?)?.ok_or_else(|| format!("Corrupt retained artifact: {key}"))?;
        if digest(&value) != key {
            return Err(format!("Corrupt retained artifact: {key}"));
        }
        Ok(value)
    }
    /// Identity-keyed idempotent write (the extraction run cache: the key is
    /// an app-computed identity, not `hash(content)` -- a run record's own
    /// `outputHash` field is the self-consistency check, checked by the
    /// caller). A second `put` under the same key is a silent no-op, exactly
    /// like `retain`'s "already exists" path -- a cache hit, not an error.
    pub fn put(&self, kind: &str, key: &str, value: &Value) -> Result<()> {
        self.put_if_absent(kind, key, &canonical(value))
    }
    pub fn get(&self, kind: &str, key: &str) -> Result<Option<Value>> {
        let kind = kind.to_string();
        let key = key.to_string();
        self.rt.block_on(async {
            let mut rows = self
                .conn
                .query("SELECT content FROM artifacts WHERE kind=?1 AND key=?2", (kind, key))
                .await
                .map_err(|e| e.to_string())?;
            match rows.next().await.map_err(|e| e.to_string())? {
                None => Ok(None),
                Some(row) => {
                    let content = row.get_value(0).map_err(|e| e.to_string())?.as_text().ok_or("non-text artifact content")?.to_string();
                    serde_json::from_str(&content).map(Some).map_err(|e| e.to_string())
                }
            }
        })
    }
    fn put_if_absent(&self, kind: &str, key: &str, content: &[u8]) -> Result<()> {
        if let Some(existing) = self.get(kind, key)? {
            let existing_canonical = canonical(&existing);
            if existing_canonical != content {
                return Err(format!("Corrupt retained artifact: {key}"));
            }
            return Ok(());
        }
        let content_str = String::from_utf8(content.to_vec()).map_err(|e| e.to_string())?;
        let kind = kind.to_string();
        let key = key.to_string();
        self.rt.block_on(async {
            self.conn
                .execute(
                    "INSERT INTO artifacts(kind, key, content) VALUES(?1, ?2, ?3)",
                    (kind, key, content_str),
                )
                .await
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(())
        })
    }

    pub fn load(&self) -> Result<(String, Value)> {
        let head: Option<String> = self.rt.block_on(async {
            let mut rows = self.conn.query("SELECT revision FROM head WHERE id=1", ()).await.map_err(|e| e.to_string())?;
            match rows.next().await.map_err(|e| e.to_string())? {
                None => Ok::<_, String>(None),
                Some(row) => Ok(row.get_value(0).ok().and_then(|v| v.as_text().map(|s| s.to_string()))),
            }
        })?;
        let Some(key) = head else {
            return Ok((digest(&empty()), empty()));
        };
        let value = self.retained("revision", &key)?;
        if value["schemaVersion"].as_u64() != Some(VERSION) {
            return Err("Unsupported Compose project schema; no migration was performed".into());
        }
        for field in ["sources", "drafts"] {
            if !value[field].is_object() {
                return Err(format!("Invalid project {field}"));
            }
        }
        for field in ["reviews", "adoptions", "proposals", "decisions"] {
            if !value[field].is_array() {
                return Err(format!("Invalid project {field}"));
            }
        }
        Ok((key, value))
    }
    pub fn save(&self, value: &Value) -> Result<String> {
        let key = self.retain("revision", value)?;
        self.rt.block_on(async {
            self.conn
                .execute(
                    "INSERT INTO head(id, revision) VALUES(1, ?1) ON CONFLICT(id) DO UPDATE SET revision=excluded.revision",
                    (key.clone(),),
                )
                .await
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(())
        })?;
        Ok(key)
    }
}

async fn pragma_user_version(conn: &turso::Connection) -> Result<i64> {
    let mut rows = conn.query("PRAGMA user_version", ()).await.map_err(|e| e.to_string())?;
    let row = rows.next().await.map_err(|e| e.to_string())?.ok_or("PRAGMA user_version returned no row")?;
    row.get_value(0).map_err(|e| e.to_string())?.as_integer().copied().ok_or_else(|| "PRAGMA user_version returned a non-integer".into())
}
