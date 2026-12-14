# ADR-0018: Test harness
- Status: accepted
- Date: 2026-12-12

## Context

T2.2 (MASTER.md §13) asks for `crates/test-support` with `testcontainers` fixtures for the server matrix of §11.2, the `noila_fixture` seed, the 1,000,000-row generator, the container label `noila-test`, and `pnpm check:int`. Its acceptance criteria: the suite starts each server, seeds it and tears it down; R3 is enforced in code, so fixtures refuse hosts they did not create.

What the harness must respect:
- R3: tests connect only to containers the harness started; Docker resources are touched only when they carry the `noila-test` label.
- R5: no GPL code in the repository or the app.
- R6: no secrets in code, fixtures or logs.
- ADR-0001 fixes `testcontainers` for Rust tests.
- ADR-0004: the MySQL driver (`mysql_async`) and its `webpki-roots` exception come with the task that adds the driver (T2.3), not before.
- T2.3 and later tasks need the harness for every server version, with TLS, cancellation and large results.

## Options considered

1. **How the harness runs SQL before a driver exists.**
   - The server's own command-line client inside the container, through `docker exec` (chosen). The workspace needs no database client, and the command can only reach the container it is run in.
   - `mysql_async` now. It would bring the driver and its license exception a task early.
2. **How the seed is loaded.**
   - The image's `/docker-entrypoint-initdb.d`, which runs SQL files during the first start. A failure stops the container, and the error is only in its log.
   - `source` with the client once the server is ready (chosen). An error comes back to the test as the client's message.
3. **How the harness knows the server is ready.**
   - A line in the log. The text differs between images, and MySQL's X Plugin line contains `port: 33060`, which also matches `port: 3306`.
   - A TCP login inside the container (chosen). The temporary server that the images run during their first start has no networking, so a TCP login succeeds only when the real server runs.
4. **Where the data lives.** The images declare a volume for `/var/lib/mysql`, so by default Docker creates an anonymous volume, which carries no label. A tmpfs mounted there (chosen) means no volume is created at all, and the server keeps its data in memory.
5. **Which ports are published.** `testcontainers` publishes every exposed port on all addresses by default, including 33060. The harness publishes 3306 only, on `127.0.0.1` only (chosen).
6. **How R3 is enforced.**
   - By types only: connection settings come only from a `TestServer`. Code could still build its own.
   - A check that every connection goes through (chosen, point 7 below).
7. **How the Docker tests are kept out of `pnpm check`.**
   - A cargo feature. Clippy in `pnpm check` would not see the tests unless it enabled the feature.
   - `#[ignore]` on every test, in test targets named `int_*` (chosen). `pnpm check` compiles and lints them and reports them as ignored. `pnpm check:int` selects them with `--test 'int_*' -- --ignored`, which does not reach the app's ignored `ipc::tests::export_bindings`.
8. **Image tags.** Series tags such as `mysql:8.4` follow every patch release, so a run can change without a commit. Exact tags (chosen) change only in a commit.
9. **The `astral-tokio-tar` advisory.** `testcontainers` 0.28.0, the latest release, depends on `astral-tokio-tar`, which RUSTSEC-2026-0440 reports as unmaintained since 2026-11-03 (not as vulnerable). `cargo deny` fails on it (ADR-0009). The maintainer was asked:
   - an ignore entry limited to `testcontainers`, with an expiry date and a known issue, as for `paste` in ADR-0007 (chosen: "Istisno qo'sh (Recommended)");
   - `bollard` directly, without `testcontainers`. That leaves MASTER.md's "`testcontainers` fixtures" and means more code of our own.

## Decision

1. **The crate.** `crates/test-support` (`noila-test-support`) is a development dependency only.
   - It depends on `noila-core` and on `testcontainers` 0.28.0 with default features off. Those features only add TLS for a remote Docker daemon.
   - It also uses `tokio` 1.54.1, `getrandom` 0.4.3 and `thiserror`.
   - Every public item is documented (`#![deny(missing_docs)]`).
2. **The matrix.** `ServerImage::ALL` holds four servers, each pinned to the exact tag of the official Docker Hub image:

   | Server | Image |
   |---|---|
   | MySQL 8.0 | `mysql:8.0.46` |
   | MySQL 8.4 | `mysql:8.4.13` |
   | MariaDB 10.11 | `mariadb:10.11.20` |
   | MariaDB 11.8 | `mariadb:11.8.10` |

   - MariaDB "11.x" of §11.2 is 11.8, the long-term release of that series.
   - A tag changes in `crates/test-support/src/image.rs` and in ADR-0001 together, and `pnpm check:int` must pass with it.
3. **The containers.** Each container:
   - carries the label `noila-test=harness` and the name `noila-test-<server>-<8 random hex digits>`;
   - keeps its data on a tmpfs at `/var/lib/mysql`, so Docker creates no volume;
   - publishes port 3306 on `127.0.0.1` only, on a port Docker picks. Port 33060 is not published.

   **The root password** is 32 random bytes from the operating system, written as hex, and new for every server.
   - It exists in the test process's memory, in the container's environment, and in `/noila/client.cnf` (mode 0600) inside the container.
   - It never reaches the host's disk, a log or an error message.
   - `TestServer::secrets` returns it as a `Secret`.
4. **Start-up.** The harness:
   1. starts the container;
   2. tries a TCP login inside it every 0.5 s, for at most 180 s. If the container stops or time runs out, it returns `HarnessError::NotReady` with the last 30 lines of each log stream;
   3. runs `source` with the seed files;
   4. reads `SELECT VERSION()`.

   An error at any step drops the container, which removes it.
5. **The seed.** `noila_fixture` is defined in `crates/test-support/sql/noila_fixture.sql`. MariaDB-only types are added by `noila_fixture_mariadb.sql`.

   **Tables:**
   - `all_types`: one column of each type that both servers have (48 columns). Row 1 holds typical values, row 2 the limits and empty values, row 3 only NULLs.
   - `texts`: Uzbek Latin, Uzbek Cyrillic, Russian, emoji (with a ZWJ sequence and a flag), an empty string, NULL, and escaped characters.
   - `zero_dates`: zero and partly zero dates.
   - `no_primary_key`: no index at all, with two identical rows.
   - `mariadb_types`: INET6 and UUID. INET4 and VECTOR are added through executable comments, so they appear only on MariaDB 11.8.

   **Zero dates:** they are inserted with an empty session SQL mode. The server's global SQL mode stays strict, as on a real server with old data.
6. **The generator.** `TestServer::generate_rows(n)` replaces `noila_fixture.big_rows` with `n` rows, where `n` is from 1 to 10,000,000. `id` runs from 1 to `n`.
   - The other columns are `n`, `label`, `amount`, `created_at`, and `note`, which is NULL in every tenth row.
   - The server makes the rows itself, in one `INSERT … SELECT` over joined digit tables. No helper table is left in the fixture.
7. **R3 in code.** `ensure_harness_endpoint` refuses, in this order:
   1. a host other than `127.0.0.1`, including `localhost` and IPv6 (`Refusal::NotLoopback`);
   2. a port that no running `TestServer` of this process publishes (`Refusal::NotCreatedHere`). The registry holds weak references and forgets a server when it is stopped or dropped;
   3. a port that does not reach that server's container (`Refusal::NotThisContainer`).

   **The third check is a proof, not a lookup:**
   - The harness opens a TCP connection to the port and reads the server's handshake, which names the connection id. It never answers the handshake, so it never logs in.
   - It then asks the server inside the container, through `docker exec`, whether a connection with that id is waiting to log in.
   - If the port leads anywhere else, that connection is not in the container's process list.

   `TestServer::connection_config` runs the whole check every time. Nothing reads a host, a port or a password from the environment.
8. **Teardown.** `TestServer::stop` unregisters the endpoint and removes the container; dropping the server does the same through `testcontainers`.
   - `pnpm check:int` fails if a container labeled `noila-test=harness` is left after the run, and prints the `docker rm` command.
   - It never removes containers itself, because a container from an earlier run may still be wanted for diagnosis.
9. **`pnpm check:int`** runs `scripts/check-int.mjs` (steps in `scripts/lib/check-int.mjs`):
   1. it checks that the Docker daemon runs the Linux engine;
   2. it runs `cargo test --workspace --locked --test 'int_*' -- --ignored`;
   3. it checks for left-over containers.

   It prints a PASS or FAIL line per step, like `pnpm check`.
10. **The advisory.** `deny.toml` ignores RUSTSEC-2026-0440 with `allow = ["testcontainers"]` and `expiry = "2027-03-12"`; KNOWN_ISSUES.md KI-19. The entry goes when a `testcontainers` release without `astral-tokio-tar` is adopted.
11. **The images' licenses.** MySQL Community Server and MariaDB Server are GPL-2.0. Docker pulls and runs them as separate programs, only during integration tests. Nothing from them is in the repository, linked into a crate or shipped. R5 concerns code in the repository and the app, so the images do not conflict with it.
12. **CI.** `pnpm check:int` is not part of CI yet; KI-20. GitHub's Windows runners cannot run Linux containers, while its Ubuntu runners can. Adding a job changes CI and possibly the required checks, so it is for the maintainer to decide.

## Consequences

- From T2.3 on, driver tests start servers with `TestServer::start(image)` for each `image` in `ServerImage::ALL`, and connect with `connection_config()` and `secrets()`.
- A later task that extends the fixture changes the SQL files and `crates/test-support/tests/int_harness.rs` together.
- `pnpm check:int` needs Docker with the Linux engine. On a new machine its first run pulls about 680 MB of images (about 2.9 GB on disk).
- `Cargo.lock` gains 51 packages, `noila-test-support` and 50 that come with `testcontainers`. None of them is in the app's tree: `cargo tree -p noila -i` finds no path to `noila-test-support`, `testcontainers` or `astral-tokio-tar`.
- `hyper` moves from 1.13.0 to 1.13.1 in the whole workspace, because `tonic` 0.14.10 (through `bollard`) needs at least 1.13.1. The app uses `hyper` through the updater's `reqwest`. With 1.13.1, `pnpm tauri build --no-bundle` and `node scripts/runtime-deps.mjs` pass. No other version in `Cargo.lock` changes.
- `MockProvider`, which ARCHITECTURE.md also places in this crate, comes with the AI tasks.

## What was verified, and what was not

Verified on 2026-12-12 on the maintainer's machine: Windows 11 with Docker Desktop 29.9.3 and its Linux engine.

**`pnpm check:int`:**
- PASS for `docker`, `integration tests` and `leftover containers`.
- Five tests passed in about 13 s; the whole command took 15 s.

**Each of the four servers:**
- the label, the name, only port 3306 on `127.0.0.1`, and the mounts exactly one tmpfs at `/var/lib/mysql`;
- the version text and flavor;
- its own endpoint passed the check; a port held by another program and the host `localhost` were refused;
- the fixture's tables and values:
  - the limits of `all_types`;
  - the texts, compared byte by byte as hex;
  - the zero dates, while the global SQL mode stayed strict;
  - `no_primary_key` with no index and its duplicate rows;
  - the MariaDB types for each version;
- 1,000,000 generated rows;
- removal: after `stop` the container was gone and its endpoint refused. A dropped server was removed too.

**No leftovers:** no container was left, and no Docker volume was created (the volume list was compared before and after a run).

**Mutation checks.** Each change was made for a moment and then reverted:
- Without the loopback check, two unit tests failed.
- With a wrong connection id in the proof, the four server tests failed with `NotThisContainer`.
- With port 3306 published on `0.0.0.0`, the four server tests failed on "only 3306, only on 127.0.0.1". During that run the containers were published on all addresses for about 15 s, with random passwords.

**The advisory entry:** limited to `bollard` instead of `testcontainers`, or with a past expiry date, `cargo deny check advisories` failed again.

**Unit tests:** 10 in the crate, and 7 Vitest tests for `scripts/lib/check-int.mjs`.

Not verified:
- Linux and macOS hosts, Docker Engine without Docker Desktop, rootless Docker and Podman;
- CI (KI-20);
- a remote Docker daemon (`DOCKER_HOST=tcp://…`). The proof should refuse an endpoint that does not reach the container, but this was not tried;
- start-up on a slower machine: the 180 s limit is a margin, not a measurement;
- settings in `~/.testcontainers.properties`, which `testcontainers` reads and the harness does not check;
- the servers' TLS certificates, which T2.3 uses.

## Update after T2.2 (2026-12-12): CI

Point 12 is settled: the job `check:int (ubuntu-22.04)` of the workflow `CI` runs `pnpm check:int` for every pull request and every push to `main` (ADR-0013, update after T2.2; KI-20 closed). Its first run passed on GitHub's `ubuntu-22.04` runner, with Docker Engine and without Docker Desktop: 5 tests passed, no container was left, and the `pnpm check:int` step took 50 s including the image pulls. Since 2026-12-12 it is a required check of the ruleset `main`, by the maintainer's decision. Still not verified: macOS hosts, rootless Docker and Podman.

## Update in T2.3 (2026-12-12)

The driver's TLS tests need servers with known certificates and servers without TLS (ADR-0019):
- `TestServer::start_with(image, ServerTls)`. `ServerTls` is one of:
  - `ImageDefault`, which `start` keeps;
  - `Off`: `--tls-version=` on MySQL, `--skip-ssl` on MariaDB;
  - `Certificates`: the server gets `--ssl-ca`, `--ssl-cert` and `--ssl-key` from `TestCertificates`, copied into the container.
- `TestCertificates` makes a new CA with `rcgen` (`ring` only) for each run. The CA signs a server certificate for `noila-server.test` only, and a client certificate; a second CA signed neither. The public files go to a temporary directory that is removed on drop. The keys stay in memory and in the container.
- The harness's own client now always runs the same way:
  - MySQL's with `--get-server-public-key`, which a root login without TLS needs;
  - MariaDB's with `--skip-ssl`, because from 11.4 it checks the server's certificate by default and a test CA's certificate fails that check.

  The harness tests still pass with these options.
- `random_password()` gives passwords for the accounts that tests create.

## Update in T2.4 (2026-12-13)

`pnpm check:int` runs every `int_*` target's ignored tests, so it now also runs `crates/secrets/tests/int_os_store.rs` (ADR-0020). Those tests use the operating system's credential store, not Docker: Credential Manager on Windows, the Secret Service on Linux (gnome-keyring in CI, ADR-0013). They write only under service names `dev.noiladb.noila.test-<random>`, remove what they wrote, and check that nothing is left. `scripts/check-int.mjs` is unchanged apart from its comments.

## Update in T2.6a (2026-12-14)

The harness gains a third kind of test server, `TestSshServer`, for the SSH tunnel tests (ADR-0022 point 8). It follows the rules above:
- its container has the label `noila-test=harness` and a `noila-test-` name, and publishes its one port on `127.0.0.1` only;
- `ensure_harness_ssh_endpoint` refuses an address that no running test SSH server of the process publishes, and reads the server's version line, which must end with the container's random mark (point 6 for SSH).

Unlike the database images, its image is built, from `crates/test-support/docker/sshd`, on the first run on a machine. The image has the same label and the name `noila-test-sshd`, with a hash of its files as the tag. `pnpm check:int` runs the new targets `int_tunnel` (in `crates/ssh`) and `int_ssh_server` without a change to `scripts/check-int.mjs`. The leftover check covers the SSH containers through the same label. A built image stays, like the pulled database images, so that later runs start quickly.

## Update in T2.6b (2026-12-14)

The driver is tested through an SSH tunnel (`crates/driver-mysql/tests/int_ssh_tunnel.rs`, ADR-0023). The SSH container reaches the database container at its address on Docker's default bridge network, so no Docker network is created:
- `TestServer::network_endpoint` is that address and the server's port 3306. Tests never connect to it directly.
- `TestSshServer::start_forwarding_to(&[&TestServer])` lets `sshd` forward to those servers too (`PermitOpen`, through the variable `NOILA_SSH_PERMIT_OPEN`). Forwarding to every other target stays refused, so a tunnel through the test server reaches only containers of the harness.
- `TestServer::connection_config_through(local)` is R3 for a tunnel. It refuses a host other than `127.0.0.1`, then runs the process-list check (point 6) through `local`: a connection to the tunnel's local end must show up as waiting to log in, in this database container.

The entrypoint changed, so the image's tag changed, and the first `pnpm check:int` after this change builds it again.


## Update in T2.8 (2026-12-14)

The harness gains `webdriver.rs` for the app's WebDriver smoke test (ADR-0025):
- `TauriDriver` starts the `tauri-driver` that `pnpm webdriver:setup` installed in `target/webdriver`, on free ports of `127.0.0.1`;
- `AppSession` is a minimal W3C WebDriver client over plain HTTP (`reqwest` without default features).

`pnpm check:int` gets a step before the tests, "smoke app": it builds the app for the smoke test into `target/webdriver`. A failed build fails the run, but the other tests still run. The smoke test, `apps/desktop/src-tauri/tests/int_smoke.rs`, takes the MySQL endpoint only from `connection_config` (point 6), so R3 holds for the app as for the driver tests.
