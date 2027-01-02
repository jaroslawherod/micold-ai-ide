//! PR monitors over the SQL store (#2778 M6, FR-070..FR-077, migration 0025): one open monitor per
//! (project, repository, number), its record and `version`, and the units linked to it in link
//! order. A read is saved only from the version it was computed against, so two savers never both
//! win (data-model.md, `pr_monitors`).

use crate::platform::store::Keyed;
use std::sync::Arc;

use micold_core::coordination::board::Follow;
use micold_core::coordination::pr_monitor::{
    Ci, CiReason, Mergeable, PrDetails, PrRecord, PrState, Review,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::any::AnyRow;
use sqlx::Row;

use crate::platform::store::StoreHandle;

const COLUMNS: &str = "id, coordinator_id, project, repository, number, state, ci, ci_reason, \
     failing_checks, review, head_sha, url, failed_head, version, ended_at, read_at, created_at, \
     check_details, checks_at, changes_review, mergeable, merge_state, draft, review_required, \
     base, checks_unfinished";

/// The failing checks as stored: a JSON list, or NULL when there are none.
fn failing_json(record: &PrRecord) -> Option<String> {
    (!record.failing_checks.is_empty())
        .then(|| serde_json::to_string(&record.failing_checks).unwrap_or_default())
}

/// The failing checks with their pages as stored.
fn checks_json(record: &PrRecord) -> Option<String> {
    (!record.details.checks.is_empty())
        .then(|| serde_json::to_string(&record.details.checks).unwrap_or_default())
}

/// The review that asks for changes as stored.
fn review_json(record: &PrRecord) -> Option<String> {
    let review = record.details.changes_review.as_ref()?;
    serde_json::to_string(review).ok()
}

/// What the board needs of a stored PR (#2814, migration 0027).
pub(crate) fn details_of(row: &AnyRow) -> Result<PrDetails, sqlx::Error> {
    let checks: Option<String> = row.try_get("check_details")?;
    let review: Option<String> = row.try_get("changes_review")?;
    Ok(PrDetails {
        checks: checks
            .and_then(|c| serde_json::from_str(&c).ok())
            .unwrap_or_default(),
        checks_key: row.try_get("checks_at")?,
        checks_unfinished: row.try_get::<i64, _>("checks_unfinished")? != 0,
        changes_review: review.and_then(|r| serde_json::from_str(&r).ok()),
        mergeable: Mergeable::parse(&row.try_get::<String, _>("mergeable")?).unwrap_or_default(),
        merge_state: row.try_get("merge_state")?,
        draft: row.try_get::<i64, _>("draft")? != 0,
        review_required: row.try_get::<i64, _>("review_required")? != 0,
        base: row.try_get("base")?,
    })
}

/// One stored monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Runtime-set id.
    pub id: String,
    /// The registrant, who gets the coordinator's copies.
    pub coordinator: String,
    /// The project's registry identity.
    pub project: String,
    /// The repository's label.
    pub repository: String,
    /// The PR number.
    pub number: u64,
    /// What the runtime knows of it.
    pub record: PrRecord,
    /// +1 on every stored transition; keys the events.
    pub version: u64,
    /// Set when the monitor ended (FR-075).
    pub ended_at: Option<i64>,
    /// Unix seconds of the last read.
    pub read_at: i64,
}

impl Monitor {
    /// The feed key `<project>/<repository>#<number>`.
    pub fn key(&self) -> String {
        format!("{}/{}#{}", self.project, self.repository, self.number)
    }
}

/// A unit linked to a monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The monitor.
    pub monitor: String,
    /// The unit.
    pub unit: String,
    /// Link order: larger is later.
    pub seq: i64,
    /// A lookup found it and it was not reported since: the board does not read it (#2900).
    pub only_monitored: bool,
}

/// What a registration found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Registered {
    /// The monitor (new or found), linked to the unit when one was named.
    Monitor(Box<Monitor>),
    /// The PR is monitored for another coordinator: nothing linked (FR-070).
    Elsewhere,
}

/// The PR monitors of one tenant.
pub struct SqlPrStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlPrStore {
    /// The monitors of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    fn decode(row: &AnyRow) -> Result<Option<Monitor>, sqlx::Error> {
        let text = |name: &str| row.try_get::<String, _>(name);
        let (Some(state), Some(ci), Some(review)) = (
            PrState::parse(&text("state")?),
            Ci::parse(&text("ci")?),
            Review::parse(&text("review")?),
        ) else {
            return Ok(None);
        };
        let reason: Option<String> = row.try_get("ci_reason")?;
        let failing: Option<String> = row.try_get("failing_checks")?;
        let number: i64 = row.try_get("number")?;
        let version: i64 = row.try_get("version")?;
        Ok(Some(Monitor {
            id: text("id")?,
            coordinator: text("coordinator_id")?,
            project: text("project")?,
            repository: text("repository")?,
            number: u64::try_from(number).unwrap_or(0),
            record: PrRecord {
                state,
                ci,
                ci_reason: reason.as_deref().and_then(CiReason::parse),
                failing_checks: failing
                    .and_then(|f| serde_json::from_str(&f).ok())
                    .unwrap_or_default(),
                review,
                head: row.try_get("head_sha")?,
                url: row.try_get("url")?,
                failed_head: row.try_get("failed_head")?,
                details: details_of(row)?,
            },
            version: u64::try_from(version).unwrap_or(0),
            ended_at: row.try_get("ended_at")?,
            read_at: row.try_get("read_at")?,
        }))
    }

    fn rows(&self, rows: &[std::sync::Arc<AnyRow>]) -> Result<Vec<Monitor>, StoreError> {
        rows.iter()
            .map(|r| {
                Self::decode(r)
                    .map_err(|e| self.db.corrupt(format!("a PR monitor row: {e}")))?
                    .ok_or_else(|| self.db.corrupt("a PR monitor row has an unknown value"))
            })
            .collect()
    }

    fn select(&self, filter: &str, bind: Option<String>) -> Result<Vec<Monitor>, StoreError> {
        let sql = format!("SELECT {COLUMNS} FROM pr_monitors WHERE tenant_id = $1{filter}");
        let query = Keyed {
            select: &sql,
            key: "id",
            column: "id",
            group: "",
            order: &["created_at", "number", "id"],
        };
        let tenant = self.tenant();
        let binds: Vec<&str> = std::iter::once(tenant.as_str())
            .chain(bind.as_deref())
            .collect();
        let rows = self.db.run(self.db.select_keyed(&query, &binds))?;
        self.rows(&rows)
    }

    /// The units that work on a task of a queue.
    pub fn item_units(&self) -> Result<std::collections::BTreeSet<String>, StoreError> {
        self.units_of_items("")
    }

    /// The units of the items that did not end.
    pub fn open_item_units(&self) -> Result<std::collections::BTreeSet<String>, StoreError> {
        self.units_of_items(
            " AND phase IN ('todo', 'plan', 'implement', 'ci', 'review_ship', 'handoff')",
        )
    }

    /// The units of the open items of which more pull requests are to come: the worker said so, or
    /// a part merged and the next one has not ended the task (#2814 FR-039); and those in HANDOFF,
    /// whose worker is still asked (#3159).
    pub fn units_with_more_to_come(
        &self,
    ) -> Result<std::collections::BTreeSet<String>, StoreError> {
        let sql = "SELECT id, unit_id, follow, phase FROM queue_tasks WHERE tenant_id = $1 \
             AND unit_id IS NOT NULL AND (phase = 'handoff' OR follow IS NOT NULL \
             AND phase IN ('todo', 'plan', 'implement', 'ci', 'review_ship'))";
        let query = Keyed {
            select: sql,
            key: "id",
            column: "id",
            group: "",
            order: &[],
        };
        let rows = self
            .db
            .run(self.db.select_keyed(&query, &[&self.tenant()]))?;
        rows.iter()
            .map(|row| {
                let text: Option<String> = row.try_get("follow")?;
                let follow: Option<Follow> = text
                    .map(|text| serde_json::from_str(&text))
                    .transpose()
                    .map_err(|e| sqlx::Error::Decode(e.into()))?;
                let phase: String = row.try_get("phase")?;
                let more = phase == "handoff" || follow.is_some_and(|f| f.more || f.parts > 0);
                more.then(|| row.try_get::<String, _>("unit_id"))
                    .transpose()
            })
            .filter_map(Result::transpose)
            .collect::<Result<_, sqlx::Error>>()
            .map_err(|e| self.db.corrupt(format!("what a worker said follows: {e}")))
    }

    /// The units of the items on hold (#2956).
    pub fn held_item_units(&self) -> Result<std::collections::BTreeSet<String>, StoreError> {
        self.units_of_items(" AND on_hold_at IS NOT NULL")
    }

    fn units_of_items(
        &self,
        which: &str,
    ) -> Result<std::collections::BTreeSet<String>, StoreError> {
        self.db.run(async {
            let sql = format!(
                "SELECT id, unit_id FROM queue_tasks WHERE tenant_id = $1 \
                 AND unit_id IS NOT NULL{which}"
            );
            let query = Keyed {
                select: &sql,
                key: "id",
                column: "id",
                group: "",
                order: &[],
            };
            self.db
                .select_keyed(&query, &[&self.tenant()])
                .await?
                .iter()
                .map(|row| row.try_get("unit_id"))
                .collect()
        })
    }

    /// Every monitor of `coordinator` (every coordinator with `None`), ended ones too.
    pub fn list(&self, coordinator: Option<&str>) -> Result<Vec<Monitor>, StoreError> {
        match coordinator {
            Some(c) => self.select(" AND coordinator_id = $2", Some(c.to_owned())),
            None => self.select("", None),
        }
    }

    /// The monitors still open, which the poller reads.
    pub fn open(&self) -> Result<Vec<Monitor>, StoreError> {
        self.select(" AND ended_at IS NULL", None)
    }

    /// One monitor.
    pub fn get(&self, id: &str) -> Result<Option<Monitor>, StoreError> {
        Ok(self.select(" AND id = $2", Some(id.to_owned()))?.pop())
    }

    /// Every link, in link order.
    pub fn links(&self) -> Result<Vec<Link>, StoreError> {
        let sql = "SELECT monitor_id, unit_id, linked_seq, only_monitored FROM pr_monitor_units \
             WHERE tenant_id = $1";
        let query = Keyed {
            select: sql,
            key: "monitor_id",
            column: "monitor_id",
            group: "",
            order: &["linked_seq"],
        };
        let rows = self
            .db
            .run(self.db.select_keyed(&query, &[&self.tenant()]))?;
        rows.iter()
            .map(|r| {
                Ok(Link {
                    monitor: r.try_get("monitor_id")?,
                    unit: r.try_get("unit_id")?,
                    seq: r.try_get("linked_seq")?,
                    only_monitored: r.try_get::<i64, _>("only_monitored")? != 0,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(|e| self.db.corrupt(format!("a PR monitor link: {e}")))
    }

    /// Register (or find) the open monitor of (`project`, `repository`, `number`) for
    /// `coordinator` and link `unit` to it, in one transaction. A second registration of the same
    /// PR changes nothing; one from another coordinator is [`Registered::Elsewhere`]. A new monitor
    /// of a PR an ended monitor watched starts from that one's record and version, so a state it
    /// already reported (merged, a failing head) is not reported again (FR-073, FR-075).
    pub fn register(
        &self,
        coordinator: &str,
        project: &str,
        repository: &str,
        number: u64,
        unit: Option<&str>,
        now: i64,
    ) -> Result<Registered, StoreError> {
        self.link(coordinator, project, repository, number, unit, now, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn link(
        &self,
        coordinator: &str,
        project: &str,
        repository: &str,
        number: u64,
        unit: Option<&str>,
        now: i64,
        only_monitored: bool,
    ) -> Result<Registered, StoreError> {
        let number = i64::try_from(number).unwrap_or(i64::MAX);
        let new_id = uuid::Uuid::new_v4().to_string();
        let sql = format!(
            "SELECT {COLUMNS} FROM pr_monitors WHERE tenant_id = $1 AND project = $2 \
             AND repository = $3 AND number = $4 AND ended_at IS NULL"
        );
        let ended_sql = format!(
            "SELECT {COLUMNS} FROM pr_monitors WHERE tenant_id = $1 AND project = $2 \
             AND repository = $3 AND number = $4 AND ended_at IS NOT NULL \
             ORDER BY ended_at DESC, version DESC LIMIT 1"
        );
        let found = self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let row = sqlx::query(&sql)
                .bind(self.tenant())
                .bind(project.to_owned())
                .bind(repository.to_owned())
                .bind(number)
                .fetch_optional(&mut *tx)
                .await?;
            let (id, owner) = match row {
                Some(row) => (
                    row.try_get::<String, _>("id")?,
                    row.try_get::<String, _>("coordinator_id")?,
                ),
                None => {
                    let ended = sqlx::query(&ended_sql)
                        .bind(self.tenant())
                        .bind(project.to_owned())
                        .bind(repository.to_owned())
                        .bind(number)
                        .fetch_optional(&mut *tx)
                        .await?;
                    let seed = match ended.as_ref().map(Self::decode).transpose()? {
                        Some(Some(m)) => (m.record, i64::try_from(m.version).unwrap_or(1)),
                        _ => (PrRecord::new(), 1),
                    };
                    let (record, version) = seed;
                    sqlx::query(
                        "INSERT INTO pr_monitors (tenant_id, id, coordinator_id, project, \
                         repository, number, state, ci, ci_reason, failing_checks, review, \
                         head_sha, url, failed_head, version, ended_at, read_at, created_at, \
                         check_details, checks_at, changes_review, mergeable, merge_state, draft, \
                         review_required, base, checks_unfinished) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, \
                         $15, NULL, 0, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25)",
                    )
                    .bind(self.tenant())
                    .bind(new_id.clone())
                    .bind(coordinator.to_owned())
                    .bind(project.to_owned())
                    .bind(repository.to_owned())
                    .bind(number)
                    .bind(record.state.as_str().to_owned())
                    .bind(record.ci.as_str().to_owned())
                    .bind(record.ci_reason.map(|r| r.as_str().to_owned()))
                    .bind(failing_json(&record))
                    .bind(record.review.as_str().to_owned())
                    .bind(record.head.clone())
                    .bind(record.url.clone())
                    .bind(record.failed_head.clone())
                    .bind(version)
                    .bind(now)
                    .bind(checks_json(&record))
                    .bind(record.details.checks_key.clone())
                    .bind(review_json(&record))
                    .bind(record.details.mergeable.as_str().to_owned())
                    .bind(record.details.merge_state.clone())
                    .bind(i64::from(record.details.draft))
                    .bind(i64::from(record.details.review_required))
                    .bind(record.details.base.clone())
                    .bind(i64::from(record.details.checks_unfinished))
                    .execute(&mut *tx)
                    .await?;
                    (new_id.clone(), coordinator.to_owned())
                }
            };
            if owner != coordinator {
                return Ok(None);
            }
            if let Some(unit) = unit {
                let seq: i64 = sqlx::query(
                    "SELECT COALESCE(MAX(linked_seq), 0) AS s FROM pr_monitor_units \
                     WHERE tenant_id = $1",
                )
                .bind(self.tenant())
                .fetch_one(&mut *tx)
                .await?
                .try_get("s")?;
                // A report clears the mark of a lookup and takes its place in the link order; a
                // lookup changes no link that is there (#2900 FR-012).
                let insert = if only_monitored {
                    "INSERT INTO pr_monitor_units \
                     (tenant_id, monitor_id, unit_id, linked_seq, only_monitored) \
                     VALUES ($1, $2, $3, $4, 1) ON CONFLICT DO NOTHING"
                } else {
                    "INSERT INTO pr_monitor_units (tenant_id, monitor_id, unit_id, linked_seq) \
                     VALUES ($1, $2, $3, $4) ON CONFLICT (tenant_id, monitor_id, unit_id) \
                     DO UPDATE SET only_monitored = 0, linked_seq = excluded.linked_seq \
                     WHERE pr_monitor_units.only_monitored = 1"
                };
                sqlx::query(insert)
                    .bind(self.tenant())
                    .bind(id.clone())
                    .bind(unit.to_owned())
                    .bind(seq + 1)
                    .execute(&mut *tx)
                    .await?;
                // The task's link to it, which never ends (#3247 R4).
                let pr = format!("{repository}#{number}");
                super::settings_store::link_unit_in(&mut tx, &self.tenant(), unit, &pr).await?;
            }
            tx.commit().await?;
            Ok(Some(id))
        })?;
        match found {
            None => Ok(Registered::Elsewhere),
            Some(id) => self
                .get(&id)?
                .map(|m| Registered::Monitor(Box::new(m)))
                .ok_or_else(|| self.db.corrupt("a registered PR monitor is gone")),
        }
    }

    /// [`Self::register`] for a pull request of `unit` that a lookup found (#2900 FR-002).
    pub fn monitor_only(
        &self,
        coordinator: &str,
        project: &str,
        repository: &str,
        number: u64,
        unit: &str,
        now: i64,
    ) -> Result<Registered, StoreError> {
        self.link(
            coordinator,
            project,
            repository,
            number,
            Some(unit),
            now,
            true,
        )
    }

    /// Save `record` read at `now` over the monitor still at `version`; `bump` adds 1 to the
    /// version (a stored transition). `read_started`, Unix milliseconds, is when a successful read
    /// began; an unreadable cycle leaves the last one (#2814). Whether it was saved.
    #[allow(clippy::too_many_arguments)]
    pub fn save(
        &self,
        id: &str,
        version: u64,
        record: &PrRecord,
        bump: bool,
        now: i64,
        read_started: Option<i64>,
    ) -> Result<bool, StoreError> {
        let failing = failing_json(record);
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE pr_monitors SET state = $3, ci = $4, ci_reason = $5, failing_checks = $6, \
                 review = $7, head_sha = $8, url = $9, version = version + $10, read_at = $11, \
                 failed_head = $13, facts_at = COALESCE($14, facts_at), \
                 check_details = $15, checks_at = $16, changes_review = $17, mergeable = $18, \
                 merge_state = $19, draft = $20, review_required = $21, base = $22, \
                 checks_unfinished = $23 \
                 WHERE tenant_id = $1 AND id = $2 AND version = $12",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(record.state.as_str().to_owned())
            .bind(record.ci.as_str().to_owned())
            .bind(record.ci_reason.map(|r| r.as_str().to_owned()))
            .bind(failing)
            .bind(record.review.as_str().to_owned())
            .bind(record.head.clone())
            .bind(record.url.clone())
            .bind(i64::from(bump))
            .bind(now)
            .bind(i64::try_from(version).unwrap_or(i64::MAX))
            .bind(record.failed_head.clone())
            .bind(read_started)
            .bind(checks_json(record))
            .bind(record.details.checks_key.clone())
            .bind(review_json(record))
            .bind(record.details.mergeable.as_str().to_owned())
            .bind(record.details.merge_state.clone())
            .bind(i64::from(record.details.draft))
            .bind(i64::from(record.details.review_required))
            .bind(record.details.base.clone())
            .bind(i64::from(record.details.checks_unfinished))
            .execute(self.db.pool())
            .await
            .map(|r| r.rows_affected())
        })?;
        Ok(changed == 1)
    }

    /// End the monitor (FR-075); its record stays readable.
    pub fn end(&self, id: &str, now: i64) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE pr_monitors SET ended_at = $3 \
                 WHERE tenant_id = $1 AND id = $2 AND ended_at IS NULL",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(now)
            .execute(self.db.pool())
            .await
            .map(|r| r.rows_affected())
        })?;
        Ok(changed == 1)
    }

    /// Remove `coordinator`'s monitors and their links (the coordinator was removed, FR-075).
    pub fn remove_coordinator(&self, coordinator: &str) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "DELETE FROM pr_monitor_units WHERE tenant_id = $1 AND monitor_id IN \
                 (SELECT id FROM pr_monitors WHERE tenant_id = $1 AND coordinator_id = $2)",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .execute(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM pr_monitors WHERE tenant_id = $1 AND coordinator_id = $2")
                .bind(self.tenant())
                .bind(coordinator.to_owned())
                .execute(&mut *tx)
                .await?;
            tx.commit().await
        })
    }
}
