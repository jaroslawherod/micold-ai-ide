//! Each daemon's migration into the registry over the SQL store (#2126 M6, FR-024, migration
//! 0008), keyed by the daemon's own migration id: a retry after a cut finds the row and answers
//! from it, so nothing is imported twice (SC-010).

use std::sync::Arc;

use micold_core::fleet::record::{TenantId, UNOWNED};
use micold_core::fleet::store::StoreError;

use crate::platform::store::StoreHandle;

/// The upload was imported and acknowledged; the daemon has not confirmed yet.
pub const IMPORTED: &str = "imported";
/// The daemon confirmed: it deletes its token file.
pub const CONFIRMED: &str = "confirmed";

/// One daemon's migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationRow {
    /// The daemon's id for it.
    pub migration_id: String,
    /// The daemon.
    pub daemon_id: String,
    /// [`IMPORTED`] or [`CONFIRMED`].
    pub state: String,
    /// The identities of the projects imported or already there.
    pub project_ids: Vec<String>,
    /// The name the token was imported or kept under.
    pub token_name: Option<String>,
    /// Whether the token took another name than `daemon-<daemon>`.
    pub renamed: bool,
}

type Row = (String, String, String, String, Option<String>, i64);

/// The migrations of one tenant.
pub struct SqlMigrationStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlMigrationStore {
    /// The migrations of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// The migration `migration_id`, when one was recorded.
    pub fn get(&self, migration_id: &str) -> Result<Option<MigrationRow>, StoreError> {
        let row: Option<Row> = self.db.run(async {
            sqlx::query_as(
                "SELECT migration_id, daemon_id, state, project_ids, token_name, renamed \
                 FROM migrations WHERE tenant_id = $1 AND migration_id = $2",
            )
            .bind(self.tenant())
            .bind(migration_id.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })?;
        Ok(row.map(
            |(migration_id, daemon_id, state, project_ids, token_name, renamed)| MigrationRow {
                migration_id,
                daemon_id,
                state,
                project_ids: serde_json::from_str(&project_ids).unwrap_or_default(),
                token_name,
                renamed: renamed != 0,
            },
        ))
    }

    /// Record `row`, replacing the one of its id.
    pub fn put(&self, row: &MigrationRow) -> Result<(), StoreError> {
        let project_ids =
            serde_json::to_string(&row.project_ids).unwrap_or_else(|_| "[]".to_owned());
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query("DELETE FROM migrations WHERE tenant_id = $1 AND migration_id = $2")
                .bind(self.tenant())
                .bind(row.migration_id.clone())
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO migrations (tenant_id, migration_id, daemon_id, state, project_ids, \
                 token_name, renamed, owner_user_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(self.tenant())
            .bind(row.migration_id.clone())
            .bind(row.daemon_id.clone())
            .bind(row.state.clone())
            .bind(project_ids)
            .bind(row.token_name.clone())
            .bind(i64::from(row.renamed))
            .bind(UNOWNED.to_owned())
            .execute(&mut *tx)
            .await?;
            tx.commit().await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_migration_is_recorded_replaced_and_kept_per_tenant() {
        let dir = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(dir.path()).unwrap();
        let store = SqlMigrationStore::new(Arc::clone(&db), TenantId::default());
        assert_eq!(store.get("m").unwrap(), None);
        let mut row = MigrationRow {
            migration_id: "m".into(),
            daemon_id: "d1".into(),
            state: IMPORTED.into(),
            project_ids: vec!["remote:github.com/o/r".into()],
            token_name: Some("daemon-d1".into()),
            renamed: true,
        };
        store.put(&row).unwrap();
        assert_eq!(store.get("m").unwrap().as_ref(), Some(&row));
        row.state = CONFIRMED.into();
        store.put(&row).unwrap();
        assert_eq!(
            store.get("m").unwrap().map(|r| r.state).as_deref(),
            Some(CONFIRMED)
        );
        let other_tenant = SqlMigrationStore::new(db, TenantId::new(Some("t2")));
        assert_eq!(other_tenant.get("m").unwrap(), None);
    }
}
