//! Unit tests of the parts that need no Docker. The integration tests are in `tests/int_harness.rs`.

use noila_core::{Endpoint, ServerFlavor, ServerVersion};

use crate::guard::find_server;
use crate::{HarnessError, Refusal, ServerImage, ensure_harness_endpoint, generator, handshake};

fn endpoint(host: &str, port: u16) -> Endpoint {
    Endpoint {
        host: host.to_owned(),
        port,
    }
}

fn refusal(result: Result<(), HarnessError>) -> Option<Refusal> {
    match result {
        Err(HarnessError::Refused { refusal, .. }) => Some(refusal),
        _ => None,
    }
}

#[test]
fn the_matrix_has_mysql_8_0_and_8_4_and_mariadb_10_11_and_11_8() {
    let servers: Vec<String> = ServerImage::ALL.iter().map(ToString::to_string).collect();
    assert_eq!(
        servers,
        [
            "MySQL 8.0.46",
            "MySQL 8.4.13",
            "MariaDB 10.11.20",
            "MariaDB 11.8.10"
        ]
    );
    for image in ServerImage::ALL {
        assert_eq!(
            ServerVersion::parse_prefix(image.tag()),
            Some(image.version()),
            "{image}"
        );
        let expected = match image.flavor() {
            ServerFlavor::MySql => ("mysql", "mysql", "MYSQL_ROOT_PASSWORD"),
            ServerFlavor::MariaDb => ("mariadb", "mariadb", "MARIADB_ROOT_PASSWORD"),
        };
        assert_eq!(
            (
                image.repository(),
                image.client(),
                image.root_password_variable()
            ),
            expected,
            "{image}"
        );
        assert!(image.slug().starts_with(image.repository()), "{image}");
    }
}

#[test]
fn the_generator_joins_enough_digit_tables_to_count_to_the_row_count() {
    let cases = [
        (1, 1),
        (10, 1),
        (11, 2),
        (100, 2),
        (999_999, 6),
        (1_000_000, 6),
        (1_000_001, 7),
    ];
    for (rows, tables) in cases {
        assert_eq!(generator::digit_tables(rows), tables, "{rows} rows");
    }
    assert_eq!(generator::digit_tables(generator::MAX_ROWS), 7);
}

#[test]
fn the_generator_makes_ids_1_to_the_row_count() {
    let sql = generator::sql(1_000_000).map_err(|error| error.to_string());
    let sql = sql.as_deref().unwrap_or_default();
    assert!(
        sql.starts_with("DROP TABLE IF EXISTS noila_fixture.big_rows;"),
        "{sql}"
    );
    assert!(sql.contains("SELECT s.n + 1,"), "{sql}");
    assert!(sql.contains("WHERE s.n < 1000000"), "{sql}");
    assert!(
        sql.contains(
            "d0.d + 10 * d1.d + 100 * d2.d + 1000 * d3.d + 10000 * d4.d + 100000 * d5.d AS n"
        ),
        "{sql}"
    );
    assert!(!sql.contains("d6"), "{sql}");
}

#[test]
fn the_generator_refuses_zero_rows_and_more_than_its_maximum() {
    for rows in [0, generator::MAX_ROWS + 1] {
        assert!(
            matches!(generator::sql(rows), Err(HarnessError::InvalidArgument(_))),
            "{rows} rows"
        );
    }
    assert!(generator::sql(generator::MAX_ROWS).is_ok());
}

fn handshake_payload(version: &str, connection_id: u32) -> Vec<u8> {
    let mut payload = vec![10];
    payload.extend_from_slice(version.as_bytes());
    payload.push(0);
    payload.extend_from_slice(&connection_id.to_le_bytes());
    // The rest of a real handshake: salt, capabilities, character set, status. The harness does not read it.
    payload.extend_from_slice(&[0x2a; 21]);
    payload
}

#[test]
fn the_handshake_gives_the_server_version_and_the_connection_id() {
    for (version, id) in [
        ("8.4.13", 17),
        ("5.5.5-11.8.10-MariaDB-ubu2404", 0x0102_0304),
    ] {
        assert_eq!(
            handshake::parse(&handshake_payload(version, id)),
            Ok(handshake::Handshake {
                server_version: version.to_owned(),
                connection_id: id
            })
        );
    }
}

#[test]
fn a_packet_that_is_not_a_handshake_is_rejected() {
    let mut error_packet = vec![0xff, 0x13, 0x04];
    error_packet.extend_from_slice(b"Too many connections");
    let full = handshake_payload("8.0.46", 9);
    let cases: [(&[u8], &str); 5] = [
        (
            &error_packet,
            "the server sent error 1043: Too many connections",
        ),
        (&[9, b'5', 0, 1, 0, 0, 0], "protocol version 9, expected 10"),
        (&[], "an empty packet"),
        (
            &full[..7],
            "the server version has no terminating zero byte",
        ),
        (&full[..9], "the packet ends before the connection id"),
    ];
    for (payload, message) in cases {
        assert_eq!(
            handshake::parse(payload),
            Err(message.to_owned()),
            "{payload:?}"
        );
    }
}

#[test]
fn hosts_other_than_the_ipv4_loopback_address_are_refused() {
    for host in [
        "localhost",
        "::1",
        "[::1]",
        "0.0.0.0",
        "10.0.0.5",
        "db.example.com",
        "127.0.0.2",
        "",
    ] {
        assert_eq!(
            refusal(find_server(&endpoint(host, 3306)).map(drop)),
            Some(Refusal::NotLoopback),
            "{host:?}"
        );
    }
}

#[test]
fn a_port_that_no_test_server_of_this_process_publishes_is_refused() {
    for port in [3306, 3307, 33060, 1] {
        assert_eq!(
            refusal(find_server(&endpoint("127.0.0.1", port)).map(drop)),
            Some(Refusal::NotCreatedHere),
            "{port}"
        );
    }
}

#[tokio::test]
async fn the_public_check_refuses_before_it_opens_a_connection() {
    // Neither endpoint is a test server of this process, so the check must refuse without touching the network.
    assert_eq!(
        refusal(ensure_harness_endpoint(&endpoint("localhost", 3306)).await),
        Some(Refusal::NotLoopback)
    );
    assert_eq!(
        refusal(ensure_harness_endpoint(&endpoint("127.0.0.1", 3306)).await),
        Some(Refusal::NotCreatedHere)
    );
}

#[test]
fn the_mariadb_only_types_are_only_in_the_mariadb_seed() {
    let common = include_str!("../sql/noila_fixture.sql");
    let mariadb = include_str!("../sql/noila_fixture_mariadb.sql");
    for only_mariadb in ["INET6", "UUID", "INET4", "VECTOR"] {
        assert!(
            mariadb.contains(only_mariadb) && !common.contains(only_mariadb),
            "{only_mariadb}"
        );
    }
    for seed in [common, mariadb] {
        assert!(
            seed.contains("SET NAMES utf8mb4;"),
            "every seed file sets the connection to UTF-8 first"
        );
    }
}

#[test]
fn webdriver_capabilities_name_the_application_for_tauri_driver() {
    let path = std::path::Path::new("target/webdriver/noila");
    assert_eq!(
        crate::capabilities(path),
        serde_json::json!({
            "capabilities": {
                "alwaysMatch": { "tauri:options": { "application": "target/webdriver/noila" } }
            }
        })
    );
}

#[test]
fn clicks_move_to_the_element_and_press_its_button_as_often_as_asked() {
    let steps = |actions: &serde_json::Value| -> Vec<String> {
        actions["actions"][0]["actions"]
            .as_array()
            .map(|steps| {
                steps
                    .iter()
                    .map(|step| {
                        let kind = step["type"].as_str().unwrap_or("?");
                        match step["button"].as_u64() {
                            Some(button) => format!("{kind} {button}"),
                            None => kind.to_owned(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let double = crate::click_actions("e1", crate::Button::Main, 2, 0);
    assert_eq!(
        double["actions"][0]["actions"][0]["origin"][crate::ELEMENT_KEY],
        "e1"
    );
    assert_eq!(double["actions"][0]["actions"][0]["x"], 0);
    assert_eq!(
        steps(&double),
        [
            "pointerMove",
            "pointerDown 0",
            "pointerUp 0",
            "pointerDown 0",
            "pointerUp 0"
        ]
    );
    let context = crate::click_actions("e2", crate::Button::Secondary, 1, 40);
    assert_eq!(
        steps(&context),
        ["pointerMove", "pointerDown 2", "pointerUp 2"]
    );
    assert_eq!(context["actions"][0]["actions"][0]["x"], 40);
    assert_eq!(context["actions"][0]["actions"][0]["y"], 0);
}

#[test]
fn key_actions_press_and_release_each_key() {
    let keys = crate::key_actions(&format!("Ab{}", crate::ENTER));
    assert_eq!(keys["actions"][0]["type"], "key");
    let steps: Vec<String> = keys["actions"][0]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            format!(
                "{} {}",
                step["type"].as_str().unwrap(),
                step["value"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        steps,
        [
            "keyDown A",
            "keyUp A",
            "keyDown b",
            "keyUp b",
            "keyDown \u{E007}",
            "keyUp \u{E007}"
        ]
    );
}

#[test]
fn webdriver_errors_are_read_from_the_answer() {
    let refused = serde_json::json!({
        "value": { "error": "no such element", "message": "Unable to locate element", "stacktrace": "" }
    });
    assert_eq!(
        crate::error_text(&refused).as_deref(),
        Some("no such element: Unable to locate element")
    );
    assert_eq!(
        crate::error_text(&serde_json::json!({ "value": null })),
        None
    );
    assert_eq!(
        crate::error_text(&serde_json::json!({ "value": { "sessionId": "s1" } })),
        None
    );
}

#[test]
fn the_webdriver_tools_are_under_the_repository_target_directory() {
    let directory = crate::webdriver_dir();
    assert!(directory.ends_with("target/webdriver"));
    assert!(directory.parent().is_some_and(|target| {
        target
            .parent()
            .is_some_and(|root| root.join("Cargo.lock").is_file())
    }));
    let missing = crate::WebDriverTools::installed_in(std::path::Path::new("no/such/directory"));
    assert!(
        matches!(missing, Err(HarnessError::WebDriver(message)) if message.contains("pnpm webdriver:setup"))
    );
}
