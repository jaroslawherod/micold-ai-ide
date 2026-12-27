//! A linked daemon's identity, read from the client certificate the TLS handshake verified (#1730,
//! FR-003, research R3): exactly one SAN URI `urn:micold:daemon:<wire id>`, at most one
//! `urn:micold:tenant:<id>`, and the serial as lower-case hex for revocation (FR-009). The chain
//! is not checked here: rustls did that before the certificate is handed over.

use std::fmt;

use serde::{Deserialize, Serialize};
use x509_parser::extensions::GeneralName;
use x509_parser::prelude::{FromDer, X509Certificate};

use super::ca::{serial_hex, DAEMON_URN_PREFIX, TENANT_URN_PREFIX};
use super::revocation::RevocationSource;
use crate::fleet::announce::RefuseReason;
use crate::fleet::record::TenantId;
use crate::platform::protocol::routing::WireDaemonId;

/// Who a certificate names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertIdentity {
    /// The daemon id of its daemon URI.
    pub daemon: WireDaemonId,
    /// The tenant of its tenant URI, when it has one.
    pub tenant: Option<TenantId>,
    /// The serial, lower-case hex without leading zeros.
    pub serial: String,
}

/// Why a certificate names no identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum IdentityError {
    /// The DER is not an X.509 certificate.
    NotParsable,
    /// No `urn:micold:daemon:` URI.
    NoDaemonUri,
    /// More than one `urn:micold:daemon:` URI.
    SeveralDaemonUris,
    /// The daemon URI's id is not a valid daemon id.
    BadDaemonId(String),
    /// More than one `urn:micold:tenant:` URI.
    SeveralTenantUris,
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotParsable => f.write_str("the certificate cannot be parsed"),
            Self::NoDaemonUri => write!(f, "the certificate has no {DAEMON_URN_PREFIX} URI"),
            Self::SeveralDaemonUris => {
                write!(
                    f,
                    "the certificate has more than one {DAEMON_URN_PREFIX} URI"
                )
            }
            Self::BadDaemonId(id) => write!(f, "the certificate's daemon id {id:?} is not valid"),
            Self::SeveralTenantUris => {
                write!(
                    f,
                    "the certificate has more than one {TENANT_URN_PREFIX} URI"
                )
            }
        }
    }
}

/// The identity of the DER certificate `der` (contracts/link-carrier.md).
pub fn identity_of(der: &[u8]) -> Result<CertIdentity, IdentityError> {
    let (_, cert) = X509Certificate::from_der(der).map_err(|_| IdentityError::NotParsable)?;
    let uris: Vec<&str> = match cert.subject_alternative_name() {
        Ok(Some(san)) => san
            .value
            .general_names
            .iter()
            .filter_map(|name| match name {
                GeneralName::URI(uri) => Some(*uri),
                _ => None,
            })
            .collect(),
        Ok(None) => Vec::new(),
        Err(_) => return Err(IdentityError::NotParsable),
    };
    let daemon = match only(&uris, DAEMON_URN_PREFIX) {
        Ok(Some(id)) => {
            WireDaemonId::new(id).map_err(|_| IdentityError::BadDaemonId(id.to_owned()))?
        }
        Ok(None) => return Err(IdentityError::NoDaemonUri),
        Err(()) => return Err(IdentityError::SeveralDaemonUris),
    };
    let tenant = only(&uris, TENANT_URN_PREFIX)
        .map_err(|()| IdentityError::SeveralTenantUris)?
        .map(|id| TenantId::new(Some(id)));
    Ok(CertIdentity {
        daemon,
        tenant,
        serial: serial_hex(cert.raw_serial()),
    })
}

/// Why a TLS link's certificate refused it, with the sentence the verdict carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CertificateRefusal {
    /// The certificate names no identity.
    Identity(IdentityError),
    /// The announced daemon id is not the certificate's.
    IdMismatch {
        /// What `Hello`'s preamble announced.
        announced: WireDaemonId,
        /// What the certificate names.
        certificate: WireDaemonId,
    },
    /// The announced tenant is not the certificate's.
    TenantMismatch {
        /// What the preamble announced.
        announced: String,
        /// What the certificate names, if anything.
        certificate: Option<String>,
    },
    /// The certificate's serial is revoked.
    Revoked {
        /// The daemon the certificate names.
        daemon: WireDaemonId,
        /// Its serial.
        serial: String,
    },
}

impl CertificateRefusal {
    /// The verdict's reason.
    pub fn reason(&self) -> RefuseReason {
        match self {
            Self::Identity(_) => RefuseReason::CertificateIdentity,
            Self::IdMismatch { .. } => RefuseReason::IdentityMismatch,
            Self::TenantMismatch { .. } => RefuseReason::TenantMismatch,
            Self::Revoked { .. } => RefuseReason::Revoked,
        }
    }

    /// The verdict's sentence: names both ids on a mismatch and the serial on a revocation.
    pub fn message(&self) -> String {
        match self {
            Self::Identity(error) => format!("the client certificate was refused: {error}"),
            Self::IdMismatch {
                announced,
                certificate,
            } => format!(
                "the link announced daemon {announced} but its certificate names daemon \
                 {certificate}"
            ),
            Self::TenantMismatch {
                announced,
                certificate,
            } => format!(
                "the link announced tenant {announced} but its certificate names {}",
                certificate
                    .as_deref()
                    .map_or_else(|| "no tenant".to_owned(), |t| format!("tenant {t}"))
            ),
            Self::Revoked { daemon, serial } => {
                format!("the certificate of daemon {daemon} (serial {serial}) is revoked")
            }
        }
    }
}

/// The link checks of contracts/link-carrier.md, in order: the certificate names an identity, the
/// announced id (and tenant, when one is announced) is the certificate's, and its serial is not
/// revoked. `der` is the verified client certificate.
pub fn check_link_certificate(
    der: &[u8],
    announced: &WireDaemonId,
    announced_tenant: Option<&str>,
    revocations: &dyn RevocationSource,
) -> Result<CertIdentity, CertificateRefusal> {
    let identity = identity_of(der).map_err(CertificateRefusal::Identity)?;
    if &identity.daemon != announced {
        return Err(CertificateRefusal::IdMismatch {
            announced: announced.clone(),
            certificate: identity.daemon,
        });
    }
    // Compared as the registry files them: trimmed, blank or absent meaning the default tenant.
    let certificate_tenant = identity.tenant.clone().unwrap_or_default();
    if let Some(tenant) = announced_tenant.filter(|t| TenantId::new(Some(t)) != certificate_tenant)
    {
        return Err(CertificateRefusal::TenantMismatch {
            announced: tenant.to_owned(),
            certificate: identity.tenant.as_ref().map(|t| t.as_str().to_owned()),
        });
    }
    if revocations.is_revoked(&identity.daemon, &identity.serial) {
        return Err(CertificateRefusal::Revoked {
            daemon: identity.daemon,
            serial: identity.serial,
        });
    }
    Ok(identity)
}

/// The rest of the one URI starting with `prefix`; `Err` for two or more.
fn only<'a>(uris: &[&'a str], prefix: &str) -> Result<Option<&'a str>, ()> {
    let mut found = uris.iter().filter_map(|uri| uri.strip_prefix(prefix));
    let first = found.next();
    match found.next() {
        Some(_) => Err(()),
        None => Ok(first),
    }
}

#[cfg(test)]
mod tests {
    use rcgen::{CertificateParams, KeyPair, SanType, SerialNumber};

    use super::*;

    fn der(uris: &[&str], serial: &[u8]) -> Vec<u8> {
        let mut params = CertificateParams::default();
        params.subject_alt_names = uris
            .iter()
            .map(|uri| SanType::URI((*uri).to_owned().try_into().unwrap()))
            .collect();
        params.serial_number = Some(SerialNumber::from_slice(serial));
        let key = KeyPair::generate().unwrap();
        params.self_signed(&key).unwrap().der().to_vec()
    }

    #[test]
    fn the_daemon_uri_tenant_uri_and_serial_are_read() {
        let cert = der(
            &[
                "urn:micold:daemon:box-1",
                "urn:micold:tenant:acme",
                "https://other",
            ],
            &[0x00, 0x1f, 0xa0],
        );
        let identity = identity_of(&cert).unwrap();
        assert_eq!(identity.daemon.as_str(), "box-1");
        assert_eq!(identity.tenant.as_ref().map(TenantId::as_str), Some("acme"));
        assert_eq!(identity.serial, "1fa0");
    }

    #[test]
    fn a_certificate_without_a_tenant_uri_has_no_tenant() {
        let identity = identity_of(&der(&["urn:micold:daemon:box"], &[1])).unwrap();
        assert_eq!(identity.tenant, None);
        assert_eq!(identity.serial, "1");
    }

    #[test]
    fn no_or_two_daemon_uris_are_refused() {
        assert_eq!(
            identity_of(&der(&["urn:micold:tenant:a"], &[1])),
            Err(IdentityError::NoDaemonUri)
        );
        assert_eq!(
            identity_of(&der(&[], &[1])),
            Err(IdentityError::NoDaemonUri)
        );
        assert_eq!(
            identity_of(&der(&["urn:micold:daemon:a", "urn:micold:daemon:b"], &[1])),
            Err(IdentityError::SeveralDaemonUris)
        );
    }

    #[test]
    fn two_tenant_uris_and_a_bad_id_are_refused() {
        assert_eq!(
            identity_of(&der(
                &[
                    "urn:micold:daemon:a",
                    "urn:micold:tenant:x",
                    "urn:micold:tenant:y"
                ],
                &[1]
            )),
            Err(IdentityError::SeveralTenantUris)
        );
        assert!(matches!(
            identity_of(&der(&["urn:micold:daemon:"], &[1])),
            Err(IdentityError::BadDaemonId(_))
        ));
    }

    struct Revoked(&'static str);

    impl RevocationSource for Revoked {
        fn is_revoked(&self, _daemon: &WireDaemonId, serial: &str) -> bool {
            serial == self.0
        }
    }

    fn id(text: &str) -> WireDaemonId {
        WireDaemonId::new(text).unwrap()
    }

    #[test]
    fn the_link_checks_refuse_each_case_with_its_reason_and_sentence() {
        let cert = der(
            &["urn:micold:daemon:box", "urn:micold:tenant:acme"],
            &[0x2a],
        );
        let none = super::super::revocation::NoRevocations;
        let ok = check_link_certificate(&cert, &id("box"), Some("acme"), &none).unwrap();
        assert_eq!(ok.daemon, id("box"));
        assert!(check_link_certificate(&cert, &id("box"), None, &none).is_ok());
        assert!(check_link_certificate(&cert, &id("box"), Some(" acme"), &none).is_ok());
        let untenanted = der(&["urn:micold:daemon:box"], &[0x2b]);
        assert!(check_link_certificate(&untenanted, &id("box"), Some("default"), &none).is_ok());

        let mismatch = check_link_certificate(&cert, &id("other"), None, &none).unwrap_err();
        assert_eq!(mismatch.reason(), RefuseReason::IdentityMismatch);
        let text = mismatch.message();
        assert!(text.contains("other") && text.contains("box"), "{text}");

        let tenant = check_link_certificate(&cert, &id("box"), Some("beta"), &none).unwrap_err();
        assert_eq!(tenant.reason(), RefuseReason::TenantMismatch);
        assert!(tenant.message().contains("beta") && tenant.message().contains("acme"));

        let revoked = check_link_certificate(&cert, &id("box"), None, &Revoked("2a")).unwrap_err();
        assert_eq!(revoked.reason(), RefuseReason::Revoked);
        assert!(revoked.message().contains("2a"), "{}", revoked.message());

        let bare = der(&["https://x"], &[1]);
        let identity = check_link_certificate(&bare, &id("box"), None, &none).unwrap_err();
        assert_eq!(identity.reason(), RefuseReason::CertificateIdentity);
    }

    #[test]
    fn bytes_that_are_not_a_certificate_are_refused() {
        assert_eq!(identity_of(b"nope"), Err(IdentityError::NotParsable));
    }
}
