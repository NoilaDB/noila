# ADR-0019: MySQL driver: connecting and TLS
- Status: accepted
- Date: 2026-12-12

## Context

T2.3 (MASTER.md §13) asks for the first part of the MySQL and MariaDB driver: a TCP connection, `utf8mb4`, `server_info`, and the TLS modes disabled, preferred, required, verify-CA and verify-identity, with a CA file and client certificates. Its acceptance criterion is integration tests for each TLS mode on every server version.

Decisions this task builds on:
- ADR-0004: `mysql_async` is the driver.
  - Point 3: its bundled root list (`webpki-roots`) stays off.
  - Point 4: verify-CA without a host-name check must work before T2.3 is merged; a patch needs the maintainer's approval.
  - Point 5: the rules for `crates/driver-mysql`. This task owns "an interrupted connection is closed and never reused" and "the character set is set to utf8mb4 explicitly".
- ADR-0006:
  - Point 3: the verifying modes trust the operating system's roots, read once with `rustls-native-certs` and each checked with `RootCertStore::add`, plus the connection's CA file. An unknown issuer tells the user to add the CA file.
  - Point 4: `deny.toml` bans `webpki-roots` except through `mysql_async`.
- ADR-0017: the `DbDriver` and `DbSession` traits, and `ConnectionConfig`, whose `server_host` is the name for TLS while `dial` is the endpoint to connect to.
- ADR-0018: the test harness. Its servers had only the images' own TLS setup.

What was found while preparing this task (2026-12-12):
- `mysql_async` 0.37.1 is still the latest release (2026-09-01). Upstream fixed verify-CA on 2026-09-21 (blackbeam/mysql_async PR #408: the name mismatch is matched by its rustls variant, not by its text).
- Upstream also fixed a data race and use-after-free in the MariaDB column cache of 0.37.1 (issue #406), which can be reached from safe code. There is no RustSec advisory for it.
- Since 0.37.1, `master` has 35 commits. Besides the two fixes, it:
  - refuses commands on a connection whose command was dropped midway;
  - bounds the metadata that the server sends during the handshake;
  - adds MariaDB's "zero-config TLS", which accepts a self-signed certificate by checking it against the password, only when no root certificate is configured;
  - moves to `mysql_common` 0.38.2.
- At commit `f5fe460cc6cc29538077ca94261935ee077d069a` (2026-11-08), it adds 29 crates to a tree of `mysql_async` alone: 157 crates instead of 132 (for example `x509-parser`, `asn1-rs`, `der-parser`, `nom`, `sha2` 0.10 and 0.11). With an `allow-git` entry and the `webpki-roots` license exception, `cargo deny` passed licenses, bans, sources and advisories.
- In this repository the change adds 43 packages to `Cargo.lock`, including `rcgen` for the tests, and changes no existing version.

## Options considered

1. **Where the verify-CA fix comes from.** The maintainer was asked (ADR-0004 point 4):
   - the upstream commit as a git dependency, pinned by its hash, back to crates.io once a release has the fixes (chosen: "Upstream commit (Recommended)");
   - a copy of 0.37.1 in the repository with only the 53-line fix: 64 files and 14,663 lines of copied code. It keeps the version the spike measured, but also the data race of issue #406;
   - waiting for a release, with T2.3 built but not merged until then.
2. **Preferred mode.** `mysql_async` fails a connection with TLS options when the server has no TLS (`NoClientSslFlagFromServer`); it has no "use TLS if offered" setting.
   - A second connection without TLS after that error (chosen). It costs one more connection, only with a server without TLS.
   - Reading the server's handshake first to see whether it offers TLS. It needs our own protocol code and a connection that is thrown away every time.
3. **Roots in preferred and required.** `mysql_async` builds rustls's certificate verifier for every TLS connection, even when it then accepts any certificate. The verifier refuses an empty root store.
   - The operating system's roots (chosen). They are read once anyway, the bundled list stays off as ADR-0004 point 3 says, and they are never consulted in these modes.
   - The bundled list as a placeholder. It would never be consulted either, but it would be used.
4. **The character set.** `mysql_async` asks for `utf8mb4_general_ci` in the handshake.
   - The handshake alone. A server's `init_connect`, which runs at each sign-in of an account without admin rights, can then change the character set, and the test showed it does (`SET NAMES latin1` won).
   - `SET NAMES utf8mb4` after every connection and every reset (chosen, `mysql_async`'s `setup`). The connection then also uses the server's own default collation for utf8mb4: `utf8mb4_0900_ai_ci` on MySQL 8, and the configured default on MariaDB.
5. **Settings that do not fit together.**
   - Ignore what a mode does not use, as the MySQL command-line client does.
   - Refuse them before connecting (chosen): a CA file in a mode that does not verify, a CA file or client certificate with TLS disabled, a client certificate without its key, a key without its certificate. A setting that is silently ignored can look like protection that is not there.
6. **How the tests see what a connection does.**
   - From the server side only. `performance_schema` shows another connection's TLS and character sets on MySQL but is off by default on MariaDB.
   - `MySqlSession::details()`, public on the driver's own session type (chosen): the connection id, the TLS version and cipher from `SHOW SESSION STATUS`, and the character sets. The UI's connection test (T2.5) and status bar can use it too. The tests also prove TLS from the server's side: an account with `REQUIRE SSL` signs in only over TLS, and one with `REQUIRE X509` only with the client certificate.
7. **An interrupted command.**
   - Trust `mysql_async`, which since the pinned commit refuses commands on such a connection (the mutation check below shows it reports `ConnectionLost`).
   - A flag in the session (chosen): set while a command runs. If it is still set when the next call begins, the command's future was dropped. The session then closes the connection, and every later call returns `SessionClosed`. It does not depend on the library's behavior, and the error says what happened.
8. **Test certificates.**
   - The images' own certificates. MySQL's has no subject alternative name, MariaDB 10.11 has none, and there is no client certificate.
   - Certificates made with `openssl` inside a container. That ties the tests to the image's tools.
   - `rcgen` in the test harness (chosen): pure Rust, `ring` only, a new CA and certificates for each run.

## Decision

1. **`mysql_async` is pinned to the upstream commit** `f5fe460cc6cc29538077ca94261935ee077d069a`:
   - with default features off and `default-rustls-ring`;
   - `deny.toml` allows the git source `https://github.com/blackbeam/mysql_async` only;
   - KNOWN_ISSUES.md KI-21 tracks the return to a crates.io release that has both fixes. The return needs this task's integration tests to pass again.
2. **ADR-0004's `deny.toml` and `NOTICE` entries come with it.**
   - `deny.toml`: the `CDLA-Permissive-2.0` exception for `webpki-roots`, and a ban on `webpki-roots` with `wrappers = ["mysql_async"]` (ADR-0006 point 4).
   - `NOTICE`: `webpki-roots` with the full text of its license, which asks for the text to go with the data.
3. **`crates/driver-mysql` (`noila-driver-mysql`)** depends only on the core, `mysql_async`, `rustls` (`ring`, `std`), `rustls-native-certs`, `tokio` and `tracing`.
   - `MySqlDriver` implements `DbDriver`.
   - `MySqlDriver::open` returns `MySqlSession`, its own session type, which `connect` boxes.
   - `MySqlDialect` quotes identifiers with backticks.
4. **Connecting.**
   - Within `connect_timeout`, the driver connects to `dial`, sets up TLS, signs in, runs `SET NAMES utf8mb4`, and reads `VERSION()` and the session time zone. A connection that takes longer is `Unreachable`.
   - `mysql_async`'s `prefer_socket` is off: behind an SSH tunnel, `127.0.0.1` is the tunnel, not the server.
   - The flavor comes from `VERSION()`: MariaDB says so in its version text, and an older MariaDB's `5.5.5-` prefix is removed.
5. **TLS by mode.**

   | Mode | Server certificate | Trusted roots |
   |---|---|---|
   | Disabled | no TLS | none |
   | Preferred | TLS if the server offers it; any certificate | the operating system's, never consulted |
   | Required | TLS or no connection; any certificate | the operating system's, never consulted |
   | Verify-CA | must chain to a trusted root; any name | the operating system's and the CA file |
   | Verify-identity | as verify-CA, and must name `server_host` | the operating system's and the CA file |

   - `server_host` is the name sent in SNI and checked in verify-identity, in every mode, so the dialed endpoint can be a tunnel.
   - The bundled root list is off in every mode. Without any root (an empty store and no CA file), TLS fails before connecting. This also keeps MariaDB's zero-config check out, because it applies only without roots.
   - The CA file and the client certificate are read and checked before connecting:
     - every certificate in the CA file must be usable as a root;
     - the client key must be a PEM key of a supported type that belongs to the certificate.

     Messages name the file but never quote it: a PEM error can quote a line, and the key is a secret.
   - The operating system's roots are read once per process on a blocking thread. Each is checked with `RootCertStore::add`, and only counts are logged.
6. **Errors** (ADR-0017 codes).
   - A rustls error anywhere in the error's chain is `Tls`. An unknown issuer in a verifying mode adds advice: add the CA file, or check that it is the right one.
   - A server without TLS, in a mode that needs it, is `Tls` with "the server does not support TLS".
   - Server errors 1045 and 1698 are `Authentication`; this includes an account requirement that is not met, such as `REQUIRE SSL`. Other server errors are `Server`, with the error number as the code and the SQLSTATE.
   - A network error while connecting is `Unreachable`, and on an open session `ConnectionLost`, which ends the session.
7. **Sessions.**
   - An interrupted command closes the session for good (option 7).
   - `server_info` reads the server each time, because the session's time zone can change.
   - `details()` reads the connection id, TLS and character sets.
   - The other operations return `NotSupportedYet` until their tasks, and so does the cancel handle until T4.4.
   - `Debug` of a session shows only its id and state, never `mysql_async`'s options.
8. **The test harness** (ADR-0018, update below):
   - `TestServer::start_with(image, ServerTls)` starts a server with the image's TLS setup, without TLS, or with `TestCertificates`;
   - `TestCertificates` makes a CA, a server certificate that names only `noila-server.test`, a client certificate, and a second CA;
   - `random_password()` gives passwords for test accounts.

## Consequences

- ADR-0004 point 4 is done: verify-CA works against all four servers.
- ADR-0006 points 3 and 4 are done.
- ADR-0001 gains the pinned versions, and ADR-0002 an update. ARCHITECTURE.md lists this ADR.
- `mysql_async` keeps its options, including the password and the client key, in each open connection until the session ends, and does not wipe them from memory. The driver itself keeps no copy. R6 is about storage, logs and messages, not process memory; a later task can revisit this if the threat model needs it.
- The app does not use the driver yet, so the release binary does not change. `webpki-roots` and the new crates reach `noila.exe` with the first task that connects from the app (T2.5). The runtime-dependency gate and the binary size are measured then.
- `pnpm check:int` runs four more tests, about 18 s locally, with two containers per server, one after the other. The required CI job `check:int (ubuntu-22.04)` (ADR-0013) runs them for every pull request.
- Until KI-21 is closed, a new `mysql_async` release does not reach Noila by itself. Changing the pinned commit is a deliberate change with a new run of the integration tests.

## What was verified, and what was not

Verified on 2026-12-12, on the maintainer's Windows 11 machine with Docker Desktop:
- `int_connect`: 4 tests, one per server (MySQL 8.0.46 and 8.4.13, MariaDB 10.11.20 and 11.8.10), passed in about 17 s. No container was left. For each server:
  - **disabled:** no TLS; `utf8mb4` for client, connection and results; flavor, version and time zone;
  - **preferred and required:** TLS 1.3 or 1.2 with a certificate that does not name `127.0.0.1`; the `REQUIRE SSL` account signs in, and is refused with TLS disabled;
  - **verify-CA:** refused without the CA file, with the advice to add it, and with the other CA's file; accepted with the right CA file for `127.0.0.1` and for a wrong name;
  - **verify-identity:** accepted for `noila-server.test`; refused for `127.0.0.1` and a wrong name ("not valid for name");
  - **client certificate:** the `REQUIRE X509` account signs in with the client certificate in each TLS mode, and is refused without it;
  - **errors:** a wrong password gives `Authentication` 1045, with neither password in the message; an unknown database gives `Server` 1049;
  - **character set:** `utf8mb4` even after `SET GLOBAL init_connect = 'SET NAMES latin1'`;
  - **interrupted command:** a command polled once and dropped closes the session (`SessionClosed`);
  - **the `DbDriver` trait:** works through a trait object; `NotSupportedYet` for later operations;
  - **a server without TLS:** preferred connects without TLS; required, verify-CA and verify-identity are refused.
- Mutation checks, each reverted afterwards (`cmp`), run against MySQL 8.4 and MariaDB 11.8:
  1. checking the name in verify-CA: "certificate not valid for name", the failure of 0.37.1;
  2. accepting any certificate in the verifying modes: "expected a TLS error";
  3. without `SET NAMES`: `latin1` after `init_connect`;
  4. without the interrupted-command flag: `ConnectionLost` instead of `SessionClosed`;
  5. without the preferred fallback: "the server does not support TLS".
- `int_harness` (ADR-0018) still passes with the new client options.
- 13 unit tests in the driver crate:
  - quoting;
  - the setting checks;
  - version parsing;
  - roots that rustls refuses;
  - CA files and client keys, with no key content in messages;
  - error mapping, including the unknown-issuer advice;
  - a closed port, with the password not in the message;
  - a listener that never answers, which times out after 300 ms;
  - invalid settings refused before any network I/O.
- `cargo deny` passes; `cargo tree -p noila` contains neither `mysql_async` nor `rcgen`.

Verified on Linux in CI run 48969788128 on pull request #22 (2026-12-12), GitHub's `ubuntu-22.04` runner, image 20261207.385.1, with Docker Engine: the job `check:int (ubuntu-22.04)` passed in 2 minutes 16 seconds. `int_connect` passed (4 tests, 42.5 s) and `int_harness` too (5 tests, 27.0 s); PASS docker, PASS integration tests, PASS leftover containers. The operating system's store gave usable roots there: without any root, preferred and required would have failed before connecting. The other checks of the run passed too, including the release dry runs on Windows, Linux and macOS.

Not verified:
- macOS, and Linux distributions other than the CI runner's Ubuntu 22.04.
- A server with a certificate from a public CA, trusted through the operating system's roots. R3 allows test containers only, and the test CA is not in the system store.
- Windows fetching a missing root during a MySQL handshake. ADR-0006 expects it not to happen, because `rustls-native-certs` only reads the store.
- RSA client keys (the tests use ECDSA P-256), encrypted private keys, and certificate chains with intermediates.
- TLS 1.2 specifically, and old servers that offer only it. The tests accept TLS 1.2 or 1.3; the connection details printed by failing mutation runs showed TLS 1.3.
- An empty operating-system store, and `mysql_async`'s zero-config check (out by design, untested).
- `require_secure_transport` with a mode that does not use TLS. Server error 3159 stays a `Server` error.
- SSH tunnels (§7.9), connection pools, compression, and long sessions.
