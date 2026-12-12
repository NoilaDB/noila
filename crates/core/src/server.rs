//! Which server a session talks to. Drivers choose behavior by flavor and version, never by assumption
//! (§7.1): MySQL and MariaDB differ.

use std::fmt;

/// The database server product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServerFlavor {
    /// MySQL.
    MySql,
    /// MariaDB.
    MariaDb,
}

impl fmt::Display for ServerFlavor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::MySql => "MySQL",
            Self::MariaDb => "MariaDB",
        })
    }
}

/// A server version, compared number by number: 8.0.40 < 8.4.0 < 10.11.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServerVersion {
    /// The major version.
    pub major: u32,
    /// The minor version.
    pub minor: u32,
    /// The patch version.
    pub patch: u32,
}

impl ServerVersion {
    /// A version from its three numbers.
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Reads the version at the start of `text`: `major.minor` with an optional `.patch` (0 when missing),
    /// followed by anything that does not continue the number, as in `"8.4.3"` or `"11.4.2-MariaDB-log"`.
    /// Returns `None` if `text` does not start that way or a number does not fit in a `u32`. Engine-specific
    /// prefixes, such as the `"5.5.5-"` that older MariaDB servers send to MySQL clients, are the driver's
    /// to remove first.
    pub fn parse_prefix(text: &str) -> Option<Self> {
        let mut numbers = [0_u32; 3];
        let mut rest = text;
        for (index, slot) in numbers.iter_mut().enumerate() {
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits == 0 {
                // A version needs at least major.minor; a missing patch is 0.
                return (index == 2).then_some(Self::new(numbers[0], numbers[1], 0));
            }
            *slot = rest[..digits].parse().ok()?;
            rest = &rest[digits..];
            if index < 2 {
                match rest.strip_prefix('.') {
                    Some(after) => rest = after,
                    None if index == 1 => return Some(Self::new(numbers[0], numbers[1], 0)),
                    None => return None,
                }
            }
        }
        Some(Self::new(numbers[0], numbers[1], numbers[2]))
    }
}

impl fmt::Display for ServerVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// What a session learned about its server when it connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    /// The server product.
    pub flavor: ServerFlavor,
    /// The server version, for feature detection.
    pub version: ServerVersion,
    /// The version as the server reports it, such as `"8.4.3"` or `"11.4.2-MariaDB-ubu2404"`.
    pub version_text: String,
    /// The session's time zone as the server reports it, such as `"SYSTEM"` or `"+00:00"`. The status bar
    /// shows it, because TIMESTAMP values are shown in this zone (§7.5).
    pub session_time_zone: String,
}

impl ServerInfo {
    /// Whether the server is `flavor` at `version` or later. This is how drivers detect features (§7.1).
    pub fn is_at_least(&self, flavor: ServerFlavor, version: ServerVersion) -> bool {
        self.flavor == flavor && self.version >= version
    }
}
