//! Each daemon's one-time upgrade notice of the explicit session environment over the SQL store
//! (#2175, FR-046, migration 0007): the names of the variables it no longer passes on to
//! sessions, kept until the owner has seen them, so an orchestrator restart before that loses
//! nothing. One row per daemon; names only, as a JSON array, never a value.

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;

use crate::platform::store::StoreHandle;

/// The notices of one tenant.
pub struct SqlEnvNoticeStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlEnvNoticeStore {
    /// The notices of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Keep `names` for `daemon`, replacing the notice kept.
    pub fn put(&self, daemon: &str, names: &[String]) -> Result<(), StoreError> {
        let json = serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned());
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query("DELETE FROM env_notices WHERE tenant_id = $1 AND daemon_id = $2")
                .bind(self.tenant())
                .bind(daemon.to_owned())
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO env_notices (tenant_id, daemon_id, names) VALUES ($1, $2, $3)",
            )
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .bind(json)
            .execute(&mut *tx)
            .await?;
            tx.commit().await
        })
    }

    /// Every notice kept, by daemon id.
    pub fn all(&self) -> Result<BTreeMap<String, Vec<String>>, StoreError> {
        let rows: Vec<(String, String)> = self.db.run(async {
            sqlx::query_as("SELECT daemon_id, names FROM env_notices WHERE tenant_id = $1")
                .bind(self.tenant())
                .fetch_all(self.db.pool())
                .await
        })?;
        Ok(rows
            .into_iter()
            .map(|(daemon, names)| {
                let names = serde_json::from_str(&names).unwrap_or_else(|_| {
                    tracing::warn!(%daemon, "a kept environment notice is not a list of names");
                    Vec::new()
                });
                (daemon, names)
            })
            .collect())
    }

    /// Forget the notice of `daemon`: the owner has seen it, or the daemon is forgotten.
    pub fn dismiss(&self, daemon: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query("DELETE FROM env_notices WHERE tenant_id = $1 AND daemon_id = $2")
                .bind(self.tenant())
                .bind(daemon.to_owned())
                .execute(self.db.pool())
                .await
                .map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_survives_a_reopen_is_replaced_and_dismissed_per_daemon() {
        let dir = tempfile::tempdir().unwrap();
        {
            let db = StoreHandle::open_sqlite(dir.path()).unwrap();
            let store = SqlEnvNoticeStore::new(db, TenantId::default());
            store.put("d1", &["B".into(), "A".into()]).unwrap();
            store.put("d2", &["C".into()]).unwrap();
        }
        let db = StoreHandle::open_sqlite(dir.path()).unwrap();
        let store = SqlEnvNoticeStore::new(Arc::clone(&db), TenantId::default());
        assert_eq!(store.all().unwrap()["d1"], vec!["B", "A"]);
        store.put("d1", &["Z".into()]).unwrap();
        assert_eq!(store.all().unwrap()["d1"], vec!["Z"]);
        store.dismiss("d1").unwrap();
        let all = store.all().unwrap();
        assert!(!all.contains_key("d1") && all.contains_key("d2"));
        let other = SqlEnvNoticeStore::new(db, TenantId::new(Some("t2")));
        assert!(other.all().unwrap().is_empty());
    }
}
