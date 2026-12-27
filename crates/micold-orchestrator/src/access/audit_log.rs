//! The audit trail as a service appends to it: one row per change, stamped with the clock.

use std::sync::Arc;

use micold_core::access::audit::{AuditStore, NewAuditEntry};
use micold_core::fleet::record::TenantId;

use crate::access::audit_store::SqlAuditStore;
use crate::platform::runtime::Clock;
use crate::platform::store::StoreHandle;

/// The audit trail and the clock its rows are stamped with, shared by every domain's service.
pub struct AuditLog {
    trail: SqlAuditStore,
    clock: Arc<dyn Clock>,
}

impl AuditLog {
    /// The trail over `db`.
    pub fn open(db: Arc<StoreHandle>, clock: Arc<dyn Clock>) -> Self {
        Self {
            trail: SqlAuditStore::new(db, TenantId::default()),
            clock,
        }
    }

    /// The clock's wall time, unix seconds.
    pub(crate) fn wall_secs(&self) -> u64 {
        self.clock.wall_secs()
    }

    /// [`Self::wall_secs`] as the signed column holds it.
    pub(crate) fn now(&self) -> i64 {
        crate::platform::store::to_i64(self.clock.wall_secs())
    }

    /// One audit row, never a value (FR-016). A failed append is logged and does not undo the
    /// change.
    pub(crate) fn record(&self, actor: &str, action: &str, target: &str, detail: &str) {
        let appended = NewAuditEntry::new(self.clock.wall_secs(), actor, action, target, detail)
            .and_then(|entry| self.trail.append(&entry));
        if let Err(error) = appended {
            tracing::warn!(action, target, error = %error, "audit row not written");
        }
    }
}
