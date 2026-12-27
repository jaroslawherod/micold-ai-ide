//! One audit entry per provisioning request, allowed or refused (#1957, SC-002).

use micold_core::access::audit::{AuditStore, NewAuditEntry};
use micold_core::access::auth::Role;
use micold_core::fleet::store::StoreError;

use crate::access::authz::{may_provision, NOT_PERMITTED};

/// What a provisioning request asks for; the audit action is `provision.<name>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvisionAction {
    /// Create a provisioned daemon.
    Add,
    /// Change its settings.
    Edit,
    /// Start it.
    Start,
    /// Stop it.
    Stop,
    /// Remove it.
    Remove,
    /// Replace its daemon build.
    Replace,
}

impl ProvisionAction {
    /// Every action.
    pub const ALL: [ProvisionAction; 6] = [
        Self::Add,
        Self::Edit,
        Self::Start,
        Self::Stop,
        Self::Remove,
        Self::Replace,
    ];

    /// The audit action text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "provision.add",
            Self::Edit => "provision.edit",
            Self::Start => "provision.start",
            Self::Stop => "provision.stop",
            Self::Remove => "provision.remove",
            Self::Replace => "provision.replace",
        }
    }
}

/// Why a request does not go on.
#[derive(Debug, PartialEq, Eq)]
pub enum RequestRefusal {
    /// The user's role does not allow provisioning.
    NotPermitted,
    /// The audit entry could not be written, so nothing is done (no action without its trail).
    Audit(StoreError),
}

/// Audit the request of `actor` (of `role`) for `action` on `target`, then answer whether it may
/// go on. The entry is written whether it is allowed or refused.
pub fn authorize_request(
    audit: &dyn AuditStore,
    role: Role,
    actor: &str,
    action: ProvisionAction,
    target: &str,
    now: u64,
) -> Result<(), RequestRefusal> {
    let allowed = may_provision(role);
    let detail = if allowed { "allowed" } else { NOT_PERMITTED };
    let entry = NewAuditEntry::new(now, actor, action.as_str(), target, detail)
        .map_err(RequestRefusal::Audit)?;
    audit.append(&entry).map_err(RequestRefusal::Audit)?;
    if allowed {
        Ok(())
    } else {
        Err(RequestRefusal::NotPermitted)
    }
}

/// Who does what the orchestrator does by itself (#3074, FR-014); people have user ids.
pub const BY_ITSELF: &str = "orchestrator";

/// Audit that the orchestrator does `action` on `target` by itself; `detail` says so.
pub fn record_by_itself(
    audit: &dyn AuditStore,
    action: ProvisionAction,
    target: &str,
    detail: &str,
    now: u64,
) -> Result<(), StoreError> {
    let entry = NewAuditEntry::new(now, BY_ITSELF, action.as_str(), target, detail)?;
    audit.append(&entry).map(|_| ())
}

/// Note what a remove left on the target (FR-021): the registry row is gone, the names stay in
/// the trail.
pub fn record_leftovers(
    audit: &dyn AuditStore,
    actor: &str,
    target: &str,
    leftovers: &[String],
    now: u64,
) -> Result<(), StoreError> {
    let detail = format!("leftovers: {}", leftovers.join(", "));
    let entry = NewAuditEntry::new(
        now,
        actor,
        ProvisionAction::Remove.as_str(),
        target,
        &detail,
    )?;
    audit.append(&entry).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::access::audit::MemoryAuditStore;
    use micold_core::fleet::record::TenantId;

    fn trail(audit: &MemoryAuditStore) -> Vec<(String, String, String)> {
        let mut rows = audit.recent(100, None).unwrap();
        rows.reverse();
        rows.into_iter()
            .map(|r| (r.action, r.target, r.detail))
            .collect()
    }

    #[test]
    fn every_request_leaves_one_entry_allowed_or_refused() {
        let audit = MemoryAuditStore::new(TenantId::default());
        for action in ProvisionAction::ALL {
            assert_eq!(
                authorize_request(&audit, Role::Owner, "o", action, "d1", 5),
                Ok(())
            );
            assert_eq!(
                authorize_request(&audit, Role::Operator, "m", action, "d1", 6),
                Err(RequestRefusal::NotPermitted)
            );
        }
        let rows = trail(&audit);
        assert_eq!(rows.len(), 12);
        assert_eq!(
            rows[0],
            ("provision.add".into(), "d1".into(), "allowed".into())
        );
        assert_eq!(
            rows[1],
            ("provision.add".into(), "d1".into(), "not_permitted".into())
        );
        let names: Vec<_> = ProvisionAction::ALL.map(ProvisionAction::as_str).to_vec();
        assert_eq!(
            names,
            [
                "provision.add",
                "provision.edit",
                "provision.start",
                "provision.stop",
                "provision.remove",
                "provision.replace"
            ]
        );
    }

    #[test]
    fn a_viewer_is_refused_and_audited() {
        let audit = MemoryAuditStore::new(TenantId::default());
        assert_eq!(
            authorize_request(&audit, Role::Viewer, "v", ProvisionAction::Start, "d2", 1),
            Err(RequestRefusal::NotPermitted)
        );
        assert_eq!(trail(&audit).len(), 1);
    }

    #[test]
    fn an_owner_does_nothing_when_the_audit_cannot_be_written() {
        let audit = MemoryAuditStore::new(TenantId::default());
        audit.fail(true);
        assert!(matches!(
            authorize_request(&audit, Role::Owner, "o", ProvisionAction::Add, "d", 1),
            Err(RequestRefusal::Audit(_))
        ));
    }
}
