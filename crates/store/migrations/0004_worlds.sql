-- Worlds Cairn keeps. While a server uses one, `folder` is its level name in
-- that server's folder; otherwise the files are in `worlds/<id>`.
CREATE TABLE world (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    origin TEXT NOT NULL,
    instance_id TEXT REFERENCES instance(id) ON DELETE CASCADE,
    folder TEXT,
    trashed_at INTEGER,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK ((instance_id IS NULL) = (folder IS NULL)),
    CHECK (trashed_at IS NULL OR instance_id IS NULL)
) STRICT;

CREATE UNIQUE INDEX world_place ON world(instance_id, folder) WHERE instance_id IS NOT NULL;
