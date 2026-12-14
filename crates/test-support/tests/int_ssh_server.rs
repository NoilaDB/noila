//! Integration tests of the test SSH server (T2.6): it starts in a `noila-test` container from an image with the
//! same label, publishes port 22 on `127.0.0.1` only, makes the test keys, refuses endpoints it did not create,
//! and is removed.
//!
//! They need Docker, so `pnpm check` compiles and ignores them; `pnpm check:int` runs them.

use std::net::TcpListener;

use noila_core::Endpoint;
use noila_test_support::{
    HarnessError, LABEL, Refusal, TestKey, TestSshServer, ensure_harness_ssh_endpoint,
};
use testcontainers::bollard::Docker;
use testcontainers::bollard::models::PortBinding;
use testcontainers::bollard::query_parameters::InspectContainerOptions;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn the_ssh_server_runs_labeled_on_loopback_and_is_removed() {
    let server = TestSshServer::start()
        .await
        .unwrap_or_else(|error| panic!("the SSH server did not start: {error}"));
    let docker = Docker::connect_with_defaults()
        .unwrap_or_else(|error| panic!("Docker is not reachable: {error}"));
    let details = docker
        .inspect_container(server.container_id(), None::<InspectContainerOptions>)
        .await
        .unwrap_or_else(|error| panic!("the container cannot be inspected: {error}"));

    let config = details.config.clone().unwrap_or_default();
    let labels = config.labels.unwrap_or_default();
    assert_eq!(labels.get(LABEL).map(String::as_str), Some("harness"));
    assert!(server.container_name().starts_with("noila-test-sshd-"));
    let image = config.image.unwrap_or_default();
    assert!(image.starts_with("noila-test-sshd:"), "{image}");
    let image_details = docker
        .inspect_image(&image)
        .await
        .unwrap_or_else(|error| panic!("the image cannot be inspected: {error}"));
    let image_labels = image_details
        .config
        .and_then(|config| config.labels)
        .unwrap_or_default();
    assert_eq!(
        image_labels.get(LABEL).map(String::as_str),
        Some("harness"),
        "the image carries the label too"
    );

    let endpoint = server
        .endpoint()
        .await
        .unwrap_or_else(|error| panic!("the server's own endpoint: {error}"));
    let ports = details
        .network_settings
        .and_then(|settings| settings.ports)
        .unwrap_or_default();
    let published: Vec<(&String, &Vec<PortBinding>)> = ports
        .iter()
        .filter_map(|(port, bindings)| bindings.as_ref().map(|bindings| (port, bindings)))
        .collect();
    let expected = PortBinding {
        host_ip: Some("127.0.0.1".to_owned()),
        host_port: Some(endpoint.port.to_string()),
    };
    assert_eq!(
        published,
        [(&"22/tcp".to_owned(), &vec![expected])],
        "only 22, only on 127.0.0.1"
    );
    assert!(details.mounts.unwrap_or_default().is_empty(), "no volume");
    assert!(
        server.openssh_version().starts_with("OpenSSH_"),
        "{}",
        server.openssh_version()
    );

    // R3: another host name for the same port, and a port that is no test SSH server, are refused.
    assert_eq!(
        refusal(
            ensure_harness_ssh_endpoint(&Endpoint {
                host: "localhost".to_owned(),
                port: endpoint.port,
            })
            .await
        ),
        Some(Refusal::NotLoopback)
    );
    let Ok((other_port, _listener)) = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| Ok((listener.local_addr()?.port(), listener)))
    else {
        panic!("no local port for the check")
    };
    assert_eq!(
        refusal(
            ensure_harness_ssh_endpoint(&Endpoint {
                host: "127.0.0.1".to_owned(),
                port: other_port,
            })
            .await
        ),
        Some(Refusal::NotCreatedHere)
    );

    let types: Vec<String> = server
        .host_key_fingerprints()
        .await
        .unwrap_or_else(|error| panic!("the host keys: {error}"))
        .into_iter()
        .map(|(key_type, fingerprint)| {
            assert!(fingerprint.starts_with("SHA256:"), "{fingerprint}");
            key_type
        })
        .collect();
    for key_type in ["ECDSA", "ED25519", "RSA"] {
        assert!(
            types.iter().any(|t| t == key_type),
            "{key_type} in {types:?}"
        );
    }
    for key in TestKey::ALL {
        let text = server
            .private_key(key)
            .await
            .unwrap_or_else(|error| panic!("{key:?}: {error}"));
        let text = text.expose();
        assert!(text.starts_with("-----BEGIN "), "{key:?}");
        let encrypted = text.contains("ENCRYPTED") || {
            // An OpenSSH key names its cipher inside the Base64 data; "none" means not encrypted.
            text.contains("OPENSSH") && !openssh_key_is_plain(text)
        };
        assert_eq!(
            encrypted,
            matches!(
                key,
                TestKey::Ed25519Encrypted | TestKey::RsaPemEncrypted | TestKey::RsaPkcs8Encrypted
            ),
            "{key:?}"
        );
    }
    assert_eq!(server.passphrase().expose().len(), 32);
    assert_eq!(server.password().expose().len(), 64);

    let id = server.container_id().to_owned();
    server
        .stop()
        .await
        .unwrap_or_else(|error| panic!("the server did not stop: {error}"));
    assert!(
        docker
            .inspect_container(&id, None::<InspectContainerOptions>)
            .await
            .is_err(),
        "the container is gone"
    );
    assert_eq!(
        refusal(ensure_harness_ssh_endpoint(&endpoint).await),
        Some(Refusal::NotCreatedHere),
        "a stopped server's endpoint is refused"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker: run with pnpm check:int"]
async fn a_dropped_ssh_server_is_removed_too() {
    let server = TestSshServer::start()
        .await
        .unwrap_or_else(|error| panic!("the SSH server did not start: {error}"));
    let id = server.container_id().to_owned();
    drop(server);
    let docker = Docker::connect_with_defaults()
        .unwrap_or_else(|error| panic!("Docker is not reachable: {error}"));
    assert!(
        docker
            .inspect_container(&id, None::<InspectContainerOptions>)
            .await
            .is_err(),
        "the container is gone"
    );
}

fn refusal(result: Result<(), HarnessError>) -> Option<Refusal> {
    match result {
        Err(HarnessError::Refused { refusal, .. }) => Some(refusal),
        _ => None,
    }
}

/// Whether an OpenSSH private key's cipher is `none`: the Base64 data starts with `openssh-key-v1\0`, then the
/// length-prefixed cipher name.
fn openssh_key_is_plain(text: &str) -> bool {
    let body: String = text
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    // "openssh-key-v1\0" + u32 length 4 + "none" encodes to this Base64 prefix.
    body.starts_with("b3BlbnNzaC1rZXktdjEAAAAABG5vbmU")
}
