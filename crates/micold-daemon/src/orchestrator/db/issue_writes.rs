//! What a coordinator's session may write to GitHub issues without asking, and which of its drafts
//! GitHub never answered (#2816, migration 0030, data-model.md). Repositories and hashes only: no
//! text of a draft and no token.

use std::sync::Arc;

use micold_core::orchestrator::{StoreError, TenantId};

use super::StoreHandle;

/// A coordinator and the session that writes: an approval is this pair's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
    pub coordinator: String,
    pub session: String,
}

/// The issue writes of one tenant.
pub struct SqlIssueWriteStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlIssueWriteStore {
    /// The issue writes of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    /// Runs `sql` with the tenant, the writer, `last` and, for an insert, `at`: the rows it touched.
    fn execute(
        &self,
        sql: &str,
        writer: &Writer,
        last: Option<&str>,
        at: Option<i64>,
    ) -> Result<u64, StoreError> {
        self.db.run(async {
            let mut query = sqlx::query(sql)
                .bind(self.tenant.as_str().to_owned())
                .bind(writer.coordinator.clone())
                .bind(writer.session.clone());
            if let Some(last) = last {
                query = query.bind(last.to_owned());
            }
            if let Some(at) = at {
                query = query.bind(at);
            }
            query
                .execute(self.db.pool())
                .await
                .map(|done| done.rows_affected())
        })
    }

    fn holds(&self, sql: &str, writer: &Writer, last: &str) -> Result<bool, StoreError> {
        self.db.run(async {
            sqlx::query(sql)
                .bind(self.tenant.as_str().to_owned())
                .bind(writer.coordinator.clone())
                .bind(writer.session.clone())
                .bind(last.to_owned())
                .fetch_optional(self.db.pool())
                .await
                .map(|row| row.is_some())
        })
    }

    /// The user allowed `writer` to write to `repository`. What is left of the coordinator's
    /// earlier sessions goes.
    pub fn approve(&self, writer: &Writer, repository: &str, now: i64) -> Result<(), StoreError> {
        for table in ["issue_approvals", "issue_unknowns"] {
            let sql = format!(
                "DELETE FROM {table} \
                 WHERE tenant_id = $1 AND coordinator_id = $2 AND session_id <> $3"
            );
            self.execute(&sql, writer, None, None)?;
        }
        self.execute(
            "INSERT INTO issue_approvals \
             (tenant_id, coordinator_id, session_id, repository, approved_at) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
            writer,
            Some(&repository.to_lowercase()),
            Some(now),
        )
        .map(drop)
    }

    /// Whether the user allowed `writer` to write to `repository`.
    pub fn approved(&self, writer: &Writer, repository: &str) -> Result<bool, StoreError> {
        self.holds(
            "SELECT 1 AS held FROM issue_approvals WHERE tenant_id = $1 AND coordinator_id = $2 \
             AND session_id = $3 AND repository = $4",
            writer,
            &repository.to_lowercase(),
        )
    }

    /// `draft` goes out to GitHub: until [`Self::answered`], what became of it is not known. False
    /// when it was unknown already.
    pub fn sending(&self, writer: &Writer, draft: &str, now: i64) -> Result<bool, StoreError> {
        self.execute(
            "INSERT INTO issue_unknowns \
             (tenant_id, coordinator_id, session_id, draft, sent_at) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
            writer,
            Some(draft),
            Some(now),
        )
        .map(|rows| rows > 0)
    }

    /// GitHub said what became of `draft`.
    pub fn answered(&self, writer: &Writer, draft: &str) -> Result<(), StoreError> {
        self.execute(
            "DELETE FROM issue_unknowns WHERE tenant_id = $1 AND coordinator_id = $2 \
             AND session_id = $3 AND draft = $4",
            writer,
            Some(draft),
            None,
        )
        .map(drop)
    }

    /// Whether `writer` sent `draft` and GitHub never answered.
    pub fn unknown(&self, writer: &Writer, draft: &str) -> Result<bool, StoreError> {
        self.holds(
            "SELECT 1 AS held FROM issue_unknowns WHERE tenant_id = $1 AND coordinator_id = $2 \
             AND session_id = $3 AND draft = $4",
            writer,
            draft,
        )
    }
}
