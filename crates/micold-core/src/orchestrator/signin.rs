//! Issuing and renewing sign-ins (#1733): the one [`TokenIssuer`] every way of signing in goes
//! through. It makes the EdDSA access token and the rotating refresh token (stored as a hash,
//! FR-008), rotates a refresh token and revokes the family of a replayed one (FR-008, FR-014),
//! logs out, and turns a one-time local access link into the owner's tokens (FR-015). No I/O
//! beyond the [`AuthStore`]: the time is passed in.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;

use super::auth::{AuthStore, NewUser, RefreshToken, Role, TokenHash, UserId};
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
