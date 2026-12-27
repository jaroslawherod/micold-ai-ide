//! What the workspaces domain owns: the project registry, each project's setup command and its
//! Jira token.

use std::path::Path;
use std::sync::Arc;

use micold_core::fleet::record::TenantId;

use crate::access::audit_log::AuditLog;
use crate::platform::store::StoreHandle;
use crate::trackers::jira_tokens::JiraTokenStore;
use crate::trackers::tokens::TokenService;
use crate::workspaces::projects_store::SqlProjectStore;
use crate::workspaces::setup_store::SqlSetupStore;

/// The projects of one orchestrator. A project names a GitHub token, which the token service
/// holds.
pub struct ProjectService {
    pub(crate) rows: SqlProjectStore,
    /// Each project's setup command (#2061 M6a2b T219).
    pub(crate) setups: SqlSetupStore,
    /// Each project's Jira API token (#2341, research R2), under `<data_dir>/jira-tokens`.
    pub(crate) jira_tokens: JiraTokenStore,
    pub(crate) tokens: Arc<TokenService>,
    log: Arc<AuditLog>,
}

impl ProjectService {
    /// The registry over `db`. Rows no operation removes go now, before any daemon links.
    pub(crate) fn open(
        db: Arc<StoreHandle>,
        data_dir: &Path,
        tokens: Arc<TokenService>,
        log: Arc<AuditLog>,
    ) -> Self {
        let tenant = TenantId::default();
        let service = Self {
            rows: SqlProjectStore::new(Arc::clone(&db), tenant.clone()).holding({
                let jira_tokens = JiraTokenStore::new(data_dir);
                move |identity| jira_tokens.saved(identity)
            }),
            setups: SqlSetupStore::new(db, tenant),
            jira_tokens: JiraTokenStore::new(data_dir),
            tokens,
            log,
        };
        // #2277 (FR-004, data-model.md): rows no operation removes (left by a migration, a manual
        // add or a forget before the registry followed the sidebar) go before any daemon links.
        // Placements on revoked daemons and of coordinator state areas, kept by earlier builds.
        match service.rows.drop_stale_placements() {
            Ok(0) => {}
            Ok(gone) => tracing::info!(gone, "stale registry placements removed"),
            Err(error) => tracing::warn!(error = %error, "stale registry placements not swept"),
        }
        match service.rows.prune_empty_unplaced() {
            Ok(0) => {}
            Ok(gone) => tracing::info!(gone, "empty unplaced registry projects removed"),
            Err(error) => {
                tracing::warn!(error = %error, "empty unplaced registry projects not swept")
            }
        }
        service
    }

    /// Append one audit row ([`AuditLog::record`]).
    pub(crate) fn audit(&self, actor: &str, action: &str, target: &str, detail: &str) {
        self.log.record(actor, action, target, detail);
    }
}
