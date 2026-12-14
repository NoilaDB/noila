//! Unit tests of how the servers' metadata answers become the core's types. The rows are the ones that MySQL
//! 8.0.46 and MariaDB 11.8.10 returned for `tests/sql/noila_meta.sql` (ADR-0024); `tests/int_metadata.rs` checks
//! the same against the servers.

use mysql_async::Value;
use noila_core::{
    ColumnDefault, ColumnDescription, DbError, ForeignKeyDescription, IndexPart, ObjectKind,
    ObjectRef, ServerError, ServerFlavor, ServerInfo, ServerVersion, TableRef,
};

use super::*;

fn column_row(
    name: &str,
    column_type: &str,
    nullable: bool,
    default: Option<&str>,
    extra: &str,
    generation_expression: Option<&str>,
) -> ColumnRow {
    ColumnRow {
        name: name.to_owned(),
        column_type: column_type.to_owned(),
        is_nullable: if nullable { "YES" } else { "NO" }.to_owned(),
        default: default.map(str::to_owned),
        extra: extra.to_owned(),
        generation_expression: generation_expression.map(str::to_owned),
    }
}

fn value(text: &str) -> Option<ColumnDefault> {
    Some(ColumnDefault::Value(text.to_owned()))
}

fn expression(sql: &str) -> Option<ColumnDefault> {
    Some(ColumnDefault::Expression(sql.to_owned()))
}

/// The columns of `noila_meta.customers` as MySQL reports them, with what each must become.
fn mysql_columns() -> Vec<(ColumnRow, Option<ColumnDefault>)> {
    vec![
        (
            column_row("id", "int", false, None, "auto_increment", Some("")),
            None,
        ),
        (
            column_row("email", "varchar(255)", false, None, "", Some("")),
            None,
        ),
        (
            column_row("name", "varchar(100)", true, None, "", Some("")),
            Some(ColumnDefault::Null),
        ),
        (
            column_row(
                "status",
                "enum('active','blocked')",
                false,
                Some("active"),
                "",
                Some(""),
            ),
            value("active"),
        ),
        (
            column_row(
                "note",
                "varchar(50)",
                true,
                Some("it's a \\ \"note\""),
                "",
                Some(""),
            ),
            value("it's a \\ \"note\""),
        ),
        (
            column_row(
                "multi",
                "varchar(20)",
                true,
                Some("a\nb\tc\0d\re"),
                "",
                Some(""),
            ),
            value("a\nb\tc\0d\re"),
        ),
        (
            column_row("empty_note", "varchar(10)", false, Some(""), "", Some("")),
            value(""),
        ),
        (
            column_row("null_text", "varchar(10)", true, Some("NULL"), "", Some("")),
            value("NULL"),
        ),
        (
            column_row("score", "decimal(5,2)", false, Some("1.50"), "", Some("")),
            value("1.50"),
        ),
        (
            column_row("rank_no", "int", true, Some("-3"), "", Some("")),
            value("-3"),
        ),
        (
            column_row("flags", "bit(3)", false, Some("b'101'"), "", Some("")),
            value("b'101'"),
        ),
        (
            column_row("code", "varbinary(4)", true, Some("0x7a7b"), "", Some("")),
            value("0x7A7B"),
        ),
        (
            column_row(
                "created_at",
                "timestamp",
                false,
                Some("CURRENT_TIMESTAMP"),
                "DEFAULT_GENERATED",
                Some(""),
            ),
            expression("CURRENT_TIMESTAMP"),
        ),
        (
            column_row(
                "changed_at",
                "datetime(3)",
                true,
                Some("CURRENT_TIMESTAMP(3)"),
                "DEFAULT_GENERATED on update CURRENT_TIMESTAMP(3)",
                Some(""),
            ),
            expression("CURRENT_TIMESTAMP(3)"),
        ),
        (
            column_row(
                "token",
                "char(36)",
                false,
                Some("uuid()"),
                "DEFAULT_GENERATED",
                Some(""),
            ),
            expression("uuid()"),
        ),
        (
            column_row(
                "email_domain",
                "varchar(255)",
                true,
                None,
                "VIRTUAL GENERATED",
                Some("substring_index(`email`,_utf8mb4\\'@\\',-(1))"),
            ),
            None,
        ),
        (
            column_row("bio", "text", true, None, "", Some("")),
            Some(ColumnDefault::Null),
        ),
    ]
}

/// The same columns as MariaDB reports them.
fn mariadb_columns() -> Vec<(ColumnRow, Option<ColumnDefault>)> {
    vec![
        (
            column_row("id", "int(11)", false, None, "auto_increment", None),
            None,
        ),
        (
            column_row("email", "varchar(255)", false, None, "", None),
            None,
        ),
        (
            column_row("name", "varchar(100)", true, Some("NULL"), "", None),
            Some(ColumnDefault::Null),
        ),
        (
            column_row(
                "status",
                "enum('active','blocked')",
                false,
                Some("'active'"),
                "",
                None,
            ),
            value("active"),
        ),
        (
            column_row(
                "note",
                "varchar(50)",
                true,
                Some("'it''s a \\\\ \"note\"'"),
                "",
                None,
            ),
            value("it's a \\ \"note\""),
        ),
        (
            column_row(
                "multi",
                "varchar(20)",
                true,
                Some("'a\\nb\tc\\0d\\re'"),
                "",
                None,
            ),
            value("a\nb\tc\0d\re"),
        ),
        (
            column_row("empty_note", "varchar(10)", false, Some("''"), "", None),
            value(""),
        ),
        (
            column_row("null_text", "varchar(10)", true, Some("'NULL'"), "", None),
            value("NULL"),
        ),
        (
            column_row("score", "decimal(5,2)", false, Some("1.50"), "", None),
            value("1.50"),
        ),
        (
            column_row("rank_no", "int(11)", true, Some("-3"), "", None),
            value("-3"),
        ),
        (
            column_row("flags", "bit(3)", false, Some("b'101'"), "", None),
            value("b'101'"),
        ),
        (
            column_row("code", "varbinary(4)", true, Some("x'7a7b'"), "", None),
            value("0x7A7B"),
        ),
        (
            column_row(
                "created_at",
                "timestamp",
                false,
                Some("current_timestamp()"),
                "",
                None,
            ),
            expression("current_timestamp()"),
        ),
        (
            column_row(
                "changed_at",
                "datetime(3)",
                true,
                Some("current_timestamp(3)"),
                "on update current_timestamp(3)",
                None,
            ),
            expression("current_timestamp(3)"),
        ),
        (
            column_row("token", "char(36)", false, Some("uuid()"), "", None),
            expression("uuid()"),
        ),
        (
            column_row(
                "email_domain",
                "varchar(255)",
                true,
                Some("NULL"),
                "VIRTUAL GENERATED",
                Some("substring_index(`email`,'@',-1)"),
            ),
            None,
        ),
        (
            column_row("bio", "text", true, Some("NULL"), "", None),
            Some(ColumnDefault::Null),
        ),
    ]
}

fn described(
    flavor: ServerFlavor,
    columns: Vec<(ColumnRow, Option<ColumnDefault>)>,
) -> Vec<(ColumnDescription, Option<ColumnDefault>)> {
    columns
        .into_iter()
        .map(|(row, expected)| (row.describe(flavor), expected))
        .collect()
}

#[test]
fn mysql_defaults_tell_no_default_from_null_and_values_from_expressions() {
    for (column, expected) in described(ServerFlavor::MySql, mysql_columns()) {
        assert_eq!(column.default, expected, "{}", column.name);
    }
}

#[test]
fn mariadb_defaults_are_unquoted_and_unescaped() {
    for (column, expected) in described(ServerFlavor::MariaDb, mariadb_columns()) {
        assert_eq!(column.default, expected, "{}", column.name);
    }
}

#[test]
fn both_servers_describe_the_same_columns_alike() {
    let mysql = described(ServerFlavor::MySql, mysql_columns());
    let mariadb = described(ServerFlavor::MariaDb, mariadb_columns());
    assert_eq!(mysql.len(), mariadb.len());
    for ((mysql, _), (mariadb, _)) in mysql.iter().zip(&mariadb) {
        assert_eq!(mysql.name, mariadb.name);
        assert_eq!(mysql.nullable, mariadb.nullable, "{}", mysql.name);
        assert_eq!(
            mysql.auto_increment, mariadb.auto_increment,
            "{}",
            mysql.name
        );
        assert_eq!(mysql.generated, mariadb.generated, "{}", mysql.name);
        // Expressions stay as each server writes them; everything else is the same.
        if !matches!(mysql.default, Some(ColumnDefault::Expression(_))) {
            assert_eq!(mysql.default, mariadb.default, "{}", mysql.name);
        }
    }
}

#[test]
fn auto_increment_and_generated_columns_have_no_default() {
    for flavor in [ServerFlavor::MySql, ServerFlavor::MariaDb] {
        let columns = match flavor {
            ServerFlavor::MySql => mysql_columns(),
            ServerFlavor::MariaDb => mariadb_columns(),
        };
        let columns: Vec<ColumnDescription> = described(flavor, columns)
            .into_iter()
            .map(|(column, _)| column)
            .collect();
        let id = &columns[0];
        assert!(
            id.auto_increment && !id.generated && !id.nullable,
            "{flavor:?}"
        );
        let email_domain = columns
            .iter()
            .find(|column| column.name == "email_domain")
            .map(|column| (column.generated, column.auto_increment, column.nullable));
        assert_eq!(email_domain, Some((true, false, true)), "{flavor:?}");
        let others = columns
            .iter()
            .filter(|column| column.auto_increment || column.generated)
            .count();
        assert_eq!(others, 2, "{flavor:?}");
    }
}

#[test]
fn a_mysql_default_generated_word_is_not_a_generated_column() {
    let column = column_row(
        "created_at",
        "timestamp",
        false,
        Some("CURRENT_TIMESTAMP"),
        "DEFAULT_GENERATED",
        Some(""),
    )
    .describe(ServerFlavor::MySql);
    assert!(!column.generated && !column.auto_increment);
}

#[test]
fn mariadb_unescapes_what_its_column_defaults_escape() {
    assert_eq!(unescape_mariadb("it''s"), "it's");
    assert_eq!(unescape_mariadb("a\\\\b"), "a\\b");
    assert_eq!(
        unescape_mariadb("\\n\\r\\0\\t\\Z\\b"),
        "\n\r\0\t\u{1a}\u{8}"
    );
    assert_eq!(unescape_mariadb("\\'\\\""), "'\"");
    assert_eq!(unescape_mariadb("tab\there"), "tab\there");
    assert_eq!(unescape_mariadb("end\\"), "end\\");
    assert_eq!(unescape_mariadb("Oʻzbek ''😀''"), "Oʻzbek '😀'");
}

#[test]
fn mariadb_numbers_bits_and_hex_are_values_and_the_rest_expressions() {
    for number in ["0", "-3", "+7", "1.50", ".5", "5.", "1e10", "-2.5E-3"] {
        assert_eq!(
            mariadb_default(number),
            ColumnDefault::Value(number.to_owned()),
            "{number}"
        );
    }
    assert_eq!(
        mariadb_default("b'101'"),
        ColumnDefault::Value("b'101'".to_owned())
    );
    assert_eq!(
        mariadb_default("x'00FF'"),
        ColumnDefault::Value("0x00FF".to_owned())
    );
    assert_eq!(
        mariadb_default("x''"),
        ColumnDefault::Value("0x".to_owned())
    );
    for sql in [
        "current_timestamp()",
        "uuid()",
        "1 + 1",
        "-",
        ".",
        "1e",
        "1.2.3",
        "e5",
        "0x10",
        "b'102'",
        "'unclosed",
        "null",
    ] {
        assert_eq!(
            mariadb_default(sql),
            ColumnDefault::Expression(sql.to_owned()),
            "{sql}"
        );
    }
    assert_eq!(mariadb_default("NULL"), ColumnDefault::Null);
    assert_eq!(
        mariadb_default("'NULL'"),
        ColumnDefault::Value("NULL".to_owned())
    );
}

#[test]
fn binary_defaults_come_in_one_hex_notation_on_every_server() {
    // MySQL 0x7a7b, MariaDB 11.x x'7a7b', MariaDB 10.11 the bytes as a string.
    for (flavor, reported) in [
        (ServerFlavor::MySql, "0x7a7b"),
        (ServerFlavor::MySql, "0x7A7B"),
        (ServerFlavor::MariaDb, "x'7a7b'"),
        (ServerFlavor::MariaDb, "'z{'"),
    ] {
        for column_type in ["varbinary(4)", "binary(2)", "blob", "LONGBLOB", "tinyblob"] {
            let column =
                column_row("code", column_type, true, Some(reported), "", None).describe(flavor);
            assert_eq!(
                column.default,
                value("0x7A7B"),
                "{flavor:?} {reported} {column_type}"
            );
        }
    }
    // Text columns keep their text, even text that looks like hex.
    for column_type in ["varchar(10)", "char(4)", "text", "binary_like"] {
        let column = column_row("code", column_type, true, Some("0x7a7b"), "", Some(""))
            .describe(ServerFlavor::MySql);
        assert_eq!(column.default, value("0x7a7b"), "{column_type}");
    }
    let empty = column_row("code", "varbinary(4)", true, Some("''"), "", None)
        .describe(ServerFlavor::MariaDb);
    assert_eq!(empty.default, value("0x"));
    let null = column_row("code", "varbinary(4)", true, Some("NULL"), "", None)
        .describe(ServerFlavor::MariaDb);
    assert_eq!(null.default, Some(ColumnDefault::Null));
    let expression =
        column_row("code", "blob", true, Some("uuid()"), "", None).describe(ServerFlavor::MariaDb);
    assert_eq!(
        expression.default,
        Some(ColumnDefault::Expression("uuid()".to_owned()))
    );
}

#[test]
fn each_table_type_belongs_to_one_kind_or_none() {
    use ObjectKind::{Table, View};
    use ServerFlavor::{MariaDb, MySql};
    let cases = [
        (MySql, "BASE TABLE", Some(Table)),
        (MariaDb, "BASE TABLE", Some(Table)),
        (MariaDb, "SYSTEM VERSIONED", Some(Table)),
        (MySql, "VIEW", Some(View)),
        (MariaDb, "VIEW", Some(View)),
        (MySql, "SYSTEM VIEW", Some(View)),
        (MariaDb, "SYSTEM VIEW", Some(Table)),
        (MariaDb, "SEQUENCE", None),
        (MariaDb, "TEMPORARY", None),
        (MySql, "something new", None),
    ];
    for (flavor, table_type, kind) in cases {
        assert_eq!(
            table_kind(flavor, table_type),
            kind,
            "{flavor:?} {table_type}"
        );
    }
}

#[test]
fn only_the_servers_own_databases_are_system_databases() {
    for name in ["information_schema", "mysql", "performance_schema", "sys"] {
        assert!(is_system_database(name), "{name}");
    }
    for name in ["noila_fixture", "MYSQL", "sys2", "", "information_schema "] {
        assert!(!is_system_database(name), "{name}");
    }
}

#[test]
fn names_sort_case_insensitively_then_exactly() {
    let mut names = vec!["b", "B", "a", "A", "Ўзбек", "oʻzbek", "ab", "_x"];
    sort_by_name(&mut names, |name| name);
    assert_eq!(names, ["_x", "A", "a", "ab", "B", "b", "oʻzbek", "Ўзбек"]);
}

fn index_row(
    index: &str,
    non_unique: i64,
    position: u32,
    column: Option<&str>,
    prefix_length: Option<u32>,
    collation: Option<&str>,
    expression: Option<&str>,
) -> IndexRow {
    IndexRow {
        index: index.to_owned(),
        non_unique,
        position,
        column: column.map(str::to_owned),
        prefix_length,
        collation: collation.map(str::to_owned),
        expression: expression.map(str::to_owned),
    }
}

#[test]
fn indexes_come_primary_first_then_by_name_with_their_parts_in_order() {
    // Out of order on purpose: the driver must not depend on the server's order.
    let rows = vec![
        index_row(
            "customers_status_created",
            1,
            2,
            Some("created_at"),
            None,
            Some("D"),
            None,
        ),
        index_row("PRIMARY", 0, 1, Some("id"), None, Some("A"), None),
        index_row(
            "customers_email_lower",
            1,
            1,
            None,
            None,
            Some("A"),
            Some("lower(`email`)"),
        ),
        index_row(
            "customers_status_created",
            1,
            1,
            Some("status"),
            None,
            Some("A"),
            None,
        ),
        index_row(
            "customers_name_prefix",
            1,
            1,
            Some("name"),
            Some(10),
            Some("A"),
            None,
        ),
        index_row(
            "customers_email",
            0,
            1,
            Some("email"),
            None,
            Some("A"),
            None,
        ),
        index_row("customers_body", 1, 1, Some("bio"), None, None, None),
    ];
    let indexes = indexes(rows).unwrap();
    let names: Vec<&str> = indexes.iter().map(|index| index.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "PRIMARY",
            "customers_body",
            "customers_email",
            "customers_email_lower",
            "customers_name_prefix",
            "customers_status_created"
        ]
    );
    let flags: Vec<(bool, bool)> = indexes
        .iter()
        .map(|index| (index.primary, index.unique))
        .collect();
    assert_eq!(
        flags,
        [
            (true, true),
            (false, false),
            (false, true),
            (false, false),
            (false, false),
            (false, false)
        ]
    );
    let column = |name: &str, prefix_length: Option<u32>, descending: bool| IndexPart::Column {
        name: name.to_owned(),
        prefix_length,
        descending,
    };
    assert_eq!(indexes[0].parts, [column("id", None, false)]);
    assert_eq!(indexes[1].parts, [column("bio", None, false)]);
    assert_eq!(
        indexes[3].parts,
        [IndexPart::Expression {
            sql: "lower(`email`)".to_owned(),
            descending: false
        }]
    );
    assert_eq!(indexes[4].parts, [column("name", Some(10), false)]);
    assert_eq!(
        indexes[5].parts,
        [
            column("status", None, false),
            column("created_at", None, true)
        ]
    );
}

#[test]
fn an_index_part_without_a_column_or_an_expression_is_an_error() {
    let rows = vec![index_row("broken", 1, 1, None, None, Some("A"), None)];
    assert!(matches!(indexes(rows), Err(DbError::Driver { .. })));
    assert_eq!(indexes(Vec::new()).unwrap(), []);
}

#[test]
fn only_the_index_named_primary_is_the_primary_key() {
    let rows = vec![
        index_row(
            "primary_contact",
            0,
            1,
            Some("email"),
            None,
            Some("A"),
            None,
        ),
        index_row("PRIMARY", 0, 1, Some("id"), None, Some("A"), None),
    ];
    let indexes = indexes(rows).unwrap();
    let primary: Vec<(&str, bool)> = indexes
        .iter()
        .map(|index| (index.name.as_str(), index.primary))
        .collect();
    assert_eq!(primary, [("PRIMARY", true), ("primary_contact", false)]);
}

fn key_row(
    constraint: &str,
    column: &str,
    position: u32,
    table: (&str, &str),
    referenced: &str,
) -> ForeignKeyRow {
    ForeignKeyRow {
        constraint: constraint.to_owned(),
        column: column.to_owned(),
        position,
        referenced_database: table.0.to_owned(),
        referenced_table: table.1.to_owned(),
        referenced_column: referenced.to_owned(),
    }
}

#[test]
fn foreign_keys_come_by_name_with_their_columns_in_key_order() {
    let rows = vec![
        key_row(
            "order_lines_order",
            "number",
            2,
            ("noila_meta", "orders"),
            "number",
        ),
        key_row(
            "links_texts",
            "texts_id",
            1,
            ("noila_fixture", "texts"),
            "id",
        ),
        key_row(
            "order_lines_order",
            "customer_id",
            1,
            ("noila_meta", "orders"),
            "customer_id",
        ),
    ];
    let keys = foreign_keys(rows);
    assert_eq!(
        keys,
        [
            ForeignKeyDescription {
                name: "links_texts".to_owned(),
                columns: vec!["texts_id".to_owned()],
                referenced_table: TableRef {
                    database: "noila_fixture".to_owned(),
                    name: "texts".to_owned(),
                },
                referenced_columns: vec!["id".to_owned()],
            },
            ForeignKeyDescription {
                name: "order_lines_order".to_owned(),
                columns: vec!["customer_id".to_owned(), "number".to_owned()],
                referenced_table: TableRef {
                    database: "noila_meta".to_owned(),
                    name: "orders".to_owned(),
                },
                referenced_columns: vec!["customer_id".to_owned(), "number".to_owned()],
            },
        ]
    );
}

fn server(flavor: ServerFlavor, version: ServerVersion) -> ServerInfo {
    ServerInfo {
        flavor,
        version,
        version_text: String::new(),
        session_time_zone: "SYSTEM".to_owned(),
    }
}

#[test]
fn index_expressions_are_read_only_where_the_server_has_them() {
    let cases = [
        (ServerFlavor::MySql, ServerVersion::new(8, 0, 12), false),
        (ServerFlavor::MySql, ServerVersion::new(8, 0, 13), true),
        (ServerFlavor::MySql, ServerVersion::new(8, 4, 13), true),
        (ServerFlavor::MariaDb, ServerVersion::new(11, 8, 10), false),
    ];
    for (flavor, version, expressions) in cases {
        let query = indexes_query(&server(flavor, version));
        assert_eq!(
            query.contains("EXPRESSION"),
            expressions,
            "{flavor:?} {version:?}"
        );
        assert!(query.contains("SUB_PART") && query.contains("COLLATION"));
    }
}

fn object(kind: ObjectKind, database: &str, name: &str) -> ObjectRef {
    ObjectRef {
        database: database.to_owned(),
        name: name.to_owned(),
        kind,
    }
}

#[test]
fn ddl_statements_quote_both_names_and_name_their_result_column() {
    let cases = [
        (ObjectKind::Table, "SHOW CREATE TABLE", "Create Table"),
        (ObjectKind::View, "SHOW CREATE VIEW", "Create View"),
        (
            ObjectKind::Procedure,
            "SHOW CREATE PROCEDURE",
            "Create Procedure",
        ),
        (
            ObjectKind::Function,
            "SHOW CREATE FUNCTION",
            "Create Function",
        ),
        (
            ObjectKind::Trigger,
            "SHOW CREATE TRIGGER",
            "SQL Original Statement",
        ),
        (ObjectKind::Event, "SHOW CREATE EVENT", "Create Event"),
    ];
    for (kind, statement, column) in cases {
        let (sql, result_column) = ddl_statement(&object(kind, "shop`s", "oʻquvchi `ism` \"x\""));
        assert_eq!(
            sql,
            format!("{statement} `shop``s`.`oʻquvchi ``ism`` \"x\"`")
        );
        assert_eq!(result_column, column);
    }
}

#[test]
fn objects_are_named_with_their_kind_and_quoted_names() {
    assert_eq!(
        describe_object(ObjectKind::Procedure, "shop", "re`fund"),
        "procedure `shop`.`re``fund`"
    );
    assert_eq!(describe_database("a`b"), "database `a``b`");
}

fn server_error(code: &str) -> DbError {
    DbError::Server(ServerError {
        code: code.to_owned(),
        sql_state: Some("42S02".to_owned()),
        message: "message".to_owned(),
        position: None,
    })
}

#[test]
fn only_the_servers_not_found_errors_become_object_not_found() {
    for code in ["1049", "1146", "1305", "1347", "1360", "1539"] {
        assert_eq!(
            not_found(server_error(code), || "table `a`.`b`".to_owned()),
            DbError::ObjectNotFound {
                object: "table `a`.`b`".to_owned()
            },
            "{code}"
        );
    }
    for code in ["1142", "1227", "1044", "1064"] {
        assert_eq!(
            not_found(server_error(code), String::new),
            server_error(code),
            "{code}"
        );
    }
    assert_eq!(
        not_found(DbError::SessionClosed, String::new),
        DbError::SessionClosed
    );
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn the_ddl_is_read_from_its_named_column() {
    let procedure = object(ObjectKind::Procedure, "noila_meta", "customer_count");
    let columns = names(&[
        "Procedure",
        "sql_mode",
        "Create Procedure",
        "character_set_client",
    ]);
    let values = |definition: Value| {
        vec![
            Some(Value::Bytes(b"customer_count".to_vec())),
            Some(Value::Bytes(b"STRICT_TRANS_TABLES".to_vec())),
            Some(definition),
            Some(Value::Bytes(b"utf8mb4".to_vec())),
        ]
    };
    let ddl = ddl_from_values(
        &columns,
        values(Value::Bytes("CREATE PROCEDURE `oʻ`()".as_bytes().to_vec())),
        "Create Procedure",
        &procedure,
    );
    assert_eq!(ddl, Ok("CREATE PROCEDURE `oʻ`()".to_owned()));
    assert_eq!(
        ddl_from_values(
            &columns,
            values(Value::NULL),
            "Create Procedure",
            &procedure
        ),
        Err(DbError::DefinitionHidden {
            object: "procedure `noila_meta`.`customer_count`".to_owned()
        })
    );
    assert!(matches!(
        ddl_from_values(
            &columns,
            values(Value::Bytes(vec![0xff])),
            "Create Procedure",
            &procedure
        ),
        Err(DbError::Driver { .. })
    ));
    assert!(matches!(
        ddl_from_values(
            &columns,
            values(Value::Int(1)),
            "Create Procedure",
            &procedure
        ),
        Err(DbError::Driver { .. })
    ));
    assert!(matches!(
        ddl_from_values(&columns, values(Value::NULL), "Create Function", &procedure),
        Err(DbError::Driver { .. })
    ));
}

#[test]
fn a_view_asked_for_as_a_table_is_not_found() {
    let columns = names(&[
        "View",
        "Create View",
        "character_set_client",
        "collation_connection",
    ]);
    let values = vec![
        Some(Value::Bytes(b"active_customers".to_vec())),
        Some(Value::Bytes(b"CREATE VIEW ...".to_vec())),
        None,
        None,
    ];
    assert_eq!(
        ddl_from_values(
            &columns,
            values.clone(),
            "Create Table",
            &object(ObjectKind::Table, "noila_meta", "active_customers")
        ),
        Err(DbError::ObjectNotFound {
            object: "table `noila_meta`.`active_customers`".to_owned()
        })
    );
    assert_eq!(
        ddl_from_values(
            &columns,
            values,
            "Create View",
            &object(ObjectKind::View, "noila_meta", "active_customers")
        ),
        Ok("CREATE VIEW ...".to_owned())
    );
}

#[test]
fn routine_kinds_have_a_routine_type_and_the_others_none() {
    assert_eq!(routine_type(ObjectKind::Procedure), Some("PROCEDURE"));
    assert_eq!(routine_type(ObjectKind::Function), Some("FUNCTION"));
    for kind in [
        ObjectKind::Table,
        ObjectKind::View,
        ObjectKind::Trigger,
        ObjectKind::Event,
    ] {
        assert_eq!(routine_type(kind), None, "{kind:?}");
    }
}
