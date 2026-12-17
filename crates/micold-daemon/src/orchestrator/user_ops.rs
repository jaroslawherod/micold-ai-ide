//! The owner's user operations on `/api/ws` (#1733 M4, FR-012, FR-018, FR-021): the four owner-only
//! requests `invite_create`, `user_set_role`, `user_remove` and `identity_unlink`. The rules and
//! the audit entries live in [`micold_core::orchestrator::users`]; this adapter runs them off the
//! runtime and tells the open sockets (`AuthEvent`), so a removal or role change reaches them at
//! once (SC-005, SC-006). `authz::may_manage_users` is checked by the caller.

use std::sync::Arc;

use micold_core::client_api::messages::{
    CreatedInvite, IdentityRow, InviteRow, ServerBody, ServerMessage, UserRole, UserRow,
};
use micold_core::orchestrator::users;
use micold_core::orchestrator::{
    AuditStore, AuthStore, GuardError, Provider, Role, StoreError, UnlinkError, UserId,
};

use super::authn::{unix_now, AuthEvent, TokenAuthenticator};

/// An invite lives a week unless the owner says otherwise.
pub const DEFAULT_INVITE_TTL_SECS: u64 = 7 * 24 * 3600;
/// The shortest and longest an owner may ask for.
pub const INVITE_TTL_RANGE: std::ops::RangeInclusive<u64> = 60..=30 * 24 * 3600;

/// Why an operation did not happen.
#[derive(Debug, PartialEq, Eq)]
pub enum OpError {
    /// The change would leave no owner (FR-012).
    LastOwner,
    /// No such active user.
    UnknownUser,
    /// The identity is the user's last one (FR-018).
    LastIdentity,
    /// The identity is not linked to the user.
    UnknownIdentity,
    /// The request is malformed: the reason.
    Invalid(&'static str),
    /// The store failed.
    Failed,
}

impl OpError {
    /// The answer to request `id`.
    pub fn to_message(&self, id: u64) -> ServerMessage {
        let (reason, text) = match self {
            Self::LastOwner => ("last_owner", "the only owner cannot be removed or demoted"),
            Self::UnknownUser => ("unknown_user", "there is no such user"),
            Self::LastIdentity => (
                "last_identity",
                "a user keeps at least one sign-in identity",
            ),
            Self::UnknownIdentity => ("unknown_identity", "that identity is not linked to you"),
            Self::Invalid(reason) => (*reason, "the request is not valid"),
            Self::Failed => {
                return ServerMessage::error(
                    Some(id),
                    micold_core::client_api::messages::ErrorCode::Internal,
                    "the user store failed",
                )
            }
        };
        ServerMessage::refused(id, reason, text)
    }
}

impl From<GuardError> for OpError {
    fn from(error: GuardError) -> Self {
        match error {
            GuardError::LastOwner => Self::LastOwner,
            GuardError::Unknown => Self::UnknownUser,
            GuardError::Store(_) => Self::Failed,
        }
    }
}

impl From<UnlinkError> for OpError {
    fn from(error: UnlinkError) -> Self {
        match error {
            UnlinkError::LastIdentity => Self::LastIdentity,
            UnlinkError::Unknown => Self::UnknownIdentity,
            UnlinkError::Store(_) => Self::Failed,
        }
    }
}

impl From<StoreError> for OpError {
    fn from(_: StoreError) -> Self {
        Self::Failed
    }
}

/// The wire role as the store's.
pub fn role_of(role: UserRole) -> Role {
    match role {
        UserRole::Owner => Role::Owner,
        UserRole::Operator => Role::Operator,
        UserRole::Viewer => Role::Viewer,
    }
}

/// The store's role as the wire's: the reverse of [`role_of`].
pub fn wire_role(role: Role) -> UserRole {
    match role {
        Role::Owner => UserRole::Owner,
        Role::Operator => UserRole::Operator,
        Role::Viewer => UserRole::Viewer,
    }
}

/// The user operations over one store.
pub struct UserOps {
    store: Arc<dyn AuthStore>,
    audit: Arc<dyn AuditStore>,
    authenticator: Arc<TokenAuthenticator>,
}

impl std::fmt::Debug for UserOps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserOps").finish_non_exhaustive()
    }
}

impl UserOps {
    /// Operations on `store`, audited to `audit`, announced through `authenticator`.
    pub fn new(
        store: Arc<dyn AuthStore>,
        audit: Arc<dyn AuditStore>,
        authenticator: Arc<TokenAuthenticator>,
    ) -> Self {
        Self {
            store,
            audit,
            authenticator,
        }
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn AuthStore, &dyn AuditStore) -> Result<T, OpError> + Send + 'static,
    ) -> Result<T, OpError> {
        let (store, audit) = (Arc::clone(&self.store), Arc::clone(&self.audit));
        tokio::task::spawn_blocking(move || work(store.as_ref(), audit.as_ref()))
            .await
            .map_err(|_| OpError::Failed)?
    }

    /// `list_users`: every active user with their identities (#1953, FR-001). Only `asker`'s own
    /// identities carry the provider subject; no row carries a secret.
    pub async fn list(&self, asker: &UserId) -> Result<ServerBody, OpError> {
        let asker = asker.clone();
        let rows = self
            .blocking(move |store, _| {
                let (users, identities) = (store.users()?, store.identities()?);
                Ok(users
                    .into_iter()
                    .map(|user| UserRow {
                        identities: identities
                            .iter()
                            .filter(|identity| identity.user == user.id)
                            .map(|identity| IdentityRow {
                                provider: identity.provider.as_str().to_owned(),
                                email: identity.email.clone(),
                                verified: identity.email_verified,
                                subject: (user.id == asker).then(|| identity.subject.clone()),
                            })
                            .collect(),
                        id: user.id.as_str().to_owned(),
                        name: user.display_name,
                        role: wire_role(user.role),
                        created_at: user.created_at,
                    })
                    .collect())
            })
            .await?;
        Ok(ServerBody::Users { rows })
    }

    /// `list_invites`: every invite, newest first, as rows without a token (#1953, FR-002).
    pub async fn invites(&self) -> Result<ServerBody, OpError> {
        let now = unix_now();
        let rows = self
            .blocking(move |store, _| {
                Ok(store
                    .invites()?
                    .iter()
                    .map(|invite| InviteRow::from_invite(invite, now))
                    .collect())
            })
            .await?;
        Ok(ServerBody::Invites { rows })
    }

    /// `invite_create`.
    pub async fn invite(
        &self,
        actor: &UserId,
        role: UserRole,
        email: Option<String>,
        ttl: Option<u64>,
    ) -> Result<ServerBody, OpError> {
        let ttl = ttl.unwrap_or(DEFAULT_INVITE_TTL_SECS);
        if !INVITE_TTL_RANGE.contains(&ttl) {
            return Err(OpError::Invalid("invalid_ttl"));
        }
        let email = email
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        if email
            .as_deref()
            .is_some_and(|text| !text.contains('@') || text.len() > 254)
        {
            return Err(OpError::Invalid("invalid_email"));
        }
        let (actor, now) = (actor.clone(), unix_now());
        let token = self
            .blocking(move |store, audit| {
                Ok(users::invite(
                    store,
                    audit,
                    &actor,
                    role_of(role),
                    email,
                    ttl,
                    now,
                )?)
            })
            .await?;
        Ok(ServerBody::InviteCreated(CreatedInvite {
            token: token.expose().clone(),
            expires_at: now + ttl,
        }))
    }

    /// `user_set_role`.
    pub async fn set_role(
        &self,
        actor: &UserId,
        user: &str,
        role: UserRole,
    ) -> Result<(), OpError> {
        let target = UserId::new(user).map_err(|_| OpError::UnknownUser)?;
        let (actor, now, id) = (actor.clone(), unix_now(), target.clone());
        self.blocking(move |store, audit| {
            Ok(users::change_role(
                store,
                audit,
                &actor,
                &id,
                role_of(role),
                now,
            )?)
        })
        .await?;
        self.authenticator.publish(AuthEvent::Changed(target));
        Ok(())
    }

    /// `user_remove`.
    pub async fn remove(&self, actor: &UserId, user: &str) -> Result<(), OpError> {
        let target = UserId::new(user).map_err(|_| OpError::UnknownUser)?;
        let (actor, now, id) = (actor.clone(), unix_now(), target.clone());
        self.blocking(move |store, audit| Ok(users::remove(store, audit, &actor, &id, now)?))
            .await?;
        self.authenticator.publish(AuthEvent::Removed(target));
        Ok(())
    }

    /// `identity_unlink`: one of `actor`'s own identities.
    pub async fn unlink(
        &self,
        actor: &UserId,
        provider: &str,
        subject: &str,
    ) -> Result<(), OpError> {
        let provider = Provider::parse(provider).ok_or(OpError::UnknownIdentity)?;
        let (actor, subject, now) = (actor.clone(), subject.to_owned(), unix_now());
        self.blocking(move |store, audit| {
            Ok(users::unlink(
                store, audit, &actor, provider, &subject, now,
            )?)
        })
        .await
    }
}
