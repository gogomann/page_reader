-- Voice assignments are stored as optional snapshots in the existing block JSON.
-- Bump the version so older apps cannot silently discard these fields.
UPDATE projects SET schema_version=8;
PRAGMA user_version=8;
