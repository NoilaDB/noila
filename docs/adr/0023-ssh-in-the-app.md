# ADR-0023: SSH tunnels in the app: settings, secrets, the host key prompt and "Test connection"
- Status: accepted
- Date: 2026-12-14

## Context

T2.6b is the second half of T2.6, after the maintainer's split of 2026-12-14 ("T2.6a + T2.6b (Recommended)", ADR-0022). It covers:
- the SSH section of the connection dialog;
- the private key in the credential store;
- the prompt that shows an unknown host key's fingerprint;
- "Test connection" through the tunnel.

§7.9: "Password and private-key auth (with passphrase). Host keys are verified against `known_hosts`; an unknown host shows the fingerprint and asks once; a changed key blocks with a clear warning."

Earlier decisions this task builds on:
- ADR-0022: the `noila-ssh` API. An unknown host key ends the connection with the key in the error, and `KnownHosts::trust` writes it to the app's own file. The user's `~/.ssh/known_hosts` is read and never written ("Ikkalasi (Recommended)").
- ADR-0021: the connection manager's two rules for secrets: a new secret is stored before the row refers to it, and a removed one is deleted before the row stops referring to it. A chosen key file is read by Rust and kept under a random token. The webview never receives a stored secret.
- ADR-0017 and ADR-0019: the driver dials `ConnectionConfig::dial`, and TLS checks `server_host`, the database server's own name.
- ADR-0018: the test harness and its proof that a port reaches the container it was created for (R3).

## Options considered

**Where the tunnel's settings are kept**
- A table of SSH servers that connections share: §7.9 does not ask for it, and an edit of one connection would change others.
- **Seven columns in `connections`** (chosen; migration 3): `ssh_host`, `ssh_port`, `ssh_user_name`, `ssh_auth` and the three secret IDs. One row holds a connection and its tunnel, so each save is still one `INSERT` or `UPDATE`, and the two rules of ADR-0021 hold unchanged.
  - `CHECK` constraints keep the columns consistent: the four settings are all set or all `NULL`; the password ID only with `ssh_auth = 'password'`; the key ID only with `'private_key'`; the passphrase ID only with a key.
  - These comparisons use `IS`: a `CHECK` passes when its expression is `NULL`, so `ssh_auth = 'password'` with `ssh_auth` `NULL` would let a password ID stay without a tunnel. A test writes each half-set state with raw SQL and expects a refusal.

**How the five secrets are handled.** A connection now has up to five: the database password, the client key, the SSH password, the SSH private key and its passphrase.
- Copying the password and client-key code three more times.
- **One `Slot` per secret** (chosen), with create, update, clone, delete and test written once over all slots.

  A secret that the settings do not use, for example the SSH password of a connection that now logs in with a key, is removed on save. A new value for an unused slot is refused (`CONNECTION_INVALID`, with the field in `detail`), so no secret is stored that nothing uses.

**Reading the private key**
- The webview reads the file: the key would pass through the webview (R6).
- **A command `choose_ssh_key`** (chosen), like `choose_client_key`:
  - Rust opens the system's file dialog in `~/.ssh` if it exists, showing every file, because key files often have no extension;
  - Rust reads at most 64 KiB of UTF-8 and checks with `noila_ssh::private_key_is_encrypted` that the SSH crate can read it as a private key;
  - the webview gets the token, the file name, and whether the key is encrypted, so the dialog can ask for the passphrase;
  - `discard_client_key` discards either kind of token.

**The passphrase**
- Asked at each connection: the prompt belongs to the session manager (T2.9).
- **Stored as the fifth secret, optional** (chosen). A key saved without its passphrase fails its test with `SSH_KEY_PASSPHRASE_REQUIRED`. When a new key without encryption replaces one, a stored passphrase is removed.

**Asking about an unknown host key**
- An error code that the UI answers by sending the key back to be trusted: then the webview could make the app trust any key it names.
- **A result with two kinds** (chosen): `test_connection` returns `connected` with the report, or `unknownHostKey` with a prompt. Rust keeps the presented `HostKey` under a random token: at most 16, the oldest dropped first.
  - The prompt carries the server, the key type, the SHA-256 fingerprint, and the key types already known for the server.
  - `trust_ssh_host_key(token)` writes the kept key with `KnownHosts::trust`, which refuses a changed or revoked key. The webview sends only the token, so it can trust only a key that a server presented.
  - The UI then tests again. If the key changed in between, the second test fails as a changed key (ADR-0022).

**The prompt in the UI**
- Inside the connection dialog's result area: T2.9 opens sessions from the sidebar, where there is no such area.
- **A global dialog** (chosen), with a promise-returning store like the vault prompt. The connection dialog awaits it, and T2.9 can await it too.

  "Cancel" is its first control, so `showModal()` focuses it and Enter does not trust a key by accident. A key that is known with other types gets a note to ask the server's administrator.

**A changed host key.** No prompt: the test fails with `SSH_HOST_KEY_CHANGED`. The dialog shows a warning that someone may be intercepting the connection, followed by Rust's message, which names the new fingerprint and the file and line of the recorded key. The app has no command to forget a recorded key (KI-29).

**The test through the tunnel**
- The tunnel opens with the 15-second connect timeout of "Test connection". The driver dials its local end, and `server_host` stays the database host, so TLS still checks the database server's own name.
- The tunnel closes after the test.
- When the driver fails and the tunnel recorded a refused forwarding, the SSH server's reason (`SSH_FORWARDING_FAILED`) is reported instead of the driver's "connection lost".
- The report gains the SSH server and its host key.

**Checking the settings at save.** `SshConfig::check()` is new in `noila-ssh`. It checks what `Tunnel::open` would refuse before it sends anything, so the app refuses those settings when they are saved: for example a host with spaces, brackets or pattern characters, which could not be written into a `known_hosts` line.

**The integration test**
- A test target in the app crate: the app is a binary crate, and an `int_*` test target cannot use its code.
- **`crates/driver-mysql/tests/int_ssh_tunnel.rs`** (chosen). It does what "Test connection" does: the driver through a `noila-ssh` tunnel, with TLS checking the server's name. The app's own steps around it are covered by unit tests.

**Reaching the database container through the SSH container**
- A Docker network for the two containers: one more resource to create, label and remove.
- **The database container's address on Docker's default bridge network** (chosen). No new resource.
  - `TestSshServer::start_forwarding_to(&[&TestServer])` adds each server's bridge address to `sshd`'s `PermitOpen`, through the variable `NOILA_SSH_PERMIT_OPEN`. Forwarding stays refused to every other target.
  - `TestServer::connection_config_through(local)` refuses hosts other than `127.0.0.1`. It then proves with the process-list check of ADR-0018 that a connection to `local` lands in this database container.

## Decision

1. **Storage.** Migration 3 (`crates/storage/migrations/0003_ssh.sql`, snapshot `schema/v0003.sql`) adds the seven columns with their `CHECK` constraints. `ConnectionFields::ssh` is `Option<SshFields>`; `SCHEMA_VERSION` is 3.

2. **Commands and types**, generated into `bindings.ts`:
   - `ConnectionSettings::ssh: Option<SshSettings { host, port, user, auth: SshAuthSetting }>`;
   - `SavedConnection` gains `hasSshPassword`, `hasSshKey` and `hasSshPassphrase`;
   - `ConnectionDraft` gains `sshPassword`, `sshKey` and `sshPassphrase`. The client key's change type is renamed `KeyFileChange`, because both key files use it;
   - `test_connection` returns `TestOutcome`; `TestReport` gains `ssh`;
   - new commands `choose_ssh_key` and `trust_ssh_host_key`, each with its permission. The capability now grants 23 commands.

3. **`known_hosts` files.** `known_hosts` in the app data folder is the app's own file. `KnownHosts::user_file()` is added read-only when there is a home folder. Both are managed as Tauri state (`tunnel.rs`, `Tunnels`), together with the host keys waiting for a decision.

4. **The rules for SSH settings.** At save and at test time:
   - the SSH host has 1 to 255 characters after trimming;
   - the port is 1 to 65535;
   - the user has 1 to 255 characters, without control characters;
   - the settings pass `SshConfig::check()`.

   A password login needs an SSH password and a key login needs a key, either stored or new. Each problem names its field: `sshHost`, `sshPort`, `sshUser`, `sshPassword` or `sshKey`.

5. **The UI.**
   - The connection dialog has an "SSH tunnel" section, last, off by default. It holds a checkbox, the host, a port that starts at 22, the user, a login method (password or private key), and the method's secrets. Saved secrets show as saved, as the database password does.
   - The SSH password can be changed but not removed, because the login needs it. The passphrase field is hidden when the chosen key is not encrypted.
   - With the tunnel on, the database host gets a hint: it is the host as the SSH server reaches it.
   - Both chosen key files have their own pending token. A token that the saved draft did not use is discarded.
   - The test result names the SSH server and its host key. A declined key reads "The SSH server's host key was not trusted, so Noila did not connect."
   - Every SSH error code has an English message.

## Consequences

- The release binary now contains `russh` and its RustCrypto crates. On Windows it also imports `userenv.dll`, for `std::env::home_dir`, which finds `~/.ssh`. That DLL is part of Windows, so `docs/runtime-deps.md` gains a row for it, and the gate (`node scripts/runtime-deps.mjs`) passes again.
- The app database is at schema version 3. A database at version 3 cannot be opened by v0.1.1 or by builds of T2.5 and T2.6a (KI-9).
- T2.9's session manager opens the tunnel as `run_test_input` does, keeps it for the session's life, and awaits the same host key prompt.
- `noila-test-support` gains `TestServer::network_endpoint`, `TestServer::connection_config_through` and `TestSshServer::start_forwarding_to`. The image's entrypoint changed, so its tag changed and the next `pnpm check:int` builds it again.

## What was verified, and what was not

The evidence is in `docs/PROGRESS.md`, entry "T2.6b".

Not verified:
- the dialog and the prompt in the running app: only component tests with a mocked IPC layer (KI-27);
- `run_test_input`, the app's function that opens the tunnel and runs the driver, against a server. Its parts are unit-tested, and the same steps run in `int_ssh_tunnel`;
- SSH servers other than OpenSSH 10.x (KI-28).
