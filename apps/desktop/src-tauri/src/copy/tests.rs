use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use noila_core::{
    CancelHandle, ColumnDescription, DatabaseInfo, DbError, DbSession, DbValue, ExecOptions,
    ExecSummary, IndexDescription, IndexPart, ObjectInfo, ObjectKind, ObjectRef, ResultColumn,
    ResultSink, Scope, ServerInfo, StatementStatus, TableDescription, TableRef, TxMode,
};
use noila_driver_mysql::MySqlDialect;

use super::{
    CopyCellItem, CopyFormatItem, CopyRequest, MAX_COPY_BYTES, MAX_VALUE_BYTES, WholeValueRequest,
    copy, whole_value,
};
use crate::edit::{ColumnValueItem, EditValueItem};
use crate::execute::cells::{BinaryCell, GeometryCell, hex};
use crate::sessions::{ConnectResult, Connected, ServerSummary, Sessions};

/// A session that has the table `files(id, name, data, shape, size)`, keyed by `id`, whose `size` is generated. Each
/// statement returns the next of `answers` as its rows.
#[derive(Default)]
struct Probe {
    answers: Mutex<VecDeque<Vec<DbValue>>>,
    /// The batches that ran.
    ran: Mutex<Vec<String>>,
    described: Mutex<u32>,
}

struct FakeSession(Arc<Probe>);

fn unsupported<T>() -> Result<T, DbError> {
    Err(DbError::NotSupportedYet {
        operation: "this fake",
    })
}

fn column(name: &str, data_type: &str) -> ColumnDescription {
    ColumnDescription {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        nullable: name != "id",
        default: None,
        auto_increment: false,
        generated: name == "size",
    }
}

#[async_trait]
impl DbSession for FakeSession {
    async fn server_info(&mut self) -> Result<ServerInfo, DbError> {
        unsupported()
    }

    async fn list_databases(&mut self) -> Result<Vec<DatabaseInfo>, DbError> {
        unsupported()
    }

    async fn list_objects(
        &mut self,
        _scope: &Scope,
        _kind: ObjectKind,
    ) -> Result<Vec<ObjectInfo>, DbError> {
        unsupported()
    }

    async fn describe_table(&mut self, _table: &TableRef) -> Result<TableDescription, DbError> {
        *self.0.described.lock().unwrap() += 1;
        Ok(TableDescription {
            columns: vec![
                column("id", "int"),
                column("name", "varchar(40)"),
                column("data", "longblob"),
                column("shape", "geometry"),
                column("size", "int"),
            ],
            indexes: vec![IndexDescription {
                name: "PRIMARY".to_owned(),
                parts: vec![IndexPart::Column {
                    name: "id".to_owned(),
                    prefix_length: None,
                    descending: false,
                }],
                unique: true,
                primary: true,
            }],
            foreign_keys: Vec::new(),
        })
    }

    async fn get_ddl(&mut self, _object: &ObjectRef) -> Result<String, DbError> {
        unsupported()
    }

    async fn execute_stream(
        &mut self,
        sql: &str,
        _options: ExecOptions,
        sink: &mut dyn ResultSink,
    ) -> Result<ExecSummary, DbError> {
        self.0.ran.lock().unwrap().push(sql.to_owned());
        let mut statements = 0;
        for _ in sql.split(";\n") {
            statements += 1;
            let rows = self.0.answers.lock().unwrap().pop_front().unwrap();
            sink.begin_result(&[ResultColumn {
                name: "value".to_owned(),
                type_name: "BLOB".to_owned(),
                fraction_digits: None,
            }])
            .await?;
            if !rows.is_empty() {
                sink.rows(rows.into_iter().map(|value| vec![value]).collect())
                    .await?;
            }
            sink.end_statement(&StatementStatus::default()).await?;
        }
        Ok(ExecSummary {
            statements,
            elapsed: Duration::ZERO,
        })
    }

    async fn begin(&mut self, _mode: TxMode) -> Result<(), DbError> {
        unsupported()
    }

    async fn commit(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn in_transaction(&mut self) -> Result<bool, DbError> {
        unsupported()
    }

    async fn savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    async fn rollback_to_savepoint(&mut self) -> Result<(), DbError> {
        unsupported()
    }

    fn cancel_handle(&self) -> CancelHandle {
        unreachable!("copying is not cancelled")
    }

    async fn close(self: Box<Self>) -> Result<(), DbError> {
        Ok(())
    }
}

fn connected(probe: &Arc<Probe>) -> ConnectResult {
    Ok(Ok(Connected {
        session: Box::new(FakeSession(Arc::clone(probe))),
        tunnel: None,
        server: ServerSummary {
            server: "MySQL".to_owned(),
            version: "8.4.3".to_owned(),
            session_time_zone: "+00:00".to_owned(),
        },
    }))
}

fn table() -> TableRef {
    TableRef {
        database: "shop".to_owned(),
        name: "files".to_owned(),
    }
}

fn answers(values: Vec<Vec<DbValue>>) -> Arc<Probe> {
    let probe = Arc::new(Probe::default());
    *probe.answers.lock().unwrap() = values.into();
    probe
}

/// A tab session on `probe`, and its ID.
async fn tab(probe: &Arc<Probe>) -> (Sessions, String) {
    let sessions = Sessions::default();
    sessions
        .open("c1", |_| async { connected(probe) })
        .await
        .unwrap();
    let (session_id, _) = sessions
        .open_tab("c1", |_| async { connected(probe) })
        .await
        .unwrap()
        .unwrap();
    (sessions, session_id)
}

fn id(value: u32) -> Vec<ColumnValueItem> {
    vec![ColumnValueItem {
        column: "id".to_owned(),
        value: EditValueItem::Number(value.to_string()),
    }]
}

/// `bytes` as the webview holds them: their length and first 64 bytes.
fn cut(bytes: &[u8]) -> BinaryCell {
    BinaryCell {
        byte_length: u32::try_from(bytes.len()).unwrap(),
        preview: hex(&bytes[..bytes.len().min(64)]),
    }
}

fn long(first: u8) -> Vec<u8> {
    let mut bytes = vec![0xAB; 100];
    bytes[0] = first;
    bytes
}

async fn copied(
    probe: &Arc<Probe>,
    format: CopyFormatItem,
    columns: &[&str],
    rows: Vec<Vec<CopyCellItem>>,
    keys: Vec<Option<Vec<ColumnValueItem>>>,
) -> Result<String, String> {
    let (sessions, session_id) = tab(probe).await;
    let request = CopyRequest {
        format,
        columns: columns.iter().map(|name| (*name).to_owned()).collect(),
        rows,
        keys,
        timestamp_zone: None,
    };
    copy(&sessions, &MySqlDialect, &session_id, table(), request)
        .await
        .map_err(|error| error.code.to_string())
}

fn number(text: &str) -> CopyCellItem {
    CopyCellItem::Number(text.to_owned())
}

#[tokio::test]
async fn values_that_the_webview_holds_are_copied_without_the_server() {
    let probe = answers(vec![]);
    let text = copied(
        &probe,
        CopyFormatItem::Csv,
        &["id", "data"],
        vec![vec![number("1"), CopyCellItem::Bytes(cut(&[0, 255]))]],
        vec![None],
    )
    .await;
    assert_eq!(text.as_deref(), Ok("id,data\r\n1,0x00ff\r\n"));
    assert_eq!(*probe.described.lock().unwrap(), 0);
}

#[tokio::test]
async fn a_long_value_is_read_whole_by_its_rows_key() {
    let geometry = DbValue::Geometry {
        srid: 4326,
        wkb: long(3),
    };
    let probe = answers(vec![
        vec![DbValue::Bytes(long(1))],
        vec![geometry],
        vec![DbValue::Bytes(long(2))],
    ]);
    let shape = cut(&long(3));
    let text = copied(
        &probe,
        CopyFormatItem::Csv,
        &["data", "shape"],
        vec![
            vec![
                CopyCellItem::Bytes(cut(&long(1))),
                CopyCellItem::Geometry(GeometryCell {
                    srid: 4326,
                    byte_length: shape.byte_length,
                    preview: shape.preview,
                }),
            ],
            vec![CopyCellItem::Bytes(cut(&long(2))), CopyCellItem::Null],
        ],
        vec![Some(id(1)), Some(id(2))],
    )
    .await;
    assert_eq!(
        text,
        Ok(format!(
            "data,shape\r\n0x{},SRID=4326;{}\r\n0x{},\r\n",
            hex(&long(1)),
            hex(&long(3)),
            hex(&long(2))
        ))
    );
    // One round trip.
    assert_eq!(
        *probe.ran.lock().unwrap(),
        ["SELECT `data` FROM `shop`.`files` WHERE `id` = 1;\n\
          SELECT `shape` FROM `shop`.`files` WHERE `id` = 1;\n\
          SELECT `data` FROM `shop`.`files` WHERE `id` = 2"]
    );
}

#[tokio::test]
async fn a_value_that_cannot_be_copied_whole_is_not_copied() {
    let one = |answer: Vec<DbValue>, bytes: &[u8], key| {
        let cell = CopyCellItem::Bytes(cut(bytes));
        async move {
            copied(
                &answers(vec![answer]),
                CopyFormatItem::Json,
                &["data"],
                vec![vec![cell]],
                vec![key],
            )
            .await
        }
    };
    let changed = Err("VALUE_CHANGED".to_owned());
    // Other first bytes, another length, NULL, no row, and two rows.
    assert_eq!(
        one(vec![DbValue::Bytes(long(9))], &long(1), Some(id(1))).await,
        changed
    );
    assert_eq!(
        one(
            vec![DbValue::Bytes(vec![0xAB; 101])],
            &long(0xAB),
            Some(id(1))
        )
        .await,
        changed
    );
    assert_eq!(
        one(vec![DbValue::Null], &long(1), Some(id(1))).await,
        changed
    );
    assert_eq!(one(vec![], &long(1), Some(id(1))).await, changed);
    let twice = vec![DbValue::Bytes(long(1)), DbValue::Bytes(long(1))];
    assert_eq!(one(twice, &long(1), Some(id(1))).await, changed);
    // Without a key it cannot be read.
    assert_eq!(
        one(vec![], &long(1), None).await,
        Err("COPY_VALUE_CUT".to_owned())
    );
    let mut wrong = id(1);
    wrong[0].column = "name".to_owned();
    assert_eq!(
        one(vec![], &long(1), Some(wrong)).await,
        Err("EDIT_INVALID".to_owned())
    );
}

#[tokio::test]
async fn sql_leaves_out_generated_columns() {
    let probe = answers(vec![]);
    let row = || vec![number("1"), number("7"), CopyCellItem::Null];
    assert_eq!(
        copied(
            &probe,
            CopyFormatItem::SqlInsert,
            &["id", "size", "name"],
            vec![row(), row()],
            vec![None, None],
        )
        .await
        .as_deref(),
        Ok("INSERT INTO `files` (`id`, `name`) VALUES (1, NULL);\n\
            INSERT INTO `files` (`id`, `name`) VALUES (1, NULL);\n")
    );
    assert_eq!(
        copied(
            &probe,
            CopyFormatItem::SqlInsert,
            &["size"],
            vec![vec![number("7")]],
            vec![None],
        )
        .await,
        Err("COPY_FAILED".to_owned())
    );
}

#[tokio::test]
async fn too_many_bytes_are_refused_before_anything_runs() {
    let probe = answers(vec![]);
    let mut huge = cut(&long(1));
    huge.byte_length = MAX_VALUE_BYTES;
    let count = usize::try_from(MAX_COPY_BYTES / u64::from(MAX_VALUE_BYTES)).unwrap() + 1;
    assert_eq!(
        copied(
            &probe,
            CopyFormatItem::Csv,
            &["data"],
            vec![vec![CopyCellItem::Bytes(huge.clone())]; count],
            vec![Some(id(1)); count],
        )
        .await,
        Err("COPY_TOO_LARGE".to_owned())
    );
    let (sessions, session_id) = tab(&probe).await;
    huge.byte_length += 1;
    let request = WholeValueRequest {
        key: id(1),
        column: "data".to_owned(),
        shown: huge,
        srid: None,
    };
    let refused = whole_value(&sessions, &MySqlDialect, &session_id, table(), request).await;
    assert_eq!(refused.unwrap_err().code, "VALUE_TOO_LARGE");
    assert!(probe.ran.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_viewer_gets_the_whole_value() {
    let probe = answers(vec![vec![DbValue::Bytes(long(1))]]);
    let (sessions, session_id) = tab(&probe).await;
    let request = WholeValueRequest {
        key: id(1),
        column: "data".to_owned(),
        shown: cut(&long(1)),
        srid: None,
    };
    let value = whole_value(&sessions, &MySqlDialect, &session_id, table(), request)
        .await
        .unwrap();
    assert_eq!(value.hex, hex(&long(1)));
}
