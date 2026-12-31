//! The offers of room that still count (#3230 research R9, data-model.md `capacity_offers`): one row
//! for each task of a `capacity_free`, written with its message.

use std::sync::Arc;

use micold_core::coordination::board::Phase;
use micold_core::coordination::queue::{Judged, OfferRow};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row};

use crate::platform::store::StoreHandle;

/// The offers of one tenant.
pub struct SqlOfferStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlOfferStore {
    /// The offers of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Every row, with what became of its message.
    pub fn rows(&self) -> Result<Vec<OfferRow>, StoreError> {
        let rows = self.db.run(async {
            sqlx::query(
                "SELECT o.message_id, o.coordinator_id, o.task_id, o.phase, o.held, \
                 s.acked_at, s.withdrawn_at FROM capacity_offers o JOIN message_state s \
                 ON s.tenant_id = o.tenant_id AND s.message_id = o.message_id \
                 WHERE o.tenant_id = $1 ORDER BY o.message_id, o.task_id",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?
            .iter()
            .map(decode)
            .collect::<Result<Vec<_>, _>>()
        })?;
        Ok(rows.into_iter().flatten().collect())
    }

    /// Write the offer of `message`: `tasks`, each with the phase it would enter.
    pub fn add(
        &self,
        message: &str,
        coordinator: &str,
        tasks: &[(String, Phase)],
    ) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            add_in(&mut tx, &self.tenant(), message, coordinator, tasks).await?;
            tx.commit().await
        })
    }

    /// Write what a look found out about the offers.
    pub fn apply(&self, judged: &Judged, now: i64) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            apply_in(&mut tx, &self.tenant(), judged, now).await?;
            tx.commit().await
        })
    }

    /// Drop `coordinator`'s rows: it started a task or was refused one, or it was removed.
    pub fn remove_coordinator(&self, coordinator: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query("DELETE FROM capacity_offers WHERE tenant_id = $1 AND coordinator_id = $2")
                .bind(self.tenant())
                .bind(coordinator.to_owned())
                .execute(self.db.pool())
                .await
                .map(|_| ())
        })
    }
}

/// The row, or `None` for a phase that this build does not know.
fn decode(row: &AnyRow) -> Result<Option<OfferRow>, sqlx::Error> {
    let text = |name: &str| row.try_get::<String, _>(name);
    let Some(phase) = Phase::parse(&text("phase")?) else {
        return Ok(None);
    };
    Ok(Some(OfferRow {
        message: text("message_id")?,
        coordinator: text("coordinator_id")?,
        task: text("task_id")?,
        phase,
        held: row.try_get::<i64, _>("held")? == 1,
        acked: row.try_get::<Option<i64>, _>("acked_at")?.is_some(),
        withdrawn: row.try_get::<Option<i64>, _>("withdrawn_at")?.is_some(),
    }))
}

/// [`SqlOfferStore::add`] in the caller's transaction. An offer is written as held.
pub(super) async fn add_in(
    conn: &mut AnyConnection,
    tenant: &str,
    message: &str,
    coordinator: &str,
    tasks: &[(String, Phase)],
) -> Result<(), sqlx::Error> {
    for (task, phase) in tasks {
        sqlx::query(
            "INSERT INTO capacity_offers (tenant_id, message_id, task_id, coordinator_id, phase, \
             held) VALUES ($1, $2, $3, $4, $5, 1)",
        )
        .bind(tenant.to_owned())
        .bind(message.to_owned())
        .bind(task.clone())
        .bind(coordinator.to_owned())
        .bind(phase.as_str())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// [`SqlOfferStore::apply`] in the caller's transaction. An offer that was acknowledged meanwhile
/// is neither withdrawn nor does its `held` change.
pub(super) async fn apply_in(
    conn: &mut AnyConnection,
    tenant: &str,
    judged: &Judged,
    now: i64,
) -> Result<(), sqlx::Error> {
    for (message, task) in &judged.spent {
        sqlx::query(
            "DELETE FROM capacity_offers WHERE tenant_id = $1 AND message_id = $2 AND task_id = $3",
        )
        .bind(tenant.to_owned())
        .bind(message.clone())
        .bind(task.clone())
        .execute(&mut *conn)
        .await?;
    }
    for message in &judged.withdrawn {
        let done = sqlx::query(
            "UPDATE message_state SET withdrawn_at = $3 WHERE tenant_id = $1 AND message_id = $2 \
             AND acked_at IS NULL AND withdrawn_at IS NULL",
        )
        .bind(tenant.to_owned())
        .bind(message.clone())
        .bind(now)
        .execute(&mut *conn)
        .await?;
        if done.rows_affected() == 1 {
            sqlx::query("DELETE FROM capacity_offers WHERE tenant_id = $1 AND message_id = $2")
                .bind(tenant.to_owned())
                .bind(message.clone())
                .execute(&mut *conn)
                .await?;
        }
    }
    for (message, held) in &judged.held {
        sqlx::query(
            "UPDATE capacity_offers SET held = $3 WHERE tenant_id = $1 AND message_id = $2 \
             AND EXISTS (SELECT 1 FROM message_state s WHERE s.tenant_id = $1 \
             AND s.message_id = $2 AND s.acked_at IS NULL)",
        )
        .bind(tenant.to_owned())
        .bind(message.clone())
        .bind(i64::from(*held))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
