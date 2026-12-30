//! The marks of the suggestions of a project or coordinator (FR-023, contracts/client-api.md §2).
//! A row per marked rule and key; open is the absence of one. The last write counts.

use std::collections::BTreeMap;

use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::token_use::{MarkState, Subject, SubjectKind};
use micold_core::sessions::token_use::suggest::{rule_named, Mark, Marks};
use sqlx::{AnyConnection, Row};

use super::{TokenUse, Touched};
use crate::coordination::board::wall_ms;

const DAY_MS: i64 = 86_400_000;

/// Why a mark was not made.
#[derive(Debug)]
pub enum MarkError {
    /// The request says something no mark can.
    Invalid(&'static str),
    /// Nothing is known of the subject: its view is not found either.
    NotFound,
    Store(String),
}

/// The column value of a subject that can be marked.
fn marked(kind: SubjectKind) -> Option<&'static str> {
    match kind {
        SubjectKind::Project => Some("project"),
        SubjectKind::Coordinator => Some("coordinator"),
        SubjectKind::Task | SubjectKind::Session => None,
    }
}

impl TokenUse {
    /// Sets the mark of `rule` and `key` of `subject` and tells the feed. **Blocking.**
    pub(crate) fn mark(
        &self,
        subject: &Subject,
        rule: &str,
        key: &str,
        state: MarkState,
        by: &str,
    ) -> Result<(), MarkError> {
        let Some(kind) = marked(subject.kind) else {
            return Err(MarkError::Invalid(
                "only a project's or a coordinator's suggestions are marked",
            ));
        };
        if rule_named(rule).is_none() {
            return Err(MarkError::Invalid("no such rule"));
        }
        let now = wall_ms();
        let (state, done_on) = match state {
            MarkState::Done(day) if day > now.div_euclid(DAY_MS) => {
                return Err(MarkError::Invalid("a day after today"));
            }
            MarkState::Done(day) => (Some("done"), Some(day)),
            MarkState::NotUseful => (Some("not_useful"), None),
            MarkState::Open => (None, None),
        };
        let tenant = TenantId::default();
        let found = self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            known(&mut conn, tenant.as_str(), kind, &subject.id).await
        });
        if !found.map_err(|e| MarkError::Store(e.to_string()))? {
            return Err(MarkError::NotFound);
        }
        let written = self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let sql = match state {
                Some(_) => {
                    "INSERT INTO token_use_marks \
                     (tenant_id, subject, subject_id, rule, key, state, done_on, set_by, set_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
                     ON CONFLICT (tenant_id, subject, subject_id, rule, key) DO UPDATE SET \
                     state = excluded.state, done_on = excluded.done_on, \
                     set_by = excluded.set_by, set_at = excluded.set_at"
                }
                None => {
                    "DELETE FROM token_use_marks WHERE tenant_id = $1 AND subject = $2 \
                     AND subject_id = $3 AND rule = $4 AND key = $5"
                }
            };
            let mut query = sqlx::query(sql)
                .bind(tenant.as_str().to_owned())
                .bind(kind)
                .bind(subject.id.clone())
                .bind(rule.to_owned())
                .bind(key.to_owned());
            if let Some(state) = state {
                query = query
                    .bind(state)
                    .bind(done_on)
                    .bind(by.to_owned())
                    .bind(now);
            }
            query.execute(&mut *tx).await?;
            tx.commit().await
        });
        written.map_err(|e| MarkError::Store(e.to_string()))?;
        let of = |wanted: SubjectKind| (subject.kind == wanted).then(|| subject.id.clone());
        self.tell(Touched {
            session: String::new(),
            task: None,
            project: of(SubjectKind::Project),
            coordinator: of(SubjectKind::Coordinator),
            handed_by: None,
        });
        Ok(())
    }
}

/// Whether there is a view of the project or coordinator `id`: it is registered, or a record of a
/// session of its own is left (contracts/client-api.md §1 and §2).
async fn known(
    conn: &mut AnyConnection,
    tenant: &str,
    kind: &str,
    id: &str,
) -> Result<bool, sqlx::Error> {
    let sql = match kind {
        "project" => {
            "SELECT COUNT(*) FROM (SELECT 1 AS x FROM project_registry \
             WHERE tenant_id = $1 AND identity = $2 UNION ALL SELECT 1 FROM token_use_sessions \
             WHERE tenant_id = $1 AND project = $2 AND coordinator_id IS NULL) f"
        }
        _ => {
            "SELECT COUNT(*) FROM (SELECT 1 AS x FROM coordinators \
             WHERE tenant_id = $1 AND id = $2 UNION ALL SELECT 1 FROM token_use_sessions \
             WHERE tenant_id = $1 AND coordinator_id = $2) f"
        }
    };
    let count: i64 = sqlx::query_scalar(sql)
        .bind(tenant.to_owned())
        .bind(id.to_owned())
        .fetch_one(&mut *conn)
        .await?;
    Ok(count > 0)
}

/// The marks of `subject`; none for a task or a session.
pub(super) async fn read(
    conn: &mut AnyConnection,
    tenant: &str,
    subject: &Subject,
) -> Result<Marks, sqlx::Error> {
    let Some(kind) = marked(subject.kind) else {
        return Ok(BTreeMap::new());
    };
    let rows = sqlx::query(
        "SELECT rule, key, state, done_on FROM token_use_marks \
         WHERE tenant_id = $1 AND subject = $2 AND subject_id = $3",
    )
    .bind(tenant.to_owned())
    .bind(kind)
    .bind(subject.id.clone())
    .fetch_all(&mut *conn)
    .await?;
    let mut marks = Marks::new();
    for row in rows {
        // A rule of a later release is kept and not shown.
        let Some(rule) = rule_named(row.try_get("rule")?) else {
            continue;
        };
        let state: String = row.try_get("state")?;
        let mark = match row.try_get::<Option<i64>, _>("done_on")? {
            Some(day) if state == "done" => Mark::Done(day),
            _ => Mark::NotUseful,
        };
        marks.insert((rule, row.try_get("key")?), mark);
    }
    Ok(marks)
}
