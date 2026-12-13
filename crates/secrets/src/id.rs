//! Secret IDs.

use std::fmt;

use crate::Error;

const BYTES: usize = 16;
const LEN: usize = BYTES * 2;

/// The name a secret is stored under: 128 random bits as 32 lowercase hexadecimal characters. It is not secret,
/// and it is what the app database keeps (MASTER.md §7.7).
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SecretId(String);

impl SecretId {
    /// A new random ID.
    ///
    /// # Errors
    ///
    /// [`Error::Random`] if the operating system's random number generator fails.
    pub fn generate() -> Result<Self, Error> {
        let bytes: [u8; BYTES] = random()?;
        Ok(Self(hex(&bytes)))
    }

    /// Reads an ID that [`SecretId::generate`] made, such as one from the app database.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidId`] for anything that is not 32 lowercase hexadecimal characters.
    pub fn parse(text: &str) -> Result<Self, Error> {
        if text.len() == LEN && text.bytes().all(is_lower_hex) {
            Ok(Self(text.to_owned()))
        } else {
            Err(Error::InvalidId)
        }
    }

    /// The ID as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SecretId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl fmt::Debug for SecretId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "SecretId({})", self.0)
    }
}

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

/// Lowercase hexadecimal.
pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// Random bytes from the operating system.
pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0_u8; N];
    getrandom::fill(&mut bytes).map_err(|error| Error::Random {
        reason: error.to_string(),
    })?;
    Ok(bytes)
}
