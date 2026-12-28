DROP TRIGGER IF EXISTS protect_original;
CREATE TABLE IF NOT EXISTS original_versions (
 id TEXT PRIMARY KEY,
 document_id TEXT NOT NULL REFERENCES documents(id),
 text TEXT NOT NULL,
 text_hash TEXT NOT NULL,
 replaced_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS original_versions_document ON original_versions(document_id,replaced_at);
UPDATE projects SET schema_version=15;
PRAGMA user_version=15;
