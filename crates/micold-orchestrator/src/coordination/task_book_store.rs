//! The orchestrator's task book and the last boot id seen of each daemon over the SQL store
//! (#2309, FR-004, FR-006, migration 0013): so a replaced orchestrator still lists a running task
//! and still tells a restarted daemon from a new one. Ids, names and paths only, never a token
//! value (FR-012).

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::coordination::work_order::TaskId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::workspaces::project_identity::ProjectIdentity;

use crate::coordination::task_book::{TaskRow, TaskState};
use crate::platform::store::StoreHandle;

/// What a start reads back: the rows that decode, and the boot ids.
#[derive(Debug, Default)]
pub struct SavedTaskBook {
    /// The task book's rows.
    pub rows: Vec<TaskRow>,
    /// The last boot id seen, by daemon.
    pub boots: BTreeMap<String, String>,
}

/// The task book of one tenant.
pub struct SqlTaskBookStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

type RawRow = (String, String, String, String, String, String, String, i64);

impl SqlTaskBookStore {
    /// The task book of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Every row and boot id kept. A row that cannot be decoded is skipped and logged, and stays
    /// where it is (the backup of the spec's "bad file kept"); an empty database is an empty book.
    pub fn load(&self) -> Result<SavedTaskBook, StoreError> {
        let raw: Vec<RawRow> = self.db.run(async {
            sqlx::query_as(
                "SELECT daemon_id, task_id, project, identity, path, dir, state, \
                 CAST(CASE WHEN restarted THEN 1 ELSE 0 END AS BIGINT) \
                 FROM task_book_rows WHERE tenant_id = $1",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await
        })?;
        let boots: Vec<(String, String)> = self.db.run(async {
            sqlx::query_as("SELECT daemon_id, boot_id FROM daemon_boots WHERE tenant_id = $1")
                .bind(self.tenant())
                .fetch_all(self.db.pool())
                .await
        })?;
        let mut rows = Vec::new();
        for (daemon, task, project, identity, path, dir, state, restarted) in raw {
            let decoded = ProjectIdentity::new(identity)
                .ok()
                .zip(TaskState::parse(&state));
            let Some((identity, state)) = decoded else {
                tracing::warn!(%daemon, %task, "a saved task is unreadable: skipped, kept in place");
                continue;
            };
            rows.push(TaskRow {
                daemon,
                task: TaskId::new(task),
                project,
                identity,
                path: path.into(),
                dir,
                state,
                restarted: restarted != 0,
            });
        }
        Ok(SavedTaskBook {
            rows,
            boots: boots.into_iter().collect(),
        })
    }

    /// Keep `row`, replacing the one kept for the same daemon and task.
    pub fn put(&self, row: &TaskRow) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "DELETE FROM task_book_rows \
                 WHERE tenant_id = $1 AND daemon_id = $2 AND task_id = $3",
            )
            .bind(self.tenant())
            .bind(row.daemon.clone())
            .bind(row.task.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO task_book_rows (tenant_id, daemon_id, task_id, project, identity, \
                 path, dir, state, restarted) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(self.tenant())
            .bind(row.daemon.clone())
            .bind(row.task.as_str().to_owned())
            .bind(row.project.clone())
            .bind(row.identity.as_str().to_owned())
            .bind(row.path.to_string_lossy().into_owned())
            .bind(row.dir.clone())
            .bind(row.state.as_str().to_owned())
            .bind(row.restarted)
            .execute(&mut *tx)
            .await?;
            tx.commit().await
        })
    }

    /// Forget the row of `task` on `daemon`.
    pub fn delete(&self, daemon: &str, task: &TaskId) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "DELETE FROM task_book_rows \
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

    /// Keep `boot_id` as the last one seen of `daemon`.
    pub fn put_boot(&self, daemon: &str, boot_id: &str) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query("DELETE FROM daemon_boots WHERE tenant_id = $1 AND daemon_id = $2")
                .bind(self.tenant())
                .bind(daemon.to_owned())
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO daemon_boots (tenant_id, daemon_id, boot_id) VALUES ($1, $2, $3)",
            )
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .bind(boot_id.to_owned())
            .execute(&mut *tx)
            .await?;
            tx.commit().await
        })
    }

    /// Forget everything kept for `daemon`: its rows and its boot id.
    pub fn forget_daemon(&self, daemon: &str) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            for table in ["task_book_rows", "daemon_boots"] {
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

    fn row(daemon: &str, task: &str, state: TaskState) -> TaskRow {
        TaskRow {
            daemon: daemon.to_owned(),
            task: TaskId::new(task),
            project: "d1:p".to_owned(),
            identity: ProjectIdentity::new("remote:github.com/acme/tool").unwrap(),
            path: "/srv/proj".into(),
            dir: "w1".to_owned(),
            state,
            restarted: false,
        }
    }

    fn store(dir: &std::path::Path) -> SqlTaskBookStore {
        SqlTaskBookStore::new(StoreHandle::open_sqlite(dir).unwrap(), TenantId::default())
    }

    #[test]
    fn rows_and_boot_ids_survive_a_reopen_and_go_with_their_daemon() {
        let dir = tempfile::tempdir().unwrap();
        {
            let kept = store(dir.path());
            kept.put(&row("d1", "a", TaskState::Running)).unwrap();
            kept.put(&row("d1", "a", TaskState::Interrupted)).unwrap();
            kept.put(&row("d1", "b", TaskState::Pending)).unwrap();
            kept.put(&row("d2", "c", TaskState::Running)).unwrap();
            kept.put_boot("d1", "boot-1").unwrap();
            kept.put_boot("d1", "boot-2").unwrap();
            kept.delete("d1", &TaskId::new("b")).unwrap();
        }
        let kept = store(dir.path());
        let saved = kept.load().unwrap();
        assert_eq!(saved.rows.len(), 2, "{saved:?}");
        let a = saved
            .rows
            .iter()
            .find(|r| r.task == TaskId::new("a"))
            .unwrap();
        assert_eq!((a.state, a.dir.as_str()), (TaskState::Interrupted, "w1"));
        assert_eq!(saved.boots["d1"], "boot-2");
        kept.forget_daemon("d1").unwrap();
        let saved = kept.load().unwrap();
        assert_eq!(saved.rows.len(), 1);
        assert!(saved.boots.is_empty());
    }

    #[test]
    fn an_empty_database_is_an_empty_book() {
        let dir = tempfile::tempdir().unwrap();
        let saved = store(dir.path()).load().unwrap();
        assert!(saved.rows.is_empty() && saved.boots.is_empty());
    }

    #[test]
    fn an_undecodable_row_is_skipped_and_kept_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let kept = store(dir.path());
        kept.put(&row("d1", "good", TaskState::Running)).unwrap();
        kept.put(&row("d1", "bad", TaskState::Running)).unwrap();
        kept.db
            .run(async {
                sqlx::query("UPDATE task_book_rows SET state = 'wat' WHERE task_id = 'bad'")
                    .execute(kept.db.pool())
                    .await
                    .map(|_| ())
            })
            .unwrap();
        let saved = kept.load().unwrap();
        assert_eq!(saved.rows.len(), 1);
        assert_eq!(saved.rows[0].task, TaskId::new("good"));
        let left: (i64,) = kept
            .db
            .run(async {
                sqlx::query_as("SELECT count(*) FROM task_book_rows")
                    .fetch_one(kept.db.pool())
                    .await
            })
            .unwrap();
        assert_eq!(left.0, 2, "the bad row is not deleted");
    }

    #[test]
    fn the_tables_have_no_column_for_a_secret_value() {
        let dir = tempfile::tempdir().unwrap();
        let kept = store(dir.path());
        let columns: Vec<(String,)> = kept
            .db
            .run(async {
                sqlx::query_as(
                    "SELECT name FROM pragma_table_info('task_book_rows') \
                     UNION SELECT name FROM pragma_table_info('daemon_boots')",
                )
                .fetch_all(kept.db.pool())
                .await
            })
            .unwrap();
        let names: Vec<_> = columns.iter().map(|c| c.0.as_str()).collect();
        assert!(
            !names.iter().any(|n| ["token", "secret", "key", "password"]
                .iter()
                .any(|bad| n.contains(bad))),
            "{names:?}"
        );
    }
}
