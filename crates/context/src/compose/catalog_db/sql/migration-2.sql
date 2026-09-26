CREATE INDEX spans_page ON spans(page_id,active,ordinal);
CREATE INDEX embeddings_page ON embeddings(page_id);
CREATE INDEX embeddings_span ON embeddings(span_id);
CREATE INDEX embeddings_entry ON embeddings(entry_id);
CREATE INDEX evidence_page ON evidence(page_id);
CREATE INDEX evidence_span ON evidence(span_id);
CREATE TRIGGER revision_no_delete BEFORE DELETE ON revisions BEGIN SELECT RAISE(ABORT,'immutable revision'); END;
CREATE TRIGGER roll_no_delete BEFORE DELETE ON rolls WHEN OLD.complete=1 BEGIN SELECT RAISE(ABORT,'immutable completed roll'); END;
DROP TRIGGER entry_parent_update;
CREATE TRIGGER entry_parent_update BEFORE UPDATE ON entries BEGIN
 SELECT CASE WHEN NEW.kind!=OLD.kind OR (NEW.kind IN ('family','concept','composition') AND NOT EXISTS(SELECT 1 FROM entries p WHERE p.id=NEW.parent_id AND p.kind=CASE NEW.kind WHEN 'family' THEN 'well' WHEN 'concept' THEN 'family' ELSE 'composition_family' END)) OR (NEW.kind NOT IN ('family','concept','composition') AND NEW.parent_id IS NOT NULL) THEN RAISE(ABORT,'invalid taxonomy update') END;
END;
PRAGMA user_version=2;
