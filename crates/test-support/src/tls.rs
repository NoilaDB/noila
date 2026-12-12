//! Test certificates, and how a test server sets up TLS.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use noila_core::Secret;
use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, DnType, ExtendedKeyUsagePurpose, IsCa,
    KeyPair, KeyUsagePurpose,
};

use crate::HarnessError;
use crate::server::random_hex;

/// Where a server's certificate files go in the container.
pub(crate) const CA_FILE: &str = "/noila/tls/ca.pem";
pub(crate) const CERT_FILE: &str = "/noila/tls/server-cert.pem";
pub(crate) const KEY_FILE: &str = "/noila/tls/server-key.pem";

/// How a test server sets up TLS.
#[derive(Debug, Clone, Copy)]
pub enum ServerTls<'a> {
    /// The image's own setup: MySQL and MariaDB 11.8 create a self-signed certificate when they start; MariaDB
    /// 10.11 has no TLS.
    ImageDefault,
    /// No TLS: the server refuses to switch a connection to TLS.
    Off,
    /// TLS with the server certificate of these test certificates. The server also trusts their CA for client
    /// certificates, which `REQUIRE X509` accounts need.
    Certificates(&'a TestCertificates),
}

/// A throwaway certificate authority with a server and a client certificate, made for one test run. The keys are
/// ECDSA P-256 and exist only in this process, in a temporary directory that is removed on drop, and in the
/// containers that use them.
///
/// - The server certificate names only [`SERVER_NAME`](TestCertificates::SERVER_NAME), not `127.0.0.1`, so a
///   connection to the published port fails a host-name check unless it names the server by that name.
/// - The client certificate's subject is `CN=` [`CLIENT_NAME`](TestCertificates::CLIENT_NAME).
/// - A second CA, which signed none of them, is there to be refused.
pub struct TestCertificates {
    dir: PathBuf,
    ca_file: PathBuf,
    other_ca_file: PathBuf,
    client_cert_file: PathBuf,
    client_key_pem: Secret,
    ca_pem: String,
    server_cert_pem: String,
    server_key_pem: Secret,
}

impl TestCertificates {
    /// The only name in the server certificate.
    pub const SERVER_NAME: &'static str = "noila-server.test";
    /// The common name of the client certificate.
    pub const CLIENT_NAME: &'static str = "noila-test-client";

    /// Creates a CA, a server and a client certificate signed by it, and a second CA, and writes the public
    /// files to a new temporary directory.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Certificate`] if a certificate cannot be made, and [`HarnessError::Io`] if the files cannot
    /// be written.
    pub fn generate() -> Result<Self, HarnessError> {
        let ca = certificate_authority("Noila Test CA")?;
        let other_ca = certificate_authority("Noila Other Test CA")?;

        let server_key = KeyPair::generate().map_err(certificate_error)?;
        let mut server = CertificateParams::new(vec![Self::SERVER_NAME.to_owned()])
            .map_err(certificate_error)?;
        server
            .distinguished_name
            .push(DnType::CommonName, Self::SERVER_NAME);
        server.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        let server_cert = server
            .signed_by(&server_key, &ca)
            .map_err(certificate_error)?;

        let client_key = KeyPair::generate().map_err(certificate_error)?;
        let mut client = CertificateParams::new(Vec::<String>::new()).map_err(certificate_error)?;
        client
            .distinguished_name
            .push(DnType::CommonName, Self::CLIENT_NAME);
        client.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
        let client_cert = client
            .signed_by(&client_key, &ca)
            .map_err(certificate_error)?;

        let dir = std::env::temp_dir().join(format!("noila-test-tls-{}", random_hex(8)?));
        fs::create_dir(&dir)?;
        let certificates = Self {
            ca_file: dir.join("ca.pem"),
            other_ca_file: dir.join("other-ca.pem"),
            client_cert_file: dir.join("client-cert.pem"),
            dir,
            client_key_pem: Secret::new(client_key.serialize_pem()),
            ca_pem: ca.pem(),
            server_cert_pem: server_cert.pem(),
            server_key_pem: Secret::new(server_key.serialize_pem()),
        };
        // From here on, an error drops `certificates`, which removes the directory.
        fs::write(&certificates.ca_file, &certificates.ca_pem)?;
        fs::write(&certificates.other_ca_file, other_ca.pem())?;
        fs::write(&certificates.client_cert_file, client_cert.pem())?;
        Ok(certificates)
    }

    /// The PEM file of the CA that signed the server and the client certificate.
    pub fn ca_file(&self) -> &Path {
        &self.ca_file
    }

    /// The PEM file of a second CA, which signed neither certificate.
    pub fn other_ca_file(&self) -> &Path {
        &self.other_ca_file
    }

    /// The PEM file of the client certificate.
    pub fn client_cert_file(&self) -> &Path {
        &self.client_cert_file
    }

    /// The client certificate's private key in PEM, as a connection's
    /// [`SecretBundle::client_key_pem`](noila_core::SecretBundle::client_key_pem).
    pub fn client_key_pem(&self) -> Secret {
        self.client_key_pem.clone()
    }

    /// The files a server needs, by their path in the container.
    pub(crate) fn server_files(&self) -> [(&'static str, Vec<u8>); 3] {
        [
            (CA_FILE, self.ca_pem.as_bytes().to_vec()),
            (CERT_FILE, self.server_cert_pem.as_bytes().to_vec()),
            (KEY_FILE, self.server_key_pem.expose().as_bytes().to_vec()),
        ]
    }
}

impl Drop for TestCertificates {
    fn drop(&mut self) {
        // Best effort: the directory holds only public certificates, in the system's temporary directory.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl fmt::Debug for TestCertificates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestCertificates")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// A self-signed CA that may sign certificates but not other CAs.
fn certificate_authority(name: &str) -> Result<CertifiedIssuer<'static, KeyPair>, HarnessError> {
    let key = KeyPair::generate().map_err(certificate_error)?;
    let mut params = CertificateParams::new(Vec::<String>::new()).map_err(certificate_error)?;
    params.distinguished_name.push(DnType::CommonName, name);
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    CertifiedIssuer::self_signed(params, key).map_err(certificate_error)
}

fn certificate_error(error: rcgen::Error) -> HarnessError {
    HarnessError::Certificate(error.to_string())
}
