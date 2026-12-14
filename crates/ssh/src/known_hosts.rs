//! Host keys checked against `known_hosts` files, in OpenSSH's format (MASTER.md §7.9, ADR-0022).
//!
//! A connection reads the app's own file and, read-only, other files such as the user's `~/.ssh/known_hosts`. New
//! keys are written only to the app's own file, and only after the user has trusted them.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use data_encoding::BASE64;
use hmac::{Hmac, KeyInit, Mac};
use russh::keys::{HashAlg, PublicKey};
use sha1::Sha1;

use crate::SshError;
use crate::config::check_host;

/// The `known_hosts` files that host keys are checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownHosts {
    own: PathBuf,
    read_only: Vec<PathBuf>,
}

/// A server's host key, as the user sees it when deciding whether to trust it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostKey {
    /// The SSH server's host name or address, as configured, in lower case.
    pub host: String,
    /// The SSH server's port.
    pub port: u16,
    /// The key type, such as `ssh-ed25519`.
    pub key_type: String,
    /// The SHA-256 fingerprint as `ssh-keygen -l` shows it: `SHA256:` and unpadded Base64.
    pub fingerprint: String,
    /// The public key in OpenSSH format, without a comment: the key type, a space and the Base64 data.
    pub public_key: String,
}

/// A key that a `known_hosts` file records for a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownKey {
    /// The file.
    pub file: PathBuf,
    /// The line, counted from 1.
    pub line: usize,
    /// The key type, such as `ssh-ed25519`.
    pub key_type: String,
    /// The SHA-256 fingerprint, as in [`HostKey::fingerprint`].
    pub fingerprint: String,
}

/// What the `known_hosts` files say about a server's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyStatus {
    /// A file records this key for this server.
    Known,
    /// No file records a key of this type for this server.
    Unknown {
        /// Keys of other types that the files record for the server.
        other_types: Vec<KnownKey>,
    },
    /// The files record a different key of the same type for this server, and none records this key.
    Changed {
        /// The recorded keys of the same type.
        known: Vec<KnownKey>,
    },
    /// A file marks this key `@revoked` for this server.
    Revoked {
        /// The `@revoked` line.
        entry: KnownKey,
    },
}

impl HostKey {
    pub(crate) fn new(host: &str, port: u16, key: &PublicKey) -> Self {
        Self {
            host: host.to_ascii_lowercase(),
            port,
            key_type: key_type(key),
            fingerprint: fingerprint(key),
            public_key: openssh_text(key),
        }
    }

    /// The server as `known_hosts` names it: `host` on port 22, otherwise `[host]:port`.
    pub fn display_host(&self) -> String {
        host_name(&self.host, self.port)
    }
}

impl KnownKey {
    /// Where the key is recorded, as `file:line`.
    pub fn location(&self) -> String {
        format!("{}:{}", self.file.display(), self.line)
    }
}

impl KnownHosts {
    /// Keys are read from and written to `own`, the app's own file. It need not exist yet.
    pub fn new(own: impl Into<PathBuf>) -> Self {
        Self {
            own: own.into(),
            read_only: Vec::new(),
        }
    }

    /// Also reads keys from `path`, which is never written. A file that does not exist is skipped.
    #[must_use]
    pub fn with_read_only(mut self, path: impl Into<PathBuf>) -> Self {
        self.read_only.push(path.into());
        self
    }

    /// The user's own OpenSSH file, `~/.ssh/known_hosts`, if the home directory is known.
    pub fn user_file() -> Option<PathBuf> {
        std::env::home_dir().map(|home| home.join(".ssh").join("known_hosts"))
    }

    /// The app's own file, the only one that is written.
    pub fn own_file(&self) -> &Path {
        &self.own
    }

    /// What the files say about `key` for the server `host`:`port`.
    ///
    /// Host names are compared without regard to case. Lines may name hosts by plain names, `[host]:port`,
    /// patterns with `*`, `?` and `!`, or hashes (`|1|`, as `ssh-keygen -H` writes them). `@cert-authority` lines
    /// are skipped, because host certificates are not accepted, and so are lines whose key cannot be read.
    ///
    /// # Errors
    ///
    /// [`SshError::KnownHosts`] if a file exists but cannot be read.
    pub fn check(&self, host: &str, port: u16, key: &PublicKey) -> Result<HostKeyStatus, SshError> {
        let presented_type = key_type(key);
        let mut found = false;
        let mut same_type = Vec::new();
        let mut other_types = Vec::new();
        for entry in self.entries(host, port)? {
            let same_key = entry.key.key_data() == key.key_data();
            match entry.marker {
                Marker::Revoked if same_key => {
                    return Ok(HostKeyStatus::Revoked { entry: entry.known });
                }
                Marker::Revoked => {}
                Marker::None if same_key => found = true,
                Marker::None if entry.known.key_type == presented_type => {
                    same_type.push(entry.known);
                }
                Marker::None => other_types.push(entry.known),
            }
        }
        Ok(if found {
            HostKeyStatus::Known
        } else if same_type.is_empty() {
            HostKeyStatus::Unknown { other_types }
        } else {
            HostKeyStatus::Changed { known: same_type }
        })
    }

    /// The key types that the files record for `host`:`port`, in file order, each once. A connection asks the
    /// server for these first, so that a server with several keys presents one that is already known.
    ///
    /// # Errors
    ///
    /// [`SshError::KnownHosts`] if a file exists but cannot be read.
    pub fn known_key_types(&self, host: &str, port: u16) -> Result<Vec<String>, SshError> {
        let mut types: Vec<String> = Vec::new();
        for entry in self.entries(host, port)? {
            if entry.marker == Marker::None && !types.contains(&entry.known.key_type) {
                types.push(entry.known.key_type);
            }
        }
        Ok(types)
    }

    /// Records `key` in the app's own file, after the user has compared its fingerprint and trusted it. A key that
    /// is already known is not written again.
    ///
    /// # Errors
    ///
    /// - [`SshError::HostKeyChanged`] if a file records another key of the same type for the server, and
    ///   [`SshError::HostKeyRevoked`] if a file revokes the key: a changed or revoked key cannot be trusted here
    ///   (MASTER.md §7.9);
    /// - [`SshError::InvalidConfig`] if `key` is not a valid public key or its host cannot be written;
    /// - [`SshError::KnownHosts`] if a file cannot be read or the app's file cannot be written.
    pub fn trust(&self, key: &HostKey) -> Result<(), SshError> {
        check_host("SSH server host", &key.host)?;
        let public = PublicKey::from_openssh(&key.public_key).map_err(|error| {
            SshError::InvalidConfig(format!("the host key is not a public key: {error}"))
        })?;
        if fingerprint(&public) != key.fingerprint || key_type(&public) != key.key_type {
            return Err(SshError::InvalidConfig(
                "the host key's fingerprint or type does not match its public key".to_owned(),
            ));
        }
        match self.check(&key.host, key.port, &public)? {
            HostKeyStatus::Known => Ok(()),
            HostKeyStatus::Unknown { .. } => self
                .append(&key.host, key.port, &public)
                .map_err(|error| known_hosts_error(&self.own, "written", &error)),
            HostKeyStatus::Changed { known } => Err(SshError::HostKeyChanged {
                key: Box::new(key.clone()),
                known,
            }),
            HostKeyStatus::Revoked { entry } => Err(SshError::HostKeyRevoked {
                key: Box::new(key.clone()),
                entry: Box::new(entry),
            }),
        }
    }

    /// The readable entries of every file that name `host`:`port`, `@cert-authority` lines left out.
    fn entries(&self, host: &str, port: u16) -> Result<Vec<Entry>, SshError> {
        let name = host_name(&host.to_ascii_lowercase(), port);
        let mut entries = Vec::new();
        for path in std::iter::once(&self.own).chain(&self.read_only) {
            let bytes = match fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(known_hosts_error(path, "read", &error)),
            };
            let text = String::from_utf8_lossy(&bytes);
            for (index, raw) in text.lines().enumerate() {
                let Some(line) = parse_line(raw) else {
                    continue;
                };
                if !hosts_match(line.hosts, &name) {
                    continue;
                }
                entries.push(Entry {
                    marker: line.marker,
                    known: KnownKey {
                        file: path.clone(),
                        line: index + 1,
                        key_type: key_type(&line.key),
                        fingerprint: fingerprint(&line.key),
                    },
                    key: line.key,
                });
            }
        }
        Ok(entries)
    }

    fn append(&self, host: &str, port: u16, key: &PublicKey) -> io::Result<()> {
        if let Some(parent) = self.own.parent() {
            fs::create_dir_all(parent)?;
        }
        let needs_newline = match fs::read(&self.own) {
            Ok(bytes) => !bytes.is_empty() && !bytes.ends_with(b"\n"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        let mut line = String::new();
        if needs_newline {
            line.push('\n');
        }
        line.push_str(&host_name(&host.to_ascii_lowercase(), port));
        line.push(' ');
        line.push_str(&openssh_text(key));
        line.push('\n');
        // One write, so that a line is never half written.
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.own)?
            .write_all(line.as_bytes())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    None,
    Revoked,
}

struct Entry {
    marker: Marker,
    known: KnownKey,
    key: PublicKey,
}

struct Line<'a> {
    marker: Marker,
    hosts: &'a str,
    key: PublicKey,
}

/// One line of a `known_hosts` file: an optional marker, the host patterns, the key type, the key and an optional
/// comment, separated by spaces or tabs. Blank lines, comments, `@cert-authority` lines, unknown markers and keys
/// that cannot be read give `None`.
fn parse_line(raw: &str) -> Option<Line<'_>> {
    let text = raw.trim();
    if text.is_empty() || text.starts_with('#') {
        return None;
    }
    let mut fields = text.split_ascii_whitespace();
    let mut hosts = fields.next()?;
    let marker = if hosts.starts_with('@') {
        let marker = match hosts {
            "@revoked" => Marker::Revoked,
            // Host certificates are not accepted, and other markers are unknown.
            _ => return None,
        };
        hosts = fields.next()?;
        marker
    } else {
        Marker::None
    };
    let key_type = fields.next()?;
    let data = fields.next()?;
    let key = PublicKey::from_openssh(&format!("{key_type} {data}")).ok()?;
    Some(Line { marker, hosts, key })
}

/// Whether the comma-separated `patterns` name `name` (`host` or `[host]:port`, lower case). A negated pattern
/// that matches wins over every other.
fn hosts_match(patterns: &str, name: &str) -> bool {
    let mut matched = false;
    for pattern in patterns.split(',') {
        if let Some(hashed) = pattern.strip_prefix("|1|") {
            matched |= hash_matches(hashed, name);
            continue;
        }
        let (negated, pattern) = match pattern.strip_prefix('!') {
            Some(pattern) => (true, pattern),
            None => (false, pattern),
        };
        if wildcard_match(&pattern.to_ascii_lowercase(), name) {
            if negated {
                return false;
            }
            matched = true;
        }
    }
    matched
}

/// A hashed host, `salt|hash` after the `|1|`: the hash is HMAC-SHA1 of the name, keyed with the salt.
fn hash_matches(hashed: &str, name: &str) -> bool {
    let Some((salt, hash)) = hashed.split_once('|') else {
        return false;
    };
    let (Ok(salt), Ok(hash)) = (
        BASE64.decode(salt.as_bytes()),
        BASE64.decode(hash.as_bytes()),
    ) else {
        return false;
    };
    let Ok(mac) = <Hmac<Sha1> as KeyInit>::new_from_slice(&salt) else {
        return false;
    };
    mac.chain_update(name.as_bytes())
        .verify_slice(&hash)
        .is_ok()
}

/// `*` matches any run of characters, `?` any one character.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    // The last `*` seen, and the text position it was tried at.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(&c) if c == '?' || c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => match star {
                Some((star_p, star_t)) => {
                    p = star_p + 1;
                    t = star_t + 1;
                    star = Some((star_p, star_t + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// The server as `known_hosts` names it: `host` on port 22, otherwise `[host]:port`.
fn host_name(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_owned()
    } else {
        format!("[{host}]:{port}")
    }
}

/// The key type as `known_hosts` writes it. An RSA key is `ssh-rsa` whatever hash its signatures use.
pub(crate) fn key_type(key: &PublicKey) -> String {
    key.algorithm().as_str().to_owned()
}

pub(crate) fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// The key in OpenSSH format without its comment.
fn openssh_text(key: &PublicKey) -> String {
    let mut key = key.clone();
    key.set_comment("");
    match key.to_openssh() {
        Ok(text) => text.trim_end().to_owned(),
        // Encoding a key that was decoded or received cannot fail; the type alone still identifies it in messages.
        Err(_) => key_type(&key),
    }
}

fn known_hosts_error(path: &Path, action: &'static str, error: &io::Error) -> SshError {
    SshError::KnownHosts {
        path: path.display().to_string(),
        action,
        reason: error.to_string(),
    }
}
