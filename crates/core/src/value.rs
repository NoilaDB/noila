//! Cell values exactly as the server sent them (§7.5). Nothing is converted on the way: decimals stay text,
//! zero dates stay zero, and NULL is not an empty string. How values travel to the webview is decided by the
//! transport rules (§7.3), not here.

/// One cell value.
#[derive(Debug, Clone, PartialEq)]
pub enum DbValue {
    /// SQL NULL, distinct from an empty string or a zero.
    Null,
    /// A signed integer.
    Int(i64),
    /// An unsigned integer, such as an unsigned BIGINT above `i64::MAX`.
    UInt(u64),
    /// A FLOAT.
    Float(f32),
    /// A DOUBLE.
    Double(f64),
    /// A DECIMAL or NUMERIC as the server's text, never a binary float.
    Decimal(String),
    /// Text, in UTF-8: sessions use `utf8mb4` on MySQL and MariaDB.
    Text(String),
    /// Binary data: BLOB, BINARY, VARBINARY, or text in a binary collation.
    Bytes(Vec<u8>),
    /// A BIT(`width`) value, right-aligned in `bits`.
    Bit {
        /// The bits; bit 0 is the last bit of the column.
        bits: u64,
        /// The column's width in bits, 1 to 64.
        width: u8,
    },
    /// A YEAR.
    Year(u16),
    /// A DATE.
    Date(Date),
    /// A TIME, which on MySQL and MariaDB is a duration from -838:59:59 to 838:59:59.
    Time(Time),
    /// A DATETIME or TIMESTAMP. A TIMESTAMP is in the session's time zone
    /// ([`ServerInfo::session_time_zone`](crate::ServerInfo::session_time_zone)); its column type tells the
    /// UI to say so (§7.5).
    DateTime(DateTime),
    /// A JSON document as the server's text.
    Json(String),
    /// An ENUM value.
    Enum(String),
    /// A SET value: its members, in the server's order.
    Set(Vec<String>),
    /// A spatial value.
    Geometry {
        /// The spatial reference system ID; 0 when none is set.
        srid: u32,
        /// The geometry in well-known binary (WKB).
        wkb: Vec<u8>,
    },
}

/// A calendar date. Zero parts are kept, because MySQL and MariaDB can store `0000-00-00` and dates such as
/// `2024-00-00`, depending on the SQL mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// The year, 0 to 9999.
    pub year: u16,
    /// The month, 1 to 12, or 0.
    pub month: u8,
    /// The day, 1 to 31, or 0.
    pub day: u8,
}

impl Date {
    /// Whether this is the zero date, `0000-00-00`.
    pub fn is_zero(&self) -> bool {
        self.year == 0 && self.month == 0 && self.day == 0
    }
}

/// A time of day or a duration, with a sign, as a TIME column holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Time {
    /// Whether the value is negative.
    pub negative: bool,
    /// The hours, up to 838 on MySQL and MariaDB.
    pub hours: u16,
    /// The minutes, 0 to 59.
    pub minutes: u8,
    /// The seconds, 0 to 59.
    pub seconds: u8,
    /// The fraction of a second, in microseconds.
    pub microseconds: u32,
}

/// A date and a time of day, without a time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    /// The date, which may have zero parts.
    pub date: Date,
    /// The hour, 0 to 23.
    pub hour: u8,
    /// The minute, 0 to 59.
    pub minute: u8,
    /// The second, 0 to 59.
    pub second: u8,
    /// The fraction of a second, in microseconds.
    pub microseconds: u32,
}
