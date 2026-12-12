//! Rule R3 in code: tests reach only database servers in containers that this process created.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use noila_core::Endpoint;

use crate::server::{Inner, LOOPBACK};
use crate::{HarnessError, Refusal};

/// The running test servers of this process, by the port they publish on `127.0.0.1`.
static SERVERS: Mutex<BTreeMap<u16, Weak<Inner>>> = Mutex::new(BTreeMap::new());

/// Keeps a port registered while its server lives.
pub(crate) struct Registration {
    port: u16,
}

impl Drop for Registration {
    fn drop(&mut self) {
        SERVERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.port);
    }
}

pub(crate) fn register(port: u16, server: Weak<Inner>) -> Registration {
    SERVERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(port, server);
    Registration { port }
}

fn lookup(port: u16) -> Option<Arc<Inner>> {
    SERVERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&port)
        .and_then(Weak::upgrade)
}

pub(crate) fn refused(endpoint: &Endpoint, refusal: Refusal) -> HarnessError {
    HarnessError::Refused {
        endpoint: format!("{}:{}", endpoint.host, endpoint.port),
        refusal,
    }
}

/// The checks that need no server: the host must be `127.0.0.1`, and the port must belong to a running test
/// server of this process.
pub(crate) fn find_server(endpoint: &Endpoint) -> Result<Arc<Inner>, HarnessError> {
    if endpoint.host != LOOPBACK {
        return Err(refused(endpoint, Refusal::NotLoopback));
    }
    lookup(endpoint.port).ok_or_else(|| refused(endpoint, Refusal::NotCreatedHere))
}

/// Checks that `endpoint` belongs to a test server that this process started and still runs, and that it reaches
/// that server's container. Call it before connecting to anything in a test; [`TestServer::connection_config`]
/// calls it.
///
/// It refuses, in this order:
/// - a host other than `127.0.0.1`, including `localhost` and IPv6;
/// - a port that no running [`TestServer`] of this process publishes, so also a server that was stopped;
/// - a port whose connection does not show up in that container's process list.
///
/// [`TestServer`]: crate::TestServer
/// [`TestServer::connection_config`]: crate::TestServer::connection_config
///
/// # Errors
///
/// [`HarnessError::Refused`] with the [`Refusal`]; the errors of the check itself, such as
/// [`HarnessError::Handshake`], if the port does not answer like a MySQL or MariaDB server.
pub async fn ensure_harness_endpoint(endpoint: &Endpoint) -> Result<(), HarnessError> {
    let server = find_server(endpoint)?;
    server.prove_reached_through(endpoint).await
}
