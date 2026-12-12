//! The SQL that fills `noila_fixture.big_rows`, the table for large-result tests (MASTER.md §11.2).

use crate::HarnessError;

/// The most rows the generator makes: ten times the 1,000,000 that the specification asks for.
pub(crate) const MAX_ROWS: u64 = 10_000_000;

/// A derived table with the digits 0 to 9, so the generator needs no helper table in the fixture.
const DIGITS: &str = "(SELECT 0 AS d UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
     UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9)";

/// How many digit tables are joined to count to `rows`: the smallest `k` with `10^k >= rows`, at least 1.
pub(crate) fn digit_tables(rows: u64) -> u32 {
    let mut tables = 1;
    let mut capacity: u64 = 10;
    while capacity < rows {
        tables += 1;
        capacity = capacity.saturating_mul(10);
    }
    tables
}

/// The statements that replace `noila_fixture.big_rows` with `rows` rows, `id` 1 to `rows`. The server makes the
/// rows itself from joined digit tables, in one `INSERT … SELECT`.
pub(crate) fn sql(rows: u64) -> Result<String, HarnessError> {
    if rows == 0 || rows > MAX_ROWS {
        return Err(HarnessError::InvalidArgument(format!(
            "the generator makes 1 to {MAX_ROWS} rows, not {rows}"
        )));
    }
    let tables = digit_tables(rows);
    let from = (0..tables)
        .map(|i| format!("{DIGITS} AS d{i}"))
        .collect::<Vec<_>>()
        .join(" CROSS JOIN ");
    let number = (0..tables)
        .map(|i| {
            if i == 0 {
                "d0.d".to_owned()
            } else {
                format!("{} * d{i}.d", 10_u64.pow(i))
            }
        })
        .collect::<Vec<_>>()
        .join(" + ");
    Ok(format!(
        "DROP TABLE IF EXISTS noila_fixture.big_rows; \
         CREATE TABLE noila_fixture.big_rows (\
           id BIGINT UNSIGNED NOT NULL PRIMARY KEY, \
           n INT NOT NULL, \
           label VARCHAR(40) NOT NULL, \
           amount DECIMAL(12,2) NOT NULL, \
           created_at DATETIME NOT NULL, \
           note VARCHAR(40) NULL\
         ) ENGINE = InnoDB; \
         INSERT INTO noila_fixture.big_rows (id, n, label, amount, created_at, note) \
         SELECT s.n + 1, s.n MOD 1000, CONCAT('row ', s.n + 1), (s.n MOD 100000) / 100, \
           TIMESTAMP '2026-01-01 00:00:00' + INTERVAL s.n SECOND, \
           IF(s.n MOD 10 = 0, NULL, CONCAT('note ', s.n MOD 7)) \
         FROM (SELECT {number} AS n FROM {from}) AS s \
         WHERE s.n < {rows} \
         ORDER BY s.n;"
    ))
}
