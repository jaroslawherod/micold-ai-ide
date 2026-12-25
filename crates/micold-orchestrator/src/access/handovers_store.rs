//! The orchestrator's handover notes over the SQL store (#2309, FR-010, migration 0014): which
//! token (id and name) and which upstream credential names it handed to each running task, so a
//! token replaced after an orchestrator restart still reaches the task. Ids and names only, never
//! a value (FR-012).

use std::sync::Arc;

use micold_core::coordination::work_order::TaskId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;

use crate::platform::store::StoreHandle;

/// What the store keeps for one task of one daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedNote {
    /// The daemon holding the task.
    pub daemon: String,
    /// The task.
    pub task: TaskId,
    /// The token handed over, as its id and name; `None` when only upstream names were.
    pub token: Option<(String, String)>,
    /// The upstream credential names handed over.
    pub upstreams: Vec<String>,
}

/// The handover notes of one tenant.
pub struct SqlHandoverStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlHandoverStore {
    /// The notes of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Every note kept. One whose upstream names cannot be decoded keeps its token and loses the
    /// names (and is logged); it stays in place.
    pub fn load(&self) -> Result<Vec<SavedNote>, StoreError> {
        let raw: Vec<(String, String, String, String, String)> = self.db.run(async {
            sqlx::query_as(
                "SELECT daemon_id, task_id, token_id, token_name, upstreams \
                 FROM handover_notes WHERE tenant_id = $1",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await
        })?;
        Ok(raw
            .into_iter()
            .map(|(daemon, task, token_id, token_name, upstreams)| {
                let upstreams = serde_json::from_str(&upstreams).unwrap_or_else(|error| {
                    tracing::warn!(%daemon, %task, %error, "saved upstream names are unreadable");
                    Vec::new()
                });
                SavedNote {
                    daemon,
                    task: TaskId::new(task),
                    token: (!token_id.is_empty()).then_some((token_id, token_name)),
                    upstreams,
                }
            })
            .collect())
    }

    /// Keep `note`, replacing the one kept for the same daemon and task.
    pub fn put(&self, note: &SavedNote) -> Result<(), StoreError> {
        let (token_id, token_name) = note.token.clone().unwrap_or_default();
        let upstreams = serde_json::to_string(&note.upstreams).unwrap_or_else(|_| "[]".to_owned());
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "DELETE FROM handover_notes \
                 WHERE tenant_id = $1 AND daemon_id = $2 AND task_id = $3",
            )
            .bind(self.tenant())
            .bind(note.daemon.clone())
            .bind(note.task.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO handover_notes \
                 (tenant_id, daemon_id, task_id, token_id, token_name, upstreams) \
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(self.tenant())
            .bind(note.daemon.clone())
            .bind(note.task.as_str().to_owned())
            .bind(token_id)
            .bind(token_name)
            .bind(upstreams)
            .execute(&mut *tx)
            .await?;
            tx.commit().await
        })
    }

    /// Forget the note of `task` on `daemon`.
    pub fn delete(&self, daemon: &str, task: &TaskId) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "DELETE FROM handover_notes \
                 WHERE tenant_id = $1 AND daemon_id = $2 AND task_id = $3",
            )
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .bind(task.as_str().to_owned())
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// Forget every note of `daemon`.
    pub fn forget_daemon(&self, daemon: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query("DELETE FROM handover_notes WHERE tenant_id = $1 AND daemon_id = $2")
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

    fn note(daemon: &str, task: &str, token: Option<&str>, upstreams: &[&str]) -> SavedNote {
        SavedNote {
            daemon: daemon.to_owned(),
            task: TaskId::new(task),
            token: token.map(|id| (id.to_owned(), format!("name-{id}"))),
            upstreams: upstreams.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    fn store(dir: &std::path::Path) -> SqlHandoverStore {
        SqlHandoverStore::new(StoreHandle::open_sqlite(dir).unwrap(), TenantId::default())
    }

    #[test]
    fn a_note_survives_a_reopen_and_goes_with_its_task_or_daemon() {
        let dir = tempfile::tempdir().unwrap();
        {
            let kept = store(dir.path());
            kept.put(&note("d1", "a", Some("tok"), &["m"])).unwrap();
            kept.put(&note("d1", "a", Some("tok2"), &[])).unwrap();
            kept.put(&note("d1", "b", None, &["m"])).unwrap();
            kept.put(&note("d1", "c", Some("tok"), &[])).unwrap();
            kept.put(&note("d2", "z", Some("tok"), &[])).unwrap();
            kept.delete("d1", &TaskId::new("c")).unwrap();
        }
        let kept = store(dir.path());
        let mut saved = kept.load().unwrap();
        saved.sort_by(|x, y| (&x.daemon, x.task.as_str()).cmp(&(&y.daemon, y.task.as_str())));
        assert_eq!(
            saved,
            [
                note("d1", "a", Some("tok2"), &[]),
                note("d1", "b", None, &["m"]),
                note("d2", "z", Some("tok"), &[]),
            ]
        );
        kept.forget_daemon("d1").unwrap();
        assert_eq!(kept.load().unwrap(), [note("d2", "z", Some("tok"), &[])]);
    }

    #[test]
    fn the_table_holds_ids_and_names_only() {
        let dir = tempfile::tempdir().unwrap();
        let kept = store(dir.path());
        let columns: Vec<(String,)> = kept
            .db
            .run(async {
                sqlx::query_as("SELECT name FROM pragma_table_info('handover_notes')")
                    .fetch_all(kept.db.pool())
                    .await
            })
            .unwrap();
        let names: Vec<_> = columns.iter().map(|c| c.0.as_str()).collect();
        assert!(
            !names.iter().any(|n| ["secret", "value", "password"]
                .iter()
                .any(|bad| n.contains(bad))),
            "{names:?}"
        );
    }
}
