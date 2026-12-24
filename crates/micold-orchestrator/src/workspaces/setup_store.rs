//! Each project's setup command over the SQL store (#2061 M6a2b T219, migration 0005), keyed by the
//! daemon and the project id the client API names. The daemon holds the command in memory only, so
//! the orchestrator keeps it here: `get_project_setup` answers after either restarts, and the
//! command is sent to the daemon again before a run or a worktree's creation.

use std::sync::Arc;

use micold_core::fleet::record::{TenantId, UNOWNED};
use micold_core::fleet::store::StoreError;

use crate::platform::store::StoreHandle;

/// The setup commands of one tenant.
pub struct SqlSetupStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlSetupStore {
    /// The commands of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// The command kept for `project` on `daemon`.
    pub fn get(&self, daemon: &str, project: &str) -> Result<Option<String>, StoreError> {
        self.db.run(async {
            sqlx::query_scalar(
                "SELECT command FROM project_setup \
                 WHERE tenant_id = $1 AND daemon_id = $2 AND project_id = $3",
            )
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .bind(project.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })
    }

    /// Keep `command` for `project` on `daemon`, replacing the one kept; `None` forgets it.
    pub fn set(
        &self,
        daemon: &str,
        project: &str,
        command: Option<&str>,
    ) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "DELETE FROM project_setup \
                 WHERE tenant_id = $1 AND daemon_id = $2 AND project_id = $3",
            )
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .bind(project.to_owned())
            .execute(&mut *tx)
            .await?;
            if let Some(command) = command {
                sqlx::query(
                    "INSERT INTO project_setup \
                     (tenant_id, daemon_id, project_id, command, owner_user_id) \
                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(self.tenant())
                .bind(daemon.to_owned())
                .bind(project.to_owned())
                .bind(command.to_owned())
                .bind(UNOWNED.to_owned())
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await
        })
    }

    /// Forget everything kept for `daemon`: the command of each of its projects and, with them,
    /// its task book rows, boot id and handover notes (#2309).
    pub fn forget_daemon(&self, daemon: &str) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            for table in [
                "project_setup",
                "task_book_rows",
                "daemon_boots",
                "handover_notes",
            ] {
                sqlx::query(&format!(
                    "DELETE FROM {table} WHERE tenant_id = $1 AND daemon_id = $2"
                ))
                .bind(self.tenant())
                .bind(daemon.to_owned())
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_kept_replaced_cleared_and_forgotten_with_its_daemon() {
        let dir = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(dir.path()).unwrap();
        let store = SqlSetupStore::new(Arc::clone(&db), TenantId::default());
        assert_eq!(store.get("d1", "p").unwrap(), None);
        store.set("d1", "p", Some("one")).unwrap();
        store.set("d1", "p", Some("two")).unwrap();
        store.set("d1", "q", Some("three")).unwrap();
        store.set("d2", "p", Some("other")).unwrap();
        assert_eq!(store.get("d1", "p").unwrap().as_deref(), Some("two"));
        store.set("d1", "q", None).unwrap();
        assert_eq!(store.get("d1", "q").unwrap(), None);
        store.forget_daemon("d1").unwrap();
        assert_eq!(store.get("d1", "p").unwrap(), None);
        assert_eq!(store.get("d2", "p").unwrap().as_deref(), Some("other"));
        let other_tenant = SqlSetupStore::new(db, TenantId::new(Some("t2")));
        assert_eq!(other_tenant.get("d2", "p").unwrap(), None);
    }
}
