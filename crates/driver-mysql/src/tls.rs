//! TLS settings for `mysql_async` from a connection's [`TlsConfig`] (ADR-0006 point 3, ADR-0019).
//!
//! | Mode | Server certificate | Trusted roots |
//! |---|---|---|
//! | Disabled | no TLS | none |
//! | Preferred, Required | accepted unchecked | the operating system's, only because `mysql_async` builds a verifier |
//! | Verify-CA | must chain to a trusted root; the name is not checked | the operating system's and the CA file |
//! | Verify-identity | as verify-CA, and must name `server_host` | the operating system's and the CA file |
//!
//! The root list that `mysql_async` compiles in is always turned off.

use std::path::Path;
use std::sync::Arc;

use mysql_async::{ClientIdentity, SslOpts};
use noila_core::{ConnectionConfig, DbError, Secret, SecretBundle, TlsConfig, TlsMode};
use rustls::RootCertStore;
use rustls::crypto::ring::sign::any_supported_type;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::CertifiedKey;
use tokio::sync::OnceCell;

/// The operating system's trusted roots, read once per process (ADR-0006).
static SYSTEM_ROOTS: OnceCell<Arc<[CertificateDer<'static>]>> = OnceCell::const_new();

/// Whether the mode checks the server's certificate against trusted roots.
pub(crate) fn verifies(mode: TlsMode) -> bool {
    matches!(mode, TlsMode::VerifyCa | TlsMode::VerifyIdentity)
}

/// Checks the settings that do not need a file or the network. Each rule says what the user would otherwise get
/// silently: a CA file that is never used, or half of a client certificate.
pub(crate) fn check(config: &ConnectionConfig, secrets: &SecretBundle) -> Result<(), DbError> {
    let tls = &config.tls;
    if config.dial.host.is_empty() {
        return Err(invalid("the host is empty"));
    }
    if tls.mode != TlsMode::Disabled && config.server_host.is_empty() {
        return Err(invalid(
            "the server host is empty; TLS needs it for the server's name",
        ));
    }
    if tls.mode == TlsMode::Disabled && (tls.ca_file.is_some() || tls.client_cert_file.is_some()) {
        return Err(invalid(
            "TLS is disabled, so a CA file or a client certificate would not be used",
        ));
    }
    if tls.ca_file.is_some() && !verifies(tls.mode) {
        return Err(invalid(
            "a CA file is used only to verify the server's certificate; choose verify-CA or verify-identity",
        ));
    }
    match (&tls.client_cert_file, &secrets.client_key_pem) {
        (Some(_), None) => Err(invalid(
            "the client certificate has no private key; add the key or remove the certificate",
        )),
        (None, Some(_)) => Err(invalid(
            "there is a private key but no client certificate; add the certificate or remove the key",
        )),
        _ => Ok(()),
    }
}

/// The `mysql_async` TLS options for `config`, or `None` for [`TlsMode::Disabled`]. Reads the CA file and the
/// client certificate, so that a bad file is reported as an invalid setting before any network I/O.
pub(crate) async fn ssl_opts(
    config: &ConnectionConfig,
    secrets: &SecretBundle,
) -> Result<Option<SslOpts>, DbError> {
    let tls: &TlsConfig = &config.tls;
    if tls.mode == TlsMode::Disabled {
        return Ok(None);
    }
    let mut roots: Vec<CertificateDer<'static>> = system_roots().await.to_vec();
    if let Some(path) = &tls.ca_file {
        roots.extend(ca_certificates(path).await?);
    }
    if roots.is_empty() {
        // mysql_async cannot build its certificate verifier without a root, even when it accepts any certificate.
        // With no root and MariaDB 11.4 or later, it would also fall back to MariaDB's own certificate check.
        return Err(DbError::Tls {
            message: "no trusted root certificate: the operating system's store is empty and the connection has \
                      no CA file"
                .to_owned(),
        });
    }
    let identity = match (&tls.client_cert_file, &secrets.client_key_pem) {
        (Some(cert_file), Some(key)) => Some(client_identity(cert_file, key).await?),
        _ => None,
    };
    let opts = SslOpts::default()
        .with_disable_built_in_roots(true)
        .with_root_certs(
            roots
                .iter()
                .map(|root| root.as_ref().to_vec().into())
                .collect(),
        )
        .with_client_identity(identity)
        // The name sent in SNI and, in verify-identity, checked against the certificate. Behind an SSH tunnel it
        // differs from the host that is dialed (ADR-0017).
        .with_danger_tls_hostname_override(Some(config.server_host.clone()))
        .with_danger_accept_invalid_certs(!verifies(tls.mode))
        .with_danger_skip_domain_validation(tls.mode == TlsMode::VerifyCa);
    Ok(Some(opts))
}

/// The roots that rustls accepts, and how many it refused. One root that rustls cannot parse would otherwise
/// fail every connection, because `mysql_async` adds them all again for each one (ADR-0006).
pub(crate) fn usable_roots(
    certificates: Vec<CertificateDer<'static>>,
) -> (Vec<CertificateDer<'static>>, usize) {
    let mut store = RootCertStore::empty();
    let total = certificates.len();
    let usable: Vec<_> = certificates
        .into_iter()
        .filter(|certificate| store.add(certificate.clone()).is_ok())
        .collect();
    let refused = total - usable.len();
    (usable, refused)
}

async fn system_roots() -> Arc<[CertificateDer<'static>]> {
    SYSTEM_ROOTS
        .get_or_init(|| async {
            match tokio::task::spawn_blocking(load_system_roots).await {
                Ok(roots) => roots,
                Err(error) => {
                    tracing::warn!(%error, "reading the operating system's trusted roots failed");
                    Arc::from(Vec::new())
                }
            }
        })
        .await
        .clone()
}

fn load_system_roots() -> Arc<[CertificateDer<'static>]> {
    let result = rustls_native_certs::load_native_certs();
    let (usable, refused) = usable_roots(result.certs);
    // Counts only, never a certificate's content (ADR-0006).
    tracing::info!(
        usable = usable.len(),
        refused,
        load_errors = result.errors.len(),
        "read the operating system's trusted roots for MySQL and MariaDB connections"
    );
    Arc::from(usable)
}

/// The certificates of a CA file. Every one must be usable as a root, so that a wrong file is reported now and not
/// as an unknown issuer later.
pub(crate) async fn ca_certificates(path: &Path) -> Result<Vec<CertificateDer<'static>>, DbError> {
    let shown = path.display();
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|error| invalid(format!("cannot read the CA file {shown}: {error}")))?;
    // The PEM error is not shown: it can quote a line of the file, which might be a key chosen by mistake.
    let certificates = certificates_in(&bytes)
        .map_err(|_| invalid(format!("the CA file {shown} is not valid PEM")))?;
    if certificates.is_empty() {
        return Err(invalid(format!(
            "the CA file {shown} contains no certificate"
        )));
    }
    let mut store = RootCertStore::empty();
    for certificate in &certificates {
        store.add(certificate.clone()).map_err(|error| {
            invalid(format!(
                "the CA file {shown} contains a certificate that cannot be trusted: {error}"
            ))
        })?;
    }
    Ok(certificates)
}

/// The client certificate and its key, checked here so that a wrong file or key is an invalid setting. A message
/// about the key never contains any of it (R6).
pub(crate) async fn client_identity(
    cert_file: &Path,
    key: &Secret,
) -> Result<ClientIdentity, DbError> {
    let shown = cert_file.display();
    let bytes = tokio::fs::read(cert_file).await.map_err(|error| {
        invalid(format!(
            "cannot read the client certificate {shown}: {error}"
        ))
    })?;
    let certificates = certificates_in(&bytes)
        .map_err(|_| invalid(format!("the client certificate {shown} is not valid PEM")))?;
    if certificates.is_empty() {
        return Err(invalid(format!(
            "the client certificate file {shown} contains no certificate"
        )));
    }
    let Ok(parsed_key) = PrivateKeyDer::from_pem_slice(key.expose().as_bytes()) else {
        return Err(invalid(
            "the client certificate's private key is not a PEM private key (PKCS #8, PKCS #1 or SEC1)",
        ));
    };
    let Ok(signing_key) = any_supported_type(&parsed_key) else {
        return Err(invalid(
            "the client certificate's private key is not an RSA, ECDSA or Ed25519 key that can be used",
        ));
    };
    if CertifiedKey::new(certificates, signing_key)
        .keys_match()
        .is_err()
    {
        return Err(invalid(format!(
            "the private key does not belong to the client certificate {shown}"
        )));
    }
    Ok(ClientIdentity::new(
        bytes.into(),
        key.expose().as_bytes().to_vec().into(),
    ))
}

fn certificates_in(
    bytes: &[u8],
) -> Result<Vec<CertificateDer<'static>>, rustls::pki_types::pem::Error> {
    CertificateDer::pem_slice_iter(bytes).collect()
}

fn invalid(message: impl Into<String>) -> DbError {
    DbError::InvalidConfig {
        message: message.into(),
    }
}
