//! Who may use the orchestrator, and what it remembers about them (#1948, contracts/store-traits.md):
//! users, identities, invites, the bootstrap code, refresh tokens, certificate serials and
//! revocations, enrollments. The [`AuthStore`] trait is the surface; [`MemoryAuthStore`] is the
//! in-memory implementation the shared suite and the tests use.
//!
//! Every type holds hashes, serials and public fields only (FR-006): there is no field for a raw
//! token or a private key. A [`TokenHash`] is made from a token once, by [`TokenHash::hash_of`].

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sha2::{Digest, Sha256};

use crate::fleet::record::{TenantId, UNOWNED};
use crate::fleet::store::StoreError;
use crate::platform::protocol::routing::WireDaemonId;

fn refused<T>(reason: impl Into<String>) -> Result<T, StoreError> {
    Err(StoreError::Refused {
        reason: reason.into(),
    })
}

/// A user's opaque id: never blank and never the `unowned` sentinel.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UserId(String);

impl UserId {
    /// `text`, trimmed; refused when blank or [`UNOWNED`].
    pub fn new(text: &str) -> Result<Self, StoreError> {
        let text = text.trim();
        if text.is_empty() || text == UNOWNED {
            return refused("a user id is neither blank nor `unowned`");
        }
        Ok(Self(text.to_owned()))
    }

    /// A fresh id: a UUID v4 in text form.
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a user may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Everything, including users.
    Owner,
    /// Daemons and sessions.
    Operator,
    /// Read only.
    Viewer,
}

impl Role {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Operator => "operator",
            Self::Viewer => "viewer",
        }
    }

    /// The role stored as `text`; none for any other text.
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Owner, Self::Operator, Self::Viewer]
            .into_iter()
            .find(|role| role.as_str() == text)
    }
}

/// A sign-in provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Provider {
    /// GitHub.
    GitHub,
    /// Google.
    Google,
}

impl Provider {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::Google => "google",
        }
    }

    /// The provider stored as `text`; none for any other text.
    pub fn parse(text: &str) -> Option<Self> {
        [Self::GitHub, Self::Google]
            .into_iter()
            .find(|provider| provider.as_str() == text)
    }
}

/// The SHA-256 of a token, as 64 lower-case hex characters. The raw token is never stored.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenHash(String);

impl TokenHash {
    /// Exactly 64 lower-case hex characters; refused otherwise.
    pub fn from_hex(text: &str) -> Result<Self, StoreError> {
        let valid = text.len() == 64
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !valid {
            return refused("a token hash is 64 lower-case hex characters");
        }
        Ok(Self(text.to_owned()))
    }

    /// The SHA-256 hex of `token`.
    pub fn hash_of(token: &str) -> Self {
        let digest = Sha256::digest(token.as_bytes());
        Self(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// The hash as hex text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A certificate's serial number: public, lower-case hex.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CertSerial(String);

impl CertSerial {
    /// `text` as lower-case hex; refused when empty or not hex.
    pub fn new(text: &str) -> Result<Self, StoreError> {
        let text = text.trim().to_ascii_lowercase();
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return refused("a certificate serial is non-empty hex");
        }
        Ok(Self(text))
    }

    /// The serial as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A user as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    /// The id.
    pub id: UserId,
    /// The name shown in lists.
    pub display_name: String,
    /// What the user may do.
    pub role: Role,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds of a soft removal; none while the user is active.
    pub removed_at: Option<u64>,
}

/// A user to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUser {
    /// The id.
    pub id: UserId,
    /// The name shown in lists.
    pub display_name: String,
    /// What the user may do.
    pub role: Role,
    /// Unix seconds.
    pub created_at: u64,
}

/// A sign-in identity linked to a user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The provider.
    pub provider: Provider,
    /// The provider's id for the person.
    pub subject: String,
    /// The user it signs in as.
    pub user: UserId,
    /// The email the provider reported.
    pub email: Option<String>,
    /// Whether the provider verified that email.
    pub email_verified: bool,
}

/// An invite as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    /// The id.
    pub id: String,
    /// The hash of the invite token.
    pub token_hash: TokenHash,
    /// The role the invited user gets.
    pub role: Role,
    /// The email it is addressed to.
    pub email: Option<String>,
    /// Who created it.
    pub created_by: UserId,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
    /// Who redeemed it.
    pub redeemed_by: Option<UserId>,
    /// Unix seconds of the redemption.
    pub redeemed_at: Option<u64>,
}

/// An invite to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewInvite {
    /// The id.
    pub id: String,
    /// The hash of the invite token.
    pub token_hash: TokenHash,
    /// The role the invited user gets.
    pub role: Role,
    /// The email it is addressed to.
    pub email: Option<String>,
    /// Who creates it.
    pub created_by: UserId,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
}

/// The one-time code that makes the first owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bootstrap {
    /// The hash of the code.
    pub code_hash: TokenHash,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds of its consumption.
    pub consumed_at: Option<u64>,
}

/// A refresh token as stored (its hash, never the token).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshToken {
    /// The hash of the token.
    pub hash: TokenHash,
    /// Whose it is.
    pub user: UserId,
    /// The chain of rotations it belongs to.
    pub family: String,
    /// Unix seconds.
    pub issued_at: u64,
    /// Unix seconds after which it is dead.
    pub expires_at: u64,
    /// Unix seconds it was revoked.
    pub revoked_at: Option<u64>,
}

/// A revoked certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revocation {
    /// The serial.
    pub serial: CertSerial,
    /// Unix seconds.
    pub revoked_at: u64,
    /// Why.
    pub reason: String,
}

/// A daemon enrollment to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEnrollment {
    /// The hash of the enrollment token.
    pub token_hash: TokenHash,
    /// The public id that names the token in lists, revokes and audit rows (research R9); unique
    /// within the tenant. It reveals nothing of the secret.
    pub token_id: String,
    /// An optional note shown beside the token (FR-008).
    pub label: Option<String>,
    /// The daemon id the token is for, when the Owner fixed one.
    pub bound_daemon_id: Option<WireDaemonId>,
    /// Who created it; none when no user exists yet.
    pub created_by: Option<UserId>,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
}

/// Where an enrollment token stands. Derived from the row, never stored (data-model).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnrollmentState {
    /// Can still be redeemed.
    Pending,
    /// Redeemed by a daemon.
    Redeemed,
    /// Revoked before it was redeemed.
    Revoked,
    /// Past its expiry without being redeemed.
    Expired,
}

impl EnrollmentState {
    /// The name the API uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Redeemed => "redeemed",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
        }
    }
}

/// An enrollment as listed. It carries no secret and not even the token's hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrollmentRow {
    /// The public token id.
    pub token_id: String,
    /// The note, if any.
    pub label: Option<String>,
    /// The daemon id the token is for, if fixed.
    pub bound_daemon_id: Option<WireDaemonId>,
    /// Who created it.
    pub created_by: Option<UserId>,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
    /// The daemon that redeemed it (`used_by_daemon` in the API).
    pub used_by_daemon: Option<WireDaemonId>,
    /// Unix seconds it was redeemed.
    pub redeemed_at: Option<u64>,
    /// Unix seconds it was revoked.
    pub revoked_at: Option<u64>,
}

impl EnrollmentRow {
    /// The state at `now`: revoked, then redeemed, then expired, else pending.
    pub fn state(&self, now: u64) -> EnrollmentState {
        if self.revoked_at.is_some() {
            EnrollmentState::Revoked
        } else if self.redeemed_at.is_some() {
            EnrollmentState::Redeemed
        } else if now >= self.expires_at {
            EnrollmentState::Expired
        } else {
            EnrollmentState::Pending
        }
    }
}

/// What a redeem records: the certificate issued to the daemon the token enrolls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redemption {
    /// The daemon's id.
    pub daemon: WireDaemonId,
    /// The serial of its first certificate.
    pub serial: CertSerial,
    /// Unix seconds the certificate was issued.
    pub issued_at: u64,
    /// Unix seconds the certificate expires.
    pub expires_at: u64,
}

/// Why a redeem was refused. The token stays as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedeemRefusal {
    /// No such token.
    Unknown,
    /// Already redeemed.
    Spent,
    /// Past its expiry.
    Expired,
    /// Revoked.
    Revoked,
    /// The token binds another daemon id.
    IdMismatch,
    /// The daemon id is already enrolled.
    DaemonExists,
}

/// Why a redeem did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedeemError {
    /// The token cannot be redeemed.
    Refused(RedeemRefusal),
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for RedeemError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Why a one-shot sign-in credential (an invite token, the bootstrap code) was not claimed by
/// [`AuthStore::redeem_invite_creating`] or [`AuthStore::consume_bootstrap_creating_owner`].
/// Nothing was written either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimError {
    /// Unknown, already redeemed, expired, the identity is linked already, or (bootstrap) an
    /// owner exists: the loser of a race lands here.
    AlreadyRedeemed,
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for ClaimError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Why a role change or a removal that guards the last owner did not happen (#1733, FR-012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardError {
    /// The change would leave no active owner; nothing changed.
    LastOwner,
    /// No such active user.
    Unknown,
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for GuardError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Why [`AuthStore::reset_bootstrap`] did not re-arm the code (#1733, FR-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResetError {
    /// An active owner exists, so there is nothing to bootstrap; nothing changed.
    OwnerExists,
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for ResetError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Why [`AuthStore::unlink_identity`] kept the identity (#1733, FR-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlinkError {
    /// It is the user's last linked identity: a user keeps at least one.
    LastIdentity,
    /// The identity is not linked to that user.
    Unknown,
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for UnlinkError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// A daemon that enrolled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrolledDaemon {
    /// Its id: never reused.
    pub daemon_id: WireDaemonId,
    /// Unix seconds.
    pub enrolled_at: u64,
    /// The token that enrolled it.
    pub token_id: String,
    /// Its newest certificate's serial.
    pub current_serial: CertSerial,
    /// When that certificate expires, Unix seconds.
    pub current_expires_at: u64,
    /// The certificate the newest was asked for with, while no link has shown the newest: its reply
    /// may have been lost, and the daemon then still holds this one (#3064).
    pub previous_serial: Option<CertSerial>,
    /// From when the newest is valid, Unix seconds, when it was given for an expired one and until a
    /// link has shown it (#3064).
    pub returned_at: Option<u64>,
    /// Unix seconds it was revoked; permanent once set.
    pub revoked_at: Option<u64>,
    /// Why.
    pub revoke_reason: Option<String>,
}

/// The certificate a daemon asked for its next one with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenewedFrom<'a> {
    /// The one its link is on (FR-011).
    Link(&'a CertSerial),
    /// An expired one (#3064).
    Expired(&'a CertSerial),
}

/// A revoked certificate with the daemon it was issued to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedCert {
    /// The serial.
    pub serial: CertSerial,
    /// The daemon, when the store knows the serial.
    pub daemon_id: Option<WireDaemonId>,
    /// Unix seconds.
    pub revoked_at: u64,
}

/// Where users, invites, tokens, certificates and enrollments are kept. A value acts within the
/// tenant it was built for; every method is synchronous (async callers use `spawn_blocking`).
pub trait AuthStore: Send + Sync {
    /// Create a user; refused when the id exists.
    fn create_user(&self, user: &NewUser) -> Result<User, StoreError>;
    /// The user `id`, removed or not.
    fn user(&self, id: &UserId) -> Result<Option<User>, StoreError>;
    /// Every user that is not removed, ordered by id.
    fn users(&self) -> Result<Vec<User>, StoreError>;
    /// Change a user's role; refused for an unknown user.
    fn set_role(&self, id: &UserId, role: Role) -> Result<(), StoreError>;
    /// Soft-remove a user and revoke their refresh tokens in the same call.
    fn remove_user(&self, id: &UserId, at: u64) -> Result<(), StoreError>;
    /// Change a user's role unless that leaves no active owner (#1733, FR-012): one conditional
    /// write, so two owners demoting each other at once cannot both succeed.
    fn set_role_keeping_owner(&self, id: &UserId, role: Role) -> Result<(), GuardError>;
    /// Soft-remove an active user and revoke their refresh tokens unless that leaves no active
    /// owner (#1733, FR-012), as [`set_role_keeping_owner`](Self::set_role_keeping_owner).
    fn remove_user_keeping_owner(&self, id: &UserId, at: u64) -> Result<(), GuardError>;
    /// How many active owners there are; for display, never to decide a change.
    fn owners(&self) -> Result<u64, StoreError>;
    /// Link an identity to a user; refused when it is linked to another user or the user is
    /// unknown. Linking it again to the same user updates the email.
    fn link_identity(&self, identity: &Identity) -> Result<(), StoreError>;
    /// Unlink an identity from `user`, keeping the user's last one (#1733, FR-018): one
    /// conditional write.
    fn unlink_identity(
        &self,
        provider: Provider,
        subject: &str,
        user: &UserId,
    ) -> Result<(), UnlinkError>;
    /// Every identity linked to an active user, ordered by user, provider and subject (#1953,
    /// FR-001); the identities of a removed user are left out.
    fn identities(&self) -> Result<Vec<Identity>, StoreError>;
    /// The active user an identity signs in as.
    fn user_by_identity(
        &self,
        provider: Provider,
        subject: &str,
    ) -> Result<Option<User>, StoreError>;
    /// Create an invite; refused when its id or token hash exists.
    fn create_invite(&self, invite: &NewInvite) -> Result<(), StoreError>;
    /// Redeem an invite once, atomically; refused when unknown, redeemed or expired, or when the
    /// redeeming user is unknown.
    fn redeem_invite(&self, hash: &TokenHash, by: &UserId, at: u64) -> Result<Invite, StoreError>;
    /// The invite with this token hash, redeemed or not; reads only (#1733: checked before
    /// anything is consumed).
    fn invite_by_hash(&self, hash: &TokenHash) -> Result<Option<Invite>, StoreError>;
    /// In one transaction (#1733, FR-011): mark the invite redeemed by `user.id`, create `user`
    /// with the invite's role (whatever `user.role` says) and link `identity` to it. An identity
    /// still linked to an active user is refused; one linked to a removed user moves to the new
    /// user (a removed person can be invited back). Only one of concurrent callers wins; every
    /// other gets [`ClaimError::AlreadyRedeemed`] and no row.
    fn redeem_invite_creating(
        &self,
        hash: &TokenHash,
        user: &NewUser,
        identity: &Identity,
        at: u64,
    ) -> Result<Invite, ClaimError>;
    /// In one transaction (#1733, FR-013): consume the bootstrap code `hash` when it is unspent,
    /// was set after `set_after` (its 24 h expiry) and no active owner exists, then create `user`
    /// as owner and link `identity`. Otherwise [`ClaimError::AlreadyRedeemed`] and no row.
    fn consume_bootstrap_creating_owner(
        &self,
        hash: &TokenHash,
        user: &NewUser,
        identity: &Identity,
        at: u64,
        set_after: u64,
    ) -> Result<(), ClaimError>;
    /// Set the bootstrap code hash; refused once it was consumed.
    fn set_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), StoreError>;
    /// Re-arm the bootstrap code whatever became of the last one (live, consumed or expired):
    /// the relaxed path of `bootstrap-code --reset` (#1733, FR-013). Refused with
    /// [`ResetError::OwnerExists`] while an active owner exists.
    fn reset_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), ResetError>;
    /// The bootstrap code, if one was set.
    fn bootstrap(&self) -> Result<Option<Bootstrap>, StoreError>;
    /// Consume the bootstrap code; refused on a mismatch, when none is set or when consumed.
    fn consume_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), StoreError>;
    /// Store a refresh token; refused when its hash exists or its user is unknown.
    fn put_refresh(&self, token: &RefreshToken) -> Result<(), StoreError>;
    /// Replace an active refresh token by `new`, atomically. Refused when `old` is unknown,
    /// expired or revoked; using a revoked one also revokes its whole family.
    fn rotate_refresh(
        &self,
        old: &TokenHash,
        new: &RefreshToken,
        at: u64,
    ) -> Result<(), StoreError>;
    /// Revoke every active refresh token of a user; how many were revoked.
    fn revoke_refresh_for(&self, user: &UserId, at: u64) -> Result<u64, StoreError>;
    /// Revoke every active refresh token of one sign-in chain; how many were revoked.
    fn revoke_family(&self, family: &str, at: u64) -> Result<u64, StoreError>;
    /// The refresh token with this hash.
    fn refresh(&self, hash: &TokenHash) -> Result<Option<RefreshToken>, StoreError>;
    /// Store a one-time local access link by its hash; refused when the hash exists.
    fn create_local_link(
        &self,
        hash: &TokenHash,
        created_at: u64,
        expires_at: u64,
    ) -> Result<(), StoreError>;
    /// Redeem a local link once, atomically, and return the owner it signs in: the earliest
    /// created active owner, or, when there is none, a local owner made from `new_owner` (forced
    /// to the owner role, no identity) in the same transaction. Refused, and nothing created,
    /// when the link is unknown, spent or expired.
    fn redeem_local_link(
        &self,
        hash: &TokenHash,
        at: u64,
        new_owner: &NewUser,
    ) -> Result<UserId, StoreError>;
    /// Record an issued certificate; refused when the serial exists.
    fn record_serial(
        &self,
        serial: &CertSerial,
        daemon: &WireDaemonId,
        issued: u64,
        expires: u64,
    ) -> Result<(), StoreError>;
    /// Revoke a certificate for good; the first revocation stays.
    fn revoke_serial(&self, serial: &CertSerial, at: u64, reason: &str) -> Result<(), StoreError>;
    /// Whether the serial is revoked.
    fn is_revoked(&self, serial: &CertSerial) -> Result<bool, StoreError>;
    /// Every revocation, oldest first.
    fn revocations(&self) -> Result<Vec<Revocation>, StoreError>;
    /// Create an enrollment; refused when its hash exists.
    fn create_enrollment(&self, enrollment: &NewEnrollment) -> Result<(), StoreError>;
    /// The enrollment whose token hashes to `hash`.
    fn enrollment_by_hash(&self, hash: &TokenHash) -> Result<Option<EnrollmentRow>, StoreError>;
    /// Every enrollment, newest first.
    fn enrollments(&self) -> Result<Vec<EnrollmentRow>, StoreError>;
    /// Revoke a pending enrollment by its public id. Revoking a revoked one changes nothing;
    /// refused for an unknown id or a redeemed token.
    fn revoke_enrollment(&self, token_id: &str, at: u64) -> Result<(), StoreError>;
    /// Redeem an enrollment once, atomically (FR-007): spend the token, record the daemon as
    /// enrolled and the certificate's serial, all or nothing. A refused redeem leaves the token
    /// as it was.
    fn redeem_enrollment_issuing(
        &self,
        hash: &TokenHash,
        redemption: &Redemption,
        at: u64,
    ) -> Result<(), RedeemError>;
    /// The enrolled daemon `id`.
    fn enrolled_daemon(&self, id: &WireDaemonId) -> Result<Option<EnrolledDaemon>, StoreError>;
    /// Every enrolled daemon, ordered by id.
    fn enrolled_daemons(&self) -> Result<Vec<EnrolledDaemon>, StoreError>;
    /// Revoke a daemon for good and every certificate of it that has not expired at `at`, in one
    /// step. The serials newly revoked; none when the daemon was revoked before. Refused for a
    /// daemon that never enrolled.
    fn revoke_daemon(
        &self,
        id: &WireDaemonId,
        at: u64,
        reason: &str,
    ) -> Result<Vec<CertSerial>, StoreError>;
    /// The certificates revoked at or after `since`, oldest first: the cross-replica poll.
    fn revoked_since(&self, since: u64) -> Result<Vec<RevokedCert>, StoreError>;
    /// Record a renewed certificate, issued at `issued`, as the daemon's newest and `from` as its
    /// [`previous`](EnrolledDaemon::previous_serial); refused for an unknown or revoked daemon, an
    /// existing serial, or an expired `from` that is neither the newest nor the previous one.
    fn record_renewal(
        &self,
        id: &WireDaemonId,
        from: RenewedFrom<'_>,
        serial: &CertSerial,
        issued: u64,
        expires: u64,
    ) -> Result<(), StoreError>;
    /// A link has shown certificate `serial` of the daemon: when it is the newest one, the daemon
    /// holds it, and the previous one is over (#3064).
    fn record_shown(&self, id: &WireDaemonId, serial: &CertSerial) -> Result<(), StoreError>;
}

#[derive(Debug, Clone)]
struct Enrollment {
    token_id: String,
    label: Option<String>,
    bound_daemon_id: Option<WireDaemonId>,
    created_by: Option<UserId>,
    created_at: u64,
    expires_at: u64,
    used_by_daemon: Option<WireDaemonId>,
    redeemed_at: Option<u64>,
    revoked_at: Option<u64>,
}

impl Enrollment {
    fn row(&self) -> EnrollmentRow {
        EnrollmentRow {
            token_id: self.token_id.clone(),
            label: self.label.clone(),
            bound_daemon_id: self.bound_daemon_id.clone(),
            created_by: self.created_by.clone(),
            created_at: self.created_at,
            expires_at: self.expires_at,
            used_by_daemon: self.used_by_daemon.clone(),
            redeemed_at: self.redeemed_at,
            revoked_at: self.revoked_at,
        }
    }
}

/// A one-time local access link as stored (#1733, FR-015): its hash, never the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalLink {
    /// The hash of the link token.
    pub token_hash: TokenHash,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds after which it cannot be redeemed.
    pub expires_at: u64,
    /// Unix seconds it was redeemed.
    pub redeemed_at: Option<u64>,
}

/// An issued certificate as the memory store keeps it.
#[derive(Debug, Clone)]
struct IssuedSerial {
    daemon: WireDaemonId,
    expires_at: u64,
}

/// One tenant's rows.
#[derive(Debug, Default)]
struct TenantRows {
    users: BTreeMap<UserId, User>,
    identities: BTreeMap<(Provider, String), Identity>,
    invites: Vec<Invite>,
    bootstrap: Option<Bootstrap>,
    refresh: BTreeMap<TokenHash, RefreshToken>,
    serials: BTreeMap<CertSerial, IssuedSerial>,
    daemons: BTreeMap<WireDaemonId, EnrolledDaemon>,
    revocations: BTreeMap<CertSerial, Revocation>,
    enrollments: BTreeMap<TokenHash, Enrollment>,
    local_links: BTreeMap<TokenHash, LocalLink>,
}

/// The in-memory [`AuthStore`]. Stores built with [`for_tenant`](Self::for_tenant) share one
/// backend and see only their own tenant's rows. [`fail`](Self::fail) makes every call return
/// `Unavailable`.
#[derive(Debug, Clone)]
pub struct MemoryAuthStore {
    tenant: TenantId,
    rows: Arc<Mutex<BTreeMap<TenantId, TenantRows>>>,
    failing: Arc<AtomicBool>,
    failing_serial_lookups: Arc<AtomicBool>,
}

impl MemoryAuthStore {
    /// An empty backend, seen as `tenant`.
    pub fn new(tenant: TenantId) -> Self {
        Self {
            tenant,
            rows: Arc::default(),
            failing: Arc::default(),
            failing_serial_lookups: Arc::default(),
        }
    }

    /// Another view of the same backend, as `tenant`.
    pub fn for_tenant(&self, tenant: TenantId) -> Self {
        Self {
            tenant,
            ..self.clone()
        }
    }

    /// Make every later call fail (`true`) or succeed again, on every view of this backend.
    pub fn fail(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }

    /// Make only the revoked-serial lookup ([`AuthStore::is_revoked`]) fail, every other call
    /// working, on every view of this backend.
    pub fn fail_serial_lookups(&self, failing: bool) {
        self.failing_serial_lookups.store(failing, Ordering::SeqCst);
    }

    fn with<T>(
        &self,
        body: impl FnOnce(&mut TenantRows) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(StoreError::Unavailable {
                target: "<memory>".to_owned(),
                reason: "injected failure".to_owned(),
            });
        }
        let mut all: MutexGuard<'_, _> = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        body(all.entry(self.tenant.clone()).or_default())
    }
}

impl TenantRows {
    /// Whether `user` can be created and `identity` linked to it: the user does not exist, and
    /// the identity is unlinked or linked to a removed user (who may be invited back).
    fn claimable(&self, user: &NewUser, identity: &Identity) -> bool {
        let identity_free = self
            .identities
            .get(&(identity.provider, identity.subject.clone()))
            .is_none_or(|linked| {
                self.users
                    .get(&linked.user)
                    .is_none_or(|owner| owner.removed_at.is_some())
            });
        !self.users.contains_key(&user.id) && identity_free
    }

    /// Create `user` with `role` and link `identity` to it.
    fn create_linked(&mut self, user: &NewUser, role: Role, identity: &Identity) {
        self.users.insert(
            user.id.clone(),
            User {
                id: user.id.clone(),
                display_name: user.display_name.clone(),
                role,
                created_at: user.created_at,
                removed_at: None,
            },
        );
        let linked = Identity {
            user: user.id.clone(),
            ..identity.clone()
        };
        self.identities
            .insert((identity.provider, identity.subject.clone()), linked);
    }

    /// How many active owners there are.
    fn owners(&self) -> u64 {
        self.users
            .values()
            .filter(|u| u.removed_at.is_none() && u.role == Role::Owner)
            .count() as u64
    }

    fn revoke_where(&mut self, at: u64, matches: impl Fn(&RefreshToken) -> bool) -> u64 {
        let mut count = 0;
        for token in self.refresh.values_mut() {
            if token.revoked_at.is_none() && matches(token) {
                token.revoked_at = Some(at);
                count += 1;
            }
        }
        count
    }
}

impl AuthStore for MemoryAuthStore {
    fn create_user(&self, user: &NewUser) -> Result<User, StoreError> {
        self.with(|rows| {
            if rows.users.contains_key(&user.id) {
                return refused(format!("user {} exists", user.id));
            }
            let stored = User {
                id: user.id.clone(),
                display_name: user.display_name.clone(),
                role: user.role,
                created_at: user.created_at,
                removed_at: None,
            };
            rows.users.insert(user.id.clone(), stored.clone());
            Ok(stored)
        })
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, StoreError> {
        self.with(|rows| Ok(rows.users.get(id).cloned()))
    }

    fn users(&self) -> Result<Vec<User>, StoreError> {
        self.with(|rows| {
            Ok(rows
                .users
                .values()
                .filter(|user| user.removed_at.is_none())
                .cloned()
                .collect())
        })
    }

    fn set_role(&self, id: &UserId, role: Role) -> Result<(), StoreError> {
        self.with(|rows| match rows.users.get_mut(id) {
            Some(user) => {
                user.role = role;
                Ok(())
            }
            None => refused(format!("user {id} is unknown")),
        })
    }

    fn remove_user(&self, id: &UserId, at: u64) -> Result<(), StoreError> {
        self.with(|rows| {
            let Some(user) = rows.users.get_mut(id) else {
                return refused(format!("user {id} is unknown"));
            };
            user.removed_at.get_or_insert(at);
            rows.revoke_where(at, |token| &token.user == id);
            Ok(())
        })
    }

    fn set_role_keeping_owner(&self, id: &UserId, role: Role) -> Result<(), GuardError> {
        self.with(|rows| {
            let Some(user) = rows.users.get(id).filter(|u| u.removed_at.is_none()) else {
                return Ok(Err(GuardError::Unknown));
            };
            if user.role == Role::Owner && role != Role::Owner && rows.owners() < 2 {
                return Ok(Err(GuardError::LastOwner));
            }
            if let Some(user) = rows.users.get_mut(id) {
                user.role = role;
            }
            Ok(Ok(()))
        })?
    }

    fn remove_user_keeping_owner(&self, id: &UserId, at: u64) -> Result<(), GuardError> {
        self.with(|rows| {
            let Some(user) = rows.users.get(id).filter(|u| u.removed_at.is_none()) else {
                return Ok(Err(GuardError::Unknown));
            };
            if user.role == Role::Owner && rows.owners() < 2 {
                return Ok(Err(GuardError::LastOwner));
            }
            if let Some(user) = rows.users.get_mut(id) {
                user.removed_at = Some(at);
            }
            rows.revoke_where(at, |token| &token.user == id);
            Ok(Ok(()))
        })?
    }

    fn owners(&self) -> Result<u64, StoreError> {
        self.with(|rows| Ok(rows.owners()))
    }

    fn unlink_identity(
        &self,
        provider: Provider,
        subject: &str,
        user: &UserId,
    ) -> Result<(), UnlinkError> {
        self.with(|rows| {
            let key = (provider, subject.to_owned());
            if rows.identities.get(&key).is_none_or(|i| &i.user != user) {
                return Ok(Err(UnlinkError::Unknown));
            }
            let count = rows.identities.values().filter(|i| &i.user == user).count();
            if count < 2 {
                return Ok(Err(UnlinkError::LastIdentity));
            }
            rows.identities.remove(&key);
            Ok(Ok(()))
        })?
    }

    fn reset_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), ResetError> {
        self.with(|rows| {
            if rows.owners() > 0 {
                return Ok(Err(ResetError::OwnerExists));
            }
            rows.bootstrap = Some(Bootstrap {
                code_hash: hash.clone(),
                created_at: at,
                consumed_at: None,
            });
            Ok(Ok(()))
        })?
    }

    fn link_identity(&self, identity: &Identity) -> Result<(), StoreError> {
        self.with(|rows| {
            if !rows.users.contains_key(&identity.user) {
                return refused(format!("user {} is unknown", identity.user));
            }
            let key = (identity.provider, identity.subject.clone());
            if rows
                .identities
                .get(&key)
                .is_some_and(|linked| linked.user != identity.user)
            {
                return refused("the identity is linked to another user");
            }
            rows.identities.insert(key, identity.clone());
            Ok(())
        })
    }

    fn identities(&self) -> Result<Vec<Identity>, StoreError> {
        self.with(|rows| {
            let mut found: Vec<Identity> = rows
                .identities
                .values()
                .filter(|identity| {
                    rows.users
                        .get(&identity.user)
                        .is_some_and(|user| user.removed_at.is_none())
                })
                .cloned()
                .collect();
            found.sort_by(|a, b| {
                (a.user.as_str(), a.provider.as_str(), &a.subject).cmp(&(
                    b.user.as_str(),
                    b.provider.as_str(),
                    &b.subject,
                ))
            });
            Ok(found)
        })
    }

    fn user_by_identity(
        &self,
        provider: Provider,
        subject: &str,
    ) -> Result<Option<User>, StoreError> {
        self.with(|rows| {
            Ok(rows
                .identities
                .get(&(provider, subject.to_owned()))
                .and_then(|identity| rows.users.get(&identity.user))
                .filter(|user| user.removed_at.is_none())
                .cloned())
        })
    }

    fn create_invite(&self, invite: &NewInvite) -> Result<(), StoreError> {
        self.with(|rows| {
            if rows
                .invites
                .iter()
                .any(|stored| stored.id == invite.id || stored.token_hash == invite.token_hash)
            {
                return refused("the invite id or token hash exists");
            }
            rows.invites.push(Invite {
                id: invite.id.clone(),
                token_hash: invite.token_hash.clone(),
                role: invite.role,
                email: invite.email.clone(),
                created_by: invite.created_by.clone(),
                created_at: invite.created_at,
                expires_at: invite.expires_at,
                redeemed_by: None,
                redeemed_at: None,
            });
            Ok(())
        })
    }

    fn redeem_invite(&self, hash: &TokenHash, by: &UserId, at: u64) -> Result<Invite, StoreError> {
        self.with(|rows| {
            let users = &rows.users;
            let Some(invite) = rows.invites.iter_mut().find(|i| &i.token_hash == hash) else {
                return refused("the invite is unknown");
            };
            if invite.redeemed_at.is_some() {
                return refused("the invite was already redeemed");
            }
            if at >= invite.expires_at {
                return refused("the invite has expired");
            }
            if !users.contains_key(by) {
                return refused(format!("user {by} is unknown"));
            }
            invite.redeemed_by = Some(by.clone());
            invite.redeemed_at = Some(at);
            Ok(invite.clone())
        })
    }

    fn invite_by_hash(&self, hash: &TokenHash) -> Result<Option<Invite>, StoreError> {
        self.with(|rows| Ok(rows.invites.iter().find(|i| &i.token_hash == hash).cloned()))
    }

    fn redeem_invite_creating(
        &self,
        hash: &TokenHash,
        user: &NewUser,
        identity: &Identity,
        at: u64,
    ) -> Result<Invite, ClaimError> {
        let mut outcome = Err(ClaimError::AlreadyRedeemed);
        self.with(|rows| {
            let Some(index) = rows.invites.iter().position(|i| {
                &i.token_hash == hash && i.redeemed_at.is_none() && at < i.expires_at
            }) else {
                return Ok(());
            };
            if !rows.claimable(user, identity) {
                return Ok(());
            }
            let role = rows.invites[index].role;
            rows.create_linked(user, role, identity);
            let invite = &mut rows.invites[index];
            invite.redeemed_by = Some(user.id.clone());
            invite.redeemed_at = Some(at);
            outcome = Ok(invite.clone());
            Ok(())
        })?;
        outcome
    }

    fn consume_bootstrap_creating_owner(
        &self,
        hash: &TokenHash,
        user: &NewUser,
        identity: &Identity,
        at: u64,
        set_after: u64,
    ) -> Result<(), ClaimError> {
        let mut outcome = Err(ClaimError::AlreadyRedeemed);
        self.with(|rows| {
            let live = rows.bootstrap.as_ref().is_some_and(|b| {
                &b.code_hash == hash && b.consumed_at.is_none() && b.created_at > set_after
            });
            let owner = rows
                .users
                .values()
                .any(|u| u.role == Role::Owner && u.removed_at.is_none());
            if !live || owner || !rows.claimable(user, identity) {
                return Ok(());
            }
            rows.create_linked(user, Role::Owner, identity);
            if let Some(b) = rows.bootstrap.as_mut() {
                b.consumed_at = Some(at);
            }
            outcome = Ok(());
            Ok(())
        })?;
        outcome
    }

    fn set_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), StoreError> {
        self.with(|rows| {
            if rows
                .bootstrap
                .as_ref()
                .is_some_and(|b| b.consumed_at.is_some())
            {
                return refused("the bootstrap code was already consumed");
            }
            rows.bootstrap = Some(Bootstrap {
                code_hash: hash.clone(),
                created_at: at,
                consumed_at: None,
            });
            Ok(())
        })
    }

    fn bootstrap(&self) -> Result<Option<Bootstrap>, StoreError> {
        self.with(|rows| Ok(rows.bootstrap.clone()))
    }

    fn consume_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), StoreError> {
        self.with(|rows| match rows.bootstrap.as_mut() {
            None => refused("no bootstrap code is set"),
            Some(b) if b.consumed_at.is_some() => refused("the bootstrap code was consumed"),
            Some(b) if &b.code_hash != hash => refused("the bootstrap code does not match"),
            Some(b) => {
                b.consumed_at = Some(at);
                Ok(())
            }
        })
    }

    fn put_refresh(&self, token: &RefreshToken) -> Result<(), StoreError> {
        self.with(|rows| {
            if !rows.users.contains_key(&token.user) {
                return refused(format!("user {} is unknown", token.user));
            }
            if rows.refresh.contains_key(&token.hash) {
                return refused("the refresh token exists");
            }
            rows.refresh.insert(token.hash.clone(), token.clone());
            Ok(())
        })
    }

    fn rotate_refresh(
        &self,
        old: &TokenHash,
        new: &RefreshToken,
        at: u64,
    ) -> Result<(), StoreError> {
        self.with(|rows| {
            let Some(stored) = rows.refresh.get(old) else {
                return refused("the refresh token is unknown");
            };
            if stored.revoked_at.is_some() {
                // A revoked token came back: someone holds a copy. End the whole family.
                let family = stored.family.clone();
                rows.revoke_where(at, |token| token.family == family);
                return refused("the refresh token was revoked; its family is revoked");
            }
            if at >= stored.expires_at {
                return refused("the refresh token has expired");
            }
            if rows.refresh.contains_key(&new.hash) {
                return refused("the new refresh token exists");
            }
            if !rows.users.contains_key(&new.user) {
                return refused(format!("user {} is unknown", new.user));
            }
            if let Some(stored) = rows.refresh.get_mut(old) {
                stored.revoked_at = Some(at);
            }
            rows.refresh.insert(new.hash.clone(), new.clone());
            Ok(())
        })
    }

    fn revoke_refresh_for(&self, user: &UserId, at: u64) -> Result<u64, StoreError> {
        self.with(|rows| Ok(rows.revoke_where(at, |token| &token.user == user)))
    }

    fn revoke_family(&self, family: &str, at: u64) -> Result<u64, StoreError> {
        self.with(|rows| Ok(rows.revoke_where(at, |token| token.family == family)))
    }

    fn refresh(&self, hash: &TokenHash) -> Result<Option<RefreshToken>, StoreError> {
        self.with(|rows| Ok(rows.refresh.get(hash).cloned()))
    }

    fn create_local_link(
        &self,
        hash: &TokenHash,
        created_at: u64,
        expires_at: u64,
    ) -> Result<(), StoreError> {
        self.with(|rows| {
            if rows.local_links.contains_key(hash) {
                return refused("the local link exists");
            }
            // Spent and expired links are of no use any more: the table stays small.
            rows.local_links
                .retain(|_, link| link.redeemed_at.is_none() && link.expires_at > created_at);
            rows.local_links.insert(
                hash.clone(),
                LocalLink {
                    token_hash: hash.clone(),
                    created_at,
                    expires_at,
                    redeemed_at: None,
                },
            );
            Ok(())
        })
    }

    fn redeem_local_link(
        &self,
        hash: &TokenHash,
        at: u64,
        new_owner: &NewUser,
    ) -> Result<UserId, StoreError> {
        self.with(|rows| {
            match rows.local_links.get(hash) {
                None => return refused("the local link is unknown"),
                Some(link) if link.redeemed_at.is_some() => {
                    return refused("the local link was already used")
                }
                Some(link) if at >= link.expires_at => {
                    return refused("the local link has expired")
                }
                Some(_) => {}
            }
            let existing = rows
                .users
                .values()
                .filter(|user| user.role == Role::Owner && user.removed_at.is_none())
                .min_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)))
                .map(|user| user.id.clone());
            let owner = match existing {
                Some(id) => id,
                None => {
                    if rows.users.contains_key(&new_owner.id) {
                        return refused(format!("user {} exists", new_owner.id));
                    }
                    let created = User {
                        id: new_owner.id.clone(),
                        display_name: new_owner.display_name.clone(),
                        role: Role::Owner,
                        created_at: new_owner.created_at,
                        removed_at: None,
                    };
                    rows.users.insert(created.id.clone(), created);
                    new_owner.id.clone()
                }
            };
            if let Some(link) = rows.local_links.get_mut(hash) {
                link.redeemed_at = Some(at);
            }
            Ok(owner)
        })
    }

    fn record_serial(
        &self,
        serial: &CertSerial,
        daemon: &WireDaemonId,
        _issued: u64,
        expires: u64,
    ) -> Result<(), StoreError> {
        self.with(|rows| {
            if rows.serials.contains_key(serial) {
                return refused("the certificate serial exists");
            }
            rows.serials.insert(
                serial.clone(),
                IssuedSerial {
                    daemon: daemon.clone(),
                    expires_at: expires,
                },
            );
            Ok(())
        })
    }

    fn revoke_serial(&self, serial: &CertSerial, at: u64, reason: &str) -> Result<(), StoreError> {
        self.with(|rows| {
            rows.revocations
                .entry(serial.clone())
                .or_insert_with(|| Revocation {
                    serial: serial.clone(),
                    revoked_at: at,
                    reason: reason.to_owned(),
                });
            Ok(())
        })
    }

    fn is_revoked(&self, serial: &CertSerial) -> Result<bool, StoreError> {
        if self.failing_serial_lookups.load(Ordering::SeqCst) {
            return Err(StoreError::Unavailable {
                target: "<memory>".to_owned(),
                reason: "injected serial lookup failure".to_owned(),
            });
        }
        self.with(|rows| Ok(rows.revocations.contains_key(serial)))
    }

    fn revocations(&self) -> Result<Vec<Revocation>, StoreError> {
        self.with(|rows| {
            let mut all: Vec<Revocation> = rows.revocations.values().cloned().collect();
            all.sort_by(|a, b| (a.revoked_at, &a.serial).cmp(&(b.revoked_at, &b.serial)));
            Ok(all)
        })
    }

    fn create_enrollment(&self, enrollment: &NewEnrollment) -> Result<(), StoreError> {
        self.with(|rows| {
            if rows.enrollments.contains_key(&enrollment.token_hash) {
                return refused("the enrollment exists");
            }
            if rows
                .enrollments
                .values()
                .any(|existing| existing.token_id == enrollment.token_id)
            {
                return refused("the enrollment token id exists");
            }
            rows.enrollments.insert(
                enrollment.token_hash.clone(),
                Enrollment {
                    token_id: enrollment.token_id.clone(),
                    label: enrollment.label.clone(),
                    bound_daemon_id: enrollment.bound_daemon_id.clone(),
                    created_by: enrollment.created_by.clone(),
                    created_at: enrollment.created_at,
                    expires_at: enrollment.expires_at,
                    used_by_daemon: None,
                    redeemed_at: None,
                    revoked_at: None,
                },
            );
            Ok(())
        })
    }

    fn enrollment_by_hash(&self, hash: &TokenHash) -> Result<Option<EnrollmentRow>, StoreError> {
        self.with(|rows| Ok(rows.enrollments.get(hash).map(Enrollment::row)))
    }

    fn enrollments(&self) -> Result<Vec<EnrollmentRow>, StoreError> {
        self.with(|rows| {
            let mut all: Vec<EnrollmentRow> =
                rows.enrollments.values().map(Enrollment::row).collect();
            all.sort_by(|a, b| (b.created_at, &b.token_id).cmp(&(a.created_at, &a.token_id)));
            Ok(all)
        })
    }

    fn revoke_enrollment(&self, token_id: &str, at: u64) -> Result<(), StoreError> {
        self.with(|rows| {
            let Some(enrollment) = rows
                .enrollments
                .values_mut()
                .find(|enrollment| enrollment.token_id == token_id)
            else {
                return refused("the enrollment is unknown");
            };
            if enrollment.redeemed_at.is_some() {
                return refused("the enrollment was already redeemed");
            }
            enrollment.revoked_at.get_or_insert(at);
            Ok(())
        })
    }

    fn redeem_enrollment_issuing(
        &self,
        hash: &TokenHash,
        redemption: &Redemption,
        at: u64,
    ) -> Result<(), RedeemError> {
        self.with(|rows| {
            let Some(enrollment) = rows.enrollments.get(hash) else {
                return Ok(Err(RedeemRefusal::Unknown));
            };
            let refusal = if enrollment.revoked_at.is_some() {
                Some(RedeemRefusal::Revoked)
            } else if enrollment.redeemed_at.is_some() {
                Some(RedeemRefusal::Spent)
            } else if at >= enrollment.expires_at {
                Some(RedeemRefusal::Expired)
            } else if enrollment
                .bound_daemon_id
                .as_ref()
                .is_some_and(|bound| bound != &redemption.daemon)
            {
                Some(RedeemRefusal::IdMismatch)
            } else if rows.daemons.contains_key(&redemption.daemon) {
                Some(RedeemRefusal::DaemonExists)
            } else if rows.serials.contains_key(&redemption.serial) {
                return refused("the certificate serial exists");
            } else {
                None
            };
            if let Some(refusal) = refusal {
                return Ok(Err(refusal));
            }
            let token_id = enrollment.token_id.clone();
            let enrollment = rows.enrollments.get_mut(hash).expect("read above");
            enrollment.redeemed_at = Some(at);
            enrollment.used_by_daemon = Some(redemption.daemon.clone());
            rows.serials.insert(
                redemption.serial.clone(),
                IssuedSerial {
                    daemon: redemption.daemon.clone(),
                    expires_at: redemption.expires_at,
                },
            );
            rows.daemons.insert(
                redemption.daemon.clone(),
                EnrolledDaemon {
                    daemon_id: redemption.daemon.clone(),
                    enrolled_at: at,
                    token_id,
                    current_serial: redemption.serial.clone(),
                    current_expires_at: redemption.expires_at,
                    previous_serial: None,
                    returned_at: None,
                    revoked_at: None,
                    revoke_reason: None,
                },
            );
            Ok(Ok(()))
        })
        .map_err(RedeemError::Store)?
        .map_err(RedeemError::Refused)
    }

    fn enrolled_daemon(&self, id: &WireDaemonId) -> Result<Option<EnrolledDaemon>, StoreError> {
        self.with(|rows| Ok(rows.daemons.get(id).cloned()))
    }

    fn enrolled_daemons(&self) -> Result<Vec<EnrolledDaemon>, StoreError> {
        self.with(|rows| Ok(rows.daemons.values().cloned().collect()))
    }

    fn revoke_daemon(
        &self,
        id: &WireDaemonId,
        at: u64,
        reason: &str,
    ) -> Result<Vec<CertSerial>, StoreError> {
        self.with(|rows| {
            let Some(daemon) = rows.daemons.get_mut(id) else {
                return refused("the daemon never enrolled");
            };
            if daemon.revoked_at.is_some() {
                return Ok(Vec::new());
            }
            daemon.revoked_at = Some(at);
            daemon.revoke_reason = Some(reason.to_owned());
            let live: Vec<CertSerial> = rows
                .serials
                .iter()
                .filter(|(_, issued)| &issued.daemon == id && issued.expires_at > at)
                .map(|(serial, _)| serial.clone())
                .collect();
            for serial in &live {
                rows.revocations
                    .entry(serial.clone())
                    .or_insert_with(|| Revocation {
                        serial: serial.clone(),
                        revoked_at: at,
                        reason: reason.to_owned(),
                    });
            }
            Ok(live)
        })
    }

    fn revoked_since(&self, since: u64) -> Result<Vec<RevokedCert>, StoreError> {
        self.with(|rows| {
            let mut found: Vec<RevokedCert> = rows
                .revocations
                .values()
                .filter(|revocation| revocation.revoked_at >= since)
                .map(|revocation| RevokedCert {
                    serial: revocation.serial.clone(),
                    daemon_id: rows
                        .serials
                        .get(&revocation.serial)
                        .map(|issued| issued.daemon.clone()),
                    revoked_at: revocation.revoked_at,
                })
                .collect();
            found.sort_by(|a, b| (a.revoked_at, &a.serial).cmp(&(b.revoked_at, &b.serial)));
            Ok(found)
        })
    }

    fn record_renewal(
        &self,
        id: &WireDaemonId,
        from: RenewedFrom<'_>,
        serial: &CertSerial,
        issued: u64,
        expires: u64,
    ) -> Result<(), StoreError> {
        self.with(|rows| {
            let Some(daemon) = rows.daemons.get_mut(id) else {
                return refused("the daemon never enrolled");
            };
            if daemon.revoked_at.is_some() {
                return refused("the daemon is revoked");
            }
            if rows.serials.contains_key(serial) {
                return refused("the certificate serial exists");
            }
            let (from, returned_at) = match from {
                RenewedFrom::Link(from) => (from, None),
                RenewedFrom::Expired(from) => (from, Some(issued)),
            };
            if returned_at.is_some()
                && from != &daemon.current_serial
                && Some(from) != daemon.previous_serial.as_ref()
            {
                return refused("the certificate is superseded");
            }
            daemon.previous_serial = Some(from.clone());
            daemon.returned_at = returned_at;
            daemon.current_serial = serial.clone();
            daemon.current_expires_at = expires;
            rows.serials.insert(
                serial.clone(),
                IssuedSerial {
                    daemon: id.clone(),
                    expires_at: expires,
                },
            );
            Ok(())
        })
    }

    fn record_shown(&self, id: &WireDaemonId, serial: &CertSerial) -> Result<(), StoreError> {
        self.with(|rows| {
            if let Some(daemon) = rows.daemons.get_mut(id) {
                if &daemon.current_serial == serial {
                    daemon.previous_serial = None;
                    daemon.returned_at = None;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_id_rejects_blank_and_the_unowned_sentinel() {
        assert!(UserId::new("").is_err());
        assert!(UserId::new("   ").is_err());
        assert!(UserId::new("unowned").is_err());
        assert!(UserId::new(" unowned ").is_err());
        assert_eq!(UserId::new(" u-1 ").unwrap().as_str(), "u-1");
        let generated = UserId::generate();
        assert_eq!(generated.as_str().len(), 36, "a UUID v4 in text form");
        assert_ne!(generated, UserId::generate());
    }

    #[test]
    fn a_token_hash_is_exactly_64_lower_case_hex_chars() {
        let good = "ab".repeat(32);
        assert_eq!(TokenHash::from_hex(&good).unwrap().as_str(), good);
        for bad in [
            String::new(),
            "ab".repeat(31),
            "ab".repeat(33),
            "AB".repeat(32),
            format!("{}g", "a".repeat(63)),
            format!(" {}", "a".repeat(63)),
        ] {
            assert!(
                matches!(TokenHash::from_hex(&bad), Err(StoreError::Refused { .. })),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn hash_of_is_the_sha256_hex_of_the_token() {
        // FIPS 180-2 test vector: SHA-256("abc").
        assert_eq!(
            TokenHash::hash_of("abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_ne!(TokenHash::hash_of("a"), TokenHash::hash_of("b"));
    }

    #[test]
    fn identities_lists_active_users_only_with_email_and_verified() {
        let store = MemoryAuthStore::new(TenantId::default());
        let user = |id: &str| NewUser {
            id: UserId::new(id).unwrap(),
            display_name: id.to_owned(),
            role: Role::Operator,
            created_at: 1,
        };
        let identity =
            |provider, subject: &str, id: &str, email: Option<&str>, verified| Identity {
                provider,
                subject: subject.to_owned(),
                user: UserId::new(id).unwrap(),
                email: email.map(str::to_owned),
                email_verified: verified,
            };
        store.create_user(&user("b")).unwrap();
        store.create_user(&user("a")).unwrap();
        store.create_user(&user("gone")).unwrap();
        for linked in [
            identity(Provider::GitHub, "2", "b", None, false),
            identity(Provider::Google, "g", "a", Some("a@x.test"), true),
            identity(Provider::GitHub, "1", "a", Some("a@y.test"), false),
            identity(Provider::GitHub, "9", "gone", Some("g@x.test"), true),
        ] {
            store.link_identity(&linked).unwrap();
        }
        store.remove_user(&UserId::new("gone").unwrap(), 5).unwrap();
        let found = store.identities().unwrap();
        let keys: Vec<_> = found
            .iter()
            .map(|i| (i.user.as_str(), i.provider, i.subject.as_str()))
            .collect();
        assert_eq!(
            keys,
            [
                ("a", Provider::GitHub, "1"),
                ("a", Provider::Google, "g"),
                ("b", Provider::GitHub, "2")
            ]
        );
        assert_eq!(found[1].email.as_deref(), Some("a@x.test"));
        assert!(found[1].email_verified && !found[0].email_verified);
        assert_eq!(found[2].email, None);
    }

    #[test]
    fn role_and_provider_round_trip_their_stored_text() {
        for (role, text) in [
            (Role::Owner, "owner"),
            (Role::Operator, "operator"),
            (Role::Viewer, "viewer"),
        ] {
            assert_eq!(role.as_str(), text);
            assert_eq!(Role::parse(text), Some(role));
        }
        for (provider, text) in [(Provider::GitHub, "github"), (Provider::Google, "google")] {
            assert_eq!(provider.as_str(), text);
            assert_eq!(Provider::parse(text), Some(provider));
        }
        assert_eq!(Role::parse("admin"), None);
        assert_eq!(Role::parse("Owner"), None);
        assert_eq!(Provider::parse("gitlab"), None);
    }

    #[test]
    fn a_cert_serial_is_non_empty_hex_in_lower_case() {
        assert_eq!(CertSerial::new("0A1b").unwrap().as_str(), "0a1b");
        assert!(CertSerial::new("").is_err());
        assert!(CertSerial::new("xyz").is_err());
    }

    /// A PEM block, so no key material can reach a serial or hash column (FR-006).
    const PEM: &str =
        "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIA==\n-----END PRIVATE KEY-----\n";

    #[test]
    fn a_cert_serial_rejects_non_hex_text_and_a_pem_block() {
        for bad in ["0a-1b", "0x0a", "0a 1b", "zz", PEM, "-----BEGIN"] {
            assert!(
                matches!(CertSerial::new(bad), Err(StoreError::Refused { .. })),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_token_hash_rejects_a_pem_block() {
        assert!(matches!(
            TokenHash::from_hex(PEM),
            Err(StoreError::Refused { .. })
        ));
        // The first 64 bytes of the PEM: the right length for a hash, but not hex.
        assert!(TokenHash::from_hex(&PEM[..64]).is_err());
    }

    // ---- #1729: enrollments that issue ----

    fn new_enrollment(token: &str, id: &str, expires_at: u64) -> NewEnrollment {
        NewEnrollment {
            token_hash: TokenHash::hash_of(token),
            token_id: id.to_owned(),
            label: Some(format!("label {id}")),
            bound_daemon_id: None,
            created_by: None,
            created_at: 100,
            expires_at,
        }
    }

    fn redemption(daemon: &str, serial: &str) -> Redemption {
        Redemption {
            daemon: WireDaemonId::new(daemon).unwrap(),
            serial: CertSerial::new(serial).unwrap(),
            issued_at: 200,
            expires_at: 900,
        }
    }

    fn memory() -> MemoryAuthStore {
        MemoryAuthStore::new(TenantId::new(None))
    }

    fn owner_candidate(id: &str, at: u64) -> NewUser {
        NewUser {
            id: UserId::new(id).unwrap(),
            display_name: "owner".to_owned(),
            role: Role::Viewer,
            created_at: at,
        }
    }

    #[test]
    fn a_local_link_on_a_fresh_store_creates_the_local_owner_once() {
        let store = memory();
        let hash = TokenHash::hash_of("link-1");
        store.create_local_link(&hash, 100, 700).unwrap();
        let owner = store
            .redeem_local_link(&hash, 200, &owner_candidate("local", 200))
            .unwrap();
        let user = store.user(&owner).unwrap().unwrap();
        assert_eq!(
            (user.role, user.display_name.as_str()),
            (Role::Owner, "owner")
        );
        assert!(store
            .redeem_local_link(&hash, 201, &owner_candidate("other", 201))
            .is_err());
        assert_eq!(store.users().unwrap().len(), 1);
    }

    #[test]
    fn a_local_link_with_an_owner_returns_the_earliest_owner_and_creates_nobody() {
        let store = memory();
        for (id, at) in [("late", 20), ("early", 10)] {
            store
                .create_user(&NewUser {
                    role: Role::Owner,
                    ..owner_candidate(id, at)
                })
                .unwrap();
        }
        let hash = TokenHash::hash_of("link-2");
        store.create_local_link(&hash, 100, 700).unwrap();
        let owner = store
            .redeem_local_link(&hash, 200, &owner_candidate("new", 200))
            .unwrap();
        assert_eq!(owner.as_str(), "early");
        assert_eq!(store.users().unwrap().len(), 2);
    }

    #[test]
    fn an_expired_unknown_or_used_local_link_is_refused_and_creates_nobody() {
        let store = memory();
        let hash = TokenHash::hash_of("link-3");
        store.create_local_link(&hash, 100, 700).unwrap();
        assert!(store.create_local_link(&hash, 100, 700).is_err());
        let candidate = owner_candidate("local", 700);
        assert!(store.redeem_local_link(&hash, 700, &candidate).is_err());
        assert!(store
            .redeem_local_link(&TokenHash::hash_of("nope"), 200, &candidate)
            .is_err());
        assert!(store.users().unwrap().is_empty());
    }

    #[test]
    fn a_redeem_spends_the_token_and_records_the_daemon_and_its_serial() {
        let store = memory();
        store
            .create_enrollment(&new_enrollment("t1", "id1", 1_000))
            .unwrap();
        let hash = TokenHash::hash_of("t1");
        store
            .redeem_enrollment_issuing(&hash, &redemption("box", "0a"), 300)
            .unwrap();
        let row = store.enrollment_by_hash(&hash).unwrap().unwrap();
        assert_eq!(row.used_by_daemon, Some(WireDaemonId::new("box").unwrap()));
        assert_eq!(row.state(300), EnrollmentState::Redeemed);
        let daemon = store
            .enrolled_daemon(&WireDaemonId::new("box").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                daemon.token_id.as_str(),
                daemon.current_serial.as_str(),
                daemon.enrolled_at
            ),
            ("id1", "0a", 300)
        );
        assert_eq!(
            store.redeem_enrollment_issuing(&hash, &redemption("box2", "0b"), 301),
            Err(RedeemError::Refused(RedeemRefusal::Spent))
        );
        assert!(store
            .enrolled_daemon(&WireDaemonId::new("box2").unwrap())
            .unwrap()
            .is_none());
    }

    #[test]
    fn unknown_expired_and_revoked_tokens_are_refused_distinctly() {
        let store = memory();
        store
            .create_enrollment(&new_enrollment("old", "id-old", 300))
            .unwrap();
        store
            .create_enrollment(&new_enrollment("rev", "id-rev", 1_000))
            .unwrap();
        store.revoke_enrollment("id-rev", 250).unwrap();
        let attempt = |token: &str| {
            store.redeem_enrollment_issuing(
                &TokenHash::hash_of(token),
                &redemption("box", "0a"),
                300,
            )
        };
        assert_eq!(
            attempt("nope"),
            Err(RedeemError::Refused(RedeemRefusal::Unknown))
        );
        assert_eq!(
            attempt("old"),
            Err(RedeemError::Refused(RedeemRefusal::Expired))
        );
        assert_eq!(
            attempt("rev"),
            Err(RedeemError::Refused(RedeemRefusal::Revoked))
        );
        assert!(store.enrolled_daemons().unwrap().is_empty());
    }

    #[test]
    fn a_bound_token_refuses_another_id_and_stays_unspent() {
        let store = memory();
        let mut bound = new_enrollment("b", "id-b", 1_000);
        bound.bound_daemon_id = Some(WireDaemonId::new("want").unwrap());
        store.create_enrollment(&bound).unwrap();
        let hash = TokenHash::hash_of("b");
        assert_eq!(
            store.redeem_enrollment_issuing(&hash, &redemption("other", "0a"), 300),
            Err(RedeemError::Refused(RedeemRefusal::IdMismatch))
        );
        assert_eq!(
            store.enrollment_by_hash(&hash).unwrap().unwrap().state(300),
            EnrollmentState::Pending
        );
        store
            .redeem_enrollment_issuing(&hash, &redemption("want", "0b"), 301)
            .unwrap();
    }

    #[test]
    fn revoking_a_redeemed_token_is_refused_and_a_second_revoke_is_a_no_op() {
        let store = memory();
        store
            .create_enrollment(&new_enrollment("t", "id", 1_000))
            .unwrap();
        store.revoke_enrollment("id", 150).unwrap();
        store.revoke_enrollment("id", 160).unwrap();
        let listed = store.enrollments().unwrap();
        assert_eq!(listed[0].revoked_at, Some(150));
        assert!(store.revoke_enrollment("missing", 1).is_err());
        store
            .create_enrollment(&new_enrollment("u", "id2", 1_000))
            .unwrap();
        store
            .redeem_enrollment_issuing(&TokenHash::hash_of("u"), &redemption("box", "0a"), 300)
            .unwrap();
        assert!(store.revoke_enrollment("id2", 301).is_err());
    }

    #[test]
    fn revoking_a_daemon_revokes_its_unexpired_serials_only_and_is_polled_by_time() {
        let store = memory();
        store
            .create_enrollment(&new_enrollment("t", "id", 1_000))
            .unwrap();
        let box_id = WireDaemonId::new("box").unwrap();
        store
            .redeem_enrollment_issuing(&TokenHash::hash_of("t"), &redemption("box", "0a"), 300)
            .unwrap();
        store
            .record_serial(&CertSerial::new("0b").unwrap(), &box_id, 250, 400)
            .unwrap();
        store
            .record_renewal(
                &box_id,
                RenewedFrom::Link(&CertSerial::new("0a").unwrap()),
                &CertSerial::new("0c").unwrap(),
                500,
                1_400,
            )
            .unwrap();
        let revoked = store.revoke_daemon(&box_id, 600, "lost").unwrap();
        // 0b expired at 400, so only the two live serials are revoked.
        assert_eq!(
            revoked.iter().map(CertSerial::as_str).collect::<Vec<_>>(),
            vec!["0a", "0c"]
        );
        assert!(store
            .revoke_daemon(&box_id, 700, "again")
            .unwrap()
            .is_empty());
        let daemon = store.enrolled_daemon(&box_id).unwrap().unwrap();
        assert_eq!(
            (daemon.revoked_at, daemon.revoke_reason.as_deref()),
            (Some(600), Some("lost"))
        );
        assert!(store.is_revoked(&CertSerial::new("0c").unwrap()).unwrap());
        assert!(!store.is_revoked(&CertSerial::new("0b").unwrap()).unwrap());
        assert_eq!(store.revoked_since(600).unwrap().len(), 2);
        assert!(store.revoked_since(601).unwrap().is_empty());
        assert_eq!(
            store.revoked_since(0).unwrap()[0].daemon_id,
            Some(box_id.clone())
        );
        assert!(store
            .record_renewal(
                &box_id,
                RenewedFrom::Link(&CertSerial::new("0a").unwrap()),
                &CertSerial::new("0d").unwrap(),
                700,
                800
            )
            .is_err());
        assert!(store
            .revoke_daemon(&WireDaemonId::new("ghost").unwrap(), 1, "x")
            .is_err());
    }

    #[test]
    fn a_renewal_replaces_the_current_serial() {
        let store = memory();
        store
            .create_enrollment(&new_enrollment("t", "id", 1_000))
            .unwrap();
        let box_id = WireDaemonId::new("box").unwrap();
        store
            .redeem_enrollment_issuing(&TokenHash::hash_of("t"), &redemption("box", "0a"), 300)
            .unwrap();
        store
            .record_renewal(
                &box_id,
                RenewedFrom::Link(&CertSerial::new("0a").unwrap()),
                &CertSerial::new("0c").unwrap(),
                500,
                1_400,
            )
            .unwrap();
        let daemon = store.enrolled_daemon(&box_id).unwrap().unwrap();
        assert_eq!(
            (daemon.current_serial.as_str(), daemon.current_expires_at),
            ("0c", 1_400)
        );
    }
}
