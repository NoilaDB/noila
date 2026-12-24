//! Copying rows (T3.6, ADR-0034): each format with the awkward values of the `noila_fixture` database (MASTER.md
//! §11.2): NULL next to the empty string and the text "NULL", the languages of the UI, emoji, tabs, line breaks,
//! quotes and backslashes, the limits of the number types, zero dates, BIT, SET, JSON, bytes and geometry.

use super::FakeDialect;
use crate::{
    ColumnValue, CopyError, CopyFormat, CopyRows, CopyValue, EditProblem, EditValue, TableRef,
    cell_value_sql, copy_text,
};

fn text(value: &str) -> CopyValue {
    CopyValue::Text(value.to_owned())
}

fn number(value: &str) -> CopyValue {
    CopyValue::Number(value.to_owned())
}

fn exact(value: &str) -> CopyValue {
    CopyValue::Exact(value.to_owned())
}

fn rows(columns: &[&str], rows: Vec<Vec<CopyValue>>) -> CopyRows {
    CopyRows {
        table: "te`xts".to_owned(),
        columns: columns.iter().map(|name| (*name).to_owned()).collect(),
        rows,
        timestamp_zone: None,
    }
}

#[track_caller]
fn copied(format: CopyFormat, rows: &CopyRows) -> String {
    match copy_text(&FakeDialect, format, rows) {
        Ok(text) => text,
        Err(error) => panic!("{format:?}: {error}"),
    }
}

/// The rows of `noila_fixture.texts` that a format can get wrong, and the text "NULL".
fn texts() -> CopyRows {
    rows(
        &["id", "value"],
        vec![
            vec![number("1"), text("Oʻzbekiston, gʻalaba")],
            vec![number("3"), text("Привет, мир! Ёлка")],
            vec![number("4"), text("😀 👨‍👩‍👧 🇺🇿")],
            vec![number("5"), text("")],
            vec![number("6"), CopyValue::Null],
            vec![
                number("7"),
                text("tab\there, newline\nhere, quote ' and backslash \\"),
            ],
            vec![number("8"), text("NULL")],
            vec![number("9"), text("say \"hi\"\r\n")],
            vec![number("10"), text(" padded ")],
        ],
    )
}

#[test]
fn csv_quotes_what_a_reader_could_misread() {
    assert_eq!(
        copied(CopyFormat::Csv, &texts()),
        "id,value\r\n\
         1,\"Oʻzbekiston, gʻalaba\"\r\n\
         3,\"Привет, мир! Ёлка\"\r\n\
         4,😀 👨‍👩‍👧 🇺🇿\r\n\
         5,\"\"\r\n\
         6,\r\n\
         7,\"tab\there, newline\nhere, quote ' and backslash \\\"\r\n\
         8,\"NULL\"\r\n\
         9,\"say \"\"hi\"\"\r\n\"\r\n\
         10,\" padded \"\r\n"
    );
}

#[test]
fn tsv_separates_with_tabs_and_quotes_like_csv() {
    assert_eq!(
        copied(CopyFormat::Tsv, &texts()),
        "id\tvalue\n\
         1\tOʻzbekiston, gʻalaba\n\
         3\tПривет, мир! Ёлка\n\
         4\t😀 👨‍👩‍👧 🇺🇿\n\
         5\t\"\"\n\
         6\t\n\
         7\t\"tab\there, newline\nhere, quote ' and backslash \\\"\n\
         8\t\"NULL\"\n\
         9\t\"say \"\"hi\"\"\r\n\"\n\
         10\t\" padded \"\n"
    );
}

#[test]
fn json_keeps_null_the_empty_string_and_the_text_null_apart() {
    let json = copied(CopyFormat::Json, &texts());
    let read: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    assert_eq!(
        read,
        serde_json::json!([
            {"id": 1, "value": "Oʻzbekiston, gʻalaba"},
            {"id": 3, "value": "Привет, мир! Ёлка"},
            {"id": 4, "value": "😀 👨‍👩‍👧 🇺🇿"},
            {"id": 5, "value": ""},
            {"id": 6, "value": null},
            {"id": 7, "value": "tab\there, newline\nhere, quote ' and backslash \\"},
            {"id": 8, "value": "NULL"},
            {"id": 9, "value": "say \"hi\"\r\n"},
            {"id": 10, "value": " padded "},
        ])
    );
    // One row per line.
    assert!(
        json.starts_with("[\n  {\"id\": 1, \"value\": \"Oʻ"),
        "{json}"
    );
    assert!(json.ends_with("\"}\n]\n"), "{json}");
}

#[test]
fn sql_writes_one_insert_per_row_through_the_dialect() {
    let mut some = texts();
    some.rows
        .retain(|row| [number("5"), number("6"), number("7"), number("8")].contains(&row[0]));
    assert_eq!(
        copied(CopyFormat::SqlInsert, &some),
        "INSERT INTO `te``xts` (`id`, `value`) VALUES (5, '');\n\
         INSERT INTO `te``xts` (`id`, `value`) VALUES (6, NULL);\n\
         INSERT INTO `te``xts` (`id`, `value`) VALUES (7, 'tab\there, newline\nhere, quote '' and backslash \\');\n\
         INSERT INTO `te``xts` (`id`, `value`) VALUES (8, 'NULL');\n"
    );
}

/// The limits and the special types of `noila_fixture.all_types` and `zero_dates`.
fn special() -> CopyRows {
    rows(
        &[
            "big", "decimal", "double", "bit", "zero", "set", "none", "json", "bytes", "shape",
        ],
        vec![vec![
            exact("18446744073709551615"),
            exact("99999999999999999999999999999999999.999999999999999999999999999999"),
            number("1.7976931348623157e+308"),
            CopyValue::Bits("0101".to_owned()),
            text("0000-00-00 00:00:00"),
            CopyValue::Members(vec!["red".to_owned(), "blue".to_owned()]),
            CopyValue::Members(Vec::new()),
            CopyValue::Json(r#"{"n": 1.10, "name": "Noila"}"#.to_owned()),
            CopyValue::Bytes(vec![0x00, 0xFF, 0x27]),
            CopyValue::Geometry {
                srid: 4326,
                wkb: vec![0x01, 0x01],
            },
        ]],
    )
}

#[test]
fn special_types_are_written_whole_in_every_format() {
    let decimal = "99999999999999999999999999999999999.999999999999999999999999999999";
    assert_eq!(
        copied(CopyFormat::Csv, &special()),
        format!(
            "big,decimal,double,bit,zero,set,none,json,bytes,shape\r\n\
             18446744073709551615,{decimal},1.7976931348623157e+308,0101,0000-00-00 00:00:00,\"red,blue\",\"\",\
             \"{{\"\"n\"\": 1.10, \"\"name\"\": \"\"Noila\"\"}}\",0x00ff27,SRID=4326;0101\r\n"
        )
    );
    // Numbers that a double cannot hold are strings, and a document keeps the digits that it was written with.
    assert_eq!(
        copied(CopyFormat::Json, &special()),
        format!(
            "[\n  {{\"big\": \"18446744073709551615\", \"decimal\": \"{decimal}\", \
             \"double\": 1.7976931348623157e+308, \"bit\": \"0101\", \"zero\": \"0000-00-00 00:00:00\", \
             \"set\": [\"red\", \"blue\"], \"none\": [], \"json\": {{\"n\": 1.10, \"name\": \"Noila\"}}, \
             \"bytes\": \"0x00ff27\", \"shape\": {{\"srid\": 4326, \"wkb\": \"0101\"}}}}\n]\n"
        )
    );
    let sql = copied(CopyFormat::SqlInsert, &special());
    assert!(
        sql.ends_with(&format!(
            "VALUES (18446744073709551615, {decimal}, 1.7976931348623157e+308, B'0101', '0000-00-00 00:00:00', \
             'red,blue', '', '{{\"n\": 1.10, \"name\": \"Noila\"}}', X'00FF27', geometry(4326, X'0101'));\n"
        )),
        "{sql}"
    );
}

#[test]
fn values_alone_have_no_names_and_one_value_is_its_text() {
    let one = |value| copied(CopyFormat::Values, &rows(&["value"], vec![vec![value]]));
    assert_eq!(one(text("say \"hi\"\n")), "say \"hi\"\n");
    assert_eq!(one(CopyValue::Null), "");
    assert_eq!(one(text("NULL")), "NULL");
    assert_eq!(
        copied(
            CopyFormat::Values,
            &rows(
                &["a", "b"],
                vec![
                    vec![number("1"), text("x")],
                    vec![CopyValue::Null, text("")]
                ]
            )
        ),
        "1\tx\n\t\"\""
    );
}

#[test]
fn a_new_rows_default_is_no_value() {
    let new = rows(&["id", "label"], vec![vec![CopyValue::Default, text("x")]]);
    assert_eq!(copied(CopyFormat::Csv, &new), "id,label\r\n,x\r\n");
    assert_eq!(
        copied(CopyFormat::Json, &new),
        "[\n  {\"label\": \"x\"}\n]\n"
    );
    assert_eq!(
        copied(CopyFormat::SqlInsert, &new),
        "INSERT INTO `te``xts` (`id`, `label`) VALUES (DEFAULT, 'x');\n"
    );
}

#[test]
fn sql_names_the_time_zone_of_timestamps_on_one_line() {
    let mut stamped = rows(&["at"], vec![vec![text("2026-12-24 10:00:00")]]);
    stamped.timestamp_zone = Some("+05:00\nDROP TABLE x;".to_owned());
    assert_eq!(
        copied(CopyFormat::SqlInsert, &stamped),
        "-- TIMESTAMP values are in the session time zone +05:00DROP TABLE x;.\n\
         INSERT INTO `te``xts` (`at`) VALUES ('2026-12-24 10:00:00');\n"
    );
    assert_eq!(
        copied(CopyFormat::Csv, &stamped),
        "at\r\n2026-12-24 10:00:00\r\n"
    );
}

#[test]
fn text_that_is_not_what_it_says_never_becomes_sql_or_json_syntax() {
    for value in [
        number("1); DROP TABLE x; --"),
        exact("abc"),
        CopyValue::Bits("01'".to_owned()),
        CopyValue::Bits(String::new()),
    ] {
        assert_eq!(
            copy_text(
                &FakeDialect,
                CopyFormat::SqlInsert,
                &rows(&["n"], vec![vec![value]])
            ),
            Err(CopyError::NotANumber("n".to_owned()))
        );
    }
    let json = |value| copied(CopyFormat::Json, &rows(&["v"], vec![vec![value]]));
    assert_eq!(json(number("+.5")), "[\n  {\"v\": \"+.5\"}\n]\n");
    assert_eq!(
        json(CopyValue::Json("{oops".to_owned())),
        "[\n  {\"v\": \"{oops\"}\n]\n"
    );
}

#[test]
fn nothing_and_uneven_rows_are_not_copied() {
    for format in [
        CopyFormat::Values,
        CopyFormat::Csv,
        CopyFormat::Tsv,
        CopyFormat::Json,
        CopyFormat::SqlInsert,
    ] {
        let copy = |rows| copy_text(&FakeDialect, format, &rows);
        assert_eq!(copy(rows(&["a"], vec![])), Err(CopyError::Empty));
        assert_eq!(copy(rows(&[], vec![vec![]])), Err(CopyError::Empty));
        assert_eq!(
            copy(rows(&["a", "b"], vec![vec![number("1")]])),
            Err(CopyError::Uneven)
        );
    }
}

#[test]
fn a_whole_value_is_read_by_the_rows_key() {
    let table = TableRef {
        database: "shop".to_owned(),
        name: "or`ders".to_owned(),
    };
    let description = super::edit::orders();
    let part = |column: &str, value| ColumnValue {
        column: column.to_owned(),
        value,
    };
    let key = vec![
        part("id", EditValue::Number("7".to_owned())),
        part("region", EditValue::Text("eu".to_owned())),
    ];
    let sql = |key: &[ColumnValue], column| {
        cell_value_sql(&FakeDialect, &table, &description, key, column)
    };
    assert_eq!(
        sql(&key, "note"),
        Ok("SELECT `note` FROM `shop`.`or``ders` WHERE `region` = 'eu' AND `id` = 7".to_owned())
    );
    assert_eq!(
        sql(&key, "absent"),
        Err(EditProblem::UnknownColumn("absent".to_owned()))
    );
    assert_eq!(sql(&key[..1], "note"), Err(EditProblem::KeyMismatch));
    assert_eq!(sql(&[], "note"), Err(EditProblem::KeyMismatch));
}
