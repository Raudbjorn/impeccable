CREATE TABLE retrieval_sessions (
 id TEXT PRIMARY KEY, data TEXT NOT NULL CHECK(json_valid(data)),
 catalog_revision TEXT NOT NULL REFERENCES revisions(id), created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TRIGGER session_update BEFORE UPDATE ON retrieval_sessions BEGIN SELECT RAISE(ABORT,'immutable retrieval session'); END;
CREATE TRIGGER session_delete BEFORE DELETE ON retrieval_sessions BEGIN SELECT RAISE(ABORT,'immutable retrieval session'); END;
CREATE TABLE retrieval_rounds (
 session_id TEXT NOT NULL REFERENCES retrieval_sessions(id), round INTEGER NOT NULL CHECK(round>=0),
 register TEXT NOT NULL DEFAULT '', roll_id INTEGER NOT NULL REFERENCES rolls(id),
 response TEXT NOT NULL CHECK(json_valid(response)), PRIMARY KEY(session_id,round,register)
);
CREATE TRIGGER retrieval_round_update BEFORE UPDATE ON retrieval_rounds BEGIN SELECT RAISE(ABORT,'immutable retrieval round'); END;
CREATE TRIGGER retrieval_round_delete BEFORE DELETE ON retrieval_rounds BEGIN SELECT RAISE(ABORT,'immutable retrieval round'); END;
CREATE TABLE choices (
 session_id TEXT NOT NULL, round INTEGER NOT NULL, register TEXT NOT NULL DEFAULT '',
 kind TEXT NOT NULL CHECK(kind IN ('assigned','pick','challenger','canon')), entry_id TEXT REFERENCES entries(id),
 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 PRIMARY KEY(session_id,round,register),
 FOREIGN KEY(session_id,round,register) REFERENCES retrieval_rounds(session_id,round,register)
);
CREATE TRIGGER choice_update BEFORE UPDATE ON choices BEGIN SELECT RAISE(ABORT,'immutable choice'); END;
CREATE TRIGGER choice_delete BEFORE DELETE ON choices BEGIN SELECT RAISE(ABORT,'immutable choice'); END;
PRAGMA user_version=3;
