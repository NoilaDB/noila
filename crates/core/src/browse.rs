//! The SELECT that shows a table's or view's rows in the data tab, with its filters, sort and page (MASTER.md §13
//! T3.3, ADR-0031). It is built only through a [`SqlDialect`], so that this module writes no engine syntax besides
//! the SQL standard's `SELECT`, `WHERE`, `ORDER BY`, `LIKE … ESCAPE` and `IS NULL`.
//!
//! Every value of a filter becomes a literal of the dialect, and every column name a quoted identifier. The user's
//! own condition is the only SQL that is not built here: the dialect checks that it is one expression, which cannot
//! end the statement or change its shape (see [`SqlDialect::check_condition`]).

use std::fmt;

use crate::{SqlDialect, TableDescription, TableRef};

/// How a filter compares a column with its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterOperator {
    /// `=`.
    Equal,
    /// `<>`. Rows whose value is NULL do not match, as in SQL.
    NotEqual,
    /// `<`.
    Less,
    /// `<=`.
    LessOrEqual,
    /// `>`.
    Greater,
    /// `>=`.
    GreaterOrEqual,
    /// The value holds the text anywhere.
    Contains,
    /// The value does not hold the text. Rows whose value is NULL do not match, as in SQL.
    NotContains,
    /// The value starts with the text.
    StartsWith,
    /// The value ends with the text.
    EndsWith,
    /// The value is NULL; the filter has no value.
    IsNull,
    /// The value is not NULL; the filter has no value.
    IsNotNull,
}

impl FilterOperator {
    fn needs_value(self) -> bool {
        !matches!(self, Self::IsNull | Self::IsNotNull)
    }

    /// The pattern of a `LIKE` operator around its escaped text, or `None` for the other operators.
    fn pattern(self) -> Option<(&'static str, &'static str, bool)> {
        match self {
            Self::Contains => Some(("%", "%", false)),
            Self::NotContains => Some(("%", "%", true)),
            Self::StartsWith => Some(("", "%", false)),
            Self::EndsWith => Some(("%", "", false)),
            _ => None,
        }
    }
}

/// The value of a filter, as the user typed it, with the kind of literal it becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterValue {
    /// A string literal.
    Text(String),
    /// A number literal, written as it is once it is checked to be a decimal number: a number column is compared
    /// with a number, so that a BIGINT beyond 2^53 or a DECIMAL is compared exactly, not as a double.
    Number(String),
    /// Bytes in hexadecimal, with or without `0x`, as the grid shows a binary value.
    Hex(String),
}

/// One condition of the filter builder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    /// The column's name.
    pub column: String,
    /// How the column is compared.
    pub operator: FilterOperator,
    /// The value it is compared with; ignored by [`FilterOperator::IsNull`] and [`FilterOperator::IsNotNull`].
    pub value: Option<FilterValue>,
}

/// The order of a sort key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    /// Smallest first.
    Ascending,
    /// Largest first.
    Descending,
}

/// A column that the rows are sorted by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortKey {
    /// The column's name.
    pub column: String,
    /// Its order.
    pub direction: SortDirection,
}

/// What the data tab asks for: the rows that match the filters and the condition, sorted, one page of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Browse {
    /// The filter builder's conditions.
    pub filters: Vec<Filter>,
    /// Whether a row matches when any filter matches, rather than all of them.
    pub match_any: bool,
    /// The user's own condition, as SQL, or `None`. Rows must match it and the filters.
    pub condition: Option<String>,
    /// The sort keys, first key first.
    pub order: Vec<SortKey>,
    /// The most rows to return.
    pub limit: u64,
    /// The rows to skip before them.
    pub offset: u64,
}

/// Why a [`Browse`] cannot become SQL. Filters are counted from 1, as the user sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowseError {
    /// The filter compares with a value, and has none.
    MissingValue {
        /// The filter's number.
        filter: usize,
    },
    /// The filter's value is meant as a number, and it is not a decimal number.
    NotANumber {
        /// The filter's number.
        filter: usize,
    },
    /// The filter's value is meant as bytes, and it is not an even count of hexadecimal digits.
    NotHex {
        /// The filter's number.
        filter: usize,
    },
    /// The filter matches a pattern, which is text, and its value is bytes.
    PatternNotText {
        /// The filter's number.
        filter: usize,
    },
    /// The user's condition is not one expression that the dialect accepts.
    Condition(ConditionError),
}

impl fmt::Display for BrowseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingValue { filter } => {
                write!(formatter, "Filter {filter} needs a value to compare with.")
            }
            Self::NotANumber { filter } => write!(
                formatter,
                "The value of filter {filter} is not a number. Write it with digits, an optional sign, a decimal point and an exponent, such as -12.5 or 1e6."
            ),
            Self::NotHex { filter } => write!(
                formatter,
                "The value of filter {filter} is not hexadecimal bytes. Write two digits 0-9 or a-f for each byte, with or without 0x."
            ),
            Self::PatternNotText { filter } => write!(
                formatter,
                "Filter {filter} looks for text in the value, so its value must be text."
            ),
            Self::Condition(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for BrowseError {}

/// What is wrong with the user's condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionProblem {
    /// A semicolon, which could end the statement.
    Semicolon,
    /// A backslash, whose meaning in a string depends on the session's SQL mode.
    Backslash,
    /// A comment, which could hide the rest of the statement.
    Comment,
    /// A quote that is not closed.
    UnclosedQuote,
    /// A closing parenthesis without an opening one.
    UnmatchedParenthesis,
    /// An opening parenthesis that is not closed.
    UnclosedParenthesis,
}

/// Why the dialect refused the user's condition, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConditionError {
    /// What is wrong.
    pub problem: ConditionProblem,
    /// The character where it is, counted from 0.
    pub offset: usize,
}

impl fmt::Display for ConditionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.problem {
            ConditionProblem::Semicolon => {
                "The condition holds a semicolon. It is one condition, not a statement."
            }
            ConditionProblem::Backslash => {
                "The condition holds a backslash, whose meaning depends on the server's SQL mode. Use a filter to look for text with a backslash."
            }
            ConditionProblem::Comment => "The condition holds a comment.",
            ConditionProblem::UnclosedQuote => "A quote in the condition is not closed.",
            ConditionProblem::UnmatchedParenthesis => {
                "A closing parenthesis in the condition has no opening one."
            }
            ConditionProblem::UnclosedParenthesis => {
                "An opening parenthesis in the condition is not closed."
            }
        };
        write!(formatter, "{what} (at character {})", self.offset + 1)
    }
}

/// A [`Browse`] whose values and condition were checked, so that it always becomes SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedBrowse {
    browse: Browse,
}

impl Browse {
    /// Checks every value and the condition with `dialect`. An empty or blank condition counts as none.
    ///
    /// # Errors
    ///
    /// The first [`BrowseError`] found, filters first.
    pub fn check(mut self, dialect: &dyn SqlDialect) -> Result<CheckedBrowse, BrowseError> {
        for (index, filter) in self.filters.iter_mut().enumerate() {
            let number = index + 1;
            if !filter.operator.needs_value() {
                filter.value = None;
                continue;
            }
            let pattern = filter.operator.pattern().is_some();
            match &mut filter.value {
                None => return Err(BrowseError::MissingValue { filter: number }),
                Some(FilterValue::Text(_)) => {}
                Some(FilterValue::Number(text)) if pattern => {
                    // A pattern is text: "12" finds 120 and 512.
                    filter.value = Some(FilterValue::Text(std::mem::take(text)));
                }
                Some(FilterValue::Number(text)) => {
                    let trimmed = text.trim();
                    if !is_decimal_number(trimmed) {
                        return Err(BrowseError::NotANumber { filter: number });
                    }
                    *text = trimmed.to_owned();
                }
                Some(FilterValue::Hex(_)) if pattern => {
                    return Err(BrowseError::PatternNotText { filter: number });
                }
                Some(FilterValue::Hex(text)) => {
                    if hex_bytes(text).is_none() {
                        return Err(BrowseError::NotHex { filter: number });
                    }
                }
            }
        }
        self.condition = self
            .condition
            .filter(|condition| !condition.trim().is_empty());
        if let Some(condition) = &self.condition {
            dialect
                .check_condition(condition)
                .map_err(BrowseError::Condition)?;
        }
        Ok(CheckedBrowse { browse: self })
    }
}

impl CheckedBrowse {
    /// The SELECT of `table`'s rows. `row_key` names columns that identify a row, such as the primary key's: they
    /// follow the sort keys, so that the order is total and each row is on exactly one page. Without them, rows
    /// whose sort keys are equal may come in another order on each page.
    #[must_use]
    pub fn sql(&self, dialect: &dyn SqlDialect, table: &TableRef, row_key: &[String]) -> String {
        let browse = &self.browse;
        let mut sql = format!(
            "SELECT * FROM {}.{}",
            dialect.quote_identifier(&table.database),
            dialect.quote_identifier(&table.name)
        );
        let mut conditions = Vec::new();
        if !browse.filters.is_empty() {
            let joiner = if browse.match_any { " OR " } else { " AND " };
            let filters: Vec<String> = browse
                .filters
                .iter()
                .map(|filter| filter_sql(dialect, filter))
                .collect();
            conditions.push(format!("({})", filters.join(joiner)));
        }
        if let Some(condition) = &browse.condition {
            conditions.push(format!("({condition})"));
        }
        if !conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conditions.join(" AND "));
        }
        let mut keys: Vec<String> = browse
            .order
            .iter()
            .map(|key| {
                let column = dialect.quote_identifier(&key.column);
                match key.direction {
                    SortDirection::Ascending => column,
                    SortDirection::Descending => format!("{column} DESC"),
                }
            })
            .collect();
        for column in row_key {
            if !browse.order.iter().any(|key| &key.column == column) {
                keys.push(dialect.quote_identifier(column));
            }
        }
        if !keys.is_empty() {
            sql.push_str(" ORDER BY ");
            sql.push_str(&keys.join(", "));
        }
        sql.push(' ');
        sql.push_str(&dialect.pagination(browse.limit, browse.offset));
        sql
    }
}

fn filter_sql(dialect: &dyn SqlDialect, filter: &Filter) -> String {
    let column = dialect.quote_identifier(&filter.column);
    let value = filter.value.as_ref();
    if let Some((before, after, negated)) = filter.operator.pattern() {
        let text = match value {
            Some(FilterValue::Text(text) | FilterValue::Number(text)) => text.as_str(),
            _ => "",
        };
        let pattern = format!("{before}{}{after}", escape_like(text));
        let not = if negated { "NOT " } else { "" };
        return format!(
            "{column} {not}LIKE {} ESCAPE {}",
            dialect.quote_string(&pattern),
            dialect.quote_string(&LIKE_ESCAPE.to_string())
        );
    }
    let operator = match filter.operator {
        FilterOperator::IsNull => return format!("{column} IS NULL"),
        FilterOperator::IsNotNull => return format!("{column} IS NOT NULL"),
        FilterOperator::Equal => "=",
        FilterOperator::NotEqual => "<>",
        FilterOperator::Less => "<",
        FilterOperator::LessOrEqual => "<=",
        FilterOperator::Greater => ">",
        FilterOperator::GreaterOrEqual => ">=",
        FilterOperator::Contains
        | FilterOperator::NotContains
        | FilterOperator::StartsWith
        | FilterOperator::EndsWith => unreachable!("patterns are handled above"),
    };
    let literal = match value {
        Some(FilterValue::Text(text)) => dialect.quote_string(text),
        Some(FilterValue::Number(text)) => text.clone(),
        Some(FilterValue::Hex(text)) => dialect.quote_bytes(&hex_bytes(text).unwrap_or_default()),
        None => dialect.quote_string(""),
    };
    format!("{column} {operator} {literal}")
}

/// The escape character of `LIKE` patterns: not a backslash, whose meaning depends on the SQL mode on MySQL.
const LIKE_ESCAPE: char = '!';

/// `text` with the wildcards of `LIKE` and the escape character escaped, so that it matches only itself.
fn escape_like(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '%' | '_') || character == LIKE_ESCAPE {
            escaped.push(LIKE_ESCAPE);
        }
        escaped.push(character);
    }
    escaped
}

/// Whether `text` is a decimal number in the syntax that SQL engines share: an optional sign, digits with an
/// optional decimal point, and an optional exponent.
pub(crate) fn is_decimal_number(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = |at: &mut usize| {
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at - start
    };
    let mut count = digits(&mut at);
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        count += digits(&mut at);
    }
    if count == 0 {
        return false;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        if digits(&mut at) == 0 {
            return false;
        }
    }
    at == bytes.len()
}

/// The bytes of `text`, two hexadecimal digits each, after an optional `0x` and around blanks; `None` if it is
/// not that.
#[must_use]
pub fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    let trimmed = text.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if !digits.len().is_multiple_of(2) || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).ok())
        .collect()
}

impl TableDescription {
    /// The columns that identify a row: the primary key's, or else those of the first unique index whose parts
    /// are all whole columns that cannot be NULL (§7.5). `None` if there are none, as for a view.
    #[must_use]
    pub fn row_key(&self) -> Option<Vec<String>> {
        let whole_columns = |index: &crate::IndexDescription| -> Option<Vec<String>> {
            index
                .parts
                .iter()
                .map(|part| match part {
                    crate::IndexPart::Column {
                        name,
                        prefix_length: None,
                        ..
                    } => Some(name.clone()),
                    _ => None,
                })
                .collect()
        };
        let not_null = |columns: &[String]| {
            columns.iter().all(|name| {
                self.columns
                    .iter()
                    .any(|column| &column.name == name && !column.nullable)
            })
        };
        if let Some(key) = self
            .indexes
            .iter()
            .filter(|index| index.primary)
            .find_map(whole_columns)
            .filter(|columns| !columns.is_empty())
        {
            return Some(key);
        }
        self.indexes
            .iter()
            .filter(|index| index.unique && !index.primary)
            .filter_map(whole_columns)
            .find(|columns| !columns.is_empty() && not_null(columns))
    }
}
