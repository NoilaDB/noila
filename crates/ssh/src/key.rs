//! Reading the private key for public-key authentication.

use noila_core::Secret;
use russh::keys::{PrivateKey, decode_secret_key};

use crate::SshError;

/// Reads `key` in OpenSSH, PEM (PKCS#1, encrypted PKCS#1, PKCS#8, encrypted PKCS#8) or PuTTY format, decrypting it
/// with `passphrase` if it is encrypted. A passphrase given for a key that is not encrypted is not used.
pub(crate) fn decode(key: &Secret, passphrase: Option<&Secret>) -> Result<PrivateKey, SshError> {
    let text = key.expose();
    match decode_secret_key(text, None) {
        Ok(key) => Ok(key),
        // The OpenSSH and PuTTY decoders say that a key is encrypted; PEM and PKCS#8 keys say it in their header,
        // and their decoders fail on the encrypted data instead.
        Err(russh::keys::Error::KeyIsEncrypted) => decrypt(text, passphrase),
        Err(_) if pem_encrypted(text) => decrypt(text, passphrase),
        Err(error) => Err(SshError::KeyInvalid {
            // The decoder's message describes the format and never contains key material.
            reason: error.to_string(),
        }),
    }
}

/// Whether `key` is a private key that [`decode`] can read, and whether it needs a passphrase. Nothing is decrypted.
pub(crate) fn is_encrypted(key: &Secret) -> Result<bool, SshError> {
    match decode(key, None) {
        Ok(_) => Ok(false),
        Err(SshError::KeyPassphraseRequired) => Ok(true),
        Err(error) => Err(error),
    }
}

fn decrypt(text: &str, passphrase: Option<&Secret>) -> Result<PrivateKey, SshError> {
    let passphrase = passphrase.ok_or(SshError::KeyPassphraseRequired)?;
    decode_secret_key(text, Some(passphrase.expose())).map_err(|_| SshError::KeyPassphraseWrong)
}

/// An encrypted PKCS#8 key, or a PKCS#1 key with an encryption header.
fn pem_encrypted(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim();
        line == "-----BEGIN ENCRYPTED PRIVATE KEY-----" || line == "Proc-Type: 4,ENCRYPTED"
    })
}
