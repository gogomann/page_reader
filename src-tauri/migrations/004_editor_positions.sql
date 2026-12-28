CREATE TABLE editor_positions (
 document_id TEXT PRIMARY KEY REFERENCES documents(id),
 base_revision INTEGER NOT NULL CHECK(base_revision >= 0),
 start_byte INTEGER NOT NULL CHECK(start_byte >= 0),
 end_byte INTEGER NOT NULL CHECK(end_byte >= start_byte)
);
UPDATE projects SET schema_version=4;
PRAGMA user_version=4;
