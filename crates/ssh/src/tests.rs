//! Unit tests: `known_hosts` files, settings, private keys and errors. The tests against a real SSH server are in
//! `tests/int_tunnel.rs`.

use std::fs;
use std::path::Path;
use std::time::Duration;

use data_encoding::BASE64;
use hmac::{Hmac, KeyInit, Mac};
use noila_core::{Endpoint, Secret};
use russh::keys::ssh_key::LineEnding;
use russh::keys::ssh_key::public::{Ed25519PublicKey, KeyData, SkEd25519};
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use sha1::Sha1;
use tempfile::TempDir;

use crate::known_hosts::HostKeyStatus;
use crate::{AuthMethod, HostKey, KnownHosts, SshConfig, SshError, SshSecrets, key, tunnel};

fn ed25519(seed: u8) -> PublicKey {
    PublicKey::new(KeyData::Ed25519(Ed25519PublicKey([seed; 32])), "a comment")
}

/// A key of another type than `ssh-ed25519`.
fn security_key(seed: u8) -> PublicKey {
    PublicKey::new(
        KeyData::SkEd25519(SkEd25519::new(Ed25519PublicKey([seed; 32]), "ssh:")),
        "",
    )
}

fn line(hosts: &str, key: &PublicKey) -> String {
    let mut key = key.clone();
    key.set_comment("");
    format!("{hosts} {}\n", key.to_openssh().expect("encodes"))
}

fn hashed(name: &str, salt: &[u8]) -> String {
    let mac = <Hmac<Sha1> as KeyInit>::new_from_slice(salt).expect("any key length");
    let hash = mac.chain_update(name.as_bytes()).finalize().into_bytes();
    format!("|1|{}|{}", BASE64.encode(salt), BASE64.encode(&hash))
}

struct Files {
    dir: TempDir,
}

impl Files {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("a temporary directory"),
        }
    }

    fn own(&self) -> std::path::PathBuf {
        self.dir.path().join("app").join("known_hosts")
    }

    fn user(&self) -> std::path::PathBuf {
        self.dir.path().join("user_known_hosts")
    }

    fn write_own(&self, text: &str) {
        fs::create_dir_all(self.dir.path().join("app")).expect("creates the folder");
        fs::write(self.own(), text).expect("writes");
    }

    fn write_user(&self, text: &str) {
        fs::write(self.user(), text).expect("writes");
    }

    fn known_hosts(&self) -> KnownHosts {
        KnownHosts::new(self.own()).with_read_only(self.user())
    }
}

fn status(files: &Files, host: &str, port: u16, key: &PublicKey) -> HostKeyStatus {
    files
        .known_hosts()
        .check(host, port, key)
        .expect("the files are readable")
}

#[test]
fn a_key_recorded_for_the_host_is_known_whatever_the_case_of_the_name() {
    let files = Files::new();
    files.write_user(&line("db.example.com", &ed25519(1)));
    assert_eq!(
        status(&files, "DB.Example.COM", 22, &ed25519(1)),
        HostKeyStatus::Known
    );
}

#[test]
fn a_port_other_than_22_is_named_in_brackets() {
    let files = Files::new();
    files.write_user(
        &(line("db.example.com", &ed25519(1)) + &line("[db.example.com]:2222", &ed25519(2))),
    );
    assert_eq!(
        status(&files, "db.example.com", 2222, &ed25519(2)),
        HostKeyStatus::Known
    );
    // The bare name is port 22 only, and the bracket form names only its own port.
    assert_eq!(
        status(&files, "db.example.com", 2222, &ed25519(1)),
        HostKeyStatus::Changed {
            known: vec![crate::KnownKey {
                file: files.user(),
                line: 2,
                key_type: "ssh-ed25519".to_owned(),
                fingerprint: crate::known_hosts::fingerprint(&ed25519(2)),
            }]
        }
    );
    assert!(matches!(
        status(&files, "db.example.com", 22, &ed25519(2)),
        HostKeyStatus::Changed { .. }
    ));
    assert!(matches!(
        status(&files, "db.example.com", 2200, &ed25519(2)),
        HostKeyStatus::Unknown { .. }
    ));
}

#[test]
fn patterns_match_with_wildcards_and_a_negation_wins() {
    let files = Files::new();
    files.write_user(&line(
        "*.example.com,!bad.example.com,db?.test,[*.internal]:2200",
        &ed25519(1),
    ));
    for (host, port) in [
        ("db.example.com", 22),
        ("a.b.example.com", 22),
        ("db1.test", 22),
        ("x.internal", 2200),
    ] {
        assert_eq!(
            status(&files, host, port, &ed25519(1)),
            HostKeyStatus::Known,
            "{host}:{port}"
        );
    }
    for (host, port) in [
        ("bad.example.com", 22),
        ("example.com", 22),
        ("db12.test", 22),
        ("db.example.com", 2200),
        ("x.internal", 22),
    ] {
        assert!(
            matches!(
                status(&files, host, port, &ed25519(1)),
                HostKeyStatus::Unknown { .. }
            ),
            "{host}:{port}"
        );
    }
}

#[test]
fn hashed_names_match_their_hmac() {
    let files = Files::new();
    let salt = [7_u8; 20];
    files.write_user(
        &(line(&hashed("db.example.com", &salt), &ed25519(1))
            + &line(&hashed("[db.example.com]:2222", &salt), &ed25519(2))),
    );
    assert_eq!(
        status(&files, "db.example.com", 22, &ed25519(1)),
        HostKeyStatus::Known
    );
    assert_eq!(
        status(&files, "db.example.com", 2222, &ed25519(2)),
        HostKeyStatus::Known
    );
    assert!(matches!(
        status(&files, "other.example.com", 22, &ed25519(1)),
        HostKeyStatus::Unknown { .. }
    ));
}

#[test]
fn a_different_key_of_the_same_type_is_a_change_in_any_file() {
    let files = Files::new();
    files.write_own("# the app's file\n\n");
    files.write_user(&("# comment\n".to_owned() + &line("db.example.com", &ed25519(1))));
    match status(&files, "db.example.com", 22, &ed25519(2)) {
        HostKeyStatus::Changed { known } => {
            assert_eq!(known.len(), 1);
            assert_eq!(known[0].file, files.user());
            assert_eq!(known[0].line, 2);
            assert_eq!(
                known[0].fingerprint,
                crate::known_hosts::fingerprint(&ed25519(1))
            );
        }
        other => panic!("expected a change, got {other:?}"),
    }
}

#[test]
fn keys_of_other_types_leave_the_key_unknown_and_are_listed() {
    let files = Files::new();
    files.write_user(&line("db.example.com", &security_key(1)));
    match status(&files, "db.example.com", 22, &ed25519(1)) {
        HostKeyStatus::Unknown { other_types } => {
            assert_eq!(other_types.len(), 1);
            assert_eq!(other_types[0].key_type, "sk-ssh-ed25519@openssh.com");
        }
        other => panic!("expected an unknown key, got {other:?}"),
    }
    assert_eq!(
        files
            .known_hosts()
            .known_key_types("db.example.com", 22)
            .expect("readable"),
        vec!["sk-ssh-ed25519@openssh.com".to_owned()]
    );
}

#[test]
fn a_revoked_key_is_refused_even_where_another_line_records_it() {
    let files = Files::new();
    files.write_own(&line("db.example.com", &ed25519(1)));
    files.write_user(&format!("@revoked {}", line("*", &ed25519(1))));
    match status(&files, "db.example.com", 22, &ed25519(1)) {
        HostKeyStatus::Revoked { entry } => {
            assert_eq!(entry.file, files.user());
            assert_eq!(entry.line, 1);
        }
        other => panic!("expected a revoked key, got {other:?}"),
    }
    // A revoked line does not make other keys known or changed.
    assert!(matches!(
        status(&files, "other.example.com", 22, &ed25519(2)),
        HostKeyStatus::Unknown { other_types } if other_types.is_empty()
    ));
}

#[test]
fn certificate_authorities_unknown_markers_and_unreadable_lines_are_skipped() {
    let files = Files::new();
    files.write_user(&format!(
        "@cert-authority {}@future {}db.example.com ssh-ed25519 not-base64\n\
         db.example.com\n   \t\n\tdb.example.com\tssh-ed25519\t{} trailing comment\n",
        line("*", &ed25519(1)),
        line("*", &ed25519(2)),
        BASE64.encode(b"too short to be a key"),
    ));
    match status(&files, "db.example.com", 22, &ed25519(3)) {
        HostKeyStatus::Unknown { other_types } => assert!(other_types.is_empty()),
        other => panic!("expected an unknown key, got {other:?}"),
    }
    // Tabs and a trailing comment are allowed around a readable key.
    files.write_user(&format!(
        "\tdb.example.com\t{}",
        line("", &ed25519(3)).trim_start().trim_end().to_owned() + " a comment\n"
    ));
    assert_eq!(
        status(&files, "db.example.com", 22, &ed25519(3)),
        HostKeyStatus::Known
    );
}

#[test]
fn missing_files_are_skipped_and_an_unreadable_one_is_an_error() {
    let files = Files::new();
    assert!(matches!(
        status(&files, "db.example.com", 22, &ed25519(1)),
        HostKeyStatus::Unknown { .. }
    ));
    // A directory where the file should be cannot be read.
    fs::create_dir_all(files.user()).expect("creates a directory");
    let error = files
        .known_hosts()
        .check("db.example.com", 22, &ed25519(1))
        .expect_err("a directory is not a file");
    assert_eq!(error.code(), "SSH_KNOWN_HOSTS_FAILED");
    assert!(matches!(error, SshError::KnownHosts { action: "read", .. }));
}

#[test]
fn trusting_a_key_appends_it_to_the_app_file_only_and_once() {
    let files = Files::new();
    let user_text = line("other.example.com", &ed25519(9));
    files.write_user(&user_text);
    let known_hosts = files.known_hosts();
    let key = HostKey::new("DB.example.com", 2222, &ed25519(1));
    assert_eq!(key.host, "db.example.com");
    assert_eq!(key.display_host(), "[db.example.com]:2222");
    known_hosts
        .trust(&key)
        .expect("an unknown key can be trusted");
    known_hosts
        .trust(&key)
        .expect("a known key is accepted again");
    let own = fs::read_to_string(files.own()).expect("the app's file exists");
    assert_eq!(own, line("[db.example.com]:2222", &ed25519(1)));
    assert!(!own.contains("a comment"), "no comment is written");
    assert_eq!(
        fs::read_to_string(files.user()).expect("readable"),
        user_text
    );
    assert_eq!(
        status(&files, "db.example.com", 2222, &ed25519(1)),
        HostKeyStatus::Known
    );
}

#[test]
fn trusting_adds_a_line_break_to_a_file_that_lacks_one() {
    let files = Files::new();
    files.write_own(line("a.example.com", &ed25519(1)).trim_end());
    files
        .known_hosts()
        .trust(&HostKey::new("b.example.com", 22, &ed25519(2)))
        .expect("trusted");
    let own = fs::read_to_string(files.own()).expect("readable");
    assert_eq!(
        own,
        line("a.example.com", &ed25519(1)) + &line("b.example.com", &ed25519(2))
    );
}

#[test]
fn a_changed_or_revoked_key_cannot_be_trusted() {
    let files = Files::new();
    files.write_user(&line("db.example.com", &ed25519(1)));
    let changed = files
        .known_hosts()
        .trust(&HostKey::new("db.example.com", 22, &ed25519(2)))
        .expect_err("a changed key is refused");
    assert_eq!(changed.code(), "SSH_HOST_KEY_CHANGED");
    files.write_user(&format!("@revoked {}", line("*", &ed25519(3))));
    let revoked = files
        .known_hosts()
        .trust(&HostKey::new("db.example.com", 22, &ed25519(3)))
        .expect_err("a revoked key is refused");
    assert_eq!(revoked.code(), "SSH_HOST_KEY_REVOKED");
    assert!(!files.own().exists(), "nothing was written");
}

#[test]
fn a_host_key_must_agree_with_its_fingerprint_and_host() {
    let files = Files::new();
    let mut key = HostKey::new("db.example.com", 22, &ed25519(1));
    key.fingerprint = crate::known_hosts::fingerprint(&ed25519(2));
    assert_eq!(
        files.known_hosts().trust(&key).expect_err("refused").code(),
        "SSH_INVALID_CONFIG"
    );
    let mut key = HostKey::new("db.example.com", 22, &ed25519(1));
    key.host = "db.example.com,*".to_owned();
    assert_eq!(
        files.known_hosts().trust(&key).expect_err("refused").code(),
        "SSH_INVALID_CONFIG"
    );
    assert!(!files.own().exists());
}

#[test]
fn fingerprints_look_like_ssh_keygen_output() {
    let key = HostKey::new("db.example.com", 22, &ed25519(1));
    assert_eq!(key.key_type, "ssh-ed25519");
    assert!(
        key.fingerprint.starts_with("SHA256:"),
        "{}",
        key.fingerprint
    );
    assert_eq!(key.fingerprint.len(), "SHA256:".len() + 43);
    assert!(key.public_key.starts_with("ssh-ed25519 AAAA"));
    assert!(!key.public_key.ends_with(' '));
}

#[test]
fn known_key_types_come_first_and_rsa_with_sha1_is_not_offered() {
    let default = tunnel::preferred(&[]);
    assert_eq!(default.key.first(), Some(&Algorithm::Ed25519));
    assert!(!default.key.contains(&Algorithm::Rsa { hash: None }));
    let rsa_first = tunnel::preferred(&["ssh-rsa".to_owned()]);
    assert!(matches!(rsa_first.key[0], Algorithm::Rsa { hash: Some(_) }));
    assert!(matches!(rsa_first.key[1], Algorithm::Rsa { hash: Some(_) }));
    assert_eq!(rsa_first.key[2], Algorithm::Ed25519);
    assert_eq!(rsa_first.key.len(), default.key.len());
}

fn config(auth: AuthMethod) -> SshConfig {
    SshConfig::new(
        Endpoint {
            host: "bastion.example.com".to_owned(),
            port: 22,
        },
        "deploy",
        auth,
        Duration::from_secs(10),
    )
}

fn target() -> Endpoint {
    Endpoint {
        host: "db.internal".to_owned(),
        port: 3306,
    }
}

fn password() -> SshSecrets {
    SshSecrets {
        password: Some(Secret::new("hunter2-ssh-password")),
        ..SshSecrets::default()
    }
}

#[test]
fn settings_are_checked_before_connecting() {
    assert!(
        config(AuthMethod::Password)
            .validate(&password(), &target())
            .is_ok()
    );
    let invalid = |config: SshConfig, secrets: &SshSecrets, target: &Endpoint| {
        config
            .validate(secrets, target)
            .expect_err("invalid settings")
            .code()
    };
    assert_eq!(
        invalid(
            config(AuthMethod::Password),
            &SshSecrets::default(),
            &target()
        ),
        "SSH_INVALID_CONFIG"
    );
    assert_eq!(
        invalid(config(AuthMethod::PrivateKey), &password(), &target()),
        "SSH_INVALID_CONFIG"
    );
    for host in [
        "",
        "a b",
        "a,b",
        "[::1]",
        "*.example.com",
        "@revoked",
        "|1|x",
    ] {
        let mut settings = config(AuthMethod::Password);
        settings.server.host = host.to_owned();
        assert_eq!(
            invalid(settings, &password(), &target()),
            "SSH_INVALID_CONFIG",
            "{host}"
        );
    }
    let mut settings = config(AuthMethod::Password);
    settings.server.host = "::1".to_owned();
    assert!(
        settings.validate(&password(), &target()).is_ok(),
        "IPv6 without brackets"
    );
    let mut settings = config(AuthMethod::Password);
    settings.keepalive_interval = Duration::ZERO;
    assert_eq!(
        invalid(settings, &password(), &target()),
        "SSH_INVALID_CONFIG"
    );
    let mut settings = config(AuthMethod::Password);
    settings.keepalive_max = 0;
    assert_eq!(
        invalid(settings, &password(), &target()),
        "SSH_INVALID_CONFIG"
    );
    let mut settings = config(AuthMethod::Password);
    settings.user = String::new();
    assert_eq!(
        invalid(settings, &password(), &target()),
        "SSH_INVALID_CONFIG"
    );
    for bad_target in [
        Endpoint {
            host: String::new(),
            port: 3306,
        },
        Endpoint {
            host: "db.internal".to_owned(),
            port: 0,
        },
    ] {
        assert_eq!(
            invalid(config(AuthMethod::Password), &password(), &bad_target),
            "SSH_INVALID_CONFIG"
        );
    }
}

#[test]
fn secrets_never_show_in_debug_output() {
    let secrets = SshSecrets {
        password: Some(Secret::new("hunter2-ssh-password")),
        private_key: Some(Secret::new("-----BEGIN OPENSSH PRIVATE KEY-----")),
        passphrase: Some(Secret::new("correct horse")),
    };
    let text = format!("{secrets:?} {:?}", config(AuthMethod::Password));
    for secret in ["hunter2", "BEGIN", "horse"] {
        assert!(!text.contains(secret), "{text}");
    }
}

fn private_key_text(passphrase: Option<&str>) -> Secret {
    let mut rng = rand::rng();
    let key = PrivateKey::random(&mut rng, Algorithm::Ed25519).expect("a new key");
    let key = match passphrase {
        Some(passphrase) => key.encrypt(&mut rng, passphrase).expect("encrypts"),
        None => key,
    };
    Secret::new(key.to_openssh(LineEnding::LF).expect("encodes").as_str())
}

#[test]
fn private_keys_are_read_and_decrypted_with_their_passphrase() {
    let plain = private_key_text(None);
    assert!(key::decode(&plain, None).is_ok());
    assert!(
        key::decode(&plain, Some(&Secret::new("unused"))).is_ok(),
        "a passphrase for a plain key is not used"
    );
    let encrypted = private_key_text(Some("correct horse"));
    assert_eq!(
        key::decode(&encrypted, None).expect_err("needs a passphrase"),
        SshError::KeyPassphraseRequired
    );
    assert_eq!(
        key::decode(&encrypted, Some(&Secret::new("wrong horse"))).expect_err("wrong"),
        SshError::KeyPassphraseWrong
    );
    assert_eq!(crate::private_key_is_encrypted(&plain), Ok(false));
    assert_eq!(crate::private_key_is_encrypted(&encrypted), Ok(true));
    let decoded = key::decode(&encrypted, Some(&Secret::new("correct horse"))).expect("decrypts");
    assert!(!decoded.is_encrypted());
}

#[test]
fn text_that_is_not_a_key_is_refused_without_repeating_it() {
    let not_a_key = Secret::new(
        "-----BEGIN OPENSSH PRIVATE KEY-----\nc2VjcmV0LXZhbHVl\n-----END OPENSSH PRIVATE KEY-----\n",
    );
    let error = key::decode(&not_a_key, None).expect_err("not a key");
    assert_eq!(error.code(), "SSH_KEY_INVALID");
    let message = error.to_string();
    assert!(!message.contains("c2VjcmV0"), "{message}");
    assert!(!message.contains("secret-value"), "{message}");
    assert_eq!(
        key::decode(&Secret::new("hunter2"), None)
            .expect_err("not a key")
            .code(),
        "SSH_KEY_INVALID"
    );
}

#[test]
fn every_error_has_a_distinct_stable_code() {
    let host_key = Box::new(HostKey::new("db.example.com", 22, &ed25519(1)));
    let entry = Box::new(crate::KnownKey {
        file: Path::new("known_hosts").to_path_buf(),
        line: 1,
        key_type: "ssh-ed25519".to_owned(),
        fingerprint: host_key.fingerprint.clone(),
    });
    let errors = [
        SshError::InvalidConfig(String::new()),
        SshError::Unreachable {
            endpoint: String::new(),
            reason: String::new(),
        },
        SshError::Timeout {
            endpoint: String::new(),
            seconds: 1,
        },
        SshError::Handshake {
            endpoint: String::new(),
            reason: String::new(),
        },
        SshError::HostKeyUnknown {
            key: host_key.clone(),
            other_types: Vec::new(),
        },
        SshError::HostKeyChanged {
            key: host_key.clone(),
            known: vec![(*entry).clone()],
        },
        SshError::HostKeyRevoked {
            key: host_key,
            entry,
        },
        SshError::KnownHosts {
            path: String::new(),
            action: "read",
            reason: String::new(),
        },
        SshError::KeyInvalid {
            reason: String::new(),
        },
        SshError::KeyPassphraseRequired,
        SshError::KeyPassphraseWrong,
        SshError::AuthenticationFailed {
            user: "deploy".to_owned(),
            methods: vec!["publickey".to_owned()],
        },
        SshError::ForwardingFailed {
            target: String::new(),
            reason: String::new(),
        },
        SshError::ConnectionLost {
            reason: String::new(),
        },
        SshError::Listener {
            reason: String::new(),
        },
    ];
    let mut codes: Vec<&str> = errors.iter().map(SshError::code).collect();
    assert!(codes.iter().all(|code| code.starts_with("SSH_")));
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), errors.len());
    assert_eq!(
        errors[11].to_string(),
        "the SSH server refused the login of deploy; it accepts: publickey"
    );
    assert!(
        errors[5].to_string().contains("known_hosts:1"),
        "{}",
        errors[5]
    );
}
