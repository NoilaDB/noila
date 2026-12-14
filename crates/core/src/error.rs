//! Every failure of a driver or a session. Messages are English, for logs and for a UI without a translation
//! for the code. They never contain a secret (R6): a driver puts no password, key or connection secret into
//! them.

use std::time::Duration;

/// A database error. The app layer turns it into the IPC error shape
/// `{ code, message, detail?, serverCode?, position? }` (§7.6) with [`code`](DbError::code) and
/// [`server_error`](DbError::server_error).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DbError {
    /// The connection settings cannot work, found before any network I/O: for example, a client certificate
    /// without its private key.
    #[error("invalid connection settings: {message}")]
    InvalidConfig {
        /// What is wrong.
        message: String,
    },
    /// The server could not be reached: the name did not resolve, the connection was refused, or connecting
    /// took longer than [`ConnectionConfig::connect_timeout`](crate::ConnectionConfig::connect_timeout).
    #[error("could not reach the server: {message}")]
    Unreachable {
        /// The network error.
        message: String,
    },
    /// TLS failed: the handshake, the certificate check, or a server without TLS when TLS is required.
    #[error("TLS failed: {message}")]
    Tls {
        /// The TLS error.
        message: String,
    },
    /// The server refused the user name or the password.
    #[error("authentication failed: {}", .0.message)]
    Authentication(ServerError),
    /// The server returned an error for a statement.
    #[error("{}", .0.message)]
    Server(ServerError),
    /// The running statement was cancelled through its [`CancelHandle`](crate::CancelHandle). A driver
    /// reports this whatever the server returned for the cancelled statement (ADR-0004).
    #[error("the statement was cancelled")]
    Cancelled,
    /// The statement ran longer than [`ExecOptions::timeout`](crate::ExecOptions::timeout).
    #[error("the statement did not finish within {after:?}")]
    Timeout {
        /// The timeout that passed.
        after: Duration,
    },
    /// The connection broke. The session is dead: it is closed, never reused, and no statement is replayed
    /// (§7.2).
    #[error("the connection to the server was lost: {message}")]
    ConnectionLost {
        /// What broke the connection.
        message: String,
    },
    /// The server's flavor or version does not have a feature that the operation needs.
    #[error("{feature} is not available on {server}")]
    Unsupported {
        /// The feature, such as "statement timeouts".
        feature: String,
        /// The server, such as "MariaDB 10.11.6".
        server: String,
    },
    /// The driver does not do this operation yet: its roadmap task has not come. No command reaches such an
    /// operation before its task (ADR-0017).
    #[error("{operation} is not supported by this version of Noila yet")]
    NotSupportedYet {
        /// The operation, such as "transactions".
        operation: &'static str,
    },
    /// A database object, or the database that holds it, does not exist, or the user cannot see it. Also
    /// returned for an object asked for as the wrong kind, such as a view as a table.
    #[error("{object} was not found")]
    ObjectNotFound {
        /// The object, such as "table `shop`.`orders`".
        object: String,
    },
    /// The server shows the object to this user but not its definition, which needs more privileges.
    #[error("the server does not show the definition of {object} to this user")]
    DefinitionHidden {
        /// The object, such as "procedure `shop`.`refund`".
        object: String,
    },
    /// The session was used after it was closed or after its connection was lost.
    #[error("the session is closed")]
    SessionClosed,
    /// A [`ResultSink`](crate::ResultSink) could not take the result, for example because the window that
    /// asked for it was closed. The driver stops reading and returns this error.
    #[error("the result could not be delivered: {message}")]
    ResultDelivery {
        /// Why the sink refused.
        message: String,
    },
    /// Something the driver did not expect from the server or its library, such as a protocol error or a
    /// value it cannot decode.
    #[error("unexpected driver error: {message}")]
    Driver {
        /// The error.
        message: String,
    },
}

impl DbError {
    /// A stable code in SCREAMING_SNAKE_CASE, the `code` of the IPC error. The UI chooses its translated
    /// message by this code, so a code never changes once released.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidConfig { .. } => "DB_INVALID_CONFIG",
            Self::Unreachable { .. } => "DB_UNREACHABLE",
            Self::Tls { .. } => "DB_TLS_FAILED",
            Self::Authentication(_) => "DB_AUTHENTICATION_FAILED",
            Self::Server(_) => "DB_SERVER_ERROR",
            Self::Cancelled => "DB_CANCELLED",
            Self::Timeout { .. } => "DB_TIMEOUT",
            Self::ConnectionLost { .. } => "DB_CONNECTION_LOST",
            Self::Unsupported { .. } => "DB_UNSUPPORTED",
            Self::NotSupportedYet { .. } => "DB_NOT_SUPPORTED_YET",
            Self::ObjectNotFound { .. } => "DB_OBJECT_NOT_FOUND",
            Self::DefinitionHidden { .. } => "DB_DEFINITION_HIDDEN",
            Self::SessionClosed => "DB_SESSION_CLOSED",
            Self::ResultDelivery { .. } => "DB_RESULT_DELIVERY_FAILED",
            Self::Driver { .. } => "DB_DRIVER_ERROR",
        }
    }

    /// The server's own error, if the server returned one: the source of `serverCode` and `position`.
    pub fn server_error(&self) -> Option<&ServerError> {
        match self {
            Self::Authentication(error) | Self::Server(error) => Some(error),
            _ => None,
        }
    }

    /// Whether the session that returned this error is dead and must be closed (§7.2).
    pub fn ends_session(&self) -> bool {
        matches!(self, Self::ConnectionLost { .. } | Self::SessionClosed)
    }
}

/// An error as the server returned it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerError {
    /// The engine's own error code as text: the error number on MySQL and MariaDB, such as `"1064"`, and
    /// the SQLSTATE on PostgreSQL. It becomes the IPC `serverCode`.
    pub code: String,
    /// The SQLSTATE, if the server sent one, such as `"42000"`.
    pub sql_state: Option<String>,
    /// The server's message.
    pub message: String,
    /// Where in the statement the error is, if the server said so.
    pub position: Option<SqlPosition>,
}

/// A place in a statement's text, as the server reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlPosition {
    /// A line, counted from 1, as in MySQL's "at line 3".
    Line(u32),
    /// A character offset, counted from 1, as PostgreSQL reports it.
    Offset(u32),
}
