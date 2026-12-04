# Spike T1.6a: `mysql_async` vs `sqlx`

Throwaway code for MASTER.md §13, T1.6a. This branch is never merged; the decision is ADR-0004.

- `src/main.rs`: one program that runs the same checks with `mysql_async` 0.37.1 and `sqlx` 0.9.1: dynamic result sets (text and binary protocol), empty result sets, multiple statements, an error in the middle of a batch, a procedure with several result sets, streaming 1,000,000 rows, cancellation with `KILL QUERY` and by dropping the future, the session settings each driver changes, TLS, and `caching_sha2_password` without TLS.
- `results/run-2026-12-04.txt`: first run. `results/run-2026-12-04-b.txt`: second run with the follow-up checks.
- `deny.toml`: a copy of the repository policy with `all-features = false`, so each driver is checked alone with `cargo deny --no-default-features --features ma|sx|sx-rsa check`.

Servers: MySQL 8.4.10 (`mysql:8`) and MariaDB 11.8.10 (`mariadb:11`), in Docker containers labeled `noila-test`, on 127.0.0.1.

```
SPIKE_PASSWORD=<root password of the test containers>
SPIKE_TARGETS=mysql8=127.0.0.1:<port>,mariadb11=127.0.0.1:<port>
SPIKE_MYSQL_CA=<ca.pem copied from the mysql8 container>
cargo run --release
```
