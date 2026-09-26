-- Historical vectors are independent of live owners and never cascade away.
CREATE TABLE embedding_archive (
  archive_id TEXT PRIMARY KEY,
  original_id INTEGER NOT NULL,
  metadata TEXT NOT NULL CHECK(json_valid(metadata)),
  vector BLOB NOT NULL,
  reason TEXT NOT NULL,
  archived_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TRIGGER embedding_archive_no_delete BEFORE DELETE ON embedding_archive
BEGIN SELECT RAISE(ABORT,'embedding archive is append-only'); END;
CREATE TRIGGER embedding_archive_no_update BEFORE UPDATE ON embedding_archive
BEGIN SELECT RAISE(ABORT,'embedding archive is append-only'); END;
PRAGMA user_version=4;
