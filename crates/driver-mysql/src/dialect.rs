//! The SQL syntax of MySQL and MariaDB.

use std::fmt::Write as _;

use noila_core::{ConditionError, ConditionProblem, SqlDialect};

/// MySQL and MariaDB syntax. Both quote identifiers with backticks.
#[derive(Debug, Clone, Copy, Default)]
pub struct MySqlDialect;

impl SqlDialect for MySqlDialect {
    /// `name` in backticks, with each backtick in it doubled. This holds whatever the session's SQL mode is:
    /// `ANSI_QUOTES` adds double quotes as identifier quotes, but backticks still quote.
    fn quote_identifier(&self, name: &str) -> String {
        format!("`{}`", name.replace('`', "``"))
    }

    /// `value` in single quotes with each quote doubled, which every SQL mode reads alike, as long as `value`
    /// holds no backslash: `NO_BACKSLASH_ESCAPES` decides whether a backslash escapes. A value with a backslash or
    /// a control character is written as its UTF-8 bytes in hex with the `_utf8mb4` introducer, which no mode
    /// changes. Either is a utf8mb4 string, compared with a column in the column's collation (ADR-0031).
    fn quote_string(&self, value: &str) -> String {
        if value
            .chars()
            .any(|character| character == '\\' || character.is_control())
        {
            format!("_utf8mb4 X'{}'", hex(value.as_bytes()))
        } else {
            format!("'{}'", value.replace('\'', "''"))
        }
    }

    fn quote_bytes(&self, bytes: &[u8]) -> String {
        format!("X'{}'", hex(bytes))
    }

    fn quote_bits(&self, bits: &str) -> String {
        format!("b'{bits}'")
    }

    /// The server's own storage format, which it also sends: the SRID in four little-endian bytes, then the WKB.
    /// `ST_GeomFromWKB` would need the axis order for a geographic SRID on MySQL, an option that MariaDB lacks.
    fn quote_geometry(&self, srid: u32, wkb: &[u8]) -> String {
        format!("X'{}{}'", hex(&srid.to_le_bytes()), hex(wkb))
    }

    fn pagination(&self, limit: u64, offset: u64) -> String {
        format!("LIMIT {limit} OFFSET {offset}")
    }

    /// Refuses, anywhere in `condition`, a semicolon (with multiple statements on, it would end the SELECT) and a
    /// backslash (whether it escapes a quote depends on the SQL mode, so quotes could not be told apart). Then,
    /// outside strings and quoted names, a comment (`#`, `--`, `/*`, which also starts MySQL's executable comments)
    /// and parentheses that do not match. A condition that passes stays inside the parentheses that it is put in.
    fn check_condition(&self, condition: &str) -> Result<(), ConditionError> {
        let refuse = |problem, offset| Err(ConditionError { problem, offset });
        let characters: Vec<char> = condition.chars().collect();
        for (offset, character) in characters.iter().enumerate() {
            match character {
                ';' => return refuse(ConditionProblem::Semicolon, offset),
                '\\' => return refuse(ConditionProblem::Backslash, offset),
                _ => {}
            }
        }
        let mut open = Vec::new();
        let mut at = 0;
        while let Some(&character) = characters.get(at) {
            let next = characters.get(at + 1).copied();
            match character {
                '\'' | '"' | '`' => {
                    // Without backslashes, a quote character inside is written twice in every mode.
                    let start = at;
                    at += 1;
                    loop {
                        match characters.get(at) {
                            None => return refuse(ConditionProblem::UnclosedQuote, start),
                            Some(&inside) if inside == character => {
                                if characters.get(at + 1) == Some(&character) {
                                    at += 2;
                                } else {
                                    break;
                                }
                            }
                            Some(_) => at += 1,
                        }
                    }
                }
                '#' => return refuse(ConditionProblem::Comment, at),
                '-' if next == Some('-') => return refuse(ConditionProblem::Comment, at),
                '/' if next == Some('*') => return refuse(ConditionProblem::Comment, at),
                '(' => open.push(at),
                // The guard pops the opening parenthesis that this one closes.
                ')' if open.pop().is_none() => {
                    return refuse(ConditionProblem::UnmatchedParenthesis, at);
                }
                _ => {}
            }
            at += 1;
        }
        match open.first() {
            Some(&offset) => refuse(ConditionProblem::UnclosedParenthesis, offset),
            None => Ok(()),
        }
    }

    /// `<=>`, MySQL's and MariaDB's NULL-safe equality.
    fn not_distinct(&self, left: &str, right: &str) -> String {
        format!("{left} <=> {right}")
    }

    /// False for FLOAT, which the server compares as a DOUBLE, so that the shortest text of a FLOAT does not equal
    /// it; for MySQL's JSON, which compares a string as a JSON string; and for the spatial types. The type is
    /// `information_schema.COLUMNS.COLUMN_TYPE`, such as `float unsigned` or `float(7,4)`. MariaDB's JSON is a
    /// `longtext` and compares as text.
    fn compares_exactly(&self, data_type: &str) -> bool {
        let base = data_type
            .split(['(', ' '])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        !matches!(
            base.as_str(),
            "float"
                | "json"
                | "geometry"
                | "point"
                | "linestring"
                | "polygon"
                | "multipoint"
                | "multilinestring"
                | "multipolygon"
                | "geometrycollection"
                | "geomcollection"
        )
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02X}");
    }
    text
}
