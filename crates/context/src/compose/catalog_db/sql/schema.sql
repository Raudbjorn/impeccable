CREATE TABLE sources (id TEXT PRIMARY KEY, data TEXT NOT NULL CHECK(json_valid(data)));
CREATE TABLE manuals (id TEXT PRIMARY KEY REFERENCES sources(id), title TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('identity','mixed','guidance')), file TEXT NOT NULL, page_count INTEGER NOT NULL, content_hash TEXT NOT NULL);
CREATE TABLE pages (id INTEGER PRIMARY KEY, manual_id TEXT NOT NULL REFERENCES manuals(id), page_no INTEGER NOT NULL CHECK(page_no>0), width_pt REAL NOT NULL, height_pt REAL NOT NULL, content TEXT NOT NULL DEFAULT '', render_path TEXT, UNIQUE(manual_id,page_no));
CREATE TABLE spans (id INTEGER PRIMARY KEY, page_id INTEGER NOT NULL REFERENCES pages(id), source_ref TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('text','heading','caption','picture','table','ocr')), bbox TEXT CHECK(bbox IS NULL OR (json_valid(bbox) AND json_array_length(bbox)=4)), content TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)), ordinal INTEGER NOT NULL, active INTEGER NOT NULL DEFAULT 1, UNIQUE(page_id,source_ref));
CREATE TABLE entries (id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('well','family','concept','composition_family','composition','guidance')), parent_id TEXT REFERENCES entries(id) DEFERRABLE INITIALLY DEFERRED, data TEXT NOT NULL CHECK(json_valid(data)), content_hash TEXT NOT NULL, ordinal INTEGER NOT NULL);
CREATE TRIGGER entry_parent_insert BEFORE INSERT ON entries BEGIN
 SELECT CASE WHEN (NEW.kind IN ('family','concept','composition') AND NOT EXISTS(SELECT 1 FROM entries p WHERE p.id=NEW.parent_id AND p.kind=CASE NEW.kind WHEN 'family' THEN 'well' WHEN 'concept' THEN 'family' ELSE 'composition_family' END)) OR (NEW.kind NOT IN ('family','concept','composition') AND NEW.parent_id IS NOT NULL) THEN RAISE(ABORT,'invalid taxonomy parent') END;
END;
CREATE TRIGGER entry_parent_update BEFORE UPDATE ON entries BEGIN
 SELECT CASE WHEN NEW.kind!=OLD.kind OR (NEW.kind IN ('family','concept','composition') AND NOT EXISTS(SELECT 1 FROM entries p WHERE p.id=NEW.parent_id AND p.kind=CASE NEW.kind WHEN 'family' THEN 'well' WHEN 'concept' THEN 'family' ELSE 'composition_family' END)) THEN RAISE(ABORT,'invalid taxonomy update') END;
END;
CREATE TABLE entry_sources (entry_id TEXT REFERENCES entries(id), source_id TEXT REFERENCES sources(id), PRIMARY KEY(entry_id,source_id));
CREATE TABLE evidence (id INTEGER PRIMARY KEY, entry_id TEXT NOT NULL REFERENCES entries(id), source_id TEXT REFERENCES sources(id), page_id INTEGER REFERENCES pages(id), span_id INTEGER REFERENCES spans(id), role TEXT NOT NULL CHECK(role IN ('cite','palette','figure','vernacular','font','lineage')), note TEXT NOT NULL DEFAULT '', original TEXT NOT NULL DEFAULT '', CHECK((source_id IS NOT NULL)+(page_id IS NOT NULL)+(span_id IS NOT NULL)=1));
CREATE UNIQUE INDEX evidence_unique ON evidence(entry_id,coalesce(source_id,''),coalesce(page_id,0),coalesce(span_id,0),role,original);
CREATE TABLE reviews (entry_id TEXT NOT NULL REFERENCES entries(id), content_hash TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)), PRIMARY KEY(entry_id,content_hash));
CREATE TABLE metadata (key TEXT PRIMARY KEY, data TEXT NOT NULL CHECK(json_valid(data)));
CREATE TABLE revisions (id TEXT PRIMARY KEY, bundle TEXT NOT NULL CHECK(json_valid(bundle)), created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE TRIGGER revision_immutable BEFORE UPDATE ON revisions BEGIN SELECT RAISE(ABORT,'immutable revision'); END;
CREATE TABLE rolls (id INTEGER PRIMARY KEY, key TEXT NOT NULL, slug TEXT NOT NULL, catalog_revision TEXT NOT NULL REFERENCES revisions(id), snapshot TEXT NOT NULL CHECK(json_valid(snapshot)), retrieval TEXT NOT NULL CHECK(json_valid(retrieval)), complete INTEGER NOT NULL DEFAULT 0 CHECK(complete IN (0,1)), UNIQUE(key,slug,catalog_revision,retrieval));
CREATE TABLE roll_items (roll_id INTEGER NOT NULL REFERENCES rolls(id), entry_id TEXT NOT NULL REFERENCES entries(id), role TEXT NOT NULL CHECK(role IN ('challenger','composition_dealt','staging')), rank INTEGER NOT NULL CHECK(rank>=0), PRIMARY KEY(roll_id,entry_id,role), UNIQUE(roll_id,role,rank));
CREATE UNIQUE INDEX one_staging ON roll_items(roll_id) WHERE role='staging';
CREATE TRIGGER item_insert BEFORE INSERT ON roll_items BEGIN
 SELECT CASE WHEN (SELECT complete FROM rolls WHERE id=NEW.roll_id)=1 THEN RAISE(ABORT,'immutable completed roll') END;
 SELECT CASE WHEN NOT EXISTS(SELECT 1 FROM entries WHERE id=NEW.entry_id AND kind=CASE NEW.role WHEN 'challenger' THEN 'concept' ELSE 'composition' END) THEN RAISE(ABORT,'invalid roll item kind') END;
 SELECT CASE WHEN NEW.role='staging' AND NOT EXISTS(SELECT 1 FROM roll_items WHERE roll_id=NEW.roll_id AND entry_id=NEW.entry_id AND role='composition_dealt') THEN RAISE(ABORT,'staging must be dealt') END;
END;
CREATE TRIGGER item_update BEFORE UPDATE ON roll_items BEGIN SELECT RAISE(ABORT,'replace incomplete roll items instead'); END;
CREATE TRIGGER item_delete BEFORE DELETE ON roll_items WHEN (SELECT complete FROM rolls WHERE id=OLD.roll_id)=1 BEGIN SELECT RAISE(ABORT,'immutable completed roll'); END;
CREATE TRIGGER roll_complete BEFORE UPDATE ON rolls BEGIN
 SELECT CASE WHEN OLD.complete=1 THEN RAISE(ABORT,'immutable completed roll') END;
 SELECT CASE WHEN NEW.complete=1 AND (SELECT count(*) FROM roll_items WHERE roll_id=NEW.id AND role='staging')!=1 THEN RAISE(ABORT,'completed roll requires staging') END;
END;
CREATE TABLE embeddings (id INTEGER PRIMARY KEY, page_id INTEGER REFERENCES pages(id), span_id INTEGER REFERENCES spans(id), entry_id TEXT REFERENCES entries(id), variant TEXT NOT NULL, segment INTEGER NOT NULL DEFAULT 0, model TEXT NOT NULL, dimension INTEGER NOT NULL CHECK(dimension=1024), content_hash TEXT NOT NULL, preprocessing TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('pending','ready','failed')), usage TEXT NOT NULL DEFAULT '{}', error TEXT, CHECK((page_id IS NOT NULL)+(span_id IS NOT NULL)+(entry_id IS NOT NULL)=1));
CREATE UNIQUE INDEX embedding_owner ON embeddings(coalesce(page_id,0),coalesce(span_id,0),coalesce(entry_id,''),variant,segment,model,preprocessing);
CREATE VIRTUAL TABLE vectors USING vec0(embedding float[1024] distance_metric=cosine);
CREATE TABLE api_checks (model TEXT PRIMARY KEY, checked_at TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
PRAGMA user_version=1;
