CREATE TABLE audio_originals (
 take_id TEXT PRIMARY KEY REFERENCES audio_takes(id),
 path TEXT NOT NULL UNIQUE,
 hash TEXT NOT NULL,
 format TEXT NOT NULL
);
CREATE TRIGGER originals_no_update BEFORE UPDATE ON audio_originals BEGIN SELECT RAISE(ABORT,'Audio bleibt erhalten'); END;
CREATE TRIGGER originals_no_delete BEFORE DELETE ON audio_originals BEGIN SELECT RAISE(ABORT,'Audio bleibt erhalten'); END;
UPDATE projects SET schema_version=7;
PRAGMA user_version=7;
