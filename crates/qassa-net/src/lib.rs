//! The certificates Qassa trusts when it downloads models, voices and
//! fonts, or talks to the person's own AI service. One choice for every
//! crate, so they cannot drift apart.

use ureq::tls::{RootCerts, TlsConfig};

/// The computer's own certificates as well as the built-in list, so
/// downloads work behind company networks and antivirus that check HTTPS.
/// Android's own certificate check needs its Java side set up first: there
/// the built-in list is used.
pub fn roots() -> RootCerts {
    roots_for(cfg!(target_os = "android"))
}

fn roots_for(android: bool) -> RootCerts {
    if android {
        RootCerts::WebPki
    } else {
        RootCerts::PlatformVerifier
    }
}

/// TLS settings with [`roots`].
pub fn tls_config() -> TlsConfig {
    TlsConfig::builder().root_certs(roots()).build()
}

/// A plain HTTP client with [`tls_config`].
pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().tls_config(tls_config()).build().new_agent()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_uses_the_built_in_list_and_the_rest_the_system_check() {
        assert!(matches!(roots_for(true), RootCerts::WebPki));
        assert!(matches!(roots_for(false), RootCerts::PlatformVerifier));
        #[cfg(not(target_os = "android"))]
        assert!(matches!(roots(), RootCerts::PlatformVerifier));
    }
}
