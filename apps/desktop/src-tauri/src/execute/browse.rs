//! What the data tab asks `browse_table` for: filters, the user's own condition, a sort and a page (T3.3,
//! ADR-0031). The request names columns and holds values; the SQL is built in `noila-core` through the engine's
//! dialect, so the webview writes no SQL besides the condition, which the dialect checks.

use noila_core::{
    Browse, BrowseError, CheckedBrowse, Filter, FilterOperator, FilterValue, SortDirection,
    SortKey, SqlDialect,
};
use serde::Deserialize;

use crate::error::{CommandError, ErrorPosition};

/// The most rows of one page.
pub const MAX_PAGE_ROWS: u32 = 10_000;

/// The rows that the data tab asks for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BrowseRequest {
    /// The filter builder's conditions.
    pub filters: Vec<FilterItem>,
    /// Whether a row matches when any filter matches, rather than all.
    pub match_any: bool,
    /// The user's own condition for the WHERE clause, or none.
    pub condition: Option<String>,
    /// The sort keys, first key first.
    pub order: Vec<SortItem>,
    /// The rows of the page, from 1 to [`MAX_PAGE_ROWS`].
    pub page_size: u32,
    /// The rows before the page.
    pub offset: u32,
}

/// One condition of the filter builder.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FilterItem {
    pub column: String,
    pub operator: FilterOperatorItem,
    /// The value to compare with; none for `isNull` and `isNotNull`.
    pub value: Option<FilterValueItem>,
}

/// How a filter compares, as `noila_core::FilterOperator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum FilterOperatorItem {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Contains,
    NotContains,
    StartsWith,
    EndsWith,
    IsNull,
    IsNotNull,
}

/// A filter's value, with the literal that it becomes: the webview chooses `number` for a number column and `hex`
/// for a binary one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(tag = "kind", content = "text", rename_all = "camelCase")]
pub enum FilterValueItem {
    Text(String),
    Number(String),
    Hex(String),
}

/// A sort key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SortItem {
    pub column: String,
    pub descending: bool,
}

impl From<FilterOperatorItem> for FilterOperator {
    fn from(operator: FilterOperatorItem) -> Self {
        match operator {
            FilterOperatorItem::Equal => Self::Equal,
            FilterOperatorItem::NotEqual => Self::NotEqual,
            FilterOperatorItem::Less => Self::Less,
            FilterOperatorItem::LessOrEqual => Self::LessOrEqual,
            FilterOperatorItem::Greater => Self::Greater,
            FilterOperatorItem::GreaterOrEqual => Self::GreaterOrEqual,
            FilterOperatorItem::Contains => Self::Contains,
            FilterOperatorItem::NotContains => Self::NotContains,
            FilterOperatorItem::StartsWith => Self::StartsWith,
            FilterOperatorItem::EndsWith => Self::EndsWith,
            FilterOperatorItem::IsNull => Self::IsNull,
            FilterOperatorItem::IsNotNull => Self::IsNotNull,
        }
    }
}

impl From<FilterValueItem> for FilterValue {
    fn from(value: FilterValueItem) -> Self {
        match value {
            FilterValueItem::Text(text) => Self::Text(text),
            FilterValueItem::Number(text) => Self::Number(text),
            FilterValueItem::Hex(text) => Self::Hex(text),
        }
    }
}

impl BrowseRequest {
    /// The checked browse, which asks for one row more than the page so that the result is marked truncated when
    /// another page follows, and the page's size.
    ///
    /// # Errors
    ///
    /// - `PAGE_SIZE_INVALID` for a page of 0 rows or more than [`MAX_PAGE_ROWS`];
    /// - `FILTER_INVALID` for a filter without the value it needs, or with a value that is not what it claims;
    /// - `CONDITION_INVALID` for a condition that the dialect refuses, with the character where the problem is.
    pub fn check(self, dialect: &dyn SqlDialect) -> Result<(CheckedBrowse, u32), CommandError> {
        if !(1..=MAX_PAGE_ROWS).contains(&self.page_size) {
            return Err(CommandError::new(
                "PAGE_SIZE_INVALID",
                format!(
                    "A page holds from 1 to {MAX_PAGE_ROWS} rows, not {}.",
                    self.page_size
                ),
            ));
        }
        let browse = Browse {
            filters: self
                .filters
                .into_iter()
                .map(|filter| Filter {
                    column: filter.column,
                    operator: filter.operator.into(),
                    value: filter.value.map(FilterValue::from),
                })
                .collect(),
            match_any: self.match_any,
            condition: self.condition,
            order: self
                .order
                .into_iter()
                .map(|key| SortKey {
                    column: key.column,
                    direction: if key.descending {
                        SortDirection::Descending
                    } else {
                        SortDirection::Ascending
                    },
                })
                .collect(),
            limit: u64::from(self.page_size) + 1,
            offset: u64::from(self.offset),
        };
        let checked = browse.check(dialect).map_err(|error| match &error {
            BrowseError::Condition(condition) => {
                let offset = u32::try_from(condition.offset + 1).unwrap_or(u32::MAX);
                CommandError::new("CONDITION_INVALID", error.to_string())
                    .with_position(ErrorPosition::Offset { offset })
            }
            _ => CommandError::new("FILTER_INVALID", error.to_string()),
        })?;
        Ok((checked, self.page_size))
    }
}
