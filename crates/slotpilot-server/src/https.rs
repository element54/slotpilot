//! What the service's own requests to the internet share: the voices an
//! administrator downloads (`voice_install.rs`) and the check for a new
//! version (`update_check.rs`). Nothing else reaches the internet.

use std::sync::Arc;

use ureq::tls::{TlsConfig, TlsProvider};

/// TLS for ureq: rustls with ring's cryptography and Mozilla's roots.
pub fn tls() -> TlsConfig {
    // Deprecated in rustls for lacking post-quantum key exchange, which
    // keeps a connection secret from later decryption: what is fetched is
    // public, and its origin is checked as before.
    #[expect(
        deprecated,
        reason = "ring without post-quantum key exchange is fine here"
    )]
    let crypto = rustls::crypto::ring::default_provider();
    TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(crypto))
        .build()
}
