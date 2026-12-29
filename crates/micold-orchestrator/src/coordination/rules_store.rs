//! A project's implementation rules (#3160, migration 0048): one row per project, replaced only by
//! a change made from the text that is there.

use std::sync::Arc;

use micold_core::coordination::area_files::version;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::ImplementationRules;

use crate::platform::store::StoreHandle;

/// The rules of one tenant's projects.
pub struct SqlRulesStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

/// `(rules, updated_by, updated_at)` as stored.
type Row = (String, String, i64);

const READ: &str = "SELECT rules, updated_by, updated_at FROM implementation_rules \
                    WHERE tenant_id = $1 AND project = $2";

impl SqlRulesStore {
    /// The rules of `tenant`'s projects in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// The rules of `project`; an empty text for one that has none.
    pub fn read(&self, project: &str) -> Result<ImplementationRules, StoreError> {
        let row: Option<Row> = self.db.run(async {
            sqlx::query_as(READ)
                .bind(self.tenant())
                .bind(project)
                .fetch_optional(self.db.pool())
                .await
        })?;
        Ok(view(project, row))
    }

    /// Store `text` for `project` if its rules are still the version `base`: whether it was stored,
    /// and the rules now. The row is made and locked first, so of two changes from one version one
    /// is stored.
    pub fn replace(
        &self,
        project: &str,
        text: &str,
        base: &str,
        by: &str,
        now: i64,
    ) -> Result<(bool, ImplementationRules), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            // An update on conflict, not "do nothing": it locks a row that is there.
            sqlx::query(
                "INSERT INTO implementation_rules \
                 (tenant_id, project, rules, updated_by, updated_at) VALUES ($1, $2, '', '', 0) \
                 ON CONFLICT (tenant_id, project) DO UPDATE SET project = excluded.project",
            )
            .bind(self.tenant())
            .bind(project)
            .execute(&mut *tx)
            .await?;
            let row: Row = sqlx::query_as(READ)
                .bind(self.tenant())
                .bind(project)
                .fetch_one(&mut *tx)
                .await?;
            if version(row.0.as_bytes()) != base {
                // Dropped: the row that was only made to be locked goes with it.
                return Ok((false, view(project, Some(row))));
            }
            sqlx::query(
                "UPDATE implementation_rules SET rules = $3, updated_by = $4, updated_at = $5 \
                 WHERE tenant_id = $1 AND project = $2",
            )
            .bind(self.tenant())
            .bind(project)
            .bind(text)
            .bind(by)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok((
                true,
                view(project, Some((text.to_owned(), by.to_owned(), now))),
            ))
        })
    }
}

fn view(project: &str, row: Option<Row>) -> ImplementationRules {
    let (text, by, at) = row.unwrap_or_default();
    ImplementationRules {
        project: project.to_owned(),
        version: version(text.as_bytes()),
        updated_by: Some(by).filter(|by| !by.is_empty()),
        updated_at: Some(at).filter(|at| *at != 0),
        text,
    }
}
