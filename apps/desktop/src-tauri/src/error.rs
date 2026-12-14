//! The error that IPC commands return to the webview (MASTER.md §7.6, ADR-0012).

use serde::Serialize;

/// A command error: `{ code, message, detail?, serverCode? }`, never a bare string. `position` is added with the
/// first command that runs SQL.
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
}

impl CommandError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
            server_code: None,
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
    use super::{CommandError, chain};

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
