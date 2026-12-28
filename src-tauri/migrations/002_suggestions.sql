DROP TRIGGER protect_history_update;
DROP TRIGGER protect_history_delete;
ALTER TABLE text_operations RENAME TO text_operations_v1;
CREATE TABLE text_operations (id TEXT PRIMARY KEY, document_id TEXT NOT NULL REFERENCES documents(id), actor TEXT NOT NULL CHECK(actor IN ('manual','ai')), kind TEXT NOT NULL CHECK(kind IN ('edit','suggestion_accept')), old_text TEXT NOT NULL, new_text TEXT NOT NULL, revision INTEGER NOT NULL, timestamp TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE(document_id, revision));
INSERT INTO text_operations SELECT * FROM text_operations_v1;
DROP TABLE text_operations_v1;
CREATE TRIGGER protect_history_update BEFORE UPDATE ON text_operations BEGIN SELECT RAISE(ABORT, 'History is immutable'); END;
CREATE TRIGGER protect_history_delete BEFORE DELETE ON text_operations BEGIN SELECT RAISE(ABORT, 'History is immutable'); END;
CREATE TABLE change_suggestions (
  id TEXT PRIMARY KEY, document_id TEXT NOT NULL REFERENCES documents(id),
  old_text TEXT NOT NULL, proposed_text TEXT NOT NULL, rationale TEXT NOT NULL,
  start_byte INTEGER NOT NULL, end_byte INTEGER NOT NULL, base_revision INTEGER NOT NULL,
  status TEXT NOT NULL CHECK(status IN ('pending','accepted','rejected','review_required')) DEFAULT 'pending',
  provider_name TEXT NOT NULL, model TEXT NOT NULL, prompt_revision TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX suggestions_document ON change_suggestions(document_id, status);
UPDATE projects SET schema_version=2;
PRAGMA user_version=2;
