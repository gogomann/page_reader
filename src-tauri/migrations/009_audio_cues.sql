-- Optional audio cues are stored in each block snapshot and its undo history.
UPDATE projects SET schema_version=9;
PRAGMA user_version=9;
