//! The owner's user operations (#1733 M4, FR-012, FR-018, FR-021): invite, change a role, remove a
//! user, link and unlink an identity, re-arm the bootstrap code. Each runs the store's guarded
//! call and writes one audit entry whose fields are fixed names and ids (an allow-list: no text
//! from the caller, never a token). The WebSocket messages and the offline CLI both call these.

use super::audit::{AuditStore, NewAuditEntry};
use super::auth::{
    AuthStore, GuardError, Identity, Provider, ResetError, Role, TokenHash, UnlinkError, UserId,
};
use super::redact::Secret;
use super::signin::create_invite;
use super::store::StoreError;

/// The `target` every audit entry of these operations carries.
const TARGET: &str = "users";

fn record(
    audit: &dyn AuditStore,
    at: u64,
    actor: &str,
    action: &str,
    detail: &str,
) -> Result<(), StoreError> {
    audit
        .append(&NewAuditEntry::new(at, actor, action, TARGET, detail)?)
        .map(|_| ())
}

/// Why a link was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// The identity already belongs to another user (FR-018).
    OwnedByAnother,
    /// The user to link it to is unknown or was removed meanwhile.
    UnknownUser,
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for LinkError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Create an invite as `actor`; its token, shown once (FR-012). Audited `invite_create`.
pub fn invite(
    store: &dyn AuthStore,
    audit: &dyn AuditStore,
    actor: &UserId,
    role: Role,
    email: Option<String>,
    ttl: u64,
    now: u64,
) -> Result<Secret<String>, StoreError> {
    let addressed = email.is_some();
    let token = create_invite(store, actor, role, email, ttl, now)?;
    let detail = format!("role={} addressed={addressed}", role.as_str());
    record(audit, now, actor.as_str(), "invite_create", &detail)?;
    Ok(token)
}

/// Change `target`'s role as `actor`, never leaving no owner (FR-012). Audited `role_change`.
pub fn change_role(
    store: &dyn AuthStore,
    audit: &dyn AuditStore,
    actor: &UserId,
    target: &UserId,
    role: Role,
    now: u64,
) -> Result<(), GuardError> {
    store.set_role_keeping_owner(target, role)?;
    let detail = format!("user={} role={}", target.as_str(), role.as_str());
    record(audit, now, actor.as_str(), "role_change", &detail)?;
    Ok(())
}

/// Remove `target` as `actor`: their refresh tokens are revoked by the same store call, and the
/// last owner is kept (FR-012). Audited `user_remove`. The caller publishes the removal so open
/// sockets close.
pub fn remove(
    store: &dyn AuthStore,
    audit: &dyn AuditStore,
    actor: &UserId,
    target: &UserId,
    now: u64,
) -> Result<(), GuardError> {
    store.remove_user_keeping_owner(target, now)?;
    let detail = format!("user={}", target.as_str());
    record(audit, now, actor.as_str(), "user_remove", &detail)?;
    Ok(())
}

/// Link `identity` to the signed-in user it names (FR-018): refused when an active user owns it.
/// Audited `identity_link`.
pub fn link(
    store: &dyn AuthStore,
    audit: &dyn AuditStore,
    identity: &Identity,
    now: u64,
) -> Result<(), LinkError> {
    let active = store
        .user(&identity.user)?
        .is_some_and(|user| user.removed_at.is_none());
    if !active {
        return Err(LinkError::UnknownUser);
    }
    let owner = store.user_by_identity(identity.provider, &identity.subject)?;
    if owner.is_some_and(|user| user.id != identity.user) {
        return Err(LinkError::OwnedByAnother);
    }
    match store.link_identity(identity) {
        Ok(()) => {}
        // An identity of a removed user is still bound to it by the store.
        Err(StoreError::Refused { .. }) => return Err(LinkError::OwnedByAnother),
        Err(other) => return Err(other.into()),
    }
    let detail = format!("provider={}", identity.provider.as_str());
    record(audit, now, identity.user.as_str(), "identity_link", &detail)?;
    Ok(())
}

/// Unlink an identity of `user`, keeping their last one (FR-018). Audited `identity_unlink`.
pub fn unlink(
    store: &dyn AuthStore,
    audit: &dyn AuditStore,
    user: &UserId,
    provider: Provider,
    subject: &str,
    now: u64,
) -> Result<(), UnlinkError> {
    store.unlink_identity(provider, subject, user)?;
    let detail = format!("provider={}", provider.as_str());
    record(audit, now, user.as_str(), "identity_unlink", &detail)?;
    Ok(())
}

/// Re-arm the bootstrap code with `hash` whatever became of the last one; refused while an owner
/// exists (FR-013). Audited `bootstrap_reset`, by the offline command (`cli`).
pub fn reset_bootstrap(
    store: &dyn AuthStore,
    audit: &dyn AuditStore,
    hash: &TokenHash,
    now: u64,
) -> Result<(), ResetError> {
    store.reset_bootstrap(hash, now)?;
    record(audit, now, "cli", "bootstrap_reset", "")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::orchestrator::audit::MemoryAuditStore;
    use crate::orchestrator::auth::{MemoryAuthStore, NewUser};
    use crate::orchestrator::record::TenantId;

    fn stores() -> (MemoryAuthStore, MemoryAuditStore) {
        (
            MemoryAuthStore::new(TenantId::default()),
            MemoryAuditStore::new(TenantId::default()),
        )
    }

    fn user(store: &MemoryAuthStore, name: &str, role: Role) -> UserId {
        let id = UserId::new(name).unwrap();
        store
            .create_user(&NewUser {
                id: id.clone(),
                display_name: name.to_owned(),
                role,
                created_at: 1,
            })
            .unwrap();
        id
    }

    fn identity(user: &UserId, provider: Provider, subject: &str) -> Identity {
        Identity {
            provider,
            subject: subject.to_owned(),
            user: user.clone(),
            email: None,
            email_verified: false,
        }
    }

    fn actions(audit: &MemoryAuditStore) -> Vec<String> {
        audit
            .recent(100, None)
            .unwrap()
            .into_iter()
            .map(|e| e.action)
            .collect()
    }

    #[test]
    fn the_last_owner_can_be_neither_demoted_nor_removed() {
        let (store, audit) = stores();
        let owner = user(&store, "o1", Role::Owner);
        let viewer = user(&store, "v1", Role::Viewer);
        assert_eq!(
            change_role(&store, &audit, &owner, &owner, Role::Viewer, 5),
            Err(GuardError::LastOwner)
        );
        assert_eq!(
            remove(&store, &audit, &viewer, &owner, 5),
            Err(GuardError::LastOwner)
        );
        assert_eq!(store.owners().unwrap(), 1);
        assert!(
            actions(&audit).is_empty(),
            "a refused change is not audited as done"
        );
        // A second owner lifts the guard, and the audit names who did what.
        change_role(&store, &audit, &owner, &viewer, Role::Owner, 6).unwrap();
        change_role(&store, &audit, &owner, &owner, Role::Operator, 7).unwrap();
        assert_eq!(store.owners().unwrap(), 1);
        assert_eq!(actions(&audit), ["role_change", "role_change"]);
    }

    #[test]
    fn an_unknown_or_removed_user_is_unknown_not_last_owner() {
        let (store, audit) = stores();
        let owner = user(&store, "o1", Role::Owner);
        let other = user(&store, "o2", Role::Operator);
        remove(&store, &audit, &owner, &other, 5).unwrap();
        for target in [other, UserId::new("nobody").unwrap()] {
            assert_eq!(
                change_role(&store, &audit, &owner, &target, Role::Viewer, 6),
                Err(GuardError::Unknown)
            );
            assert_eq!(
                remove(&store, &audit, &owner, &target, 6),
                Err(GuardError::Unknown)
            );
        }
    }

    #[test]
    fn two_owners_changing_each_other_at_once_always_leave_one() {
        for _ in 0..20 {
            let (store, audit) = stores();
            let (store, audit) = (Arc::new(store), Arc::new(audit));
            let a = user(&store, "a", Role::Owner);
            let b = user(&store, "b", Role::Owner);
            let handles: Vec<_> = [(a.clone(), b.clone()), (b, a)]
                .into_iter()
                .enumerate()
                .map(|(i, (actor, target))| {
                    let (store, audit) = (Arc::clone(&store), Arc::clone(&audit));
                    std::thread::spawn(move || {
                        if i == 0 {
                            change_role(&*store, &*audit, &actor, &target, Role::Viewer, 9)
                        } else {
                            remove(&*store, &*audit, &actor, &target, 9)
                        }
                    })
                })
                .collect();
            let wins = handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .filter(Result::is_ok)
                .count();
            assert_eq!(wins, 1, "exactly one of the two changes wins");
            assert_eq!(store.owners().unwrap(), 1);
        }
    }

    #[test]
    fn removal_revokes_the_users_refresh_tokens() {
        let (store, audit) = stores();
        let owner = user(&store, "o1", Role::Owner);
        let viewer = user(&store, "v1", Role::Viewer);
        let hash = TokenHash::hash_of("r");
        store
            .put_refresh(&crate::orchestrator::auth::RefreshToken {
                hash: hash.clone(),
                user: viewer.clone(),
                family: "f".to_owned(),
                issued_at: 1,
                expires_at: 1000,
                revoked_at: None,
            })
            .unwrap();
        remove(&store, &audit, &owner, &viewer, 5).unwrap();
        assert_eq!(store.refresh(&hash).unwrap().unwrap().revoked_at, Some(5));
        assert!(store.users().unwrap().iter().all(|u| u.id != viewer));
    }

    #[test]
    fn an_identity_owned_by_another_user_cannot_be_linked_and_is_kept() {
        let (store, audit) = stores();
        let a = user(&store, "a", Role::Owner);
        let b = user(&store, "b", Role::Viewer);
        store
            .link_identity(&identity(&b, Provider::Google, "g-1"))
            .unwrap();
        assert_eq!(
            link(&store, &audit, &identity(&a, Provider::Google, "g-1"), 5),
            Err(LinkError::OwnedByAnother)
        );
        assert_eq!(
            store
                .user_by_identity(Provider::Google, "g-1")
                .unwrap()
                .unwrap()
                .id,
            b
        );
        link(&store, &audit, &identity(&a, Provider::GitHub, "1"), 6).unwrap();
        assert_eq!(actions(&audit), ["identity_link"]);
        // A user removed while the flow ran gets nothing linked.
        let gone = user(&store, "gone", Role::Viewer);
        remove(&store, &audit, &a, &gone, 7).unwrap();
        assert_eq!(
            link(&store, &audit, &identity(&gone, Provider::GitHub, "2"), 8),
            Err(LinkError::UnknownUser)
        );
        assert!(store
            .user_by_identity(Provider::GitHub, "2")
            .unwrap()
            .is_none());
    }

    #[test]
    fn a_users_last_identity_is_never_unlinked() {
        let (store, audit) = stores();
        let a = user(&store, "a", Role::Owner);
        store
            .link_identity(&identity(&a, Provider::GitHub, "1"))
            .unwrap();
        assert_eq!(
            unlink(&store, &audit, &a, Provider::GitHub, "1", 5),
            Err(UnlinkError::LastIdentity)
        );
        assert!(store
            .user_by_identity(Provider::GitHub, "1")
            .unwrap()
            .is_some());
        store
            .link_identity(&identity(&a, Provider::Google, "g"))
            .unwrap();
        unlink(&store, &audit, &a, Provider::GitHub, "1", 6).unwrap();
        assert!(store
            .user_by_identity(Provider::GitHub, "1")
            .unwrap()
            .is_none());
        assert_eq!(
            unlink(&store, &audit, &a, Provider::GitHub, "1", 7),
            Err(UnlinkError::Unknown)
        );
        assert_eq!(
            unlink(&store, &audit, &a, Provider::Google, "g", 7),
            Err(UnlinkError::LastIdentity)
        );
        assert_eq!(actions(&audit), ["identity_unlink"]);
    }

    #[test]
    fn the_bootstrap_reset_matrix() {
        let (store, audit) = stores();
        let code = |text| TokenHash::hash_of(text);
        // No owner: a live code, a consumed one and an expired one are all replaced.
        store.set_bootstrap(&code("live"), 10).unwrap();
        reset_bootstrap(&store, &audit, &code("second"), 20).unwrap();
        assert_eq!(
            store.bootstrap().unwrap().unwrap().code_hash,
            code("second")
        );
        store.consume_bootstrap(&code("second"), 30).unwrap();
        reset_bootstrap(&store, &audit, &code("third"), 40).unwrap();
        let armed = store.bootstrap().unwrap().unwrap();
        assert_eq!(armed.code_hash, code("third"));
        assert_eq!(armed.consumed_at, None);
        // 25 hours later the code is expired by the server clock; a reset still replaces it.
        reset_bootstrap(&store, &audit, &code("fourth"), 40 + 25 * 3600).unwrap();
        assert_eq!(
            store.bootstrap().unwrap().unwrap().code_hash,
            code("fourth")
        );
        // An owner: refused, and the armed code stays.
        user(&store, "o1", Role::Owner);
        assert_eq!(
            reset_bootstrap(&store, &audit, &code("fifth"), 99),
            Err(ResetError::OwnerExists)
        );
        assert_eq!(
            store.bootstrap().unwrap().unwrap().code_hash,
            code("fourth")
        );
        assert_eq!(actions(&audit), ["bootstrap_reset"; 3]);
    }

    #[test]
    fn an_invite_is_audited_without_its_token_or_email() {
        let (store, audit) = stores();
        let owner = user(&store, "o1", Role::Owner);
        let token = invite(
            &store,
            &audit,
            &owner,
            Role::Operator,
            Some("a@example.com".to_owned()),
            3600,
            5,
        )
        .unwrap();
        let entries = audit.recent(10, None).unwrap();
        assert_eq!(entries.len(), 1);
        let shown = format!("{entries:?}");
        assert!(!shown.contains(token.expose()));
        assert!(!shown.contains("a@example.com"));
        assert!(shown.contains("invite_create") && shown.contains("role=operator"));
    }
}
