//! How cell values travel to the webview: the transport rules of MASTER.md §7.3 (ADR-0029).
//!
//! - NULL is JSON `null`, never an empty string.
//! - Integers within ±(2^53 − 1), which a JavaScript number holds exactly, are numbers; larger ones are their
//!   decimal text. DECIMAL is always its text.
//! - FLOAT and DOUBLE are numbers, written with the fewest digits that read back as the same value.
//! - Binary values and geometry travel as their length and a preview of their first [`PREVIEW_BYTES`] bytes in hex.
//!   The full value is fetched on demand (`cell_value` in copy.rs, ADR-0034).
//! - Dates and times are their text as the server writes it, with zero parts and the column's fraction digits kept; BIT is its bits as `0` and `1`;
//!   SET is the list of its members.

use std::fmt::Write as _;

use noila_core::{Date, DateTime, DbValue, Time};
use serde::{Deserialize, Serialize};

/// The largest integer that a JavaScript number holds exactly: 2^53 − 1.
pub const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// The bytes of a binary value or geometry that travel with the result, in hex.
pub const PREVIEW_BYTES: usize = 64;

/// A cell value as the webview receives it. The column's type, which comes with the result, says what a string or
/// a number means: a DECIMAL's text and a VARCHAR's text are both strings.
///
/// A number is typed with `u32` as the stand-in, which specta exports as `number` (ADR-0007 point 6, ADR-0029).
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(untagged)]
pub enum Cell {
    /// SQL NULL.
    Null,
    /// A number.
    Number(#[specta(type = u32)] NumberCell),
    /// Text, a DECIMAL, an integer beyond ±(2^53 − 1), a date or time, BIT, JSON, an ENUM value, or a FLOAT or
    /// DOUBLE that is not a finite number.
    Text(String),
    /// The members of a SET value, in the server's order.
    Members(Vec<String>),
    /// A binary value.
    Binary(BinaryCell),
    /// A spatial value.
    Geometry(GeometryCell),
}

/// A number cell. It is not exported: specta refuses `i64`, and exports `f32` and `f64` as `number | null`, because
/// serde writes a float that is not finite as `null`. A cell's number is never `null`: such a float travels as text.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum NumberCell {
    /// An integer within ±(2^53 − 1), or a YEAR. Never larger: the conversion makes larger integers [`Cell::Text`].
    Integer(i64),
    /// A finite FLOAT, written with the fewest digits that read back as the same FLOAT.
    Float(f32),
    /// A finite DOUBLE.
    Double(f64),
}

/// A binary value: its length and its first bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BinaryCell {
    /// The value's length in bytes. LONGBLOB, the largest, holds less than 2^32 bytes.
    pub byte_length: u32,
    /// The first [`PREVIEW_BYTES`] bytes, or all of them, as lowercase hex. The preview is the whole value when it
    /// has `byteLength * 2` characters.
    pub preview: String,
}

/// A spatial value: its spatial reference system and its well-known binary (WKB), shortened as a binary value is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GeometryCell {
    /// The spatial reference system ID; 0 when none is set.
    pub srid: u32,
    /// The WKB's length in bytes.
    pub byte_length: u32,
    /// The first [`PREVIEW_BYTES`] bytes of the WKB, or all of them, as lowercase hex.
    pub preview: String,
}

impl Cell {
    /// The cell of `value`, in a column whose time type holds `fraction_digits` digits of a second's fraction
    /// ([`ResultColumn::fraction_digits`](noila_core::ResultColumn::fraction_digits)).
    pub fn new(value: DbValue, fraction_digits: Option<u8>) -> Self {
        match value {
            DbValue::Null => Self::Null,
            DbValue::Int(int) => integer(i128::from(int)),
            DbValue::UInt(int) => integer(i128::from(int)),
            DbValue::Float(float) if float.is_finite() => Self::Number(NumberCell::Float(float)),
            DbValue::Float(float) => Self::Text(float.to_string()),
            DbValue::Double(double) if double.is_finite() => {
                Self::Number(NumberCell::Double(double))
            }
            DbValue::Double(double) => Self::Text(double.to_string()),
            DbValue::Decimal(text)
            | DbValue::Text(text)
            | DbValue::Json(text)
            | DbValue::Enum(text) => Self::Text(text),
            DbValue::Bytes(bytes) => Self::Binary(BinaryCell {
                byte_length: length(&bytes),
                preview: preview(&bytes),
            }),
            DbValue::Bit { bits, width } => Self::Text(bit_text(bits, width)),
            DbValue::Year(year) => Self::Number(NumberCell::Integer(i64::from(year))),
            DbValue::Date(date) => Self::Text(date_text(date)),
            DbValue::Time(time) => Self::Text(time_text(time, fraction_digits)),
            DbValue::DateTime(date_time) => Self::Text(date_time_text(date_time, fraction_digits)),
            DbValue::Set(members) => Self::Members(members),
            DbValue::Geometry { srid, wkb } => Self::Geometry(GeometryCell {
                srid,
                byte_length: length(&wkb),
                preview: preview(&wkb),
            }),
        }
    }
}

/// A number if a JavaScript number holds it exactly, else its decimal text.
fn integer(value: i128) -> Cell {
    match i64::try_from(value) {
        Ok(int) if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&int) => {
            Cell::Number(NumberCell::Integer(int))
        }
        _ => Cell::Text(value.to_string()),
    }
}

fn length(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap_or(u32::MAX)
}

/// The first [`PREVIEW_BYTES`] of `bytes` in lowercase hex.
fn preview(bytes: &[u8]) -> String {
    hex(&bytes[..bytes.len().min(PREVIEW_BYTES)])
}

/// `bytes` in lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The `width` bits of a BIT value, the first bit first, such as `0101` for b'0101'.
fn bit_text(bits: u64, width: u8) -> String {
    let width = width.clamp(1, 64);
    (0..width)
        .rev()
        .map(|bit| if bits >> bit & 1 == 1 { '1' } else { '0' })
        .collect()
}

fn date_text(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

/// The fraction of a second with the column's `digits`, as the server writes it: `.500` in a TIME(3), and nothing in
/// a TIME. Without `digits`, or when they cannot hold the value, all six digits of a value that has a fraction.
fn fraction(microseconds: u32, digits: Option<u8>) -> String {
    let all = format!("{microseconds:06}");
    match digits.map(usize::from) {
        Some(digits) if digits <= 6 && all[digits..].bytes().all(|digit| digit == b'0') => {
            if digits == 0 {
                String::new()
            } else {
                format!(".{}", &all[..digits])
            }
        }
        _ if microseconds == 0 => String::new(),
        _ => format!(".{all}"),
    }
}

fn time_text(time: Time, digits: Option<u8>) -> String {
    format!(
        "{}{:02}:{:02}:{:02}{}",
        if time.negative { "-" } else { "" },
        time.hours,
        time.minutes,
        time.seconds,
        fraction(time.microseconds, digits)
    )
}

fn date_time_text(value: DateTime, digits: Option<u8>) -> String {
    format!(
        "{} {:02}:{:02}:{:02}{}",
        date_text(value.date),
        value.hour,
        value.minute,
        value.second,
        fraction(value.microseconds, digits)
    )
}
