//! Which steps of each task's flow ran, and what became of the reports of its pull requests (#3061,
//! migration 0053). A row counts only for the flow that the task has now.

use crate::platform::store::{Keyed, Reading};
use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::coordination::task_steps::{MissingStep, ShortSteps, StepsView};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::TaskStepsRow;
use sqlx::{AnyConnection, Row};

use crate::platform::store::StoreHandle;

/// When a worker's journal was made, Unix milliseconds, and how often it changed.
pub type Told = (i64, i64);

/// What a client compares to see that the steps changed.
pub(super) fn version((began, changes): Told) -> String {
    format!("{began}.{changes}")
}

/// The stored steps of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSteps {
    /// What they were read from.
    pub told: Told,
    /// They.
    pub view: StepsView,
    /// When they were told, Unix seconds.
    pub told_at: i64,
}

/// A pull request by the label of its repository and its number.
pub type PrKey = (String, u64);

/// `key` as people and agents read it.
pub fn pr_text((repository, number): &PrKey) -> String {
    format!("{repository}#{number}")
}

/// The report of a pull request that was refused and stands (FR-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandingRefusal {
    /// The commit it was refused for.
    pub commit: String,
    /// The steps that did not pass for it.
    pub missing: Vec<MissingStep>,
    /// When its judgement began, before GitHub was read for it, Unix milliseconds.
    pub at: i64,
}

/// The last accepted report of a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedReport {
    /// The commit it was accepted for; empty when it was not read.
    pub commit: String,
    /// When its judgement began, Unix milliseconds.
    pub at: i64,
}

/// What became of the reports of one pull request in the present start of its task.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrReports {
    /// The last accepted one.
    pub accepted: Option<AcceptedReport>,
    /// The refusal that stands.
    pub refusal: Option<StandingRefusal>,
}

/// The same of every pull request, by task.
pub type StepReports = BTreeMap<String, BTreeMap<PrKey, PrReports>>;

/// The steps of the tasks of one tenant.
pub struct SqlTaskStepsStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlTaskStepsStore {
    /// The steps of the tasks of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    /// The steps of `task`; `None` when none of its present start are known.
    pub fn get(&self, task: &str) -> Result<Option<StoredSteps>, StoreError> {
        self.db.run(async {
            let row = sqlx::query(
                "SELECT s.began, s.changes, s.view, s.told_at FROM task_steps s \
                 JOIN task_flows f ON f.tenant_id = s.tenant_id AND f.task_id = s.task_id \
                 AND f.digest = s.digest WHERE s.tenant_id = $1 AND s.task_id = $2",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            let view = serde_json::from_str(&row.try_get::<String, _>("view")?)
                .map_err(|e| sqlx::Error::Decode(e.into()))?;
            Ok(Some(StoredSteps {
                told: (row.try_get("began")?, row.try_get("changes")?),
                view,
                told_at: row.try_get("told_at")?,
            }))
        })
    }

    /// The last view that was stored for `task`, of whichever start, with the digest and the journal it
    /// was read from: its review rounds count on in the next one (#3062 FR-023).
    pub fn last(&self, task: &str) -> Result<Option<(String, i64, StepsView)>, StoreError> {
        self.db.run(async {
            let row = sqlx::query(
                "SELECT digest, began, view FROM task_steps WHERE tenant_id = $1 AND task_id = $2",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            let view = serde_json::from_str(&row.try_get::<String, _>("view")?)
                .map_err(|e| sqlx::Error::Decode(e.into()))?;
            Ok(Some((row.try_get("digest")?, row.try_get("began")?, view)))
        })
    }

    /// How far each task is with the steps of its present start, as the board shows it.
    pub fn short(&self) -> Result<BTreeMap<String, TaskStepsRow>, StoreError> {
        self.db.run(async {
            let sql = "SELECT s.task_id, s.began, s.changes, s.short FROM task_steps s \
                 JOIN task_flows f ON f.tenant_id = s.tenant_id AND f.task_id = s.task_id \
                 AND f.digest = s.digest WHERE s.tenant_id = $1";
            let query = Keyed {
                select: sql,
                key: "s.task_id",
                column: "task_id",
                group: "",
                order: &[],
            };
            let rows = self
                .db
                .select_keyed(&query, &[self.tenant.as_str()])
                .await?;
            let short = rows.iter().map(|row| {
                let short: ShortSteps = serde_json::from_str(&row.try_get::<String, _>("short")?)
                    .map_err(|e| sqlx::Error::Decode(e.into()))?;
                let steps = TaskStepsRow {
                    known: true,
                    version: Some(version((row.try_get("began")?, row.try_get("changes")?))),
                    standing: short.standing,
                    flow: short.flow,
                    passed: short.passed,
                    total: short.total,
                };
                Ok((row.try_get("task_id")?, steps))
            });
            short.collect()
        })
    }

    /// The commit of the last accepted report of `pr` in the present start of `task`.
    pub(super) fn accepted(&self, task: &str, pr: &PrKey) -> Result<Option<String>, StoreError> {
        let all = self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            reports_in(
                &mut Reading::fresh(&self.db, &mut conn),
                self.tenant.as_str(),
            )
            .await
        })?;
        let of = all.get(task).and_then(|of| of.get(pr));
        Ok(of
            .and_then(|of| of.accepted.as_ref())
            .map(|one| one.commit.clone()))
    }

    /// The digest of the present flow of `task`, and what its stored steps were read from: all that says
    /// whether a report is news, without reading the flow.
    pub(super) fn latest(&self, task: &str) -> Result<Option<(String, Option<Told>)>, StoreError> {
        self.db.run(async {
            let row = sqlx::query(
                "SELECT f.digest, s.began, s.changes FROM task_flows f \
                 LEFT JOIN task_steps s ON s.tenant_id = f.tenant_id AND s.task_id = f.task_id \
                 AND s.digest = f.digest WHERE f.tenant_id = $1 AND f.task_id = $2",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            let began: Option<i64> = row.try_get("began")?;
            let changes: Option<i64> = row.try_get("changes")?;
            Ok(Some((row.try_get("digest")?, began.zip(changes))))
        })
    }

    /// Stores `view` as that of `task` in the start that `digest` names, unless the task has another flow
    /// by now or later steps are stored. Whether it was stored.
    pub(super) fn put(
        &self,
        task: &str,
        digest: &str,
        (began, changes): Told,
        view: &StepsView,
        now: i64,
    ) -> Result<bool, StoreError> {
        self.db.run(async {
            let text = |value: serde_json::Result<String>| {
                value.map_err(|e| sqlx::Error::Encode(e.into()))
            };
            let short = text(serde_json::to_string(&view.short()))?;
            let view = text(serde_json::to_string(view))?;
            let wrote = sqlx::query(
                "INSERT INTO task_steps \
                 (tenant_id, task_id, digest, began, changes, view, short, told_at) \
                 SELECT tenant_id, task_id, digest, $4, $5, $6, $7, $8 FROM task_flows \
                 WHERE tenant_id = $1 AND task_id = $2 AND digest = $3 \
                 ON CONFLICT (tenant_id, task_id) DO UPDATE SET digest = excluded.digest, \
                 began = excluded.began, changes = excluded.changes, view = excluded.view, \
                 short = excluded.short, told_at = excluded.told_at \
                 WHERE task_steps.digest <> excluded.digest OR task_steps.began < excluded.began \
                 OR (task_steps.began = excluded.began AND task_steps.changes < excluded.changes)",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .bind(digest.to_owned())
            .bind(began)
            .bind(changes)
            .bind(view)
            .bind(short)
            .bind(now)
            .execute(self.db.pool())
            .await?;
            Ok(wrote.rows_affected() == 1)
        })
    }
}

/// What became of the reports of the present start of each task.
pub(super) async fn reports_in(
    read: &mut Reading<'_>,
    tenant: &str,
) -> Result<StepReports, sqlx::Error> {
    let mut all = StepReports::new();
    let sql = "SELECT r.task_id, r.repository, r.number, r.accepted_commit, r.accepted_at, \
         r.refused_commit, r.missing, r.refused_at FROM step_reports r JOIN task_flows f ON f.tenant_id = r.tenant_id \
         AND f.task_id = r.task_id AND f.digest = r.digest WHERE r.tenant_id = $1";
    let query = Keyed {
        select: sql,
        key: "r.task_id",
        column: "task_id",
        group: "",
        order: &["task_id", "repository", "number"],
    };
    for row in read.keyed(&query, &[tenant]).await?.iter() {
        let commit: Option<String> = row.try_get("refused_commit")?;
        let missing: Option<String> = row.try_get("missing")?;
        let at: Option<i64> = row.try_get("refused_at")?;
        let refusal = match (commit, missing, at) {
            (Some(commit), Some(missing), Some(at)) => Some(StandingRefusal {
                commit,
                missing: serde_json::from_str(&missing)
                    .map_err(|e| sqlx::Error::Decode(e.into()))?,
                at,
            }),
            _ => None,
        };
        let number = u64::try_from(row.try_get::<i64, _>("number")?).unwrap_or(0);
        let commit: Option<String> = row.try_get("accepted_commit")?;
        let at: Option<i64> = row.try_get("accepted_at")?;
        let accepted = commit.zip(at);
        let reports = PrReports {
            accepted: accepted.map(|(commit, at)| AcceptedReport { commit, at }),
            refusal,
        };
        let task: String = row.try_get("task_id")?;
        let key = (row.try_get("repository")?, number);
        all.entry(task).or_default().insert(key, reports);
    }
    Ok(all)
}

/// Stores what differs in `after` from `before`, for the flow that each task has now.
pub(super) async fn write_reports_in(
    conn: &mut AnyConnection,
    tenant: &str,
    before: &StepReports,
    after: &StepReports,
) -> Result<(), sqlx::Error> {
    for (task, of) in after {
        let old = before.get(task);
        for (key, reports) in of {
            if old.and_then(|old| old.get(key)) == Some(reports) {
                continue;
            }
            let refusal = reports.refusal.as_ref();
            let missing = refusal.map(|r| serde_json::to_string(&r.missing));
            let missing = missing
                .transpose()
                .map_err(|e| sqlx::Error::Encode(e.into()))?;
            sqlx::query(
                "INSERT INTO step_reports (tenant_id, task_id, repository, number, digest, \
                 accepted_commit, accepted_at, refused_commit, missing, refused_at) \
                 SELECT tenant_id, task_id, $3, $4, digest, $5, $6, $7, $8, $9 FROM task_flows \
                 WHERE tenant_id = $1 AND task_id = $2 \
                 ON CONFLICT (tenant_id, task_id, repository, number) DO UPDATE SET \
                 digest = excluded.digest, accepted_commit = excluded.accepted_commit, \
                 accepted_at = excluded.accepted_at, refused_commit = excluded.refused_commit, \
                 missing = excluded.missing, refused_at = excluded.refused_at",
            )
            .bind(tenant.to_owned())
            .bind(task.clone())
            .bind(key.0.clone())
            .bind(i64::try_from(key.1).unwrap_or(i64::MAX))
            .bind(reports.accepted.as_ref().map(|one| one.commit.clone()))
            .bind(reports.accepted.as_ref().map(|one| one.at))
            .bind(refusal.map(|r| r.commit.clone()))
            .bind(missing)
            .bind(refusal.map(|r| r.at))
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// When GitHub last said of a pull request of a unit that it is merged or closed, Unix milliseconds: by unit
/// and pull request, the monitors included that only watch or that ended.
pub(super) async fn over_in(
    read: &mut Reading<'_>,
    tenant: &str,
) -> Result<BTreeMap<(String, PrKey), i64>, sqlx::Error> {
    let sql = "SELECT u.unit_id, m.repository, m.number, MAX(m.facts_at) AS read_at, u.monitor_id \
         FROM pr_monitor_units u JOIN pr_monitors m \
         ON m.tenant_id = u.tenant_id AND m.id = u.monitor_id \
         WHERE u.tenant_id = $1 AND m.state IN ('merged', 'closed')";
    let query = Keyed {
        select: sql,
        key: "u.monitor_id",
        column: "monitor_id",
        group: "GROUP BY u.unit_id, m.repository, m.number, u.monitor_id",
        order: &["read_at"],
    };
    read.keyed(&query, &[tenant])
        .await?
        .iter()
        .map(|row| {
            let number = u64::try_from(row.try_get::<i64, _>("number")?).unwrap_or(0);
            let key = (row.try_get("repository")?, number);
            Ok(((row.try_get("unit_id")?, key), row.try_get("read_at")?))
        })
        .collect()
}

/// Forgets what an earlier start of `task` did and reported, in the caller's transaction. Steps with
/// review rounds stay, hidden by their digest, until the next start tells its own: its rounds count on.
pub(super) async fn forget_in(
    conn: &mut AnyConnection,
    tenant: &str,
    task: &str,
) -> Result<(), sqlx::Error> {
    let view: Option<String> =
        sqlx::query_scalar("SELECT view FROM task_steps WHERE tenant_id = $1 AND task_id = $2")
            .bind(tenant.to_owned())
            .bind(task.to_owned())
            .fetch_optional(&mut *conn)
            .await?;
    let view = view.and_then(|view| serde_json::from_str::<StepsView>(&view).ok());
    let steps = view
        .is_none_or(|view| view.rounds.is_empty())
        .then_some("DELETE FROM task_steps WHERE tenant_id = $1 AND task_id = $2");
    let reports = "DELETE FROM step_reports WHERE tenant_id = $1 AND task_id = $2";
    for sql in steps.into_iter().chain([reports]) {
        sqlx::query(sql)
            .bind(tenant.to_owned())
            .bind(task.to_owned())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}
