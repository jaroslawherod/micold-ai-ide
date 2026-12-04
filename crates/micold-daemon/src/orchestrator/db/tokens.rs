//! The orchestrator's GitHub token rows and project mappings over the SQL store (#2126,
//! data-model.md, migration 0002). Names, owners and ids only: a value never reaches a statement.

use std::sync::Arc;

use micold_core::orchestrator::{StoreError, TenantId, UNOWNED};
use sqlx::Row as _;

use super::{to_i64, StoreHandle};

/// One token row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenRow {
    /// Its id.
    pub id: String,
    /// Its unique name.
    pub name: String,
    /// Its declared repository owner.
    pub owner: Option<String>,
}

/// What a removal did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    /// The row and its mappings are gone; these projects lost their token.
    Removed(Vec<String>),
    /// Not removed: these projects are mapped to it and the user has not confirmed.
    NeedsConfirm(Vec<String>),
    /// No such token.
    Unknown,
}

/// The token rows of one tenant.
pub struct SqlTokenStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlTokenStore {
    /// The rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Every token, in name order.
    pub fn list(&self) -> Result<Vec<TokenRow>, StoreError> {
        self.db.run(async {
            let rows = sqlx::query(
                "SELECT id, name, owner FROM github_tokens WHERE tenant_id = $1 ORDER BY name, id",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?;
            rows.iter()
                .map(|row| {
                    Ok(TokenRow {
                        id: row.try_get("id")?,
                        name: row.try_get("name")?,
                        owner: row.try_get("owner")?,
                    })
                })
                .collect()
        })
    }

    /// Every mapping, `(project identity, token id)`, in project order.
    pub fn mappings(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.db.run(async {
            let rows = sqlx::query(
                "SELECT project_identity, token_id FROM project_tokens WHERE tenant_id = $1 \
                 ORDER BY project_identity",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?;
            rows.iter()
                .map(|row| Ok((row.try_get("project_identity")?, row.try_get("token_id")?)))
                .collect()
        })
    }

    /// Insert `row` made `at`; `false` (and nothing changed) when its name is taken.
    pub fn insert(&self, row: &TokenRow, at: u64) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let taken: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM github_tokens WHERE tenant_id = $1 AND name = $2",
            )
            .bind(self.tenant())
            .bind(row.name.clone())
            .fetch_one(&mut *tx)
            .await?;
            if taken > 0 {
                return Ok(false);
            }
            sqlx::query(
                "INSERT INTO github_tokens (tenant_id, id, name, owner, created_at, owner_user_id) \
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(self.tenant())
            .bind(row.id.clone())
            .bind(row.name.clone())
            .bind(row.owner.clone())
            .bind(to_i64(at))
            .bind(UNOWNED.to_owned())
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(true)
        })
    }

    /// Set the owner of token `id`; `false` when there is no such token.
    pub fn set_owner(&self, id: &str, owner: Option<&str>) -> Result<bool, StoreError> {
        self.db.run(async {
            let done =
                sqlx::query("UPDATE github_tokens SET owner = $1 WHERE tenant_id = $2 AND id = $3")
                    .bind(owner.map(str::to_owned))
                    .bind(self.tenant())
                    .bind(id.to_owned())
                    .execute(self.db.pool())
                    .await?;
            Ok(done.rows_affected() > 0)
        })
    }

    /// Remove token `id` and, when `confirm` or none is mapped, its mappings, in one transaction.
    pub fn remove(&self, id: &str, confirm: bool) -> Result<Removal, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let exists: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM github_tokens WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .fetch_one(&mut *tx)
            .await?;
            if exists == 0 {
                return Ok(Removal::Unknown);
            }
            let projects: Vec<String> = sqlx::query_scalar(
                "SELECT project_identity FROM project_tokens WHERE tenant_id = $1 AND token_id = $2 \
                 ORDER BY project_identity",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .fetch_all(&mut *tx)
            .await?;
            if !projects.is_empty() && !confirm {
                return Ok(Removal::NeedsConfirm(projects));
            }
            for table in [
                "DELETE FROM project_tokens WHERE tenant_id = $1 AND token_id = $2",
                "DELETE FROM github_tokens WHERE tenant_id = $1 AND id = $2",
            ] {
                sqlx::query(table)
                    .bind(self.tenant())
                    .bind(id.to_owned())
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            Ok(Removal::Removed(projects))
        })
    }

    /// Map `project` to token `token`, or clear its mapping for `None`; `false` (and nothing
    /// changed) when `token` names no token.
    pub fn map(&self, project: &str, token: Option<&str>) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query("DELETE FROM project_tokens WHERE tenant_id = $1 AND project_identity = $2")
                .bind(self.tenant())
                .bind(project.to_owned())
                .execute(&mut *tx)
                .await?;
            if let Some(token) = token {
                let exists: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM github_tokens WHERE tenant_id = $1 AND id = $2",
                )
                .bind(self.tenant())
                .bind(token.to_owned())
                .fetch_one(&mut *tx)
                .await?;
                if exists == 0 {
                    return Ok(false);
                }
                sqlx::query(
                    "INSERT INTO project_tokens (tenant_id, project_identity, token_id, owner_user_id) \
                     VALUES ($1, $2, $3, $4)",
                )
                .bind(self.tenant())
                .bind(project.to_owned())
                .bind(token.to_owned())
                .bind(UNOWNED.to_owned())
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            Ok(true)
        })
    }
}
