//! Integration tests of the data tab's SQL (T3.3, ADR-0031) on every server of the matrix: each filter operator,
//! string literals with quotes, backslashes and control characters in the default SQL mode, with
//! `NO_BACKSLASH_ESCAPES` and with `ANSI_QUOTES`, `LIKE` wildcards taken literally, numbers beyond 2^53 compared
//! exactly, bytes, the user's condition, sorting, and pages that hold each row exactly once because the table's key
//! follows the sort keys. The SQL is built by `noila-core`'s browse through `MySqlDialect`, as the app builds it.
//!
//! They need Docker and the four images, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use noila_core::{
    Browse, DbError, DbSession, DbValue, ExecOptions, Filter, FilterOperator, FilterValue,
    ResultColumn, ResultSink, SortDirection, SortKey, StatementStatus, TableRef, async_trait,
};
use noila_driver_mysql::{MySqlDialect, MySqlDriver, MySqlSession};
use noila_test_support::{ServerImage, TestServer};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_0_browses() {
    browses(ServerImage::MySql80).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mysql_8_4_browses() {
    browses(ServerImage::MySql84).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_10_11_browses() {
    browses(ServerImage::MariaDb1011).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn mariadb_11_8_browses() {
    browses(ServerImage::MariaDb118).await;
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// The table of these tests. `grp` has many equal values, so that a sort by it alone has ties. Backslashes and
/// tabs are written with CHAR, so that the setup does not depend on the SQL mode either.
const SETUP: &str = "\
CREATE DATABASE noila_browse;
CREATE TABLE noila_browse.items (
  id INT NOT NULL PRIMARY KEY,
  label VARCHAR(40) NOT NULL,
  note VARCHAR(100) NULL,
  amount DECIMAL(30,10) NULL,
  big BIGINT UNSIGNED NULL,
  data VARBINARY(16) NULL,
  grp INT NOT NULL,
  UNIQUE KEY by_label (label)
) DEFAULT CHARSET = utf8mb4;
INSERT INTO noila_browse.items VALUES
  (1, 'plain', 'apple', 1.5, 1, X'00', 1),
  (2, 'quote', 'it''s', -2.25, 18446744073709551615, X'DEADBEEF', 1),
  (3, 'backslash', CONCAT('a', CHAR(92), 'b'), 0, 18446744073709551614, X'', 2),
  (4, 'percent', '50% off', 100, NULL, NULL, 2),
  (5, 'underscore', 'a_b', NULL, 9007199254740993, X'5C', 1),
  (6, 'bang', 'wow!', 12345678901234567890.0123456789, 9007199254740992, X'FF', 3),
  (7, 'tab', CONCAT('x', CHAR(9), 'y'), 7, 7, X'07', 2),
  (8, 'uzbek', 'Oʻzbekiston', 8, 8, X'08', 1),
  (9, 'empty', '', 9, 9, X'09', 3),
  (10, 'null', NULL, NULL, NULL, NULL, 2),
  (11, 'axb', 'axb', 11, 11, X'0B', 1);
CREATE VIEW noila_browse.labels AS SELECT id, label FROM noila_browse.items;
CREATE TABLE noila_browse.coded (code CHAR(3) NOT NULL, extra INT NULL, UNIQUE KEY by_code (code));
INSERT INTO noila_browse.coded VALUES ('b', 1), ('a', 2), ('c', 3);";

async fn browses(image: ServerImage) {
    let server = ok(
        TestServer::start(image).await,
        &format!("{image} did not start"),
    );
    ok(server.query(SETUP).await, "creating noila_browse");
    let driver = MySqlDriver::new();
    let config = ok(server.connection_config().await, "the connection settings");
    let mut session = ok(
        driver.open(&config, &server.secrets()).await,
        "opening a session",
    );

    row_keys(&mut session, image).await;
    operators(&mut session, image).await;
    for mode in [
        "SET SESSION sql_mode = DEFAULT",
        "SET SESSION sql_mode = CONCAT(@@sql_mode, ',NO_BACKSLASH_ESCAPES')",
        "SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES')",
    ] {
        ok(run(&mut session, mode).await, mode);
        strings(&mut session, image, mode).await;
    }
    ok(
        run(&mut session, "SET SESSION sql_mode = DEFAULT").await,
        "the default SQL mode",
    );
    numbers_and_bytes(&mut session, image).await;
    condition(&mut session, image).await;
    sorting_and_pages(&mut session, image).await;

    ok(Box::new(session).close().await, "closing the session");
    ok(server.stop().await, &format!("{image} did not stop"));
}

/// The rows of one statement.
#[derive(Default)]
struct Rows {
    rows: Vec<Vec<DbValue>>,
    truncated: bool,
}

#[async_trait]
impl ResultSink for Rows {
    async fn begin_result(&mut self, _columns: &[ResultColumn]) -> Result<(), DbError> {
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        self.rows.extend(rows);
        Ok(())
    }

    async fn end_statement(&mut self, status: &StatementStatus) -> Result<(), DbError> {
        self.truncated = status.truncated;
        Ok(())
    }
}

async fn run(session: &mut MySqlSession, sql: &str) -> Result<Rows, DbError> {
    let mut rows = Rows::default();
    session
        .execute_stream(sql, ExecOptions::default(), &mut rows)
        .await?;
    Ok(rows)
}

fn items() -> TableRef {
    TableRef {
        database: "noila_browse".to_owned(),
        name: "items".to_owned(),
    }
}

fn browse() -> Browse {
    Browse {
        filters: Vec::new(),
        match_any: false,
        condition: None,
        order: Vec::new(),
        limit: 1_000,
        offset: 0,
    }
}

fn filter(column: &str, operator: FilterOperator, value: Option<FilterValue>) -> Filter {
    Filter {
        column: column.to_owned(),
        operator,
        value,
    }
}

fn text(value: &str) -> Option<FilterValue> {
    Some(FilterValue::Text(value.to_owned()))
}

/// The SQL of `browse` of `table`, with its key as the app reads it, and the `id` of each row that it returns.
async fn ids_of(
    session: &mut MySqlSession,
    table: &TableRef,
    browse: Browse,
    image: ServerImage,
) -> (Vec<i64>, bool) {
    let key = ok(session.describe_table(table).await, "describing the table")
        .row_key()
        .unwrap_or_default();
    let checked = ok(browse.check(&MySqlDialect), "checking the browse");
    let sql = checked.sql(&MySqlDialect, table, &key);
    let rows = ok(run(session, &sql).await, &format!("{image}: {sql}"));
    let ids = rows
        .rows
        .iter()
        .map(|row| match row.first() {
            Some(DbValue::Int(id)) => *id,
            other => panic!("{image}: an id that is not an INT: {other:?}"),
        })
        .collect();
    (ids, rows.truncated)
}

async fn ids(session: &mut MySqlSession, image: ServerImage, filters: Vec<Filter>) -> Vec<i64> {
    let (mut ids, _) = ids_of(
        session,
        &items(),
        Browse {
            filters,
            ..browse()
        },
        image,
    )
    .await;
    ids.sort_unstable();
    ids
}

async fn row_keys(session: &mut MySqlSession, image: ServerImage) {
    let key = |name: &str| TableRef {
        database: "noila_browse".to_owned(),
        name: name.to_owned(),
    };
    let described = ok(session.describe_table(&key("items")).await, "items");
    assert_eq!(described.row_key(), Some(vec!["id".to_owned()]), "{image}");
    let described = ok(session.describe_table(&key("coded")).await, "coded");
    assert_eq!(
        described.row_key(),
        Some(vec!["code".to_owned()]),
        "{image}"
    );
    let described = ok(session.describe_table(&key("labels")).await, "labels");
    assert_eq!(described.row_key(), None, "{image}");
}

async fn operators(session: &mut MySqlSession, image: ServerImage) {
    use FilterOperator as Op;
    let number = |value: &str| Some(FilterValue::Number(value.to_owned()));
    let cases: Vec<(Filter, Vec<i64>)> = vec![
        (filter("grp", Op::Equal, number("3")), vec![6, 9]),
        (
            filter("grp", Op::NotEqual, number("1")),
            vec![3, 4, 6, 7, 9, 10],
        ),
        (filter("amount", Op::Less, number("0")), vec![2]),
        (filter("amount", Op::LessOrEqual, number("0")), vec![2, 3]),
        (filter("amount", Op::Greater, number("99")), vec![4, 6]),
        (
            filter("amount", Op::GreaterOrEqual, number("100")),
            vec![4, 6],
        ),
        (filter("note", Op::Contains, text("b")), vec![3, 5, 8, 11]),
        // NULL is neither like nor unlike a pattern.
        (
            filter("note", Op::NotContains, text("a")),
            vec![2, 4, 6, 7, 8, 9],
        ),
        (filter("note", Op::StartsWith, text("a")), vec![1, 3, 5, 11]),
        (filter("note", Op::EndsWith, text("!")), vec![6]),
        (filter("note", Op::IsNull, None), vec![10]),
        (
            filter("amount", Op::IsNotNull, None),
            vec![1, 2, 3, 4, 6, 7, 8, 9, 11],
        ),
        (filter("note", Op::Equal, text("")), vec![9]),
    ];
    for (case, expected) in cases {
        let what = format!("{image}: {case:?}");
        assert_eq!(ids(session, image, vec![case]).await, expected, "{what}");
    }
    // All filters must match, or any of them.
    let two = vec![
        filter("grp", Op::Equal, number("1")),
        filter("note", Op::StartsWith, text("a")),
    ];
    assert_eq!(ids(session, image, two.clone()).await, vec![1, 5, 11]);
    let (mut any, _) = ids_of(
        session,
        &items(),
        Browse {
            filters: two,
            match_any: true,
            ..browse()
        },
        image,
    )
    .await;
    any.sort_unstable();
    assert_eq!(any, vec![1, 2, 3, 5, 8, 11], "{image}");
}

/// Strings in `mode`: each literal is read as what it says, whatever the mode.
async fn strings(session: &mut MySqlSession, image: ServerImage, mode: &str) {
    use FilterOperator as Op;
    let what = format!("{image}, {mode}");
    let cases = [
        (Op::Equal, "it's", vec![2]),
        (Op::Equal, "a\\b", vec![3]),
        (Op::Contains, "\\", vec![3]),
        (Op::Equal, "x\ty", vec![7]),
        (Op::Equal, "Oʻzbekiston", vec![8]),
        // The wildcards and the escape character match only themselves.
        (Op::Contains, "%", vec![4]),
        (Op::Contains, "_", vec![5]),
        (Op::Contains, "!", vec![6]),
        (Op::Equal, "50% off", vec![4]),
        (Op::StartsWith, "a_", vec![5]),
        // "a_b" as a pattern would also find "axb".
        (Op::Equal, "a_b", vec![5]),
    ];
    for (operator, value, expected) in cases {
        assert_eq!(
            ids(session, image, vec![filter("note", operator, text(value))]).await,
            expected,
            "{what}: {operator:?} {value:?}"
        );
    }
}

async fn numbers_and_bytes(session: &mut MySqlSession, image: ServerImage) {
    use FilterOperator as Op;
    let number = |value: &str| Some(FilterValue::Number(value.to_owned()));
    let hex = |value: &str| Some(FilterValue::Hex(value.to_owned()));
    // As numbers, the two largest values are told apart, and so are 2^53 and 2^53 + 1.
    assert_eq!(
        ids(
            session,
            image,
            vec![filter("big", Op::Equal, number("18446744073709551615"))]
        )
        .await,
        vec![2],
        "{image}"
    );
    assert_eq!(
        ids(
            session,
            image,
            vec![filter("big", Op::Equal, number("9007199254740993"))]
        )
        .await,
        vec![5],
        "{image}"
    );
    assert_eq!(
        ids(
            session,
            image,
            vec![filter(
                "amount",
                Op::Equal,
                number("12345678901234567890.0123456789")
            )]
        )
        .await,
        vec![6],
        "{image}"
    );
    assert_eq!(
        ids(
            session,
            image,
            vec![filter("data", Op::Equal, hex("0xdeadBEEF"))]
        )
        .await,
        vec![2],
        "{image}"
    );
    assert_eq!(
        ids(session, image, vec![filter("data", Op::Equal, hex(""))]).await,
        vec![3],
        "{image}"
    );
    assert_eq!(
        ids(session, image, vec![filter("data", Op::Equal, hex("5C"))]).await,
        vec![5],
        "{image}"
    );
}

async fn condition(session: &mut MySqlSession, image: ServerImage) {
    let (mut found, _) = ids_of(
        session,
        &items(),
        Browse {
            filters: vec![filter(
                "grp",
                FilterOperator::NotEqual,
                Some(FilterValue::Number("3".to_owned())),
            )],
            condition: Some(
                "amount > 1 AND (note IS NULL OR note LIKE 'O%' OR `label` IN ('tab', \"plain\"))"
                    .to_owned(),
            ),
            ..browse()
        },
        image,
    )
    .await;
    found.sort_unstable();
    assert_eq!(found, vec![1, 7, 8], "{image}");
}

async fn sorting_and_pages(session: &mut MySqlSession, image: ServerImage) {
    let by = |column: &str, direction| SortKey {
        column: column.to_owned(),
        direction,
    };
    // Without a sort, the rows come in the key's order.
    let (all, truncated) = ids_of(session, &items(), browse(), image).await;
    assert_eq!(all, (1..=11).collect::<Vec<_>>(), "{image}");
    assert!(!truncated);
    // A descending sort with NULLs, which MySQL and MariaDB put last when descending.
    let (sorted, _) = ids_of(
        session,
        &items(),
        Browse {
            order: vec![by("amount", SortDirection::Descending)],
            ..browse()
        },
        image,
    )
    .await;
    assert_eq!(sorted, vec![6, 4, 11, 9, 8, 7, 1, 3, 2, 5, 10], "{image}");
    // A sort by `grp`, with ties, then by the key: pages of 3 hold each row once, in the full order.
    let order = vec![by("grp", SortDirection::Descending)];
    let (full, _) = ids_of(
        session,
        &items(),
        Browse {
            order: order.clone(),
            ..browse()
        },
        image,
    )
    .await;
    assert_eq!(full, vec![6, 9, 3, 4, 7, 10, 1, 2, 5, 8, 11], "{image}");
    let mut paged = Vec::new();
    for page in 0..4 {
        let (rows, _) = ids_of(
            session,
            &items(),
            Browse {
                order: order.clone(),
                limit: 3,
                offset: page * 3,
                ..browse()
            },
            image,
        )
        .await;
        paged.extend(rows);
    }
    assert_eq!(paged, full, "{image}");
    // A unique key of NOT NULL columns orders a table without a primary key.
    let coded = TableRef {
        database: "noila_browse".to_owned(),
        name: "coded".to_owned(),
    };
    let key = ok(session.describe_table(&coded).await, "coded")
        .row_key()
        .unwrap_or_default();
    let sql = ok(browse().check(&MySqlDialect), "coded").sql(&MySqlDialect, &coded, &key);
    assert_eq!(
        sql,
        "SELECT * FROM `noila_browse`.`coded` ORDER BY `code` LIMIT 1000 OFFSET 0"
    );
    let rows = ok(run(session, &sql).await, "coded");
    let codes: Vec<&DbValue> = rows.rows.iter().filter_map(|row| row.first()).collect();
    assert_eq!(
        codes,
        [
            &DbValue::Text("a".to_owned()),
            &DbValue::Text("b".to_owned()),
            &DbValue::Text("c".to_owned())
        ],
        "{image}"
    );
    // The view has no key, and is browsed without an ORDER BY.
    let labels = TableRef {
        database: "noila_browse".to_owned(),
        name: "labels".to_owned(),
    };
    let (mut viewed, _) = ids_of(session, &labels, browse(), image).await;
    viewed.sort_unstable();
    assert_eq!(viewed, (1..=11).collect::<Vec<_>>(), "{image}");
}
