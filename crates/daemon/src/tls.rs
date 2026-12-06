//! The encrypted connection to the central log server (D72, Syslog over
//! TLS): rustls (TLS written in Rust), TLS 1.2 or 1.3, with the server's
//! certificate checked against IT's authority file or the computer's
//! trusted authorities.

use std::sync::Arc;

use anyhow::Context;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};

/// The TLS settings for connecting: trusts `ca_file` (PEM, one or more
/// certificates) or, when it is empty, the computer's trusted authorities.
pub fn connector(ca_file: &str) -> anyhow::Result<tokio_rustls::TlsConnector> {
    let mut roots = rustls::RootCertStore::empty();
    if ca_file.trim().is_empty() {
        let found = rustls_native_certs::load_native_certs();
        for cert in found.certs {
            let _ = roots.add(cert);
        }
    } else {
        for cert in CertificateDer::pem_file_iter(ca_file)
            .with_context(|| format!("reading the log server's authority file {ca_file}"))?
        {
            roots.add(cert?)?;
        }
    }
    if roots.is_empty() {
        anyhow::bail!("no trusted certificate authority for the log server");
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(tokio_rustls::TlsConnector::from(Arc::new(config)))
}

/// The name the server's certificate must carry: the host part of
/// "host:port" (a name or an IP address).
pub fn server_name(server: &str) -> anyhow::Result<ServerName<'static>> {
    let host = host_of(server);
    ServerName::try_from(host.to_string())
        .map_err(|_| anyhow::anyhow!("the log server address {server} has no valid host name"))
}

fn host_of(server: &str) -> &str {
    // "[::1]:6514" → "::1"; "logs.example.org:6514" → "logs.example.org".
    if let Some(rest) = server.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest);
    }
    server.rsplit_once(':').map_or(server, |(h, _)| h)
}

/// This computer's name, for the messages.
pub fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_names_are_taken_from_addresses() {
        assert_eq!(host_of("logs.example.org:6514"), "logs.example.org");
        assert_eq!(host_of("127.0.0.1:5140"), "127.0.0.1");
        assert_eq!(host_of("[::1]:6514"), "::1");
        assert!(server_name("127.0.0.1:5140").is_ok());
        assert!(server_name("logs.example.org:6514").is_ok());
    }

    #[test]
    fn a_missing_authority_file_is_an_error() {
        assert!(connector("/nonexistent/ca.pem").is_err());
    }
}
