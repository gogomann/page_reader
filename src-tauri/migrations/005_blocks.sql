CREATE TABLE characters (
 id TEXT PRIMARY KEY,
 name TEXT NOT NULL,
 provider TEXT NOT NULL,
 model TEXT NOT NULL,
 voice_id TEXT NOT NULL
);
CREATE TABLE block_documents (
 document_id TEXT PRIMARY KEY REFERENCES documents(id),
 base_revision INTEGER NOT NULL CHECK(base_revision>=0),
 generation INTEGER NOT NULL CHECK(generation>=0),
 blocks_json TEXT NOT NULL,
 undo_json TEXT NOT NULL,
 redo_json TEXT NOT NULL
);
CREATE TABLE block_operations (
 id TEXT PRIMARY KEY,
 document_id TEXT NOT NULL REFERENCES documents(id),
 generation INTEGER NOT NULL,
 base_revision INTEGER NOT NULL,
 before_revision INTEGER NOT NULL,
 kind TEXT NOT NULL,
 before_json TEXT NOT NULL,
 after_json TEXT NOT NULL,
 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 UNIQUE(document_id,generation)
);
CREATE TRIGGER protect_block_history_update BEFORE UPDATE ON block_operations BEGIN SELECT RAISE(ABORT,'Block history is immutable'); END;
CREATE TRIGGER protect_block_history_delete BEFORE DELETE ON block_operations BEGIN SELECT RAISE(ABORT,'Block history is immutable'); END;
UPDATE projects SET schema_version=5;
PRAGMA user_version=5;
