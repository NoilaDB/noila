//! Opening sessions.

use mysql_async::{Conn, DriverError, Opts, OptsBuilder, SslOpts};
use noila_core::{
    ConnectionConfig, DbDriver, DbError, DbSession, SecretBundle, SqlDialect, TlsMode, async_trait,
};
use tokio::time::Instant;

use crate::error::connect_error;
use crate::{MySqlDialect, MySqlSession, tls};

/// Run on every new connection, and again after `mysql_async` resets one. The server then uses its own default
/// collation for utf8mb4 (§7.5, ADR-0004 point 5).
const SET_NAMES: &str = "SET NAMES utf8mb4";

/// The MySQL and MariaDB driver.
#[derive(Debug, Clone, Copy, Default)]
pub struct MySqlDriver {
    dialect: MySqlDialect,
}

impl MySqlDriver {
    /// A driver.
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens a session, like [`DbDriver::connect`], and returns it as its own type, which also has
    /// [`MySqlSession::details`].
    ///
    /// Within `config.connect_timeout` it connects to `config.dial`, sets up TLS by `config.tls` for
    /// `config.server_host`, signs in, runs `SET NAMES utf8mb4`, and reads the server's version. With
    /// [`TlsMode::Preferred`], a server without TLS gets a second connection without TLS.
    ///
    /// # Errors
    ///
    /// - [`DbError::InvalidConfig`] for settings that cannot work, found before any network I/O;
    /// - [`DbError::Unreachable`] if the server cannot be reached or connecting takes too long;
    /// - [`DbError::Tls`] if TLS fails, including a server without TLS when the mode requires it;
    /// - [`DbError::Authentication`] if the server refuses the user, the password or the client certificate;
    /// - [`DbError::Server`] for other server errors, such as an unknown database.
    pub async fn open(
        &self,
        config: &ConnectionConfig,
        secrets: &SecretBundle,
    ) -> Result<MySqlSession, DbError> {
        tls::check(config, secrets)?;
        let deadline = Instant::now() + config.connect_timeout;
        let connecting = async {
            let ssl = tls::ssl_opts(config, secrets).await?;
            let first = Conn::new(opts(config, secrets, ssl)).await;
            let conn = match first {
                Err(mysql_async::Error::Driver(DriverError::NoClientSslFlagFromServer))
                    if config.tls.mode == TlsMode::Preferred =>
                {
                    Conn::new(opts(config, secrets, None)).await
                }
                other => other,
            }
            .map_err(|error| connect_error(error, &config.tls))?;
            let mut session = MySqlSession::new(conn);
            // Proves that the session works and that its version can be read.
            session.server_info().await?;
            Ok(session)
        };
        // Dropping the connection attempt at the deadline is safe: no session exists yet.
        tokio::time::timeout_at(deadline, connecting)
            .await
            .map_err(|_| DbError::Unreachable {
                message: format!("connecting took longer than {:?}", config.connect_timeout),
            })?
    }
}

#[async_trait]
impl DbDriver for MySqlDriver {
    fn dialect(&self) -> &dyn SqlDialect {
        &self.dialect
    }

    async fn connect(
        &self,
        config: &ConnectionConfig,
        secrets: &SecretBundle,
    ) -> Result<Box<dyn DbSession>, DbError> {
        Ok(Box::new(self.open(config, secrets).await?))
    }
}

/// The `mysql_async` options. `mysql_async` keeps them, password included, in its connection until the session
/// ends (ADR-0019).
fn opts(config: &ConnectionConfig, secrets: &SecretBundle, ssl: Option<SslOpts>) -> Opts {
    OptsBuilder::default()
        .ip_or_hostname(config.dial.host.clone())
        .tcp_port(config.dial.port)
        .user(Some(config.user.clone()))
        .pass(
            secrets
                .password
                .as_ref()
                .map(|password| password.expose().to_owned()),
        )
        .db_name(config.database.clone())
        // Never switch to a local socket: behind an SSH tunnel, 127.0.0.1 is the tunnel, not the server.
        .prefer_socket(false)
        .setup(vec![SET_NAMES])
        .ssl_opts(ssl)
        .into()
}
