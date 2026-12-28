CREATE TABLE IF NOT EXISTS timeline_documents (
 document_id TEXT PRIMARY KEY REFERENCES documents(id)
);
CREATE TABLE IF NOT EXISTS timeline_clips (
 id TEXT PRIMARY KEY,
 document_id TEXT NOT NULL REFERENCES documents(id),
 kind TEXT NOT NULL CHECK(kind IN ('speech','sound')),
 source_id TEXT NOT NULL,
 start_ms INTEGER NOT NULL CHECK(start_ms BETWEEN 0 AND 28800000)
);
CREATE UNIQUE INDEX IF NOT EXISTS timeline_one_speech_per_block ON timeline_clips(document_id,source_id) WHERE kind='speech';
CREATE INDEX IF NOT EXISTS timeline_clip_order ON timeline_clips(document_id,start_ms,id);
UPDATE projects SET schema_version=13;
PRAGMA user_version=13;
