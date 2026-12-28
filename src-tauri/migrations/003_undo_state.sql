CREATE TABLE undo_states (
  document_id TEXT PRIMARY KEY REFERENCES documents(id),
  base_revision INTEGER NOT NULL CHECK(base_revision >= 0),
  undo_stack TEXT NOT NULL,
  redo_stack TEXT NOT NULL
);
UPDATE projects SET schema_version=3;
PRAGMA user_version=3;
