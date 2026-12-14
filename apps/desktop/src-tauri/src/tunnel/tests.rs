//! Tests of the host keys that wait for the user's decision, and of trusting one.

use std::path::Path;

use noila_ssh::{HostKey, SshError};
use tempfile::TempDir;

use super::{MAX_PENDING_HOST_KEYS, Tunnels, ssh_error};

/// A public key made for these tests with `ssh-keygen -t ed25519`; its private half was deleted.
const PUBLIC_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOOarFfvUOkqzztbcxFR4nOsiNeAbc4/dTNAi+TgoQVl";
/// Its fingerprint, as `ssh-keygen -l -E sha256` shows it.
const FINGERPRINT: &str = "SHA256:gF5dMhxxtZyI2E8nS/wD+kBRuhzD2Nedi/KjswNQU8c";

fn host_key(host: &str, port: u16) -> HostKey {
    HostKey {
        host: host.to_owned(),
        port,
        key_type: "ssh-ed25519".to_owned(),
        fingerprint: FINGERPRINT.to_owned(),
        public_key: PUBLIC_KEY.to_owned(),
    }
}

fn tunnels(dir: &TempDir) -> Tunnels {
    Tunnels::with_files(
        dir.path().join("app").join("known_hosts"),
        Some(dir.path().join("user_known_hosts")),
    )
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn a_prompt_shows_the_key_and_trusting_it_writes_only_the_apps_file() {
    let dir = TempDir::new().unwrap();
    let user_file = dir.path().join("user_known_hosts");
    std::fs::write(&user_file, "# the user's own file\n").unwrap();
    let tunnels = tunnels(&dir);

    let prompt = tunnels
        .ask(
            host_key("bastion.example.test", 2222),
            vec!["ssh-rsa".to_owned()],
        )
        .unwrap();
    assert_eq!(prompt.token.len(), 32);
    assert_eq!(prompt.server, "[bastion.example.test]:2222");
    assert_eq!(prompt.key_type, "ssh-ed25519");
    assert_eq!(prompt.fingerprint, FINGERPRINT);
    assert_eq!(prompt.known_types, vec!["ssh-rsa".to_owned()]);
    assert_eq!(read(&dir.path().join("app").join("known_hosts")), "");

    tunnels.trust(&prompt.token).unwrap();
    assert_eq!(
        read(&dir.path().join("app").join("known_hosts")),
        format!("[bastion.example.test]:2222 {PUBLIC_KEY}\n")
    );
    assert_eq!(read(&user_file), "# the user's own file\n");

    // A token is used once.
    let error = tunnels.trust(&prompt.token).unwrap_err();
    assert_eq!(error.code, "SSH_HOST_KEY_EXPIRED");
}

#[test]
fn only_a_key_that_a_server_presented_can_be_trusted() {
    let dir = TempDir::new().unwrap();
    let tunnels = tunnels(&dir);
    for token in ["", "0123456789abcdef0123456789abcdef", "../known_hosts"] {
        assert_eq!(
            tunnels.trust(token).unwrap_err().code,
            "SSH_HOST_KEY_EXPIRED",
            "{token:?}"
        );
    }
    assert!(!dir.path().join("app").join("known_hosts").exists());
}

#[test]
fn a_key_that_changed_is_not_written_even_with_a_token() {
    let dir = TempDir::new().unwrap();
    // The user's file knows another Ed25519 key for the server.
    std::fs::write(
        dir.path().join("user_known_hosts"),
        "bastion.example.test ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB\n",
    )
    .unwrap();
    let tunnels = tunnels(&dir);
    let prompt = tunnels
        .ask(host_key("bastion.example.test", 22), Vec::new())
        .unwrap();
    let error = tunnels.trust(&prompt.token).unwrap_err();
    assert_eq!(error.code, "SSH_HOST_KEY_CHANGED");
    assert!(!dir.path().join("app").join("known_hosts").exists());
}

#[test]
fn old_prompts_are_dropped_first() {
    let dir = TempDir::new().unwrap();
    let tunnels = tunnels(&dir);
    let first = tunnels
        .ask(host_key("first.example.test", 22), Vec::new())
        .unwrap();
    let mut last = first.clone();
    for n in 0..MAX_PENDING_HOST_KEYS {
        last = tunnels
            .ask(host_key(&format!("host{n}.example.test"), 22), Vec::new())
            .unwrap();
    }
    assert_eq!(
        tunnels.trust(&first.token).unwrap_err().code,
        "SSH_HOST_KEY_EXPIRED"
    );
    tunnels.trust(&last.token).unwrap();
}

#[test]
fn ssh_errors_keep_their_code_and_message() {
    let error = SshError::AuthenticationFailed {
        user: "ops".to_owned(),
        methods: vec!["publickey".to_owned()],
    };
    let command_error = ssh_error(&error);
    assert_eq!(command_error.code, "SSH_AUTHENTICATION_FAILED");
    assert_eq!(command_error.message, error.to_string());
}

#[test]
fn a_test_outcome_reaches_the_webview_in_camel_case() {
    use crate::connections::{TestOutcome, TestReport};

    let dir = TempDir::new().unwrap();
    let prompt = tunnels(&dir)
        .ask(host_key("bastion.example.test", 22), Vec::new())
        .unwrap();
    let json = serde_json::to_value(TestOutcome::UnknownHostKey { prompt }).unwrap();
    assert_eq!(json["kind"], "unknownHostKey");
    assert_eq!(json["prompt"]["server"], "bastion.example.test");
    assert_eq!(json["prompt"]["keyType"], "ssh-ed25519");
    assert_eq!(json["prompt"]["fingerprint"], FINGERPRINT);
    assert_eq!(json["prompt"]["knownTypes"], serde_json::json!([]));
    assert!(
        !json.to_string().contains("AAAAC3"),
        "the public key stays in Rust"
    );

    let report = TestReport {
        server: "MySQL".to_owned(),
        version: "8.4.0".to_owned(),
        tls_version: None,
        tls_cipher: None,
        elapsed_ms: 12,
        ssh: Some(super::TunnelReport::of(&host_key(
            "bastion.example.test",
            2222,
        ))),
    };
    let json = serde_json::to_value(TestOutcome::Connected { report }).unwrap();
    assert_eq!(json["kind"], "connected");
    assert_eq!(json["report"]["elapsedMs"], 12);
    assert_eq!(
        json["report"]["ssh"],
        serde_json::json!({
            "server": "[bastion.example.test]:2222",
            "keyType": "ssh-ed25519",
            "fingerprint": FINGERPRINT,
        })
    );
}
