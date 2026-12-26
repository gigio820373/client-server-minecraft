CREATE TABLE java_runtime (
  id           TEXT PRIMARY KEY,
  vendor       TEXT NOT NULL,
  major        INTEGER NOT NULL,
  version      TEXT NOT NULL,
  arch         TEXT NOT NULL,
  executable   TEXT NOT NULL,
  managed      INTEGER NOT NULL,
  installed_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

-- NULL for generic process instances.
ALTER TABLE instance ADD COLUMN server_json TEXT;
