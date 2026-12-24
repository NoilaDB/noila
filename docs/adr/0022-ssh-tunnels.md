# ADR-0022: SSH tunnels: the `ssh` crate, `known_hosts` checks and the test server
- Status: accepted
- Date: 2026-12-14

## Context

T2.6 (MASTER.md §13): "SSH tunnels. `crates/ssh` per §7.9. AC: integration tests with an SSH container for password and key auth, unknown host, changed host key."

§7.9: "Password and private-key auth (with passphrase). Host keys are verified against `known_hosts`; an unknown host shows the fingerprint and asks once; a changed key blocks with a clear warning. Tunnel lifetime equals session lifetime. Keepalive on."

Earlier decisions this task builds on:
- ADR-0001 and §5: the SSH library is `russh`. ADR-0002 lists it as Apache-2.0.
- ADR-0006: `ring` is the only crypto provider; `deny.toml` bans `aws-lc-rs` and `aws-lc-sys`.
- ADR-0017: a driver never knows about SSH. The session manager opens the tunnel and gives the driver its local end as `ConnectionConfig::dial`; `server_host` keeps the database server's own name for TLS.
- ADR-0020: secrets of up to 64 KiB fit in the credential store, so that private keys can be stored there.
- ADR-0018: the test harness, its `noila-test` label and its proof that a port reaches the container it was created for (R3).

The maintainer decided two questions on 2026-12-14, in a question dialog:
1. "T2.6a + T2.6b (Recommended)": the task is split, because all of it is more than a day (§13). T2.6a is this crate and its tests, which meet the acceptance criterion. T2.6b puts SSH into the app: the SSH section of the connection dialog, the private key in the credential store, the prompt that shows the fingerprint, and "Test connection" through the tunnel.
2. "Ikkalasi (Recommended)": host keys are checked against the app's own `known_hosts` file and, read-only, the user's `~/.ssh/known_hosts`, so that hosts the user already trusts in OpenSSH are not asked about again and a key that changed since is caught. New keys are written only to the app's own file.

## Options considered

**The library's features.** `russh` 0.66.1, the latest release, turns on `aws-lc-rs` and compression by default. With default features off and `ring` on (chosen), it builds, and `cargo deny` passes. Also on: AES-CTR and AES-GCM besides ChaCha20-Poly1305; Diffie-Hellman, ECDH and ML-KEM key exchanges; ECDSA and RSA keys besides Ed25519; encrypted private keys. Off: compression, DSA and 3DES, ML-DSA keys. `rsa` 0.10.0, which `key-rsa` brings, has no open advisory.

**Reading `known_hosts`**
- `russh::keys::known_hosts`: it splits lines on single spaces only. It knows no markers, so a `@revoked` key reads as unknown instead of refused. It has no wildcards or negation, and a matching line whose key it cannot read fails the whole check.
- **A parser of our own** (`known_hosts.rs`, chosen), following the format in OpenSSH's `sshd(8)` manual:
  - fields separated by spaces or tabs; comments and blank lines skipped;
  - host patterns with `*`, `?` and `!`; `[host]:port` for ports other than 22; names compared without regard to case;
  - hashed names (`|1|salt|hash`, HMAC-SHA1, as `ssh-keygen -H` writes them);
  - `@revoked` lines refuse their key; `@cert-authority` lines, unknown markers and keys that cannot be read are skipped.

**How the user is asked about an unknown key**
- A callback during the handshake that waits for the user: the server's login timeout would run while the user reads the fingerprint.
- **The connection fails with `SshError::HostKeyUnknown`** (chosen), which carries the key: its type, its SHA-256 fingerprint in `ssh-keygen -l` form, and the public key. After the user has trusted it, `KnownHosts::trust` writes it to the app's file and the app connects again. If the server's key changed between the two connections, the second one fails as a changed key, so a swap in between is caught too.

**What `trust` may write.** `check` accepts a key that any file records. A trusted new key in the app's file would therefore hide a change that the user's file shows. `trust` checks first and refuses a changed or revoked key; a known key is not written again.

**The order of host key algorithms.** The key types that the files record for a server are offered first, as OpenSSH does, so that a server with several host keys presents one that is already known instead of causing a needless question. RSA signatures with SHA-1 (`ssh-rsa`) are not offered for host keys, as in OpenSSH since 8.8; `rsa-sha2-256` and `rsa-sha2-512` are.

**When forwarding is tried**
- At open, with a test channel to the database server: the server would see a connection that closes before its handshake, which MySQL counts as an aborted connect and, after `max_connect_errors`, answers by blocking the host.
- **For each connection to the local port** (chosen). If the SSH server refuses, the local connection closes, and `Tunnel::forward_error` says why, so the app can report that instead of the driver's "connection lost".

**The test server**
- There is no official OpenSSH image on Docker Hub.
- `linuxserver/openssh-server`: TCP forwarding is off, and its init system writes the server configuration at first start.
- The official Alpine image, installing OpenSSH at every start: network access and package downloads in every test.
- **An image built from `crates/test-support/docker/sshd`** (chosen):
  - `alpine:3.25.0` with `openssh-server`, `openssh-keygen` and `socat`, the user `noila`, and the label `noila-test=harness` on the image;
  - tagged `noila-test-sshd:<FNV-1a hash of the Dockerfile and entrypoint>`, so a change builds a new image, and built once per test process.

## Decision

1. **The crate.** `crates/ssh` (`noila-ssh`) depends on `noila-core` (for `Endpoint` and `Secret`), `russh` 0.66.1 with the features above, `tokio`, `thiserror`, and, for hashed `known_hosts` names, `hmac` 0.13.0, `sha1` 0.11.0 and `data-encoding` 2.11.1. Every public item is documented (`#![deny(missing_docs)]`).

2. **The API.**
   - `SshConfig` holds the SSH server, the user, the login method (`AuthMethod::Password` or `AuthMethod::PrivateKey`), the connect timeout and the keepalive. It holds nothing secret.
   - `SshSecrets` holds the password, or the private key and its passphrase. Each is a `noila_core::Secret`, and `Debug` shows only which are set.
   - `KnownHosts::new(own).with_read_only(user_file)`: `check`, `known_key_types` and `trust`, plus `KnownHosts::user_file()` for `~/.ssh/known_hosts`.
   - `Tunnel::open(config, secrets, known_hosts, target)` connects, checks the host key, logs in, and listens on `127.0.0.1` with a port that the operating system picks. `target` is the database server as the SSH server sees it. Then:
     - `local_endpoint()` is the driver's dial address;
     - `host_key()` is the server's checked key;
     - `forward_error()` is the last refused forwarding;
     - `closed_reason()` and `closed()` say when and why the SSH connection ended;
     - `close()` ends everything.

3. **Order of work in `Tunnel::open`.**
   1. The settings and secrets are checked, and the private key is read, before anything is sent. Host names that could not be written into a `known_hosts` line, such as names with spaces, commas, brackets or pattern characters, are refused.
   2. The TCP connection, the handshake and the login together are limited by the connect timeout (`SSH_TIMEOUT`).
   3. The host key is checked during the handshake; an unknown, changed or revoked key ends it there.
   4. Before logging in, the stored result of that check is read again, so that no password or signature is sent to a server whose key was not accepted.
   5. Only then does the login start, and only after it succeeds does the local port open.

4. **Private keys.** OpenSSH, PEM (PKCS#1, also encrypted with AES-128-CBC), PKCS#8 (also encrypted) and PuTTY formats, decrypted with the passphrase.
   - An encrypted key without a passphrase fails with `SSH_KEY_PASSPHRASE_REQUIRED`; a wrong passphrase with `SSH_KEY_PASSPHRASE_WRONG`.
   - PEM and PKCS#8 keys are recognized as encrypted by their header, because their decoder fails on the encrypted data without saying so.
   - RSA keys sign with SHA-512 or SHA-256 when the server lists them (`server-sig-algs`), otherwise with SHA-1, which servers before OpenSSH 7.2 need.

5. **Forwarding.**
   - Each connection to the local port gets its own `direct-tcpip` channel. Several may be open at once, which the driver's second connection for `KILL QUERY` needs (ADR-0004).
   - The listener stops when the SSH connection ends.
   - `close()` sends a disconnect and waits up to 5 s for the end. Dropping the tunnel stops the forwarder, and the SSH connection ends with its last handle.
     Changed on 2026-12-24 (KI-64): `close()` first stops accepting connections and waits up to 1 s for the ones through the tunnel to end. Before, it stopped the forwarder at once, and the goodbye that a database session had just written to the local port was often lost, so the server counted an aborted client. The wait is short because quitting waits 3 s for every connection (ADR-0026); a connection still open after it is closed. Dropping the tunnel does not wait.

6. **Keepalive.** Every 15 s of silence from the server; after 3 unanswered keepalives in a row the connection counts as lost (`SSH_CONNECTION_LOST`, "stopped answering keepalives"). Settings with 0 for either are refused, so keepalives cannot be turned off (§7.9).

7. **Errors.** `SshError`, with a stable code per variant:
   - `SSH_INVALID_CONFIG`, `SSH_UNREACHABLE`, `SSH_TIMEOUT`, `SSH_HANDSHAKE_FAILED`;
   - `SSH_HOST_KEY_UNKNOWN`, `SSH_HOST_KEY_CHANGED`, `SSH_HOST_KEY_REVOKED`, `SSH_KNOWN_HOSTS_FAILED`;
   - `SSH_KEY_INVALID`, `SSH_KEY_PASSPHRASE_REQUIRED`, `SSH_KEY_PASSPHRASE_WRONG`, `SSH_AUTHENTICATION_FAILED`;
   - `SSH_FORWARDING_FAILED`, `SSH_CONNECTION_LOST`, `SSH_LISTENER_FAILED`.

   A changed key's message names the new fingerprint and the file and line of the recorded key. A refused login names the methods the server still accepts. No message contains a password, a key or a passphrase.

8. **The test server** (`noila_test_support::TestSshServer`):
   - The container is named `noila-test-sshd-<random>`, labeled `noila-test=harness`, and publishes port 22 on `127.0.0.1` only. It has no volume.
   - At start it makes new host keys and sets a random password for `noila`. `ssh-keygen` in the container then makes seven test keys:
     - Ed25519, plain and encrypted;
     - RSA as PEM, plain and encrypted;
     - RSA as encrypted PKCS#8;
     - ECDSA P-256;
     - an Ed25519 key that the server does not accept.
   - `sshd` allows local forwarding only to the container's own `127.0.0.1:7`, an echo service, and `127.0.0.1:8`, where nothing listens.
   - R3: `ensure_harness_ssh_endpoint` refuses hosts other than `127.0.0.1` and ports that no running test SSH server of the process publishes. It then reads the server's version line without logging in. The line must end with the container's random mark, which `sshd` appends (`VersionAddendum`).
   - The test helpers can also replace the server's host keys (and make `sshd` load them), hash lines with `ssh-keygen -H`, count logged-in sessions, and pause the container.

## Consequences

- T2.6b uses this API:
  - the app's own file is `known_hosts` in the app data folder, with `KnownHosts::user_file()` read-only;
  - the password, the private key and its passphrase come from the credential store or the vault (ADR-0020, ADR-0021);
  - "Test connection" opens a tunnel, connects the driver to `local_endpoint()` with the database server's name as `server_host`, and closes the tunnel.
- T2.9's session manager owns one tunnel per session and closes it with the session. When `closed_reason()` is set, it marks the session dead (§7.2).
- `Cargo.lock` gains 60 packages: `noila-ssh`, `russh` and its RustCrypto dependencies. No existing version changed. The app does not depend on the crate yet: `cargo tree -p noila -i russh` finds nothing, so the binary is unchanged until T2.6b.
- `pnpm check:int` builds the test image on its first run on a machine: it pulls `alpine:3.25.0` and installs packages from Alpine's mirrors. The image is about 19 MB.
- ADR-0002 listed russh 0.65.4 from T1.6c; the pinned version is 0.66.1, the latest release.

## What was verified, and what was not

Verified on 2026-12-14 on the maintainer's machine: Windows 11 with Docker Desktop 29.9.3 and its Linux engine. The test server ran OpenSSH 10.x from Alpine 3.25.0.

**Unit tests:** 20 in `crates/ssh/src/tests.rs`:
- `known_hosts`: case, ports, patterns, hashed names, changes, other key types, revoked keys, skipped lines, unreadable files, and what `trust` writes and refuses;
- the algorithm order and the settings checks;
- secrets kept out of `Debug`;
- private keys made and encrypted in the test, and text that is not a key;
- the error codes.

**Integration tests:** 9 in `crates/ssh/tests/int_tunnel.rs`, which passed together in about 17 s:
- **an unknown host key:** the error carries the fingerprint that `ssh-keygen -l` shows in the container. Nothing is written and nobody logs in until the user trusts it. After that, two more connections are accepted without asking, and nothing more is written;
- **a changed host key:** after the server's host keys are replaced, the connection is refused with the new fingerprint and the file and line of the recorded key. `trust` refuses the new key, and a tunnel opened before the change keeps working;
- **the user's OpenSSH file:** lines hashed by `ssh-keygen -H` are read, the file is never written, and a change and a `@revoked` key in it are refused;
- **password login:** 8 MiB echoed back unchanged, and three 1 MiB streams at once. A wrong password is refused, and its message names the methods the server accepts, without the password;
- **key login:** each of the six accepted test keys logs in; encrypted keys without a passphrase and with a wrong one are refused with their own codes; an unknown key is refused;
- **forwarding:** a refused target and a closed port each close the local connection and are reported with their reasons; the SSH connection stays open;
- **closing:** `close()` and dropping each close the local port and end the server's session, also with a connection open;
- **keepalive:** with keepalives every 1 s, an idle tunnel stays open for 4 s. A paused container is noticed after the keepalives run out, and then the port closes;
- **failures in time:** a name that does not resolve fails with `SSH_UNREACHABLE`, and a paused server fails with `SSH_TIMEOUT` after 3 s.

**Harness tests:** 2 in `crates/test-support/tests/int_ssh_server.rs`:
- the label on the container and the image, the name, only port 22 on `127.0.0.1`, no volume;
- the refusals of `localhost` and of a port that is no test server;
- the host keys and the seven test keys, with encryption where expected;
- removal by `stop` and by drop.

Afterwards, no container labeled `noila-test` was left.

**Mutation checks.** Each change was made for a moment and then reverted; each failed its test:
- an unknown key counted as known;
- `trust` writing a changed key;
- a different key of the same type not counted as a change;
- hashed names never matching;
- keepalives off;
- dropping the tunnel without stopping the forwarder;
- the harness checking a wrong mark;
- encrypted PEM and PKCS#8 keys not recognized;
- a refused forwarding not kept.

One mutation did not fail a test, by design: with the handler accepting every key, the unknown-key test still passed. The second check before the login (Decision 3) still refused the key, and no session was opened.

Verified after this ADR was accepted: CI on Linux, on the pull request of this change (NoilaDB/noila#27). In run 49229155519, `check:int (ubuntu-22.04)` passed `int_tunnel` (9 tests in 14.44 s) and `int_ssh_server` (2 tests in 2.62 s).

Not verified:
- SSH servers other than OpenSSH 10.x, such as Dropbear, older OpenSSH releases and the OpenSSH that ships with Windows;
- which key exchange and cipher were negotiated: the server and russh chose them, and the tests did not record them;
- RSA signatures with SHA-1 for servers without `server-sig-algs`;
- PuTTY keys;
- an IPv6 SSH server;
- a real network with latency and loss;
- a database server behind the tunnel: the driver through a tunnel comes with T2.6b (ADR-0023).
