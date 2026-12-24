//! The error that IPC commands return to the webview (MASTER.md §7.6, ADR-0012).

use serde::Serialize;

/// A command error: `{ code, message, detail?, serverCode?, position? }`, never a bare string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    /// A stable code in SCREAMING_SNAKE_CASE. The UI chooses its translated message by this code.
    pub code: &'static str,
    /// An English message for people, shown when the UI has no translation for the code.
    pub message: String,
    /// Technical detail, such as the operating system's error text. Never a secret (R6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The database server's own error code, such as `1045` on MySQL, when the server returned an error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_code: Option<String>,
    /// Where in the SQL the server found the error, when it said so. Since T3.1b, the first command that runs SQL
    /// (ADR-0029).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<ErrorPosition>,
}

/// A place in the SQL that a command ran, as the server reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ErrorPosition {
    /// A line, counted from 1, as in MySQL's "at line 3".
    Line { line: u32 },
    /// A character offset, counted from 1, as PostgreSQL reports it.
    Offset { offset: u32 },
}

impl From<noila_core::SqlPosition> for ErrorPosition {
    fn from(position: noila_core::SqlPosition) -> Self {
        match position {
            noila_core::SqlPosition::Line(line) => Self::Line { line },
            noila_core::SqlPosition::Offset(offset) => Self::Offset { offset },
        }
    }
}

impl CommandError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
            server_code: None,
            position: None,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn with_server_code(mut self, server_code: impl Into<String>) -> Self {
        self.server_code = Some(server_code.into());
        self
    }

    pub fn with_position(mut self, position: ErrorPosition) -> Self {
        self.position = Some(position);
        self
    }
}

/// The message of `error` followed by the messages of its sources, joined by `: `.
pub fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{CommandError, ErrorPosition, chain};

    #[test]
    fn serializes_to_the_ipc_error_shape() {
        let error = CommandError::new(
            "LOG_FOLDER_OPEN_FAILED",
            "The log folder could not be opened.",
        );
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            serde_json::json!({
                "code": "LOG_FOLDER_OPEN_FAILED",
                "message": "The log folder could not be opened.",
            })
        );
        assert_eq!(
            serde_json::to_value(error.with_detail("access denied")).unwrap(),
            serde_json::json!({
                "code": "LOG_FOLDER_OPEN_FAILED",
                "message": "The log folder could not be opened.",
                "detail": "access denied",
            })
        );
        assert_eq!(
            serde_json::to_value(
                CommandError::new("DB_AUTHENTICATION_FAILED", "authentication failed")
                    .with_server_code("1045")
            )
            .unwrap(),
            serde_json::json!({
                "code": "DB_AUTHENTICATION_FAILED",
                "message": "authentication failed",
                "serverCode": "1045",
            })
        );
        assert_eq!(
            serde_json::to_value(
                CommandError::new("DB_SERVER_ERROR", "You have an error in your SQL syntax")
                    .with_server_code("1064")
                    .with_position(ErrorPosition::Line { line: 3 })
            )
            .unwrap(),
            serde_json::json!({
                "code": "DB_SERVER_ERROR",
                "message": "You have an error in your SQL syntax",
                "serverCode": "1064",
                "position": { "kind": "line", "line": 3 },
            })
        );
        assert_eq!(
            serde_json::to_value(ErrorPosition::from(noila_core::SqlPosition::Offset(17))).unwrap(),
            serde_json::json!({ "kind": "offset", "offset": 17 })
        );
    }

    #[derive(Debug)]
    struct Outer(std::io::Error);

    impl std::fmt::Display for Outer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("could not open the app database")
        }
    }

    impl std::error::Error for Outer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    #[test]
    fn chain_joins_the_messages_of_all_sources() {
        let error = Outer(std::io::Error::other("disk full"));
        assert_eq!(chain(&error), "could not open the app database: disk full");
        assert_eq!(chain(&std::io::Error::other("alone")), "alone");
    }
}
