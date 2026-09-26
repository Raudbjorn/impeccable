-- 149 concept and composition entries name their source pages in the `lineage`
-- sentence rather than in a citation field, so ingest.py -- which resolves only
-- slug:pN in the ingredients JSON -- never linked any of them. Reading those
-- citations turns a ranked guess into a page a person already named.
--
-- Not a new table: a cited page is the same (entry, page) hypothesis the ranker
-- makes, and UNIQUE(entry_id, page_id) means a citation for a page the ranker
-- already proposed cannot add a second row. The flag records that the author
-- named this page, whichever way it was surfaced, and leaves `origin` meaning
-- what it always meant: who put it on the list.
ALTER TABLE page_proposals ADD COLUMN lineage_cited INTEGER NOT NULL DEFAULT 0;
CREATE INDEX page_proposals_cited ON page_proposals(lineage_cited);
PRAGMA user_version=7;
