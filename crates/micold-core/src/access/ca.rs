//! The orchestrator's certificate authority (#1729, contracts/ca.md): a [`CertificateAuthority`]
//! trait, the built-in [`BuiltinCa`] on `rcgen`, and the checks a CSR passes before anything is
//! signed ([`ValidCsr`]). The CA never touches the store: serials, tokens and revocation are the
//! enrollment service's, so an external CA can replace this one (FR-001).
//!
//! The CA key is a [`CaKey`]: it has a redacting `Debug` and no `Serialize`, so it cannot reach a
//! log line, an API reply or an audit row (FR-004).

use std::fmt;
use std::time::Duration;

use rcgen::{
    BasicConstraints, CertificateParams, CertificateSigningRequestParams, DistinguishedName,
    DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair, KeyUsagePurpose, SanType, SerialNumber,
    PKCS_ECDSA_P256_SHA256,
};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use x509_parser::certification_request::X509CertificationRequest;
use x509_parser::prelude::FromDer;
use x509_parser::x509::AlgorithmIdentifier;

use super::auth::CertSerial;
use crate::fleet::record::TenantId;
use crate::platform::protocol::routing::WireDaemonId;

/// The URI prefix of a daemon's certificate identity (research R4).
pub const DAEMON_URN_PREFIX: &str = "urn:micold:daemon:";
/// The URI prefix of the optional tenant identity (the profile #1730 consumes).
pub const TENANT_URN_PREFIX: &str = "urn:micold:tenant:";
/// A certificate is valid from this long before it was issued (clock skew, R5).
pub const BACKDATE_SECS: u64 = 60;
/// The shortest lifetime configuration may ask for (FR-002).
pub const MIN_LIFETIME: Duration = Duration::from_secs(3600);
/// The longest lifetime configuration may ask for (FR-002).
pub const MAX_LIFETIME: Duration = Duration::from_secs(7 * 24 * 3600);
/// The lifetime when none is configured.
pub const DEFAULT_LIFETIME: Duration = Duration::from_secs(24 * 3600);
/// When a certificate valid `not_before..not_after` (Unix seconds) is due for renewal: two thirds
/// into its lifetime, counted from its issue, not from the backdated `not_before` (FR-011).
pub fn renewal_due(not_before: u64, not_after: u64) -> u64 {
    let issued = if not_after.saturating_sub(not_before) > BACKDATE_SECS {
        not_before + BACKDATE_SECS
    } else {
        not_before
    };
    issued + not_after.saturating_sub(issued) * 2 / 3
}

/// The CA certificate is valid this long (ten years).
const CA_LIFETIME_SECS: u64 = 10 * 365 * 24 * 3600;

/// Why a CSR or a signing request was refused. One reason per request, distinct (edge cases).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaError {
    /// The CSR is empty, not PEM or DER, or not a certification request.
    MalformedCsr,
    /// The CSR's own signature does not verify.
    BadCsrSignature,
    /// The CSR's key is not ECDSA P-256, ECDSA P-384 or Ed25519 (R2).
    UnsupportedKey,
    /// The requested lifetime is outside 1 h to 7 d (FR-002).
    LifetimeOutOfRange,
    /// The CA failed to build or sign a certificate.
    Signing,
}

impl CaError {
    /// The refusal name the HTTP endpoint and audit rows use.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MalformedCsr => "malformed_csr",
            Self::BadCsrSignature => "bad_csr_signature",
            Self::UnsupportedKey => "unsupported_key",
            Self::LifetimeOutOfRange => "lifetime_out_of_range",
            Self::Signing => "signing_failed",
        }
    }
}

impl fmt::Display for CaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for CaError {}

/// How long an issued certificate is valid: 1 h to 7 d, default 24 h (FR-002). The only
/// constructor reachable from configuration is [`CertLifetime::new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CertLifetime(Duration);

impl CertLifetime {
    /// `lifetime`; refused outside [`MIN_LIFETIME`] to [`MAX_LIFETIME`].
    pub fn new(lifetime: Duration) -> Result<Self, CaError> {
        if (MIN_LIFETIME..=MAX_LIFETIME).contains(&lifetime) {
            Ok(Self(lifetime))
        } else {
            Err(CaError::LifetimeOutOfRange)
        }
    }

    /// Any lifetime, for tests that must issue a 10-minute certificate (SC-002, research R5).
    /// Not compiled into a release build: the daemon enables `test-support` only as a
    /// dev-dependency.
    #[cfg(any(test, feature = "test-support"))]
    pub fn unchecked_for_tests(lifetime: Duration) -> Self {
        Self(lifetime)
    }

    /// The lifetime in seconds.
    pub fn as_secs(self) -> u64 {
        self.0.as_secs()
    }
}

impl Default for CertLifetime {
    fn default() -> Self {
        Self(DEFAULT_LIFETIME)
    }
}

/// The CA's signing key. Its `Debug` shows nothing, and it has no `Serialize` (FR-004).
pub struct CaKey(KeyPair);

impl fmt::Debug for CaKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CaKey(<redacted>)")
    }
}

/// The key algorithm of a CSR, after the check of [`ValidCsr::parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// ECDSA over P-256.
    P256,
    /// ECDSA over P-384.
    P384,
    /// Ed25519.
    Ed25519,
}

/// A CSR whose signature verified and whose key is accepted. Only [`ValidCsr::parse`] builds one.
#[derive(Debug, Clone)]
pub struct ValidCsr {
    params: CertificateSigningRequestParams,
    kind: KeyKind,
    subject_daemon: Option<WireDaemonId>,
}

impl ValidCsr {
    /// Parse a CSR in PEM or DER and check it: the signature verifies and the key is one of
    /// [`KeyKind`] (R2). The checks run in that order of cheapness; the reasons are distinct.
    pub fn parse(csr: &[u8]) -> Result<Self, CaError> {
        let der = csr_der(csr)?;
        let (_, request) =
            X509CertificationRequest::from_der(&der).map_err(|_| CaError::MalformedCsr)?;
        let info = &request.certification_request_info;
        let kind = key_kind(&info.subject_pki.algorithm)?;
        request
            .verify_signature()
            .map_err(|_| CaError::BadCsrSignature)?;
        let common_name = info
            .subject
            .iter_common_name()
            .next()
            .and_then(|name| name.as_str().ok())
            .map(str::to_owned);
        // rcgen re-verifies the signature and refuses extensions it cannot carry over.
        let params = CertificateSigningRequestParams::from_der(&der.as_slice().into())
            .map_err(|_| CaError::MalformedCsr)?;
        let from_san = params
            .params
            .subject_alt_names
            .iter()
            .find_map(|san| match san {
                SanType::URI(uri) => uri.as_str().strip_prefix(DAEMON_URN_PREFIX),
                _ => None,
            });
        let subject_daemon = from_san
            .map(str::to_owned)
            .or(common_name)
            .and_then(|id| WireDaemonId::new(id).ok());
        Ok(Self {
            params,
            kind,
            subject_daemon,
        })
    }

    /// The daemon id the CSR's subject names, if any (the FR-008 check).
    pub fn subject_daemon(&self) -> Option<&WireDaemonId> {
        self.subject_daemon.as_ref()
    }

    /// The key algorithm.
    pub fn kind(&self) -> KeyKind {
        self.kind
    }
}

/// A certificate the CA issued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issued {
    /// The certificate, PEM.
    pub pem: String,
    /// Its serial, to be recorded by the caller.
    pub serial: CertSerial,
    /// The daemon it names.
    pub daemon_id: WireDaemonId,
    /// Unix seconds.
    pub not_before: u64,
    /// Unix seconds.
    pub not_after: u64,
}

/// What enrollment, renewal and revocation need of a CA (FR-001).
pub trait CertificateAuthority: Send + Sync {
    /// PEM of the CA certificate daemons pin.
    fn ca_certificate(&self) -> &str;
    /// SHA-256 of the CA certificate DER, lower-case hex (`ca_sha256`).
    fn fingerprint(&self) -> &str;
    /// Sign a validated CSR for `daemon` with `lifetime`, valid from `now - 60 s`.
    fn sign(
        &self,
        csr: &ValidCsr,
        daemon: &WireDaemonId,
        tenant: Option<&TenantId>,
        lifetime: CertLifetime,
        now: u64,
    ) -> Result<Issued, CaError>;
}

/// The built-in CA on `rcgen`: ECDSA P-256 (R2).
pub struct BuiltinCa {
    cert_pem: String,
    fingerprint: String,
    issuer: Issuer<'static, KeyPair>,
}

impl fmt::Debug for BuiltinCa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BuiltinCa({})", self.fingerprint)
    }
}

impl BuiltinCa {
    /// A new CA: a fresh key and a self-signed certificate valid for ten years from `now`.
    /// Returns the CA and its key (for the owner-only file, R3).
    pub fn generate(now: u64) -> Result<(Self, CaKey), CaError> {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(|_| CaError::Signing)?;
        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, "Micold orchestrator CA");
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        params.not_before = unix(now.saturating_sub(BACKDATE_SECS))?;
        params.not_after = unix(now + CA_LIFETIME_SECS)?;
        params.serial_number = Some(SerialNumber::from_slice(&random_serial()?));
        let cert = params.self_signed(&key).map_err(|_| CaError::Signing)?;
        let key_pem = key.serialize_pem();
        let ca = Self::load(&cert.pem(), &key_pem)?;
        Ok((
            ca,
            CaKey(KeyPair::from_pem(&key_pem).map_err(|_| CaError::Signing)?),
        ))
    }

    /// The CA stored as `cert_pem` and `key_pem`.
    pub fn load(cert_pem: &str, key_pem: &str) -> Result<Self, CaError> {
        let key = KeyPair::from_pem(key_pem).map_err(|_| CaError::Signing)?;
        let der = pem_contents(cert_pem, "CERTIFICATE").ok_or(CaError::Signing)?;
        let issuer = Issuer::from_ca_cert_pem(cert_pem, key).map_err(|_| CaError::Signing)?;
        Ok(Self {
            cert_pem: cert_pem.to_owned(),
            fingerprint: hex(&Sha256::digest(&der)),
            issuer,
        })
    }

    /// The PKCS#8 PEM of a key made by [`generate`](Self::generate), for the owner-only file.
    pub fn key_pem(key: &CaKey) -> String {
        key.0.serialize_pem()
    }

    /// Sign with a chosen serial: the seam [`sign`](CertificateAuthority::sign) and test doubles
    /// share. `serial` is big-endian bytes.
    pub fn sign_with_serial(
        &self,
        csr: &ValidCsr,
        daemon: &WireDaemonId,
        tenant: Option<&TenantId>,
        lifetime: CertLifetime,
        now: u64,
        serial: &[u8],
    ) -> Result<Issued, CaError> {
        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, daemon.as_str());
        let mut names = vec![format!("{DAEMON_URN_PREFIX}{daemon}")];
        names.extend(tenant.map(|tenant| format!("{TENANT_URN_PREFIX}{}", tenant.as_str())));
        for name in names {
            let uri = name.try_into().map_err(|_| CaError::Signing)?;
            params.subject_alt_names.push(SanType::URI(uri));
        }
        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
        params.use_authority_key_identifier_extension = true;
        let not_before = now.saturating_sub(BACKDATE_SECS);
        let not_after = now + lifetime.as_secs();
        params.not_before = unix(not_before)?;
        params.not_after = unix(not_after)?;
        params.serial_number = Some(SerialNumber::from_slice(serial));
        let mut request = csr.params.clone();
        request.params = params;
        let cert = request
            .signed_by(&self.issuer)
            .map_err(|_| CaError::Signing)?;
        Ok(Issued {
            pem: cert.pem(),
            serial: CertSerial::new(&serial_hex(serial)).map_err(|_| CaError::Signing)?,
            daemon_id: daemon.clone(),
            not_before,
            not_after,
        })
    }

    /// A server certificate for `host` (a DNS name or an IP address) and its key, for the
    /// enrollment listener (FR-010). Valid for `lifetime` from `now - 60 s`.
    pub fn issue_server(
        &self,
        host: &str,
        lifetime: CertLifetime,
        now: u64,
    ) -> Result<(String, String), CaError> {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(|_| CaError::Signing)?;
        let mut params = CertificateParams::default();
        params.distinguished_name = DistinguishedName::new();
        params.distinguished_name.push(DnType::CommonName, host);
        params.subject_alt_names = vec![match host.parse::<std::net::IpAddr>() {
            Ok(ip) => SanType::IpAddress(ip),
            Err(_) => SanType::DnsName(host.to_owned().try_into().map_err(|_| CaError::Signing)?),
        }];
        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params.use_authority_key_identifier_extension = true;
        params.not_before = unix(now.saturating_sub(BACKDATE_SECS))?;
        params.not_after = unix(now + lifetime.as_secs())?;
        params.serial_number = Some(SerialNumber::from_slice(&random_serial()?));
        let cert = params
            .signed_by(&key, &self.issuer)
            .map_err(|_| CaError::Signing)?;
        Ok((cert.pem(), key.serialize_pem()))
    }
}

impl CertificateAuthority for BuiltinCa {
    fn ca_certificate(&self) -> &str {
        &self.cert_pem
    }

    fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    fn sign(
        &self,
        csr: &ValidCsr,
        daemon: &WireDaemonId,
        tenant: Option<&TenantId>,
        lifetime: CertLifetime,
        now: u64,
    ) -> Result<Issued, CaError> {
        let serial = random_serial()?;
        self.sign_with_serial(csr, daemon, tenant, lifetime, now, &serial)
    }
}

/// 127 random bits behind a leading nibble that is never zero and a top bit that is never set: a
/// positive 32-digit DER integer, so the hex of the bytes is the hex any parser reads back.
fn random_serial() -> Result<[u8; 16], CaError> {
    let mut serial = [0_u8; 16];
    getrandom::fill(&mut serial).map_err(|_| CaError::Signing)?;
    serial[0] = (serial[0] & 0x7f) | 0x10;
    Ok(serial)
}

/// Big-endian `serial` as lower-case hex without leading zeros, as parsers print an integer.
pub(crate) fn serial_hex(serial: &[u8]) -> String {
    let text = hex(serial);
    let trimmed = text.trim_start_matches('0');
    if trimmed.is_empty() { "0" } else { trimmed }.to_owned()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unix(secs: u64) -> Result<OffsetDateTime, CaError> {
    i64::try_from(secs)
        .ok()
        .and_then(|secs| OffsetDateTime::from_unix_timestamp(secs).ok())
        .ok_or(CaError::Signing)
}

/// The DER inside the first PEM block of `text` when its label is `label`.
fn pem_contents(text: &str, label: &str) -> Option<Vec<u8>> {
    let (_, pem) = x509_parser::pem::parse_x509_pem(text.as_bytes()).ok()?;
    (pem.label == label).then_some(pem.contents)
}

/// A CSR given as PEM or DER, as DER.
fn csr_der(input: &[u8]) -> Result<Vec<u8>, CaError> {
    let text = input.trim_ascii();
    if text.is_empty() {
        return Err(CaError::MalformedCsr);
    }
    if !text.starts_with(b"-----BEGIN") {
        // DER is binary: its last bytes may be ASCII whitespace values, so never trim it.
        return Ok(input.to_vec());
    }
    let (_, pem) = x509_parser::pem::parse_x509_pem(text).map_err(|_| CaError::MalformedCsr)?;
    match pem.label.as_str() {
        "CERTIFICATE REQUEST" | "NEW CERTIFICATE REQUEST" => Ok(pem.contents),
        _ => Err(CaError::MalformedCsr),
    }
}

/// The accepted key kinds (R2): ECDSA P-256 and P-384, Ed25519. Anything else, RSA included, is
/// refused.
pub(crate) fn key_kind(algorithm: &AlgorithmIdentifier<'_>) -> Result<KeyKind, CaError> {
    match algorithm.algorithm.to_id_string().as_str() {
        "1.3.101.112" => Ok(KeyKind::Ed25519),
        "1.2.840.10045.2.1" => {
            let curve = algorithm
                .parameters
                .as_ref()
                .and_then(|parameters| parameters.as_oid().ok())
                .map(|oid| oid.to_id_string());
            match curve.as_deref() {
                Some("1.2.840.10045.3.1.7") => Ok(KeyKind::P256),
                Some("1.3.132.0.34") => Ok(KeyKind::P384),
                _ => Err(CaError::UnsupportedKey),
            }
        }
        _ => Err(CaError::UnsupportedKey),
    }
}

/// A CA double issuing the built-in CA's profile with a fixed serial sequence 1, 2, 3, ...: proves
/// an external CA can replace the built-in one without the service noticing (FR-001). For tests.
#[cfg(any(test, feature = "test-support"))]
pub struct FakeCa {
    inner: BuiltinCa,
    next: std::sync::atomic::AtomicU8,
}

#[cfg(any(test, feature = "test-support"))]
impl FakeCa {
    /// A double over a fresh built-in CA, valid from the real now.
    pub fn new() -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        Self {
            inner: BuiltinCa::generate(now).expect("a CA").0,
            next: std::sync::atomic::AtomicU8::new(1),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Default for FakeCa {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl CertificateAuthority for FakeCa {
    fn ca_certificate(&self) -> &str {
        self.inner.ca_certificate()
    }
    fn fingerprint(&self) -> &str {
        self.inner.fingerprint()
    }
    fn sign(
        &self,
        csr: &ValidCsr,
        daemon: &WireDaemonId,
        tenant: Option<&TenantId>,
        lifetime: CertLifetime,
        now: u64,
    ) -> Result<Issued, CaError> {
        let n = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner
            .sign_with_serial(csr, daemon, tenant, lifetime, now, &[n])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::{PKCS_ECDSA_P384_SHA384, PKCS_ED25519};
    use x509_parser::prelude::X509Certificate;

    const NOW: u64 = 1_800_000_000;

    fn csr_pem(alg: &'static rcgen::SignatureAlgorithm) -> String {
        let key = KeyPair::generate_for(alg).unwrap();
        CertificateParams::new(Vec::<String>::new())
            .unwrap()
            .serialize_request(&key)
            .unwrap()
            .pem()
            .unwrap()
    }

    fn daemon(id: &str) -> WireDaemonId {
        WireDaemonId::new(id).unwrap()
    }

    fn ca() -> BuiltinCa {
        BuiltinCa::generate(NOW).unwrap().0
    }

    fn parse_cert(pem: &str) -> Vec<u8> {
        x509_parser::pem::parse_x509_pem(pem.as_bytes())
            .unwrap()
            .1
            .contents
    }

    fn uri_sans(der: &[u8]) -> Vec<String> {
        let (_, cert) = X509Certificate::from_der(der).unwrap();
        cert.subject_alternative_name()
            .unwrap()
            .map(|san| {
                san.value
                    .general_names
                    .iter()
                    .filter_map(|name| match name {
                        x509_parser::extensions::GeneralName::URI(uri) => Some((*uri).to_owned()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn renewal_is_due_two_thirds_into_the_lifetime_from_issue() {
        // Issued at 1_000 for 600 s, backdated 60 s.
        assert_eq!(renewal_due(940, 1_600), 1_400);
        assert_eq!(renewal_due(0, 30), 20);
    }

    #[test]
    fn p256_p384_and_ed25519_csrs_sign_into_a_cert_chaining_to_the_ca_with_one_daemon_san() {
        let ca = ca();
        let ca_der = parse_cert(ca.ca_certificate());
        let (_, ca_cert) = X509Certificate::from_der(&ca_der).unwrap();
        for alg in [
            &PKCS_ECDSA_P256_SHA256,
            &PKCS_ECDSA_P384_SHA384,
            &PKCS_ED25519,
        ] {
            let csr = ValidCsr::parse(csr_pem(alg).as_bytes()).unwrap();
            let issued = ca
                .sign(&csr, &daemon("box-1"), None, CertLifetime::default(), NOW)
                .unwrap();
            let der = parse_cert(&issued.pem);
            let (_, cert) = X509Certificate::from_der(&der).unwrap();
            cert.verify_signature(Some(ca_cert.public_key()))
                .expect("chains to the CA");
            assert_eq!(uri_sans(&der), vec!["urn:micold:daemon:box-1".to_owned()]);
            assert_eq!(issued.daemon_id, daemon("box-1"));
        }
    }

    #[test]
    fn a_tenant_adds_exactly_one_tenant_san() {
        let ca = ca();
        let csr = ValidCsr::parse(csr_pem(&PKCS_ECDSA_P256_SHA256).as_bytes()).unwrap();
        let tenant = TenantId::new(Some("acme"));
        let issued = ca
            .sign(
                &csr,
                &daemon("box"),
                Some(&tenant),
                CertLifetime::default(),
                NOW,
            )
            .unwrap();
        assert_eq!(
            uri_sans(&parse_cert(&issued.pem)),
            vec![
                "urn:micold:daemon:box".to_owned(),
                "urn:micold:tenant:acme".to_owned()
            ]
        );
    }

    #[test]
    fn serials_are_unique_128_bit_and_match_the_certificate() {
        let ca = ca();
        let csr = ValidCsr::parse(csr_pem(&PKCS_ECDSA_P256_SHA256).as_bytes()).unwrap();
        let sign = || {
            ca.sign(&csr, &daemon("box"), None, CertLifetime::default(), NOW)
                .unwrap()
        };
        let (a, b) = (sign(), sign());
        assert_ne!(a.serial, b.serial);
        assert_eq!(a.serial.as_str().len(), 32, "{}", a.serial.as_str());
        let der = parse_cert(&a.pem);
        let (_, cert) = X509Certificate::from_der(&der).unwrap();
        assert_eq!(
            cert.tbs_certificate.serial.to_str_radix(16),
            a.serial.as_str()
        );
    }

    #[test]
    fn a_rsa_csr_is_refused_as_an_unsupported_key() {
        // A fixed RSA-2048 request (`openssl req -new -newkey rsa:2048`): `ring` cannot make one.
        let pem = include_str!("../../tests/fixtures/rsa2048.csr.pem");
        assert_eq!(
            ValidCsr::parse(pem.as_bytes()).unwrap_err(),
            CaError::UnsupportedKey
        );
    }

    #[test]
    fn a_tampered_csr_is_refused_as_a_bad_signature() {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "tamper-me");
        let mut der = params.serialize_request(&key).unwrap().der().to_vec();
        // Change one letter of the signed subject name: the structure still parses, so only
        // the signature check can refuse it. Tampering the signature bytes instead could
        // break its DER encoding and flake as MalformedCsr.
        let at = der.windows(9).position(|w| w == b"tamper-me").unwrap();
        der[at] = b'T';
        assert_eq!(ValidCsr::parse(&der).unwrap_err(), CaError::BadCsrSignature);
    }

    #[test]
    fn a_der_csr_ending_in_a_whitespace_byte_is_not_trimmed() {
        // A DER CSR ends in signature bytes, which can be 0x20, 0x0a and so on.
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let params = CertificateParams::new(Vec::<String>::new()).unwrap();
        let der = (0..2000)
            .map(|_| params.serialize_request(&key).unwrap().der().to_vec())
            .find(|der| der.last().is_some_and(u8::is_ascii_whitespace))
            .expect("a signature ending in a whitespace byte within 2000 tries");
        assert!(ValidCsr::parse(&der).is_ok());
    }

    #[test]
    fn garbage_and_empty_input_are_malformed() {
        for bad in [
            &b""[..],
            b"hello",
            b"-----BEGIN CERTIFICATE REQUEST-----\nAAAA\n-----END CERTIFICATE REQUEST-----\n",
            &[0x30, 0x03, 0x01, 0x01, 0x00],
        ] {
            assert_eq!(
                ValidCsr::parse(bad).unwrap_err(),
                CaError::MalformedCsr,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn validity_starts_a_minute_before_now_and_lasts_the_lifetime() {
        let ca = ca();
        let csr = ValidCsr::parse(csr_pem(&PKCS_ECDSA_P256_SHA256).as_bytes()).unwrap();
        let life = CertLifetime::new(Duration::from_secs(2 * 3600)).unwrap();
        let issued = ca.sign(&csr, &daemon("box"), None, life, NOW).unwrap();
        assert_eq!(issued.not_before, NOW - 60);
        assert_eq!(issued.not_after, NOW + 7200);
        let der = parse_cert(&issued.pem);
        let (_, cert) = X509Certificate::from_der(&der).unwrap();
        assert_eq!(cert.validity().not_before.timestamp() as u64, NOW - 60);
        assert_eq!(cert.validity().not_after.timestamp() as u64, NOW + 7200);
    }

    #[test]
    fn a_lifetime_outside_one_hour_to_seven_days_is_refused() {
        for secs in [0, 3599, 7 * 24 * 3600 + 1] {
            assert_eq!(
                CertLifetime::new(Duration::from_secs(secs)).unwrap_err(),
                CaError::LifetimeOutOfRange
            );
        }
        assert!(CertLifetime::new(Duration::from_secs(3600)).is_ok());
        assert!(CertLifetime::new(Duration::from_secs(7 * 24 * 3600)).is_ok());
        assert_eq!(CertLifetime::default().as_secs(), 24 * 3600);
    }

    #[test]
    fn a_csr_naming_a_daemon_exposes_it_for_the_id_check() {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.distinguished_name = DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, "named-box");
        let pem = params.serialize_request(&key).unwrap().pem().unwrap();
        let csr = ValidCsr::parse(pem.as_bytes()).unwrap();
        assert_eq!(csr.subject_daemon(), Some(&daemon("named-box")));
        assert_eq!(csr.kind(), KeyKind::P256);
    }

    #[test]
    fn a_stored_ca_loads_with_the_same_fingerprint_and_still_signs() {
        let (ca, key) = BuiltinCa::generate(NOW).unwrap();
        let loaded = BuiltinCa::load(ca.ca_certificate(), &BuiltinCa::key_pem(&key)).unwrap();
        assert_eq!(loaded.fingerprint(), ca.fingerprint());
        assert_eq!(ca.fingerprint().len(), 64);
        let csr = ValidCsr::parse(csr_pem(&PKCS_ECDSA_P256_SHA256).as_bytes()).unwrap();
        let issued = loaded
            .sign(&csr, &daemon("box"), None, CertLifetime::default(), NOW)
            .unwrap();
        let ca_der = parse_cert(ca.ca_certificate());
        let (_, ca_cert) = X509Certificate::from_der(&ca_der).unwrap();
        let der = parse_cert(&issued.pem);
        let (_, cert) = X509Certificate::from_der(&der).unwrap();
        cert.verify_signature(Some(ca_cert.public_key())).unwrap();
    }

    #[test]
    fn the_ca_key_debug_is_redacted() {
        let (_, key) = BuiltinCa::generate(NOW).unwrap();
        assert_eq!(format!("{key:?}"), "CaKey(<redacted>)");
    }

    #[test]
    fn a_fake_ca_swapped_in_behind_the_trait_issues_the_same_profile_with_its_own_serials() {
        let builtin: Box<dyn CertificateAuthority> = Box::new(ca());
        let fake: Box<dyn CertificateAuthority> = Box::new(FakeCa::new());
        let csr = ValidCsr::parse(csr_pem(&PKCS_ECDSA_P256_SHA256).as_bytes()).unwrap();
        for authority in [&builtin, &fake] {
            let issued = authority
                .sign(&csr, &daemon("box"), None, CertLifetime::default(), NOW)
                .unwrap();
            assert_eq!(
                uri_sans(&parse_cert(&issued.pem)),
                vec!["urn:micold:daemon:box"]
            );
            assert_eq!(issued.not_after - issued.not_before, 24 * 3600 + 60);
        }
        let first = fake
            .sign(&csr, &daemon("box"), None, CertLifetime::default(), NOW)
            .unwrap();
        assert_eq!(first.serial.as_str(), "2");
    }

    #[test]
    fn a_server_certificate_names_its_host_and_chains_to_the_ca() {
        let ca = ca();
        let (cert_pem, key_pem) = ca
            .issue_server("orch.example", CertLifetime::default(), NOW)
            .unwrap();
        assert!(key_pem.contains("PRIVATE KEY"));
        let der = parse_cert(&cert_pem);
        let (_, cert) = X509Certificate::from_der(&der).unwrap();
        let sans = cert.subject_alternative_name().unwrap().unwrap();
        assert!(format!("{:?}", sans.value.general_names).contains("orch.example"));
        let ca_der = parse_cert(ca.ca_certificate());
        let (_, ca_cert) = X509Certificate::from_der(&ca_der).unwrap();
        cert.verify_signature(Some(ca_cert.public_key())).unwrap();
    }
}
