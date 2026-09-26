-- A catalog entry says what a design does. It does not say whether anyone saw
-- that on a page, inferred it from something adjacent, carried it into a role
-- no page shows, or built it with no source grounding at all. Claims carry that
-- distinction so a reader can weigh a citation instead of just counting them.
CREATE TABLE claims (
  id TEXT PRIMARY KEY,
  statement TEXT NOT NULL,
  -- observed: seen on a sampled page. inferred: read off something adjacent.
  -- adapted: a real observation carried into a role no page shows.
  -- unsupported: the author found no source grounding for the mechanism.
  kind TEXT NOT NULL CHECK(kind IN ('observed','inferred','adapted','unsupported')),
  -- The judgement in the author's own words, kept whole. The kind above is a
  -- reading of this text and can be re-derived; this cannot be reconstructed.
  attribution TEXT NOT NULL,
  -- Authored confidence is a label, never a probability. A number here would
  -- read as a measurement of the source rather than a person's own hedge.
  confidence_label TEXT CHECK(confidence_label IS NULL
    OR confidence_label IN ('High','Medium','Low')),
  confidence_rationale TEXT,
  source_artifact TEXT NOT NULL,
  source_hash TEXT NOT NULL,
  source_locator TEXT NOT NULL,
  -- The page as the author attributed it ("Vermis I p.45"), and nothing more.
  -- Deliberately not a page id: those volumes are not in this corpus, and a
  -- second column able to name a page would eventually disagree with the one
  -- reachable through claim_evidence.
  cited_page TEXT,
  verification TEXT NOT NULL DEFAULT 'unverified'
    CHECK(verification IN ('unverified','verified','refuted')),
  revision INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
-- Many-to-many both ways: one claim can qualify several entries, and an entry
-- accumulates the claims made about it.
CREATE TABLE claim_entries (
  claim_id TEXT NOT NULL REFERENCES claims(id),
  entry_id TEXT NOT NULL REFERENCES entries(id),
  PRIMARY KEY(claim_id, entry_id)
);
-- The only route from a claim to a real page or span in this corpus. The
-- evidence row's own CHECK already enforces exactly one of source/page/span.
CREATE TABLE claim_evidence (
  claim_id TEXT NOT NULL REFERENCES claims(id),
  evidence_id INTEGER NOT NULL REFERENCES evidence(id),
  PRIMARY KEY(claim_id, evidence_id)
);
-- A corrected claim keeps its earlier readings. Losing them would make a
-- re-classification indistinguishable from an original judgement.
-- No writer yet: the Layform importer refuses a changed claim rather than
-- revising one, so this fills the first time a correction path exists.
CREATE TABLE claim_history (
  claim_id TEXT NOT NULL REFERENCES claims(id),
  revision INTEGER NOT NULL,
  data TEXT NOT NULL CHECK(json_valid(data)),
  superseded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY(claim_id, revision)
);
CREATE TRIGGER claim_history_no_delete BEFORE DELETE ON claim_history
BEGIN SELECT RAISE(ABORT,'claim history is append-only'); END;
CREATE TRIGGER claim_history_no_update BEFORE UPDATE ON claim_history
BEGIN SELECT RAISE(ABORT,'claim history is append-only'); END;
-- An observation becomes a sampled seed becomes a contrast-adjusted token. Both
-- values are kept, because the adjustment is a decision someone made and not a
-- property of the page. No writer yet either: extract/derive.py computes that
-- chain today and does not record it here.
CREATE TABLE claim_derivations (
  claim_id TEXT NOT NULL REFERENCES claims(id),
  input_claim_id TEXT NOT NULL REFERENCES claims(id),
  transformation TEXT NOT NULL,
  original_value TEXT,
  adjusted_value TEXT,
  PRIMARY KEY(claim_id, input_claim_id, transformation)
);
CREATE INDEX claim_entries_entry ON claim_entries(entry_id);
CREATE INDEX claims_verification ON claims(verification);
PRAGMA user_version=5;
