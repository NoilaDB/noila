//! Copying rows as text: CSV, TSV, JSON and SQL `INSERT` statements (MASTER.md §13 T3.6, ADR-0034).
//!
//! Each format tells NULL from the empty string and from the text "NULL", and writes every value whole and exact, or
//! the copy fails: nothing is shortened or rounded without a word. SQL is written only through a [`SqlDialect`].

use std::fmt::{self, Write as _};

use crate::SqlDialect;
use crate::browse::is_decimal_number;

/// A format that rows are copied in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFormat {
    /// The values alone, separated by tabs, for pasting into a spreadsheet or a text. A single value is its text as
    /// it is, without quotes.
    Values,
    /// Comma-separated values with a line of column names, as RFC 4180 describes.
    Csv,
    /// Tab-separated values with a line of column names, quoted as CSV is.
    Tsv,
    /// An array with one object per row.
    Json,
    /// One `INSERT` statement per row.
    SqlInsert,
}

/// A value to copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyValue {
    /// SQL NULL.
    Null,
    /// A new row's cell without a value: the server fills in the column's default.
    Default,
    /// A number that a double holds as it is written, such as an INT or a DOUBLE.
    Number(String),
    /// A number that a double may not hold, such as a DECIMAL or a BIGINT beyond 2^53. JSON gets it as a string,
    /// because most readers of JSON would round it.
    Exact(String),
    /// Text, a date or time, or an ENUM value.
    Text(String),
    /// A JSON document.
    Json(String),
    /// The members of a SET value.
    Members(Vec<String>),
    /// The bits of a BIT value, as `0` and `1`, the first bit first.
    Bits(String),
    /// A binary value.
    Bytes(Vec<u8>),
    /// A spatial value.
    Geometry {
        /// The spatial reference system ID.
        srid: u32,
        /// The geometry in well-known binary, as [`DbValue::Geometry`](crate::DbValue::Geometry) holds it.
        wkb: Vec<u8>,
    },
}

/// The rows to copy. Each row has one value per column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRows {
    /// The table's name, for [`CopyFormat::SqlInsert`].
    pub table: String,
    /// The columns' names, in the order that they are copied.
    pub columns: Vec<String>,
    /// The rows.
    pub rows: Vec<Vec<CopyValue>>,
    /// The session's time zone, if a TIMESTAMP column is copied: SQL says it in a comment, because the values mean
    /// another time in a session with another zone (§7.5).
    pub timestamp_zone: Option<String>,
}

/// Why rows cannot be copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyError {
    /// There is no row or no column.
    Empty,
    /// A row does not have one value per column.
    Uneven,
    /// The column's value is meant as a number or as bits, and is not.
    NotANumber(String),
}

impl fmt::Display for CopyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("There is nothing to copy."),
            Self::Uneven => formatter.write_str("A row does not have one value for each column."),
            Self::NotANumber(column) => {
                write!(
                    formatter,
                    "The value of {column} is not a number, so it cannot be written as SQL."
                )
            }
        }
    }
}

impl std::error::Error for CopyError {}

/// `rows` as text in `format`.
///
/// # Errors
///
/// [`CopyError::Empty`] and [`CopyError::Uneven`] for rows that are not a table, and [`CopyError::NotANumber`] for a
/// value that would not be a number in SQL.
pub fn copy_text(
    dialect: &dyn SqlDialect,
    format: CopyFormat,
    rows: &CopyRows,
) -> Result<String, CopyError> {
    if rows.rows.is_empty() || rows.columns.is_empty() {
        return Err(CopyError::Empty);
    }
    if rows.rows.iter().any(|row| row.len() != rows.columns.len()) {
        return Err(CopyError::Uneven);
    }
    Ok(match format {
        CopyFormat::Values => match rows.rows.as_slice() {
            [row] if row.len() == 1 => plain(&row[0]).unwrap_or_default(),
            _ => separated(rows, '\t', "\n", false),
        },
        CopyFormat::Csv => separated(rows, ',', "\r\n", true) + "\r\n",
        CopyFormat::Tsv => separated(rows, '\t', "\n", true) + "\n",
        CopyFormat::Json => json(rows),
        CopyFormat::SqlInsert => sql(dialect, rows)?,
    })
}

/// The text of `value`, or `None` for NULL and for a default, which are no text.
fn plain(value: &CopyValue) -> Option<String> {
    match value {
        CopyValue::Null | CopyValue::Default => None,
        CopyValue::Number(text)
        | CopyValue::Exact(text)
        | CopyValue::Text(text)
        | CopyValue::Json(text)
        | CopyValue::Bits(text) => Some(text.clone()),
        CopyValue::Members(members) => Some(members.join(",")),
        CopyValue::Bytes(bytes) => Some(format!("0x{}", hex(bytes))),
        CopyValue::Geometry { srid, wkb } => Some(format!("SRID={srid};{}", hex(wkb))),
    }
}

/// Rows of fields between `separator`, with `line_break` between the lines and none after the last.
fn separated(rows: &CopyRows, separator: char, line_break: &str, header: bool) -> String {
    let mut lines = Vec::with_capacity(rows.rows.len() + 1);
    let separator_text = separator.to_string();
    if header {
        let names: Vec<String> = rows
            .columns
            .iter()
            .map(|name| field(name, separator))
            .collect();
        lines.push(names.join(&separator_text));
    }
    for row in &rows.rows {
        let fields: Vec<String> = row
            .iter()
            .map(|value| plain(value).map_or_else(String::new, |text| field(&text, separator)))
            .collect();
        lines.push(fields.join(&separator_text));
    }
    lines.join(line_break)
}

/// `text` as one field. It is quoted, with its quotes doubled, when it holds the separator, a quote or a line break,
/// when blanks at its ends could be dropped, and when it could be read as NULL: the empty string, because NULL is an
/// empty field without quotes, and the word NULL, which some readers take for NULL when it has no quotes.
fn field(text: &str, separator: char) -> String {
    let quote = text.is_empty()
        || text.eq_ignore_ascii_case("null")
        || text.trim() != text
        || text
            .chars()
            .any(|character| character == separator || matches!(character, '"' | '\r' | '\n'));
    if quote {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// An array with one object per line. A default has no member, because it has no value yet.
fn json(rows: &CopyRows) -> String {
    let names: Vec<String> = rows.columns.iter().map(|name| json_string(name)).collect();
    let mut text = String::from("[\n");
    for (at, row) in rows.rows.iter().enumerate() {
        let members: Vec<String> = names
            .iter()
            .zip(row)
            .filter_map(|(name, value)| Some(format!("{name}: {}", json_value(value)?)))
            .collect();
        let comma = if at + 1 == rows.rows.len() { "" } else { "," };
        // Writing to a String cannot fail.
        let _ = writeln!(text, "  {{{}}}{comma}", members.join(", "));
    }
    text.push_str("]\n");
    text
}

fn json_value(value: &CopyValue) -> Option<String> {
    let is_json = |text: &str| serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok();
    Some(match value {
        CopyValue::Default => return None,
        CopyValue::Null => "null".to_owned(),
        // A document goes in as the server wrote it, so that its numbers keep their digits.
        CopyValue::Json(text) if is_json(text) => text.trim().to_owned(),
        CopyValue::Number(text) if is_decimal_number(text) && is_json(text) => text.clone(),
        CopyValue::Members(members) => {
            let members: Vec<String> = members.iter().map(|member| json_string(member)).collect();
            format!("[{}]", members.join(", "))
        }
        CopyValue::Geometry { srid, wkb } => {
            format!("{{\"srid\": {srid}, \"wkb\": \"{}\"}}", hex(wkb))
        }
        other => json_string(&plain(other).unwrap_or_default()),
    })
}

fn json_string(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// One `INSERT` for each row, for a table of the same name in the current database.
fn sql(dialect: &dyn SqlDialect, rows: &CopyRows) -> Result<String, CopyError> {
    let columns: Vec<String> = rows
        .columns
        .iter()
        .map(|name| dialect.quote_identifier(name))
        .collect();
    let start = format!(
        "INSERT INTO {} ({}) VALUES (",
        dialect.quote_identifier(&rows.table),
        columns.join(", ")
    );
    let mut text = String::new();
    if let Some(zone) = &rows.timestamp_zone {
        // A line break in the zone's name would end the comment.
        let zone: String = zone
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        let _ = writeln!(
            text,
            "-- TIMESTAMP values are in the session time zone {zone}."
        );
    }
    for row in &rows.rows {
        let mut literals = Vec::with_capacity(row.len());
        for (column, value) in rows.columns.iter().zip(row) {
            literals.push(literal(dialect, column, value)?);
        }
        let _ = writeln!(text, "{start}{});", literals.join(", "));
    }
    Ok(text)
}

fn literal(dialect: &dyn SqlDialect, column: &str, value: &CopyValue) -> Result<String, CopyError> {
    let not_a_number = || CopyError::NotANumber(column.to_owned());
    Ok(match value {
        CopyValue::Null => "NULL".to_owned(),
        CopyValue::Default => "DEFAULT".to_owned(),
        CopyValue::Number(text) | CopyValue::Exact(text) => {
            if !is_decimal_number(text) {
                return Err(not_a_number());
            }
            text.clone()
        }
        CopyValue::Bits(text) => {
            if text.is_empty() || !text.bytes().all(|bit| matches!(bit, b'0' | b'1')) {
                return Err(not_a_number());
            }
            dialect.quote_bits(text)
        }
        CopyValue::Bytes(bytes) => dialect.quote_bytes(bytes),
        CopyValue::Geometry { srid, wkb } => dialect.quote_geometry(*srid, wkb),
        CopyValue::Text(_) | CopyValue::Json(_) | CopyValue::Members(_) => {
            dialect.quote_string(&plain(value).unwrap_or_default())
        }
    })
}

/// `bytes` in lowercase hex, as the grid shows them.
fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}
