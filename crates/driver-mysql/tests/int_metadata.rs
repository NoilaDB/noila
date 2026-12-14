//! Integration tests of the metadata operations (T2.7, ADR-0024) on every server of the matrix: databases, the
//! objects of each kind, table descriptions with their defaults, indexes and foreign keys, DDL, missing objects,
//! and what a user with fewer privileges sees. Where MySQL and MariaDB differ, the expected values are written
//! per flavor.
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use noila_core::{
    ColumnDefault, ColumnDescription, DbDriver, DbError, DbSession, ForeignKeyDescription,
    IndexDescription, IndexPart, ObjectInfo, ObjectKind, ObjectRef, Scope, Secret, SecretBundle,
    ServerFlavor, TableRef,
};
use noila_driver_mysql::{MySqlDriver, MySqlSession};
use noila_test_support::{ServerImage, TestServer, random_password};

/// The objects of every kind, loaded on every server.
const NOILA_META: &str = include_str!("sql/noila_meta.sql");

/// Only MySQL has functional key parts (8.0.13 and later).
const MYSQL_ONLY: &str =
    "CREATE INDEX customers_email_lower ON noila_meta.customers ((lower(email)))";

/// Only MariaDB has tables with history and sequences.
const MARIADB_ONLY: &str = "CREATE TABLE noila_meta.prices (id INT NOT NULL PRIMARY KEY, amount INT NOT NULL) \
     WITH SYSTEM VERSIONING; CREATE SEQUENCE noila_meta.invoice_numbers";

/// The account with fewer privileges: it may read the tables of `noila_meta` and run its routines, nothing else.
const VIEWER: &str = "noila_viewer";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_metadata() {
    metadata(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_metadata() {
    metadata(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_metadata() {
    metadata(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_metadata() {
    metadata(ServerImage::MariaDb118).await;
}

async fn metadata(image: ServerImage) {
    let server = ok(
        TestServer::start(image).await,
        &format!("{image} did not start"),
    );
    let flavor_only = match image.flavor() {
        ServerFlavor::MySql => MYSQL_ONLY,
        ServerFlavor::MariaDb => MARIADB_ONLY,
    };
    for sql in [NOILA_META, flavor_only] {
        ok(server.query(sql).await, "loading noila_meta");
    }
    let viewer_password = ok(random_password(), "a password");
    let created = server
        .query(&format!(
            "CREATE USER '{VIEWER}'@'%' IDENTIFIED BY '{}'; \
             GRANT SELECT, EXECUTE ON noila_meta.* TO '{VIEWER}'@'%'",
            viewer_password.expose()
        ))
        .await;
    ok(created, "creating the viewer");

    let driver = MySqlDriver::new();
    let config = ok(server.connection_config().await, "the connection settings");
    let mut root = ok(
        driver.open(&config, &server.secrets()).await,
        "opening a session",
    );
    databases(&mut root, image).await;
    objects(&mut root, image).await;
    system_objects(&mut root, image).await;
    customers(&mut root, image).await;
    binary_defaults(&mut root, image).await;
    keys(&mut root, image).await;
    views(&mut root, image).await;
    ddl(&mut root, image).await;
    missing(&mut root, image).await;
    ok(Box::new(root).close().await, "closing the session");

    viewer(&driver, &server, viewer_password, image).await;
    through_the_trait(&driver, &server, image).await;
    ok(server.stop().await, &format!("{image} did not stop"));
}

/// The value of `result`; an error fails the test with `what` and the error.
#[track_caller]
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

fn scope(database: &str) -> Scope {
    Scope {
        database: database.to_owned(),
    }
}

fn table(database: &str, name: &str) -> TableRef {
    TableRef {
        database: database.to_owned(),
        name: name.to_owned(),
    }
}

fn object(kind: ObjectKind, database: &str, name: &str) -> ObjectRef {
    ObjectRef {
        database: database.to_owned(),
        name: name.to_owned(),
        kind,
    }
}

/// The names of the objects of `kind` in `database`, after checking that each is of that kind.
async fn names(
    session: &mut MySqlSession,
    database: &str,
    kind: ObjectKind,
    image: ServerImage,
) -> Vec<String> {
    let objects: Vec<ObjectInfo> = ok(
        session.list_objects(&scope(database), kind).await,
        &format!("{image}: listing {kind:?} in {database}"),
    );
    assert!(
        objects.iter().all(|each| each.kind == kind),
        "{image}: {objects:?}"
    );
    objects.into_iter().map(|each| each.name).collect()
}

async fn describe(
    session: &mut MySqlSession,
    database: &str,
    name: &str,
    image: ServerImage,
) -> noila_core::TableDescription {
    ok(
        session.describe_table(&table(database, name)).await,
        &format!("{image}: describing {database}.{name}"),
    )
}

async fn ddl_of(
    session: &mut MySqlSession,
    kind: ObjectKind,
    database: &str,
    name: &str,
    image: ServerImage,
) -> String {
    ok(
        session.get_ddl(&object(kind, database, name)).await,
        &format!("{image}: the DDL of {kind:?} {database}.{name}"),
    )
}

/// The server's own databases are marked, the order is the driver's, and an empty database is listed too.
async fn databases(session: &mut MySqlSession, image: ServerImage) {
    let databases = ok(session.list_databases().await, "listing databases");
    let listed: Vec<(&str, bool)> = databases
        .iter()
        .map(|database| (database.name.as_str(), database.system))
        .collect();
    assert_eq!(
        listed,
        [
            ("information_schema", true),
            ("mysql", true),
            ("noila_empty", false),
            ("noila_fixture", false),
            ("noila_meta", false),
            ("performance_schema", true),
            ("sys", true),
        ],
        "{image}"
    );
}

/// Each kind lists its own objects, in name order. MariaDB's table with history is a table; its sequence is not
/// listed (KI-30).
async fn objects(session: &mut MySqlSession, image: ServerImage) {
    let mut tables = vec![
        "binary_defaults",
        "customers",
        "links",
        "order_lines",
        "orders",
        "oʻquvchi `ism` \"x\"",
    ];
    if image.flavor() == ServerFlavor::MariaDb {
        tables.push("prices");
    }
    let expected = [
        (ObjectKind::Table, tables),
        (ObjectKind::View, vec!["active_customers", "big orders"]),
        (
            ObjectKind::Procedure,
            vec!["customer_count", "reset_scores"],
        ),
        (ObjectKind::Function, vec!["customer_count"]),
        (ObjectKind::Trigger, vec!["customers_lowercase_email"]),
        (ObjectKind::Event, vec!["purge_blocked"]),
    ];
    for (kind, expected) in expected {
        assert_eq!(
            names(session, "noila_meta", kind, image).await,
            expected,
            "{image}: {kind:?}"
        );
        assert_eq!(
            names(session, "noila_empty", kind, image).await,
            Vec::<String>::new(),
            "{image}: {kind:?} in an empty database"
        );
        assert_eq!(
            session.list_objects(&scope("noila_missing"), kind).await,
            Err(DbError::ObjectNotFound {
                object: "database `noila_missing`".to_owned()
            }),
            "{image}: {kind:?} in a missing database"
        );
    }
}

/// The tables of `information_schema` are views on MySQL and tables on MariaDB; so is `mysql.user`, which is a
/// view on MariaDB. Each can be described, and its DDL read, under the kind it is listed as.
async fn system_objects(session: &mut MySqlSession, image: ServerImage) {
    let (system_view_kind, other_kind, user_kind) = match image.flavor() {
        ServerFlavor::MySql => (ObjectKind::View, ObjectKind::Table, ObjectKind::Table),
        ServerFlavor::MariaDb => (ObjectKind::Table, ObjectKind::View, ObjectKind::View),
    };
    let listed = names(session, "information_schema", system_view_kind, image).await;
    assert!(
        listed.iter().any(|name| name == "TABLES"),
        "{image}: {listed:?}"
    );
    let other = names(session, "information_schema", other_kind, image).await;
    assert!(
        !other.iter().any(|name| name == "TABLES"),
        "{image}: {other:?}"
    );
    let ddl = ddl_of(
        session,
        system_view_kind,
        "information_schema",
        "TABLES",
        image,
    )
    .await;
    match image.flavor() {
        ServerFlavor::MySql => assert!(
            ddl.contains("VIEW `information_schema`.`TABLES` AS"),
            "{ddl}"
        ),
        ServerFlavor::MariaDb => assert!(
            ddl.starts_with("CREATE TEMPORARY TABLE `TABLES` ("),
            "{ddl}"
        ),
    }
    let described = describe(session, "information_schema", "TABLES", image).await;
    assert!(
        described
            .columns
            .iter()
            .any(|column| column.name == "TABLE_NAME"),
        "{image}"
    );
    let mysql = names(session, "mysql", user_kind, image).await;
    assert!(
        mysql.iter().any(|name| name == "user"),
        "{image}: {mysql:?}"
    );
}

fn column(
    name: &str,
    data_type: &str,
    nullable: bool,
    default: Option<ColumnDefault>,
) -> ColumnDescription {
    ColumnDescription {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        nullable,
        default,
        auto_increment: false,
        generated: false,
    }
}

fn value(text: &str) -> Option<ColumnDefault> {
    Some(ColumnDefault::Value(text.to_owned()))
}

fn expression(sql: &str) -> Option<ColumnDefault> {
    Some(ColumnDefault::Expression(sql.to_owned()))
}

fn part(name: &str) -> IndexPart {
    IndexPart::Column {
        name: name.to_owned(),
        prefix_length: None,
        descending: false,
    }
}

fn index(name: &str, parts: Vec<IndexPart>, unique: bool) -> IndexDescription {
    IndexDescription {
        primary: name == "PRIMARY",
        name: name.to_owned(),
        parts,
        unique,
    }
}

/// Every column default that MySQL and MariaDB report differently comes out the same, except expressions, which
/// stay as each server writes them; and every kind of index part.
async fn customers(session: &mut MySqlSession, image: ServerImage) {
    let mysql = image.flavor() == ServerFlavor::MySql;
    let int = if mysql { "int" } else { "int(11)" };
    let year = if mysql { "year" } else { "year(4)" };
    let (now, now_3) = if mysql {
        ("CURRENT_TIMESTAMP", "CURRENT_TIMESTAMP(3)")
    } else {
        ("current_timestamp()", "current_timestamp(3)")
    };
    let expected_columns = vec![
        ColumnDescription {
            auto_increment: true,
            ..column("id", int, false, None)
        },
        column("email", "varchar(255)", false, None),
        column("name", "varchar(100)", true, Some(ColumnDefault::Null)),
        column("status", "enum('active','blocked')", false, value("active")),
        column("note", "varchar(50)", true, value("it's a \\ \"note\"")),
        column("multi", "varchar(20)", true, value("a\nb\tc\0d\re")),
        column("empty_note", "varchar(10)", false, value("")),
        column("null_text", "varchar(10)", true, value("NULL")),
        column("score", "decimal(5,2)", false, value("1.50")),
        column("rank_no", int, true, value("-3")),
        column("flags", "bit(3)", false, value("b'101'")),
        column("born", year, true, value("2000")),
        column("code", "varbinary(4)", true, value("0x7A7B")),
        column("created_at", "timestamp", false, expression(now)),
        column("changed_at", "datetime(3)", true, expression(now_3)),
        column("starts", "date", false, value("2026-01-01")),
        column("token", "char(36)", false, expression("uuid()")),
        ColumnDescription {
            generated: true,
            ..column("email_domain", "varchar(255)", true, None)
        },
        column("bio", "text", true, Some(ColumnDefault::Null)),
    ];
    let mut expected_indexes = vec![
        index("PRIMARY", vec![part("id")], true),
        index("customers_email", vec![part("email")], true),
    ];
    if mysql {
        expected_indexes.push(index(
            "customers_email_lower",
            vec![IndexPart::Expression {
                sql: "lower(`email`)".to_owned(),
                descending: false,
            }],
            false,
        ));
    }
    expected_indexes.extend([
        index(
            "customers_name_prefix",
            vec![IndexPart::Column {
                name: "name".to_owned(),
                prefix_length: Some(10),
                descending: false,
            }],
            false,
        ),
        index(
            "customers_status_created",
            vec![
                part("status"),
                IndexPart::Column {
                    name: "created_at".to_owned(),
                    prefix_length: None,
                    descending: true,
                },
            ],
            false,
        ),
    ]);
    let described = describe(session, "noila_meta", "customers", image).await;
    assert_eq!(described.columns.len(), expected_columns.len(), "{image}");
    for (actual, expected) in described.columns.iter().zip(&expected_columns) {
        assert_eq!(actual, expected, "{image}: column {}", expected.name);
    }
    assert_eq!(described.indexes, expected_indexes, "{image}");
    assert_eq!(described.foreign_keys, [], "{image}");
}

/// KI-32: binary defaults that start with a zero byte or are not text. What each server reports for them is
/// checked as it is, so that this test fails when a server changes it; the DDL keeps their bytes on every server.
async fn binary_defaults(session: &mut MySqlSession, image: ServerImage) {
    let described = describe(session, "noila_meta", "binary_defaults", image).await;
    let reported: Vec<(String, Option<ColumnDefault>)> = described
        .columns
        .into_iter()
        .skip(1)
        .map(|column| (column.name, column.default))
        .collect();
    // MySQL cuts a default at its first zero byte; MariaDB 10.11 replaces the bytes that are not text with "?".
    let (zero_first, high_bytes) = match image {
        ServerImage::MySql80 | ServerImage::MySql84 => ("0x", "0xABCD"),
        ServerImage::MariaDb1011 => ("0x003F3F", "0x3F3F"),
        ServerImage::MariaDb118 => ("0x00ABCD", "0xABCD"),
    };
    assert_eq!(
        reported,
        [
            ("zero_first".to_owned(), value(zero_first)),
            ("high_bytes".to_owned(), value(high_bytes)),
        ],
        "{image}"
    );
    let ddl = session
        .get_ddl(&object(ObjectKind::Table, "noila_meta", "binary_defaults"))
        .await;
    let expected = match image {
        ServerImage::MySql80 | ServerImage::MySql84 => Some(["DEFAULT 0x00ABCD", "DEFAULT 0xABCD"]),
        ServerImage::MariaDb118 => Some(["DEFAULT x'00abcd'", "DEFAULT x'abcd'"]),
        // MariaDB 10.11 writes the bytes themselves into the statement, which is then not text.
        ServerImage::MariaDb1011 => None,
    };
    match (expected, ddl) {
        (Some(fragments), Ok(ddl)) => {
            for fragment in fragments {
                assert!(ddl.contains(fragment), "{image}: {fragment:?} not in {ddl}");
            }
        }
        (None, Err(DbError::Driver { message })) => {
            assert!(message.contains("not UTF-8 text"), "{image}: {message}");
        }
        (expected, ddl) => panic!("{image}: expected {expected:?}, got {ddl:?}"),
    }
    assert!(session.is_open(), "{image}");
}

fn foreign_key(
    name: &str,
    columns: &[&str],
    referenced: (&str, &str),
    referenced_columns: &[&str],
) -> ForeignKeyDescription {
    let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    ForeignKeyDescription {
        name: name.to_owned(),
        columns: owned(columns),
        referenced_table: table(referenced.0, referenced.1),
        referenced_columns: owned(referenced_columns),
    }
}

/// Foreign keys within the database and to another one, with several columns in key order, and the index that
/// the server creates for a foreign key.
async fn keys(session: &mut MySqlSession, image: ServerImage) {
    let orders = describe(session, "noila_meta", "orders", image).await;
    assert_eq!(
        orders.indexes,
        [
            index("PRIMARY", vec![part("customer_id"), part("number")], true),
            index(
                "orders_number_customer",
                vec![part("number"), part("customer_id")],
                true
            ),
        ],
        "{image}"
    );
    assert_eq!(
        orders.foreign_keys,
        [foreign_key(
            "orders_customer",
            &["customer_id"],
            ("noila_meta", "customers"),
            &["id"]
        )],
        "{image}"
    );

    let lines = describe(session, "noila_meta", "order_lines", image).await;
    assert_eq!(
        lines.indexes,
        [
            index(
                "PRIMARY",
                vec![part("customer_id"), part("number"), part("line")],
                true
            ),
            index(
                "order_lines_order",
                vec![part("number"), part("customer_id")],
                false
            ),
        ],
        "{image}"
    );
    assert_eq!(
        lines.foreign_keys,
        [foreign_key(
            "order_lines_order",
            &["number", "customer_id"],
            ("noila_meta", "orders"),
            &["number", "customer_id"]
        )],
        "{image}"
    );

    let links = describe(session, "noila_meta", "links", image).await;
    assert_eq!(
        links.foreign_keys,
        [foreign_key(
            "links_texts",
            &["texts_id"],
            ("noila_fixture", "texts"),
            &["id"]
        )],
        "{image}"
    );
    assert_eq!(
        links.indexes,
        [index("links_texts", vec![part("texts_id")], false)],
        "{image}"
    );

    let tricky = describe(session, "noila_meta", "oʻquvchi `ism` \"x\"", image).await;
    assert_eq!(
        tricky.indexes,
        [index("PRIMARY", vec![part("id")], true)],
        "{image}"
    );
}

/// A view has columns, but no indexes and no foreign keys.
async fn views(session: &mut MySqlSession, image: ServerImage) {
    let int = match image.flavor() {
        ServerFlavor::MySql => "int",
        ServerFlavor::MariaDb => "int(11)",
    };
    for (name, expected) in [
        ("active_customers", [("id", int), ("email", "varchar(255)")]),
        ("big orders", [("customer_id", int), ("number", int)]),
    ] {
        let described = describe(session, "noila_meta", name, image).await;
        let columns: Vec<(&str, &str)> = described
            .columns
            .iter()
            .map(|column| (column.name.as_str(), column.data_type.as_str()))
            .collect();
        assert_eq!(columns, expected, "{image}: {name}");
        assert_eq!(described.indexes, [], "{image}: {name}");
        assert_eq!(described.foreign_keys, [], "{image}: {name}");
    }
}

/// The DDL of each kind, as the server writes it, for names that need quoting too.
async fn ddl(session: &mut MySqlSession, image: ServerImage) {
    let cases: [(ObjectKind, &str, &[&str]); 8] = [
        (
            ObjectKind::Table,
            "customers",
            &["CREATE TABLE `customers` (", "`token` char(36)"],
        ),
        (
            ObjectKind::Table,
            "oʻquvchi `ism` \"x\"",
            &["CREATE TABLE `oʻquvchi ``ism`` \"x\"` ("],
        ),
        (
            ObjectKind::View,
            "active_customers",
            &["VIEW `noila_meta`.`active_customers` AS select"],
        ),
        (
            ObjectKind::View,
            "big orders",
            &["VIEW `noila_meta`.`big orders` AS select"],
        ),
        (
            ObjectKind::Procedure,
            "customer_count",
            &[
                "PROCEDURE `customer_count`(OUT total INT)",
                "SELECT COUNT(*) INTO total",
            ],
        ),
        (
            ObjectKind::Function,
            "customer_count",
            &[
                "FUNCTION `customer_count`() RETURNS int",
                "RETURN (SELECT COUNT(*)",
            ],
        ),
        (
            ObjectKind::Trigger,
            "customers_lowercase_email",
            &[
                "customers_lowercase_email",
                "BEFORE INSERT ON",
                "SET NEW.email = LOWER(NEW.email)",
            ],
        ),
        (
            ObjectKind::Event,
            "purge_blocked",
            &["EVENT `purge_blocked` ON SCHEDULE EVERY 1 DAY", "DISABLE"],
        ),
    ];
    for (kind, name, fragments) in cases {
        let ddl = ddl_of(session, kind, "noila_meta", name, image).await;
        assert!(ddl.starts_with("CREATE "), "{image}: {ddl}");
        for fragment in fragments {
            assert!(ddl.contains(fragment), "{image}: {fragment:?} not in {ddl}");
        }
    }
    if image.flavor() == ServerFlavor::MariaDb {
        let prices = ddl_of(session, ObjectKind::Table, "noila_meta", "prices", image).await;
        assert!(
            prices.contains("WITH SYSTEM VERSIONING"),
            "{image}: {prices}"
        );
    }
}

/// Missing objects, objects asked for as the wrong kind, and missing databases are not found, whatever error
/// the server returns for each. The session goes on working.
async fn missing(session: &mut MySqlSession, image: ServerImage) {
    let kinds = [
        (ObjectKind::Table, "table"),
        (ObjectKind::View, "view"),
        (ObjectKind::Procedure, "procedure"),
        (ObjectKind::Function, "function"),
        (ObjectKind::Trigger, "trigger"),
        (ObjectKind::Event, "event"),
    ];
    for (kind, word) in kinds {
        assert_eq!(
            session
                .get_ddl(&object(kind, "noila_meta", "missing"))
                .await,
            Err(DbError::ObjectNotFound {
                object: format!("{word} `noila_meta`.`missing`")
            }),
            "{image}: {kind:?}"
        );
    }
    let wrong_kind = [
        (
            ObjectKind::Table,
            "active_customers",
            "table `noila_meta`.`active_customers`",
        ),
        (
            ObjectKind::View,
            "customers",
            "view `noila_meta`.`customers`",
        ),
        (
            ObjectKind::Procedure,
            "customers",
            "procedure `noila_meta`.`customers`",
        ),
    ];
    for (kind, name, described) in wrong_kind {
        assert_eq!(
            session.get_ddl(&object(kind, "noila_meta", name)).await,
            Err(DbError::ObjectNotFound {
                object: described.to_owned()
            }),
            "{image}: {kind:?} {name}"
        );
    }
    assert_eq!(
        session
            .get_ddl(&object(ObjectKind::Table, "noila_missing", "customers"))
            .await,
        Err(DbError::ObjectNotFound {
            object: "table `noila_missing`.`customers`".to_owned()
        }),
        "{image}"
    );
    assert_eq!(
        session
            .describe_table(&table("noila_meta", "missing"))
            .await,
        Err(DbError::ObjectNotFound {
            object: "table `noila_meta`.`missing`".to_owned()
        }),
        "{image}"
    );
    assert!(session.is_open(), "{image}");
    assert_eq!(
        names(session, "noila_meta", ObjectKind::Event, image).await,
        ["purge_blocked"],
        "{image}"
    );
}

/// With only `SELECT` and `EXECUTE` on `noila_meta`: the other user databases are hidden, a routine is listed
/// but its definition is hidden, and triggers and events are not listed.
async fn viewer(driver: &MySqlDriver, server: &TestServer, password: Secret, image: ServerImage) {
    let mut config = ok(server.connection_config().await, "the connection settings");
    config.user = VIEWER.to_owned();
    let secrets = SecretBundle {
        password: Some(password),
        client_key_pem: None,
    };
    let mut session = ok(
        driver.open(&config, &secrets).await,
        "signing in as the viewer",
    );

    let databases = ok(session.list_databases().await, "listing databases");
    let databases: Vec<&str> = databases.iter().map(|each| each.name.as_str()).collect();
    // MySQL shows performance_schema to every user, MariaDB only with privileges on it.
    let expected: &[&str] = match image.flavor() {
        ServerFlavor::MySql => &["information_schema", "noila_meta", "performance_schema"],
        ServerFlavor::MariaDb => &["information_schema", "noila_meta"],
    };
    assert_eq!(databases, expected, "{image}");

    assert_eq!(
        names(&mut session, "noila_meta", ObjectKind::Procedure, image).await,
        ["customer_count", "reset_scores"],
        "{image}"
    );
    assert_eq!(
        session
            .get_ddl(&object(
                ObjectKind::Procedure,
                "noila_meta",
                "customer_count"
            ))
            .await,
        Err(DbError::DefinitionHidden {
            object: "procedure `noila_meta`.`customer_count`".to_owned()
        }),
        "{image}"
    );
    for kind in [ObjectKind::Trigger, ObjectKind::Event] {
        assert_eq!(
            names(&mut session, "noila_meta", kind, image).await,
            Vec::<String>::new(),
            "{image}: {kind:?}"
        );
    }
    // An access error stays the server's own error, with its code.
    let trigger = session
        .get_ddl(&object(
            ObjectKind::Trigger,
            "noila_meta",
            "customers_lowercase_email",
        ))
        .await;
    let code = match &trigger {
        Err(DbError::Server(server)) => Some(server.code.as_str()),
        _ => None,
    };
    assert_eq!(code, Some("1227"), "{image}: {trigger:?}");
    assert_eq!(
        session
            .list_objects(&scope("noila_fixture"), ObjectKind::Table)
            .await,
        Err(DbError::ObjectNotFound {
            object: "database `noila_fixture`".to_owned()
        }),
        "{image}"
    );
    let customers = describe(&mut session, "noila_meta", "customers", image).await;
    assert_eq!(customers.columns.len(), 19, "{image}");
    ok(
        Box::new(session).close().await,
        "closing the viewer's session",
    );
}

/// The operations through `Box<dyn DbSession>`, as the app uses them.
async fn through_the_trait(driver: &MySqlDriver, server: &TestServer, image: ServerImage) {
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session: Box<dyn DbSession> = ok(
        driver.connect(&config, &server.secrets()).await,
        "connecting",
    );
    let events = ok(
        session
            .list_objects(&scope("noila_meta"), ObjectKind::Event)
            .await,
        "listing events",
    );
    assert_eq!(
        events,
        [ObjectInfo {
            name: "purge_blocked".to_owned(),
            kind: ObjectKind::Event
        }],
        "{image}"
    );
    let ddl = ok(
        session
            .get_ddl(&object(ObjectKind::View, "noila_meta", "big orders"))
            .await,
        "the DDL of a view",
    );
    assert!(ddl.contains("`big orders`"), "{image}: {ddl}");
    ok(session.close().await, "closing the session");
}
