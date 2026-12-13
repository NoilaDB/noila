//! The server matrix of MASTER.md §11.2: MySQL 8.0 and 8.4, MariaDB 10.11 and 11.x.

use std::fmt;

use noila_core::{ServerFlavor, ServerVersion};

/// A server image of the test matrix. Each is pinned to an exact tag of the official Docker image, so a run
/// does not change when a new patch release is published; ADR-0018 says how the tags are updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServerImage {
    /// MySQL 8.0, `mysql:8.0.46`.
    MySql80,
    /// MySQL 8.4 LTS, `mysql:8.4.13`.
    MySql84,
    /// MariaDB 10.11 LTS, `mariadb:10.11.20`.
    MariaDb1011,
    /// MariaDB 11.8 LTS, `mariadb:11.8.10`.
    MariaDb118,
}

impl ServerImage {
    /// Every server of the matrix.
    pub const ALL: [Self; 4] = [
        Self::MySql80,
        Self::MySql84,
        Self::MariaDb1011,
        Self::MariaDb118,
    ];

    /// The Docker Hub repository of the official image.
    pub const fn repository(self) -> &'static str {
        match self {
            Self::MySql80 | Self::MySql84 => "mysql",
            Self::MariaDb1011 | Self::MariaDb118 => "mariadb",
        }
    }

    /// The pinned image tag, which is also the server version.
    pub const fn tag(self) -> &'static str {
        match self {
            Self::MySql80 => "8.0.46",
            Self::MySql84 => "8.4.13",
            Self::MariaDb1011 => "10.11.20",
            Self::MariaDb118 => "11.8.10",
        }
    }

    /// The server's flavor.
    pub const fn flavor(self) -> ServerFlavor {
        match self {
            Self::MySql80 | Self::MySql84 => ServerFlavor::MySql,
            Self::MariaDb1011 | Self::MariaDb118 => ServerFlavor::MariaDb,
        }
    }

    /// The server version that the tag names.
    pub const fn version(self) -> ServerVersion {
        match self {
            Self::MySql80 => ServerVersion::new(8, 0, 46),
            Self::MySql84 => ServerVersion::new(8, 4, 13),
            Self::MariaDb1011 => ServerVersion::new(10, 11, 20),
            Self::MariaDb118 => ServerVersion::new(11, 8, 10),
        }
    }

    /// A short name for container names: `mysql-8.0`, `mariadb-11.8`.
    pub(crate) const fn slug(self) -> &'static str {
        match self {
            Self::MySql80 => "mysql-8.0",
            Self::MySql84 => "mysql-8.4",
            Self::MariaDb1011 => "mariadb-10.11",
            Self::MariaDb118 => "mariadb-11.8",
        }
    }

    /// The command-line client in the image. MariaDB 11 images have no `mysql` command.
    pub(crate) const fn client(self) -> &'static str {
        match self.flavor() {
            ServerFlavor::MySql => "mysql",
            ServerFlavor::MariaDb => "mariadb",
        }
    }

    /// Options of the image's client for every run, whatever the server's TLS setup ([`crate::ServerTls`]):
    /// - MySQL's client uses TLS when the server offers it, without checking the certificate; without TLS it
    ///   needs the server's RSA key to send the root password (`caching_sha2_password`).
    /// - MariaDB's client stays without TLS: from 11.4 it checks the server's certificate by default, which a test
    ///   CA's certificate fails, and no root login needs TLS.
    pub(crate) const fn client_options(self) -> &'static [&'static str] {
        match self.flavor() {
            ServerFlavor::MySql => &["--get-server-public-key"],
            ServerFlavor::MariaDb => &["--skip-ssl"],
        }
    }

    /// Server options that turn TLS off.
    pub(crate) const fn tls_off_options(self) -> &'static [&'static str] {
        match self.flavor() {
            // An empty list of TLS versions disables TLS (MySQL 8.0.16 and later).
            ServerFlavor::MySql => &["--tls-version="],
            ServerFlavor::MariaDb => &["--skip-ssl"],
        }
    }

    /// The image's environment variable for the root password.
    pub(crate) const fn root_password_variable(self) -> &'static str {
        match self.flavor() {
            ServerFlavor::MySql => "MYSQL_ROOT_PASSWORD",
            ServerFlavor::MariaDb => "MARIADB_ROOT_PASSWORD",
        }
    }
}

impl fmt::Display for ServerImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.flavor(), self.tag())
    }
}
