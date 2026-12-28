CREATE TABLE IF NOT EXISTS active_audio (
 document_id TEXT NOT NULL REFERENCES documents(id),
 block_id TEXT NOT NULL,
 take_id TEXT NOT NULL UNIQUE REFERENCES audio_takes(id),
 PRIMARY KEY(document_id, block_id)
);
CREATE TABLE IF NOT EXISTS audio_snippets (
 id TEXT PRIMARY KEY,
 document_id TEXT NOT NULL REFERENCES documents(id),
 block_id TEXT NOT NULL,
 position TEXT NOT NULL CHECK(position IN ('before','after')),
 label TEXT NOT NULL,
 path TEXT NOT NULL UNIQUE,
 hash TEXT NOT NULL,
 duration_ms INTEGER NOT NULL CHECK(duration_ms > 0),
 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX IF NOT EXISTS snippets_block ON audio_snippets(document_id,block_id);
DROP TRIGGER IF EXISTS audio_no_delete;
DROP TRIGGER IF EXISTS originals_no_delete;
UPDATE projects SET schema_version=12;
PRAGMA user_version=12;
