//! The orchestrator's upstream credential rows and project mappings over the SQL store (#2175
//! M16, migration 0009). Names, URLs, auth shapes and ids only: a value never reaches a statement.

use std::sync::Arc;

use micold_core::fleet::record::{TenantId, UNOWNED};
use micold_core::fleet::store::StoreError;
use sqlx::Row as _;

use crate::platform::store::{to_i64, StoreHandle};

/// One upstream credential row; `auth` is the JSON of `UpstreamAuth`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpstreamRow {
    /// Its id (the name of its value file).
    pub id: String,
    /// Its unique name.
    pub name: String,
    /// The upstream's base URL.
    pub url: String,
    /// How the value is sent, as JSON.
    pub auth: String,
}

/// The upstream credential rows of one tenant.
pub struct SqlUpstreamStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlUpstreamStore {
    /// The rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Every credential, in name order.
    pub fn list(&self) -> Result<Vec<UpstreamRow>, StoreError> {
        self.db.run(async {
            let rows = sqlx::query(
                "SELECT id, name, url, auth FROM upstream_credentials WHERE tenant_id = $1 \
                 ORDER BY name, id",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?;
            rows.iter()
                .map(|row| {
                    Ok(UpstreamRow {
                        id: row.try_get("id")?,
                        name: row.try_get("name")?,
                        url: row.try_get("url")?,
                        auth: row.try_get("auth")?,
                    })
                })
                .collect()
        })
    }

    /// Every mapping, `(project identity, upstream id)`, in project then id order.
    pub fn mappings(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.db.run(async {
            let rows = sqlx::query(
                "SELECT project_identity, upstream_id FROM project_upstreams \
                 WHERE tenant_id = $1 ORDER BY project_identity, upstream_id",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?;
            rows.iter()
                .map(|row| {
                    Ok((
                        row.try_get("project_identity")?,
                        row.try_get("upstream_id")?,
                    ))
                })
                .collect()
        })
    }

    /// Insert `row` made `at`; `false` (and nothing changed) when its name is taken.
    pub fn insert(&self, row: &UpstreamRow, at: u64) -> Result<bool, StoreError> {
        self.db.run(async {
            let done = sqlx::query(
                "INSERT INTO upstream_credentials \
                 (tenant_id, id, name, url, auth, created_at, owner_user_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (tenant_id, name) DO NOTHING",
            )
            .bind(self.tenant())
            .bind(row.id.clone())
            .bind(row.name.clone())
            .bind(row.url.clone())
            .bind(row.auth.clone())
            .bind(to_i64(at))
            .bind(UNOWNED.to_owned())
            .execute(self.db.pool())
            .await?;
            Ok(done.rows_affected() > 0)
        })
    }

    /// Change the URL and auth of credential `id`; `false` when there is none.
    pub fn set_shape(&self, id: &str, url: &str, auth: &str) -> Result<bool, StoreError> {
        self.db.run(async {
            let done = sqlx::query(
                "UPDATE upstream_credentials SET url = $1, auth = $2 \
                 WHERE tenant_id = $3 AND id = $4",
            )
            .bind(url.to_owned())
            .bind(auth.to_owned())
            .bind(self.tenant())
            .bind(id.to_owned())
            .execute(self.db.pool())
            .await?;
            Ok(done.rows_affected() > 0)
        })
    }

    /// Remove credential `id` and its mappings in one transaction; the projects that lost it, or
    /// `None` when there is no such credential.
    pub fn remove(&self, id: &str) -> Result<Option<Vec<String>>, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let exists: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM upstream_credentials WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .fetch_one(&mut *tx)
            .await?;
            if exists == 0 {
                return Ok(None);
            }
            let projects: Vec<String> = sqlx::query_scalar(
                "SELECT project_identity FROM project_upstreams \
                 WHERE tenant_id = $1 AND upstream_id = $2 ORDER BY project_identity",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .fetch_all(&mut *tx)
            .await?;
            for statement in [
                "DELETE FROM project_upstreams WHERE tenant_id = $1 AND upstream_id = $2",
                "DELETE FROM upstream_credentials WHERE tenant_id = $1 AND id = $2",
            ] {
                sqlx::query(statement)
                    .bind(self.tenant())
                    .bind(id.to_owned())
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            Ok(Some(projects))
        })
    }

    /// Make `ids` the credentials mapped to `project`; the ids it had before, or `None` when one
    /// of `ids` is not a credential (nothing changed).
    pub fn set_mapping(
        &self,
        project: &str,
        ids: &[String],
    ) -> Result<Option<Vec<String>>, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            for id in ids {
                let exists: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM upstream_credentials WHERE tenant_id = $1 AND id = $2",
                )
                .bind(self.tenant())
                .bind(id.clone())
                .fetch_one(&mut *tx)
                .await?;
                if exists == 0 {
                    return Ok(None);
                }
            }
            let before: Vec<String> = sqlx::query_scalar(
                "SELECT upstream_id FROM project_upstreams \
                 WHERE tenant_id = $1 AND project_identity = $2 ORDER BY upstream_id",
            )
            .bind(self.tenant())
            .bind(project.to_owned())
            .fetch_all(&mut *tx)
            .await?;
            sqlx::query(
                "DELETE FROM project_upstreams WHERE tenant_id = $1 AND project_identity = $2",
            )
            .bind(self.tenant())
            .bind(project.to_owned())
            .execute(&mut *tx)
            .await?;
            for id in ids {
                sqlx::query(
                    "INSERT INTO project_upstreams (tenant_id, project_identity, upstream_id) \
                     VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
                )
                .bind(self.tenant())
                .bind(project.to_owned())
                .bind(id.clone())
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            Ok(Some(before))
        })
    }
}
