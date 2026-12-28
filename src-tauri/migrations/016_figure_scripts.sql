CREATE TABLE IF NOT EXISTS figure_scripts (
 document_id TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
 source_revision INTEGER NOT NULL,
 blocks_json TEXT NOT NULL DEFAULT '[]',
 selected_view TEXT NOT NULL DEFAULT 'text' CHECK(selected_view IN ('text','script')),
 updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
UPDATE projects SET schema_version=16;
PRAGMA user_version=16;
