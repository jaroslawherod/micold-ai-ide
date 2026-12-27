//! The project settings warnings of workspaces (#2778 M2, FR-095, migration 0022): recorded when
//! a workspace is created, one row per distinct warning (a repeat moves its `last_seen`), listed
//! newest first for the project settings page.

use std::sync::Arc;

use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::workspaces::multi_repository::Warning;
use serde_json::{json, Value};

use crate::platform::store::StoreHandle;

/// One stored warning: its kind, its arguments and when it was last seen (unix seconds).
#[derive(Debug, Clone, PartialEq)]
pub struct StoredWarning {
    pub kind: String,
    pub args: Value,
    pub last_seen: i64,
}

/// The key, kind and arguments `warning` is stored under.
fn row_of(warning: &Warning) -> (String, &'static str, Value) {
    match warning {
        Warning::SkillClash {
            skill,
            harness,
            other,
        } => (
            format!("clash:{skill}:{other}"),
            "skill_clash",
            json!({"skill": skill, "harness": harness, "other": other}),
        ),
        Warning::Unparseable { repository, file } => (
            format!("unparseable:{repository}:{file}"),
            "unparseable_file",
            json!({"repository": repository, "file": file}),
        ),
        Warning::Ignored { repository, item } => (
            format!("ignored:{repository}:{item}"),
            "ignored_item",
            json!({"repository": repository, "item": item}),
        ),
    }
}

/// The warnings of one tenant.
pub struct WorkspaceWarnings {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl WorkspaceWarnings {
    /// The warnings of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    /// Record `warnings` of a workspace of `project` created at `now`.
    pub fn record(&self, project: &str, warnings: &[Warning], now: i64) -> Result<(), StoreError> {
        if warnings.is_empty() {
            return Ok(());
        }
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            for warning in warnings {
                let (key, kind, args) = row_of(warning);
                sqlx::query(
                    "INSERT INTO project_settings_warnings \
                     (tenant_id, project, key, kind, args, last_seen) \
                     VALUES ($1, $2, $3, $4, $5, $6) \
                     ON CONFLICT (tenant_id, project, key) DO UPDATE SET \
                     kind = excluded.kind, args = excluded.args, last_seen = excluded.last_seen",
                )
                .bind(self.tenant.as_str().to_owned())
                .bind(project.to_owned())
                .bind(key)
                .bind(kind)
                .bind(args.to_string())
                .bind(now)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await
        })
    }

    /// The warnings of `project`, newest first (then by key).
    pub fn list(&self, project: &str) -> Result<Vec<StoredWarning>, StoreError> {
        let rows: Vec<(String, String, i64)> = self.db.run(async {
            sqlx::query_as(
                "SELECT kind, args, last_seen FROM project_settings_warnings \
                 WHERE tenant_id = $1 AND project = $2 ORDER BY last_seen DESC, key",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(project.to_owned())
            .fetch_all(self.db.pool())
            .await
        })?;
        Ok(rows
            .into_iter()
            .map(|(kind, args, last_seen)| StoredWarning {
                kind,
                args: serde_json::from_str(&args).unwrap_or(Value::Null),
                last_seen,
            })
            .collect())
    }
}
