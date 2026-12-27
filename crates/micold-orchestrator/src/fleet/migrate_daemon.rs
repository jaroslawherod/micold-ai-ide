//! The orchestrator's side of migration steps 1 and 2 (#2126 M6 and M8, FR-012, FR-024,
//! contracts/migration.md): import a daemon's upload into the registry and the token store by the
//! merge rules of `micold_core::fleet::migration`, record it under the daemon's migration id, and answer a
//! retry from that record. Step 2 (format 2) brings each project's Jira settings and no token.
//!
//! The token is mapped only to the uploaded projects that have no mapping yet: a mapping the user
//! chose is never replaced by an import (drift-M6.md).

use micold_core::fleet::migration::{
    self, KnownProject, MigrationAck, MigrationUpload, TokenImport,
};
use micold_core::platform::client_api::messages::ProjectPatch;
use micold_core::platform::protocol::messages::SecretText;
use micold_core::trackers::github_token_store::TokenId;
use micold_core::workspaces::project_registry::Placement;

use crate::fleet::daemon_migrations_store::{MigrationRow, CONFIRMED, IMPORTED};
use crate::platform::runtime::Services;
use crate::trackers::tokens::TokenFailure;

/// The audit actor of an import: the daemon it came from.
fn actor(daemon: &str) -> String {
    format!("daemon:{daemon}")
}

impl Services {
    /// Import `upload` from `daemon` and answer what was imported. An upload already recorded is
    /// answered from its record and imported again by nothing; one recorded for another daemon is
    /// refused.
    pub fn import_migration(
        &self,
        daemon: &str,
        upload: &MigrationUpload,
    ) -> Result<MigrationAck, TokenFailure> {
        let _one_at_a_time = self
            .importing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(reason) = migration::refusal(upload) {
            return Err(TokenFailure::Invalid(reason));
        }
        if let Some(row) = self.migrations.get(&upload.migration_id)? {
            if row.daemon_id != daemon {
                return Err(TokenFailure::Invalid("a migration id of another daemon"));
            }
            return Ok(ack_of(&row));
        }
        let actor = actor(daemon);
        let rows = self.projects.rows.list()?;
        let known: Vec<KnownProject> = rows
            .iter()
            .map(|row| KnownProject {
                identity: row.identity.clone(),
                placements: row
                    .placements
                    .iter()
                    .map(|(daemon, path)| Placement {
                        daemon: daemon.clone(),
                        path: path.clone(),
                    })
                    .collect(),
                jira: row.jira.clone(),
            })
            .collect();
        let tokens = self.tokens.rows.list()?;
        let value = upload.token.as_ref().map(|t| t.expose().trim().to_owned());
        let token_named = |name: &str| {
            let row = tokens.iter().find(|row| row.name == name)?;
            let held = TokenId::parse(&row.id)
                .and_then(|id| self.tokens.files.read(&id).ok().flatten())
                .map(|v| v.expose().trim().to_owned());
            Some(held.is_some() && held == value)
        };
        let plan = migration::plan(daemon, upload, &known, token_named);
        for project in &plan.projects {
            // #2277: a row the registry made when the daemon linked holds no repository or branch
            // yet; the migration fills them as it does for a new one, and never overwrites.
            let kept = rows.iter().find(|row| row.identity == project.identity);
            let unset =
                |field: fn(&crate::workspaces::projects_store::ProjectRow) -> &Option<String>| {
                    project.new
                        || kept.is_none_or(|row| field(row).as_deref().unwrap_or("").is_empty())
                };
            let patch = ProjectPatch {
                repository_url: project
                    .repository_url
                    .clone()
                    .filter(|_| unset(|r| &r.repository_url)),
                default_branch: project
                    .default_branch
                    .clone()
                    .filter(|_| unset(|r| &r.default_branch)),
                placements: Some(project.placements.clone()),
                jira: project.jira.clone(),
                ..ProjectPatch::default()
            };
            if !project.changed && patch.repository_url.is_none() && patch.default_branch.is_none()
            {
                continue;
            }
            self.update_project(&actor, &project.identity, &patch)?;
        }
        if let (Some(import), Some(value)) = (&plan.token, &value) {
            if let TokenImport::Add { name, .. } = import {
                self.tokens
                    .add(&actor, name, &SecretText::new(value.clone()), None)?;
            }
            let id = self
                .tokens
                .rows
                .list()?
                .into_iter()
                .find(|row| row.name == import.name())
                .map(|row| row.id)
                .ok_or(TokenFailure::UnknownToken)?;
            let mapped = self.projects.rows.list()?;
            for project in &plan.projects {
                let unmapped = mapped
                    .iter()
                    .find(|row| row.identity == project.identity)
                    .is_none_or(|row| row.token.is_none());
                if unmapped {
                    self.projects.map(&actor, &project.identity, Some(&id))?;
                }
            }
        }
        let row = MigrationRow {
            migration_id: upload.migration_id.clone(),
            daemon_id: daemon.to_owned(),
            state: IMPORTED.to_owned(),
            project_ids: plan.projects.iter().map(|p| p.identity.clone()).collect(),
            token_name: plan.token.as_ref().map(|t| t.name().to_owned()),
            renamed: matches!(plan.token, Some(TokenImport::Add { renamed: true, .. })),
        };
        self.migrations.put(&row)?;
        Ok(ack_of(&row))
    }

    /// Record `daemon`'s migration `migration_id` confirmed (step 3): the daemon may delete its
    /// token file now. Confirming again changes nothing.
    pub fn confirm_migration(&self, daemon: &str, migration_id: &str) -> Result<(), TokenFailure> {
        let mut row = self
            .migrations
            .get(migration_id)?
            .filter(|row| row.daemon_id == daemon)
            .ok_or(TokenFailure::Invalid("no such migration"))?;
        if row.state != CONFIRMED {
            row.state = CONFIRMED.to_owned();
            self.migrations.put(&row)?;
            self.audit(
                &actor(daemon),
                "daemon.migrated",
                row.token_name.as_deref().unwrap_or(""),
                &row.project_ids.join(" "),
            );
        }
        Ok(())
    }
}

fn ack_of(row: &MigrationRow) -> MigrationAck {
    MigrationAck {
        migration_id: row.migration_id.clone(),
        project_ids: row.project_ids.clone(),
        token_name: row.token_name.clone(),
        renamed: row.renamed,
    }
}
