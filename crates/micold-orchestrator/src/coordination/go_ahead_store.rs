//! The question to the user about the trouble of a held item (#3072 FR-013 to FR-017), stored, answered
//! and closed in the transaction of the board change that raises or ends it.

use micold_core::coordination::board::GoAhead;
use micold_core::coordination::message::{
    AnsweredBy, MessageKind, NewMessage, MAX_BODY_BYTES, MAX_SUBJECT_BYTES, RUNTIME_SENDER,
};
use micold_core::coordination::unit::StoredUnit;
use sqlx::AnyConnection;

use super::auto_fix::{go_ahead_question, go_ahead_request};
use super::messages::{clipped, GO_AHEAD_QUESTION};
use super::messages_store::insert_in;
use super::queue_store::{SqlQueueStore, StoredTask};

/// What a user answered, stored with the change it makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenAnswer {
    /// The request id of the question.
    pub request: String,
    /// The user's name.
    pub by: String,
    /// The answer.
    pub answer: GoAhead,
}

/// The question about the trouble of `t` as it is stored; none when nothing is asked.
fn question(t: &StoredTask, units: &[StoredUnit]) -> Option<NewMessage> {
    let (request_id, about) = go_ahead_question(t)?;
    let unit = t.unit.as_deref();
    let asker = units
        .iter()
        .find(|u| Some(u.record.id.as_str()) == unit)
        .and_then(|u| u.session_id.clone());
    let mut body = format!("Task {}\n", about.task);
    for pr in &about.prs {
        body.push_str(&format!(
            "\n{} at {}:",
            pr.pr,
            pr.head.get(..7).unwrap_or(&pr.head)
        ));
        if pr.failed {
            let checks: Vec<String> = pr
                .checks
                .iter()
                .map(|c| match &c.url {
                    Some(url) => format!("{} ({url})", c.name),
                    None => c.name.clone(),
                })
                .collect();
            let checks = checks.join(", ");
            let named = !checks.is_empty();
            body.push_str(" failed checks: ");
            body.push_str(if named {
                &checks
            } else {
                "see the pull request"
            });
        }
        if pr.conflict {
            let base = pr.base.as_deref().unwrap_or("its base branch");
            let also = if pr.failed { ";" } else { "" };
            body.push_str(&format!("{also} conflicts with {base}"));
        }
    }
    let failed = about.prs.iter().any(|pr| pr.failed);
    let conflict = about.prs.iter().any(|pr| pr.conflict);
    let what = match (failed, conflict) {
        (true, true) => "Checks failed and the pull request conflicts",
        (false, true) => "The pull request conflicts with its base",
        _ => "Checks failed",
    };
    let subject = format!("{what}: should the worker fix \"{}\"?", about.title);
    Some(NewMessage {
        coordinator: t.task.coordinator.clone(),
        kind: MessageKind::Question,
        from_session: asker.unwrap_or_else(|| RUNTIME_SENDER.to_owned()),
        to_session: None,
        unit: t.unit.clone(),
        request_id,
        reply_to: None,
        subject: clipped(&subject, MAX_SUBJECT_BYTES).to_owned(),
        body: clipped(&body, MAX_BODY_BYTES).to_owned(),
        options: GoAhead::ALL.map(|a| a.label().to_owned()).to_vec(),
        outcome: None,
        prs: vec![],
        event_type: Some(GO_AHEAD_QUESTION.to_owned()),
    })
}

impl SqlQueueStore {
    /// Brings the stored question of `t` in line with its record, which was `old`: stores the user's
    /// `given` answer, else closes the question that is over, and asks the new one.
    pub(super) async fn settle_go_ahead(
        &self,
        conn: &mut AnyConnection,
        (t, old): (&StoredTask, &StoredTask),
        units: &[StoredUnit],
        given: Option<&GivenAnswer>,
        now: i64,
    ) -> Result<(), sqlx::Error> {
        if old.trouble.asked() == t.trouble.asked() {
            return Ok(());
        }
        if let Some(n) = old.trouble.asked() {
            let request = go_ahead_request(&t.task.id, n);
            match given.filter(|g| g.request == request) {
                Some(given) => self.keep_answer(&mut *conn, t, given, now).await?,
                None => self.close_question(&mut *conn, &request, now).await?,
            }
        }
        let Some(question) = question(t, units) else {
            return Ok(());
        };
        let tenant = self.tenant();
        if let Some(asked) = insert_in(&mut *conn, &tenant, &question, now).await? {
            // It goes to the user at once; the coordinator is told of the hold, not of each question.
            sqlx::query(
                "UPDATE message_state SET escalated_at = $3, acked_at = $3 \
                 WHERE tenant_id = $1 AND message_id = $2",
            )
            .bind(tenant)
            .bind(asked.id)
            .bind(now)
            .execute(conn)
            .await?;
        }
        Ok(())
    }

    async fn close_question(
        &self,
        conn: &mut AnyConnection,
        request: &str,
        now: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE message_state SET dismissed_at = $3 WHERE tenant_id = $1 \
             AND answered_by IS NULL AND dismissed_at IS NULL \
             AND message_id IN (SELECT id FROM messages WHERE tenant_id = $1 \
             AND event_type = $4 AND request_id = $2)",
        )
        .bind(self.tenant())
        .bind(request.to_owned())
        .bind(now)
        .bind(GO_AHEAD_QUESTION)
        .execute(conn)
        .await?;
        Ok(())
    }

    /// Stores what the user answered. Nobody is told of it: the return tells the worker (FR-016).
    async fn keep_answer(
        &self,
        conn: &mut AnyConnection,
        t: &StoredTask,
        given: &GivenAnswer,
        now: i64,
    ) -> Result<(), sqlx::Error> {
        let tenant = self.tenant();
        let question: Option<(String, String)> = sqlx::query_as(
            "SELECT id, from_session FROM messages WHERE tenant_id = $1 AND event_type = $3 \
             AND request_id = $2",
        )
        .bind(tenant.clone())
        .bind(given.request.clone())
        .bind(GO_AHEAD_QUESTION)
        .fetch_optional(&mut *conn)
        .await?;
        let Some((question, asker)) = question else {
            return Ok(());
        };
        let reply = NewMessage {
            coordinator: t.task.coordinator.clone(),
            kind: MessageKind::Answer,
            from_session: format!("user:{}", given.by),
            to_session: Some(asker),
            unit: t.unit.clone(),
            request_id: format!("reply:{question}"),
            reply_to: Some(question.clone()),
            subject: String::new(),
            body: given.answer.label().to_owned(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: None,
        };
        sqlx::query(
            "UPDATE message_state SET answered_by = $3, answer_id = $4 \
             WHERE tenant_id = $1 AND message_id = $2",
        )
        .bind(tenant.clone())
        .bind(question)
        .bind(AnsweredBy::User(given.by.clone()).to_text())
        .bind(reply.request_id.clone())
        .execute(&mut *conn)
        .await?;
        if let Some(stored) = insert_in(&mut *conn, &tenant, &reply, now).await? {
            sqlx::query(
                "UPDATE message_state SET acked_at = $3 WHERE tenant_id = $1 AND message_id = $2",
            )
            .bind(tenant)
            .bind(stored.id)
            .bind(now)
            .execute(conn)
            .await?;
        }
        Ok(())
    }
}
