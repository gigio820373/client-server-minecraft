CREATE TABLE instance (
  id                TEXT PRIMARY KEY,
  name              TEXT NOT NULL UNIQUE COLLATE NOCASE,
  program           TEXT NOT NULL,
  args              TEXT NOT NULL,           -- JSON array
  cwd               TEXT,
  stop_command      TEXT NOT NULL,
  stop_timeout_secs INTEGER NOT NULL,
  lifecycle         TEXT NOT NULL CHECK (lifecycle IN ('stop_with_daemon','keep_running')),
  created_at        INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
