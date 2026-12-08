//! Issuing and renewing sign-ins (#1733): the one [`TokenIssuer`] every way of signing in goes
//! through. It makes the EdDSA access token and the rotating refresh token (stored as a hash,
//! FR-008), rotates a refresh token and revokes the family of a replayed one (FR-008, FR-014),
//! logs out, and turns a one-time local access link into the owner's tokens (FR-015). No I/O
//! beyond the [`AuthStore`]: the time is passed in.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;

use super::audit::{AuditStore, NewAuditEntry};
use super::auth::{
    AuthStore, ClaimError, Identity, NewInvite, NewUser, Provider, RefreshToken, Role, TokenHash,
    UserId,
};
use super::redact::Secret;
use super::store::StoreError;
use super::token::{Claims, KeySet, TokenError};

/// How long a local access link lives (FR-015).
pub const LOCAL_LINK_TTL_SECS: u64 = 600;

/// The default access-token lifetime (FR-006).
pub const DEFAULT_ACCESS_TTL_SECS: u64 = 15 * 60;

/// The default refresh-token lifetime (FR-008).
pub const DEFAULT_REFRESH_TTL_SECS: u64 = 30 * 24 * 3600;

/// What a sign-in hands the caller.
#[derive(Debug)]
pub struct Issued {
    /// The signed access token.
    pub access_token: String,
    /// Seconds until it expires.
    pub expires_in: u64,
    /// The refresh token, for the cookie.
    pub refresh_token: Secret<String>,
    /// Seconds the refresh token lives.
    pub refresh_max_age: u64,
    /// Whose it is.
    pub user: UserId,
}

/// Why a sign-in or a refresh was refused. It tells the caller nothing more than "refused"; the
/// variants are for the audit entry.
#[derive(Debug)]
pub enum Refusal {
    /// Unknown, expired, used or revoked credential, or a removed user.
    Refused,
    /// A rotated-out refresh token came back: its family is now revoked (audit `refresh_replay`).
    Replay(UserId),
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for Refusal {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Refused { .. } => Self::Refused,
            other => Self::Store(other),
        }
    }
}

/// A random 256-bit token, base64url without padding.
pub fn random_token() -> Result<Secret<String>, StoreError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| StoreError::Refused {
        reason: "no random bytes".to_owned(),
    })?;
    Ok(Secret::new(URL_SAFE_NO_PAD.encode(bytes)))
}

/// Make a one-time local access link: its token, stored by hash (FR-015). Needs no signing key,
/// so the offline `auth local-link` command calls it too.
pub fn create_local_link(store: &dyn AuthStore, now: u64) -> Result<Secret<String>, StoreError> {
    let token = random_token()?;
    store.create_local_link(
        &TokenHash::hash_of(token.expose()),
        now,
        now + LOCAL_LINK_TTL_SECS,
    )?;
    Ok(token)
}

/// Makes and renews tokens.
pub struct TokenIssuer {
    keys: KeySet,
    access_ttl: u64,
    refresh_ttl: u64,
}

impl std::fmt::Debug for TokenIssuer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenIssuer")
            .field("keys", &self.keys)
            .field("access_ttl", &self.access_ttl)
            .field("refresh_ttl", &self.refresh_ttl)
            .finish()
    }
}

impl TokenIssuer {
    /// An issuer signing with `keys`.
    pub fn new(keys: KeySet, access_ttl: u64, refresh_ttl: u64) -> Self {
        Self {
            keys,
            access_ttl,
            refresh_ttl,
        }
    }

    /// The claims of `token` when valid at `now`.
    pub fn verify(&self, token: &str, now: u64) -> Result<Claims, TokenError> {
        self.keys.verify(token, now)
    }

    /// Sign `user` in as a new family: a fresh access token and refresh token.
    pub fn sign_in(
        &self,
        store: &dyn AuthStore,
        user: &UserId,
        now: u64,
    ) -> Result<Issued, StoreError> {
        let family = uuid::Uuid::new_v4().to_string();
        let issued = self.issue(user, now)?;
        store.put_refresh(&self.refresh_row(&issued, family, now))?;
        Ok(issued)
    }

    /// [`create_local_link`].
    pub fn create_local_link(
        &self,
        store: &dyn AuthStore,
        now: u64,
    ) -> Result<Secret<String>, StoreError> {
        create_local_link(store, now)
    }

    /// Redeem a local access link once for the owner's tokens. On a store with no owner this
    /// creates the local owner (no identity), see [`AuthStore::redeem_local_link`].
    pub fn redeem_local_link(
        &self,
        store: &dyn AuthStore,
        token: &str,
        now: u64,
    ) -> Result<Issued, Refusal> {
        let candidate = NewUser {
            id: UserId::generate(),
            display_name: "owner".to_owned(),
            role: Role::Owner,
            created_at: now,
        };
        let user = store.redeem_local_link(&TokenHash::hash_of(token), now, &candidate)?;
        Ok(self.sign_in(store, &user, now)?)
    }

    /// Rotate the refresh token `cookie` names and issue new tokens in its family. A removed
    /// user, an unknown or expired token is refused; a revoked one is a replay and its family
    /// is revoked (FR-008). Two concurrent calls with one token: the store's atomic rotation
    /// lets one win, and the other is that replay (FR-014).
    pub fn refresh(
        &self,
        store: &dyn AuthStore,
        cookie: &str,
        now: u64,
    ) -> Result<Issued, Refusal> {
        let old = TokenHash::hash_of(cookie);
        let stored = store.refresh(&old)?.ok_or(Refusal::Refused)?;
        let active = store
            .user(&stored.user)?
            .is_some_and(|user| user.removed_at.is_none());
        if !active {
            return Err(Refusal::Refused);
        }
        let issued = self.issue(&stored.user, now)?;
        let new = self.refresh_row(&issued, stored.family.clone(), now);
        match store.rotate_refresh(&old, &new, now) {
            Ok(()) => Ok(issued),
            Err(StoreError::Refused { .. }) => {
                let replayed = store
                    .refresh(&old)?
                    .is_some_and(|token| token.revoked_at.is_some());
                if replayed {
                    Err(Refusal::Replay(stored.user))
                } else {
                    Err(Refusal::Refused)
                }
            }
            Err(other) => Err(Refusal::Store(other)),
        }
    }

    /// Revoke the sign-in chain `cookie` belongs to; the user it was, when it was known.
    pub fn logout(
        &self,
        store: &dyn AuthStore,
        cookie: &str,
        now: u64,
    ) -> Result<Option<UserId>, StoreError> {
        let Some(stored) = store.refresh(&TokenHash::hash_of(cookie))? else {
            return Ok(None);
        };
        store.revoke_family(&stored.family, now)?;
        Ok(Some(stored.user))
    }

    fn issue(&self, user: &UserId, now: u64) -> Result<Issued, StoreError> {
        let claims = Claims::new(user.as_str(), now, self.access_ttl);
        Ok(Issued {
            access_token: self.keys.sign(&claims),
            expires_in: self.access_ttl,
            refresh_token: random_token()?,
            refresh_max_age: self.refresh_ttl,
            user: user.clone(),
        })
    }

    fn refresh_row(&self, issued: &Issued, family: String, now: u64) -> RefreshToken {
        RefreshToken {
            hash: TokenHash::hash_of(issued.refresh_token.expose()),
            user: issued.user.clone(),
            family,
            issued_at: now,
            expires_at: now + self.refresh_ttl,
            revoked_at: None,
        }
    }
}

/// How long a bootstrap code is valid after it was set (FR-013).
pub const BOOTSTRAP_TTL_SECS: u64 = 24 * 3600;

/// Who a provider says signed in (#1733, FR-004): the id the identity is keyed on and the email
/// it reported. Nothing here is a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderIdentity {
    /// The provider.
    pub provider: Provider,
    /// GitHub's numeric user id, Google's `sub`.
    pub subject: String,
    /// The email the provider reported.
    pub email: Option<String>,
    /// Whether the provider verified that email.
    pub email_verified: bool,
    /// A name for lists (the GitHub login, the Google name); never used to match.
    pub display_name: String,
}

/// Why `decide` refused; for the audit entry only, the caller answers "refused" whatever it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefuseWhy {
    /// No user, and no usable credential presented.
    Uninvited,
    /// The invite is unknown, redeemed or expired.
    InviteUnusable,
    /// The invite's email is not the provider's verified email (FR-010).
    EmailMismatch,
    /// Another sign-in claimed the invite or the bootstrap code first.
    Lost,
}

impl RefuseWhy {
    fn as_str(self) -> &'static str {
        match self {
            Self::Uninvited => "uninvited",
            Self::InviteUnusable => "invite unusable",
            Self::EmailMismatch => "invite email mismatch",
            Self::Lost => "credential already claimed",
        }
    }
}

/// What a provider sign-in comes to (D-Sign-in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The identity is linked to an active user.
    Existing(UserId),
    /// An invite created the user and linked the identity.
    Invited(UserId, Role),
    /// The bootstrap code made the identity the first owner.
    Bootstrap(UserId),
    /// Refused: nothing was stored except the audit entry.
    Refused(RefuseWhy),
}

impl Outcome {
    /// The user that signed in, unless refused.
    pub fn user(&self) -> Option<&UserId> {
        match self {
            Self::Existing(user) | Self::Invited(user, _) | Self::Bootstrap(user) => Some(user),
            Self::Refused(_) => None,
        }
    }
}

/// Decide a provider sign-in (FR-009..011, FR-013, FR-018, FR-021): an identity already linked
/// signs in; else the presented credential is tried as the bootstrap code (only while no owner
/// exists, within its 24 h) and then as an invite token (pending, unexpired, and when it names an
/// email, the provider's verified email equal to it, case-insensitive); else refused. Every check
/// is a read until it passed: only then one store transaction claims the credential, creates the
/// user and links the identity, so a refusal or a lost race leaves no row. An unlinked identity
/// whose email matches an existing user is not linked to that user: it is just uninvited. Each
/// outcome writes one audit entry without the presented value.
pub fn decide(
    store: &dyn AuthStore,
    audit: &dyn AuditStore,
    identity: &ProviderIdentity,
    presented: Option<&TokenHash>,
    now: u64,
) -> Result<Outcome, StoreError> {
    let outcome = decide_quietly(store, identity, presented, now)?;
    let provider = identity.provider.as_str();
    let (actor, action, detail) = match &outcome {
        Outcome::Existing(user) => (user.as_str(), "signin", "existing user"),
        Outcome::Invited(user, _) => (user.as_str(), "signin", "invite redeemed"),
        Outcome::Bootstrap(user) => (user.as_str(), "signin", "bootstrap code used: owner"),
        Outcome::Refused(why) => ("anonymous", "signin_refused", why.as_str()),
    };
    let entry = NewAuditEntry::new(now, actor, action, provider, detail)?;
    audit.append(&entry)?;
    Ok(outcome)
}

fn decide_quietly(
    store: &dyn AuthStore,
    identity: &ProviderIdentity,
    presented: Option<&TokenHash>,
    now: u64,
) -> Result<Outcome, StoreError> {
    if let Some(user) = store.user_by_identity(identity.provider, &identity.subject)? {
        return Ok(Outcome::Existing(user.id));
    }
    let Some(hash) = presented else {
        return Ok(Outcome::Refused(RefuseWhy::Uninvited));
    };
    let new_user = |role| NewUser {
        id: UserId::generate(),
        display_name: identity.display_name.clone(),
        role,
        created_at: now,
    };
    let linked = |user: &NewUser| Identity {
        provider: identity.provider,
        subject: identity.subject.clone(),
        user: user.id.clone(),
        email: identity.email.clone(),
        email_verified: identity.email_verified,
    };
    let claimed = |result: Result<(), ClaimError>| match result {
        Ok(()) => Ok(true),
        Err(ClaimError::AlreadyRedeemed) => Ok(false),
        Err(ClaimError::Store(e)) => Err(e),
    };
    let set_after = now.saturating_sub(BOOTSTRAP_TTL_SECS);
    let bootstrap_live = store.bootstrap()?.is_some_and(|b| {
        &b.code_hash == hash && b.consumed_at.is_none() && b.created_at > set_after
    });
    if bootstrap_live && !has_owner(store)? {
        let user = new_user(Role::Owner);
        let result =
            store.consume_bootstrap_creating_owner(hash, &user, &linked(&user), now, set_after);
        return Ok(if claimed(result)? {
            Outcome::Bootstrap(user.id)
        } else {
            Outcome::Refused(RefuseWhy::Lost)
        });
    }
    let Some(invite) = store.invite_by_hash(hash)? else {
        return Ok(Outcome::Refused(RefuseWhy::Uninvited));
    };
    if invite.redeemed_at.is_some() || now >= invite.expires_at {
        return Ok(Outcome::Refused(RefuseWhy::InviteUnusable));
    }
    if let Some(wanted) = &invite.email {
        let matches = identity.email_verified
            && identity
                .email
                .as_deref()
                .is_some_and(|email| email.eq_ignore_ascii_case(wanted));
        if !matches {
            return Ok(Outcome::Refused(RefuseWhy::EmailMismatch));
        }
    }
    let user = new_user(invite.role);
    let result = store
        .redeem_invite_creating(hash, &user, &linked(&user), now)
        .map(|_| ());
    Ok(if claimed(result)? {
        Outcome::Invited(user.id, invite.role)
    } else {
        Outcome::Refused(RefuseWhy::Lost)
    })
}

/// Whether an active owner exists.
pub fn has_owner(store: &dyn AuthStore) -> Result<bool, StoreError> {
    Ok(store.users()?.iter().any(|user| user.role == Role::Owner))
}

/// What arming the bootstrap code at start-up did (FR-013, US4).
#[derive(Debug)]
pub enum Armed {
    /// An owner exists: no code is set, generated or logged.
    OwnerExists,
    /// The code from the mounted Secret file is the live one (only its hash is stored).
    FromFile,
    /// A code generated now: show it once, as the one marked log line, and never again.
    Generated(Secret<String>),
    /// A generated code from an earlier start is still live: nothing new to show.
    StillLive,
    /// The code was consumed but no owner exists any more; only the offline reset (M4) helps.
    Consumed,
}

/// Arm the bootstrap code at start-up: nothing while an owner exists; else the code of the Secret
/// file `from_file` (kept as set when it is the same live code, so a restart does not extend its
/// 24 h); else a generated one, unless an earlier generated code is still live.
pub fn arm_bootstrap(
    store: &dyn AuthStore,
    from_file: Option<&str>,
    now: u64,
) -> Result<Armed, StoreError> {
    if has_owner(store)? {
        return Ok(Armed::OwnerExists);
    }
    let current = store.bootstrap()?;
    if current.as_ref().is_some_and(|b| b.consumed_at.is_some()) {
        return Ok(Armed::Consumed);
    }
    let live = current
        .filter(|b| b.created_at + BOOTSTRAP_TTL_SECS > now)
        .map(|b| b.code_hash);
    if let Some(code) = from_file {
        let hash = TokenHash::hash_of(code.trim());
        if live.as_ref() != Some(&hash) {
            store.set_bootstrap(&hash, now)?;
        }
        return Ok(Armed::FromFile);
    }
    if live.is_some() {
        return Ok(Armed::StillLive);
    }
    let code = bootstrap_code()?;
    store.set_bootstrap(&TokenHash::hash_of(code.expose()), now)?;
    Ok(Armed::Generated(code))
}

/// A new bootstrap code: 160 random bits, RFC 4648 base32 without padding (32 characters).
pub fn bootstrap_code() -> Result<Secret<String>, StoreError> {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut bytes = [0u8; 20];
    getrandom::fill(&mut bytes).map_err(|_| StoreError::Refused {
        reason: "no random bytes".to_owned(),
    })?;
    let mut out = String::with_capacity(32);
    for chunk in bytes.chunks(5) {
        let word = chunk
            .iter()
            .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
        for shift in (0..8).rev() {
            out.push(char::from(ALPHABET[((word >> (shift * 5)) & 31) as usize]));
        }
    }
    Ok(Secret::new(out))
}

/// Create an invite (FR-010, T049): a random token, stored only as its hash, with `role` and an
/// optional `email`, valid `ttl` seconds. The token is returned once, to be shown or sent as a
/// link. The owner operation of M4 and the e2e hook both call this.
pub fn create_invite(
    store: &dyn AuthStore,
    created_by: &UserId,
    role: Role,
    email: Option<String>,
    ttl: u64,
    now: u64,
) -> Result<Secret<String>, StoreError> {
    let token = random_token()?;
    store.create_invite(&NewInvite {
        id: uuid::Uuid::new_v4().to_string(),
        token_hash: TokenHash::hash_of(token.expose()),
        role,
        email,
        created_by: created_by.clone(),
        created_at: now,
        expires_at: now + ttl,
    })?;
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestrator::auth::MemoryAuthStore;
    use crate::orchestrator::record::TenantId;

    fn setup() -> (TokenIssuer, MemoryAuthStore) {
        let keys = KeySet::generate().unwrap().1;
        (
            TokenIssuer::new(keys, 900, 3600),
            MemoryAuthStore::new(TenantId::new(None)),
        )
    }

    fn signed_in(issuer: &TokenIssuer, store: &MemoryAuthStore) -> Issued {
        let link = issuer.create_local_link(store, 100).unwrap();
        issuer.redeem_local_link(store, link.expose(), 110).unwrap()
    }

    #[test]
    fn a_link_signs_the_owner_in_with_a_verifiable_token_and_a_refresh_token() {
        let (issuer, store) = setup();
        let issued = signed_in(&issuer, &store);
        let claims = issuer.verify(&issued.access_token, 111).unwrap();
        assert_eq!(claims.sub, issued.user.as_str());
        assert_eq!(issued.expires_in, 900);
        assert_eq!(issued.refresh_max_age, 3600);
        let user = store.user(&issued.user).unwrap().unwrap();
        assert_eq!(user.role, Role::Owner);
        let hash = TokenHash::hash_of(issued.refresh_token.expose());
        assert!(store.refresh(&hash).unwrap().is_some());
    }

    #[test]
    fn a_link_works_once_and_expires() {
        let (issuer, store) = setup();
        let link = issuer.create_local_link(&store, 100).unwrap();
        assert!(issuer.redeem_local_link(&store, link.expose(), 110).is_ok());
        assert!(matches!(
            issuer.redeem_local_link(&store, link.expose(), 111),
            Err(Refusal::Refused)
        ));
        let late = issuer.create_local_link(&store, 100).unwrap();
        assert!(matches!(
            issuer.redeem_local_link(&store, late.expose(), 100 + LOCAL_LINK_TTL_SECS),
            Err(Refusal::Refused)
        ));
    }

    #[test]
    fn a_refresh_rotates_and_the_old_token_then_revokes_its_family() {
        let (issuer, store) = setup();
        let first = signed_in(&issuer, &store);
        let second = issuer
            .refresh(&store, first.refresh_token.expose(), 200)
            .unwrap();
        assert_ne!(first.refresh_token.expose(), second.refresh_token.expose());
        assert!(matches!(
            issuer.refresh(&store, first.refresh_token.expose(), 201),
            Err(Refusal::Replay(_))
        ));
        // The replay revoked the family: the newest token is dead too.
        assert!(matches!(
            issuer.refresh(&store, second.refresh_token.expose(), 202),
            Err(Refusal::Replay(_) | Refusal::Refused)
        ));
    }

    #[test]
    fn a_replay_leaves_another_family_alone() {
        let (issuer, store) = setup();
        let one = signed_in(&issuer, &store);
        let other = issuer.sign_in(&store, &one.user, 120).unwrap();
        issuer
            .refresh(&store, one.refresh_token.expose(), 200)
            .unwrap();
        assert!(issuer
            .refresh(&store, one.refresh_token.expose(), 201)
            .is_err());
        assert!(issuer
            .refresh(&store, other.refresh_token.expose(), 202)
            .is_ok());
    }

    #[test]
    fn an_unknown_expired_or_removed_users_refresh_is_refused() {
        let (issuer, store) = setup();
        assert!(matches!(
            issuer.refresh(&store, "nope", 200),
            Err(Refusal::Refused)
        ));
        let issued = signed_in(&issuer, &store);
        assert!(matches!(
            issuer.refresh(&store, issued.refresh_token.expose(), 110 + 3600),
            Err(Refusal::Refused)
        ));
        store.remove_user(&issued.user, 150).unwrap();
        assert!(matches!(
            issuer.refresh(&store, issued.refresh_token.expose(), 160),
            Err(Refusal::Refused)
        ));
    }

    #[test]
    fn logout_revokes_the_family() {
        let (issuer, store) = setup();
        let issued = signed_in(&issuer, &store);
        assert!(issuer
            .logout(&store, issued.refresh_token.expose(), 200)
            .unwrap()
            .is_some());
        assert!(issuer
            .refresh(&store, issued.refresh_token.expose(), 201)
            .is_err());
        assert!(issuer.logout(&store, "nope", 202).unwrap().is_none());
    }

    #[test]
    fn debug_of_issued_hides_the_refresh_token() {
        let (issuer, store) = setup();
        let issued = signed_in(&issuer, &store);
        assert!(!format!("{issued:?}").contains(issued.refresh_token.expose()));
    }

    #[test]
    fn two_refreshes_of_one_token_leave_exactly_one_winner() {
        let (issuer, store) = setup();
        let issuer = std::sync::Arc::new(issuer);
        let first = signed_in(&issuer, &store);
        let cookie = first.refresh_token.expose().clone();
        let wins: usize = (0..2)
            .map(|_| {
                let (issuer, store, cookie) = (issuer.clone(), store.clone(), cookie.clone());
                std::thread::spawn(move || issuer.refresh(&store, &cookie, 200).is_ok())
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| usize::from(handle.join().unwrap()))
            .sum();
        assert_eq!(wins, 1);
    }
}

/// T020: the `decide` truth table and the races of FR-011 and SC-004.
#[cfg(test)]
mod decide_tests {
    use std::sync::Arc;

    use super::*;
    use crate::orchestrator::audit::MemoryAuditStore;
    use crate::orchestrator::auth::MemoryAuthStore;
    use crate::orchestrator::record::TenantId;

    const NOW: u64 = 10_000;

    fn stores() -> (MemoryAuthStore, MemoryAuditStore) {
        (
            MemoryAuthStore::new(TenantId::default()),
            MemoryAuditStore::new(TenantId::default()),
        )
    }

    fn person(provider: Provider, subject: &str, email: &str, verified: bool) -> ProviderIdentity {
        ProviderIdentity {
            provider,
            subject: subject.to_owned(),
            email: Some(email.to_owned()),
            email_verified: verified,
            display_name: subject.to_owned(),
        }
    }

    fn owner(store: &MemoryAuthStore) -> UserId {
        let id = UserId::new("owner").unwrap();
        store
            .create_user(&NewUser {
                id: id.clone(),
                display_name: "owner".into(),
                role: Role::Owner,
                created_at: 1,
            })
            .unwrap();
        id
    }

    fn invite(store: &MemoryAuthStore, email: Option<&str>) -> TokenHash {
        let by = UserId::new("owner").unwrap();
        let token = create_invite(
            store,
            &by,
            Role::Operator,
            email.map(str::to_owned),
            600,
            NOW,
        )
        .unwrap();
        TokenHash::hash_of(token.expose())
    }

    /// Users, for "nothing was stored"; each case checks the identity it used on its own.
    fn rows(store: &MemoryAuthStore) -> usize {
        store.users().unwrap().len()
    }

    fn actions(audit: &MemoryAuditStore) -> Vec<(String, String)> {
        audit
            .recent(100, None)
            .unwrap()
            .into_iter()
            .map(|e| (e.action, e.detail))
            .collect()
    }

    #[test]
    fn an_uninvited_identity_is_refused_leaves_no_row_and_one_audit_entry() {
        let (store, audit) = stores();
        let who = person(Provider::GitHub, "42", "a@x.test", true);
        let outcome = decide(&store, &audit, &who, None, NOW).unwrap();
        assert_eq!(outcome, Outcome::Refused(RefuseWhy::Uninvited));
        assert_eq!(rows(&store), 0);
        assert!(store
            .user_by_identity(Provider::GitHub, "42")
            .unwrap()
            .is_none());
        assert_eq!(
            actions(&audit),
            vec![("signin_refused".to_owned(), "uninvited".to_owned())]
        );
        let unknown = TokenHash::hash_of("no such invite");
        assert_eq!(
            decide(&store, &audit, &who, Some(&unknown), NOW).unwrap(),
            Outcome::Refused(RefuseWhy::Uninvited)
        );
        assert_eq!(rows(&store), 0);
    }

    #[test]
    fn an_open_invite_creates_the_user_with_its_role_and_links_the_identity_once() {
        let (store, audit) = stores();
        owner(&store);
        let hash = invite(&store, None);
        let who = person(Provider::GitHub, "42", "a@x.test", false);
        let Outcome::Invited(user, role) = decide(&store, &audit, &who, Some(&hash), NOW).unwrap()
        else {
            panic!("invited");
        };
        assert_eq!(role, Role::Operator);
        assert_eq!(store.user(&user).unwrap().unwrap().role, Role::Operator);
        assert_eq!(
            store
                .user_by_identity(Provider::GitHub, "42")
                .unwrap()
                .unwrap()
                .id,
            user
        );
        // The same identity again needs no invite; another identity cannot reuse it.
        assert_eq!(
            decide(&store, &audit, &who, None, NOW + 1).unwrap(),
            Outcome::Existing(user)
        );
        let other = person(Provider::GitHub, "43", "b@x.test", true);
        assert_eq!(
            decide(&store, &audit, &other, Some(&hash), NOW + 2).unwrap(),
            Outcome::Refused(RefuseWhy::InviteUnusable)
        );
        assert_eq!(rows(&store), 2);
    }

    #[test]
    fn an_addressed_invite_needs_the_verified_equal_email_and_stays_pending_otherwise() {
        let (store, audit) = stores();
        owner(&store);
        let hash = invite(&store, Some("Ann@Example.test"));
        for who in [
            person(Provider::Google, "g1", "ann@example.test", false),
            person(Provider::Google, "g1", "bob@example.test", true),
            ProviderIdentity {
                email: None,
                ..person(Provider::Google, "g1", "", true)
            },
        ] {
            assert_eq!(
                decide(&store, &audit, &who, Some(&hash), NOW).unwrap(),
                Outcome::Refused(RefuseWhy::EmailMismatch)
            );
        }
        assert_eq!(rows(&store), 1);
        assert!(store
            .invite_by_hash(&hash)
            .unwrap()
            .unwrap()
            .redeemed_at
            .is_none());
        let good = person(Provider::Google, "g1", "ann@example.test", true);
        assert!(matches!(
            decide(&store, &audit, &good, Some(&hash), NOW).unwrap(),
            Outcome::Invited(_, Role::Operator)
        ));
    }

    #[test]
    fn a_removed_person_can_be_invited_back_with_the_same_identity() {
        let (store, audit) = stores();
        owner(&store);
        let who = person(Provider::GitHub, "42", "a@x.test", true);
        let first = invite(&store, None);
        let Outcome::Invited(old, _) = decide(&store, &audit, &who, Some(&first), NOW).unwrap()
        else {
            panic!("invited");
        };
        store.remove_user(&old, NOW + 1).unwrap();
        assert_eq!(
            decide(&store, &audit, &who, None, NOW + 2).unwrap(),
            Outcome::Refused(RefuseWhy::Uninvited)
        );
        let again = invite(&store, None);
        let Outcome::Invited(new, _) = decide(&store, &audit, &who, Some(&again), NOW + 3).unwrap()
        else {
            panic!("invited back");
        };
        assert_ne!(new, old);
        assert_eq!(
            store
                .user_by_identity(Provider::GitHub, "42")
                .unwrap()
                .unwrap()
                .id,
            new
        );
    }

    #[test]
    fn an_expired_invite_is_refused() {
        let (store, audit) = stores();
        owner(&store);
        let hash = invite(&store, None);
        let who = person(Provider::GitHub, "42", "a@x.test", true);
        assert_eq!(
            decide(&store, &audit, &who, Some(&hash), NOW + 600).unwrap(),
            Outcome::Refused(RefuseWhy::InviteUnusable)
        );
        assert_eq!(rows(&store), 1);
    }

    #[test]
    fn an_unlinked_identity_with_an_existing_users_email_is_refused_and_not_linked() {
        let (store, audit) = stores();
        let id = owner(&store);
        store
            .link_identity(&Identity {
                provider: Provider::GitHub,
                subject: "1".into(),
                user: id,
                email: Some("own@x.test".into()),
                email_verified: true,
            })
            .unwrap();
        let same_email = person(Provider::Google, "g9", "own@x.test", true);
        assert_eq!(
            decide(&store, &audit, &same_email, None, NOW).unwrap(),
            Outcome::Refused(RefuseWhy::Uninvited)
        );
        assert!(store
            .user_by_identity(Provider::Google, "g9")
            .unwrap()
            .is_none());
        assert_eq!(rows(&store), 1);
    }

    #[test]
    fn the_bootstrap_code_makes_the_first_owner_once_and_expires() {
        let (store, audit) = stores();
        let Armed::Generated(code) = arm_bootstrap(&store, None, NOW).unwrap() else {
            panic!("generated");
        };
        assert_eq!(code.expose().len(), 32);
        let hash = TokenHash::hash_of(code.expose());
        let who = person(Provider::GitHub, "1", "o@x.test", true);
        let Outcome::Bootstrap(user) = decide(&store, &audit, &who, Some(&hash), NOW + 1).unwrap()
        else {
            panic!("bootstrap");
        };
        assert_eq!(store.user(&user).unwrap().unwrap().role, Role::Owner);
        let second = person(Provider::GitHub, "2", "p@x.test", true);
        assert!(matches!(
            decide(&store, &audit, &second, Some(&hash), NOW + 2).unwrap(),
            Outcome::Refused(_)
        ));
        assert!(matches!(
            arm_bootstrap(&store, None, NOW + 3).unwrap(),
            Armed::OwnerExists
        ));
        let (store, audit) = stores();
        let Armed::Generated(code) = arm_bootstrap(&store, None, NOW).unwrap() else {
            panic!("generated");
        };
        let hash = TokenHash::hash_of(code.expose());
        assert!(matches!(
            decide(&store, &audit, &who, Some(&hash), NOW + BOOTSTRAP_TTL_SECS).unwrap(),
            Outcome::Refused(_)
        ));
        assert_eq!(rows(&store), 0);
    }

    #[test]
    fn arming_keeps_a_live_code_takes_the_file_and_never_shows_a_code_twice() {
        let (store, _) = stores();
        assert!(matches!(
            arm_bootstrap(&store, None, NOW).unwrap(),
            Armed::Generated(_)
        ));
        assert!(matches!(
            arm_bootstrap(&store, None, NOW + 5).unwrap(),
            Armed::StillLive
        ));
        assert!(matches!(
            arm_bootstrap(&store, Some("from-secret\n"), NOW + 6).unwrap(),
            Armed::FromFile
        ));
        let set = store.bootstrap().unwrap().unwrap();
        assert_eq!(set.code_hash, TokenHash::hash_of("from-secret"));
        // The same file again keeps its time: a restart does not extend the 24 h.
        arm_bootstrap(&store, Some("from-secret"), NOW + 100).unwrap();
        assert_eq!(store.bootstrap().unwrap().unwrap().created_at, NOW + 6);
        // Once expired, a restart without a file generates a fresh one.
        assert!(matches!(
            arm_bootstrap(&store, None, NOW + 6 + BOOTSTRAP_TTL_SECS).unwrap(),
            Armed::Generated(_)
        ));
    }

    fn race(store: &MemoryAuthStore, hash: &TokenHash) -> usize {
        let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
        (0..20)
            .map(|i| {
                let (store, audit, hash) = (store.clone(), Arc::clone(&audit), hash.clone());
                std::thread::spawn(move || {
                    let who = person(Provider::GitHub, &format!("s{i}"), "r@x.test", true);
                    decide(&store, audit.as_ref(), &who, Some(&hash), NOW)
                        .unwrap()
                        .user()
                        .is_some()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| usize::from(handle.join().unwrap()))
            .sum()
    }

    #[test]
    fn twenty_concurrent_redeems_of_one_invite_give_one_user() {
        let (store, _) = stores();
        owner(&store);
        let hash = invite(&store, None);
        assert_eq!(race(&store, &hash), 1);
        assert_eq!(rows(&store), 2);
    }

    #[test]
    fn twenty_concurrent_bootstrap_attempts_give_one_owner() {
        let (store, _) = stores();
        let Armed::Generated(code) = arm_bootstrap(&store, None, NOW).unwrap() else {
            panic!("generated");
        };
        assert_eq!(race(&store, &TokenHash::hash_of(code.expose())), 1);
        assert_eq!(rows(&store), 1);
    }
}
