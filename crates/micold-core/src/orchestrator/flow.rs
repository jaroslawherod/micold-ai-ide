//! Unfinished provider sign-ins (#1733, FR-005, research R5): the [`SignInFlow`] a `/auth/start`
//! opens, keyed by its unguessable `state`, and the one-time `auth_code` a finished callback hands
//! the client. Both live in memory only, in a bounded [`Pending`] table keyed by the hash of the
//! value the browser carries: a value is taken once, and never after its expiry. No I/O; the time
//! is passed in.

use std::collections::HashMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use sha2::{Digest, Sha256};

use super::auth::{Provider, TokenHash, UserId};
use super::redact::Secret;

/// How long an unfinished sign-in waits for its callback (FR-005, default).
pub const FLOW_TTL_SECS: u64 = 600;
/// How long the client has to redeem its `auth_code`.
pub const AUTH_CODE_TTL_SECS: u64 = 60;
/// How many unfinished entries one table holds at most.
pub const MAX_PENDING: usize = 4096;

/// What a sign-in is for. M2 serves `SignIn`; linking a further identity is #1733 M4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Sign in (or be created by an invite or the bootstrap code).
    SignIn,
    /// Link another identity to the signed-in user (M4).
    Link,
}

/// A sign-in between `/auth/start` and `/auth/callback`.
#[derive(Debug)]
pub struct SignInFlow {
    /// The provider the person was sent to.
    pub provider: Provider,
    /// Where the client wants the `auth_code` (checked against the allow-list at start).
    pub redirect_uri: String,
    /// The client's PKCE challenge (S256), checked at `/auth/token`.
    pub code_challenge: String,
    /// The hash of the invite token or bootstrap code the client presented, if any.
    pub presented: Option<TokenHash>,
    /// What the flow is for.
    pub purpose: Purpose,
    /// For [`Purpose::Link`], the signed-in user the identity is linked to.
    pub link_user: Option<UserId>,
    /// The `nonce` sent to Google, checked in the ID token.
    pub nonce: Secret<String>,
    /// The orchestrator's own PKCE verifier toward the provider.
    pub provider_verifier: Secret<String>,
}

/// A finished sign-in waiting for the client's `/auth/token`.
#[derive(Debug, Clone)]
pub struct Completed {
    /// Who signed in.
    pub user: UserId,
    /// The client's PKCE challenge from the flow.
    pub code_challenge: String,
}

/// A bounded table of one-time entries keyed by the hash of a random value.
#[derive(Debug)]
pub struct Pending<T> {
    entries: HashMap<TokenHash, (u64, T)>,
    max: usize,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self::new(MAX_PENDING)
    }
}

impl<T> Pending<T> {
    /// An empty table holding at most `max` entries.
    pub fn new(max: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max,
        }
    }

    /// Keep `value` under `key` (the raw value the browser carries; only its hash is kept) until
    /// `expires_at`. Expired entries are dropped first; refused (`false`) when the table is still
    /// full, so a flood cannot grow it.
    pub fn insert(&mut self, key: &str, value: T, now: u64, expires_at: u64) -> bool {
        self.entries.retain(|_, (expiry, _)| *expiry > now);
        if self.entries.len() >= self.max {
            return false;
        }
        self.entries
            .insert(TokenHash::hash_of(key), (expires_at, value));
        true
    }

    /// Take the entry under `key` once; none when unknown, taken or expired at `now`.
    pub fn take(&mut self, key: &str, now: u64) -> Option<T> {
        let (expiry, value) = self.entries.remove(&TokenHash::hash_of(key))?;
        (now < expiry).then_some(value)
    }

    /// How many entries are held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether none is held.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The S256 PKCE challenge of `verifier`: base64url(SHA-256(verifier)), no padding (RFC 7636).
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Whether `verifier` answers `challenge`, compared in constant time.
pub fn pkce_matches(verifier: &str, challenge: &str) -> bool {
    let made = pkce_challenge(verifier);
    made.len() == challenge.len()
        && made
            .bytes()
            .zip(challenge.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_taken_once_and_never_after_its_expiry() {
        let mut table = Pending::default();
        assert!(table.insert("state", 7, 100, 110));
        assert_eq!(table.take("state", 105), Some(7));
        assert_eq!(table.take("state", 105), None);
        assert!(table.insert("late", 8, 100, 110));
        assert_eq!(table.take("late", 110), None);
        assert_eq!(table.take("unknown", 100), None);
    }

    #[test]
    fn a_full_table_refuses_until_entries_expire() {
        let mut table = Pending::new(2);
        assert!(table.insert("a", (), 0, 10));
        assert!(table.insert("b", (), 0, 20));
        assert!(!table.insert("c", (), 5, 30));
        assert!(table.insert("c", (), 10, 30), "a expired and made room");
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn the_pkce_challenge_is_rfc_7636_s256() {
        // RFC 7636 appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!(pkce_matches(
            verifier,
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        ));
        assert!(!pkce_matches(
            "other",
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        ));
        assert!(!pkce_matches(verifier, ""));
    }
}
