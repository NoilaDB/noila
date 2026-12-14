//! Metadata: databases, objects and table descriptions, for the object tree (T2.7, T2.8). On MySQL and
//! MariaDB a database is a schema; PostgreSQL, with schemas inside databases, extends these types in
//! Phase 7. The driver turns each engine's own way of reporting these into one form (ADR-0024), so that the
//! UI needs to know no engine.

/// A database on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseInfo {
    /// The database's name.
    pub name: String,
    /// Whether the server itself uses it, like `information_schema` or `mysql`, rather than the user's data.
    pub system: bool,
}

/// Where to list objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// The database.
    pub database: String,
}

/// A kind of database object, one folder of the object tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    /// A base table.
    Table,
    /// A view.
    View,
    /// A stored procedure.
    Procedure,
    /// A stored function.
    Function,
    /// A trigger.
    Trigger,
    /// A scheduled event.
    Event,
}

/// An object in a database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectInfo {
    /// The object's name.
    pub name: String,
    /// What it is.
    pub kind: ObjectKind,
}

/// A table or a view, by name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableRef {
    /// The database that holds it.
    pub database: String,
    /// The table's name.
    pub name: String,
}

/// Any database object, by name and kind: names are unique only within a kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectRef {
    /// The database that holds it.
    pub database: String,
    /// The object's name.
    pub name: String,
    /// What it is.
    pub kind: ObjectKind,
}

/// The structure of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDescription {
    /// The columns, in table order.
    pub columns: Vec<ColumnDescription>,
    /// The indexes, including the primary key.
    pub indexes: Vec<IndexDescription>,
    /// The foreign keys from this table to others.
    pub foreign_keys: Vec<ForeignKeyDescription>,
}

/// A column of a table or a view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDescription {
    /// The column's name.
    pub name: String,
    /// The full type as the server writes it, such as `"bigint unsigned"` or `"enum('a','b')"`. Servers
    /// differ here: MariaDB writes display widths (`"int(11)"`) and calls JSON `"longtext"`.
    pub data_type: String,
    /// Whether the column accepts NULL.
    pub nullable: bool,
    /// What an insert without this column stores, or `None` if the column has no default: it is NOT NULL
    /// without one, or the server fills it in ([`auto_increment`](Self::auto_increment),
    /// [`generated`](Self::generated)).
    pub default: Option<ColumnDefault>,
    /// Whether the server numbers new rows in this column.
    pub auto_increment: bool,
    /// Whether the server computes the column from other columns. A generated column has no default and
    /// takes no value on insert.
    pub generated: bool,
}

/// The default of a column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnDefault {
    /// NULL.
    Null,
    /// A constant, as text without quotes or escapes: `"active"`, `"1.50"`, `"2026-01-01"`, `"it's"`. A BIT or
    /// binary constant is in SQL notation, `"b'101'"` or `"0x7A7B"` (uppercase hex digits), because its bytes
    /// need not be text.
    Value(String),
    /// An expression that the server evaluates on insert, as the server writes it: `"CURRENT_TIMESTAMP"` on
    /// MySQL, `"current_timestamp()"` on MariaDB, `"uuid()"`.
    Expression(String),
}

/// An index of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexDescription {
    /// The index's name: `"PRIMARY"` for the primary key on MySQL and MariaDB.
    pub name: String,
    /// What the index orders by, in index order.
    pub parts: Vec<IndexPart>,
    /// Whether the index is unique.
    pub unique: bool,
    /// Whether it is the primary key.
    pub primary: bool,
}

/// One part of an index key. A unique key identifies a row only if each part is a whole column: a prefix or
/// an expression part does not (§7.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexPart {
    /// A column, or only its start.
    Column {
        /// The column's name.
        name: String,
        /// For an index on the start of the column, how many characters it covers (bytes for a binary column).
        prefix_length: Option<u32>,
        /// Whether the part is in descending order.
        descending: bool,
    },
    /// An expression, as the server writes it, such as `"lower(`email`)"` (MySQL's functional key parts).
    Expression {
        /// The expression.
        sql: String,
        /// Whether the part is in descending order.
        descending: bool,
    },
}

/// A foreign key from one table to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignKeyDescription {
    /// The constraint's name.
    pub name: String,
    /// The referencing columns, in key order.
    pub columns: Vec<String>,
    /// The referenced table.
    pub referenced_table: TableRef,
    /// The referenced columns, in the same order as `columns`.
    pub referenced_columns: Vec<String>,
}
