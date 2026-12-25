//! Who a socket is (#1733, FR-001..003): the [`Principal`] a socket acts as, the
//! [`Authenticator`] that turns the first frame's access token into one, and the revalidation
//! that reads the user's current role at every message. The role is never in the token and never
//! a default: a socket without a [`Principal`] cannot exist (`ws.rs` closes it 4401).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::access::auth::{AuthStore, Role, UserId};
use micold_core::access::signin::TokenIssuer;
use tokio::sync::broadcast;

/// The close code of a socket that is not (or no longer) authenticated.
pub const CLOSE_UNAUTHENTICATED: u16 = 4401;
/// The close code of a socket that sent no first frame in time.
pub const CLOSE_AUTH_TIMEOUT: u16 = 4408;
/// How long a user snapshot is reused before the store is read again (research R6).
pub const SNAPSHOT_TTL: Duration = Duration::from_secs(1);

/// What a socket acts as, fixed when its first frame was accepted. The role is the one at
/// connect time, for the `auth_ok` reply; every request reads the current one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    /// The signed-in user.
    pub user: UserId,
    /// The name shown in lists.
    pub name: String,
    /// The role at connect.
    pub role: Role,
    /// When the access token expires, Unix seconds.
    pub token_exp: u64,
}

/// A user as the socket sees them now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The role now.
    pub role: Role,
    /// The name now.
    pub name: String,
}

/// A change to who may do what, published by the operations that make it (removal, role change).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthEvent {
    /// The user's role or name changed: the next message reads it afresh.
    Changed(UserId),
    /// The user was removed or their sessions revoked: their sockets close.
    Removed(UserId),
}

/// Authenticates sockets.
pub trait Authenticator: std::fmt::Debug + Send + Sync {
    /// The principal for the access `token` of a first frame, none for anything not valid now.
    fn authenticate<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Option<Principal>>;
    /// The user now; none when removed or unknown.
    fn current<'a>(&'a self, user: &'a UserId) -> BoxFuture<'a, Option<Snapshot>>;
    /// Changes to who may do what.
    fn subscribe(&self) -> broadcast::Receiver<AuthEvent>;
    /// Unix seconds now.
    fn now(&self) -> u64;
}

/// Refuses every token: what a listener has until a real authenticator is given (fail closed).
#[derive(Debug)]
pub struct DenyAll {
    events: broadcast::Sender<AuthEvent>,
}

impl Default for DenyAll {
    fn default() -> Self {
        Self {
            events: broadcast::channel(1).0,
        }
    }
}

impl Authenticator for DenyAll {
    fn authenticate<'a>(&'a self, _token: &'a str) -> BoxFuture<'a, Option<Principal>> {
        async { None }.boxed()
    }

    fn current<'a>(&'a self, _user: &'a UserId) -> BoxFuture<'a, Option<Snapshot>> {
        async { None }.boxed()
    }

    fn subscribe(&self) -> broadcast::Receiver<AuthEvent> {
        self.events.subscribe()
    }

    fn now(&self) -> u64 {
        unix_now()
    }
}

/// Unix seconds now.
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Checks the orchestrator's own access tokens against the store.
pub struct TokenAuthenticator {
    issuer: Arc<TokenIssuer>,
    store: Arc<dyn AuthStore>,
    events: broadcast::Sender<AuthEvent>,
    cache: Mutex<HashMap<UserId, (Instant, Option<Snapshot>)>>,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl std::fmt::Debug for TokenAuthenticator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenAuthenticator")
            .field("issuer", &self.issuer)
            .finish_non_exhaustive()
    }
}

impl TokenAuthenticator {
    /// An authenticator over `store`, verifying with `issuer`, reading time from `clock`.
    pub fn new(
        issuer: Arc<TokenIssuer>,
        store: Arc<dyn AuthStore>,
        clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    ) -> Self {
        Self {
            issuer,
            store,
            events: broadcast::channel(64).0,
            cache: Mutex::new(HashMap::new()),
            clock,
        }
    }

    /// Publish a change: the user's snapshot is read afresh and sockets are woken at once
    /// (SC-005, SC-006).
    pub fn publish(&self, event: AuthEvent) {
        let (AuthEvent::Changed(user) | AuthEvent::Removed(user)) = &event;
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(user);
        // No subscriber is not an error.
        let _ = self.events.send(event);
    }

    async fn snapshot(&self, user: &UserId) -> Option<Snapshot> {
        let cached = {
            let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            cache
                .get(user)
                .filter(|(at, _)| at.elapsed() < SNAPSHOT_TTL)
                .map(|(_, snapshot)| snapshot.clone())
        };
        if let Some(snapshot) = cached {
            return snapshot;
        }
        let store = Arc::clone(&self.store);
        let id = user.clone();
        let read = tokio::task::spawn_blocking(move || store.user(&id)).await;
        let snapshot = match read {
            Ok(Ok(row)) => row
                .filter(|user| user.removed_at.is_none())
                .map(|user| Snapshot {
                    role: user.role,
                    name: user.display_name,
                }),
            // The store is down: keep the last answer, else refuse (fail closed).
            _ => {
                let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
                return cache.get(user).and_then(|(_, snapshot)| snapshot.clone());
            }
        };
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(user.clone(), (Instant::now(), snapshot.clone()));
        snapshot
    }
}

impl Authenticator for TokenAuthenticator {
    fn authenticate<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Option<Principal>> {
        async move {
            let claims = self.issuer.verify(token, (self.clock)()).ok()?;
            let user = UserId::new(&claims.sub).ok()?;
            let snapshot = self.snapshot(&user).await?;
            Some(Principal {
                user,
                name: snapshot.name,
                role: snapshot.role,
                token_exp: claims.exp,
            })
        }
        .boxed()
    }

    fn current<'a>(&'a self, user: &'a UserId) -> BoxFuture<'a, Option<Snapshot>> {
        self.snapshot(user).boxed()
    }

    fn subscribe(&self) -> broadcast::Receiver<AuthEvent> {
        self.events.subscribe()
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }
}

/// The token a [`StaticAuthenticator`] accepts.
pub const STATIC_TOKEN: &str = "test";

/// An authenticator for tests: the one token [`STATIC_TOKEN`] signs in user `test-user` with a
/// role the test can change, and removal and role change are published like the real ones.
#[derive(Debug)]
pub struct StaticAuthenticator {
    role: RwLock<Option<Role>>,
    token_exp: AtomicU64,
    events: broadcast::Sender<AuthEvent>,
}

impl StaticAuthenticator {
    /// Signing in as `role`.
    pub fn new(role: Role) -> Arc<Self> {
        Arc::new(Self {
            role: RwLock::new(Some(role)),
            token_exp: AtomicU64::new(u64::MAX),
            events: broadcast::channel(16).0,
        })
    }

    fn user() -> UserId {
        UserId::new("test-user").unwrap_or_else(|_| UserId::generate())
    }

    /// Change the role; the next message of an open socket sees it.
    pub fn set_role(&self, role: Role) {
        *self.role.write().unwrap_or_else(PoisonError::into_inner) = Some(role);
        let _ = self.events.send(AuthEvent::Changed(Self::user()));
    }

    /// Change the role and publish nothing, as another replica's change looks here: an open
    /// socket sees it at its next request or revalidation tick.
    pub fn set_role_unpublished(&self, role: Role) {
        *self.role.write().unwrap_or_else(PoisonError::into_inner) = Some(role);
    }

    /// Remove the user: their sockets close.
    pub fn remove(&self) {
        *self.role.write().unwrap_or_else(PoisonError::into_inner) = None;
        let _ = self.events.send(AuthEvent::Removed(Self::user()));
    }

    /// Make tokens expire at `exp` (Unix seconds).
    pub fn expire_at(&self, exp: u64) {
        self.token_exp.store(exp, Ordering::SeqCst);
    }
}

impl Authenticator for StaticAuthenticator {
    fn authenticate<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Option<Principal>> {
        async move {
            if token != STATIC_TOKEN {
                return None;
            }
            let role = (*self.role.read().unwrap_or_else(PoisonError::into_inner))?;
            Some(Principal {
                user: Self::user(),
                name: "test".to_owned(),
                role,
                token_exp: self.token_exp.load(Ordering::SeqCst),
            })
        }
        .boxed()
    }

    fn current<'a>(&'a self, _user: &'a UserId) -> BoxFuture<'a, Option<Snapshot>> {
        async move {
            let role = (*self.role.read().unwrap_or_else(PoisonError::into_inner))?;
            Some(Snapshot {
                role,
                name: "test".to_owned(),
            })
        }
        .boxed()
    }

    fn subscribe(&self) -> broadcast::Receiver<AuthEvent> {
        self.events.subscribe()
    }

    fn now(&self) -> u64 {
        unix_now()
    }
}

#[cfg(test)]
mod tests {
    use micold_core::access::auth::MemoryAuthStore;
    use micold_core::access::signin::{create_local_link, TokenIssuer};
    use micold_core::access::token::KeySet;
    use micold_core::fleet::record::TenantId;

    use super::*;

    fn real() -> (
        Arc<TokenAuthenticator>,
        Arc<MemoryAuthStore>,
        Arc<TokenIssuer>,
    ) {
        let store = Arc::new(MemoryAuthStore::new(TenantId::default()));
        let issuer = Arc::new(TokenIssuer::new(KeySet::generate().unwrap().1, 900, 3600));
        let auth = Arc::new(TokenAuthenticator::new(
            Arc::clone(&issuer),
            Arc::clone(&store) as Arc<dyn AuthStore>,
            Arc::new(unix_now),
        ));
        (auth, store, issuer)
    }

    fn sign_in(
        store: &MemoryAuthStore,
        issuer: &TokenIssuer,
    ) -> micold_core::access::signin::Issued {
        let link = create_local_link(store, unix_now()).unwrap();
        issuer
            .redeem_local_link(store, link.expose(), unix_now())
            .unwrap()
    }

    #[tokio::test]
    async fn a_valid_token_of_an_active_user_gives_a_principal_with_the_users_role() {
        let (auth, store, issuer) = real();
        let issued = sign_in(&store, &issuer);
        let principal = auth.authenticate(&issued.access_token).await.unwrap();
        assert_eq!((principal.user, principal.role), (issued.user, Role::Owner));
    }

    #[tokio::test]
    async fn garbage_foreign_and_removed_users_tokens_give_nothing() {
        let (auth, store, issuer) = real();
        assert!(auth.authenticate("garbage").await.is_none());
        let foreign = TokenIssuer::new(KeySet::generate().unwrap().1, 900, 3600);
        let other = sign_in(&MemoryAuthStore::new(TenantId::default()), &foreign);
        assert!(auth.authenticate(&other.access_token).await.is_none());
        let issued = sign_in(&store, &issuer);
        store.remove_user(&issued.user, unix_now()).unwrap();
        auth.publish(AuthEvent::Removed(issued.user.clone()));
        assert!(auth.authenticate(&issued.access_token).await.is_none());
    }

    #[tokio::test]
    async fn a_role_change_is_seen_after_publish_and_after_the_snapshot_ttl() {
        let (auth, store, issuer) = real();
        let issued = sign_in(&store, &issuer);
        assert_eq!(auth.current(&issued.user).await.unwrap().role, Role::Owner);
        store.set_role(&issued.user, Role::Viewer).unwrap();
        // Cached for a second; a published change reads afresh at once.
        assert_eq!(auth.current(&issued.user).await.unwrap().role, Role::Owner);
        let mut events = auth.subscribe();
        auth.publish(AuthEvent::Changed(issued.user.clone()));
        assert_eq!(auth.current(&issued.user).await.unwrap().role, Role::Viewer);
        assert_eq!(
            events.recv().await.unwrap(),
            AuthEvent::Changed(issued.user)
        );
    }

    #[tokio::test]
    async fn a_store_failure_keeps_the_last_snapshot_and_without_one_refuses() {
        let (auth, store, issuer) = real();
        let issued = sign_in(&store, &issuer);
        assert!(auth.current(&issued.user).await.is_some());
        store.fail(true);
        auth.cache.lock().unwrap().clear();
        assert!(auth.current(&issued.user).await.is_none());
    }

    #[tokio::test]
    async fn the_static_authenticator_accepts_its_one_token_and_follows_role_changes() {
        let auth = StaticAuthenticator::new(Role::Operator);
        assert!(auth.authenticate("other").await.is_none());
        let principal = auth.authenticate(STATIC_TOKEN).await.unwrap();
        auth.set_role(Role::Viewer);
        assert_eq!(
            auth.current(&principal.user).await.unwrap().role,
            Role::Viewer
        );
        auth.remove();
        assert!(auth.current(&principal.user).await.is_none());
        assert!(DenyAll::default()
            .authenticate(STATIC_TOKEN)
            .await
            .is_none());
    }
}
