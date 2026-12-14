CREATE INDEX connections_group_id ON connections (group_id);
CREATE TABLE connection_groups (
    id TEXT NOT NULL PRIMARY KEY DEFAULT (lower(hex(randomblob(16))))
        CHECK (length(id) = 32 AND id NOT GLOB '*[^0-9a-f]*'),
    name TEXT NOT NULL COLLATE NOCASE UNIQUE
        CHECK (length(name) BETWEEN 1 AND 100 AND name = trim(name))
) STRICT;
CREATE TABLE connections (
    id TEXT NOT NULL PRIMARY KEY DEFAULT (lower(hex(randomblob(16))))
        CHECK (length(id) = 32 AND id NOT GLOB '*[^0-9a-f]*'),
    -- Deleting a group moves its connections out of it; it never deletes them.
    group_id TEXT REFERENCES connection_groups (id) ON DELETE SET NULL,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100 AND name = trim(name)),
    color TEXT CHECK (color IN ('red', 'orange', 'yellow', 'green', 'teal', 'blue', 'purple', 'pink')),
    production INTEGER NOT NULL CHECK (production IN (0, 1)),
    -- The driver: 'mysql' for MySQL and MariaDB. The app checks the value, so a later engine needs no table rebuild.
    engine TEXT NOT NULL CHECK (length(engine) BETWEEN 1 AND 32),
    host TEXT NOT NULL CHECK (length(host) BETWEEN 1 AND 255),
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
    user_name TEXT NOT NULL CHECK (length(user_name) BETWEEN 1 AND 255),
    database_name TEXT CHECK (length(database_name) BETWEEN 1 AND 255),
    tls_mode TEXT NOT NULL
        CHECK (tls_mode IN ('disabled', 'preferred', 'required', 'verify_ca', 'verify_identity')),
    tls_ca_file TEXT CHECK (length(tls_ca_file) BETWEEN 1 AND 4096),
    tls_client_cert_file TEXT CHECK (length(tls_client_cert_file) BETWEEN 1 AND 4096),
    -- The IDs of the secrets in the credential store or the vault, never the secrets.
    password_secret TEXT
        CHECK (length(password_secret) = 32 AND password_secret NOT GLOB '*[^0-9a-f]*'),
    client_key_secret TEXT
        CHECK (length(client_key_secret) = 32 AND client_key_secret NOT GLOB '*[^0-9a-f]*')
, ssh_host TEXT CHECK (length(ssh_host) BETWEEN 1 AND 255), ssh_port INTEGER CHECK (ssh_port BETWEEN 1 AND 65535), ssh_user_name TEXT CHECK (length(ssh_user_name) BETWEEN 1 AND 255), ssh_auth TEXT
    CHECK (ssh_auth IN ('password', 'private_key'))
    CHECK ((ssh_auth IS NULL) = (ssh_host IS NULL)
        AND (ssh_auth IS NULL) = (ssh_port IS NULL)
        AND (ssh_auth IS NULL) = (ssh_user_name IS NULL)), ssh_password_secret TEXT
    CHECK (length(ssh_password_secret) = 32 AND ssh_password_secret NOT GLOB '*[^0-9a-f]*')
    CHECK (ssh_password_secret IS NULL OR ssh_auth IS 'password'), ssh_key_secret TEXT
    CHECK (length(ssh_key_secret) = 32 AND ssh_key_secret NOT GLOB '*[^0-9a-f]*')
    CHECK (ssh_key_secret IS NULL OR ssh_auth IS 'private_key'), ssh_passphrase_secret TEXT
    CHECK (length(ssh_passphrase_secret) = 32 AND ssh_passphrase_secret NOT GLOB '*[^0-9a-f]*')
    CHECK (ssh_passphrase_secret IS NULL OR ssh_key_secret IS NOT NULL)) STRICT;
CREATE TABLE settings (
    key TEXT NOT NULL PRIMARY KEY CHECK (length(key) BETWEEN 1 AND 128),
    value TEXT NOT NULL CHECK (json_valid(value))
) STRICT;
