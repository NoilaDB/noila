-- Migration 1: the settings table (MASTER.md §7.7).
-- One row per setting. The value is JSON text. Secrets are never stored here (R6).
CREATE TABLE settings (
    key TEXT NOT NULL PRIMARY KEY CHECK (length(key) BETWEEN 1 AND 128),
    value TEXT NOT NULL CHECK (json_valid(value))
) STRICT;
