//! Enrollment tokens and the one-time redeem that issues a certificate (#1729, FR-005..FR-009).
//!
//! [`EnrollmentService`] is the core of enrollment: an Owner [`create`](EnrollmentService::create)s
//! a one-time token, a daemon [`enroll`](EnrollmentService::enroll)s with it and a CSR, and the
//! service signs the CSR through the [`CertificateAuthority`] and spends the token in one atomic
//! store step. No socket and no clock here: every time is passed in, so the rules are tested
//! exactly. The secret token is returned once, by `create`; the store keeps its SHA-256 only and
//! no audit row, error or `Debug` output carries it (FR-005, SC-005).

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use x509_parser::certificate::X509Certificate;
use x509_parser::extensions::GeneralName;
use x509_parser::prelude::FromDer;

use super::audit::{AuditStore, NewAuditEntry};
use super::auth::{
    AuthStore, EnrollmentRow, RedeemError, RedeemRefusal, Redemption, RenewedFrom, TokenHash,
    UserId,
};
use super::auth::{CertSerial, EnrolledDaemon};
use super::ca::{
    key_kind, serial_hex, CaError, CertLifetime, CertificateAuthority, KeyKind, ValidCsr,
    BACKDATE_SECS, DAEMON_URN_PREFIX, TENANT_URN_PREFIX,
};
use super::revocation::{RevocationSource, RevocationWatch, Revoked};
use crate::fleet::record::TenantId;
use crate::fleet::store::StoreError;
use crate::platform::protocol::routing::WireDaemonId;

/// What every enrollment token starts with, so secret scanners can find a leaked one (R9).
pub const TOKEN_PREFIX: &str = "mce_";
/// The shortest token lifetime an Owner may ask for, in seconds (5 minutes).
pub const MIN_TOKEN_TTL: u64 = 300;
/// The longest token lifetime, in seconds (24 hours).
pub const MAX_TOKEN_TTL: u64 = 86_400;
/// The token lifetime when none is asked for, in seconds (1 hour).
pub const DEFAULT_TOKEN_TTL: u64 = 3_600;
/// The longest label, in characters.
pub const MAX_LABEL_CHARS: usize = 80;

/// Audit actions of enrollment.
pub mod action {
    /// A token was created.
    pub const TOKEN_CREATED: &str = "enrollment.created";
    /// A pending token was revoked.
    pub const TOKEN_REVOKED: &str = "enrollment.revoked";
    /// A daemon enrolled.
    pub const DAEMON_ENROLLED: &str = "daemon.enrolled";
    /// A daemon renewed its certificate over its link.
    pub const DAEMON_RENEWED: &str = "daemon.renewed";
    /// A provisioned daemon came back after its certificate expired (#3064).
    pub const DAEMON_REENROLLED: &str = "daemon.reenrolled";
    /// An Owner revoked a daemon.
    pub const DAEMON_REVOKED: &str = "daemon.revoked";
    /// A linked daemon announced an id other than its certificate's (FR-016).
    pub const IDENTITY_MISMATCH: &str = "link.identity_mismatch";
    /// The actor of rows the service writes on a daemon's behalf.
    pub const SYSTEM_ACTOR: &str = "enrollment";
}

/// Why an enrollment was refused: one reason per request, never echoing the token (FR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnrollRefusal {
    /// The token is not one this orchestrator issued.
    UnknownToken,
    /// The token was redeemed already.
    TokenSpent,
    /// The token's lifetime ended.
    TokenExpired,
    /// The token was revoked.
    TokenRevoked,
    /// The CSR is empty or not a certification request.
    MalformedCsr,
    /// The CSR's own signature does not verify.
    BadCsrSignature,
    /// The CSR's key is weak or of a kind the CA does not accept.
    UnsupportedKey,
    /// The token binds a daemon id and the CSR names another.
    IdMismatch,
    /// The presented certificate is expired or not valid yet.
    CertExpired,
    /// The daemon, or the presented certificate, is revoked.
    Revoked,
    /// The certificate does not name exactly one daemon, or names another tenant.
    BadIdentity,
    /// The certificate does not parse or does not chain to this orchestrator's CA.
    BadChain,
    /// The proof of key possession is wrong, replayed or too old (R12).
    BadProof,
    /// The certificate names a daemon that never enrolled.
    UnknownDaemon,
    /// The link's certificate is not halfway through its lifetime: too early to renew again.
    NotDue,
    /// A return after an expiry (#3064) with a certificate still in force: it links with that one.
    NotExpired,
    /// A return after an expiry (#3064) with a certificate that is not the daemon's last: a copy.
    Superseded,
    /// A return after an expiry (#3064) signed too long ago, or sent before: a captured request.
    Stale,
    /// A return after an expiry (#3064) of a daemon this orchestrator did not provision, or that is
    /// asked to stop: it enrolls again with a token.
    NotProvisioned,
}

impl EnrollRefusal {
    /// The name the HTTP endpoint and audit rows use.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownToken => "unknown_token",
            Self::TokenSpent => "token_spent",
            Self::TokenExpired => "token_expired",
            Self::TokenRevoked => "token_revoked",
            Self::MalformedCsr => "malformed_csr",
            Self::BadCsrSignature => "bad_csr_signature",
            Self::UnsupportedKey => "unsupported_key",
            Self::IdMismatch => "id_mismatch",
            Self::CertExpired => "cert_expired",
            Self::Revoked => "revoked",
            Self::BadIdentity => "bad_identity",
            Self::BadChain => "bad_chain",
            Self::BadProof => "bad_proof",
            Self::UnknownDaemon => "unknown_daemon",
            Self::NotDue => "not_due",
            Self::NotExpired => "not_expired",
            Self::Superseded => "superseded",
            Self::Stale => "stale_request",
            Self::NotProvisioned => "not_provisioned",
        }
    }
}

impl fmt::Display for EnrollRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<CaError> for EnrollRefusal {
    fn from(error: CaError) -> Self {
        match error {
            CaError::BadCsrSignature => Self::BadCsrSignature,
            CaError::UnsupportedKey => Self::UnsupportedKey,
            _ => Self::MalformedCsr,
        }
    }
}

/// Why an enrollment did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnrollError {
    /// A refusal the daemon is told.
    Refused(EnrollRefusal),
    /// The store or the CA failed; the text names no token and no key.
    Failed(String),
}

impl fmt::Display for EnrollError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Failed(reason) => write!(f, "enrollment failed: {reason}"),
        }
    }
}

impl std::error::Error for EnrollError {}

impl From<StoreError> for EnrollError {
    fn from(error: StoreError) -> Self {
        Self::Failed(error.to_string())
    }
}

/// Why a token was not created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateRefusal {
    /// The lifetime is outside 5 minutes to 24 hours.
    TtlOutOfRange,
    /// The label is longer than [`MAX_LABEL_CHARS`] or has a control character.
    BadLabel,
    /// The bound daemon id is already enrolled.
    DaemonEnrolled,
    /// The store failed.
    Failed(String),
}

impl From<StoreError> for CreateRefusal {
    fn from(error: StoreError) -> Self {
        Self::Failed(error.to_string())
    }
}

/// What an Owner asks of [`EnrollmentService::create`].
#[derive(Debug, Clone, Default)]
pub struct CreateToken {
    /// Seconds the token stays valid; [`DEFAULT_TOKEN_TTL`] when none.
    pub ttl_secs: Option<u64>,
    /// A note shown beside the token.
    pub label: Option<String>,
    /// The daemon id the token is for.
    pub bound_daemon_id: Option<WireDaemonId>,
}

/// A created token. The only value that ever holds the secret.
pub struct CreatedToken {
    /// The public id.
    pub token_id: String,
    /// The secret, `mce_…`: shown once.
    pub token: String,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
}

impl fmt::Debug for CreatedToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreatedToken")
            .field("token_id", &self.token_id)
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// What a daemon gets back from [`EnrollmentService::enroll`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enrolled {
    /// The id the orchestrator assigned (or the token bound).
    pub daemon_id: WireDaemonId,
    /// Its certificate, PEM.
    pub certificate_pem: String,
    /// Unix seconds.
    pub not_before: u64,
    /// Unix seconds.
    pub not_after: u64,
}

/// Issues enrollment tokens and enrolls daemons with them, within one tenant.
pub struct EnrollmentService {
    tenant: TenantId,
    store: Arc<dyn AuthStore>,
    audit: Arc<dyn AuditStore>,
    ca: Arc<dyn CertificateAuthority>,
    lifetime: CertLifetime,
    nonces: Mutex<HashMap<[u8; NONCE_LEN], u64>>,
    /// The CSRs of the returns taken (#3064), by the last second their signature is fresh.
    returns: Mutex<HashMap<String, u64>>,
    watch: RevocationWatch,
    endpoints: Option<Endpoints>,
}

/// The URLs a new daemon uses to reach this orchestrator, as an Owner's create reply names them
/// (#1729 FR-019): set once from the configuration the listener was started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// The orchestrator's public base URL (`--public-url`), for pairing links.
    pub url: String,
    /// The full enrollment URL, `https://<host>[:<port>]/v1/enroll`.
    pub enroll_url: String,
}

/// Why a pending token was not revoked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevokeTokenRefusal {
    /// No such token.
    Unknown,
    /// The token was redeemed, revoked or has expired: only a pending one is revoked.
    NotPending,
    /// The store failed.
    Failed(String),
}

impl RevokeTokenRefusal {
    /// The refusal for a store failure while revoking a token read as pending: a store refusal
    /// means it was redeemed in between (the conditional update lost the race), so it is no
    /// longer pending; any other failure is the store's.
    fn from_revoke(error: StoreError) -> Self {
        match error {
            StoreError::Refused { .. } => Self::NotPending,
            other => Self::Failed(other.to_string()),
        }
    }
}

impl From<StoreError> for RevokeTokenRefusal {
    fn from(error: StoreError) -> Self {
        Self::Failed(error.to_string())
    }
}

/// Where an enrolled daemon's certificate stands at a moment (FR-022). `renewing` is a UI hint
/// derived from the expiry window, never a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertState {
    /// Not revoked and not past its expiry.
    Valid,
    /// Past its expiry and not renewed.
    Expired,
    /// Revoked for good.
    Revoked,
}

impl CertState {
    /// The name the API uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
        }
    }
}

impl EnrollmentService {
    /// A service over `store` and `audit`, signing with `ca` for `lifetime`.
    pub fn new(
        tenant: TenantId,
        store: Arc<dyn AuthStore>,
        audit: Arc<dyn AuditStore>,
        ca: Arc<dyn CertificateAuthority>,
        lifetime: CertLifetime,
    ) -> Self {
        Self {
            tenant,
            store,
            audit,
            ca,
            lifetime,
            nonces: Mutex::default(),
            returns: Mutex::default(),
            watch: RevocationWatch::default(),
            endpoints: None,
        }
    }

    /// This service, naming `endpoints` in what an Owner is shown for a new token.
    #[must_use]
    pub fn with_endpoints(mut self, endpoints: Endpoints) -> Self {
        self.endpoints = Some(endpoints);
        self
    }

    /// The URLs a daemon enrolls through, when the listener's configuration named them.
    pub fn endpoints(&self) -> Option<&Endpoints> {
        self.endpoints.as_ref()
    }

    /// The CA this service signs with.
    pub fn ca(&self) -> &dyn CertificateAuthority {
        self.ca.as_ref()
    }

    /// Create a one-time token for `owner` at `now`.
    pub fn create(
        &self,
        owner: &UserId,
        request: &CreateToken,
        now: u64,
    ) -> Result<CreatedToken, CreateRefusal> {
        let ttl = request.ttl_secs.unwrap_or(DEFAULT_TOKEN_TTL);
        if !(MIN_TOKEN_TTL..=MAX_TOKEN_TTL).contains(&ttl) {
            return Err(CreateRefusal::TtlOutOfRange);
        }
        let label = request
            .label
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty());
        if label
            .is_some_and(|l| l.chars().count() > MAX_LABEL_CHARS || l.chars().any(char::is_control))
        {
            return Err(CreateRefusal::BadLabel);
        }
        if let Some(bound) = &request.bound_daemon_id {
            if self.store.enrolled_daemon(bound)?.is_some() {
                return Err(CreateRefusal::DaemonEnrolled);
            }
        }
        let token = new_token().map_err(CreateRefusal::Failed)?;
        let token_id = random_hex(8).map_err(CreateRefusal::Failed)?;
        let expires_at = now + ttl;
        self.store.create_enrollment(&super::auth::NewEnrollment {
            token_hash: TokenHash::hash_of(&token),
            token_id: token_id.clone(),
            label: label.map(str::to_owned),
            bound_daemon_id: request.bound_daemon_id.clone(),
            created_by: Some(owner.clone()),
            created_at: now,
            expires_at,
        })?;
        self.audit_row(now, owner.as_str(), action::TOKEN_CREATED, &token_id, "")?;
        Ok(CreatedToken {
            token_id,
            token,
            expires_at,
        })
    }

    /// Every token, newest first, with its state computed by [`EnrollmentRow::state`].
    pub fn list(&self) -> Result<Vec<EnrollmentRow>, StoreError> {
        self.store.enrollments()
    }

    /// Revoke the pending token `token_id`.
    pub fn revoke_token(&self, actor: &UserId, token_id: &str, now: u64) -> Result<(), StoreError> {
        self.store.revoke_enrollment(token_id, now)?;
        self.audit_row(now, actor.as_str(), action::TOKEN_REVOKED, token_id, "")
    }

    /// Revoke `token_id` only while it is pending: a redeemed, revoked or expired token is
    /// refused [`RevokeTokenRefusal::NotPending`] and nothing is written (FR-019).
    pub fn revoke_pending_token(
        &self,
        actor: &UserId,
        token_id: &str,
        now: u64,
    ) -> Result<(), RevokeTokenRefusal> {
        let row = self
            .store
            .enrollments()?
            .into_iter()
            .find(|row| row.token_id == token_id)
            .ok_or(RevokeTokenRefusal::Unknown)?;
        if row.state(now) != super::auth::EnrollmentState::Pending {
            return Err(RevokeTokenRefusal::NotPending);
        }
        self.revoke_token(actor, token_id, now)
            .map_err(RevokeTokenRefusal::from_revoke)
    }

    /// Every enrolled daemon's certificate state and expiry at `now` (FR-022).
    pub fn cert_states(
        &self,
        now: u64,
    ) -> Result<HashMap<WireDaemonId, (CertState, u64)>, StoreError> {
        Ok(self
            .store
            .enrolled_daemons()?
            .into_iter()
            .map(|row| {
                let state = if row.revoked_at.is_some() {
                    CertState::Revoked
                } else if now >= row.current_expires_at {
                    CertState::Expired
                } else {
                    CertState::Valid
                };
                (row.daemon_id, (state, row.current_expires_at))
            })
            .collect())
    }

    /// Enroll a daemon: check the token, check the CSR, sign, and spend the token atomically.
    /// A refused CSR leaves the token unspent (FR-006).
    pub fn enroll(&self, token: &str, csr: &[u8], now: u64) -> Result<Enrolled, EnrollError> {
        let hash = TokenHash::hash_of(token);
        let row = self
            .store
            .enrollment_by_hash(&hash)?
            .ok_or(EnrollError::Refused(EnrollRefusal::UnknownToken))?;
        if let Some(refusal) = token_refusal(&row, now) {
            return Err(EnrollError::Refused(refusal));
        }
        let csr = ValidCsr::parse(csr).map_err(|e| EnrollError::Refused(e.into()))?;
        let daemon = match &row.bound_daemon_id {
            Some(bound) => {
                if csr.subject_daemon().is_some_and(|named| named != bound) {
                    return Err(EnrollError::Refused(EnrollRefusal::IdMismatch));
                }
                bound.clone()
            }
            // The orchestrator names the daemon; the CSR's own id is ignored (FR-008).
            None => fresh_daemon_id().map_err(EnrollError::Failed)?,
        };
        let issued = self
            .ca
            .sign(&csr, &daemon, Some(&self.tenant), self.lifetime, now)
            .map_err(|e| match e {
                CaError::Signing | CaError::LifetimeOutOfRange => {
                    EnrollError::Failed(e.to_string())
                }
                other => EnrollError::Refused(other.into()),
            })?;
        // The certificate is signed before the token is spent: when two redeems race, the loser's
        // store step is refused and its signed certificate is dropped here, never returned or
        // recorded, so it cannot be used (a link refuses a daemon the store does not know).
        let redemption = Redemption {
            daemon: daemon.clone(),
            serial: issued.serial.clone(),
            issued_at: issued.not_before,
            expires_at: issued.not_after,
        };
        self.store
            .redeem_enrollment_issuing(&hash, &redemption, now)
            .map_err(|error| match error {
                RedeemError::Refused(refusal) => redeem_refusal(refusal),
                RedeemError::Store(store) => store.into(),
            })?;
        self.audit_row(
            now,
            action::SYSTEM_ACTOR,
            action::DAEMON_ENROLLED,
            daemon.as_str(),
            &format!("token {}", row.token_id),
        )?;
        Ok(Enrolled {
            daemon_id: daemon,
            certificate_pem: issued.pem,
            not_before: issued.not_before,
            not_after: issued.not_after,
        })
    }

    fn audit_row(
        &self,
        at: u64,
        actor: &str,
        action: &str,
        target: &str,
        detail: &str,
    ) -> Result<(), StoreError> {
        self.audit
            .append(&NewAuditEntry::new(at, actor, action, target, detail)?)
            .map(drop)
    }
}

/// How long a link challenge's nonce may be answered, in seconds (R12).
pub const NONCE_TTL_SECS: u64 = 30;
/// The bytes of a link challenge's nonce.
pub const NONCE_LEN: usize = 32;
/// What a link proof signs before the nonce and the orchestrator id (R12).
pub const PROOF_CONTEXT: &[u8] = b"micold-link-v1";

/// The bytes a daemon signs to prove it holds its certificate's key:
/// `"micold-link-v1" || nonce || orchestrator_id` (R12).
pub fn proof_message(nonce: &[u8], orchestrator_id: &str) -> Vec<u8> {
    [PROOF_CONTEXT, nonce, orchestrator_id.as_bytes()].concat()
}

/// Sign [`proof_message`] with the daemon's key `key_pem` (what the daemon sends as `CertProof`).
pub fn sign_proof(key_pem: &str, nonce: &[u8], orchestrator_id: &str) -> Result<Vec<u8>, String> {
    use rcgen::SigningKey as _;
    let key = rcgen::KeyPair::from_pem(key_pem).map_err(|e| e.to_string())?;
    key.sign(&proof_message(nonce, orchestrator_id))
        .map_err(|e| e.to_string())
}

/// What the orchestrator sends a certificate-holding daemon at connect (`CertChallenge`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    /// Single use, answered within [`NONCE_TTL_SECS`].
    pub nonce: [u8; NONCE_LEN],
    /// The orchestrator the proof is bound to: its CA fingerprint.
    pub orchestrator_id: String,
}

/// The identity of a link, from a verified certificate. Only [`EnrollmentService::check_connect`],
/// [`EnrollmentService::check_connect_tls`] and [`EnrollmentService::renew`] build one, so no
/// caller can supply a daemon id or a serial (FR-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkIdentity {
    daemon_id: WireDaemonId,
    serial: CertSerial,
    not_before: u64,
    not_after: u64,
}

impl LinkIdentity {
    /// The daemon the certificate names.
    pub fn daemon_id(&self) -> &WireDaemonId {
        &self.daemon_id
    }

    /// The certificate's serial.
    pub fn serial(&self) -> &CertSerial {
        &self.serial
    }

    /// When the certificate expires, Unix seconds.
    pub fn not_after(&self) -> u64 {
        self.not_after
    }

    /// The earliest a renewal is accepted: halfway through the lifetime (the daemon asks at two
    /// thirds), so a link cannot have certificates issued in a loop.
    pub fn renewable_from(&self) -> u64 {
        let issued = if self.not_after.saturating_sub(self.not_before) > BACKDATE_SECS {
            self.not_before + BACKDATE_SECS
        } else {
            self.not_before
        };
        issued + self.not_after.saturating_sub(issued) / 2
    }
}

/// What the daemon's expired key signs to come back (#3064), before the orchestrator id, the time and
/// the CSR.
pub const READMISSION_CONTEXT: &[u8] = b"micold-reenroll-v1";
/// How far a return's signing time may be from the orchestrator's clock, in seconds. Within it each
/// request is taken once, so a captured one is worth nothing.
pub const READMISSION_FRESH_SECS: u64 = 300;

/// Sign a return at `signed_at` with the expired certificate's key `key_pem`: it binds the new key's
/// `csr_pem` and the orchestrator, so what is caught of it gives a certificate to nobody else.
pub fn sign_readmission(
    key_pem: &str,
    csr_pem: &str,
    orchestrator_id: &str,
    signed_at: u64,
) -> Result<Vec<u8>, String> {
    use rcgen::SigningKey as _;
    let key = rcgen::KeyPair::from_pem(key_pem).map_err(|e| e.to_string())?;
    key.sign(&readmission_message(csr_pem, orchestrator_id, signed_at))
        .map_err(|e| e.to_string())
}

fn readmission_message(csr_pem: &str, orchestrator_id: &str, signed_at: u64) -> Vec<u8> {
    [
        READMISSION_CONTEXT,
        orchestrator_id.as_bytes(),
        &signed_at.to_be_bytes(),
        csr_pem.as_bytes(),
    ]
    .concat()
}

/// What a daemon whose certificate expired sends to come back (#3064).
#[derive(Debug, Clone, Copy)]
pub struct Readmission<'a> {
    /// The expired certificate, PEM.
    pub certificate_pem: &'a str,
    /// The CSR of a fresh key, PEM.
    pub csr_pem: &'a str,
    /// When it was signed, Unix seconds by the daemon's clock.
    pub signed_at: u64,
    /// [`sign_readmission`] of the CSR and that time.
    pub signature: &'a [u8],
}

/// Which certificates a check accepts by their dates.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dates {
    /// In force now: everything but a return.
    InForce,
    /// Expired: a return only (#3064).
    Expired,
}

/// A certificate that passed every check but the proof of possession.
struct Verified {
    identity: LinkIdentity,
    key_kind: KeyKind,
    public_key: Vec<u8>,
}

impl EnrollmentService {
    /// A challenge for a daemon that connects with a certificate; its nonce is spent by the first
    /// [`check_connect`](Self::check_connect) that names it.
    pub fn challenge(&self, now: u64) -> Result<Challenge, String> {
        let mut nonce = [0_u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| "no random bytes".to_owned())?;
        let mut nonces = self.nonces();
        nonces.retain(|_, issued| issued.saturating_add(NONCE_TTL_SECS) >= now);
        nonces.insert(nonce, now);
        Ok(Challenge {
            nonce,
            orchestrator_id: self.ca.fingerprint().to_owned(),
        })
    }

    /// Check a certificate presented on a link without TLS (R12): the nonce is one this service
    /// issued, unspent and at most 30 s old; the certificate passes
    /// [`check_connect_tls`](Self::check_connect_tls)'s checks; and `signature` signs
    /// [`proof_message`] with the certificate's key.
    pub fn check_connect(
        &self,
        cert: &[u8],
        nonce: &[u8],
        signature: &[u8],
        now: u64,
    ) -> Result<LinkIdentity, EnrollRefusal> {
        let issued = <[u8; NONCE_LEN]>::try_from(nonce)
            .ok()
            .and_then(|nonce| self.nonces().remove(&nonce))
            .ok_or(EnrollRefusal::BadProof)?;
        if issued.saturating_add(NONCE_TTL_SECS) < now {
            return Err(EnrollRefusal::BadProof);
        }
        let verified = self.verify_certificate(cert, Dates::InForce, now)?;
        let message = proof_message(nonce, self.ca.fingerprint());
        if !verify_signature(verified.key_kind, &verified.public_key, &message, signature) {
            return Err(EnrollRefusal::BadProof);
        }
        // Not known to be shown, its previous certificate may still come back and its unlinked
        // daemon is not given up (#3064): no reason to refuse the link.
        let LinkIdentity {
            daemon_id, serial, ..
        } = &verified.identity;
        let _ = self.store.record_shown(daemon_id, serial);
        Ok(verified.identity)
    }

    /// Check a certificate the TLS handshake already verified possession of (#1730's mTLS link):
    /// it chains to the CA, is valid at `now`, names exactly one daemon and no other tenant, and
    /// neither it nor its daemon is revoked.
    pub fn check_connect_tls(&self, cert: &[u8], now: u64) -> Result<LinkIdentity, EnrollRefusal> {
        self.verify_certificate(cert, Dates::InForce, now)
            .map(|v| v.identity)
    }

    /// The one way back in for a daemon whose certificate expired (#3064): a new certificate, for a
    /// fresh key and the same id. The link never accepts the expired one. Refused unless the
    /// certificate is of this CA and tenant and expired, neither it nor its daemon is revoked, the
    /// request is signed with its key, just now and not sent before, `provisioned` says that this
    /// orchestrator made the daemon and wants it to run, and the certificate is the daemon's newest, or
    /// the one it asked for the newest with while no link has shown that: the reply may have been lost.
    /// A copy of any older one gets nothing. Each return is in the audit log.
    pub fn readmit(
        &self,
        request: Readmission<'_>,
        provisioned: impl FnOnce(&WireDaemonId) -> bool,
        now: u64,
    ) -> Result<Enrolled, EnrollError> {
        let refused = |refusal| Err(EnrollError::Refused(refusal));
        let Verified {
            identity: LinkIdentity {
                daemon_id, serial, ..
            },
            key_kind,
            public_key,
        } = self
            .verify_certificate(request.certificate_pem.as_bytes(), Dates::Expired, now)
            .map_err(EnrollError::Refused)?;
        let message =
            readmission_message(request.csr_pem, self.ca.fingerprint(), request.signed_at);
        if !verify_signature(key_kind, &public_key, &message, request.signature) {
            return refused(EnrollRefusal::BadProof);
        }
        if !self.first_sent(&request, now) {
            return refused(EnrollRefusal::Stale);
        }
        if !provisioned(&daemon_id) {
            return refused(EnrollRefusal::NotProvisioned);
        }
        let Some(row) = self.enrolled(&daemon_id)? else {
            return refused(EnrollRefusal::UnknownDaemon);
        };
        if serial != row.current_serial && Some(&serial) != row.previous_serial.as_ref() {
            return refused(EnrollRefusal::Superseded);
        }
        let csr = ValidCsr::parse(request.csr_pem.as_bytes())
            .map_err(|e| EnrollError::Refused(e.into()))?;
        let issued = self
            .ca
            .sign(&csr, &daemon_id, Some(&self.tenant), self.lifetime, now)
            .map_err(|e| EnrollError::Failed(e.to_string()))?;
        self.store
            .record_renewal(
                &daemon_id,
                RenewedFrom::Expired(&serial),
                &issued.serial,
                issued.not_before,
                issued.not_after,
            )
            .map_err(|error| match error {
                // Revoked, or let back in by another request, since it was looked up.
                StoreError::Refused { .. } => EnrollError::Refused(EnrollRefusal::Superseded),
                other => other.into(),
            })?;
        let detail = format!(
            "certificate {} expired, serial {}",
            serial.as_str(),
            issued.serial.as_str()
        );
        self.audit_row(
            now,
            action::SYSTEM_ACTOR,
            action::DAEMON_REENROLLED,
            daemon_id.as_str(),
            &detail,
        )?;
        Ok(Enrolled {
            daemon_id,
            certificate_pem: issued.pem,
            not_before: issued.not_before,
            not_after: issued.not_after,
        })
    }

    /// Whether `daemon` enrolled, is not revoked and has, for all this orchestrator knows, only an
    /// expired certificate at `now`: its newest is expired, or was given for an expired one and no link
    /// has shown it yet. It cannot link until it is let back in (#3064).
    pub fn is_expired(&self, daemon: &WireDaemonId, now: u64) -> Result<bool, StoreError> {
        Ok(self.enrolled(daemon)?.is_some_and(|row| {
            row.revoked_at.is_none() && (now > row.current_expires_at || row.returned_at.is_some())
        }))
    }

    /// Whether `daemon` certainly never enrolled: nothing that is on its volume was ever linked
    /// (#2968). A revoked one did enroll.
    pub fn never_enrolled(&self, daemon: &WireDaemonId) -> Result<bool, StoreError> {
        Ok(self.enrolled(daemon)?.is_none())
    }

    /// Whether `daemon` enrolled and was revoked since: it cannot link again (#2968).
    pub fn was_revoked(&self, daemon: &WireDaemonId) -> Result<bool, StoreError> {
        let row = self.enrolled(daemon)?;
        Ok(row.is_some_and(|row| row.revoked_at.is_some()))
    }

    /// Whether a correctly signed return is fresh at `now` and was not sent before; it is noted.
    fn first_sent(&self, request: &Readmission<'_>, now: u64) -> bool {
        if request.signed_at.abs_diff(now) > READMISSION_FRESH_SECS {
            return false;
        }
        let mut returns = self
            .returns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        returns.retain(|_, fresh_until| *fresh_until >= now);
        let fresh_until = request.signed_at.saturating_add(READMISSION_FRESH_SECS);
        returns
            .insert(request.csr_pem.to_owned(), fresh_until)
            .is_none()
    }

    /// Renew the certificate of the link `identity` names (FR-011): a new serial for the same
    /// daemon, from `csr` (a fresh key or the same one). Returns the new certificate and the
    /// identity the link has from now on.
    pub fn renew(
        &self,
        identity: &LinkIdentity,
        csr: &[u8],
        now: u64,
    ) -> Result<(Enrolled, LinkIdentity), EnrollError> {
        if now > identity.not_after {
            return Err(EnrollError::Refused(EnrollRefusal::CertExpired));
        }
        if self.is_revoked(&identity.daemon_id, identity.serial.as_str()) {
            return Err(EnrollError::Refused(EnrollRefusal::Revoked));
        }
        if now < identity.renewable_from() {
            return Err(EnrollError::Refused(EnrollRefusal::NotDue));
        }
        let csr = ValidCsr::parse(csr).map_err(|e| EnrollError::Refused(e.into()))?;
        let daemon = identity.daemon_id.clone();
        let issued = self
            .ca
            .sign(&csr, &daemon, Some(&self.tenant), self.lifetime, now)
            .map_err(|e| EnrollError::Failed(e.to_string()))?;
        self.store.record_renewal(
            &daemon,
            RenewedFrom::Link(&identity.serial),
            &issued.serial,
            issued.not_before,
            issued.not_after,
        )?;
        self.audit_row(
            now,
            action::SYSTEM_ACTOR,
            action::DAEMON_RENEWED,
            daemon.as_str(),
            &format!("serial {}", issued.serial.as_str()),
        )?;
        let renewed = LinkIdentity {
            daemon_id: daemon.clone(),
            serial: issued.serial,
            not_before: issued.not_before,
            not_after: issued.not_after,
        };
        Ok((
            Enrolled {
                daemon_id: daemon,
                certificate_pem: issued.pem,
                not_before: issued.not_before,
                not_after: issued.not_after,
            },
            renewed,
        ))
    }

    /// Revoke `daemon` for good, with every certificate of it that has not expired, audited with
    /// `reason`, and signal every link of it to close (FR-013, FR-014). The serials revoked;
    /// revoking a revoked daemon changes nothing and writes no audit row.
    pub fn revoke_daemon(
        &self,
        actor: &UserId,
        daemon: &WireDaemonId,
        reason: &str,
        now: u64,
    ) -> Result<Vec<CertSerial>, StoreError> {
        if self
            .store
            .enrolled_daemon(daemon)?
            .is_some_and(|row| row.revoked_at.is_some())
        {
            return Ok(Vec::new());
        }
        let serials = self.store.revoke_daemon(daemon, now, reason)?;
        // Signalled before the audit row, so a failing audit write does not keep a link open.
        self.watch.publish(Revoked {
            daemon_id: daemon.clone(),
            serials: serials.clone(),
        });
        self.audit_row(
            now,
            actor.as_str(),
            action::DAEMON_REVOKED,
            daemon.as_str(),
            reason,
        )?;
        Ok(serials)
    }

    /// [`Self::revoke_daemon`] for a pod that is gone for good: a daemon that never enrolled has
    /// nothing to revoke.
    pub fn revoke_if_enrolled(
        &self,
        actor: &UserId,
        daemon: &WireDaemonId,
        reason: &str,
        now: u64,
    ) -> Result<(), StoreError> {
        if self.enrolled(daemon)?.is_some() {
            self.revoke_daemon(actor, daemon, reason, now)?;
        }
        Ok(())
    }

    /// The disconnect signal of this replica.
    pub fn revocations(&self) -> &RevocationWatch {
        &self.watch
    }

    /// Publish the revocations another replica made since the last poll (the 2 s poll, FR-014).
    pub fn poll_revocations(&self) -> Result<(), StoreError> {
        let rows = self.store.revoked_since(self.watch.since())?;
        self.watch.poll(&rows);
        Ok(())
    }

    /// The enrolled daemon `daemon`: a link announcing it must prove its certificate.
    pub fn enrolled(&self, daemon: &WireDaemonId) -> Result<Option<EnrolledDaemon>, StoreError> {
        self.store.enrolled_daemon(daemon)
    }

    /// Audit a link whose announcement named `announced` while its certificate names another
    /// daemon; the announcement's id is ignored (FR-016).
    pub fn identity_mismatch(
        &self,
        identity: &LinkIdentity,
        announced: &WireDaemonId,
        now: u64,
    ) -> Result<(), StoreError> {
        self.audit_row(
            now,
            action::SYSTEM_ACTOR,
            action::IDENTITY_MISMATCH,
            identity.daemon_id.as_str(),
            &format!("announced {announced}"),
        )
    }

    fn verify_certificate(
        &self,
        cert: &[u8],
        dates: Dates,
        now: u64,
    ) -> Result<Verified, EnrollRefusal> {
        let der = certificate_der(cert).ok_or(EnrollRefusal::BadChain)?;
        let (_, parsed) = X509Certificate::from_der(&der).map_err(|_| EnrollRefusal::BadChain)?;
        let ca_der =
            certificate_der(self.ca.ca_certificate().as_bytes()).ok_or(EnrollRefusal::BadChain)?;
        let (_, ca) = X509Certificate::from_der(&ca_der).map_err(|_| EnrollRefusal::BadChain)?;
        if parsed.issuer() != ca.subject()
            || parsed.verify_signature(Some(ca.public_key())).is_err()
        {
            return Err(EnrollRefusal::BadChain);
        }
        let validity = parsed.validity();
        let now_signed = i64::try_from(now).unwrap_or(i64::MAX);
        let expired = now_signed > validity.not_after.timestamp();
        match dates {
            Dates::InForce if expired || now_signed < validity.not_before.timestamp() => {
                return Err(EnrollRefusal::CertExpired);
            }
            Dates::Expired if !expired => return Err(EnrollRefusal::NotExpired),
            _ => {}
        }
        let daemon_id = self.certificate_daemon(&parsed)?;
        let serial = CertSerial::new(&serial_hex(parsed.raw_serial()))
            .map_err(|_| EnrollRefusal::BadChain)?;
        if self
            .enrolled(&daemon_id)
            .map_err(|_| EnrollRefusal::UnknownDaemon)?
            .is_none()
        {
            return Err(EnrollRefusal::UnknownDaemon);
        }
        if self.is_revoked(&daemon_id, serial.as_str()) {
            return Err(EnrollRefusal::Revoked);
        }
        let spki = parsed.public_key();
        let key_kind = key_kind(&spki.algorithm).map_err(|_| EnrollRefusal::BadIdentity)?;
        Ok(Verified {
            identity: LinkIdentity {
                daemon_id,
                serial,
                not_before: u64::try_from(validity.not_before.timestamp()).unwrap_or(0),
                not_after: u64::try_from(validity.not_after.timestamp()).unwrap_or(0),
            },
            key_kind,
            public_key: spki.subject_public_key.data.to_vec(),
        })
    }

    /// Exactly one daemon URI SAN; a tenant URI SAN, when present, names this tenant.
    fn certificate_daemon(
        &self,
        cert: &X509Certificate<'_>,
    ) -> Result<WireDaemonId, EnrollRefusal> {
        let names = cert
            .subject_alternative_name()
            .map_err(|_| EnrollRefusal::BadIdentity)?
            .map(|san| san.value.general_names.clone())
            .unwrap_or_default();
        let uris = names.iter().filter_map(|name| match name {
            GeneralName::URI(uri) => Some(*uri),
            _ => None,
        });
        let mut daemons = Vec::new();
        for uri in uris {
            if let Some(id) = uri.strip_prefix(DAEMON_URN_PREFIX) {
                daemons.push(id);
            } else if let Some(tenant) = uri.strip_prefix(TENANT_URN_PREFIX) {
                if tenant != self.tenant.as_str() {
                    return Err(EnrollRefusal::BadIdentity);
                }
            }
        }
        match daemons.as_slice() {
            [one] => WireDaemonId::new(*one).map_err(|_| EnrollRefusal::BadIdentity),
            _ => Err(EnrollRefusal::BadIdentity),
        }
    }

    fn nonces(&self) -> std::sync::MutexGuard<'_, HashMap<[u8; NONCE_LEN], u64>> {
        self.nonces
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl RevocationSource for EnrollmentService {
    fn is_revoked(&self, daemon: &WireDaemonId, serial: &str) -> bool {
        let daemon_revoked = match self.store.enrolled_daemon(daemon) {
            Ok(row) => row.is_some_and(|row| row.revoked_at.is_some()),
            Err(_) => return true,
        };
        daemon_revoked
            || CertSerial::new(serial).map_or(true, |serial| {
                self.store.is_revoked(&serial).unwrap_or(true)
            })
    }
}

/// A certificate given as PEM or DER, as DER.
pub fn certificate_der(input: &[u8]) -> Option<Vec<u8>> {
    let text = input.trim_ascii();
    if !text.starts_with(b"-----BEGIN") {
        return (!text.is_empty()).then(|| text.to_vec());
    }
    let (_, pem) = x509_parser::pem::parse_x509_pem(text).ok()?;
    (pem.label == "CERTIFICATE").then_some(pem.contents)
}

/// Whether `signature` signs `message` with the public key `key` of `kind` (ECDSA in ASN.1 DER,
/// as `rcgen` and `ring` sign).
fn verify_signature(kind: KeyKind, key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    use ring::signature::{
        UnparsedPublicKey, VerificationAlgorithm, ECDSA_P256_SHA256_ASN1, ECDSA_P384_SHA384_ASN1,
        ED25519,
    };
    let algorithm: &dyn VerificationAlgorithm = match kind {
        KeyKind::P256 => &ECDSA_P256_SHA256_ASN1,
        KeyKind::P384 => &ECDSA_P384_SHA384_ASN1,
        KeyKind::Ed25519 => &ED25519,
    };
    UnparsedPublicKey::new(algorithm, key)
        .verify(message, signature)
        .is_ok()
}

fn token_refusal(row: &EnrollmentRow, now: u64) -> Option<EnrollRefusal> {
    use super::auth::EnrollmentState::{Expired, Pending, Redeemed, Revoked};
    match row.state(now) {
        Pending => None,
        Redeemed => Some(EnrollRefusal::TokenSpent),
        Revoked => Some(EnrollRefusal::TokenRevoked),
        Expired => Some(EnrollRefusal::TokenExpired),
    }
}

fn redeem_refusal(refusal: RedeemRefusal) -> EnrollError {
    EnrollError::Refused(match refusal {
        RedeemRefusal::Unknown => EnrollRefusal::UnknownToken,
        RedeemRefusal::Spent => EnrollRefusal::TokenSpent,
        RedeemRefusal::Expired => EnrollRefusal::TokenExpired,
        RedeemRefusal::Revoked => EnrollRefusal::TokenRevoked,
        RedeemRefusal::IdMismatch => EnrollRefusal::IdMismatch,
        RedeemRefusal::DaemonExists => {
            return EnrollError::Failed("the generated daemon id exists".to_owned())
        }
    })
}

/// 32 random bytes, base64url, behind [`TOKEN_PREFIX`]: 256 bits (FR-005, R9).
fn new_token() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "no random bytes".to_owned())?;
    Ok(format!("{TOKEN_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes)))
}

fn random_hex(len: usize) -> Result<String, String> {
    let mut bytes = vec![0_u8; len];
    getrandom::fill(&mut bytes).map_err(|_| "no random bytes".to_owned())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn fresh_daemon_id() -> Result<WireDaemonId, String> {
    WireDaemonId::new(format!("d-{}", random_hex(8)?)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::audit::MemoryAuditStore;
    use super::super::auth::{EnrollmentState, MemoryAuthStore};
    use super::super::ca::{BuiltinCa, FakeCa};
    use super::*;
    use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};

    const NOW: u64 = 1_800_000_000;

    struct Rig {
        service: EnrollmentService,
        store: MemoryAuthStore,
        audit: MemoryAuditStore,
        owner: UserId,
    }

    fn rig_with(ca: Arc<dyn CertificateAuthority>) -> Rig {
        let tenant = TenantId::new(None);
        let store = MemoryAuthStore::new(tenant.clone());
        let audit = MemoryAuditStore::new(tenant.clone());
        Rig {
            service: EnrollmentService::new(
                tenant,
                Arc::new(store.clone()),
                Arc::new(audit.clone()),
                ca,
                CertLifetime::default(),
            ),
            store,
            audit,
            owner: UserId::new("owner-1").unwrap(),
        }
    }

    fn rig() -> Rig {
        rig_with(Arc::new(BuiltinCa::generate(NOW).unwrap().0))
    }

    fn csr(named: Option<&str>) -> String {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.distinguished_name = DistinguishedName::new();
        if let Some(name) = named {
            params.distinguished_name.push(DnType::CommonName, name);
        }
        params.serialize_request(&key).unwrap().pem().unwrap()
    }

    fn token(rig: &Rig, request: CreateToken) -> CreatedToken {
        rig.service.create(&rig.owner, &request, NOW).unwrap()
    }

    fn refusal(result: Result<Enrolled, EnrollError>) -> EnrollRefusal {
        match result {
            Err(EnrollError::Refused(refusal)) => refusal,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    /// #2968: what decides whether a daemon's volume may be deleted, and why it does not come back.
    #[test]
    fn a_revoked_daemon_did_enroll_and_one_without_a_row_never_did() {
        let rig = rig();
        let of = |id: &WireDaemonId| {
            let never = rig.service.never_enrolled(id).unwrap();
            (never, rig.service.was_revoked(id).unwrap())
        };
        let id = WireDaemonId::new("d1").unwrap();
        assert_eq!(of(&id), (true, false));
        let bound = CreateToken {
            bound_daemon_id: Some(id.clone()),
            ..CreateToken::default()
        };
        let created = token(&rig, bound);
        rig.service
            .enroll(&created.token, csr(None).as_bytes(), NOW)
            .unwrap();
        assert_eq!(of(&id), (false, false));
        let owner = UserId::new("owner").unwrap();
        rig.service.revoke_daemon(&owner, &id, "x", NOW).unwrap();
        assert_eq!(of(&id), (false, true));
    }

    #[test]
    fn a_token_has_at_least_128_bits_is_prefixed_and_only_its_hash_is_stored() {
        let rig = rig();
        let created = token(&rig, CreateToken::default());
        let secret = created.token.strip_prefix(TOKEN_PREFIX).expect("prefix");
        assert!(URL_SAFE_NO_PAD.decode(secret).unwrap().len() >= 16);
        let row = rig
            .store
            .enrollment_by_hash(&TokenHash::hash_of(&created.token))
            .unwrap()
            .unwrap();
        assert_eq!(row.token_id, created.token_id);
        assert!(!created.token_id.contains(secret));
        assert!(!format!("{created:?}").contains(secret));
        assert!(rig
            .store
            .enrollment_by_hash(&TokenHash::hash_of(secret))
            .unwrap()
            .is_none());
    }

    #[test]
    fn the_lifetime_is_300_to_86400_seconds_and_defaults_to_an_hour() {
        let rig = rig();
        for ttl in [299, 86_401, 0] {
            let request = CreateToken {
                ttl_secs: Some(ttl),
                ..CreateToken::default()
            };
            assert_eq!(
                rig.service.create(&rig.owner, &request, NOW).unwrap_err(),
                CreateRefusal::TtlOutOfRange
            );
        }
        for ttl in [300, 86_400] {
            let request = CreateToken {
                ttl_secs: Some(ttl),
                ..CreateToken::default()
            };
            assert_eq!(
                rig.service
                    .create(&rig.owner, &request, NOW)
                    .unwrap()
                    .expires_at,
                NOW + ttl
            );
        }
        assert_eq!(token(&rig, CreateToken::default()).expires_at, NOW + 3_600);
    }

    #[test]
    fn a_label_is_trimmed_and_bounded_and_a_bound_enrolled_id_is_refused_at_create() {
        let rig = rig();
        let long = CreateToken {
            label: Some("x".repeat(81)),
            ..CreateToken::default()
        };
        assert_eq!(
            rig.service.create(&rig.owner, &long, NOW).unwrap_err(),
            CreateRefusal::BadLabel
        );
        let ok = CreateToken {
            label: Some("  kitchen box ".to_owned()),
            ..CreateToken::default()
        };
        rig.service.create(&rig.owner, &ok, NOW).unwrap();
        assert_eq!(
            rig.service.list().unwrap()[0].label.as_deref(),
            Some("kitchen box")
        );
        let created = token(&rig, CreateToken::default());
        let enrolled = rig
            .service
            .enroll(&created.token, csr(None).as_bytes(), NOW + 1)
            .unwrap();
        let bound = CreateToken {
            bound_daemon_id: Some(enrolled.daemon_id),
            ..CreateToken::default()
        };
        assert_eq!(
            rig.service.create(&rig.owner, &bound, NOW).unwrap_err(),
            CreateRefusal::DaemonEnrolled
        );
    }

    #[test]
    fn enrolling_issues_a_certificate_spends_the_token_and_records_the_daemon() {
        let rig = rig();
        let created = token(&rig, CreateToken::default());
        let enrolled = rig
            .service
            .enroll(&created.token, csr(None).as_bytes(), NOW + 5)
            .unwrap();
        assert!(enrolled.certificate_pem.contains("BEGIN CERTIFICATE"));
        assert_eq!(enrolled.not_before, NOW + 5 - 60);
        let row = rig.service.list().unwrap().remove(0);
        assert_eq!(row.state(NOW + 5), EnrollmentState::Redeemed);
        assert_eq!(row.used_by_daemon.as_ref(), Some(&enrolled.daemon_id));
        let daemon = rig
            .store
            .enrolled_daemon(&enrolled.daemon_id)
            .unwrap()
            .unwrap();
        assert_eq!(daemon.token_id, created.token_id);
        assert_eq!(daemon.current_expires_at, enrolled.not_after);
    }

    #[test]
    fn spent_expired_revoked_and_unknown_tokens_are_refused_distinctly_and_issue_nothing() {
        let rig = rig();
        let spent = token(&rig, CreateToken::default());
        rig.service
            .enroll(&spent.token, csr(None).as_bytes(), NOW + 1)
            .unwrap();
        let revoked = token(&rig, CreateToken::default());
        rig.service
            .revoke_token(&rig.owner, &revoked.token_id, NOW + 2)
            .unwrap();
        let short = rig
            .service
            .create(
                &rig.owner,
                &CreateToken {
                    ttl_secs: Some(300),
                    ..CreateToken::default()
                },
                NOW,
            )
            .unwrap();
        let attempt = |token: &str, at: u64| rig.service.enroll(token, csr(None).as_bytes(), at);
        assert_eq!(
            refusal(attempt(&spent.token, NOW + 3)),
            EnrollRefusal::TokenSpent
        );
        assert_eq!(
            refusal(attempt(&revoked.token, NOW + 3)),
            EnrollRefusal::TokenRevoked
        );
        assert_eq!(
            refusal(attempt(&short.token, NOW + 300)),
            EnrollRefusal::TokenExpired
        );
        assert_eq!(
            refusal(attempt("mce_unknown", NOW)),
            EnrollRefusal::UnknownToken
        );
        assert_eq!(rig.store.enrolled_daemons().unwrap().len(), 1);
    }

    #[test]
    fn a_weak_or_broken_csr_is_refused_and_leaves_the_token_unspent() {
        let rig = rig();
        let created = token(&rig, CreateToken::default());
        let rsa = include_str!("../../tests/fixtures/rsa2048.csr.pem");
        assert_eq!(
            refusal(rig.service.enroll(&created.token, rsa.as_bytes(), NOW)),
            EnrollRefusal::UnsupportedKey
        );
        assert_eq!(
            refusal(rig.service.enroll(&created.token, b"garbage", NOW)),
            EnrollRefusal::MalformedCsr
        );
        let row = rig.service.list().unwrap().remove(0);
        assert_eq!(row.state(NOW), EnrollmentState::Pending);
        rig.service
            .enroll(&created.token, csr(None).as_bytes(), NOW)
            .unwrap();
    }

    #[test]
    fn an_unbound_token_assigns_a_fresh_id_and_ignores_the_csr_name() {
        let rig = rig();
        let (a, b) = (
            token(&rig, CreateToken::default()),
            token(&rig, CreateToken::default()),
        );
        let first = rig
            .service
            .enroll(&a.token, csr(Some("mine")).as_bytes(), NOW)
            .unwrap();
        let second = rig
            .service
            .enroll(&b.token, csr(Some("mine")).as_bytes(), NOW)
            .unwrap();
        assert_ne!(first.daemon_id.as_str(), "mine");
        assert_ne!(first.daemon_id, second.daemon_id);
    }

    #[test]
    fn a_bound_token_gives_its_id_and_refuses_a_csr_naming_another_leaving_it_unspent() {
        let rig = rig();
        let want = WireDaemonId::new("want").unwrap();
        let created = token(
            &rig,
            CreateToken {
                bound_daemon_id: Some(want.clone()),
                ..CreateToken::default()
            },
        );
        assert_eq!(
            refusal(
                rig.service
                    .enroll(&created.token, csr(Some("other")).as_bytes(), NOW)
            ),
            EnrollRefusal::IdMismatch
        );
        assert_eq!(
            rig.service
                .enroll(&created.token, csr(Some("want")).as_bytes(), NOW)
                .unwrap()
                .daemon_id,
            want
        );
    }

    #[test]
    fn audit_rows_name_the_token_id_and_never_the_token() {
        let rig = rig();
        let created = token(&rig, CreateToken::default());
        rig.service
            .enroll(&created.token, csr(None).as_bytes(), NOW)
            .unwrap();
        let other = token(&rig, CreateToken::default());
        rig.service
            .revoke_token(&rig.owner, &other.token_id, NOW)
            .unwrap();
        let rows = rig.audit.recent(10, None).unwrap();
        let actions: Vec<_> = rows.iter().map(|r| r.action.as_str()).collect();
        for expected in [
            action::TOKEN_CREATED,
            action::TOKEN_REVOKED,
            action::DAEMON_ENROLLED,
        ] {
            assert!(actions.contains(&expected), "{actions:?}");
        }
        let dump = format!("{rows:?}");
        assert!(!dump.contains(TOKEN_PREFIX), "{dump}");
        assert!(!dump.contains("PRIVATE KEY"));
        assert!(dump.contains(&created.token_id));
    }

    #[test]
    fn a_fake_ca_behind_the_trait_leaves_the_service_behaviour_unchanged() {
        let rig = rig_with(Arc::new(FakeCa::new()));
        let created = token(&rig, CreateToken::default());
        let enrolled = rig
            .service
            .enroll(&created.token, csr(None).as_bytes(), NOW)
            .unwrap();
        let daemon = rig
            .store
            .enrolled_daemon(&enrolled.daemon_id)
            .unwrap()
            .unwrap();
        assert_eq!(daemon.current_serial.as_str(), "1");
        assert_eq!(
            refusal(
                rig.service
                    .enroll(&created.token, csr(None).as_bytes(), NOW)
            ),
            EnrollRefusal::TokenSpent
        );
    }

    /// #1729 M2: renewal, revocation and identity from the certificate (T020, T024, T028).
    mod link {
        use super::*;
        use rcgen::{Issuer, SanType};

        struct Daemon {
            key: KeyPair,
            cert: String,
            id: WireDaemonId,
        }

        struct Keyed {
            rig: Rig,
            ca_pem: String,
            ca_key_pem: String,
        }

        fn keyed(lifetime: CertLifetime) -> Keyed {
            let (ca, key) = BuiltinCa::generate(NOW).unwrap();
            let ca_pem = ca.ca_certificate().to_owned();
            let ca_key_pem = BuiltinCa::key_pem(&key);
            let mut rig = rig_with(Arc::new(ca));
            rig.service.lifetime = lifetime;
            Keyed {
                rig,
                ca_pem,
                ca_key_pem,
            }
        }

        fn csr_for(key: &KeyPair) -> String {
            let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
            params.distinguished_name = DistinguishedName::new();
            params.serialize_request(key).unwrap().pem().unwrap()
        }

        fn enrolled(rig: &Rig, at: u64) -> Daemon {
            let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
            let created = rig
                .service
                .create(&rig.owner, &CreateToken::default(), at)
                .unwrap();
            let done = rig
                .service
                .enroll(&created.token, csr_for(&key).as_bytes(), at)
                .unwrap();
            Daemon {
                key,
                cert: done.certificate_pem,
                id: done.daemon_id,
            }
        }

        fn link_with(
            rig: &Rig,
            cert: &str,
            key: &KeyPair,
            now: u64,
        ) -> Result<LinkIdentity, EnrollRefusal> {
            let challenge = rig.service.challenge(now).unwrap();
            let signature = sign_proof(
                &key.serialize_pem(),
                &challenge.nonce,
                &challenge.orchestrator_id,
            )
            .unwrap();
            rig.service
                .check_connect(cert.as_bytes(), &challenge.nonce, &signature, now)
        }

        /// A certificate with `sans`, signed by the key `issuer_key_pem` of the CA `issuer_pem`.
        fn custom(
            issuer_pem: &str,
            issuer_key_pem: &str,
            key: &KeyPair,
            sans: &[&str],
            from: u64,
            to: u64,
        ) -> String {
            let issuer =
                Issuer::from_ca_cert_pem(issuer_pem, KeyPair::from_pem(issuer_key_pem).unwrap())
                    .unwrap();
            let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
            for san in sans {
                params
                    .subject_alt_names
                    .push(SanType::URI((*san).to_owned().try_into().unwrap()));
            }
            params.not_before = time::OffsetDateTime::from_unix_timestamp(from as i64).unwrap();
            params.not_after = time::OffsetDateTime::from_unix_timestamp(to as i64).unwrap();
            params.signed_by(key, &issuer).unwrap().pem()
        }

        fn refused<T: fmt::Debug>(result: Result<T, EnrollError>) -> EnrollRefusal {
            match result {
                Err(EnrollError::Refused(refusal)) => refusal,
                other => panic!("expected a refusal, got {other:?}"),
            }
        }

        #[test]
        fn renewal_issues_a_new_serial_for_the_same_daemon_and_records_it() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let identity = link_with(&k.rig, &daemon.cert, &daemon.key, NOW + 5).unwrap();
            assert_eq!(identity.daemon_id(), &daemon.id);
            let fresh = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
            let later = identity.renewable_from();
            assert_eq!(
                refused(
                    k.rig
                        .service
                        .renew(&identity, csr_for(&fresh).as_bytes(), later - 1)
                ),
                EnrollRefusal::NotDue,
                "a renewal before halfway is refused"
            );
            let (renewed, next) = k
                .rig
                .service
                .renew(&identity, csr_for(&fresh).as_bytes(), later)
                .unwrap();
            assert_eq!(renewed.daemon_id, daemon.id);
            assert_eq!(next.daemon_id(), &daemon.id);
            assert_ne!(next.serial(), identity.serial());
            let row = k.rig.store.enrolled_daemon(&daemon.id).unwrap().unwrap();
            assert_eq!(&row.current_serial, next.serial());
            assert_eq!(row.current_expires_at, renewed.not_after);
            // The renewed certificate links, with the fresh key; the same key renews too.
            let linked = link_with(&k.rig, &renewed.certificate_pem, &fresh, later + 1).unwrap();
            assert_eq!(linked, next);
            k.rig
                .service
                .renew(&next, csr_for(&fresh).as_bytes(), next.renewable_from())
                .unwrap();
            let actions: Vec<_> = k.rig.audit.recent(20, None).unwrap();
            assert!(actions.iter().any(|r| r.action == action::DAEMON_RENEWED));
        }

        /// #3064: the daemon `daemon` asks to come back with its key, at `now`.
        fn come_back(
            rig: &Rig,
            daemon: &Daemon,
            signer: &KeyPair,
            provisioned: bool,
            now: u64,
        ) -> Result<(Enrolled, KeyPair), EnrollError> {
            let fresh = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
            let csr = csr_for(&fresh);
            let ca = rig.service.ca().fingerprint();
            let signature = sign_readmission(&signer.serialize_pem(), &csr, ca, now).unwrap();
            let request = Readmission {
                certificate_pem: &daemon.cert,
                csr_pem: &csr,
                signed_at: now,
                signature: &signature,
            };
            rig.service
                .readmit(request, |_| provisioned, now)
                .map(|enrolled| (enrolled, fresh))
        }

        #[test]
        fn a_provisioned_daemon_comes_back_after_its_expiry_with_its_id_and_an_audit_row() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let later = NOW + 30 * 24 * 3600;
            assert!(k.rig.service.is_expired(&daemon.id, later).unwrap());
            let (back, fresh) = come_back(&k.rig, &daemon, &daemon.key, true, later).unwrap();
            assert_eq!(back.daemon_id, daemon.id);
            assert!(
                k.rig.service.is_expired(&daemon.id, later).unwrap(),
                "the reply may be lost: it is not back before a link shows the new certificate"
            );
            link_with(&k.rig, &back.certificate_pem, &fresh, later).unwrap();
            assert!(!k.rig.service.is_expired(&daemon.id, later).unwrap());
            assert_eq!(
                link_with(&k.rig, &daemon.cert, &daemon.key, later).unwrap_err(),
                EnrollRefusal::CertExpired,
                "the expired certificate itself never links"
            );
            let rows: Vec<_> = k.rig.audit.recent(20, None).unwrap();
            let returns: Vec<_> = rows
                .iter()
                .filter(|r| r.action == action::DAEMON_REENROLLED)
                .collect();
            assert_eq!(returns.len(), 1);
            assert_eq!(returns[0].target, daemon.id.as_str());
        }

        #[test]
        fn nobody_else_comes_back_after_an_expiry() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let later = NOW + 2 * 24 * 3600;
            let back = |signer: &KeyPair, provisioned, now| {
                refused(come_back(&k.rig, &daemon, signer, provisioned, now).map(|_| ()))
            };
            assert_eq!(back(&daemon.key, true, NOW + 5), EnrollRefusal::NotExpired);
            assert_eq!(
                back(&daemon.key, false, later),
                EnrollRefusal::NotProvisioned
            );
            let other = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
            assert_eq!(back(&other, true, later), EnrollRefusal::BadProof);
            k.rig
                .service
                .revoke_daemon(&k.rig.owner, &daemon.id, "gone", later)
                .unwrap();
            assert_eq!(back(&daemon.key, true, later), EnrollRefusal::Revoked);
            let rows = k.rig.audit.recent(20, None).unwrap();
            assert!(rows.iter().all(|r| r.action != action::DAEMON_REENROLLED));
        }

        /// Renew `daemon` over its link at `now`; the certificate and key it has then.
        fn renewed(rig: &Rig, daemon: &Daemon, now: u64) -> Daemon {
            let identity = link_with(rig, &daemon.cert, &daemon.key, now).unwrap();
            let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
            let (done, _) = rig
                .service
                .renew(&identity, csr_for(&key).as_bytes(), now)
                .unwrap();
            Daemon {
                key,
                cert: done.certificate_pem,
                id: done.daemon_id,
            }
        }

        const DAY: u64 = 24 * 3600;

        /// A volume snapshot or a backup holds an older key: it never comes back, not even once the
        /// newest certificate has expired too.
        #[test]
        fn a_certificate_superseded_twice_does_not_come_back() {
            let k = keyed(CertLifetime::default());
            let first = enrolled(&k.rig, NOW);
            let second = renewed(&k.rig, &first, NOW + DAY * 3 / 4);
            let third = renewed(&k.rig, &second, NOW + DAY * 3 / 2);
            let later = NOW + 5 * DAY;
            let back = |daemon: &Daemon| {
                come_back(&k.rig, daemon, &daemon.key, true, later).map(|(back, _)| back)
            };
            assert_eq!(refused(back(&first)), EnrollRefusal::Superseded);
            back(&third).unwrap();
            assert_eq!(refused(back(&second)), EnrollRefusal::Superseded);
        }

        /// The reply to a renewal was lost and the daemon was off until its certificate expired.
        #[test]
        fn a_daemon_that_never_got_its_renewed_certificate_comes_back_with_the_one_before() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            renewed(&k.rig, &daemon, NOW + DAY * 3 / 4);
            come_back(&k.rig, &daemon, &daemon.key, true, NOW + DAY + 60).unwrap();
        }

        /// However many replies to a return are lost, also over a restart of the orchestrator, the
        /// daemon still counts as expired and comes back; once a link has shown the new certificate
        /// the expired one is over for good.
        #[test]
        fn a_return_whose_reply_was_lost_is_repeated_until_a_link_shows_the_new_certificate() {
            let mut k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let mut now = NOW + 2 * DAY;
            let mut last = None;
            for _ in 0..3 {
                last = Some(come_back(&k.rig, &daemon, &daemon.key, true, now).unwrap());
                assert!(k.rig.service.is_expired(&daemon.id, now).unwrap());
                k.rig.service.returns = Mutex::default();
                now += 3_600;
            }
            let (back, key) = last.unwrap();
            link_with(&k.rig, &back.certificate_pem, &key, now).unwrap();
            assert!(!k.rig.service.is_expired(&daemon.id, now).unwrap());
            for at in [now, now + 10 * DAY] {
                assert_eq!(
                    refused(come_back(&k.rig, &daemon, &daemon.key, true, at).map(|_| ())),
                    EnrollRefusal::Superseded
                );
            }
        }

        /// A captured request is worth nothing: it is taken once, and only when it was just signed.
        #[test]
        fn a_return_is_taken_once_and_only_freshly_signed() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let signed_at = NOW + 2 * DAY;
            let (service, daemon) = (&k.rig.service, &daemon);
            let send = |now: u64, claimed: u64| {
                let csr = csr_for(&KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap());
                let ca = service.ca().fingerprint();
                let key = daemon.key.serialize_pem();
                let signature = sign_readmission(&key, &csr, ca, signed_at).unwrap();
                move || {
                    let request = Readmission {
                        certificate_pem: &daemon.cert,
                        csr_pem: &csr,
                        signed_at: claimed,
                        signature: &signature,
                    };
                    service.readmit(request, |_| true, now).map(|_| ())
                }
            };
            for now in [
                signed_at - READMISSION_FRESH_SECS - 1,
                signed_at + READMISSION_FRESH_SECS + 1,
            ] {
                assert_eq!(refused(send(now, signed_at)()), EnrollRefusal::Stale);
            }
            let other_time = send(signed_at + 1, signed_at + 1);
            assert_eq!(refused(other_time()), EnrollRefusal::BadProof);
            let captured = send(signed_at + READMISSION_FRESH_SECS, signed_at);
            captured().unwrap();
            assert_eq!(refused(captured()), EnrollRefusal::Stale);
        }

        #[test]
        fn an_expired_certificate_neither_renews_nor_links() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let identity = link_with(&k.rig, &daemon.cert, &daemon.key, NOW).unwrap();
            let after = identity.not_after() + 1;
            assert_eq!(
                refused(k.rig.service.renew(&identity, csr(None).as_bytes(), after)),
                EnrollRefusal::CertExpired
            );
            assert_eq!(
                link_with(&k.rig, &daemon.cert, &daemon.key, after),
                Err(EnrollRefusal::CertExpired)
            );
        }

        #[test]
        fn a_ten_minute_certificate_renews_at_two_thirds_through_many_cycles() {
            let lifetime = CertLifetime::unchecked_for_tests(std::time::Duration::from_secs(600));
            let k = keyed(lifetime);
            let daemon = enrolled(&k.rig, NOW);
            let mut identity = link_with(&k.rig, &daemon.cert, &daemon.key, NOW).unwrap();
            let mut now = NOW;
            for _ in 0..6 {
                // Two thirds of the 600 s lifetime: the old certificate is still valid.
                now += 400;
                let (renewed, next) = k
                    .rig
                    .service
                    .renew(&identity, csr_for(&daemon.key).as_bytes(), now)
                    .unwrap();
                assert_eq!(renewed.not_after, now + 600);
                assert_eq!(
                    link_with(&k.rig, &renewed.certificate_pem, &daemon.key, now).unwrap(),
                    next
                );
                identity = next;
            }
            assert_eq!(identity.daemon_id(), &daemon.id);
        }

        #[test]
        fn revoking_a_daemon_revokes_its_unexpired_serials_audits_and_signals() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let identity = link_with(&k.rig, &daemon.cert, &daemon.key, NOW).unwrap();
            let (_, next) = k
                .rig
                .service
                .renew(
                    &identity,
                    csr_for(&daemon.key).as_bytes(),
                    identity.renewable_from(),
                )
                .unwrap();
            let t = identity.renewable_from();
            let mut signal = k.rig.service.revocations().subscribe();
            let serials = k
                .rig
                .service
                .revoke_daemon(&k.rig.owner, &daemon.id, "laptop lost", t + 2)
                .unwrap();
            assert_eq!(serials.len(), 2);
            let row = k.rig.store.enrolled_daemon(&daemon.id).unwrap().unwrap();
            assert_eq!(row.revoked_at, Some(t + 2));
            let audit = k.rig.audit.recent(20, None).unwrap();
            assert!(audit
                .iter()
                .any(|r| r.action == action::DAEMON_REVOKED && r.detail == "laptop lost"));
            let got = signal.try_recv().unwrap();
            assert_eq!(got.daemon_id, daemon.id);
            assert_eq!(got.serials.len(), 2);
            // Refused at connect and at renew from now on.
            assert_eq!(
                link_with(&k.rig, &daemon.cert, &daemon.key, t + 3),
                Err(EnrollRefusal::Revoked)
            );
            assert_eq!(
                refused(k.rig.service.renew(&next, csr(None).as_bytes(), t + 3)),
                EnrollRefusal::Revoked
            );
            assert!(k.rig.service.is_revoked(&daemon.id, next.serial().as_str()));
            // Enrolling again gives a new id.
            let again = enrolled(&k.rig, t + 4);
            assert_ne!(again.id, daemon.id);
        }

        #[test]
        fn one_revoked_serial_is_refused_while_the_daemons_other_certificate_links() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let identity = link_with(&k.rig, &daemon.cert, &daemon.key, NOW).unwrap();
            let (renewed, next) = k
                .rig
                .service
                .renew(
                    &identity,
                    csr_for(&daemon.key).as_bytes(),
                    identity.renewable_from(),
                )
                .unwrap();
            let t = identity.renewable_from();
            k.rig
                .store
                .revoke_serial(identity.serial(), t + 2, "superseded")
                .unwrap();
            assert!(k
                .rig
                .service
                .is_revoked(&daemon.id, identity.serial().as_str()));
            assert!(!k.rig.service.is_revoked(&daemon.id, next.serial().as_str()));
            assert_eq!(
                link_with(&k.rig, &daemon.cert, &daemon.key, t + 3),
                Err(EnrollRefusal::Revoked)
            );
            assert_eq!(
                link_with(&k.rig, &renewed.certificate_pem, &daemon.key, t + 3).unwrap(),
                next
            );
        }

        #[test]
        fn a_certificate_from_another_ca_does_not_chain() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let (other, other_key) = BuiltinCa::generate(NOW).unwrap();
            let forged = custom(
                other.ca_certificate(),
                &BuiltinCa::key_pem(&other_key),
                &daemon.key,
                &[&format!("{DAEMON_URN_PREFIX}{}", daemon.id)],
                NOW - 60,
                NOW + 3_600,
            );
            assert_eq!(
                link_with(&k.rig, &forged, &daemon.key, NOW),
                Err(EnrollRefusal::BadChain)
            );
            assert_eq!(
                k.rig.service.check_connect_tls(b"not a certificate", NOW),
                Err(EnrollRefusal::BadChain)
            );
        }

        #[test]
        fn exactly_one_daemon_san_and_only_this_tenant_are_accepted() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let own = format!("{DAEMON_URN_PREFIX}{}", daemon.id);
            let tenant_ok = format!("{TENANT_URN_PREFIX}{}", k.rig.service.tenant.as_str());
            let sign = |sans: &[&str]| {
                custom(
                    &k.ca_pem,
                    &k.ca_key_pem,
                    &daemon.key,
                    sans,
                    NOW - 60,
                    NOW + 3_600,
                )
            };
            for sans in [
                vec![],
                vec![own.as_str(), "urn:micold:daemon:d2"],
                vec![own.as_str(), "urn:micold:tenant:other"],
            ] {
                assert_eq!(
                    link_with(&k.rig, &sign(&sans), &daemon.key, NOW),
                    Err(EnrollRefusal::BadIdentity),
                    "{sans:?}"
                );
            }
            let good = sign(&[own.as_str(), tenant_ok.as_str()]);
            assert_eq!(
                link_with(&k.rig, &good, &daemon.key, NOW)
                    .unwrap()
                    .daemon_id(),
                &daemon.id
            );
            let stranger = sign(&["urn:micold:daemon:never-enrolled"]);
            assert_eq!(
                link_with(&k.rig, &stranger, &daemon.key, NOW),
                Err(EnrollRefusal::UnknownDaemon)
            );
            let not_yet = custom(
                &k.ca_pem,
                &k.ca_key_pem,
                &daemon.key,
                &[&own],
                NOW + 100,
                NOW + 200,
            );
            assert_eq!(
                k.rig.service.check_connect_tls(not_yet.as_bytes(), NOW),
                Err(EnrollRefusal::CertExpired)
            );
        }

        #[test]
        fn a_nonce_is_answerable_for_thirty_seconds_and_not_a_second_longer() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let answer = |after: u64| {
                let challenge = k.rig.service.challenge(NOW).unwrap();
                let signature = sign_proof(
                    &daemon.key.serialize_pem(),
                    &challenge.nonce,
                    &challenge.orchestrator_id,
                )
                .unwrap();
                k.rig.service.check_connect(
                    daemon.cert.as_bytes(),
                    &challenge.nonce,
                    &signature,
                    NOW + after,
                )
            };
            assert!(answer(30).is_ok());
            assert_eq!(answer(31), Err(EnrollRefusal::BadProof));
        }

        #[test]
        fn a_store_that_cannot_answer_counts_the_certificate_as_revoked() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let service = &k.rig.service;
            let identity = service
                .check_connect_tls(daemon.cert.as_bytes(), NOW)
                .unwrap();
            let revoked = |service: &EnrollmentService| {
                service.is_revoked(identity.daemon_id(), identity.serial().as_str())
            };
            assert!(!revoked(service));
            // The daemon row reads, the serial lookup fails.
            k.rig.store.fail_serial_lookups(true);
            assert!(revoked(service), "a failed serial lookup must fail closed");
            k.rig.store.fail_serial_lookups(false);
            // Neither reads.
            k.rig.store.fail(true);
            assert!(revoked(service), "a failed daemon lookup must fail closed");
            k.rig.store.fail(false);
            assert!(!revoked(service));
        }

        #[test]
        fn the_proof_must_be_by_the_certificates_key_on_a_fresh_unspent_nonce() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let service = &k.rig.service;
            // Signed by another key.
            let thief = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
            assert_eq!(
                link_with(&k.rig, &daemon.cert, &thief, NOW),
                Err(EnrollRefusal::BadProof)
            );
            // Replayed.
            let challenge = service.challenge(NOW).unwrap();
            let signature = sign_proof(
                &daemon.key.serialize_pem(),
                &challenge.nonce,
                &challenge.orchestrator_id,
            )
            .unwrap();
            let cert = daemon.cert.as_bytes();
            assert!(service
                .check_connect(cert, &challenge.nonce, &signature, NOW)
                .is_ok());
            assert_eq!(
                service.check_connect(cert, &challenge.nonce, &signature, NOW),
                Err(EnrollRefusal::BadProof)
            );
            // Older than 30 s.
            let stale = service.challenge(NOW).unwrap();
            let signature = sign_proof(
                &daemon.key.serialize_pem(),
                &stale.nonce,
                &stale.orchestrator_id,
            )
            .unwrap();
            assert_eq!(
                service.check_connect(cert, &stale.nonce, &signature, NOW + NONCE_TTL_SECS + 1),
                Err(EnrollRefusal::BadProof)
            );
            // A nonce this service never issued.
            assert_eq!(
                service.check_connect(cert, &[7; NONCE_LEN], &signature, NOW),
                Err(EnrollRefusal::BadProof)
            );
        }

        /// #2915: the pod of a start that found no room is gone without its daemon ever enrolling.
        #[test]
        fn a_daemon_that_never_enrolled_has_nothing_to_revoke() {
            let k = keyed(CertLifetime::default());
            let service = &k.rig.service;
            let ghost = WireDaemonId::new("ghost").unwrap();
            let actor = &k.rig.owner;
            assert!(service.revoke_daemon(actor, &ghost, "gone", NOW).is_err());
            service
                .revoke_if_enrolled(actor, &ghost, "gone", NOW)
                .unwrap();
            let daemon = enrolled(&k.rig, NOW);
            service
                .revoke_if_enrolled(actor, &daemon.id, "gone", NOW)
                .unwrap();
            let row = k.rig.store.enrolled_daemon(&daemon.id).unwrap().unwrap();
            assert_eq!(row.revoked_at, Some(NOW));
        }

        #[test]
        fn the_tls_check_and_the_revocation_source_agree() {
            let k = keyed(CertLifetime::default());
            let daemon = enrolled(&k.rig, NOW);
            let identity = k
                .rig
                .service
                .check_connect_tls(daemon.cert.as_bytes(), NOW)
                .unwrap();
            assert_eq!(identity.daemon_id(), &daemon.id);
            let source: &dyn RevocationSource = &k.rig.service;
            assert!(!source.is_revoked(&daemon.id, identity.serial().as_str()));
            assert!(source.is_revoked(&daemon.id, "not hex"));
            k.rig
                .service
                .revoke_daemon(&k.rig.owner, &daemon.id, "gone", NOW)
                .unwrap();
            assert!(source.is_revoked(&daemon.id, identity.serial().as_str()));
            assert_eq!(
                k.rig.service.check_connect_tls(daemon.cert.as_bytes(), NOW),
                Err(EnrollRefusal::Revoked)
            );
        }
    }

    #[test]
    fn a_store_refusal_while_revoking_is_not_pending_other_failures_stay_failures() {
        let refused = StoreError::Refused {
            reason: "the enrollment was already redeemed".to_owned(),
        };
        assert_eq!(
            RevokeTokenRefusal::from_revoke(refused),
            RevokeTokenRefusal::NotPending
        );
        let lost = StoreError::Unavailable {
            target: "db:5432".to_owned(),
            reason: "gone".to_owned(),
        };
        assert!(matches!(
            RevokeTokenRefusal::from_revoke(lost),
            RevokeTokenRefusal::Failed(_)
        ));
    }
}
