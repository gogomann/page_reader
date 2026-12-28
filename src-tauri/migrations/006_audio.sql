CREATE TABLE audio_takes (
 id TEXT PRIMARY KEY,
 document_id TEXT NOT NULL REFERENCES documents(id),
 block_id TEXT,
 input_json TEXT NOT NULL,
 fingerprint TEXT NOT NULL,
 path TEXT NOT NULL UNIQUE,
 hash TEXT NOT NULL,
 duration_ms INTEGER NOT NULL CHECK(duration_ms > 0),
 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX audio_block ON audio_takes(document_id, block_id, created_at);
CREATE TRIGGER audio_no_update BEFORE UPDATE ON audio_takes BEGIN SELECT RAISE(ABORT,'Audio-Takes sind unveränderlich'); END;
CREATE TRIGGER audio_no_delete BEFORE DELETE ON audio_takes BEGIN SELECT RAISE(ABORT,'Audio-Takes bleiben erhalten'); END;
UPDATE projects SET schema_version=6;
PRAGMA user_version=6;
