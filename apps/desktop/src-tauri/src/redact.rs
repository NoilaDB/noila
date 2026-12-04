//! Removes secrets from log lines before they are written (MASTER.md §7.10, R6, ADR-0012).
//!
//! The rules look for the shapes that secrets usually have in log text: `key=value` pairs whose key names a
//! secret, passwords in URLs and SQL, `Bearer` tokens, private key blocks and the key formats of the AI
//! providers in MASTER.md §8.1. This is a guard against mistakes, not a proof that no secret can be logged:
//! code must still not log secrets. When a rule matches more than the secret, the extra text is lost; that is
//! preferred to a leak.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// The text that replaces a secret.
pub const REDACTED: &str = "[REDACTED]";

/// Replaces the whole line if the rules could not be built, so that nothing unredacted is written.
const RULES_UNAVAILABLE: &str = "[REDACTED: the redaction rules could not be built]";

/// Words that name a secret when they are, or end, the key of a `key=value` pair. The key may have a prefix
/// (`db_password`, `sslpassword`, `x-api-key`) and `_`, `.` or `-` suffixes (`secret_key`), but not other
/// letters after the word, so `max_tokens` and `passwordless` are kept.
const SECRET_KEY_WORDS: &str = r"password|passwd|pwd|passphrase|secret|token|apikey|api[_-]key|private[_-]key|credentials?|authorization";

struct Rule {
    regex: Regex,
    replacement: &'static str,
}

/// The rules, in the order they are applied.
fn rule_sources() -> [(String, &'static str); 7] {
    [
        // A PEM private key block, up to its end line or the end of the text.
        (
            r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|\z)".to_owned(),
            REDACTED,
        ),
        // The password in the user info of a URL: `postgres://alice:secret@host` keeps the user name.
        (
            r"(?i)\b([a-z][a-z0-9+.-]*://[^\s/?#@:]*):[^\s/]*@".to_owned(),
            "${1}:[REDACTED]@",
        ),
        // A quoted password in SQL: `PASSWORD 'x'`, `SET PASSWORD FOR u = 'x'`, `IDENTIFIED BY 'x'`. White space
        // or `=` must come before the quote, so that a JSON key such as `"password":"x"` is left to the next rule.
        (
            r#"(?i)\b(password(?:\s+for\s+[^\s=]+)?(?:\s*=\s*|\s+)|identified\s+(?:with\s+\S+\s+)?by\s+)(?:'(?:[^'\\]|\\.|'')*'|"(?:[^"\\]|\\.|"")*")"#.to_owned(),
            "${1}[REDACTED]",
        ),
        // A `key=value` or `key: value` pair whose key names a secret. The value may be quoted (JSON, Rust
        // `Debug` output, tracing fields), wrapped (`Some("x")`) or carry an authorization scheme; unquoted
        // values end at white space or `;`, `,`, `&` and brackets.
        (
            format!(
                r#"(?i)(?P<lead>\b[a-z0-9_.-]*?(?:{SECRET_KEY_WORDS})(?:[_.-][a-z0-9]+)*\b["']?[ \t]*[:=][ \t]*)(?:\w+\()?(?:"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|(?:(?:bearer|basic|digest|negotiate)[ \t]+)?[^\s;,&'"(){{}}\[\]<>]+)"#
            ),
            "${lead}[REDACTED]",
        ),
        // An HTTP bearer token outside an `Authorization` pair, which the previous rule already redacted.
        (
            r"(?i)\b(bearer)[ \t]+[A-Za-z0-9\-._~+/]{8,}=*".to_owned(),
            "${1} [REDACTED]",
        ),
        // A JSON Web Token.
        (
            r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]+".to_owned(),
            REDACTED,
        ),
        // AI provider keys (MASTER.md §8.1): `sk-` (OpenAI-compatible, Anthropic, OpenRouter, DeepSeek),
        // `gsk_` (Groq), `xai-` (xAI) and `AIza` (Google Gemini).
        (
            r"\b(?:(?:sk|gsk|xai)[-_][A-Za-z0-9_-]{20,}|AIza[0-9A-Za-z_-]{30,})".to_owned(),
            REDACTED,
        ),
    ]
}

fn build_rules() -> Result<Vec<Rule>, regex::Error> {
    rule_sources()
        .into_iter()
        .map(|(pattern, replacement)| {
            Ok(Rule {
                regex: Regex::new(&pattern)?,
                replacement,
            })
        })
        .collect()
}

static RULES: LazyLock<Option<Vec<Rule>>> = LazyLock::new(|| build_rules().ok());

/// Returns `text` with the secrets it contains replaced by [`REDACTED`]. Text without a match is returned
/// as it is, without a copy.
pub fn redact(text: &str) -> Cow<'_, str> {
    let Some(rules) = RULES.as_ref() else {
        return Cow::Borrowed(RULES_UNAVAILABLE);
    };
    let mut current = Cow::Borrowed(text);
    for rule in rules {
        let replaced = match rule.regex.replace_all(&current, rule.replacement) {
            Cow::Borrowed(_) => None,
            Cow::Owned(replaced) => Some(replaced),
        };
        if let Some(replaced) = replaced {
            current = Cow::Owned(replaced);
        }
    }
    current
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{REDACTED, build_rules, redact};

    /// Asserts that `input` is redacted to `expected`.
    fn assert_redacted(input: &str, expected: &str) {
        assert_eq!(redact(input), expected, "input: {input}");
    }

    #[test]
    fn all_rules_build() {
        assert_eq!(build_rules().unwrap().len(), 7);
    }

    #[test]
    fn redacts_key_value_pairs_whose_key_names_a_secret() {
        for (input, expected) in [
            ("password=hunter2", "password=[REDACTED]"),
            ("Password = hunter2 next", "Password = [REDACTED] next"),
            (
                "connecting password=\"hunter2\" host=db",
                "connecting password=[REDACTED] host=db",
            ),
            ("pwd='hunter2';", "pwd=[REDACTED];"),
            ("db_password=hunter2", "db_password=[REDACTED]"),
            ("sslpassword=hunter2", "sslpassword=[REDACTED]"),
            ("adminPassword: hunter2", "adminPassword: [REDACTED]"),
            (
                "passwd=hunter2 passphrase=correct",
                "passwd=[REDACTED] passphrase=[REDACTED]",
            ),
            ("client_secret=abc123", "client_secret=[REDACTED]"),
            (
                "aws_secret_access_key=abc123",
                "aws_secret_access_key=[REDACTED]",
            ),
            (
                "access_token=abc123&state=1",
                "access_token=[REDACTED]&state=1",
            ),
            ("x-api-key: abc123", "x-api-key: [REDACTED]"),
            ("api_key=abc123", "api_key=[REDACTED]"),
            ("apikey=abc123", "apikey=[REDACTED]"),
            ("private_key=abc123", "private_key=[REDACTED]"),
            ("credentials=abc123", "credentials=[REDACTED]"),
            (
                "Server=db;User Id=alice;Pwd=hunter2;",
                "Server=db;User Id=alice;Pwd=[REDACTED];",
            ),
            ("--password=hunter2", "--password=[REDACTED]"),
        ] {
            assert_redacted(input, expected);
        }
    }

    #[test]
    fn redacts_quoted_and_wrapped_values() {
        for (input, expected) in [
            (
                r#"{"password":"hun\"ter2","user":"alice"}"#,
                r#"{"password":[REDACTED],"user":"alice"}"#,
            ),
            (r#"{ "token": "abc 123" }"#, r#"{ "token": [REDACTED] }"#),
            (
                r#"Config { password: Some("hunter2"), host: "db" }"#,
                r#"Config { password: [REDACTED]), host: "db" }"#,
            ),
            ("secret='a b c' next", "secret=[REDACTED] next"),
        ] {
            assert_redacted(input, expected);
        }
    }

    #[test]
    fn redacts_authorization_headers() {
        for (input, expected) in [
            (
                "Authorization: Bearer abcdefghijkl",
                "Authorization: [REDACTED]",
            ),
            (
                "authorization=Basic dXNlcjpwYXNz",
                "authorization=[REDACTED]",
            ),
            ("sent Bearer abcdefghijkl.mnop", "sent Bearer [REDACTED]"),
        ] {
            assert_redacted(input, expected);
        }
    }

    #[test]
    fn redacts_passwords_in_urls_and_keeps_the_rest() {
        for (input, expected) in [
            (
                "could not connect to postgres://alice:hunter2@db.example.com:5432/app",
                "could not connect to postgres://alice:[REDACTED]@db.example.com:5432/app",
            ),
            (
                "mysql://bob:p@ss:w0rd@db/app",
                "mysql://bob:[REDACTED]@db/app",
            ),
            (
                "redis://:hunter2@cache:6379",
                "redis://:[REDACTED]@cache:6379",
            ),
        ] {
            assert_redacted(input, expected);
        }
    }

    #[test]
    fn redacts_passwords_in_sql() {
        for (input, expected) in [
            (
                "CREATE ROLE app LOGIN PASSWORD 'hunter2'",
                "CREATE ROLE app LOGIN PASSWORD [REDACTED]",
            ),
            (
                "ALTER USER 'app'@'%' IDENTIFIED BY 'hun''ter2'",
                "ALTER USER 'app'@'%' IDENTIFIED BY [REDACTED]",
            ),
            (
                "CREATE USER app IDENTIFIED WITH caching_sha2_password BY 'hunter2'",
                "CREATE USER app IDENTIFIED WITH caching_sha2_password BY [REDACTED]",
            ),
            (
                "SET PASSWORD FOR app = 'hunter2'",
                "SET PASSWORD FOR app = [REDACTED]",
            ),
            ("SET PASSWORD = 'hunter2'", "SET PASSWORD = [REDACTED]"),
        ] {
            assert_redacted(input, expected);
        }
    }

    #[test]
    fn redacts_private_keys_tokens_and_provider_keys() {
        let pem = "key:\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----\nafter";
        assert_redacted(pem, "key:\n[REDACTED]\nafter");
        assert_redacted(
            "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBg (cut off)",
            REDACTED,
        );
        assert_redacted(
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U end",
            "jwt [REDACTED] end",
        );
        for key in [
            "sk-proj-abcdefghijklmnopqrstuvwx",
            "sk-ant-api03-abcdefghijklmnopqrstuvwx",
            "gsk_abcdefghijklmnopqrstuvwx",
            "xai-abcdefghijklmnopqrstuvwx",
            "AIzaSyAbcdefghijklmnopqrstuvwxyz012345",
        ] {
            assert_redacted(&format!("using {key} now"), "using [REDACTED] now");
        }
    }

    #[test]
    fn keeps_text_that_only_looks_similar() {
        for input in [
            "password authentication failed for user \"alice\"",
            "max_tokens=1024",
            "tokenizer=bpe passwordless=true secretary=bob",
            "editor.key_bindings=default primary_key=id",
            "SELECT * FROM users WHERE id = 1",
            "connected to postgres://alice@db.example.com:5432/app",
            "listening on http://127.0.0.1:1420/index.html",
            "the token expired; ask for a new one",
            "task-runner sk-short",
            "2026-12-04T10:15:30.123Z INFO noila: Noila 0.0.0 starting",
        ] {
            assert_eq!(redact(input), input);
        }
    }

    /// Over-redaction that is accepted (ADR-0012): losing this text is preferred to a leak.
    #[test]
    fn redacts_more_than_the_secret_in_known_cases() {
        for (input, expected) in [
            (
                "Access denied for user 'app'@'localhost' (using password: YES)",
                "Access denied for user 'app'@'localhost' (using password: [REDACTED])",
            ),
            ("token_count=5", "token_count=[REDACTED]"),
        ] {
            assert_redacted(input, expected);
        }
    }

    #[test]
    fn returns_text_without_secrets_without_a_copy() {
        assert!(matches!(redact("nothing to hide here"), Cow::Borrowed(_)));
        assert!(matches!(redact("password=hunter2"), Cow::Owned(_)));
    }
}
