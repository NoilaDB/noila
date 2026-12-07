//! The TLS crypto provider (MASTER.md §5, ADR-0006).
//!
//! Noila uses one TLS stack, rustls with the `ring` provider. reqwest, which the updater uses, is built with
//! `rustls-no-provider` and panics when no provider is installed, so [`install_crypto_provider`] runs first in
//! `main`, before anything can open a TLS connection.

/// Installs rustls's `ring` provider as the process default. A second call keeps the provider already installed.
pub fn install_crypto_provider() {
    // ADR-0006: rustls 0.23.48 deprecates `ring::default_provider` because ring has no post-quantum key exchange.
    // It is still the chosen provider: aws-lc-rs would add a C and assembly build, and deny.toml bans it.
    #[expect(
        deprecated,
        reason = "ring stays the provider until ADR-0006 is revised"
    )]
    let provider = rustls::crypto::ring::default_provider();
    // Fails only if a provider is already installed. In the app this is the first call; in tests another test may
    // have installed the same provider already.
    let _ = provider.install_default();
}

#[cfg(test)]
mod tests {
    use rustls::crypto::CryptoProvider;

    use super::install_crypto_provider;

    /// ADR-0006: a default provider exists after start-up, and it is `ring`'s.
    #[test]
    fn the_ring_provider_is_the_process_default() {
        install_crypto_provider();
        install_crypto_provider();

        let installed = CryptoProvider::get_default().unwrap();
        #[expect(
            deprecated,
            reason = "the provider that install_crypto_provider installs"
        )]
        let ring = rustls::crypto::ring::default_provider();
        let suites = |provider: &CryptoProvider| -> Vec<_> {
            provider
                .cipher_suites
                .iter()
                .map(|suite| suite.suite())
                .collect()
        };
        assert!(!installed.cipher_suites.is_empty());
        assert_eq!(suites(installed), suites(&ring));
        assert_eq!(installed.kx_groups.len(), ring.kx_groups.len());
    }
}
