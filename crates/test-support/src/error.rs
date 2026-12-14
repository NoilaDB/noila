//! The harness's errors.

use std::fmt;

use crate::ServerImage;

/// Why [`ensure_harness_endpoint`](crate::ensure_harness_endpoint) refused an endpoint (rule R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The host is not `127.0.0.1`, the only address the harness publishes its containers on.
    NotLoopback,
    /// No running container of this process publishes this port.
    NotCreatedHere,
    /// The port answered, but not from the container that the harness created for it.
    NotThisContainer,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotLoopback => "the test harness only uses 127.0.0.1",
            Self::NotCreatedHere => "no test container of this process publishes this port",
            Self::NotThisContainer => "the port does not reach the test container created for it",
        })
    }
}

/// An error of the test harness.
#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    /// An endpoint that the harness did not create was refused (rule R3).
    #[error("refused {endpoint}: {refusal}")]
    Refused {
        /// The refused endpoint, as `host:port`.
        endpoint: String,
        /// Why it was refused.
        refusal: Refusal,
    },
    /// Docker could not create, start, inspect or remove a container.
    #[error("Docker: {0}")]
    Docker(#[from] testcontainers::TestcontainersError),
    /// The server did not accept connections in time, or its container stopped while it started.
    #[error("{image} did not become ready: {reason}\n{log}")]
    NotReady {
        /// The server that was starting.
        image: ServerImage,
        /// What went wrong.
        reason: String,
        /// The last lines of the container's log.
        log: String,
    },
    /// The server's command-line client, run inside the container, failed.
    #[error("the {client} client in the container exited with {status}: {stderr}")]
    Client {
        /// The client program, `mysql` or `mariadb`.
        client: &'static str,
        /// Its exit code, or a note that there was none.
        status: String,
        /// What it wrote to standard error.
        stderr: String,
    },
    /// The server's first packet was not a MySQL protocol handshake.
    #[error("the server at {endpoint} sent no valid handshake: {reason}")]
    Handshake {
        /// The endpoint, as `host:port`.
        endpoint: String,
        /// What was wrong with the packet.
        reason: String,
    },
    /// A network operation failed or took too long.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// The operating system gave no random numbers.
    #[error("random numbers are unavailable: {0}")]
    Random(String),
    /// A test certificate could not be made.
    #[error("a test certificate could not be made: {0}")]
    Certificate(String),
    /// An argument was out of range.
    #[error("{0}")]
    InvalidArgument(String),
    /// The test SSH server did not start, or a command in its container failed.
    #[error("the test SSH server: {0}")]
    SshServer(String),
    /// [`TestServer::stop`](crate::TestServer::stop) ran while an endpoint check still used the server; the
    /// container is removed when that check ends.
    #[error("the server is still in use by an endpoint check")]
    InUse,
    /// A WebDriver tool is missing, or `tauri-driver` or the platform's driver failed or refused a command.
    #[error("WebDriver: {0}")]
    WebDriver(String),
}
