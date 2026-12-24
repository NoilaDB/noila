//! Noila's test harness: MySQL and MariaDB servers in Docker containers, for integration tests (MASTER.md §11.2).
//!
//! [`TestServer::start`] starts one server of the matrix ([`ServerImage::ALL`]) in a container labeled
//! [`LABEL`], waits until it accepts connections, loads the `noila_fixture` database and returns. Tests then
//! connect with [`TestServer::connection_config`] and [`TestServer::secrets`], fill the 1,000,000-row table with
//! [`TestServer::generate_rows`], and remove the container with [`TestServer::stop`] (or by dropping the server).
//! [`TestServer::start_with`] also sets up the server's TLS ([`ServerTls`]), with throwaway certificates from
//! [`TestCertificates`] for the driver's TLS tests.
//!
//! [`TestSshServer::start`] starts an OpenSSH server in a container for the SSH tunnel tests: the test user, keys
//! in several formats, and an echo service that only a tunnel reaches (ADR-0022).
//!
//! [`ManualServers`] starts the servers of the manual test scripts, for `pnpm manual:servers` (ADR-0027).
//!
//! [`TauriDriver`] runs `tauri-driver` for the app's WebDriver smoke tests, with a minimal W3C WebDriver client
//! ([`AppSession`]); the drivers come from `pnpm webdriver:setup` (ADR-0025).
//!
//! Rule R3 is enforced here, not left to the tests:
//! - the harness only creates, inspects and removes its own containers, which carry the label `noila-test`, keep
//!   their data in memory (no Docker volume) and publish the server's port on `127.0.0.1` only;
//! - it hands out a connection only through [`ensure_harness_endpoint`], which refuses every host and port that is
//!   not a running container of this process, and proves that the port reaches that container;
//! - nothing reads a host, a port or a password from the environment.
//!
//! The integration tests run with `pnpm check:int` and need Docker. In `pnpm check` they are compiled and ignored.
//! The design is ADR-0018.
#![deny(missing_docs)]

mod error;
mod generator;
mod guard;
mod handshake;
mod image;
mod manual;
mod server;
mod ssh;
#[cfg(test)]
mod tests;
mod tls;
mod webdriver;

pub use error::{HarnessError, Refusal};
pub use guard::ensure_harness_endpoint;
pub use image::ServerImage;
pub use manual::{ManualServer, ManualServers, X509_USER, files, manual_dir};
pub use server::{LABEL, TestServer, random_password};
pub use ssh::{TestKey, TestSshServer, TestTarget, ensure_harness_ssh_endpoint};
pub use tls::{ServerTls, TestCertificates};
pub use webdriver::{
    AppSession, Button, ELEMENT_KEY, ENTER, Element, FIND_TIMEOUT, TauriDriver, WebDriverTools,
    capabilities, click_actions, error_text, key_actions, program, webdriver_dir,
};
