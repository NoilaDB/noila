//! Spike T1.6c: self-contained dependencies. Throwaway code; only ADR-0006 is merged.
//!
//! Subcommands:
//!   certs <dir>               writes a test CA, and a server certificate for 127.0.0.1 and localhost signed by it
//!   roots                     loads the operating system's root certificates through rustls-native-certs
//!   mysql-tls <port> <dir>    TLS to a noila-test MySQL container that uses the certificates from `certs`
//!                             (password in NOILA_SPIKE_PW)
//!   https <dir>               reqwest with rustls (ring) and the platform verifier: a local TLS server, and the
//!                             project's updater endpoint on GitHub
//!   keyring                   round trip and size limits in the platform credential store
//!   sqlite                    version and compile options of the bundled SQLite

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

type Res<T> = Result<T, Box<dyn Error + Send + Sync>>;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("");
    let result = match cmd {
        "certs" => certs(Path::new(arg(&args, 2))),
        "roots" => roots().map(|_| ()),
        "roots-compare" => roots_compare(),
        "mysql-tls" => {
            mysql_tls(
                arg(&args, 2).parse().unwrap_or(3306),
                Path::new(arg(&args, 3)),
            )
            .await
        }
        "https" => https(Path::new(arg(&args, 2))).await,
        "get" => get(arg(&args, 2)).await,
        "keyring" => keyring(),
        "sqlite" => sqlite(),
        _ => Err("usage: spike certs|roots|mysql-tls|https|keyring|sqlite".into()),
    };
    if let Err(e) = result {
        println!("ERROR: {e}");
        std::process::exit(1);
    }
}

fn arg(args: &[String], i: usize) -> &str {
    args.get(i).map(String::as_str).unwrap_or("")
}

// rustls 0.23.48 marks `ring::default_provider` deprecated ("no support for post-quantum algorithms").
#[allow(deprecated)]
fn install_ring() {
    // reqwest's `rustls-no-provider` feature uses the process default provider and panics without one.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

// ---------- certs ----------

fn certs(dir: &Path) -> Res<()> {
    use rcgen::{
        BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose,
    };
    std::fs::create_dir_all(dir)?;
    let ca_key = KeyPair::generate()?;
    let mut ca_params = CertificateParams::new(Vec::<String>::new())?;
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "Noila spike T1.6c test CA");
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let ca_cert = ca_params.self_signed(&ca_key)?;
    let issuer = Issuer::new(ca_params, ca_key);

    let server_key = KeyPair::generate()?;
    let mut server_params =
        CertificateParams::new(vec!["localhost".to_string(), "127.0.0.1".to_string()])?;
    server_params
        .distinguished_name
        .push(DnType::CommonName, "localhost");
    let server_cert = server_params.signed_by(&server_key, &issuer)?;

    std::fs::write(dir.join("ca.pem"), ca_cert.pem())?;
    std::fs::write(dir.join("server-cert.pem"), server_cert.pem())?;
    std::fs::write(dir.join("server-key.pem"), server_key.serialize_pem())?;
    println!(
        "certs: wrote ca.pem, server-cert.pem, server-key.pem (ECDSA P-256) to {}",
        dir.display()
    );
    Ok(())
}

fn read_pem_certs(path: &Path) -> Res<Vec<rustls::pki_types::CertificateDer<'static>>> {
    use rustls::pki_types::pem::PemObject;
    let data = std::fs::read(path)?;
    let certs =
        rustls::pki_types::CertificateDer::pem_slice_iter(&data).collect::<Result<Vec<_>, _>>()?;
    Ok(certs)
}

// ---------- roots ----------

struct Roots {
    all: Vec<rustls::pki_types::CertificateDer<'static>>,
    accepted: Vec<rustls::pki_types::CertificateDer<'static>>,
}

fn roots() -> Res<Roots> {
    let t = Instant::now();
    let loaded = rustls_native_certs::load_native_certs();
    let load_ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "roots: rustls-native-certs loaded {} certificates in {:.1} ms, {} errors",
        loaded.certs.len(),
        load_ms,
        loaded.errors.len()
    );
    for e in loaded.errors.iter().take(5) {
        println!("  load error: {e}");
    }
    let mut accepted = Vec::new();
    let mut rejected: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let t = Instant::now();
    for cert in &loaded.certs {
        let mut store = rustls::RootCertStore::empty();
        match store.add(cert.clone()) {
            Ok(()) => accepted.push(cert.clone()),
            Err(e) => *rejected.entry(format!("{e:?}")).or_default() += 1,
        }
    }
    println!(
        "roots: {} accepted by rustls RootCertStore::add, {} rejected ({:.1} ms)",
        accepted.len(),
        loaded.certs.len() - accepted.len(),
        t.elapsed().as_secs_f64() * 1000.0
    );
    for (kind, n) in &rejected {
        println!("  rejected {n}: {kind}");
    }
    let total: usize = loaded.certs.iter().map(|c| c.len()).sum();
    println!("roots: {} bytes of DER in total", total);
    Ok(Roots {
        all: loaded.certs,
        accepted,
    })
}

/// Common name from a DER-encoded X.501 name; good enough for a report.
fn cn(name: &[u8]) -> String {
    let oid = [0x06, 0x03, 0x55, 0x04, 0x03];
    if let Some(i) = name.windows(5).position(|w| w == oid) {
        let len = name.get(i + 6).copied().unwrap_or(0) as usize;
        if let Some(v) = name.get(i + 7..i + 7 + len) {
            return String::from_utf8_lossy(v).into_owned();
        }
    }
    // Fall back to the organization name (2.5.4.10).
    let oid = [0x06, 0x03, 0x55, 0x04, 0x0a];
    if let Some(i) = name.windows(5).position(|w| w == oid) {
        let len = name.get(i + 6).copied().unwrap_or(0) as usize;
        if let Some(v) = name.get(i + 7..i + 7 + len) {
            return format!("O={}", String::from_utf8_lossy(v));
        }
    }
    "?".to_string()
}

fn roots_compare() -> Res<()> {
    let os = rustls_native_certs::load_native_certs();
    let mut store = rustls::RootCertStore::empty();
    let (added, ignored) = store.add_parsable_certificates(os.certs);
    println!(
        "compare: {added} OS roots parsed, {ignored} ignored; webpki-roots has {}",
        webpki_roots::TLS_SERVER_ROOTS.len()
    );
    let os_spki: std::collections::HashSet<&[u8]> = store
        .roots
        .iter()
        .map(|a| a.subject_public_key_info.as_ref())
        .collect();
    let moz_spki: std::collections::HashSet<&[u8]> = webpki_roots::TLS_SERVER_ROOTS
        .iter()
        .map(|a| a.subject_public_key_info.as_ref())
        .collect();
    let both = os_spki.intersection(&moz_spki).count();
    println!("compare: {both} roots are in both lists (same public key)");
    let mut missing: Vec<String> = webpki_roots::TLS_SERVER_ROOTS
        .iter()
        .filter(|a| !os_spki.contains(a.subject_public_key_info.as_ref()))
        .map(|a| cn(a.subject.as_ref()))
        .collect();
    missing.sort();
    println!(
        "compare: {} webpki-roots CAs are NOT in this machine's store, for example:",
        missing.len()
    );
    for name in [
        "ISRG Root X1",
        "ISRG Root X2",
        "DigiCert Global Root G2",
        "Amazon Root CA 1",
        "GTS Root R1",
        "Baltimore CyberTrust Root",
        "DigiCert Global Root CA",
        "USERTrust RSA Certification Authority",
        "Starfield Services Root Certificate Authority - G2",
        "Microsoft RSA Root Certificate Authority 2017",
    ] {
        let in_os = store.roots.iter().any(|a| cn(a.subject.as_ref()) == name);
        let in_moz = webpki_roots::TLS_SERVER_ROOTS
            .iter()
            .any(|a| cn(a.subject.as_ref()) == name);
        println!("  {name}: OS store {in_os}, webpki-roots {in_moz}");
    }
    let mut only_os: Vec<String> = store
        .roots
        .iter()
        .filter(|a| !moz_spki.contains(a.subject_public_key_info.as_ref()))
        .map(|a| cn(a.subject.as_ref()))
        .collect();
    only_os.sort();
    println!(
        "compare: {} OS roots are not in webpki-roots: {:?}",
        only_os.len(),
        only_os
    );
    Ok(())
}

// ---------- mysql-tls ----------

async fn mysql_tls(port: u16, dir: &Path) -> Res<()> {
    use mysql_async::prelude::Queryable;
    use mysql_async::{OptsBuilder, SslOpts};
    let pw = std::env::var("NOILA_SPIKE_PW")?;
    let roots = roots()?;
    let ca = read_pem_certs(&dir.join("ca.pem"))?;
    // mysql_async 0.37.1 does not export `PathOrBuf`; it is reached through `From<Vec<u8>>` and `From<PathBuf>`.
    let bufs = |certs: &[rustls::pki_types::CertificateDer<'static>]| -> Vec<Vec<u8>> {
        certs.iter().map(|c| c.as_ref().to_vec()).collect()
    };
    let only = |ders: Vec<Vec<u8>>| -> SslOpts {
        SslOpts::default()
            .with_root_certs(ders.into_iter().map(Into::into).collect())
            .with_disable_built_in_roots(true)
    };
    println!(
        "mysql: process default provider before connecting: {}",
        rustls::crypto::CryptoProvider::get_default().is_some()
    );

    let cases: Vec<(&str, SslOpts)> = vec![
        (
            "1 OS roots (accepted only), built-in roots off, no test CA: expect UnknownIssuer",
            only(bufs(&roots.accepted)),
        ),
        (
            "2 OS roots (accepted only) + test CA, built-in roots off: expect success",
            only([bufs(&roots.accepted), bufs(&ca)].concat()),
        ),
        (
            "3 every OS root as loaded + test CA, built-in roots off",
            only([bufs(&roots.all), bufs(&ca)].concat()),
        ),
        (
            "4 built-in roots (webpki-roots) only: expect UnknownIssuer",
            SslOpts::default(),
        ),
        (
            "5 test CA only, built-in roots off: expect success",
            only(bufs(&ca)),
        ),
        (
            "6 test CA file by path, built-in roots off: expect success",
            SslOpts::default()
                .with_root_certs(vec![dir.join("ca.pem").into()])
                .with_disable_built_in_roots(true),
        ),
    ];
    for (name, ssl) in cases {
        let opts = OptsBuilder::default()
            .ip_or_hostname("127.0.0.1")
            .tcp_port(port)
            .user(Some("root"))
            .pass(Some(pw.clone()))
            .prefer_socket(false)
            .ssl_opts(ssl);
        let t = Instant::now();
        match mysql_async::Conn::new(opts).await {
            Ok(mut conn) => {
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let rows: Vec<(String, String)> = conn
                    .query(
                        "SHOW SESSION STATUS WHERE Variable_name IN ('Ssl_version', 'Ssl_cipher')",
                    )
                    .await?;
                println!("mysql {name}\n  OK in {ms:.1} ms: {rows:?}");
                conn.disconnect().await?;
            }
            Err(e) => {
                println!(
                    "mysql {name}\n  FAILED in {:.1} ms: {e}",
                    t.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
    }
    // Connect time with all accepted OS roots, repeated, to see the cost of parsing them per connection.
    let mut times = Vec::new();
    for _ in 0..5 {
        let ssl = only([bufs(&roots.accepted), bufs(&ca)].concat());
        let opts = OptsBuilder::default()
            .ip_or_hostname("127.0.0.1")
            .tcp_port(port)
            .user(Some("root"))
            .pass(Some(pw.clone()))
            .prefer_socket(false)
            .ssl_opts(ssl);
        let t = Instant::now();
        let conn = mysql_async::Conn::new(opts).await?;
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        conn.disconnect().await?;
    }
    let mut times_ca = Vec::new();
    for _ in 0..5 {
        let ssl = only(bufs(&ca));
        let opts = OptsBuilder::default()
            .ip_or_hostname("127.0.0.1")
            .tcp_port(port)
            .user(Some("root"))
            .pass(Some(pw.clone()))
            .prefer_socket(false)
            .ssl_opts(ssl);
        let t = Instant::now();
        let conn = mysql_async::Conn::new(opts).await?;
        times_ca.push(t.elapsed().as_secs_f64() * 1000.0);
        conn.disconnect().await?;
    }
    println!(
        "mysql: process default provider after connecting: {}",
        rustls::crypto::CryptoProvider::get_default().is_some()
    );
    println!(
        "mysql connect ms with OS roots + CA: {:?}",
        times
            .iter()
            .map(|t| (t * 10.0).round() / 10.0)
            .collect::<Vec<_>>()
    );
    println!(
        "mysql connect ms with CA only:       {:?}",
        times_ca
            .iter()
            .map(|t| (t * 10.0).round() / 10.0)
            .collect::<Vec<_>>()
    );
    Ok(())
}

// ---------- https ----------

async fn serve_tls(dir: &Path) -> Res<std::net::SocketAddr> {
    use rustls::pki_types::PrivateKeyDer;
    use rustls::pki_types::pem::PemObject;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let certs = read_pem_certs(&dir.join("server-cert.pem"))?;
    let key = PrivateKeyDer::from_pem_file(dir.join("server-key.pem"))?;
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)?;
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                if let Ok(mut tls) = acceptor.accept(tcp).await {
                    let mut buf = vec![0u8; 4096];
                    let _ = tls.read(&mut buf).await;
                    let _ = tls
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                        )
                        .await;
                    let _ = tls.shutdown().await;
                }
            });
        }
    });
    Ok(addr)
}

async fn https(dir: &Path) -> Res<()> {
    let no_provider = std::panic::catch_unwind(|| reqwest::Client::builder().build().is_ok());
    println!(
        "https 0 build a client before any provider is installed: {}",
        match no_provider {
            Ok(ok) => format!("returned (ok: {ok})"),
            Err(_) => "PANICKED".to_string(),
        }
    );
    install_ring();
    let addr = serve_tls(dir).await?;
    let ca_pem = std::fs::read(dir.join("ca.pem"))?;
    let local = format!("https://127.0.0.1:{}/", addr.port());

    let report = |name: &str, r: Result<reqwest::Response, reqwest::Error>, ms: f64| match r {
        Ok(resp) => println!("https {name}\n  OK in {ms:.1} ms: HTTP {}", resp.status()),
        Err(e) => {
            let mut chain = format!("{e}");
            let mut src = e.source();
            while let Some(s) = src {
                chain.push_str(&format!(" <- {s}"));
                src = s.source();
            }
            println!("https {name}\n  FAILED in {ms:.1} ms: {chain}");
        }
    };

    let client = reqwest::Client::builder().build()?;
    let t = Instant::now();
    report(
        "1 local server, platform verifier, no extra roots: expect failure",
        client.get(&local).send().await,
        ms(t),
    );

    let client = reqwest::Client::builder()
        .tls_certs_merge([reqwest::Certificate::from_pem(&ca_pem)?])
        .build()?;
    let t = Instant::now();
    report(
        "2 local server, platform verifier + test CA merged: expect success",
        client.get(&local).send().await,
        ms(t),
    );

    let client = reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(&ca_pem)?])
        .build()?;
    let t = Instant::now();
    report(
        "3 local server, test CA only: expect success",
        client.get(&local).send().await,
        ms(t),
    );

    let client = reqwest::Client::builder().build()?;
    let endpoint = "https://github.com/noiladb/noila/releases/latest/download/latest.json";
    let t = Instant::now();
    report(
        "4 updater endpoint on GitHub, platform verifier (any HTTP status means TLS verified)",
        client.get(endpoint).send().await,
        ms(t),
    );
    Ok(())
}

async fn get(url: &str) -> Res<()> {
    install_ring();
    let client = reqwest::Client::builder().build()?;
    let t = Instant::now();
    match client.get(url).send().await {
        Ok(r) => println!("get {url}: HTTP {} in {:.1} ms", r.status(), ms(t)),
        Err(e) => {
            let mut chain = format!("{e}");
            let mut src = e.source();
            while let Some(s) = src {
                chain.push_str(&format!(" <- {s}"));
                src = s.source();
            }
            println!("get {url}: FAILED in {:.1} ms: {chain}", ms(t));
        }
    }
    Ok(())
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

// ---------- keyring ----------

#[cfg(windows)]
fn platform_store() -> Res<Arc<keyring_core::api::CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(target_os = "linux")]
fn platform_store() -> Res<Arc<keyring_core::api::CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(target_os = "macos")]
fn platform_store() -> Res<Arc<keyring_core::api::CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

fn keyring() -> Res<()> {
    let t = Instant::now();
    let store = match platform_store() {
        Ok(s) => s,
        Err(e) => {
            println!("keyring: no platform store: {e} ({:?})", e);
            return Ok(());
        }
    };
    println!("keyring: store {:?} opened in {:.1} ms", store.id(), ms(t));
    keyring_core::set_default_store(store);
    let service = "dev.noiladb.noila.spike-t1-6c";
    let user = format!("spike-{}", std::process::id());
    let entry = keyring_core::Entry::new(service, &user)?;

    let text = "Parol: Oʻzbekiston Тошкент 🔑 — test value, not a secret";
    let t = Instant::now();
    entry.set_password(text)?;
    let set_ms = ms(t);
    let t = Instant::now();
    let back = entry.get_password()?;
    let get_ms = ms(t);
    println!(
        "keyring: set {set_ms:.1} ms, get {get_ms:.1} ms, round trip equal: {}",
        back == text
    );

    for len in [100usize, 1000, 1280, 1281, 2000, 4000] {
        let value: String = std::iter::repeat_n('a', len).collect();
        match entry.set_password(&value) {
            Ok(()) => {
                let ok = entry.get_password().map(|v| v == value).unwrap_or(false);
                println!("keyring: password of {len} ASCII chars: stored, read back equal: {ok}");
            }
            Err(e) => println!("keyring: password of {len} ASCII chars: REFUSED: {e}"),
        }
    }
    for len in [2560usize, 2561, 4096] {
        let value = vec![0x5au8; len];
        match entry.set_secret(&value) {
            Ok(()) => {
                let ok = entry.get_secret().map(|v| v == value).unwrap_or(false);
                println!("keyring: secret of {len} bytes: stored, read back equal: {ok}");
            }
            Err(e) => println!("keyring: secret of {len} bytes: REFUSED: {e}"),
        }
    }
    let t = Instant::now();
    entry.delete_credential()?;
    println!("keyring: deleted in {:.1} ms", ms(t));
    match entry.get_password() {
        Err(keyring_core::Error::NoEntry) => {
            println!("keyring: read after delete: NoEntry (as expected)")
        }
        other => println!("keyring: read after delete: unexpected {other:?}"),
    }
    Ok(())
}

// ---------- sqlite ----------

fn sqlite() -> Res<()> {
    println!(
        "sqlite: rusqlite reports SQLite {} ({})",
        rusqlite::version(),
        rusqlite::version_number()
    );
    let conn = rusqlite::Connection::open_in_memory()?;
    let mut stmt = conn.prepare("PRAGMA compile_options")?;
    let opts: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    println!("sqlite: {} compile options: {}", opts.len(), opts.join(" "));
    let json: String = conn.query_row("SELECT json_object('a', 1)", [], |r| r.get(0))?;
    println!("sqlite: json_object works: {json}");
    for (name, sql) in [
        ("fts5", "CREATE VIRTUAL TABLE t5 USING fts5(x)"),
        ("rtree", "CREATE VIRTUAL TABLE tr USING rtree(id, a, b)"),
    ] {
        match conn.execute(sql, []) {
            Ok(_) => println!("sqlite: {name}: available"),
            Err(e) => println!("sqlite: {name}: not available ({e})"),
        }
    }
    // ENABLE_LOAD_EXTENSION is compiled in; SQLite keeps the SQL function off until the C API turns it on.
    match conn.query_row("SELECT load_extension('does-not-exist')", [], |r| {
        r.get::<_, Option<String>>(0)
    }) {
        Ok(v) => println!("sqlite: load_extension() from SQL: allowed (returned {v:?})"),
        Err(e) => println!("sqlite: load_extension() from SQL: refused ({e})"),
    }
    let exe: PathBuf = std::env::current_exe()?;
    println!("sqlite: running from {}", exe.display());
    Ok(())
}
