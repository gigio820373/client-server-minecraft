CREATE TABLE config_audit_log (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    instance_id TEXT NOT NULL REFERENCES instance(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    old TEXT NOT NULL,
    new TEXT NOT NULL
) STRICT;

CREATE INDEX config_audit_log_instance ON config_audit_log(instance_id, id);
