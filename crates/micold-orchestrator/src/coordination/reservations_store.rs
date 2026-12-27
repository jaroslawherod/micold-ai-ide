//! Placement reservations over the SQL store (#2778 M2, FR-012, migration 0022): a claim on a
//! daemon's start-gate headroom while a start is in flight. One open reservation per unit key; a
//! reservation older than [`RESERVATION_SECS`] counts for nothing; an orchestrator start deletes
//! every row (data-model.md, `placement_reservations`).

use std::sync::Arc;

use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;

use crate::platform::store::StoreHandle;

/// How long an unconfirmed reservation holds headroom (SC-006).
pub const RESERVATION_SECS: i64 = 120;

/// The outcome of [`SqlReservationStore::reserve`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reserve {
    /// The claim is held under this id until released or expired.
    Held(String),
    /// Another start for the same unit key holds an unexpired reservation.
    InFlight,
}

/// The reservations of one tenant.
pub struct SqlReservationStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlReservationStore {
    /// The reservations of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Reserve headroom on `daemon` for `unit_key` at `now` (unix seconds). An expired
    /// reservation for the key gives way in the same transaction.
    pub fn reserve(&self, daemon: &str, unit_key: &str, now: i64) -> Result<Reserve, StoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "DELETE FROM placement_reservations \
                 WHERE tenant_id = $1 AND unit_ref = $2 AND expires_at <= $3",
            )
            .bind(self.tenant())
            .bind(unit_key.to_owned())
            .bind(now)
            .execute(&mut *tx)
            .await?;
            let inserted = sqlx::query(
                "INSERT INTO placement_reservations \
                 (tenant_id, id, daemon_id, unit_ref, created_at, expires_at) \
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
            )
            .bind(self.tenant())
            .bind(id.clone())
            .bind(daemon.to_owned())
            .bind(unit_key.to_owned())
            .bind(now)
            .bind(now + RESERVATION_SECS)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            tx.commit().await?;
            Ok(if inserted == 1 {
                Reserve::Held(id)
            } else {
                Reserve::InFlight
            })
        })
    }

    /// Release reservation `id`: its start was confirmed or failed.
    pub fn release(&self, id: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query("DELETE FROM placement_reservations WHERE tenant_id = $1 AND id = $2")
                .bind(self.tenant())
                .bind(id.to_owned())
                .execute(self.db.pool())
                .await
                .map(|_| ())
        })
    }

    /// How many unexpired reservations `daemon` holds at `now`.
    pub fn held(&self, daemon: &str, now: i64) -> Result<u32, StoreError> {
        let (count,): (i64,) = self.db.run(async {
            sqlx::query_as(
                "SELECT COUNT(*) FROM placement_reservations \
                 WHERE tenant_id = $1 AND daemon_id = $2 AND expires_at > $3",
            )
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .bind(now)
            .fetch_one(self.db.pool())
            .await
        })?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Delete every reservation of the tenant (orchestrator start); how many went.
    pub fn clear_all(&self) -> Result<u64, StoreError> {
        self.db.run(async {
            sqlx::query("DELETE FROM placement_reservations WHERE tenant_id = $1")
                .bind(self.tenant())
                .execute(self.db.pool())
                .await
                .map(|r| r.rows_affected())
        })
    }
}
