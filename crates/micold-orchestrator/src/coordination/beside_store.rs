//! What a board transaction writes beside the items (#2915, plan *Design* 3): the row of a worker
//! pod with the unit, the link of its task, the messages and the audit entries that belong to the
//! same change. All of it is stored with the items, or nothing.

use micold_core::access::audit::{AuditEntry, NewAuditEntry};
use micold_core::coordination::board::Phase;
use micold_core::coordination::message::{NewMessage, StoredMessage};
use micold_core::coordination::queue::Judged;
use micold_core::coordination::unit::NewUnit;
use micold_core::sessions::secret_mask::SecretMask;
use sqlx::AnyConnection;

use super::worker_pods_store::PodWrite;

/// How the last start of a task ended without a worker (data-model.md, `queue_tasks`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastStart {
    /// It failed: the task is not told until its coordinator starts it again.
    Failed,
    /// It found no room.
    NoRoom,
}

impl LastStart {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::NoRoom => "no_room",
        }
    }

    /// The end stored as `text`.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "failed" => Some(Self::Failed),
            "no_room" => Some(Self::NoRoom),
            _ => None,
        }
    }
}

/// The writes. The default writes nothing.
#[derive(Default)]
pub struct Beside {
    /// The rows: one that is in another state than it expects takes everything back.
    pub pods: Vec<PodWrite>,
    /// The coordinator whose runtime row goes to `removing`.
    pub removing: Option<String>,
    /// A unit under the id that was chosen when its start was accepted.
    pub unit: Option<(String, NewUnit)>,
    /// A task and the unit that works on it.
    pub link: Option<(String, String)>,
    /// A unit that is `stopped`, when it runs: its worker is lost.
    pub stop: Option<String>,
    /// A unit that is `failed` and parked, when it runs: its worker did not come back (#2968).
    pub failed: Option<String>,
    /// A failed unit that runs again, parked: a user started its session (#2968).
    pub revived: Option<String>,
    /// A unit whose pod goes as its open task has no work for it: one that has takes everything back (#2968).
    pub at_rest: Option<String>,
    /// A task, how its start ended, and the cause.
    pub ended_start: Option<(String, LastStart, Option<String>)>,
    /// Tasks that a refusal for want of room leaves to be told again.
    pub untold: Vec<String>,
    /// Told tasks in TODO that cannot be started now: they are told again once they can.
    pub forgotten: Vec<String>,
    /// Tasks in TODO whose coordinator is told that it can start them. One that is not there any
    /// more takes everything back.
    pub told: Vec<String>,
    /// The cluster had no room: a quiet time begins.
    pub quiet: bool,
    /// A worker pod was placed.
    pub placed: bool,
    /// The messages. One that is stored already is not stored again.
    pub messages: Vec<NewMessage>,
    /// What a look found out about the offers of room (#3230).
    pub offers: Judged,
    /// The offers of room among the messages, as (request id, tasks with their phase): written
    /// with the message, when it is stored.
    pub offered: Vec<(String, Vec<(String, Phase)>)>,
    /// The audit entries.
    pub audits: Vec<NewAuditEntry>,
}

/// What [`Beside`] stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wrote {
    /// The messages that were not stored before.
    pub messages: Vec<StoredMessage>,
    /// The audit entries.
    pub audits: Vec<AuditEntry>,
}

impl Beside {
    /// Whether there is nothing to write.
    pub fn is_empty(&self) -> bool {
        self.pods.is_empty()
            && self.removing.is_none()
            && self.unit.is_none()
            && self.link.is_none()
            && self.stop.is_none()
            && self.failed.is_none()
            && self.revived.is_none()
            && self.at_rest.is_none()
            && self.ended_start.is_none()
            && self.untold.is_empty()
            && self.forgotten.is_empty()
            && self.told.is_empty()
            && !self.quiet
            && !self.placed
            && self.messages.is_empty()
            && self.offers == Judged::default()
            && self.audits.is_empty()
    }

    /// Write all of it in the caller's transaction, which holds the board's lock; `None` when a row
    /// is in another state than expected, on which the caller rolls back. `mask` is for the audit.
    pub(super) async fn write(
        &self,
        conn: &mut AnyConnection,
        tenant: &str,
        now: i64,
        mask: &SecretMask,
    ) -> Result<Option<Wrote>, sqlx::Error> {
        for pod in &self.pods {
            if !super::worker_pods_store::write_in(&mut *conn, tenant, pod).await? {
                return Ok(None);
            }
        }
        if let Some(coordinator) = &self.removing {
            super::coordinator_runtime_store::mark_removing_in(
                &mut *conn,
                tenant,
                coordinator,
                now,
            )
            .await?;
        }
        if let Some((id, unit)) = &self.unit {
            super::units_store::insert_in(&mut *conn, tenant, id, unit, now).await?;
        }
        if let Some((task, unit)) = &self.link {
            if !super::queue_store::link_unit_in(&mut *conn, tenant, task, unit).await? {
                return Ok(None);
            }
        }
        if let Some(unit) = &self.stop {
            super::units_store::stop_in(&mut *conn, tenant, unit).await?;
        }
        if let Some(unit) = &self.failed {
            super::units_store::fail_parked_in(&mut *conn, tenant, unit, now).await?;
        }
        if let Some(unit) = &self.revived {
            super::units_store::revive_in(&mut *conn, tenant, unit).await?;
        }
        let start = |sql: &'static str, task: &str| {
            sqlx::query(sql)
                .bind(tenant.to_owned())
                .bind(task.to_owned())
        };
        if let Some((task, end, cause)) = &self.ended_start {
            start(
                // A failed one waits for its coordinator, so auto-start leaves it alone (#2910).
                "UPDATE queue_tasks SET last_start = $3, start_cause = $4, \
                 auto_start_held = CASE WHEN $5 = 1 THEN 1 ELSE auto_start_held END \
                 WHERE tenant_id = $1 AND id = $2",
                task,
            )
            .bind(end.as_str())
            .bind(cause.clone())
            .bind(i64::from(*end == LastStart::Failed))
            .execute(&mut *conn)
            .await?;
        }
        for task in &self.untold {
            start(
                "UPDATE queue_tasks SET last_start = NULL, start_cause = NULL, told_at = NULL \
                 WHERE tenant_id = $1 AND id = $2",
                task,
            )
            .execute(&mut *conn)
            .await?;
        }
        for task in &self.forgotten {
            start(
                "UPDATE queue_tasks SET told_at = NULL WHERE tenant_id = $1 AND id = $2",
                task,
            )
            .execute(&mut *conn)
            .await?;
        }
        for task in &self.told {
            let done = start(
                "UPDATE queue_tasks SET told_at = $3 WHERE tenant_id = $1 AND id = $2 \
                 AND phase = 'todo' AND COALESCE(last_start, '') <> 'failed'",
                task,
            )
            .bind(now)
            .execute(&mut *conn)
            .await?;
            if done.rows_affected() != 1 {
                return Ok(None);
            }
        }
        if self.quiet {
            super::worker_pods_store::quiet_in(&mut *conn, tenant, now).await?;
        }
        if self.placed {
            super::worker_pods_store::placed_in(&mut *conn, tenant).await?;
        }
        super::capacity_offers_store::apply_in(&mut *conn, tenant, &self.offers, now).await?;
        let mut wrote = Wrote::default();
        for message in &self.messages {
            let stored = super::messages_store::tell_in(&mut *conn, tenant, message, now).await?;
            let offered = self
                .offered
                .iter()
                .find(|(request, _)| *request == message.request_id);
            if let (Some(stored), Some((_, tasks))) = (&stored, offered) {
                super::capacity_offers_store::add_in(
                    &mut *conn,
                    tenant,
                    &stored.id,
                    &message.coordinator,
                    tasks,
                )
                .await?;
            }
            wrote.messages.extend(stored);
        }
        for entry in &self.audits {
            let stored =
                crate::access::audit_store::append_in(&mut *conn, tenant, entry, mask).await?;
            wrote.audits.push(stored);
        }
        Ok(Some(wrote))
    }
}
