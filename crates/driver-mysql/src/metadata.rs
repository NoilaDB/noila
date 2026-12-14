//! Metadata on MySQL and MariaDB: the SQL that reads it, and how each server's answers become the core's
//! metadata types (T2.7, ADR-0024). The two servers report several things differently, above all column
//! defaults; everything here returns one form for both.

use std::cmp::Ordering;

use mysql_async::{FromRowError, Row, Value, from_row_opt};
use noila_core::{
    ColumnDefault, ColumnDescription, DbError, ForeignKeyDescription, IndexDescription, IndexPart,
    ObjectKind, ObjectRef, ServerFlavor, ServerInfo, SqlDialect, TableRef,
};

use crate::MySqlDialect;

#[cfg(test)]
mod tests;

/// The databases that the server itself uses, on MySQL and MariaDB.
const SYSTEM_DATABASES: [&str; 4] = ["information_schema", "mysql", "performance_schema", "sys"];

/// Server errors that mean that an object, or its database, does not exist or is not visible. The numbers are
/// the same on MySQL and MariaDB.
const NOT_FOUND_ERRORS: [&str; 6] = [
    "1049", // ER_BAD_DB_ERROR: unknown database (MySQL; MariaDB says 1146)
    "1146", // ER_NO_SUCH_TABLE
    "1305", // ER_SP_DOES_NOT_EXIST: procedure or function
    "1347", // ER_WRONG_OBJECT: SHOW CREATE VIEW on a table
    "1360", // ER_TRG_DOES_NOT_EXIST
    "1539", // ER_EVENT_DOES_NOT_EXIST
];

pub(crate) const DATABASES: &str = "SELECT SCHEMA_NAME FROM information_schema.SCHEMATA";

pub(crate) const DATABASE_EXISTS: &str =
    "SELECT COUNT(*) FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = ?";

/// Tables and views together: which of them a kind lists depends on the flavor ([`table_kind`]).
pub(crate) const TABLES: &str =
    "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES WHERE TABLE_SCHEMA = ?";

pub(crate) const ROUTINES: &str = "SELECT ROUTINE_NAME FROM information_schema.ROUTINES \
     WHERE ROUTINE_SCHEMA = ? AND ROUTINE_TYPE = ?";

pub(crate) const TRIGGERS: &str =
    "SELECT TRIGGER_NAME FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA = ?";

pub(crate) const EVENTS: &str =
    "SELECT EVENT_NAME FROM information_schema.EVENTS WHERE EVENT_SCHEMA = ?";

pub(crate) const COLUMNS: &str = "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_DEFAULT, EXTRA, \
     GENERATION_EXPRESSION FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? \
     ORDER BY ORDINAL_POSITION";

/// MySQL 8.0.13 and later: with the expressions of functional key parts.
const INDEXES_WITH_EXPRESSIONS: &str = "SELECT INDEX_NAME, NON_UNIQUE, SEQ_IN_INDEX, COLUMN_NAME, SUB_PART, \
     COLLATION, EXPRESSION FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?";

/// MariaDB and older MySQL, which have no `EXPRESSION` column.
const INDEXES: &str = "SELECT INDEX_NAME, NON_UNIQUE, SEQ_IN_INDEX, COLUMN_NAME, SUB_PART, COLLATION, NULL \
     FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?";

pub(crate) const FOREIGN_KEYS: &str = "SELECT CONSTRAINT_NAME, COLUMN_NAME, ORDINAL_POSITION, \
     REFERENCED_TABLE_SCHEMA, REFERENCED_TABLE_NAME, REFERENCED_COLUMN_NAME \
     FROM information_schema.KEY_COLUMN_USAGE \
     WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND REFERENCED_TABLE_NAME IS NOT NULL";

/// Whether `name` is a database that the server itself uses.
pub(crate) fn is_system_database(name: &str) -> bool {
    SYSTEM_DATABASES.contains(&name)
}

/// The order of every list: by name case-insensitively, then by exact name, so that it is the same on every
/// server whatever the collation of `information_schema`.
pub(crate) fn name_order(left: &str, right: &str) -> Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

/// Sorts `items` by the name that `name` gives, in [`name_order`].
pub(crate) fn sort_by_name<T>(items: &mut [T], name: impl Fn(&T) -> &str) {
    items.sort_by(|left, right| name_order(name(left), name(right)));
}

/// The kind that a row of `information_schema.TABLES` belongs to, by its `TABLE_TYPE`, or `None` for types that
/// are not listed: MariaDB's `SEQUENCE` and `TEMPORARY` (KI-30).
///
/// `SYSTEM VIEW`, the tables of `information_schema`, are views on MySQL, where `SHOW CREATE VIEW` works, and
/// tables on MariaDB, where only `SHOW CREATE TABLE` does.
pub(crate) fn table_kind(flavor: ServerFlavor, table_type: &str) -> Option<ObjectKind> {
    match (table_type, flavor) {
        ("BASE TABLE" | "SYSTEM VERSIONED", _) | ("SYSTEM VIEW", ServerFlavor::MariaDb) => {
            Some(ObjectKind::Table)
        }
        ("VIEW", _) | ("SYSTEM VIEW", ServerFlavor::MySql) => Some(ObjectKind::View),
        _ => None,
    }
}

/// The index query for this server.
pub(crate) fn indexes_query(server: &ServerInfo) -> &'static str {
    if server.is_at_least(
        ServerFlavor::MySql,
        noila_core::ServerVersion::new(8, 0, 13),
    ) {
        INDEXES_WITH_EXPRESSIONS
    } else {
        INDEXES
    }
}

/// The `ROUTINE_TYPE` of a routine kind.
pub(crate) fn routine_type(kind: ObjectKind) -> Option<&'static str> {
    match kind {
        ObjectKind::Procedure => Some("PROCEDURE"),
        ObjectKind::Function => Some("FUNCTION"),
        ObjectKind::Table | ObjectKind::View | ObjectKind::Trigger | ObjectKind::Event => None,
    }
}

/// The statement that shows the DDL of `object`, and the name of the result column that holds it.
pub(crate) fn ddl_statement(object: &ObjectRef) -> (String, &'static str) {
    let (keyword, column) = match object.kind {
        ObjectKind::Table => ("TABLE", "Create Table"),
        ObjectKind::View => ("VIEW", "Create View"),
        ObjectKind::Procedure => ("PROCEDURE", "Create Procedure"),
        ObjectKind::Function => ("FUNCTION", "Create Function"),
        ObjectKind::Trigger => ("TRIGGER", "SQL Original Statement"),
        ObjectKind::Event => ("EVENT", "Create Event"),
    };
    let dialect = MySqlDialect;
    let sql = format!(
        "SHOW CREATE {keyword} {}.{}",
        dialect.quote_identifier(&object.database),
        dialect.quote_identifier(&object.name)
    );
    (sql, column)
}

/// How errors and messages name an object: "table `shop`.`orders`".
pub(crate) fn describe_object(kind: ObjectKind, database: &str, name: &str) -> String {
    let word = match kind {
        ObjectKind::Table => "table",
        ObjectKind::View => "view",
        ObjectKind::Procedure => "procedure",
        ObjectKind::Function => "function",
        ObjectKind::Trigger => "trigger",
        ObjectKind::Event => "event",
    };
    let dialect = MySqlDialect;
    format!(
        "{word} {}.{}",
        dialect.quote_identifier(database),
        dialect.quote_identifier(name)
    )
}

/// How errors name a database: "database `shop`".
pub(crate) fn describe_database(name: &str) -> String {
    format!("database {}", MySqlDialect.quote_identifier(name))
}

/// `error`, or [`DbError::ObjectNotFound`] for `object` if the server said that it does not exist.
pub(crate) fn not_found(error: DbError, object: impl FnOnce() -> String) -> DbError {
    match &error {
        DbError::Server(server) if NOT_FOUND_ERRORS.contains(&server.code.as_str()) => {
            DbError::ObjectNotFound { object: object() }
        }
        _ => error,
    }
}

/// The DDL in the result row of `SHOW CREATE`, from the column named `column`.
pub(crate) fn ddl_from_row(row: Row, column: &str, object: &ObjectRef) -> Result<String, DbError> {
    let names: Vec<String> = row
        .columns_ref()
        .iter()
        .map(|each| each.name_str().into_owned())
        .collect();
    let values = row.unwrap_raw();
    ddl_from_values(&names, values, column, object)
}

/// [`ddl_from_row`] on the row's column names and values.
pub(crate) fn ddl_from_values(
    names: &[String],
    mut values: Vec<Option<Value>>,
    column: &str,
    object: &ObjectRef,
) -> Result<String, DbError> {
    let describe = || describe_object(object.kind, &object.database, &object.name);
    let Some(index) = names.iter().position(|name| name == column) else {
        // SHOW CREATE TABLE on a view answers with the view's columns: the object is not a table.
        if object.kind == ObjectKind::Table && names.iter().any(|name| name == "Create View") {
            return Err(DbError::ObjectNotFound { object: describe() });
        }
        return Err(DbError::Driver {
            message: format!("the server's answer for {} has no \"{column}\"", describe()),
        });
    };
    match values.get_mut(index).and_then(Option::take) {
        // MariaDB 10.11 writes a binary default's bytes into the statement as they are (KI-32). They are not
        // replaced, because a changed statement would create a different default.
        Some(Value::Bytes(bytes)) => String::from_utf8(bytes).map_err(|_| DbError::Driver {
            message: format!(
                "the server's definition of {} contains bytes that are not UTF-8 text, such as a binary \
                 default, so it cannot be shown",
                describe()
            ),
        }),
        // The server shows a routine to a user who may run it, but hides its body without more privileges.
        Some(Value::NULL) => Err(DbError::DefinitionHidden { object: describe() }),
        _ => Err(DbError::Driver {
            message: format!("the definition of {} is not text", describe()),
        }),
    }
}

/// Converts a row, without the panic of `mysql_async`'s own conversion.
pub(crate) fn convert<T: mysql_async::prelude::FromRow>(
    row: Row,
    what: &str,
) -> Result<T, DbError> {
    from_row_opt(row).map_err(|FromRowError(_)| DbError::Driver {
        message: format!("a row of {what} has unexpected values"),
    })
}

/// A row of `information_schema.COLUMNS`, as [`COLUMNS`] selects it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ColumnRow {
    pub(crate) name: String,
    pub(crate) column_type: String,
    pub(crate) is_nullable: String,
    pub(crate) default: Option<String>,
    pub(crate) extra: String,
    pub(crate) generation_expression: Option<String>,
}

impl ColumnRow {
    pub(crate) fn from_row(row: Row) -> Result<Self, DbError> {
        let (name, column_type, is_nullable, default, extra, generation_expression) =
            convert(row, "information_schema.COLUMNS")?;
        Ok(Self {
            name,
            column_type,
            is_nullable,
            default,
            extra,
            generation_expression,
        })
    }

    /// The column, with its default in one form for both servers.
    pub(crate) fn describe(self, flavor: ServerFlavor) -> ColumnDescription {
        let extra = self.extra.to_ascii_lowercase();
        let auto_increment = extra
            .split_whitespace()
            .any(|word| word == "auto_increment");
        // MySQL writes "" for a column that is not generated, MariaDB NULL.
        let generated = self
            .generation_expression
            .as_deref()
            .is_some_and(|expression| !expression.is_empty());
        let nullable = self.is_nullable.eq_ignore_ascii_case("YES");
        let default = if auto_increment || generated {
            None
        } else {
            match flavor {
                ServerFlavor::MySql => mysql_default(self.default, nullable, &extra),
                ServerFlavor::MariaDb => self.default.as_deref().map(mariadb_default),
            }
        };
        let default = if is_binary_type(&self.column_type) {
            default.map(binary_default)
        } else {
            default
        };
        ColumnDescription {
            name: self.name,
            data_type: self.column_type,
            nullable,
            default,
            auto_increment,
            generated,
        }
    }
}

/// Whether a column of this type holds bytes rather than text: BINARY, VARBINARY and the BLOB types.
pub(crate) fn is_binary_type(column_type: &str) -> bool {
    let base = column_type
        .split(['(', ' '])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        base.as_str(),
        "binary" | "varbinary" | "tinyblob" | "blob" | "mediumblob" | "longblob"
    )
}

/// A binary constant in one notation, `0x` and uppercase hex digits. MySQL and MariaDB 11.x report it in hex, in
/// different notations; MariaDB 10.11 reports its bytes as a string, whose text is turned into hex here. Bytes
/// that the servers already lost in `information_schema` cannot be recovered (KI-32).
pub(crate) fn binary_default(default: ColumnDefault) -> ColumnDefault {
    match default {
        ColumnDefault::Value(text) => {
            let hex = match text.strip_prefix("0x") {
                Some(digits) if digits.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
                    digits.to_ascii_uppercase()
                }
                _ => text.bytes().map(|byte| format!("{byte:02X}")).collect(),
            };
            ColumnDefault::Value(format!("0x{hex}"))
        }
        other => other,
    }
}

/// MySQL reports the raw value of a constant, SQL NULL both for no default and for a nullable column's NULL, and
/// `DEFAULT_GENERATED` in `EXTRA` for an expression.
fn mysql_default(default: Option<String>, nullable: bool, extra: &str) -> Option<ColumnDefault> {
    match default {
        Some(expression) if extra.contains("default_generated") => {
            Some(ColumnDefault::Expression(expression))
        }
        Some(value) => Some(ColumnDefault::Value(value)),
        None => nullable.then_some(ColumnDefault::Null),
    }
}

/// MariaDB (10.2.7 and later) reports the default as SQL: `NULL`, a quoted string, a number, `b'101'`,
/// `x'6162'`, or an expression. SQL NULL, which never reaches this function, means no default.
pub(crate) fn mariadb_default(sql: &str) -> ColumnDefault {
    if sql == "NULL" {
        return ColumnDefault::Null;
    }
    if let Some(quoted) = sql
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return ColumnDefault::Value(unescape_mariadb(quoted));
    }
    if let Some(hex) = sql
        .strip_prefix("x'")
        .and_then(|rest| rest.strip_suffix('\''))
    {
        // MySQL writes binary constants as 0x6162, MariaDB as x'6162'.
        return ColumnDefault::Value(format!("0x{hex}"));
    }
    if is_number(sql) || is_bit_literal(sql) {
        return ColumnDefault::Value(sql.to_owned());
    }
    ColumnDefault::Expression(sql.to_owned())
}

/// The text inside a string literal as MariaDB writes it in `COLUMN_DEFAULT` (its `append_unescaped`): a quote
/// doubled, and a backslash, newline, carriage return or NUL escaped with a backslash. The other escapes of
/// MySQL string literals are read too.
pub(crate) fn unescape_mariadb(quoted: &str) -> String {
    let mut text = String::with_capacity(quoted.len());
    let mut characters = quoted.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\'' => {
                characters.next_if_eq(&'\'');
                text.push('\'');
            }
            '\\' => match characters.next() {
                Some('0') => text.push('\0'),
                Some('n') => text.push('\n'),
                Some('r') => text.push('\r'),
                Some('t') => text.push('\t'),
                Some('b') => text.push('\u{8}'),
                Some('Z') => text.push('\u{1a}'),
                Some(other) => text.push(other),
                None => text.push('\\'),
            },
            other => text.push(other),
        }
    }
    text
}

/// A decimal number as SQL writes it: `-3`, `1.50`, `.5`, `1e10`.
fn is_number(text: &str) -> bool {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let mantissa_ok =
        !(whole.is_empty() && fraction.is_empty()) && digits(whole) && digits(fraction);
    let exponent_ok = exponent.is_none_or(|exponent| {
        let exponent = exponent.strip_prefix(['-', '+']).unwrap_or(exponent);
        !exponent.is_empty() && digits(exponent)
    });
    mantissa_ok && exponent_ok
}

/// A BIT constant: `b'101'`.
fn is_bit_literal(text: &str) -> bool {
    text.strip_prefix("b'")
        .and_then(|rest| rest.strip_suffix('\''))
        .is_some_and(|bits| bits.bytes().all(|byte| byte == b'0' || byte == b'1'))
}

/// A row of `information_schema.STATISTICS`, one part of one index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IndexRow {
    pub(crate) index: String,
    pub(crate) non_unique: i64,
    pub(crate) position: u32,
    pub(crate) column: Option<String>,
    pub(crate) prefix_length: Option<u32>,
    pub(crate) collation: Option<String>,
    pub(crate) expression: Option<String>,
}

impl IndexRow {
    pub(crate) fn from_row(row: Row) -> Result<Self, DbError> {
        let (index, non_unique, position, column, prefix_length, collation, expression) =
            convert(row, "information_schema.STATISTICS")?;
        Ok(Self {
            index,
            non_unique,
            position,
            column,
            prefix_length,
            collation,
            expression,
        })
    }

    fn part(self) -> Result<IndexPart, DbError> {
        let descending = self.collation.as_deref() == Some("D");
        match (self.column, self.expression) {
            (Some(name), _) => Ok(IndexPart::Column {
                name,
                prefix_length: self.prefix_length,
                descending,
            }),
            (None, Some(sql)) => Ok(IndexPart::Expression { sql, descending }),
            (None, None) => Err(DbError::Driver {
                message: format!(
                    "part {} of index \"{}\" has neither a column nor an expression",
                    self.position, self.index
                ),
            }),
        }
    }
}

/// The indexes of a table from its rows of `information_schema.STATISTICS`, in any order: the primary key
/// first, then by name, each with its parts in key order.
pub(crate) fn indexes(mut rows: Vec<IndexRow>) -> Result<Vec<IndexDescription>, DbError> {
    rows.sort_by(|left, right| {
        name_order(&left.index, &right.index).then(left.position.cmp(&right.position))
    });
    let mut indexes: Vec<IndexDescription> = Vec::new();
    for row in rows {
        let name = row.index.clone();
        let unique = row.non_unique == 0;
        let part = row.part()?;
        match indexes.last_mut() {
            Some(index) if index.name == name => index.parts.push(part),
            _ => indexes.push(IndexDescription {
                primary: name == "PRIMARY",
                name,
                parts: vec![part],
                unique,
            }),
        }
    }
    // A stable sort keeps the name order behind the primary key.
    indexes.sort_by_key(|index| !index.primary);
    Ok(indexes)
}

/// A row of `information_schema.KEY_COLUMN_USAGE` for a foreign key, one column of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForeignKeyRow {
    pub(crate) constraint: String,
    pub(crate) column: String,
    pub(crate) position: u32,
    pub(crate) referenced_database: String,
    pub(crate) referenced_table: String,
    pub(crate) referenced_column: String,
}

impl ForeignKeyRow {
    pub(crate) fn from_row(row: Row) -> Result<Self, DbError> {
        let (
            constraint,
            column,
            position,
            referenced_database,
            referenced_table,
            referenced_column,
        ) = convert(row, "information_schema.KEY_COLUMN_USAGE")?;
        Ok(Self {
            constraint,
            column,
            position,
            referenced_database,
            referenced_table,
            referenced_column,
        })
    }
}

/// The foreign keys of a table from its rows of `information_schema.KEY_COLUMN_USAGE`, in any order: by name,
/// each with its columns in key order.
pub(crate) fn foreign_keys(mut rows: Vec<ForeignKeyRow>) -> Vec<ForeignKeyDescription> {
    rows.sort_by(|left, right| {
        name_order(&left.constraint, &right.constraint).then(left.position.cmp(&right.position))
    });
    let mut keys: Vec<ForeignKeyDescription> = Vec::new();
    for row in rows {
        match keys.last_mut() {
            Some(key) if key.name == row.constraint => {
                key.columns.push(row.column);
                key.referenced_columns.push(row.referenced_column);
            }
            _ => keys.push(ForeignKeyDescription {
                name: row.constraint,
                columns: vec![row.column],
                referenced_table: TableRef {
                    database: row.referenced_database,
                    name: row.referenced_table,
                },
                referenced_columns: vec![row.referenced_column],
            }),
        }
    }
    keys
}
