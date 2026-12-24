//! PEM files for the TLS carrier (#1730): certificate chains, CA bundles and private keys, read at
//! each dial or on change (FR-010). Every error names the file and never its contents.

use std::io;
use std::path::Path;
use std::sync::Arc;

use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::CertifiedKey;
use rustls::RootCertStore;

/// The ring crypto provider, TLS 1.2 and 1.3. rustls 0.23.48 deprecates `default_provider` for its
/// lack of post-quantum key exchange, which the private-CA enrollment link does not need and the
/// ring backend does not offer.
#[allow(
    deprecated,
    reason = "rustls deprecates the ring default provider for lacking post-quantum key exchange, \
              which this private-CA link does not need; ring keeps the build free of C and NASM"
)]
pub fn ring_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Installs ring as rustls' process-wide default provider, once; a later call is a no-op. The
/// binary links both ring and aws-lc-rs (ureq's platform verifier), so rustls cannot choose one and
/// `kube::Client` (which takes the process default) panics without this (#2689). The orchestrator
/// and the listener call it before anything builds a TLS config.
pub fn install_process_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = Arc::unwrap_or_clone(ring_provider()).install_default();
    }
}

fn invalid(what: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// The DER of every PEM block in `text` whose label `wanted` accepts, in order; `what` names the
/// source in an error. Other blocks (EC parameters, a key beside a chain) are skipped.
pub fn pem_blocks(text: &str, what: &str, wanted: fn(&str) -> bool) -> io::Result<Vec<Vec<u8>>> {
    let mut blocks = Vec::new();
    let mut rest = text.as_bytes();
    while !rest.trim_ascii().is_empty() {
        let (tail, pem) = x509_parser::pem::parse_x509_pem(rest)
            .map_err(|_| invalid(format!("{what} is not PEM")))?;
        if wanted(&pem.label) {
            blocks.push(pem.contents);
        }
        rest = tail;
    }
    if blocks.is_empty() {
        return Err(invalid(format!("{what} holds no usable PEM block")));
    }
    Ok(blocks)
}

fn is_certificate(label: &str) -> bool {
    label == "CERTIFICATE"
}

fn is_private_key(label: &str) -> bool {
    label.ends_with("PRIVATE KEY")
}

fn read(path: &Path) -> io::Result<String> {
    std::fs::read_to_string(path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

/// The certificates of the PEM file at `path`.
pub fn read_certs(path: &Path) -> io::Result<Vec<CertificateDer<'static>>> {
    let what = path.display().to_string();
    Ok(pem_blocks(&read(path)?, &what, is_certificate)?
        .into_iter()
        .map(CertificateDer::from)
        .collect())
}

/// The private key (PKCS#8 or SEC1) in PEM text `text`; `what` names the source.
pub fn parse_key(text: &str, what: &str) -> io::Result<PrivateKeyDer<'static>> {
    let block = pem_blocks(text, what, is_private_key)?.remove(0);
    PrivateKeyDer::try_from(block).map_err(|_| invalid(format!("{what} is not a private key")))
}

/// The private key in the PEM file at `path`.
pub fn read_key(path: &Path) -> io::Result<PrivateKeyDer<'static>> {
    parse_key(&read(path)?, &path.display().to_string())
}

/// A trust store holding every certificate of the PEM bundle at `path`.
pub fn read_roots(path: &Path) -> io::Result<Arc<RootCertStore>> {
    let mut roots = RootCertStore::empty();
    for cert in read_certs(path)? {
        roots.add(cert).map_err(|_| {
            invalid(format!(
                "{} holds an unusable CA certificate",
                path.display()
            ))
        })?;
    }
    Ok(Arc::new(roots))
}

/// A signing key and its chain, from PEM texts.
pub fn certified_key(chain_pem: &str, key_pem: &str, what: &str) -> io::Result<Arc<CertifiedKey>> {
    let chain = pem_blocks(
        chain_pem,
        &format!("the {what} certificate chain"),
        is_certificate,
    )?
    .into_iter()
    .map(CertificateDer::from)
    .collect();
    let key = parse_key(key_pem, &format!("the {what} key"))?;
    let signing = rustls::crypto::ring::sign::any_supported_type(&key)
        .map_err(|_| invalid(format!("the {what} key is not usable")))?;
    Ok(Arc::new(CertifiedKey::new(chain, signing)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_without_a_pem_block_is_refused_naming_its_source() {
        let error = pem_blocks("  \n", "/etc/ca.pem", is_certificate).unwrap_err();
        assert!(error.to_string().contains("/etc/ca.pem"), "{error}");
        assert!(pem_blocks("garbage", "x", is_certificate).is_err());
    }

    #[test]
    fn a_missing_file_is_named_in_the_error() {
        let error = read_certs(Path::new("/nonexistent/c.pem")).unwrap_err();
        assert!(error.to_string().contains("/nonexistent/c.pem"), "{error}");
    }

    #[test]
    fn a_generated_chain_and_key_make_a_certified_key_and_roots() {
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["h".into()])
            .unwrap()
            .self_signed(&key)
            .unwrap();
        assert!(certified_key(&cert.pem(), &key.serialize_pem(), "server").is_ok());
        // EC parameters before the key, and a key beside the chain, are skipped by label.
        let params =
            "-----BEGIN EC PARAMETERS-----\nBggqhkjOPQMBBw==\n-----END EC PARAMETERS-----\n";
        let combined = format!("{}{params}{}", cert.pem(), key.serialize_pem());
        assert!(certified_key(&combined, &combined, "server").is_ok());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ca.pem");
        std::fs::write(&path, cert.pem()).unwrap();
        assert_eq!(read_roots(&path).unwrap().len(), 1);
    }
}
