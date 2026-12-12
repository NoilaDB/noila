//! Integration tests of the harness (T2.2): every server of the matrix starts in a `noila-test` container, holds
//! `noila_fixture`, generates 1,000,000 rows, refuses endpoints it did not create, and is removed.
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use std::net::TcpListener;

use noila_core::{Endpoint, ServerFlavor, ServerVersion};
use noila_test_support::{
    HarnessError, LABEL, Refusal, ServerImage, TestServer, ensure_harness_endpoint,
};
use testcontainers::bollard::Docker;
use testcontainers::bollard::models::{ContainerInspectResponse, PortBinding};
use testcontainers::bollard::query_parameters::InspectContainerOptions;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_starts_with_the_fixture_and_is_removed() {
    lifecycle(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_starts_with_the_fixture_and_is_removed() {
    lifecycle(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_starts_with_the_fixture_and_is_removed() {
    lifecycle(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_starts_with_the_fixture_and_is_removed() {
    lifecycle(ServerImage::MariaDb118).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn a_dropped_server_is_removed_too() {
    let server = TestServer::start(ServerImage::MariaDb118)
        .await
        .expect("the server starts");
    let id = server.container_id().to_owned();
    let endpoint = server.endpoint().clone();
    drop(server);
    assert!(
        inspect(&docker(), &id).await.is_none(),
        "the container is gone"
    );
    assert_eq!(
        refusal(ensure_harness_endpoint(&endpoint).await),
        Some(Refusal::NotCreatedHere)
    );
}

/// Starts `image`, checks the container, the endpoint checks, the fixture and the generator, then stops it.
async fn lifecycle(image: ServerImage) {
    let server = TestServer::start(image)
        .await
        .unwrap_or_else(|error| panic!("{image} did not start: {error}"));
    let docker = docker();
    let id = server.container_id().to_owned();

    check_container(&docker, &server).await;
    check_version(&server);
    check_endpoints(&server).await;
    check_fixture(&server).await;
    check_generator(&server).await;

    let endpoint = server.endpoint().clone();
    server
        .stop()
        .await
        .unwrap_or_else(|error| panic!("{image} did not stop: {error}"));
    assert!(
        inspect(&docker, &id).await.is_none(),
        "{image}: the container is gone"
    );
    assert_eq!(
        refusal(ensure_harness_endpoint(&endpoint).await),
        Some(Refusal::NotCreatedHere),
        "{image}: a stopped server's endpoint is refused"
    );
}

fn docker() -> Docker {
    Docker::connect_with_defaults()
        .unwrap_or_else(|error| panic!("Docker is not reachable: {error}"))
}

async fn inspect(docker: &Docker, id: &str) -> Option<ContainerInspectResponse> {
    docker
        .inspect_container(id, None::<InspectContainerOptions>)
        .await
        .ok()
}

fn refusal(result: Result<(), HarnessError>) -> Option<Refusal> {
    match result {
        Err(HarnessError::Refused { refusal, .. }) => Some(refusal),
        _ => None,
    }
}

/// R3: the label, the name, the port published on 127.0.0.1 only, and no Docker volume.
async fn check_container(docker: &Docker, server: &TestServer) {
    let image = server.image();
    let Some(details) = inspect(docker, server.container_id()).await else {
        panic!("{image}: the container does not exist");
    };
    let labels = details
        .config
        .as_ref()
        .and_then(|config| config.labels.clone())
        .unwrap_or_default();
    assert_eq!(
        labels.get(LABEL).map(String::as_str),
        Some("harness"),
        "{image}: the label"
    );
    assert_eq!(
        details.name.as_deref(),
        Some(format!("/{}", server.container_name()).as_str())
    );
    assert!(
        server.container_name().starts_with("noila-test-"),
        "{image}: the name"
    );

    let ports = details
        .network_settings
        .and_then(|settings| settings.ports)
        .unwrap_or_default();
    let published: Vec<(&String, &Vec<PortBinding>)> = ports
        .iter()
        .filter_map(|(port, bindings)| bindings.as_ref().map(|bindings| (port, bindings)))
        .collect();
    let expected = PortBinding {
        host_ip: Some("127.0.0.1".to_owned()),
        host_port: Some(server.endpoint().port.to_string()),
    };
    assert_eq!(
        published,
        [(&"3306/tcp".to_owned(), &vec![expected])],
        "{image}: only 3306, only on 127.0.0.1"
    );

    let mounts = details.mounts.unwrap_or_default();
    let kinds: Vec<(Option<&str>, Option<&str>)> = mounts
        .iter()
        .map(|mount| (mount.typ.as_deref(), mount.destination.as_deref()))
        .collect();
    assert_eq!(
        kinds,
        [(Some("tmpfs"), Some("/var/lib/mysql"))],
        "{image}: the data directory is in memory, and there is no Docker volume"
    );
}

fn check_version(server: &TestServer) {
    let image = server.image();
    let text = server.version_text();
    assert_eq!(
        ServerVersion::parse_prefix(text),
        Some(image.version()),
        "{image}: {text}"
    );
    assert_eq!(
        text.contains("MariaDB"),
        image.flavor() == ServerFlavor::MariaDb,
        "{image}: {text}"
    );
}

/// R3: the server's own endpoint passes; another port, another host and (after `stop`) the same port do not.
async fn check_endpoints(server: &TestServer) {
    let image = server.image();
    let config = server
        .connection_config()
        .await
        .unwrap_or_else(|error| panic!("{image}: {error}"));
    assert_eq!(config.dial, *server.endpoint());
    assert_eq!(
        (config.dial.host.as_str(), config.user.as_str()),
        ("127.0.0.1", "root")
    );
    assert!(
        server
            .secrets()
            .password
            .is_some_and(|password| password.expose().len() == 64)
    );

    // A port that something listens on, but no test server: this listener.
    let Ok(other_port) = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| Ok((listener.local_addr()?.port(), listener)))
    else {
        panic!("no free port on 127.0.0.1");
    };
    let (other_port, _listener) = other_port;
    let other = Endpoint {
        host: "127.0.0.1".to_owned(),
        port: other_port,
    };
    assert_eq!(
        refusal(ensure_harness_endpoint(&other).await),
        Some(Refusal::NotCreatedHere),
        "{image}"
    );
    let by_name = Endpoint {
        host: "localhost".to_owned(),
        port: server.endpoint().port,
    };
    assert_eq!(
        refusal(ensure_harness_endpoint(&by_name).await),
        Some(Refusal::NotLoopback),
        "{image}"
    );
}

async fn query(server: &TestServer, sql: &str) -> String {
    let image = server.image();
    server
        .query(sql)
        .await
        .unwrap_or_else(|error| panic!("{image}: {sql}: {error}"))
        .trim_end()
        .to_owned()
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02X}")).collect()
}

async fn check_fixture(server: &TestServer) {
    let image = server.image();
    let mariadb = image.flavor() == ServerFlavor::MariaDb;

    let tables = query(
        server,
        "SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA = 'noila_fixture' ORDER BY TABLE_NAME",
    )
    .await;
    let expected = if mariadb {
        "all_types\nmariadb_types\nno_primary_key\ntexts\nzero_dates"
    } else {
        "all_types\nno_primary_key\ntexts\nzero_dates"
    };
    assert_eq!(tables, expected, "{image}: the tables");

    // Every column but `id` is nullable without a default, so row 3, which sets only `id`, is NULL everywhere.
    let columns = query(
        server,
        "SELECT COUNT(*), SUM(IS_NULLABLE = 'NO'), SUM(COLUMN_DEFAULT IS NOT NULL AND COLUMN_DEFAULT <> 'NULL') \
         FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = 'noila_fixture' AND TABLE_NAME = 'all_types'",
    )
    .await;
    assert_eq!(columns, "48\t1\t0", "{image}: the columns of all_types");
    let values = query(
        server,
        "SELECT id, c_bigint, c_bigint_unsigned, c_decimal, HEX(c_bit64), c_time, c_datetime, c_enum, c_set, \
         HEX(c_varchar), HEX(c_varbinary), ST_AsText(c_point) FROM noila_fixture.all_types ORDER BY id",
    )
    .await;
    let expected = [
        format!(
            "1\t-9000000000000000000\t18000000000000000000\t12345.678901234567890123456789012345\t\
             AAAAAAAAAAAAAAAA\t13:45:30.123456\t2026-12-12 13:45:30.123456\tmedium\tred,blue\t{}\tDEADBEEF\tPOINT(3 4)",
            hex("Oʻzbekiston, Ўзбекистон, 😀")
        ),
        "2\t-9223372036854775808\t18446744073709551615\t\
         99999999999999999999999999999999999.999999999999999999999999999999\tFFFFFFFFFFFFFFFF\t-838:59:59.000000\t\
         9999-12-31 23:59:59.999999\tlarge\t\t\t\tPOINT(180 90)"
            .to_owned(),
        "3\tNULL\tNULL\tNULL\tNULL\tNULL\tNULL\tNULL\tNULL\tNULL\tNULL\tNULL".to_owned(),
    ]
    .join("\n");
    assert_eq!(values, expected, "{image}: all_types");

    let texts = query(
        server,
        "SELECT id, label, HEX(value) FROM noila_fixture.texts ORDER BY id",
    )
    .await;
    let expected = [
        (
            1,
            "uzbek_latin",
            Some("Oʻzbekiston Respublikasi, gʻalaba, maʼno"),
        ),
        (
            2,
            "uzbek_cyrillic",
            Some("Ўзбекистон Республикаси, ғалаба, ҳаёт"),
        ),
        (3, "russian", Some("Привет, мир! Ёлка и щука.")),
        (4, "emoji", Some("😀 🚀 👨‍👩‍👧 🇺🇿")),
        (5, "empty", Some("")),
        (6, "null", None),
        (
            7,
            "special",
            Some("tab\there, newline\nhere, quote ' and backslash \\"),
        ),
        (8, "mixed", Some("Noila: Oʻzbek, Русский, English 😀")),
    ]
    .iter()
    .map(|(id, label, value)| format!("{id}\t{label}\t{}", value.map_or("NULL".to_owned(), hex)))
    .collect::<Vec<_>>()
    .join("\n");
    assert_eq!(texts, expected, "{image}: texts");

    let zero_dates = query(
        server,
        "SELECT id, c_date, c_datetime, c_timestamp, c_year, c_time FROM noila_fixture.zero_dates ORDER BY id",
    )
    .await;
    assert_eq!(
        zero_dates,
        "1\t0000-00-00\t0000-00-00 00:00:00\t0000-00-00 00:00:00\t0000\t00:00:00\n\
         2\t2026-00-00\t2026-12-00 10:00:00\tNULL\tNULL\t838:59:59\n\
         3\tNULL\tNULL\tNULL\tNULL\tNULL",
        "{image}: zero_dates"
    );
    // The zero dates came in through the session's SQL mode; the server still rejects them by default.
    let strict = query(
        server,
        "SELECT @@GLOBAL.sql_mode LIKE '%STRICT_TRANS_TABLES%'",
    )
    .await;
    assert_eq!(strict, "1", "{image}: the server's SQL mode is strict");

    let indexes = query(
        server,
        "SELECT COUNT(*) FROM information_schema.STATISTICS \
         WHERE TABLE_SCHEMA = 'noila_fixture' AND TABLE_NAME = 'no_primary_key'",
    )
    .await;
    assert_eq!(indexes, "0", "{image}: no_primary_key has no index");
    let rows = query(
        server,
        "SELECT a, b, COUNT(*) FROM noila_fixture.no_primary_key GROUP BY a, b ORDER BY a, b",
    )
    .await;
    assert_eq!(
        rows, "NULL\tNULL\t1\n1\tsame\t2\n2\tNULL\t1",
        "{image}: no_primary_key"
    );

    if mariadb {
        check_mariadb_types(server).await;
    }
}

async fn check_mariadb_types(server: &TestServer) {
    let image = server.image();
    let newer = image.version() >= ServerVersion::new(11, 7, 0);
    let columns = query(
        server,
        "SELECT GROUP_CONCAT(COLUMN_NAME ORDER BY ORDINAL_POSITION) FROM information_schema.COLUMNS \
         WHERE TABLE_SCHEMA = 'noila_fixture' AND TABLE_NAME = 'mariadb_types'",
    )
    .await;
    let expected = if newer {
        "id,c_inet6,c_uuid,c_inet4,c_vector"
    } else {
        "id,c_inet6,c_uuid"
    };
    assert_eq!(columns, expected, "{image}: the columns of mariadb_types");
    let values = query(
        server,
        "SELECT id, c_inet6, c_uuid FROM noila_fixture.mariadb_types ORDER BY id",
    )
    .await;
    assert_eq!(
        values, "1\t2001:db8::1\t123e4567-e89b-12d3-a456-426614174000\n2\tNULL\tNULL",
        "{image}"
    );
    if newer {
        let values = query(
            server,
            "SELECT id, c_inet4, VEC_ToText(c_vector) FROM noila_fixture.mariadb_types ORDER BY id",
        )
        .await;
        assert_eq!(values, "1\t192.0.2.1\t[1,2,3]\n2\tNULL\tNULL", "{image}");
    }
}

async fn check_generator(server: &TestServer) {
    let image = server.image();
    server
        .generate_rows(1_000_000)
        .await
        .unwrap_or_else(|error| panic!("{image}: {error}"));
    let summary = query(
        server,
        "SELECT COUNT(*), MIN(id), MAX(id), SUM(note IS NULL), MAX(created_at) FROM noila_fixture.big_rows",
    )
    .await;
    assert_eq!(
        summary, "1000000\t1\t1000000\t100000\t2026-01-12 13:46:39",
        "{image}: big_rows"
    );
}
