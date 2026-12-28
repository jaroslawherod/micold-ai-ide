//! The proposals of coordinators to change how a project's workers run (#2996, FR-011, FR-012,
//! FR-033, migration 0040), over the SQL store. A proposal, its question to the user, what it
//! replaces, the message about that and the audit entries are one transaction.

use std::sync::Arc;

use micold_core::access::audit::NewAuditEntry;
use micold_core::coordination::coordinator_pod::PodState;
use micold_core::coordination::message::{AnsweredBy, NewMessage, StoredMessage};
use micold_core::coordination::worker_settings_view::Setting;
use micold_core::coordination::worker_tuning::proposal::{Decline, Draft, Proposal, ProposalState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::sessions::secret_mask::SecretMask;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use crate::platform::store::StoreHandle;

const COLUMNS: &str = "id, project, setting, old_value, new_value, reason, evidence, user_asked, \
     above_limit, limits, coordinator, replaces, state, answered_by, answered_at, note, created_at, \
     old_basis";

/// What is stored in the transaction of a change of a proposal.
#[derive(Clone, Default)]
pub struct With {
    /// The messages to coordinators.
    pub tell: Vec<NewMessage>,
    /// The audit entries.
    pub audits: Vec<NewAuditEntry>,
    /// What the audit masks.
    pub mask: SecretMask,
}

/// How an open proposal ends without a write to the cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// A user declined it.
    Declined {
        /// The user.
        by: String,
        /// The user's note.
        note: Option<String>,
    },
    /// Its coordinator took it back, was removed, or lost the project.
    Withdrawn,
    /// What it was made for no longer holds.
    Outdated {
        /// What is different; it is kept in the place of the user's note.
        why: String,
    },
}

/// Why a coordinator can propose nothing for a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Barred {
    /// The project has no registry row any more.
    Unregistered,
    /// The coordinator does not select it.
    NotSelected,
    /// The coordinator is removed, or is being removed.
    Removed,
}

/// The proposals of one tenant.
pub struct SqlWorkerProposalStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlWorkerProposalStore {
    /// The proposals of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// The proposals whose `column` is `value`, the oldest first.
    fn select(&self, column: &'static str, value: &str) -> Result<Vec<Proposal>, StoreError> {
        self.db.run(async {
            sqlx::query(&format!(
                "SELECT {COLUMNS} FROM worker_proposals WHERE tenant_id = $1 AND {column} = $2 \
                 ORDER BY created_at, id"
            ))
            .bind(self.tenant())
            .bind(value.to_owned())
            .fetch_all(self.db.pool())
            .await?
            .iter()
            .map(decode)
            .collect()
        })
    }

    /// The proposal `id`.
    pub fn get(&self, id: &str) -> Result<Option<Proposal>, StoreError> {
        Ok(self.select("id", id)?.pop())
    }

    /// Every proposal for `project`, the oldest first.
    pub fn of_project(&self, project: &str) -> Result<Vec<Proposal>, StoreError> {
        self.select("project", project)
    }

    /// Every proposal of `coordinator`, the oldest first.
    pub fn of_coordinator(&self, coordinator: &str) -> Result<Vec<Proposal>, StoreError> {
        self.select("coordinator", coordinator)
    }

    /// The open proposals of `coordinator`, the oldest first, once every one that is being stored
    /// is: what the caller changed before is seen by each that comes after.
    pub fn open_of(&self, coordinator: &str) -> Result<Vec<Proposal>, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let rows = sqlx::query(&format!(
                "SELECT {COLUMNS} FROM worker_proposals WHERE tenant_id = $1 AND coordinator = $2 \
                 AND state = 'open' ORDER BY created_at, id"
            ))
            .bind(tenant)
            .bind(coordinator.to_owned())
            .fetch_all(&mut *tx)
            .await?;
            tx.commit().await?;
            rows.iter().map(decode).collect()
        })
    }

    /// The projects that have an open proposal.
    pub fn open_projects(&self) -> Result<Vec<String>, StoreError> {
        self.db.run(async {
            sqlx::query_scalar(
                "SELECT DISTINCT project FROM worker_proposals \
                 WHERE tenant_id = $1 AND state = 'open'",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await
        })
    }

    /// Why `coordinator` can propose nothing for the project of this identity and name; `None`
    /// when it can.
    pub fn barred(
        &self,
        coordinator: &str,
        project: (&str, &str),
    ) -> Result<Option<Barred>, StoreError> {
        self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            barred_in(&mut conn, &self.tenant(), coordinator, project).await
        })
    }

    /// The id of the last proposal of those that took, one after the other, the place of `id`.
    pub fn successor(&self, id: &str) -> Result<Option<String>, StoreError> {
        let mut last = None;
        while let Some(next) = self
            .select("replaces", last.as_deref().unwrap_or(id))?
            .pop()
        {
            last = Some(next.id);
        }
        Ok(last)
    }

    /// Store the open proposal `new` for the project `name` and its `question` to the user, in the
    /// place of the open one that it names in `replaces`: the messages of `with` that were stored.
    /// `None`, and nothing stored, when another one is open, that one is open no more, or it is
    /// [`Self::barred`]: the caller judges again.
    pub fn propose(
        &self,
        new: &Proposal,
        name: &str,
        question: &NewMessage,
        with: &With,
    ) -> Result<Option<Vec<StoredMessage>>, StoreError> {
        let now = new.created_at;
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            // The project, the selection and the coordinator go before this lock or see what is
            // stored here.
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let project = (new.project.as_str(), name);
            let barred = barred_in(&mut tx, &tenant, &new.coordinator, project).await?;
            if barred.is_some() {
                return Ok(None);
            }
            if let Some(old) = &new.replaces {
                if !end_in(
                    &mut tx,
                    &tenant,
                    old,
                    ProposalState::Replaced,
                    (None, None),
                    now,
                )
                .await?
                {
                    return Ok(None);
                }
                close_in(&mut tx, &tenant, old, now).await?;
            }
            if !insert_in(&mut tx, &tenant, new).await? {
                return Ok(None);
            }
            let asked = super::messages_store::insert_in(&mut tx, &tenant, question, now).await?;
            if let Some(asked) = asked {
                // It goes to the user at once; the coordinator that made it has read it.
                sqlx::query(
                    "UPDATE message_state SET escalated_at = $3, acked_at = $3 \
                     WHERE tenant_id = $1 AND message_id = $2",
                )
                .bind(tenant.clone())
                .bind(asked.id)
                .bind(now)
                .execute(&mut *tx)
                .await?;
            }
            let told = with_in(&mut tx, &tenant, with, now).await?;
            tx.commit().await?;
            Ok(Some(told))
        })
    }

    /// End the open proposal `id` at `now` and close its question: the messages of `with` that were
    /// stored. `None`, and nothing stored, when it is not open.
    pub fn end(
        &self,
        id: &str,
        end: &End,
        with: &With,
        now: i64,
    ) -> Result<Option<Vec<StoredMessage>>, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            // The order of a project's deletion, which takes the lock before it reaches these rows.
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let (state, answer) = match end {
                End::Declined { by, note } => (ProposalState::Declined, Some((by, note.as_ref()))),
                End::Withdrawn => (ProposalState::Withdrawn, None),
                End::Outdated { .. } => (ProposalState::Outdated, None),
            };
            let end = match end {
                End::Outdated { why } => (None, Some(why)),
                _ => (answer.map(|(by, _)| by), answer.and_then(|(_, note)| note)),
            };
            if !end_in(&mut tx, &tenant, id, state, end, now).await? {
                return Ok(None);
            }
            match answer {
                Some((by, _)) => answer_in(&mut tx, &tenant, id, by).await?,
                None => close_in(&mut tx, &tenant, id, now).await?,
            }
            let told = with_in(&mut tx, &tenant, with, now).await?;
            tx.commit().await?;
            Ok(Some(told))
        })
    }

    /// A user wrote to `coordinator` at `now` (FR-014).
    pub fn user_wrote(&self, coordinator: &str, now: i64) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "UPDATE coordinators SET last_user_prompt_at = $3 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .bind(now)
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// When a user last wrote to `coordinator`.
    pub fn last_user_prompt(&self, coordinator: &str) -> Result<Option<i64>, StoreError> {
        self.db.run(async {
            let at: Option<Option<i64>> = sqlx::query_scalar(
                "SELECT last_user_prompt_at FROM coordinators WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(at.flatten())
        })
    }
}

/// [`SqlWorkerProposalStore::barred`] on `conn`.
pub(super) async fn barred_in(
    conn: &mut AnyConnection,
    tenant: &str,
    coordinator: &str,
    (project, name): (&str, &str),
) -> Result<Option<Barred>, sqlx::Error> {
    let known: Option<i64> = sqlx::query_scalar(
        "SELECT CAST(1 AS BIGINT) FROM project_registry WHERE tenant_id = $1 AND identity = $2",
    )
    .bind(tenant.to_owned())
    .bind(project.to_owned())
    .fetch_optional(&mut *conn)
    .await?;
    let state: Option<String> = sqlx::query_scalar(
        "SELECT state FROM coordinator_runtime WHERE tenant_id = $1 AND coordinator_id = $2",
    )
    .bind(tenant.to_owned())
    .bind(coordinator.to_owned())
    .fetch_optional(&mut *conn)
    .await?;
    let selected: Vec<String> = sqlx::query_scalar(
        "SELECT project FROM coordinator_projects WHERE tenant_id = $1 AND coordinator_id = $2",
    )
    .bind(tenant.to_owned())
    .bind(coordinator.to_owned())
    .fetch_all(conn)
    .await?;
    let state = state.as_deref().and_then(PodState::parse);
    let selects = |entry: &String| super::coordinator_calls::names_project(project, name, entry);
    Ok(
        if matches!(state, Some(PodState::Removing | PodState::Removed)) {
            Some(Barred::Removed)
        } else if known.is_none() {
            Some(Barred::Unregistered)
        } else if !selected.iter().any(selects) {
            Some(Barred::NotSelected)
        } else {
            None
        },
    )
}

/// The open proposal for `setting` among `all` of a project, and those that a user declined.
pub fn standing<'a>(
    all: &'a [Proposal],
    setting: &Setting,
) -> (Option<&'a Proposal>, Vec<Decline>) {
    let of_it = || all.iter().filter(|proposal| proposal.setting == *setting);
    let open = of_it().find(|p| matches!(p.state, ProposalState::Open | ProposalState::Applying));
    let declined = of_it().filter(|p| p.state == ProposalState::Declined);
    let declines = declined.map(|p| Decline {
        old_value: p.draft.old_value.clone(),
        new_value: p.draft.new_value.clone(),
        at: p.answered_at.unwrap_or(p.created_at),
    });
    (open, declines.collect())
}

/// Delete the proposals for `project`, which goes, and close their questions; and what users
/// confirmed of them.
pub(crate) async fn delete_of_project_in(
    conn: &mut AnyConnection,
    tenant: &str,
    project: &str,
) -> Result<(), sqlx::Error> {
    super::worker_settings_store::delete_of_project_in(&mut *conn, tenant, project).await?;
    // The time is that of the question itself: nothing reads more than that there is one.
    sqlx::query(
        "UPDATE message_state SET dismissed_at = (SELECT m.created_at FROM messages m \
           WHERE m.tenant_id = $1 AND m.id = message_state.message_id) \
         WHERE tenant_id = $1 AND answered_by IS NULL AND dismissed_at IS NULL \
         AND message_id IN (SELECT m.id FROM messages m JOIN worker_proposals p \
           ON p.tenant_id = m.tenant_id AND p.id = m.request_id \
           WHERE m.tenant_id = $1 AND p.project = $2)",
    )
    .bind(tenant.to_owned())
    .bind(project.to_owned())
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM worker_proposals WHERE tenant_id = $1 AND project = $2")
        .bind(tenant.to_owned())
        .bind(project.to_owned())
        .execute(conn)
        .await
        .map(|_| ())
}

/// Insert `new`: whether no other one is open for its setting.
async fn insert_in(
    conn: &mut AnyConnection,
    tenant: &str,
    new: &Proposal,
) -> Result<bool, sqlx::Error> {
    let draft = &new.draft;
    let json = |value: Result<String, serde_json::Error>| {
        value.map_err(|error| sqlx::Error::Encode(error.into()))
    };
    let limits = draft.limits.as_ref().map(serde_json::to_string);
    let done = sqlx::query(&format!(
        "INSERT INTO worker_proposals (tenant_id, {COLUMNS}) VALUES ($1, $2, $3, $4, $5, $6, $7, \
         $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19) ON CONFLICT DO NOTHING"
    ))
    .bind(tenant.to_owned())
    .bind(new.id.clone())
    .bind(new.project.clone())
    .bind(new.setting.as_str())
    .bind(draft.old_value.clone())
    .bind(draft.new_value.clone())
    .bind(new.reason.clone())
    .bind(json(serde_json::to_string(&draft.evidence))?)
    .bind(i64::from(draft.user_asked))
    .bind(draft.above_limit.clone())
    .bind(limits.map(json).transpose()?)
    .bind(new.coordinator.clone())
    .bind(new.replaces.clone())
    .bind(new.state.as_str())
    .bind(new.answered_by.clone())
    .bind(new.answered_at)
    .bind(new.note.clone())
    .bind(new.created_at)
    .bind(draft.old_basis.clone())
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Move the open proposal `id` to the final `state`, with the user who answered it, if one did, and
/// the note: whether it was open.
async fn end_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    state: ProposalState,
    (by, note): (Option<&String>, Option<&String>),
    now: i64,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE worker_proposals SET state = $3, answered_by = $4, note = $5, answered_at = $6 \
         WHERE tenant_id = $1 AND id = $2 AND state = 'open'",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(state.as_str())
    .bind(by.cloned())
    .bind(note.cloned())
    .bind(now)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The user `by` confirmed the proposal `id`, and its value is in the cluster.
pub(super) async fn confirm_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    by: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE worker_proposals SET state = 'confirmed', answered_by = $3, answered_at = $4 \
         WHERE tenant_id = $1 AND id = $2 AND state = 'applying'",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(by.to_owned())
    .bind(now)
    .execute(&mut *conn)
    .await?;
    answer_in(conn, tenant, id, by).await
}

/// The question of the proposal `$2`.
const ITS_QUESTION: &str = "tenant_id = $1 AND message_id IN (SELECT id FROM messages \
     WHERE tenant_id = $1 AND request_id = $2 AND kind = 'question')";

/// Close the question of the proposal `id`, which no user answers any more.
async fn close_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(&format!(
        "UPDATE message_state SET dismissed_at = $3 WHERE {ITS_QUESTION}"
    ))
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(now)
    .execute(conn)
    .await
    .map(|_| ())
}

/// The user `by` answered the question of the proposal `id`.
async fn answer_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    by: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(&format!(
        "UPDATE message_state SET answered_by = $3 WHERE {ITS_QUESTION}"
    ))
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(AnsweredBy::User(by.to_owned()).to_text())
    .execute(conn)
    .await
    .map(|_| ())
}

pub(super) async fn with_in(
    conn: &mut AnyConnection,
    tenant: &str,
    with: &With,
    now: i64,
) -> Result<Vec<StoredMessage>, sqlx::Error> {
    let mut told = Vec::new();
    for message in &with.tell {
        told.extend(super::messages_store::tell_in(&mut *conn, tenant, message, now).await?);
    }
    for entry in &with.audits {
        crate::access::audit_store::append_in(&mut *conn, tenant, entry, &with.mask).await?;
    }
    Ok(told)
}

fn decode(row: &AnyRow) -> Result<Proposal, sqlx::Error> {
    let wrong =
        |what: &str| sqlx::Error::Decode(format!("a proposal has an unknown {what}").into());
    let setting: String = row.try_get("setting")?;
    let state: String = row.try_get("state")?;
    let evidence: String = row.try_get("evidence")?;
    let limits: Option<String> = row.try_get("limits")?;
    let limits = limits.map(|text| serde_json::from_str(&text));
    Ok(Proposal {
        id: row.try_get("id")?,
        project: row.try_get("project")?,
        setting: Setting::parse(&setting).ok_or_else(|| wrong("setting"))?,
        coordinator: row.try_get("coordinator")?,
        reason: row.try_get("reason")?,
        draft: Draft {
            old_value: row.try_get("old_value")?,
            old_basis: row.try_get("old_basis")?,
            new_value: row.try_get("new_value")?,
            evidence: serde_json::from_str(&evidence).map_err(|_| wrong("evidence"))?,
            user_asked: row.try_get::<i64, _>("user_asked")? != 0,
            above_limit: row.try_get("above_limit")?,
            limits: limits.transpose().map_err(|_| wrong("limit"))?,
        },
        replaces: row.try_get("replaces")?,
        state: ProposalState::parse(&state).ok_or_else(|| wrong("state"))?,
        answered_by: row.try_get("answered_by")?,
        answered_at: row.try_get("answered_at")?,
        note: row.try_get("note")?,
        created_at: row.try_get("created_at")?,
    })
}
