//! A cell's whole value, for the cell viewer, and copying rows as text (MASTER.md §7.3, §13 T3.6, ADR-0034).
//!
//! The webview holds a binary value or geometry as its length and first bytes (`execute/cells.rs`). The whole value
//! is read on the tab session by the row's key, and must still have that length and those bytes. A copy whose values
//! cannot all be written whole fails, so that no shortened value is copied without a word. The webview sends the
//! cells that it shows, and `noila-core` writes the text, SQL through the engine's dialect.

use noila_core::{
    ColumnValue, CopyFormat, CopyRows, CopyValue, DbError, DbSession, DbValue, ExecOptions,
    ResultColumn, ResultSink, SqlDialect, StatementStatus, TableDescription, TableRef, async_trait,
    cell_value_sql, copy_text, hex_bytes,
};
use noila_driver_mysql::MySqlDialect;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::edit::{ColumnValueItem, values};
use crate::error::CommandError;
use crate::execute::cells::{BinaryCell, GeometryCell};
use crate::sessions::{Sessions, Target};

/// The largest value that the cell viewer reads: 16 MiB. It travels to the webview as hex.
pub const MAX_VALUE_BYTES: u32 = 16 * 1024 * 1024;

/// The most bytes of whole values that one copy reads: 64 MiB.
pub const MAX_COPY_BYTES: u64 = 64 * 1024 * 1024;

/// The whole values that are read in one round trip.
const VALUES_PER_BATCH: usize = 100;

/// A whole binary value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WholeValue {
    /// Its bytes in lowercase hex; for a spatial value, the bytes of its WKB.
    pub hex: String,
}

/// The formats of a copy, as `noila_core::CopyFormat` describes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum CopyFormatItem {
    Values,
    Csv,
    Tsv,
    Json,
    SqlInsert,
}

impl From<CopyFormatItem> for CopyFormat {
    fn from(format: CopyFormatItem) -> Self {
        match format {
            CopyFormatItem::Values => Self::Values,
            CopyFormatItem::Csv => Self::Csv,
            CopyFormatItem::Tsv => Self::Tsv,
            CopyFormatItem::Json => Self::Json,
            CopyFormatItem::SqlInsert => Self::SqlInsert,
        }
    }
}

/// A cell to copy, as the webview shows it. It says what a string means, which the cell alone does not.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum CopyCellItem {
    Null,
    /// A new row's cell without a value.
    Default,
    /// A number that a JavaScript number holds.
    Number(String),
    /// A DECIMAL, or an integer beyond ±(2^53 − 1).
    Exact(String),
    Text(String),
    Json(String),
    Members(Vec<String>),
    Bits(String),
    /// Binary data. If the preview is only its start, the whole value is read by the row's key.
    Bytes(BinaryCell),
    Geometry(GeometryCell),
}

/// Rows to copy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyRequest {
    pub format: CopyFormatItem,
    pub columns: Vec<String>,
    /// The rows, each with one cell per column.
    pub rows: Vec<Vec<CopyCellItem>>,
    /// The key of each row, as it was read, or `null` for a row that cannot be found by a key.
    pub keys: Vec<Option<Vec<ColumnValueItem>>>,
    /// The session's time zone, if a TIMESTAMP column is copied.
    pub timestamp_zone: Option<String>,
}

/// A value of which the webview holds only the start, and where it is.
struct Wanted {
    key: Vec<ColumnValue>,
    column: String,
    byte_length: u32,
    preview: String,
    /// The SRID of a spatial value.
    srid: Option<u32>,
}

impl Wanted {
    /// Whether `value` is still the one that the webview shows the start of.
    fn is(&self, value: &DbValue) -> bool {
        let (srid, bytes) = match value {
            DbValue::Bytes(bytes) => (None, bytes),
            DbValue::Geometry { srid, wkb } => (Some(*srid), wkb),
            _ => return false,
        };
        let start = &bytes[..bytes.len().min(self.preview.len() / 2)];
        srid == self.srid
            && u32::try_from(bytes.len()) == Ok(self.byte_length)
            && hex_bytes(&self.preview).is_some_and(|preview| preview == start)
    }
}

fn changed() -> CommandError {
    CommandError::new(
        "VALUE_CHANGED",
        "The value was changed or its row deleted since the rows were read. Refresh the rows and try again.",
    )
}

/// The rows of each statement of a batch.
#[derive(Default)]
struct Collected {
    statements: Vec<Vec<Vec<DbValue>>>,
}

#[async_trait]
impl ResultSink for Collected {
    async fn begin_result(&mut self, _columns: &[ResultColumn]) -> Result<(), DbError> {
        self.statements.push(Vec::new());
        Ok(())
    }

    async fn rows(&mut self, rows: Vec<Vec<DbValue>>) -> Result<(), DbError> {
        if let Some(statement) = self.statements.last_mut() {
            statement.extend(rows);
        }
        Ok(())
    }

    async fn end_statement(&mut self, _status: &StatementStatus) -> Result<(), DbError> {
        Ok(())
    }
}

/// The whole values of `wanted`, in its order. The inner error is a value that cannot be read any more.
async fn whole_values(
    session: &mut dyn DbSession,
    dialect: &dyn SqlDialect,
    table: &TableRef,
    description: &TableDescription,
    wanted: &[Wanted],
) -> Result<Result<Vec<DbValue>, CommandError>, DbError> {
    let mut whole = Vec::with_capacity(wanted.len());
    for batch in wanted.chunks(VALUES_PER_BATCH) {
        let mut statements = Vec::with_capacity(batch.len());
        for value in batch {
            match cell_value_sql(dialect, table, description, &value.key, &value.column) {
                Ok(sql) => statements.push(sql),
                Err(problem) => {
                    return Ok(Err(CommandError::new("EDIT_INVALID", problem.to_string())));
                }
            }
        }
        let mut collected = Collected::default();
        let options = ExecOptions {
            // The key finds one row; a second one would mean that it does not identify a row.
            row_limit: Some(2),
            ..ExecOptions::default()
        };
        session
            .execute_stream(&statements.join(";\n"), options, &mut collected)
            .await?;
        if collected.statements.len() != batch.len() {
            return Ok(Err(changed()));
        }
        for (value, mut rows) in batch.iter().zip(collected.statements) {
            let found = match (rows.pop(), rows.is_empty()) {
                (Some(mut row), true) => row.pop(),
                _ => None,
            };
            match found {
                Some(found) if value.is(&found) => whole.push(found),
                _ => return Ok(Err(changed())),
            }
        }
    }
    Ok(Ok(whole))
}

/// The whole value that `request` names, of `table`, read on the tab session `session_id`.
///
/// # Errors
///
/// - `VALUE_TOO_LARGE` for more than [`MAX_VALUE_BYTES`], before anything runs;
/// - `EDIT_INVALID` if the key or the column does not match the table;
/// - `VALUE_CHANGED` if the row or the value is not the one that the webview shows any more;
/// - the driver's and the session's errors.
pub async fn whole_value(
    sessions: &Sessions,
    dialect: &'static dyn SqlDialect,
    session_id: &str,
    table: TableRef,
    request: WholeValueRequest,
) -> Result<WholeValue, CommandError> {
    let shown = request.shown;
    if shown.byte_length > MAX_VALUE_BYTES {
        return Err(CommandError::new(
            "VALUE_TOO_LARGE",
            format!(
                "The value has {} bytes. Values of up to {MAX_VALUE_BYTES} bytes can be shown whole.",
                shown.byte_length
            ),
        ));
    }
    let wanted = [Wanted {
        key: values(request.key),
        column: request.column,
        byte_length: shown.byte_length,
        preview: shown.preview,
        srid: request.srid,
    }];
    let mut read = sessions
        .run_sql(Target::Tab(session_id), move |session| {
            Box::pin(async move {
                let description = session.describe_table(&table).await?;
                whole_values(session, dialect, &table, &description, &wanted).await
            })
        })
        .await??;
    match read.pop() {
        Some(DbValue::Bytes(bytes) | DbValue::Geometry { wkb: bytes, .. }) => Ok(WholeValue {
            hex: crate::execute::cells::hex(&bytes),
        }),
        _ => Err(changed()),
    }
}

/// The value to copy of a cell, or `None` if the webview holds only its start.
fn copy_value(cell: &CopyCellItem) -> Option<CopyValue> {
    let whole = |byte_length: u32, preview: &str| {
        hex_bytes(preview).filter(|bytes| u32::try_from(bytes.len()) == Ok(byte_length))
    };
    Some(match cell {
        CopyCellItem::Null => CopyValue::Null,
        CopyCellItem::Default => CopyValue::Default,
        CopyCellItem::Number(text) => CopyValue::Number(text.clone()),
        CopyCellItem::Exact(text) => CopyValue::Exact(text.clone()),
        CopyCellItem::Text(text) => CopyValue::Text(text.clone()),
        CopyCellItem::Json(text) => CopyValue::Json(text.clone()),
        CopyCellItem::Members(members) => CopyValue::Members(members.clone()),
        CopyCellItem::Bits(text) => CopyValue::Bits(text.clone()),
        CopyCellItem::Bytes(cell) => CopyValue::Bytes(whole(cell.byte_length, &cell.preview)?),
        CopyCellItem::Geometry(cell) => CopyValue::Geometry {
            srid: cell.srid,
            wkb: whole(cell.byte_length, &cell.preview)?,
        },
    })
}

/// `request`'s rows of `table` as text. The tab session `session_id` is used only to read values that the webview
/// holds the start of, and for SQL, which leaves out the generated columns, because an `INSERT` cannot set them.
///
/// # Errors
///
/// - `COPY_VALUE_CUT` if a value is held only in part, and its row has no key to read it by;
/// - `COPY_TOO_LARGE` if such values have more than [`MAX_COPY_BYTES`] together;
/// - `COPY_FAILED` if there is nothing to copy, or a value cannot be written as SQL;
/// - those of [`whole_value`].
pub async fn copy(
    sessions: &Sessions,
    dialect: &'static dyn SqlDialect,
    session_id: &str,
    table: TableRef,
    request: CopyRequest,
) -> Result<String, CommandError> {
    let format = CopyFormat::from(request.format);
    let mut columns = request.columns;
    let mut cells = request.rows;
    let keys = request.keys;
    let mut description = None;
    if format == CopyFormat::SqlInsert {
        let described = table.clone();
        let read = sessions
            .run(Target::Tab(session_id), move |session| {
                Box::pin(async move { session.describe_table(&described).await })
            })
            .await?;
        let settable: Vec<bool> = columns
            .iter()
            .map(|name| {
                !read
                    .columns
                    .iter()
                    .any(|column| &column.name == name && column.generated)
            })
            .collect();
        keep(&mut columns, &settable);
        for row in &mut cells {
            keep(row, &settable);
        }
        description = Some(read);
    }

    let mut rows: Vec<Vec<CopyValue>> = Vec::with_capacity(cells.len());
    let mut wanted = Vec::new();
    let mut places = Vec::new();
    for (at, row) in cells.iter().enumerate() {
        let mut copied = Vec::with_capacity(row.len());
        for (index, cell) in row.iter().enumerate() {
            copied.push(copy_value(cell).unwrap_or_else(|| {
                places.push((at, index));
                CopyValue::Null
            }));
        }
        rows.push(copied);
    }
    for &(at, index) in &places {
        let (byte_length, preview, srid) = match &cells[at][index] {
            CopyCellItem::Bytes(cell) => (cell.byte_length, &cell.preview, None),
            CopyCellItem::Geometry(cell) => (cell.byte_length, &cell.preview, Some(cell.srid)),
            _ => unreachable!("only binary values and geometry are cut"),
        };
        let column = columns.get(index).cloned().unwrap_or_default();
        let Some(Some(key)) = keys.get(at) else {
            return Err(CommandError::new(
                "COPY_VALUE_CUT",
                format!(
                    "Only the first bytes of a value of {column} are loaded, and its row has no key to read the rest \
                     by. Nothing was copied."
                ),
            ));
        };
        wanted.push(Wanted {
            key: values(key.clone()),
            column,
            byte_length,
            preview: preview.clone(),
            srid,
        });
    }
    let bytes: u64 = wanted
        .iter()
        .map(|value| u64::from(value.byte_length))
        .sum();
    if bytes > MAX_COPY_BYTES {
        return Err(CommandError::new(
            "COPY_TOO_LARGE",
            format!(
                "The selected binary values have {bytes} bytes. Up to {MAX_COPY_BYTES} bytes can be copied at once."
            ),
        ));
    }
    if !wanted.is_empty() {
        let target = table.clone();
        let whole = sessions
            .run_sql(Target::Tab(session_id), move |session| {
                Box::pin(async move {
                    let description = match description {
                        Some(description) => description,
                        None => session.describe_table(&target).await?,
                    };
                    whole_values(session, dialect, &target, &description, &wanted).await
                })
            })
            .await??;
        for ((at, index), value) in places.into_iter().zip(whole) {
            rows[at][index] = match value {
                DbValue::Bytes(bytes) => CopyValue::Bytes(bytes),
                DbValue::Geometry { srid, wkb } => CopyValue::Geometry { srid, wkb },
                _ => return Err(changed()),
            };
        }
    }
    copy_text(
        dialect,
        format,
        &CopyRows {
            table: table.name,
            columns,
            rows,
            timestamp_zone: request.timestamp_zone,
        },
    )
    .map_err(|error| CommandError::new("COPY_FAILED", error.to_string()))
}

/// Keeps the items of `list` whose place in `kept` is true. Items without a place are kept.
fn keep<T>(list: &mut Vec<T>, kept: &[bool]) {
    let mut at = 0;
    list.retain(|_| {
        at += 1;
        kept.get(at - 1).copied().unwrap_or(true)
    });
}

// Every connection is MySQL or MariaDB until the PostgreSQL driver comes (Phase 7).
const DIALECT: &dyn SqlDialect = &MySqlDialect;

/// The value to read whole: where it is, and its start as the webview holds it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WholeValueRequest {
    /// The row's key, as it was read.
    pub key: Vec<ColumnValueItem>,
    pub column: String,
    pub shown: BinaryCell,
    /// A spatial value's SRID.
    pub srid: Option<u32>,
}

/// The whole binary value that `request` names, of the table `name` in `database`, read on the tab session
/// `session_id`.
#[tauri::command]
#[specta::specta]
pub async fn cell_value(
    app: AppHandle,
    session_id: String,
    database: String,
    name: String,
    request: WholeValueRequest,
) -> Result<WholeValue, CommandError> {
    whole_value(
        &app.state::<Sessions>(),
        DIALECT,
        &session_id,
        TableRef { database, name },
        request,
    )
    .await
}

/// Rows of the table `name` in `database` as text in the format that `request` asks for. The webview puts it on the
/// clipboard.
#[tauri::command]
#[specta::specta]
pub async fn copy_rows(
    app: AppHandle,
    session_id: String,
    database: String,
    name: String,
    request: CopyRequest,
) -> Result<String, CommandError> {
    copy(
        &app.state::<Sessions>(),
        DIALECT,
        &session_id,
        TableRef { database, name },
        request,
    )
    .await
}

#[cfg(test)]
mod tests;
