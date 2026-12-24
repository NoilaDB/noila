//! Result columns and cell values of the text protocol (§7.5, ADR-0028).
//!
//! Every statement runs as text, so each value arrives as the server's text or bytes, and its column's metadata
//! says what it is: the type, the `UNSIGNED`, `ENUM` and `SET` flags, the character set (63 is binary), and for a
//! BIT the width. Nothing is rounded or converted on the way: decimals stay text, zero dates stay zero, and a
//! TIMESTAMP stays in the session's time zone.

use mysql_async::Value;
use mysql_async::consts::{ColumnFlags, ColumnType};
use noila_core::{Date, DateTime, DbError, DbValue, ResultColumn, Time};

/// The character set ID of binary data, as opposed to text in a character set.
const BINARY: u16 = 63;

/// How the values of one result column are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Signed,
    Unsigned,
    Float,
    Double,
    Decimal,
    /// Text, or bytes when the server sends a value that is not UTF-8.
    Text,
    Bytes,
    Bit {
        width: u8,
    },
    Year,
    Date,
    Time,
    DateTime,
    Json,
    Enum,
    Set,
    Geometry,
    /// The type of the `NULL` literal: every value is NULL.
    Null,
}

/// A result column: its name, how its values are read, and the type name that the UI shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ColumnReader {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) type_name: &'static str,
    pub(crate) unsigned: bool,
    /// The digits of a time type's fraction of a second.
    pub(crate) fraction_digits: Option<u8>,
}

impl ColumnReader {
    /// The reader of a column, from its metadata.
    pub(crate) fn new(column: &mysql_async::Column) -> Self {
        let flags = column.flags();
        let binary = column.character_set() == BINARY;
        let unsigned = flags.contains(ColumnFlags::UNSIGNED_FLAG);
        let (kind, type_name) = kind_and_name(column, flags, binary, unsigned);
        // Other values, such as 31 for a number without fixed digits, say nothing.
        let fraction_digits = (matches!(kind, Kind::Time | Kind::DateTime)
            && column.decimals() <= 6)
            .then(|| column.decimals());
        Self {
            name: column.name_str().into_owned(),
            kind,
            type_name,
            unsigned,
            fraction_digits,
        }
    }

    /// The column as the core describes it, such as `BIGINT UNSIGNED`.
    pub(crate) fn result_column(&self) -> ResultColumn {
        let numeric = matches!(self.kind, Kind::Signed | Kind::Unsigned);
        let type_name = if numeric && self.unsigned {
            format!("{} UNSIGNED", self.type_name)
        } else {
            self.type_name.to_owned()
        };
        ResultColumn {
            name: self.name.clone(),
            type_name,
            fraction_digits: self.fraction_digits,
        }
    }

    /// The core's value of a cell of this column.
    pub(crate) fn value(&self, value: Value) -> Result<DbValue, DbError> {
        let bytes = match value {
            Value::NULL => return Ok(DbValue::Null),
            Value::Bytes(bytes) => bytes,
            // The text protocol sends every other value as bytes; these come only from prepared statements.
            Value::Int(_)
            | Value::UInt(_)
            | Value::Float(_)
            | Value::Double(_)
            | Value::Date(..)
            | Value::Time(..) => return Err(self.unreadable()),
        };
        self.read_bytes(bytes).ok_or_else(|| self.unreadable())
    }

    fn read_bytes(&self, bytes: Vec<u8>) -> Option<DbValue> {
        Some(match self.kind {
            Kind::Signed => DbValue::Int(text(&bytes)?.parse().ok()?),
            Kind::Unsigned => DbValue::UInt(text(&bytes)?.parse().ok()?),
            Kind::Float => DbValue::Float(text(&bytes)?.parse().ok()?),
            Kind::Double => DbValue::Double(text(&bytes)?.parse().ok()?),
            Kind::Decimal => DbValue::Decimal(decimal(bytes)?),
            Kind::Text => match String::from_utf8(bytes) {
                Ok(text) => DbValue::Text(text),
                Err(error) => DbValue::Bytes(error.into_bytes()),
            },
            Kind::Bytes => DbValue::Bytes(bytes),
            Kind::Bit { width } => DbValue::Bit {
                bits: bits(&bytes)?,
                width,
            },
            Kind::Year => DbValue::Year(text(&bytes)?.parse().ok()?),
            Kind::Date => DbValue::Date(date(text(&bytes)?)?),
            Kind::Time => DbValue::Time(time(text(&bytes)?)?),
            Kind::DateTime => DbValue::DateTime(date_time(text(&bytes)?)?),
            Kind::Json => DbValue::Json(String::from_utf8(bytes).ok()?),
            Kind::Enum => DbValue::Enum(String::from_utf8(bytes).ok()?),
            Kind::Set => DbValue::Set(set(String::from_utf8(bytes).ok()?)),
            Kind::Geometry => geometry(bytes)?,
            Kind::Null => return None,
        })
    }

    /// The error of a value that cannot be read. It names the column, never the value.
    pub(crate) fn unreadable(&self) -> DbError {
        DbError::Driver {
            message: format!(
                "a value of the column \"{}\" cannot be read as {}",
                self.name, self.type_name
            ),
        }
    }
}

fn kind_and_name(
    column: &mysql_async::Column,
    flags: ColumnFlags,
    binary: bool,
    unsigned: bool,
) -> (Kind, &'static str) {
    let integer = if unsigned {
        Kind::Unsigned
    } else {
        Kind::Signed
    };
    let text_or_bytes = |text_name, bytes_name| {
        if binary {
            (Kind::Bytes, bytes_name)
        } else {
            (Kind::Text, text_name)
        }
    };
    // A CHAR or VARCHAR column of an ENUM or SET is marked by its flags.
    if flags.contains(ColumnFlags::ENUM_FLAG) {
        return (Kind::Enum, "ENUM");
    }
    if flags.contains(ColumnFlags::SET_FLAG) {
        return (Kind::Set, "SET");
    }
    match column.column_type() {
        ColumnType::MYSQL_TYPE_TINY => (integer, "TINYINT"),
        ColumnType::MYSQL_TYPE_SHORT => (integer, "SMALLINT"),
        ColumnType::MYSQL_TYPE_INT24 => (integer, "MEDIUMINT"),
        ColumnType::MYSQL_TYPE_LONG => (integer, "INT"),
        ColumnType::MYSQL_TYPE_LONGLONG => (integer, "BIGINT"),
        ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL => {
            (Kind::Decimal, "DECIMAL")
        }
        ColumnType::MYSQL_TYPE_FLOAT => (Kind::Float, "FLOAT"),
        ColumnType::MYSQL_TYPE_DOUBLE => (Kind::Double, "DOUBLE"),
        ColumnType::MYSQL_TYPE_BIT => (
            Kind::Bit {
                width: bit_width(column.column_length()),
            },
            "BIT",
        ),
        ColumnType::MYSQL_TYPE_YEAR => (Kind::Year, "YEAR"),
        ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE => (Kind::Date, "DATE"),
        ColumnType::MYSQL_TYPE_TIME | ColumnType::MYSQL_TYPE_TIME2 => (Kind::Time, "TIME"),
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_DATETIME2 => {
            (Kind::DateTime, "DATETIME")
        }
        ColumnType::MYSQL_TYPE_TIMESTAMP | ColumnType::MYSQL_TYPE_TIMESTAMP2 => {
            (Kind::DateTime, "TIMESTAMP")
        }
        ColumnType::MYSQL_TYPE_JSON => (Kind::Json, "JSON"),
        ColumnType::MYSQL_TYPE_ENUM => (Kind::Enum, "ENUM"),
        ColumnType::MYSQL_TYPE_SET => (Kind::Set, "SET"),
        ColumnType::MYSQL_TYPE_GEOMETRY => (Kind::Geometry, "GEOMETRY"),
        ColumnType::MYSQL_TYPE_NULL => (Kind::Null, "NULL"),
        ColumnType::MYSQL_TYPE_STRING => text_or_bytes("CHAR", "BINARY"),
        ColumnType::MYSQL_TYPE_VAR_STRING | ColumnType::MYSQL_TYPE_VARCHAR => {
            text_or_bytes("VARCHAR", "VARBINARY")
        }
        ColumnType::MYSQL_TYPE_TINY_BLOB
        | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
        | ColumnType::MYSQL_TYPE_LONG_BLOB
        | ColumnType::MYSQL_TYPE_BLOB => text_or_bytes("TEXT", "BLOB"),
        ColumnType::MYSQL_TYPE_VECTOR => (Kind::Bytes, "VECTOR"),
        ColumnType::MYSQL_TYPE_TYPED_ARRAY | ColumnType::MYSQL_TYPE_UNKNOWN => {
            text_or_bytes("UNKNOWN", "UNKNOWN")
        }
    }
}

/// A BIT column's width from its length, which is the number of bits, 1 to 64.
fn bit_width(length: u32) -> u8 {
    u8::try_from(length.clamp(1, 64)).unwrap_or(64)
}

fn text(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}

/// A DECIMAL's text: an optional sign, digits, and an optional fraction.
fn decimal(bytes: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(bytes).ok()?;
    let unsigned = text.strip_prefix('-').unwrap_or(&text);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    (!whole.is_empty() && digits(whole) && digits(fraction)).then_some(text)
}

/// A BIT value: the server sends its bytes, most significant first.
fn bits(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || bytes.len() > 8 {
        return None;
    }
    Some(
        bytes
            .iter()
            .fold(0_u64, |value, &byte| (value << 8) | u64::from(byte)),
    )
}

/// A number of exactly `width` digits.
fn number<T: std::str::FromStr>(text: &str, width: usize) -> Option<T> {
    (text.len() == width && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// `YYYY-MM-DD`, where the month and the day may be zero.
fn date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let year = number(parts.next()?, 4)?;
    let month = number(parts.next()?, 2)?;
    let day = number(parts.next()?, 2)?;
    (parts.next().is_none() && month <= 12 && day <= 31).then_some(Date { year, month, day })
}

/// `HH:MM:SS` with an optional fraction of 1 to 6 digits, as hours, minutes, seconds and microseconds.
fn clock(text: &str, hour_digits: std::ops::RangeInclusive<usize>) -> Option<(u16, u8, u8, u32)> {
    let (clock, fraction) = match text.split_once('.') {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (text, None),
    };
    let mut parts = clock.split(':');
    let hours = parts.next()?;
    if !hour_digits.contains(&hours.len()) || !hours.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let hours = hours.parse().ok()?;
    let minutes = number(parts.next()?, 2)?;
    let seconds = number(parts.next()?, 2)?;
    if parts.next().is_some() || minutes > 59 || seconds > 59 {
        return None;
    }
    let microseconds = match fraction {
        None => 0,
        Some(fraction) => microseconds(fraction)?,
    };
    Some((hours, minutes, seconds, microseconds))
}

/// A fraction of a second of 1 to 6 digits, in microseconds.
fn microseconds(fraction: &str) -> Option<u32> {
    if fraction.is_empty() || fraction.len() > 6 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u32 = fraction.parse().ok()?;
    let missing = u32::try_from(6 - fraction.len()).ok()?;
    Some(value * 10_u32.pow(missing))
}

/// A TIME: `[-]H:MM:SS[.ffffff]`, with 1 to 3 digits of hours.
fn time(text: &str) -> Option<Time> {
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (hours, minutes, seconds, microseconds) = clock(unsigned, 1..=3)?;
    Some(Time {
        negative,
        hours,
        minutes,
        seconds,
        microseconds,
    })
}

/// A DATETIME or TIMESTAMP: `YYYY-MM-DD HH:MM:SS[.ffffff]`.
fn date_time(text: &str) -> Option<DateTime> {
    let (day, clock_text) = text.split_once(' ')?;
    let date = date(day)?;
    let (hour, minute, second, microseconds) = clock(clock_text, 2..=2)?;
    let hour = u8::try_from(hour).ok().filter(|hour| *hour <= 23)?;
    Some(DateTime {
        date,
        hour,
        minute,
        second,
        microseconds,
    })
}

/// A SET's members: the server joins them with commas, which a member cannot contain.
fn set(text: String) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split(',').map(str::to_owned).collect()
    }
}

/// A spatial value: the SRID in four little-endian bytes, then the geometry in well-known binary.
fn geometry(mut bytes: Vec<u8>) -> Option<DbValue> {
    if bytes.len() < 5 {
        return None;
    }
    let wkb = bytes.split_off(4);
    let srid = u32::from_le_bytes(bytes.try_into().ok()?);
    Some(DbValue::Geometry { srid, wkb })
}

#[cfg(test)]
mod tests;
