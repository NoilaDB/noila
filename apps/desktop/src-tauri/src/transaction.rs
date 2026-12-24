//! The manual transactions of a tab (MASTER.md §7.2, T3.5, ADR-0033): Begin, Commit and Rollback on the tab's own
//! session. A transaction belongs to its session: a session that is closed or lost takes its transaction with it, and
//! the server rolls it back.

use noila_core::{DbError, TxMode};
use tauri::{AppHandle, Manager};

use crate::error::CommandError;
use crate::sessions::{Sessions, Target};

/// The error of a commit or an apply in a transaction that is not open any more.
pub fn transaction_ended() -> CommandError {
    CommandError::new(
        "TRANSACTION_ENDED",
        "The transaction is not open any more: the server or a closed session ended it.",
    )
}

/// How ending a transaction went, before it is turned into the command's result.
enum Ended {
    Done,
    /// No transaction was open.
    NotOpen,
    /// The transaction's state is not certain: the session is closed.
    CloseSession(CommandError),
}

async fn finish(sessions: &Sessions, session_id: &str, ended: Ended) -> Result<(), CommandError> {
    match ended {
        Ended::Done => Ok(()),
        Ended::NotOpen => Err(transaction_ended()),
        Ended::CloseSession(error) => {
            sessions.close_tab(session_id).await;
            Err(error)
        }
    }
}

/// Begins a transaction on the tab session `session_id`. If one is open already, it stays as it is: on MySQL and
/// MariaDB, beginning another would commit it.
pub async fn begin(sessions: &Sessions, session_id: &str) -> Result<(), CommandError> {
    sessions
        .run(Target::Tab(session_id), |session| {
            Box::pin(async move {
                if session.in_transaction().await? {
                    return Ok(());
                }
                session.begin(TxMode::ReadWrite).await
            })
        })
        .await
}

/// Commits the transaction of the tab session `session_id`. It has no time limit, because a large commit may rightly
/// take long, and a commit given up has an unknown outcome.
///
/// # Errors
///
/// - `TRANSACTION_ENDED` if no transaction is open, so that nothing was committed;
/// - `TRANSACTION_COMMIT_FAILED` if the commit failed: the session is closed, and whether the changes were saved is
///   not known;
/// - `CONNECTION_LOST` if the session was lost before the commit: the server rolls the transaction back.
pub async fn commit(sessions: &Sessions, session_id: &str) -> Result<(), CommandError> {
    let ended = sessions
        .run_sql(Target::Tab(session_id), |session| {
            Box::pin(async move {
                if !session.in_transaction().await? {
                    return Ok(Ended::NotOpen);
                }
                Ok(match session.commit().await {
                    Ok(()) => Ended::Done,
                    Err(error) => Ended::CloseSession(CommandError::new(
                        "TRANSACTION_COMMIT_FAILED",
                        format!(
                            "The commit failed: {error} Whether the changes were saved is not known. Refresh the \
                             rows to see."
                        ),
                    )),
                })
            })
        })
        .await?;
    finish(sessions, session_id, ended).await
}

/// Rolls back the transaction of the tab session `session_id`. Nothing happens if none is open.
///
/// # Errors
///
/// - `TRANSACTION_ROLLBACK_FAILED` if the rollback failed: the session is closed, which rolls the transaction back;
/// - `CONNECTION_LOST` if the session was lost: the server rolls the transaction back.
pub async fn rollback(sessions: &Sessions, session_id: &str) -> Result<(), CommandError> {
    let ended = sessions
        .run_sql(Target::Tab(session_id), |session| {
            Box::pin(async move {
                match session.rollback().await {
                    Ok(()) => Ok(Ended::Done),
                    Err(error) if error.ends_session() => Err::<Ended, DbError>(error),
                    Err(error) => Ok(Ended::CloseSession(CommandError::new(
                        "TRANSACTION_ROLLBACK_FAILED",
                        format!(
                            "The rollback failed: {error} The tab's session was closed, which rolls the transaction \
                             back."
                        ),
                    ))),
                }
            })
        })
        .await?;
    finish(sessions, session_id, ended).await
}

/// Begins a transaction on the tab session `session_id`, unless one is open.
#[tauri::command]
#[specta::specta]
pub async fn begin_transaction(app: AppHandle, session_id: String) -> Result<(), CommandError> {
    begin(&app.state::<Sessions>(), &session_id).await
}

/// Commits the open transaction of the tab session `session_id`.
#[tauri::command]
#[specta::specta]
pub async fn commit_transaction(app: AppHandle, session_id: String) -> Result<(), CommandError> {
    commit(&app.state::<Sessions>(), &session_id).await
}

/// Rolls back the open transaction of the tab session `session_id`.
#[tauri::command]
#[specta::specta]
pub async fn rollback_transaction(app: AppHandle, session_id: String) -> Result<(), CommandError> {
    rollback(&app.state::<Sessions>(), &session_id).await
}

#[cfg(test)]
mod tests;
