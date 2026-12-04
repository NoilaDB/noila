//! Spike T1.6a (MASTER.md §13): `mysql_async` vs `sqlx` for dynamic result sets, multiple result sets
//! and cancellation. Throwaway code on a spike branch; only ADR-0004 is merged.
//!
//! Run against test containers labeled `noila-test`:
//! `SPIKE_PASSWORD=… SPIKE_TARGETS=mysql8=127.0.0.1:1111,mariadb11=127.0.0.1:2222 cargo run --release`
//! Optional: `SPIKE_MYSQL_CA=<ca.pem of the mysql8 container>` for the verify-CA check.

use std::error::Error;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use mysql_async::prelude::*;
use sqlx::mysql::{MySqlConnectOptions, MySqlConnection, MySqlRow, MySqlSslMode};
use sqlx::{AssertSqlSafe, Column, ConnectOptions, Either, Row, TypeInfo, ValueRef};

type Res<T> = Result<T, Box<dyn Error + Send + Sync>>;

const SETUP: &[&str] = &[
    "DROP DATABASE IF EXISTS spike",
    "CREATE DATABASE spike CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci",
    "CREATE TABLE spike.types (
        id INT PRIMARY KEY, c_tinyint1 TINYINT(1), c_bigint BIGINT, c_ubigint BIGINT UNSIGNED,
        c_decimal DECIMAL(65,30), c_float FLOAT, c_double DOUBLE, c_bit BIT(10), c_date DATE,
        c_datetime DATETIME(6), c_timestamp TIMESTAMP(3) NULL, c_time TIME(2), c_year YEAR, c_char CHAR(5),
        c_varchar VARCHAR(100), c_text TEXT, c_binary VARBINARY(16), c_blob BLOB, c_json JSON,
        c_enum ENUM('a','b'), c_set SET('x','y','z'), c_geom GEOMETRY)",
    "SET SESSION sql_mode = ''",
    "INSERT INTO spike.types VALUES
        (1, 1, -9223372036854775808, 18446744073709551615,
         '12345678901234567890123456789012345.123456789012345678901234567890', 3.14, 2.718281828459045,
         b'1010101010', '2024-02-29', '2024-02-29 13:14:15.123456', '2024-02-29 13:14:15.123', '-838:59:59.00',
         2024, 'ab', 'Salom oʻzbek — Привет 🙂', 'text', 0x00FF10, 0xDEADBEEF, '{\"a\": [1, 2.50, \"x\"]}', 'b',
         'x,z', ST_GeomFromText('POINT(1 2)')),
        (2, 0, 0, 0, 0, 0, 0, b'0', '0000-00-00', '0000-00-00 00:00:00', '0000-00-00 00:00:00', '00:00:00', 0,
         '', '', '', '', '', NULL, '', '', NULL),
        (3, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
         NULL, NULL, NULL, NULL)",
    "CREATE TABLE spike.digits (d INT NOT NULL)",
    "INSERT INTO spike.digits VALUES (0),(1),(2),(3),(4),(5),(6),(7),(8),(9)",
    "CREATE TABLE spike.big (id INT PRIMARY KEY, n BIGINT NOT NULL, s VARCHAR(40) NOT NULL)",
    "INSERT INTO spike.big
        SELECT a.d + 10*b.d + 100*c.d + 1000*e.d + 10000*f.d + 100000*g.d,
               (a.d + 10*b.d + 100*c.d + 1000*e.d + 10000*f.d + 100000*g.d) * 7,
               CONCAT('row-', g.d, f.d, e.d, c.d, b.d, a.d)
        FROM spike.digits a, spike.digits b, spike.digits c, spike.digits e, spike.digits f, spike.digits g",
    "CREATE PROCEDURE spike.two_sets() BEGIN
        SELECT 1 AS first_a, 'one' AS first_b;
        SELECT id, c_varchar FROM spike.types ORDER BY id;
        UPDATE spike.types SET c_year = c_year WHERE id = 1;
     END",
];

const TYPES_QUERY: &str = "SELECT * FROM spike.types ORDER BY id";
const EMPTY_QUERY: &str = "SELECT * FROM spike.types WHERE 1 = 0";
const MULTI_QUERY: &str =
    "SELECT 1 AS a; UPDATE spike.types SET c_year = c_year WHERE id = 1; SELECT 'x' AS b, 2 AS c";
const MULTI_ERROR_QUERY: &str = "SELECT 1 AS a; SELECT * FROM spike.missing; SELECT 3 AS c";
const CALL_QUERY: &str = "CALL spike.two_sets()";
const BIG_QUERY: &str = "SELECT id, n, s FROM spike.big";
const HEAVY_QUERY: &str = "SELECT COUNT(*) FROM spike.big a JOIN spike.big b ON a.n + b.n < 0";
const SESSION_QUERY: &str =
    "SELECT @@session.time_zone, @@session.sql_mode, @@session.character_set_results, VERSION()";

struct Target {
    label: String,
    host: String,
    port: u16,
}

fn targets() -> Res<Vec<Target>> {
    let raw = std::env::var("SPIKE_TARGETS")?;
    raw.split(',')
        .map(|item| {
            let (label, address) = item.split_once('=').ok_or("SPIKE_TARGETS: label=host:port")?;
            let (host, port) = address.rsplit_once(':').ok_or("SPIKE_TARGETS: host:port")?;
            Ok(Target { label: label.to_owned(), host: host.to_owned(), port: port.parse()? })
        })
        .collect()
}

fn password() -> Res<String> {
    Ok(std::env::var("SPIKE_PASSWORD")?)
}

fn memory_mb() -> f64 {
    memory_stats::memory_stats().map_or(0.0, |m| m.physical_mem as f64 / 1_048_576.0)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::from("0x"), |mut s, b| {
        let _ = write!(s, "{b:02X}");
        s
    })
}

// ---------------------------------------------------------------------------------------------------------
// mysql_async
// ---------------------------------------------------------------------------------------------------------

fn ma_opts(t: &Target, pw: &str, ssl: Option<mysql_async::SslOpts>) -> mysql_async::Opts {
    mysql_async::OptsBuilder::default()
        .ip_or_hostname(t.host.clone())
        .tcp_port(t.port)
        .user(Some("root"))
        .pass(Some(pw))
        .ssl_opts(ssl)
        .into()
}

fn ma_column(c: &mysql_async::Column) -> String {
    format!(
        "{} {:?} flags={:?} charset={} decimals={} length={}",
        c.name_str(),
        c.column_type(),
        c.flags(),
        c.character_set(),
        c.decimals(),
        c.column_length()
    )
}

fn ma_is_bytes_type(c: &mysql_async::Column) -> bool {
    use mysql_async::consts::ColumnType::*;
    c.character_set() == 63
        && matches!(
            c.column_type(),
            MYSQL_TYPE_STRING
                | MYSQL_TYPE_VAR_STRING
                | MYSQL_TYPE_VARCHAR
                | MYSQL_TYPE_BLOB
                | MYSQL_TYPE_TINY_BLOB
                | MYSQL_TYPE_MEDIUM_BLOB
                | MYSQL_TYPE_LONG_BLOB
                | MYSQL_TYPE_BIT
                | MYSQL_TYPE_GEOMETRY
        )
}

fn ma_value(v: &mysql_async::Value, c: &mysql_async::Column) -> String {
    use mysql_async::Value;
    match v {
        Value::NULL => "NULL".into(),
        Value::Bytes(b) if ma_is_bytes_type(c) => hex(b),
        Value::Bytes(b) => match std::str::from_utf8(b) {
            Ok(s) => format!("{s:?}"),
            Err(_) => format!("(not UTF-8) {}", hex(b)),
        },
        Value::Int(i) => format!("Int({i})"),
        Value::UInt(u) => format!("UInt({u})"),
        Value::Float(f) => format!("Float({f})"),
        Value::Double(d) => format!("Double({d})"),
        Value::Date(y, mo, d, h, mi, s, us) => format!("Date({y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}.{us:06})"),
        Value::Time(neg, d, h, m, s, us) => format!("Time(neg={neg} {d}d {h:02}:{m:02}:{s:02}.{us:06})"),
    }
}

fn ma_row(row: &mysql_async::Row) -> String {
    let columns = row.columns_ref();
    (0..row.len())
        .map(|i| {
            let v = row.as_ref(i).map_or("(taken)".into(), |v| ma_value(v, &columns[i]));
            format!("{}={v}", columns[i].name_str())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Runs `sql` through the text protocol and reports every result set: its columns, rows and status.
async fn ma_text(conn: &mut mysql_async::Conn, sql: &str, out: &mut String) {
    let mut result = match conn.query_iter(sql).await {
        Ok(result) => result,
        Err(e) => {
            let _ = writeln!(out, "    error before the first result set: {e:?}");
            return;
        }
    };
    let mut set = 0;
    loop {
        set += 1;
        let columns: Vec<String> = result.columns_ref().iter().map(ma_column).collect();
        let mut rows = Vec::new();
        let read = result.for_each(|row| rows.push(ma_row(&row))).await;
        let _ = writeln!(out, "    set {set}: {} column(s), {} row(s)", columns.len(), rows.len());
        for c in &columns {
            let _ = writeln!(out, "      column {c}");
        }
        for r in &rows {
            let _ = writeln!(out, "      row {r}");
        }
        if let Err(e) = read {
            let _ = writeln!(out, "      error: {e:?}");
            break;
        }
        let _ = writeln!(
            out,
            "      status: affected_rows={} last_insert_id={:?} warnings={} info={:?}",
            result.affected_rows(),
            result.last_insert_id(),
            result.warnings(),
            result.info()
        );
        if result.is_empty() {
            break;
        }
    }
}

async fn ma_suite(t: &Target, pw: &str, out: &mut String) -> Res<()> {
    let _ = writeln!(out, "\n## mysql_async 0.37.1 on {}", t.label);
    let mut conn = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    let _ = writeln!(out, "  server_version() = {:?}, connection id() = {}", conn.server_version(), conn.id());

    let _ = writeln!(out, "  session after connect (driver defaults):");
    ma_text(&mut conn, SESSION_QUERY, out).await;

    for (title, sql) in [
        ("dynamic result set, text protocol", TYPES_QUERY),
        ("empty result set: are the columns known?", EMPTY_QUERY),
        ("multiple statements", MULTI_QUERY),
        ("multiple statements with an error in the middle", MULTI_ERROR_QUERY),
        ("procedure with several result sets", CALL_QUERY),
    ] {
        let _ = writeln!(out, "  {title}: {sql}");
        ma_text(&mut conn, sql, out).await;
    }

    let _ = writeln!(out, "  binary protocol (prepared statement), row 1:");
    match conn.exec_first::<mysql_async::Row, _, _>("SELECT * FROM spike.types WHERE id = ?", (1,)).await {
        Ok(Some(row)) => {
            for (i, c) in row.columns_ref().iter().enumerate() {
                let v = row.as_ref(i).map_or("(taken)".into(), |v| ma_value(v, c));
                let _ = writeln!(out, "      {} {:?} = {v}", c.name_str(), c.column_type());
            }
        }
        Ok(None) => {
            let _ = writeln!(out, "      no row");
        }
        Err(e) => {
            let _ = writeln!(out, "      error: {e:?}");
        }
    }

    // Streaming 1,000,000 rows row by row.
    let before = memory_mb();
    let mut peak = before;
    let started = Instant::now();
    let mut count = 0u64;
    let mut bytes = 0u64;
    let mut result = conn.query_iter(BIG_QUERY).await?;
    result
        .for_each(|row| {
            count += 1;
            for v in row.unwrap() {
                if let mysql_async::Value::Bytes(b) = v {
                    bytes += b.len() as u64;
                }
            }
            if count % 50_000 == 0 {
                peak = peak.max(memory_mb());
            }
        })
        .await?;
    drop(result);
    let _ = writeln!(
        out,
        "  streaming {BIG_QUERY}: {count} rows, {bytes} value bytes, {:.2} s, memory {before:.1} MB -> peak {peak:.1} MB",
        started.elapsed().as_secs_f64()
    );

    // Cancellation with KILL QUERY from a side connection.
    for sql in ["SELECT SLEEP(60)", HEAVY_QUERY] {
        let mut a = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
        let id = a.id();
        let task = tokio::spawn(async move {
            let started = Instant::now();
            let r = a.query_first::<mysql_async::Row, _>(sql).await;
            let text = match r {
                Ok(Some(row)) => format!("row {}", ma_row(&row)),
                Ok(None) => "no row".into(),
                Err(e) => format!("error {e:?}"),
            };
            (a, started.elapsed(), text)
        });
        tokio::time::sleep(Duration::from_secs(1)).await;
        let mut side = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
        let killed_at = Instant::now();
        side.query_drop(format!("KILL QUERY {id}")).await?;
        let (mut a, elapsed, text) = task.await?;
        let after_kill = killed_at.elapsed();
        let next = a.query_first::<i64, _>("SELECT 1").await;
        let _ = writeln!(
            out,
            "  cancel {sql:?} with KILL QUERY {id}: returned {elapsed:.2?} after start, {after_kill:.2?} after the kill; result: {text}; next SELECT 1 on the same connection: {next:?}"
        );
        side.disconnect().await?;
        a.disconnect().await?;
    }

    // Cancellation by dropping the future (a timeout), then reusing the connection.
    let mut a = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    let timed_out = tokio::time::timeout(Duration::from_secs(1), a.query_drop("SELECT SLEEP(5)")).await;
    let started = Instant::now();
    let next = a.query_first::<i64, _>("SELECT 1").await;
    let _ = writeln!(
        out,
        "  drop the future of SELECT SLEEP(5) after 1 s (timed out: {}); next SELECT 1 took {:.2?}: {next:?}",
        timed_out.is_err(),
        started.elapsed()
    );
    drop(a);

    // Plain connection after the server's password cache is flushed (caching_sha2_password full auth).
    conn.query_drop("FLUSH PRIVILEGES").await?;
    let plain = mysql_async::Conn::new(ma_opts(t, pw, None)).await;
    let _ = writeln!(out, "  plain connection after FLUSH PRIVILEGES: {}", plain.as_ref().map_or_else(|e| format!("error {e:?}"), |_| "ok".into()));
    if let Ok(c) = plain {
        c.disconnect().await?;
    }

    // TLS.
    let ssl = mysql_async::SslOpts::default().with_danger_accept_invalid_certs(true);
    match mysql_async::Conn::new(ma_opts(t, pw, Some(ssl))).await {
        Ok(mut c) => {
            let _ = writeln!(out, "  TLS (accept any certificate):");
            ma_text(&mut c, "SHOW SESSION STATUS WHERE Variable_name IN ('Ssl_version', 'Ssl_cipher')", out).await;
            c.disconnect().await?;
        }
        Err(e) => {
            let _ = writeln!(out, "  TLS (accept any certificate): error {e:?}");
        }
    }
    if let (Ok(ca), true) = (std::env::var("SPIKE_MYSQL_CA"), t.label.starts_with("mysql")) {
        let ssl = mysql_async::SslOpts::default()
            .with_root_certs(vec![std::path::PathBuf::from(ca).into()])
            .with_disable_built_in_roots(true)
            .with_danger_skip_domain_validation(true);
        let r = mysql_async::Conn::new(ma_opts(t, pw, Some(ssl))).await;
        let _ = writeln!(out, "  TLS verify-CA with the server's CA file (no domain check): {}", r.as_ref().map_or_else(|e| format!("error {e:?}"), |_| "ok".into()));
        if let Ok(c) = r {
            c.disconnect().await?;
        }
    }

    conn.disconnect().await?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// sqlx
// ---------------------------------------------------------------------------------------------------------

fn sx_opts(t: &Target, pw: &str, ssl: MySqlSslMode) -> MySqlConnectOptions {
    MySqlConnectOptions::new()
        .host(&t.host)
        .port(t.port)
        .username("root")
        .password(pw)
        .ssl_mode(ssl)
}

fn sx_is_bytes_type(name: &str) -> bool {
    matches!(name, "BINARY" | "VARBINARY" | "BLOB" | "TINYBLOB" | "MEDIUMBLOB" | "LONGBLOB" | "BIT" | "GEOMETRY")
}

fn sx_value(row: &MySqlRow, i: usize) -> String {
    let raw = match row.try_get_raw(i) {
        Ok(raw) => raw,
        Err(e) => return format!("error {e}"),
    };
    if raw.is_null() {
        return "NULL".into();
    }
    let name = raw.type_info().name().to_owned();
    match row.try_get_unchecked::<&[u8], _>(i) {
        Ok(b) if sx_is_bytes_type(&name) => hex(b),
        Ok(b) => match std::str::from_utf8(b) {
            Ok(s) => format!("{s:?}"),
            Err(_) => format!("(not UTF-8) {}", hex(b)),
        },
        Err(e) => format!("error {e}"),
    }
}

fn sx_row(row: &MySqlRow) -> String {
    row.columns()
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{}={}", c.name(), sx_value(row, i)))
        .collect::<Vec<_>>()
        .join(", ")
}

async fn sx_text(conn: &mut MySqlConnection, sql: &str, out: &mut String) {
    let mut stream = sqlx::raw_sql(AssertSqlSafe(sql.to_owned())).fetch_many(&mut *conn);
    let mut set = 1;
    let mut columns_printed = false;
    let mut rows = 0;
    loop {
        match stream.try_next().await {
            Ok(Some(Either::Right(row))) => {
                if !columns_printed {
                    for c in row.columns() {
                        let _ = writeln!(out, "      column {} {}", c.name(), c.type_info().name());
                    }
                    columns_printed = true;
                }
                rows += 1;
                let _ = writeln!(out, "      row {}", sx_row(&row));
            }
            Ok(Some(Either::Left(done))) => {
                let _ = writeln!(
                    out,
                    "    set {set} ended: {rows} row(s){}; rows_affected={} last_insert_id={}",
                    if columns_printed { "" } else { ", no column information" },
                    done.rows_affected(),
                    done.last_insert_id()
                );
                set += 1;
                rows = 0;
                columns_printed = false;
            }
            Ok(None) => break,
            Err(e) => {
                let _ = writeln!(out, "      error: {e:?}");
                break;
            }
        }
    }
}

async fn sx_suite(t: &Target, pw: &str, out: &mut String) -> Res<()> {
    let _ = writeln!(out, "\n## sqlx 0.9.1 on {}", t.label);
    let mut conn = sx_opts(t, pw, MySqlSslMode::Disabled).connect().await;
    if let Err(e) = &conn {
        let _ = writeln!(out, "  plain connection (ssl_mode Disabled): error {e:?}; continuing with ssl_mode Preferred");
        conn = sx_opts(t, pw, MySqlSslMode::Preferred).connect().await;
    }
    let mut conn = conn?;

    let _ = writeln!(out, "  session after connect (driver defaults):");
    sx_text(&mut conn, SESSION_QUERY, out).await;

    for (title, sql) in [
        ("dynamic result set, text protocol (raw_sql)", TYPES_QUERY),
        ("empty result set: are the columns known?", EMPTY_QUERY),
        ("multiple statements", MULTI_QUERY),
        ("multiple statements with an error in the middle", MULTI_ERROR_QUERY),
        ("procedure with several result sets", CALL_QUERY),
    ] {
        let _ = writeln!(out, "  {title}: {sql}");
        sx_text(&mut conn, sql, out).await;
    }

    let _ = writeln!(out, "  binary protocol (query with bind), row 1, raw value bytes:");
    match sqlx::query("SELECT * FROM spike.types WHERE id = ?").bind(1).fetch_one(&mut conn).await {
        Ok(row) => {
            for (i, c) in row.columns().iter().enumerate() {
                let raw = row.try_get_unchecked::<&[u8], _>(i).map_or_else(|e| format!("error {e}"), hex);
                let _ = writeln!(out, "      {} {} = {raw}", c.name(), c.type_info().name());
            }
        }
        Err(e) => {
            let _ = writeln!(out, "      error: {e:?}");
        }
    }

    // Streaming 1,000,000 rows row by row.
    let before = memory_mb();
    let mut peak = before;
    let started = Instant::now();
    let mut count = 0u64;
    let mut bytes = 0u64;
    {
        let mut stream = sqlx::raw_sql(BIG_QUERY).fetch(&mut conn);
        while let Some(row) = stream.try_next().await? {
            count += 1;
            for i in 0..row.len() {
                if let Ok(b) = row.try_get_unchecked::<&[u8], _>(i) {
                    bytes += b.len() as u64;
                }
            }
            if count % 50_000 == 0 {
                peak = peak.max(memory_mb());
            }
        }
    }
    let _ = writeln!(
        out,
        "  streaming {BIG_QUERY}: {count} rows, {bytes} value bytes, {:.2} s, memory {before:.1} MB -> peak {peak:.1} MB",
        started.elapsed().as_secs_f64()
    );

    // Cancellation with KILL QUERY from a side connection. sqlx does not expose the connection id.
    for sql in ["SELECT SLEEP(60)", HEAVY_QUERY] {
        let mut a = sx_opts(t, pw, MySqlSslMode::Preferred).connect().await?;
        let id: u64 = sqlx::query_scalar("SELECT CONNECTION_ID()").fetch_one(&mut a).await?;
        let task = tokio::spawn(async move {
            let started = Instant::now();
            let r = sqlx::raw_sql(AssertSqlSafe(sql)).fetch_all(&mut a).await;
            let text = match r {
                Ok(rows) => rows.first().map_or("no row".into(), |row| format!("row {}", sx_row(row))),
                Err(e) => format!("error {e:?}"),
            };
            (a, started.elapsed(), text)
        });
        tokio::time::sleep(Duration::from_secs(1)).await;
        let mut side = sx_opts(t, pw, MySqlSslMode::Preferred).connect().await?;
        let killed_at = Instant::now();
        sqlx::raw_sql(AssertSqlSafe(format!("KILL QUERY {id}"))).execute(&mut side).await?;
        let (mut a, elapsed, text) = task.await?;
        let after_kill = killed_at.elapsed();
        let next: Result<i64, _> = sqlx::query_scalar("SELECT 1").fetch_one(&mut a).await;
        let _ = writeln!(
            out,
            "  cancel {sql:?} with KILL QUERY {id}: returned {elapsed:.2?} after start, {after_kill:.2?} after the kill; result: {text}; next SELECT 1 on the same connection: {next:?}"
        );
    }

    // Cancellation by dropping the future (a timeout), then reusing the connection.
    let mut a = sx_opts(t, pw, MySqlSslMode::Preferred).connect().await?;
    let timed_out =
        tokio::time::timeout(Duration::from_secs(1), sqlx::raw_sql("SELECT SLEEP(5)").execute(&mut a)).await;
    let started = Instant::now();
    let next: Result<i64, _> = sqlx::query_scalar("SELECT 1").fetch_one(&mut a).await;
    let _ = writeln!(
        out,
        "  drop the future of SELECT SLEEP(5) after 1 s (timed out: {}); next SELECT 1 took {:.2?}: {next:?}",
        timed_out.is_err(),
        started.elapsed()
    );

    // Plain connection after the server's password cache is flushed (caching_sha2_password full auth).
    sqlx::raw_sql("FLUSH PRIVILEGES").execute(&mut conn).await?;
    let plain = sx_opts(t, pw, MySqlSslMode::Disabled).connect().await;
    let _ = writeln!(out, "  plain connection after FLUSH PRIVILEGES: {}", plain.as_ref().map_or_else(|e| format!("error {e:?}"), |_| "ok".into()));

    // TLS.
    match sx_opts(t, pw, MySqlSslMode::Required).connect().await {
        Ok(mut c) => {
            let _ = writeln!(out, "  TLS (ssl_mode Required, no certificate check):");
            sx_text(&mut c, "SHOW SESSION STATUS WHERE Variable_name IN ('Ssl_version', 'Ssl_cipher')", out).await;
        }
        Err(e) => {
            let _ = writeln!(out, "  TLS (ssl_mode Required): error {e:?}");
        }
    }
    if let (Ok(ca), true) = (std::env::var("SPIKE_MYSQL_CA"), t.label.starts_with("mysql")) {
        let r = sx_opts(t, pw, MySqlSslMode::VerifyCa).ssl_ca(ca).connect().await;
        let _ = writeln!(out, "  TLS verify-CA with the server's CA file: {}", r.as_ref().map_or_else(|e| format!("error {e:?}"), |_| "ok".into()));
    }
    Ok(())
}

/// Second run: checks that explain surprises of the first run.
async fn followups(t: &Target, pw: &str, out: &mut String) -> Res<()> {
    let _ = writeln!(out, "\n## follow-up checks on {}", t.label);

    // mysql_async: where does the error of the middle statement go?
    let mut c = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    {
        let mut r = c.query_iter(MULTI_ERROR_QUERY).await?;
        let mut sets = 0;
        while !r.is_empty() {
            sets += 1;
            r.for_each(|_| {}).await?;
        }
        let dropped = r.drop_result().await;
        let _ = writeln!(out, "  mysql_async {MULTI_ERROR_QUERY:?}: is_empty() loop saw {sets} set(s) without an error; drop_result() then returned {dropped:?}");
    }
    let probe = c.query_first::<String, _>("SELECT 'probe'").await;
    let _ = writeln!(out, "  mysql_async next query on that connection: {probe:?}");
    c.disconnect().await?;

    let mut c = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    {
        let mut r = c.query_iter(MULTI_ERROR_QUERY).await?;
        while !r.is_empty() {
            r.for_each(|_| {}).await?;
        }
    }
    let probe = c.query_first::<String, _>("SELECT 'probe'").await;
    let _ = writeln!(out, "  mysql_async same query, QueryResult dropped without drop_result(); next query SELECT 'probe' got: {probe:?}");
    c.disconnect().await?;

    // mysql_async: the procedure on a fresh connection.
    let mut c = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    let _ = writeln!(out, "  mysql_async {CALL_QUERY} on a fresh connection:");
    ma_text(&mut c, CALL_QUERY, out).await;
    c.disconnect().await?;

    // mysql_async: results after a dropped query future.
    let mut c = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    let _ = tokio::time::timeout(Duration::from_secs(1), c.query_drop("SELECT SLEEP(5)")).await;
    for n in 1..=3 {
        let got = c.query_first::<i64, _>(format!("SELECT {n}")).await;
        let _ = writeln!(out, "  mysql_async after a dropped SELECT SLEEP(5): SELECT {n} returned {got:?}");
    }
    drop(c);

    // IGNORE_SPACE: a column named like a built-in function.
    let mut c = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    c.query_drop("CREATE TABLE IF NOT EXISTS spike.ign (count INT)").await?;
    let r = c.query_drop("SELECT count FROM spike.ign").await;
    let _ = writeln!(out, "  mysql_async SELECT count FROM spike.ign: {r:?}");
    c.disconnect().await?;
    let mut s = sx_opts(t, pw, MySqlSslMode::Preferred).connect().await?;
    let r = sqlx::raw_sql("SELECT count FROM spike.ign").execute(&mut s).await;
    let _ = writeln!(out, "  sqlx default SELECT count FROM spike.ign: {:?}", r.map(|d| d.rows_affected()));

    // Text in a binary collation: can the driver tell it from binary data?
    let mut c = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    c.query_drop("CREATE TABLE IF NOT EXISTS spike.coll (v VARCHAR(10) COLLATE utf8mb4_bin, b VARBINARY(20))").await?;
    c.query_drop("DELETE FROM spike.coll").await?;
    c.query_drop("INSERT INTO spike.coll VALUES ('Привет', 'Привет')").await?;
    let _ = writeln!(out, "  mysql_async SELECT v, b FROM spike.coll (v is VARCHAR COLLATE utf8mb4_bin, b is VARBINARY):");
    ma_text(&mut c, "SELECT v, b FROM spike.coll", out).await;
    c.disconnect().await?;
    let mut s = sx_opts(t, pw, MySqlSslMode::Preferred).connect().await?;
    let _ = writeln!(out, "  sqlx SELECT v, b FROM spike.coll:");
    sx_text(&mut s, "SELECT v, b FROM spike.coll", out).await;

    // sqlx with its session changes turned off where options exist.
    let opts = sx_opts(t, pw, MySqlSslMode::Preferred)
        .pipes_as_concat(false)
        .no_engine_substitution(false)
        .timezone(None)
        .found_rows(false);
    let mut s = opts.connect().await?;
    let _ = writeln!(out, "  sqlx with pipes_as_concat(false), no_engine_substitution(false), timezone(None), found_rows(false):");
    sx_text(&mut s, SESSION_QUERY, out).await;
    sx_text(&mut s, "UPDATE spike.types SET c_year = c_year WHERE id = 1", out).await;
    let r = sqlx::raw_sql("SELECT count FROM spike.ign").execute(&mut s).await;
    let _ = writeln!(out, "  sqlx SELECT count FROM spike.ign: {:?}", r.map(|d| d.rows_affected()));
    Ok(())
}

async fn setup(t: &Target, pw: &str) -> Res<Duration> {
    let started = Instant::now();
    let mut conn = mysql_async::Conn::new(ma_opts(t, pw, None)).await?;
    for sql in SETUP {
        conn.query_drop(*sql).await?;
    }
    conn.disconnect().await?;
    Ok(started.elapsed())
}

#[tokio::main]
async fn main() -> Res<()> {
    let pw = password()?;
    let mut out = String::from("# Spike T1.6a results\n");
    for t in targets()? {
        let took = setup(&t, &pw).await?;
        let _ = writeln!(out, "\n# {} ({}:{}), setup with 1,000,000 rows took {took:.1?}", t.label, t.host, t.port);
        if let Err(e) = ma_suite(&t, &pw, &mut out).await {
            let _ = writeln!(out, "  mysql_async suite stopped: {e:?}");
        }
        if let Err(e) = sx_suite(&t, &pw, &mut out).await {
            let _ = writeln!(out, "  sqlx suite stopped: {e:?}");
        }
        if let Err(e) = followups(&t, &pw, &mut out).await {
            let _ = writeln!(out, "  follow-up checks stopped: {e:?}");
        }
    }
    print!("{out}");
    Ok(())
}
