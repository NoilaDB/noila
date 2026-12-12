//! Metadata: databases, objects and table descriptions, for the object tree (T2.7, T2.8). On MySQL and
//! MariaDB a database is a schema; PostgreSQL, with schemas inside databases, extends these types in
//! Phase 7.

/// A database on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseInfo {
    /// The database's name.
    pub name: String,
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

/// A column of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDescription {
    /// The column's name.
    pub name: String,
    /// The full type as the server writes it, such as `"bigint unsigned"` or `"enum('a','b')"`.
    pub data_type: String,
    /// Whether the column accepts NULL.
    pub nullable: bool,
    /// The default as the server reports it, or `None` when it reports none.
    pub default: Option<String>,
}

/// An index of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexDescription {
    /// The index's name.
    pub name: String,
    /// The indexed columns, in index order.
    pub columns: Vec<String>,
    /// Whether the index is unique.
    pub unique: bool,
    /// Whether it is the primary key.
    pub primary: bool,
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
