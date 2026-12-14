-- Migration 3: SSH tunnels for saved connections (MASTER.md §7.9, T2.6b, ADR-0023).
-- A connection without a tunnel has NULL in every column here. No column holds a secret: the SSH password, the
-- private key and its passphrase live in the credential store or the vault, and these columns keep only their IDs
-- (R6). The checks that compare columns sit on the column added last among those they name, because a check may
-- only name columns that exist when it is added. `IS` compares with NULL as a value: `ssh_auth = 'password'` would be
-- NULL for a connection without a tunnel, and a CHECK lets NULL pass.
ALTER TABLE connections ADD COLUMN ssh_host TEXT CHECK (length(ssh_host) BETWEEN 1 AND 255);
ALTER TABLE connections ADD COLUMN ssh_port INTEGER CHECK (ssh_port BETWEEN 1 AND 65535);
ALTER TABLE connections ADD COLUMN ssh_user_name TEXT CHECK (length(ssh_user_name) BETWEEN 1 AND 255);
-- The login method; the host, port, user and method are all set or all NULL.
ALTER TABLE connections ADD COLUMN ssh_auth TEXT
    CHECK (ssh_auth IN ('password', 'private_key'))
    CHECK ((ssh_auth IS NULL) = (ssh_host IS NULL)
        AND (ssh_auth IS NULL) = (ssh_port IS NULL)
        AND (ssh_auth IS NULL) = (ssh_user_name IS NULL));
ALTER TABLE connections ADD COLUMN ssh_password_secret TEXT
    CHECK (length(ssh_password_secret) = 32 AND ssh_password_secret NOT GLOB '*[^0-9a-f]*')
    CHECK (ssh_password_secret IS NULL OR ssh_auth IS 'password');
ALTER TABLE connections ADD COLUMN ssh_key_secret TEXT
    CHECK (length(ssh_key_secret) = 32 AND ssh_key_secret NOT GLOB '*[^0-9a-f]*')
    CHECK (ssh_key_secret IS NULL OR ssh_auth IS 'private_key');
ALTER TABLE connections ADD COLUMN ssh_passphrase_secret TEXT
    CHECK (length(ssh_passphrase_secret) = 32 AND ssh_passphrase_secret NOT GLOB '*[^0-9a-f]*')
    CHECK (ssh_passphrase_secret IS NULL OR ssh_key_secret IS NOT NULL);
