//! What is known of CI on the default branch of each repository, with the times of the requests about
//! it (#2905, migration 0050): one row for each repository, and one writer, the watcher.

use std::sync::Arc;

use micold_core::coordination::main_ci::RepoState;
use micold_core::coordination::message::{NewMessage, StoredMessage};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;

use super::main_ci_watch::Budget;
use super::messages_store::insert_in;
use crate::platform::store::StoreHandle;

/// The CI states of the repositories of one tenant.
pub struct SqlMainCiStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlMainCiStore {
    /// The CI states of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// What is known of `repository` (`owner/name`, lower case), none before its first list, and the
    /// requests that were sent about it. A row that cannot be read is an error and stays as it is.
    pub fn load(&self, repository: &str) -> Result<(Option<RepoState>, Budget), StoreError> {
        let row: Option<(Option<String>, String)> = self.db.run(async {
            sqlx::query_as(
                "SELECT state, requests FROM main_ci WHERE tenant_id = $1 AND repository = $2",
            )
            .bind(self.tenant())
            .bind(repository.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })?;
        let Some((state, requests)) = row else {
            return Ok((None, Budget::default()));
        };
        let unread = |what: &str, error: serde_json::Error| {
            self.db.corrupt(format!(
                "the CI {what} of {repository} cannot be read: {error}"
            ))
        };
        let state = state
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(|error| unread("state", error))?;
        let budget = serde_json::from_str(&requests).map_err(|error| unread("requests", error))?;
        Ok((state, budget))
    }

    /// Keeps `budget`, before the request it counts is sent, and what was learned so far, if anything.
    pub fn save_requests(
        &self,
        repository: &str,
        budget: &Budget,
        state: Option<&RepoState>,
    ) -> Result<(), StoreError> {
        let requests = self.json(budget)?;
        let state = state.map(|state| self.json(state)).transpose()?;
        self.db.run(async {
            sqlx::query(
                "INSERT INTO main_ci (tenant_id, repository, state, requests) \
                 VALUES ($1, $2, $3, $4) ON CONFLICT (tenant_id, repository) DO UPDATE \
                 SET state = COALESCE(excluded.state, main_ci.state), requests = excluded.requests",
            )
            .bind(self.tenant())
            .bind(repository.to_owned())
            .bind(state)
            .bind(requests)
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// Keeps `state` and stores `events`, which it counts as told, in one transaction. `None`, and
    /// nothing is kept, when a message with the request id of one of them is there.
    pub fn save(
        &self,
        repository: &str,
        state: &RepoState,
        events: &[NewMessage],
        now: i64,
    ) -> Result<Option<Vec<StoredMessage>>, StoreError> {
        let state = self.json(state)?;
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "INSERT INTO main_ci (tenant_id, repository, state, requests) \
                 VALUES ($1, $2, $3, '{}') ON CONFLICT (tenant_id, repository) DO UPDATE \
                 SET state = excluded.state",
            )
            .bind(self.tenant())
            .bind(repository.to_owned())
            .bind(state)
            .execute(&mut *tx)
            .await?;
            let mut stored = Vec::new();
            for event in events {
                match insert_in(&mut tx, &self.tenant(), event, now).await? {
                    Some(message) => stored.push(message),
                    None => return Ok(None),
                }
            }
            tx.commit().await?;
            Ok(Some(stored))
        })
    }

    fn json(&self, value: &impl serde::Serialize) -> Result<String, StoreError> {
        serde_json::to_string(value).map_err(|error| self.db.corrupt(error.to_string()))
    }
}
