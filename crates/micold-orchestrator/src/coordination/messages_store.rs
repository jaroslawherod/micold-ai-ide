//! Durable coordinator messages over the SQL store (#2778 M3, FR-030..FR-039, migration 0023): the
//! immutable `messages` rows and the mutable `message_state` beside them. First answer wins by a
//! conditional update (data-model.md, `message_state`); a replay finds its row by the unique
//! request key (FR-033).

use std::sync::Arc;

use micold_core::coordination::message::{
    AnsweredBy, Insert, MessageKind, MessageState, MessageStore, NewMessage, Outcome, PrRef,
    StatePatch, StoredMessage,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row};

use crate::platform::store::StoreHandle;

const COLUMNS: &str = "m.id, m.kind, m.seq, m.created_at, m.coordinator_id, m.from_session, \
     m.to_session, m.unit_id, m.request_id, m.reply_to, m.subject, m.body, m.options, m.outcome, \
     m.prs, m.event_type, s.escalated_at, s.answered_by, s.answer_id, s.dismissed_at, \
     s.asker_gone_at, s.acked_at, s.pointer_pending, s.listed_at, s.withdrawn_at";

/// The messages of one tenant.
pub struct SqlMessageStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlMessageStore {
    /// The messages of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    fn row(&self, row: &AnyRow) -> Result<(StoredMessage, MessageState), StoreError> {
        self.decode(row)
            .map_err(|e| self.db.corrupt(format!("a message row: {e}")))?
            .ok_or_else(|| {
                self.db
                    .corrupt("a message row has an unknown kind or value")
            })
    }

    fn decode(&self, row: &AnyRow) -> Result<Option<(StoredMessage, MessageState)>, sqlx::Error> {
        let kind: String = row.try_get("kind")?;
        let Some(kind) = MessageKind::parse(&kind) else {
            return Ok(None);
        };
        let options: Option<String> = row.try_get("options")?;
        let options: Vec<String> = match options {
            Some(text) => match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => return Ok(None),
            },
            None => vec![],
        };
        let prs: Option<String> = row.try_get("prs")?;
        let prs: Vec<PrRef> = match prs {
            Some(text) => match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => return Ok(None),
            },
            None => vec![],
        };
        let outcome: Option<String> = row.try_get("outcome")?;
        let outcome = match outcome {
            Some(text) => match Outcome::parse(&text) {
                Some(o) => Some(o),
                None => return Ok(None),
            },
            None => None,
        };
        let answered_by: Option<String> = row.try_get("answered_by")?;
        let answered_by = match answered_by {
            Some(text) => match AnsweredBy::parse(&text) {
                Some(by) => Some(by),
                None => return Ok(None),
            },
            None => None,
        };
        let pointer: Option<i64> = row.try_get("pointer_pending")?;
        let message = StoredMessage {
            id: row.try_get("id")?,
            seq: row.try_get("seq")?,
            created_at: row.try_get("created_at")?,
            message: NewMessage {
                coordinator: row.try_get("coordinator_id")?,
                kind,
                from_session: row.try_get("from_session")?,
                to_session: row.try_get("to_session")?,
                unit: row.try_get("unit_id")?,
                request_id: row.try_get("request_id")?,
                reply_to: row.try_get("reply_to")?,
                subject: row.try_get("subject")?,
                body: row.try_get("body")?,
                options,
                outcome,
                prs,
                event_type: row.try_get("event_type")?,
            },
        };
        let state = MessageState {
            escalated_at: row.try_get("escalated_at")?,
            answered_by,
            answer_id: row.try_get("answer_id")?,
            dismissed_at: row.try_get("dismissed_at")?,
            asker_gone_at: row.try_get("asker_gone_at")?,
            acked_at: row.try_get("acked_at")?,
            pointer_pending: pointer.unwrap_or(0) != 0,
            listed_at: row.try_get("listed_at")?,
            withdrawn_at: row.try_get("withdrawn_at")?,
        };
        Ok(Some((message, state)))
    }

    fn select(
        &self,
        coordinator: Option<&str>,
    ) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
        let filter = if coordinator.is_some() {
            " AND m.coordinator_id = $2"
        } else {
            ""
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM messages m LEFT JOIN message_state s \
             ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
             WHERE m.tenant_id = $1{filter} ORDER BY m.seq"
        );
        let rows = self.db.run(async {
            let mut query = sqlx::query(&sql).bind(self.tenant());
            if let Some(c) = coordinator {
                query = query.bind(c.to_owned());
            }
            query.fetch_all(self.db.pool()).await
        })?;
        rows.iter().map(|r| self.row(r)).collect()
    }

    fn find_request(
        &self,
        message: &NewMessage,
    ) -> Result<Option<(StoredMessage, MessageState)>, StoreError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM messages m LEFT JOIN message_state s \
             ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
             WHERE m.tenant_id = $1 AND m.coordinator_id = $2 AND m.from_session = $3 \
             AND m.request_id = $4 AND m.kind = $5"
        );
        let row = self.db.run(async {
            sqlx::query(&sql)
                .bind(self.tenant())
                .bind(message.coordinator.clone())
                .bind(message.from_session.clone())
                .bind(message.request_id.clone())
                .bind(message.kind.as_str())
                .fetch_optional(self.db.pool())
                .await
        })?;
        row.as_ref().map(|r| self.row(r)).transpose()
    }

    fn try_insert(
        &self,
        message: &NewMessage,
        now: i64,
    ) -> Result<Option<StoredMessage>, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let stored = insert_in(&mut tx, self.tenant.as_str(), message, now).await?;
            tx.commit().await?;
            Ok(stored)
        })
    }
}

/// Store `message` in the caller's transaction; `None` when a message of the same request is
/// there. On PostgreSQL another writer can take the number meanwhile: the next one is tried.
pub(super) async fn insert_in(
    conn: &mut AnyConnection,
    tenant: &str,
    message: &NewMessage,
    now: i64,
) -> Result<Option<StoredMessage>, sqlx::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let options = (!message.options.is_empty())
        .then(|| serde_json::to_string(&message.options).unwrap_or_default());
    let prs =
        (!message.prs.is_empty()).then(|| serde_json::to_string(&message.prs).unwrap_or_default());
    for _ in 0..20 {
        let (seq,): (i64,) =
            sqlx::query_as("SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE tenant_id = $1")
                .bind(tenant.to_owned())
                .fetch_one(&mut *conn)
                .await?;
        let inserted = sqlx::query(
            "INSERT INTO messages (tenant_id, id, kind, seq, created_at, coordinator_id, \
             from_session, to_session, unit_id, request_id, reply_to, subject, body, options, \
             outcome, prs, event_type) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
             $12, $13, $14, $15, $16, $17) ON CONFLICT DO NOTHING",
        )
        .bind(tenant.to_owned())
        .bind(id.clone())
        .bind(message.kind.as_str())
        .bind(seq)
        .bind(now)
        .bind(message.coordinator.clone())
        .bind(message.from_session.clone())
        .bind(message.to_session.clone())
        .bind(message.unit.clone())
        .bind(message.request_id.clone())
        .bind(message.reply_to.clone())
        .bind(message.subject.clone())
        .bind(message.body.clone())
        .bind(options.clone())
        .bind(message.outcome.map(|o| o.as_str().to_owned()))
        .bind(prs.clone())
        .bind(message.event_type.clone())
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if inserted == 1 {
            sqlx::query(
                "INSERT INTO message_state (tenant_id, message_id, pointer_pending) \
                 VALUES ($1, $2, 0)",
            )
            .bind(tenant.to_owned())
            .bind(id.clone())
            .execute(&mut *conn)
            .await?;
            return Ok(Some(StoredMessage {
                id,
                seq,
                created_at: now,
                message: message.clone(),
            }));
        }
        let same: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM messages WHERE tenant_id = $1 AND coordinator_id = $2 \
             AND from_session = $3 AND request_id = $4 AND kind = $5",
        )
        .bind(tenant.to_owned())
        .bind(message.coordinator.clone())
        .bind(message.from_session.clone())
        .bind(message.request_id.clone())
        .bind(message.kind.as_str())
        .fetch_one(&mut *conn)
        .await?;
        if same > 0 {
            return Ok(None);
        }
    }
    Err(sqlx::Error::Protocol(
        "a message lost its number to others twenty times".to_owned(),
    ))
}

/// [`insert_in`], with its pointer still to type: that happens after the commit, and a boot types the
/// one of a process that was stopped in between. A coordinator's is marked once it was typed.
pub(super) async fn tell_in(
    conn: &mut AnyConnection,
    tenant: &str,
    message: &NewMessage,
    now: i64,
) -> Result<Option<StoredMessage>, sqlx::Error> {
    let stored = insert_in(&mut *conn, tenant, message, now).await?;
    let for_worker = |m: &&StoredMessage| m.message.to_session.is_some();
    if let Some(stored) = stored.as_ref().filter(for_worker) {
        sqlx::query(
            "UPDATE message_state SET pointer_pending = 1 \
             WHERE tenant_id = $1 AND message_id = $2",
        )
        .bind(tenant.to_owned())
        .bind(stored.id.clone())
        .execute(conn)
        .await?;
    }
    Ok(stored)
}

/// Applies `patch` to the state of message `id`; how many rows that changed.
async fn patch_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    patch: &StatePatch,
) -> Result<u64, sqlx::Error> {
    sqlx::query(
        "UPDATE message_state SET \
         escalated_at = COALESCE(escalated_at, $3), \
         dismissed_at = COALESCE(dismissed_at, $4), \
         asker_gone_at = COALESCE(asker_gone_at, $5), \
         acked_at = COALESCE(acked_at, $6), \
         pointer_pending = COALESCE($7, pointer_pending), \
         listed_at = COALESCE($8, listed_at), \
         withdrawn_at = COALESCE(withdrawn_at, $9) \
         WHERE tenant_id = $1 AND message_id = $2",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(patch.escalated_at)
    .bind(patch.dismissed_at)
    .bind(patch.asker_gone_at)
    .bind(patch.acked_at)
    .bind(patch.pointer_pending.map(i64::from))
    .bind(patch.listed_at)
    .bind(patch.withdrawn_at)
    .execute(conn)
    .await
    .map(|r| r.rows_affected())
}

impl MessageStore for SqlMessageStore {
    fn insert(&self, message: NewMessage, now: i64) -> Result<Insert, StoreError> {
        // A replay first; then the insert. A lost race (a concurrent insert of the same request or
        // of the same seq on PostgreSQL) inserts nothing and is read back or retried once.
        for _ in 0..3 {
            if let Some((stored, _)) = self.find_request(&message)? {
                return Ok(if message.same_input(&stored) {
                    Insert::Replay(stored)
                } else {
                    Insert::Mismatch
                });
            }
            match self.try_insert(&message, now) {
                Ok(Some(stored)) => return Ok(Insert::New(stored)),
                Ok(None) | Err(StoreError::Refused { .. }) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(StoreError::Refused {
            reason: "message insert raced three times".to_owned(),
        })
    }

    fn list(&self, coordinator: &str) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
        self.select(Some(coordinator))
    }

    fn list_all(&self) -> Result<Vec<(StoredMessage, MessageState)>, StoreError> {
        self.select(None)
    }

    fn patch(&self, id: &str, patch: &StatePatch) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            patch_in(&mut conn, self.tenant.as_str(), id, patch).await
        })?;
        Ok(changed == 1)
    }

    fn mark(&self, ids: &[String], patch: &StatePatch) -> Result<(), StoreError> {
        // One order for every caller: on PostgreSQL two that mark the same rows wait for each other
        // instead of ending in a deadlock.
        let mut ids: Vec<&String> = ids.iter().collect();
        ids.sort();
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            for id in &ids {
                patch_in(&mut tx, self.tenant.as_str(), id, patch).await?;
            }
            tx.commit().await
        })
    }

    fn claim_answer(&self, id: &str, by: &AnsweredBy, answer_id: &str) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE message_state SET answered_by = $3, answer_id = $4 \
                 WHERE tenant_id = $1 AND message_id = $2 AND answered_by IS NULL \
                 AND asker_gone_at IS NULL AND dismissed_at IS NULL",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(by.to_text())
            .bind(answer_id.to_owned())
            .execute(self.db.pool())
            .await
            .map(|r| r.rows_affected())
        })?;
        Ok(changed == 1)
    }

    fn release_answer(&self, id: &str, answer_id: &str) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE message_state SET answered_by = NULL, answer_id = NULL \
                 WHERE tenant_id = $1 AND message_id = $2 AND answer_id = $3",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(answer_id.to_owned())
            .execute(self.db.pool())
            .await
            .map(|r| r.rows_affected())
        })?;
        Ok(changed == 1)
    }
}
