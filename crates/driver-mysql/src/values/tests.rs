use mysql_async::consts::{ColumnFlags, ColumnType};
use mysql_async::{Column, Value};
use noila_core::{Date, DateTime, DbError, DbValue, ResultColumn, Time};

use super::{ColumnReader, Kind};

const UTF8MB4: u16 = 255;
const BINARY: u16 = 63;

fn column(column_type: ColumnType, flags: ColumnFlags, character_set: u16) -> ColumnReader {
    ColumnReader::new(
        &Column::new(column_type)
            .with_name(b"c")
            .with_flags(flags)
            .with_character_set(character_set),
    )
}

fn plain(column_type: ColumnType) -> ColumnReader {
    column(column_type, ColumnFlags::empty(), UTF8MB4)
}

fn read(reader: &ColumnReader, bytes: &[u8]) -> Result<DbValue, DbError> {
    reader.value(Value::Bytes(bytes.to_vec()))
}

#[track_caller]
fn reads(reader: &ColumnReader, bytes: &[u8], expected: DbValue) {
    match read(reader, bytes) {
        Ok(value) => assert_eq!(value, expected, "{bytes:?}"),
        Err(error) => panic!("{bytes:?} was not read: {error}"),
    }
}

#[track_caller]
fn refuses(reader: &ColumnReader, bytes: &[u8]) {
    match read(reader, bytes) {
        Ok(value) => panic!("{bytes:?} was read as {value:?}"),
        Err(DbError::Driver { message }) => {
            assert!(message.contains("\"c\""), "{message}");
            assert!(message.contains(reader.type_name), "{message}");
        }
        Err(other) => panic!("{bytes:?}: unexpected error {other}"),
    }
}

#[test]
fn type_names_come_from_the_column_type_flags_and_character_set() {
    let unsigned = ColumnFlags::UNSIGNED_FLAG;
    let none = ColumnFlags::empty();
    let cases = [
        (ColumnType::MYSQL_TYPE_TINY, none, UTF8MB4, "TINYINT"),
        (
            ColumnType::MYSQL_TYPE_TINY,
            unsigned,
            UTF8MB4,
            "TINYINT UNSIGNED",
        ),
        (ColumnType::MYSQL_TYPE_SHORT, none, UTF8MB4, "SMALLINT"),
        (
            ColumnType::MYSQL_TYPE_INT24,
            unsigned,
            UTF8MB4,
            "MEDIUMINT UNSIGNED",
        ),
        (ColumnType::MYSQL_TYPE_LONG, none, UTF8MB4, "INT"),
        (
            ColumnType::MYSQL_TYPE_LONGLONG,
            unsigned,
            UTF8MB4,
            "BIGINT UNSIGNED",
        ),
        (ColumnType::MYSQL_TYPE_NEWDECIMAL, none, UTF8MB4, "DECIMAL"),
        (ColumnType::MYSQL_TYPE_FLOAT, none, UTF8MB4, "FLOAT"),
        (ColumnType::MYSQL_TYPE_DOUBLE, unsigned, UTF8MB4, "DOUBLE"),
        (ColumnType::MYSQL_TYPE_BIT, unsigned, BINARY, "BIT"),
        (ColumnType::MYSQL_TYPE_YEAR, unsigned, BINARY, "YEAR"),
        (ColumnType::MYSQL_TYPE_DATE, none, BINARY, "DATE"),
        (ColumnType::MYSQL_TYPE_TIME, none, BINARY, "TIME"),
        (ColumnType::MYSQL_TYPE_DATETIME, none, BINARY, "DATETIME"),
        (ColumnType::MYSQL_TYPE_TIMESTAMP, none, BINARY, "TIMESTAMP"),
        (ColumnType::MYSQL_TYPE_STRING, none, UTF8MB4, "CHAR"),
        (ColumnType::MYSQL_TYPE_STRING, none, BINARY, "BINARY"),
        (ColumnType::MYSQL_TYPE_VAR_STRING, none, UTF8MB4, "VARCHAR"),
        (ColumnType::MYSQL_TYPE_VAR_STRING, none, BINARY, "VARBINARY"),
        (ColumnType::MYSQL_TYPE_BLOB, none, UTF8MB4, "TEXT"),
        (ColumnType::MYSQL_TYPE_BLOB, none, BINARY, "BLOB"),
        (
            ColumnType::MYSQL_TYPE_STRING,
            ColumnFlags::ENUM_FLAG,
            UTF8MB4,
            "ENUM",
        ),
        (
            ColumnType::MYSQL_TYPE_STRING,
            ColumnFlags::SET_FLAG,
            UTF8MB4,
            "SET",
        ),
        (ColumnType::MYSQL_TYPE_JSON, none, UTF8MB4, "JSON"),
        (ColumnType::MYSQL_TYPE_GEOMETRY, none, BINARY, "GEOMETRY"),
        (ColumnType::MYSQL_TYPE_NULL, none, BINARY, "NULL"),
        (ColumnType::MYSQL_TYPE_VECTOR, none, BINARY, "VECTOR"),
    ];
    for (column_type, flags, character_set, expected) in cases {
        let described = column(column_type, flags, character_set).result_column();
        assert_eq!(
            described,
            ResultColumn {
                name: "c".to_owned(),
                type_name: expected.to_owned(),
                // These columns are made without a count of digits, which is 0.
                fraction_digits: matches!(expected, "TIME" | "DATETIME" | "TIMESTAMP").then_some(0),
            },
            "{column_type:?} {flags:?} {character_set}"
        );
    }
}

#[test]
fn a_time_column_says_how_many_fraction_digits_it_holds() {
    let digits = |column_type, decimals| {
        ColumnReader::new(&Column::new(column_type).with_decimals(decimals))
            .result_column()
            .fraction_digits
    };
    assert_eq!(digits(ColumnType::MYSQL_TYPE_TIME, 3), Some(3));
    assert_eq!(digits(ColumnType::MYSQL_TYPE_DATETIME, 6), Some(6));
    assert_eq!(digits(ColumnType::MYSQL_TYPE_TIMESTAMP, 0), Some(0));
    assert_eq!(digits(ColumnType::MYSQL_TYPE_TIME, 31), None);
    assert_eq!(digits(ColumnType::MYSQL_TYPE_NEWDECIMAL, 2), None);
}

#[test]
fn null_is_null_in_every_column() {
    for column_type in [
        ColumnType::MYSQL_TYPE_LONG,
        ColumnType::MYSQL_TYPE_VAR_STRING,
        ColumnType::MYSQL_TYPE_DATE,
        ColumnType::MYSQL_TYPE_GEOMETRY,
        ColumnType::MYSQL_TYPE_NULL,
    ] {
        assert_eq!(
            plain(column_type).value(Value::NULL).ok(),
            Some(DbValue::Null)
        );
    }
}

#[test]
fn integers_keep_their_full_range() {
    let signed = plain(ColumnType::MYSQL_TYPE_LONGLONG);
    reads(&signed, b"-9223372036854775808", DbValue::Int(i64::MIN));
    reads(&signed, b"9223372036854775807", DbValue::Int(i64::MAX));
    refuses(&signed, b"9223372036854775808");
    refuses(&signed, b"1.5");
    refuses(&signed, b"");
    let unsigned = column(
        ColumnType::MYSQL_TYPE_LONGLONG,
        ColumnFlags::UNSIGNED_FLAG,
        BINARY,
    );
    assert_eq!(unsigned.kind, Kind::Unsigned);
    reads(&unsigned, b"18446744073709551615", DbValue::UInt(u64::MAX));
    reads(&unsigned, b"0", DbValue::UInt(0));
    refuses(&unsigned, b"-1");
}

#[test]
fn floating_point_values_are_parsed_from_the_servers_text() {
    reads(
        &plain(ColumnType::MYSQL_TYPE_FLOAT),
        b"3.25",
        DbValue::Float(3.25),
    );
    reads(
        &plain(ColumnType::MYSQL_TYPE_DOUBLE),
        b"1.7976931348623157e308",
        DbValue::Double(f64::MAX),
    );
    refuses(&plain(ColumnType::MYSQL_TYPE_DOUBLE), b"one");
}

#[test]
fn decimals_stay_text() {
    let decimal = plain(ColumnType::MYSQL_TYPE_NEWDECIMAL);
    let digits = "99999999999999999999999999999999999.999999999999999999999999999999";
    reads(
        &decimal,
        digits.as_bytes(),
        DbValue::Decimal(digits.to_owned()),
    );
    reads(&decimal, b"-0.50", DbValue::Decimal("-0.50".to_owned()));
    reads(&decimal, b"12", DbValue::Decimal("12".to_owned()));
    for invalid in [&b""[..], b"-", b".5", b"1e5", b"1.2.3", b"+1"] {
        refuses(&decimal, invalid);
    }
}

#[test]
fn text_is_utf8_and_other_bytes_are_kept() {
    let text = plain(ColumnType::MYSQL_TYPE_VAR_STRING);
    reads(
        &text,
        "Oʻzbekiston, Ўзбекистон, 😀".as_bytes(),
        DbValue::Text("Oʻzbekiston, Ўзбекистон, 😀".to_owned()),
    );
    reads(&text, b"", DbValue::Text(String::new()));
    // Not UTF-8, for example after the user's own SET NAMES: the bytes are kept, not replaced.
    reads(
        &text,
        &[0x63, 0x61, 0x66, 0xE9],
        DbValue::Bytes(vec![0x63, 0x61, 0x66, 0xE9]),
    );
    let binary = column(ColumnType::MYSQL_TYPE_BLOB, ColumnFlags::empty(), BINARY);
    reads(&binary, &[0xDE, 0xAD], DbValue::Bytes(vec![0xDE, 0xAD]));
    reads(&binary, b"", DbValue::Bytes(Vec::new()));
}

#[test]
fn bits_keep_their_width() {
    let reader = |length| {
        ColumnReader::new(
            &Column::new(ColumnType::MYSQL_TYPE_BIT)
                .with_name(b"c")
                .with_character_set(BINARY)
                .with_column_length(length),
        )
    };
    reads(&reader(1), &[1], DbValue::Bit { bits: 1, width: 1 });
    reads(
        &reader(10),
        &[0x02, 0x01],
        DbValue::Bit {
            bits: 0x201,
            width: 10,
        },
    );
    reads(
        &reader(64),
        &[0xFF; 8],
        DbValue::Bit {
            bits: u64::MAX,
            width: 64,
        },
    );
    refuses(&reader(64), &[0xFF; 9]);
    refuses(&reader(8), &[]);
}

#[test]
fn years_dates_and_zero_dates() {
    reads(
        &plain(ColumnType::MYSQL_TYPE_YEAR),
        b"2155",
        DbValue::Year(2155),
    );
    reads(
        &plain(ColumnType::MYSQL_TYPE_YEAR),
        b"0000",
        DbValue::Year(0),
    );
    let date = plain(ColumnType::MYSQL_TYPE_DATE);
    let day = |year, month, day| DbValue::Date(Date { year, month, day });
    reads(&date, b"2026-12-16", day(2026, 12, 16));
    reads(&date, b"0000-00-00", day(0, 0, 0));
    reads(&date, b"2026-00-00", day(2026, 0, 0));
    for invalid in [
        &b"2026-13-01"[..],
        b"2026-12-32",
        b"26-12-16",
        b"2026-12-16 00:00:00",
        b"2026/12/16",
    ] {
        refuses(&date, invalid);
    }
}

#[test]
fn times_are_durations_with_microseconds() {
    let time = plain(ColumnType::MYSQL_TYPE_TIME);
    let duration = |negative, hours, minutes, seconds, microseconds| {
        DbValue::Time(Time {
            negative,
            hours,
            minutes,
            seconds,
            microseconds,
        })
    };
    reads(
        &time,
        b"13:45:30.123456",
        duration(false, 13, 45, 30, 123_456),
    );
    reads(&time, b"-838:59:59.000000", duration(true, 838, 59, 59, 0));
    reads(&time, b"838:59:59", duration(false, 838, 59, 59, 0));
    reads(&time, b"00:00:00.5", duration(false, 0, 0, 0, 500_000));
    reads(&time, b"1:02:03", duration(false, 1, 2, 3, 0));
    for invalid in [
        &b"1000:00:00"[..],
        b"12:60:00",
        b"12:00:60",
        b"12:00",
        b"12:00:00.1234567",
        b"12:00:00.",
    ] {
        refuses(&time, invalid);
    }
}

#[test]
fn datetimes_and_timestamps_are_kept_as_written() {
    let at = |date: (u16, u8, u8), hour, minute, second, microseconds| {
        DbValue::DateTime(DateTime {
            date: Date {
                year: date.0,
                month: date.1,
                day: date.2,
            },
            hour,
            minute,
            second,
            microseconds,
        })
    };
    for column_type in [
        ColumnType::MYSQL_TYPE_DATETIME,
        ColumnType::MYSQL_TYPE_TIMESTAMP,
    ] {
        let reader = plain(column_type);
        reads(
            &reader,
            b"9999-12-31 23:59:59.999999",
            at((9999, 12, 31), 23, 59, 59, 999_999),
        );
        reads(&reader, b"0000-00-00 00:00:00", at((0, 0, 0), 0, 0, 0, 0));
        reads(
            &reader,
            b"2026-12-00 10:00:00",
            at((2026, 12, 0), 10, 0, 0, 0),
        );
        for invalid in [
            &b"2026-12-16 24:00:00"[..],
            b"2026-12-16T10:00:00",
            b"2026-12-16 1:00:00",
            b"2026-12-16",
        ] {
            refuses(&reader, invalid);
        }
    }
}

#[test]
fn json_enum_and_set_values() {
    reads(
        &plain(ColumnType::MYSQL_TYPE_JSON),
        br#"{"n": 1}"#,
        DbValue::Json(r#"{"n": 1}"#.to_owned()),
    );
    let enumeration = column(
        ColumnType::MYSQL_TYPE_STRING,
        ColumnFlags::ENUM_FLAG,
        UTF8MB4,
    );
    reads(&enumeration, b"medium", DbValue::Enum("medium".to_owned()));
    let set = column(
        ColumnType::MYSQL_TYPE_STRING,
        ColumnFlags::SET_FLAG,
        UTF8MB4,
    );
    reads(
        &set,
        b"red,blue",
        DbValue::Set(vec!["red".to_owned(), "blue".to_owned()]),
    );
    reads(&set, b"", DbValue::Set(Vec::new()));
    refuses(&plain(ColumnType::MYSQL_TYPE_JSON), &[0xFF]);
}

#[test]
fn geometry_is_an_srid_and_well_known_binary() {
    let geometry = column(
        ColumnType::MYSQL_TYPE_GEOMETRY,
        ColumnFlags::empty(),
        BINARY,
    );
    // POINT(1 2) with SRID 4326: the SRID little-endian, then the WKB.
    let mut wkb = vec![0x01, 0x01, 0x00, 0x00, 0x00];
    wkb.extend_from_slice(&1.0_f64.to_le_bytes());
    wkb.extend_from_slice(&2.0_f64.to_le_bytes());
    let mut bytes = 4326_u32.to_le_bytes().to_vec();
    bytes.extend_from_slice(&wkb);
    reads(&geometry, &bytes, DbValue::Geometry { srid: 4326, wkb });
    refuses(&geometry, &[0, 0, 0, 0]);
}

#[test]
fn values_of_the_binary_protocol_and_of_null_columns_are_refused() {
    let reader = plain(ColumnType::MYSQL_TYPE_LONG);
    assert!(matches!(
        reader.value(Value::Int(1)),
        Err(DbError::Driver { .. })
    ));
    refuses(&plain(ColumnType::MYSQL_TYPE_NULL), b"1");
}

#[test]
fn errors_name_the_column_but_never_the_value() {
    let reader = ColumnReader::new(
        &Column::new(ColumnType::MYSQL_TYPE_DATE)
            .with_name(b"birthday")
            .with_character_set(BINARY),
    );
    match read(&reader, b"secret-value") {
        Err(DbError::Driver { message }) => {
            assert_eq!(
                message,
                "a value of the column \"birthday\" cannot be read as DATE"
            );
        }
        other => panic!("{other:?}"),
    }
}
