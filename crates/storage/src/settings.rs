//! Setting keys and values. A key is lowercase words joined by `_` and grouped with `.`, for example
//! `updater.check_automatically`. Values are stored as JSON.

use crate::{Error, Result};

const MAX_KEY_LENGTH: usize = 128;

/// Words that name a secret. A key containing one of them is refused, because secrets live only in the OS
/// credential store or the encrypted vault (R6). This is a guard against mistakes, not a proof that no
/// secret can be stored.
const SECRET_WORDS: &[&str] = &[
    "password",
    "passphrase",
    "passwd",
    "secret",
    "token",
    "credential",
    "credentials",
    "apikey",
];

/// Word pairs that name a secret, such as `api_key` or `private_key`.
const SECRET_WORD_PAIRS: &[(&str, &str)] = &[("api", "key"), ("private", "key")];

fn is_valid_word(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn names_a_secret(key: &str) -> bool {
    key.split('.').any(|segment| {
        let words: Vec<&str> = segment.split('_').collect();
        words.iter().any(|word| SECRET_WORDS.contains(word))
            || words
                .windows(2)
                .any(|pair| SECRET_WORD_PAIRS.contains(&(pair[0], pair[1])))
    })
}

/// Checks the format of a setting key and refuses keys that name a secret.
pub(crate) fn validate_key(key: &str) -> Result<()> {
    let well_formed = key.len() <= MAX_KEY_LENGTH
        && key
            .split('.')
            .all(|segment| segment.split('_').all(is_valid_word));
    if !well_formed {
        return Err(Error::InvalidSettingKey {
            key: key.to_owned(),
        });
    }
    if names_a_secret(key) {
        return Err(Error::SecretSettingKey {
            key: key.to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_key;
    use crate::Error;

    #[test]
    fn accepts_well_formed_keys() {
        for key in [
            "theme",
            "updater.check_automatically",
            "ai.max_tokens",
            "editor.font_size2",
            "grid.page.size",
        ] {
            assert!(validate_key(key).is_ok(), "{key} should be accepted");
        }
    }

    #[test]
    fn refuses_malformed_keys() {
        for key in [
            "",
            "Theme",
            "1theme",
            "theme.",
            ".theme",
            "theme..mode",
            "theme_",
            "_theme",
            "theme__mode",
            "theme-mode",
            "theme mode",
            "tema.ö",
        ] {
            assert!(
                matches!(validate_key(key), Err(Error::InvalidSettingKey { .. })),
                "{key:?} should be refused as malformed"
            );
        }
        let too_long = "a".repeat(129);
        assert!(matches!(
            validate_key(&too_long),
            Err(Error::InvalidSettingKey { .. })
        ));
        assert!(validate_key(&"a".repeat(128)).is_ok());
    }

    #[test]
    fn refuses_keys_that_name_a_secret() {
        for key in [
            "password",
            "connection.password",
            "ssh.key_passphrase",
            "ai.openai.api_key",
            "ai.apikey",
            "github.token",
            "auth_token",
            "ssh.private_key",
            "vault.secret",
            "db.credentials",
        ] {
            assert!(
                matches!(validate_key(key), Err(Error::SecretSettingKey { .. })),
                "{key} should be refused as a secret"
            );
        }
    }

    #[test]
    fn does_not_mistake_similar_words_for_secrets() {
        for key in [
            "ai.max_tokens",
            "editor.key_bindings",
            "grid.primary_key_marker",
            "api.base_url",
        ] {
            assert!(validate_key(key).is_ok(), "{key} should be accepted");
        }
    }
}
