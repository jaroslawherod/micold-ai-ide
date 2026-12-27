//! The two default models of Settings (#2992, migration 0039): one row per role, so changes to
//! different defaults never undo each other. No row, or `NULL`, is "Default".

use std::sync::Arc;

use micold_core::coordination::coordinator::DefaultModels;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::DefaultModelRole;
use micold_core::sessions::structured::model::ModelChoice;

use crate::platform::store::StoreHandle;

/// The default models of one tenant.
pub struct SqlDefaultModelsStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlDefaultModelsStore {
    /// The default models of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Both values, in one statement.
    pub fn read(&self) -> Result<DefaultModels, StoreError> {
        let rows: Vec<(String, Option<String>)> = self.db.run(async {
            sqlx::query_as("SELECT role, model FROM default_models WHERE tenant_id = $1")
                .bind(self.tenant())
                .fetch_all(self.db.pool())
                .await
        })?;
        let of = |role: DefaultModelRole| {
            let row = rows.iter().find(|(name, _)| name == role.as_str());
            row.and_then(|(_, model)| model.clone())
        };
        Ok(read_as(
            of(DefaultModelRole::Coordinator),
            of(DefaultModelRole::Worker),
        ))
    }

    /// Sets the default of `role` to `model`; answers the values before and after. The row is made
    /// and locked first, so of two changes at once each answers the value it replaced.
    pub fn set(
        &self,
        role: DefaultModelRole,
        model: ModelChoice,
    ) -> Result<(ModelChoice, ModelChoice), StoreError> {
        let stored = match &model {
            ModelChoice::Default => None,
            ModelChoice::Named(name) => Some(name.as_str().to_owned()),
        };
        let before: Option<String> = self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            // An update on conflict, not "do nothing": it locks a row that is there.
            sqlx::query(
                "INSERT INTO default_models (tenant_id, role, model) VALUES ($1, $2, NULL) \
                 ON CONFLICT (tenant_id, role) DO UPDATE SET role = excluded.role",
            )
            .bind(self.tenant())
            .bind(role.as_str())
            .execute(&mut *tx)
            .await?;
            let before = sqlx::query_scalar(
                "SELECT model FROM default_models WHERE tenant_id = $1 AND role = $2",
            )
            .bind(self.tenant())
            .bind(role.as_str())
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query("UPDATE default_models SET model = $3 WHERE tenant_id = $1 AND role = $2")
                .bind(self.tenant())
                .bind(role.as_str())
                .bind(stored)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok(before)
        })?;
        Ok((read_as(before, None).coordinator, model))
    }
}

/// [`DefaultModels::stored`], warning of a text that is no model's name.
fn read_as(coordinator: Option<String>, worker: Option<String>) -> DefaultModels {
    let named = [coordinator.is_some(), worker.is_some()];
    let read = DefaultModels::stored(coordinator, worker);
    let lost = [read.coordinator.is_default(), read.worker.is_default()];
    if named.iter().zip(lost).any(|(named, lost)| *named && lost) {
        tracing::warn!("a stored default model is no model's name; it counts as Default");
    }
    read
}
