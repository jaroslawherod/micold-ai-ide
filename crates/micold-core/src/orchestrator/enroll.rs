//! Enrollment tokens and the one-time redeem that issues a certificate (#1729, FR-005..FR-009).
//!
//! [`EnrollmentService`] is the core of enrollment: an Owner [`create`](EnrollmentService::create)s
//! a one-time token, a daemon [`enroll`](EnrollmentService::enroll)s with it and a CSR, and the
//! service signs the CSR through the [`CertificateAuthority`] and spends the token in one atomic
//! store step. No socket and no clock here: every time is passed in, so the rules are tested
//! exactly. The secret token is returned once, by `create`; the store keeps its SHA-256 only and
//! no audit row, error or `Debug` output carries it (FR-005, SC-005).

use std::fmt;
use std::sync::Arc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;

use super::audit::{AuditStore, NewAuditEntry};
use super::auth::{
    AuthStore, EnrollmentRow, RedeemError, RedeemRefusal, Redemption, TokenHash, UserId,
};
use super::ca::{CaError, CertLifetime, CertificateAuthority, ValidCsr};
use super::record::TenantId;
use super::store::StoreError;
use crate::protocol::routing::WireDaemonId;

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
        }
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
}
