//! The SQL syntax of MySQL and MariaDB.

use noila_core::SqlDialect;

/// MySQL and MariaDB syntax. Both quote identifiers with backticks.
#[derive(Debug, Clone, Copy, Default)]
pub struct MySqlDialect;

impl SqlDialect for MySqlDialect {
    /// `name` in backticks, with each backtick in it doubled. This holds whatever the session's SQL mode is:
    /// `ANSI_QUOTES` adds double quotes as identifier quotes, but backticks still quote.
    fn quote_identifier(&self, name: &str) -> String {
        format!("`{}`", name.replace('`', "``"))
    }
}
