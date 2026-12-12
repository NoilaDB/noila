//! How `mysql_async` errors become [`DbError`]s. No message contains a secret: `mysql_async` puts no password or
//! key into its errors, and PEM errors, which can quote their input, are not passed on.

use std::error::Error as StdError;
use std::io;

use mysql_async::{DriverError, Error as MySqlError, IoError, TlsError};
use noila_core::{DbError, ServerError, TlsConfig};
use rustls::CertificateError;

use crate::tls::verifies;

/// Server error numbers that mean the server refused the credentials. The same on MySQL and MariaDB.
const AUTHENTICATION_ERRORS: [u16; 2] = [
    1045, // ER_ACCESS_DENIED_ERROR: wrong user or password, or an account requirement such as REQUIRE SSL not met
    1698, // ER_ACCESS_DENIED_NO_PASSWORD_ERROR
];

/// An error while connecting: TCP, TLS, sign-in and the setup statements.
pub(crate) fn connect_error(error: MySqlError, tls: &TlsConfig) -> DbError {
    if let Some(rustls_error) = find_rustls_error(&error) {
        return DbError::Tls {
            message: tls_message(rustls_error, tls),
        };
    }
    match error {
        MySqlError::Io(IoError::Io(error)) => DbError::Unreachable {
            message: error.to_string(),
        },
        MySqlError::Io(IoError::Tls(error)) => DbError::Tls {
            message: tls_error_message(&error),
        },
        MySqlError::Server(error) => server_error(error),
        MySqlError::Driver(DriverError::NoClientSslFlagFromServer) => DbError::Tls {
            message: "the server does not support TLS".to_owned(),
        },
        MySqlError::Driver(DriverError::ConnectionClosed) => DbError::Unreachable {
            message: "the server closed the connection".to_owned(),
        },
        other => DbError::Driver {
            message: other.to_string(),
        },
    }
}

/// An error of a command on an open session. A broken connection ends the session (§7.2).
pub(crate) fn session_error(error: MySqlError) -> DbError {
    match error {
        MySqlError::Server(error) => server_error(error),
        MySqlError::Io(error) => DbError::ConnectionLost {
            message: error.to_string(),
        },
        MySqlError::Driver(DriverError::ConnectionClosed | DriverError::PacketOutOfOrder) => {
            DbError::ConnectionLost {
                message: "the connection is closed or out of step with the server".to_owned(),
            }
        }
        other => DbError::Driver {
            message: other.to_string(),
        },
    }
}

fn server_error(error: mysql_async::ServerError) -> DbError {
    let converted = ServerError {
        code: error.code.to_string(),
        sql_state: (!error.state.is_empty()).then_some(error.state),
        message: error.message,
        position: None,
    };
    if AUTHENTICATION_ERRORS.contains(&error.code) {
        DbError::Authentication(converted)
    } else {
        DbError::Server(converted)
    }
}

/// The rustls error behind `error`, if any. A failed handshake reaches `mysql_async` as an `io::Error` that wraps
/// the rustls error, and `io::Error::source` skips the wrapped error, so each `io::Error` is opened with `get_ref`.
pub(crate) fn find_rustls_error(error: &MySqlError) -> Option<&rustls::Error> {
    let mut current: Option<&(dyn StdError + 'static)> = Some(error);
    while let Some(error) = current {
        if let Some(found) = error.downcast_ref::<rustls::Error>() {
            return Some(found);
        }
        if let Some(found) = error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref)
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        {
            return Some(found);
        }
        current = error.source();
    }
    None
}

/// rustls's own words, and for an unknown issuer what the user can do about it (ADR-0006 point 3): Windows keeps
/// only part of its trusted roots locally, so a server with a public certificate can need its CA file too.
fn tls_message(error: &rustls::Error, tls: &TlsConfig) -> String {
    let unknown_issuer = matches!(
        error,
        rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer)
    );
    if unknown_issuer && verifies(tls.mode) {
        let advice = if tls.ca_file.is_some() {
            "the server's certificate is not signed by the CA file or by a certificate authority that this \
             computer trusts; check that the CA file is the one that signed the server's certificate"
        } else {
            "the server's certificate is not signed by a certificate authority that this computer trusts; add the \
             server's CA file to the connection"
        };
        format!("{error}: {advice}")
    } else {
        error.to_string()
    }
}

fn tls_error_message(error: &TlsError) -> String {
    match error {
        TlsError::Tls(error) => error.to_string(),
        TlsError::InvalidDnsName(_) => {
            "the server host is not a valid DNS name or IP address".to_owned()
        }
        // Can quote a line of a certificate or key file, so only the kind of failure is reported.
        TlsError::Pem(_) => "a certificate or key could not be read as PEM".to_owned(),
        TlsError::VerifierBuilderError(error) => error.to_string(),
    }
}
