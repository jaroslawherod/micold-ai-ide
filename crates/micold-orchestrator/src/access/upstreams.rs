//! The orchestrator's upstream credentials for the MCP credential relay (#2175 M16, FR-037 to
//! FR-043): rows in the SQL store, values in owner-only files under `upstream-credentials/`, one
//! `upstream.*` audit row per change. A value goes in through [`UpstreamService::add`] and
//! [`UpstreamService::replace`] and leaves only in a work order ([`UpstreamService::grants_for`])
//! or an `UpstreamUpdate`: no reply, log line or error text carries it.
//!
//! Every method blocks on the store: call it from `spawn_blocking`.

use std::path::Path;
use std::sync::Arc;

use micold_core::access::audit::{AuditStore, NewAuditEntry};
use micold_core::access::scoped_credential::SecretToken;
use micold_core::access::upstream_credentials::{
    self as model, UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
};
use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::messages::{UpstreamAuthSpec, UpstreamCredentialRow};
use micold_core::platform::protocol::messages::SecretText;
use micold_core::trackers::github_token_store::{TokenId, ValueFiles};
use micold_core::workspaces::project_identity::ProjectIdentity;

use crate::access::audit_store::SqlAuditStore;
use crate::access::upstreams_store::{SqlUpstreamStore, UpstreamRow};
use crate::platform::runtime::Clock;
use crate::platform::store::StoreHandle;
use crate::trackers::tokens::{io_failure, TokenFailure};

/// Audit actions (contracts/client-api.md *Audit*).
pub const ADDED: &str = "upstream.added";
/// See [`ADDED`].
pub const REPLACED: &str = "upstream.replaced";
/// See [`ADDED`].
pub const REMOVED: &str = "upstream.removed";
/// See [`ADDED`].
pub const MAPPED: &str = "upstream.mapped";
/// A credential handed to a daemon with a work order; the detail is the project.
pub const HANDED: &str = "upstream.handed";

/// The upstream credential store of one orchestrator.
pub struct UpstreamService {
    rows: SqlUpstreamStore,
    files: ValueFiles,
    audit: SqlAuditStore,
    clock: Arc<dyn Clock>,
}

fn spec_of(auth: &UpstreamAuth) -> Result<UpstreamAuthSpec, TokenFailure> {
    match auth {
        UpstreamAuth::Header { name, scheme } => Ok(UpstreamAuthSpec {
            header: name.clone(),
            scheme: scheme.clone(),
        }),
        _ => Err(TokenFailure::Store(
            "an auth kind this build lacks".to_owned(),
        )),
    }
}

fn auth_of(spec: &UpstreamAuthSpec) -> Result<UpstreamAuth, TokenFailure> {
    UpstreamAuth::header(&spec.header, spec.scheme.as_deref()).map_err(TokenFailure::Upstream)
}

fn json_of(auth: &UpstreamAuth) -> Result<String, TokenFailure> {
    serde_json::to_string(auth).map_err(|e| TokenFailure::Store(e.to_string()))
}

impl UpstreamService {
    /// The store over `db`, with values under `<data_dir>/upstream-credentials`. A value file whose
    /// row is gone is deleted; a row whose file is gone is listed not saved.
    pub fn open(
        db: Arc<StoreHandle>,
        data_dir: &Path,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, TokenFailure> {
        let tenant = TenantId::default();
        let service = Self {
            rows: SqlUpstreamStore::new(Arc::clone(&db), tenant.clone()),
            files: model::value_files(data_dir),
            audit: SqlAuditStore::new(db, tenant),
            clock,
        };
        service
            .files
            .remove_temporaries()
            .map_err(|e| io_failure(&e))?;
        let known: Vec<String> = service.rows.list()?.into_iter().map(|r| r.id).collect();
        for id in service.files.ids().map_err(|e| io_failure(&e))? {
            if !known.iter().any(|k| k == id.as_str()) {
                service.files.remove(&id).map_err(|e| io_failure(&e))?;
            }
        }
        Ok(service)
    }

    /// Every credential, in name order, with the projects mapped to it; never a value.
    pub fn list(&self) -> Result<Vec<UpstreamCredentialRow>, TokenFailure> {
        let mappings = self.rows.mappings()?;
        self.rows
            .list()?
            .into_iter()
            .map(|row| {
                let saved = TokenId::parse(&row.id).is_some_and(|id| self.files.is_saved(&id));
                let auth: UpstreamAuth = serde_json::from_str(&row.auth)
                    .map_err(|_| TokenFailure::Store("a stored auth is unreadable".to_owned()))?;
                let mapped_projects = mappings
                    .iter()
                    .filter(|(_, id)| *id == row.id)
                    .map(|(project, _)| project.clone())
                    .collect();
                Ok(UpstreamCredentialRow {
                    name: row.name,
                    url: row.url,
                    auth: spec_of(&auth)?,
                    saved,
                    mapped_projects,
                })
            })
            .collect()
    }

    /// Store a new credential.
    pub fn add(
        &self,
        actor: &str,
        name: &str,
        url: &str,
        auth: &UpstreamAuthSpec,
        value: &SecretText,
    ) -> Result<Vec<UpstreamCredentialRow>, TokenFailure> {
        let name = UpstreamName::parse(name).map_err(TokenFailure::Upstream)?;
        let url = UpstreamUrl::parse(url).map_err(TokenFailure::Upstream)?;
        let auth = auth_of(auth)?;
        let value = model::parse_value(value.expose()).map_err(TokenFailure::Upstream)?;
        let id = TokenId::generate();
        // The file first: a row is never listed saved before its value is on disk.
        self.files.save(&id, &value).map_err(|e| io_failure(&e))?;
        let row = UpstreamRow {
            id: id.to_string(),
            name: name.as_str().to_owned(),
            url: url.as_str().to_owned(),
            auth: json_of(&auth)?,
        };
        match self.rows.insert(&row, self.clock.wall_secs()) {
            Ok(true) => {}
            Ok(false) => {
                let _ = self.files.remove(&id);
                return Err(TokenFailure::UpstreamNameTaken);
            }
            Err(error) => {
                let _ = self.files.remove(&id);
                return Err(error.into());
            }
        }
        self.audit(actor, ADDED, &row.name, "");
        self.list()
    }

    /// Change credential `name`'s value, URL or auth; an absent one is kept.
    pub fn replace(
        &self,
        actor: &str,
        name: &str,
        value: Option<&SecretText>,
        url: Option<&str>,
        auth: Option<&UpstreamAuthSpec>,
    ) -> Result<Vec<UpstreamCredentialRow>, TokenFailure> {
        let url = url
            .map(|u| UpstreamUrl::parse(u).map_err(TokenFailure::Upstream))
            .transpose()?;
        let auth = auth.map(auth_of).transpose()?;
        let value = value
            .map(|v| model::parse_value(v.expose()).map_err(TokenFailure::Upstream))
            .transpose()?;
        let (id, row) = self.known(name)?;
        if let Some(value) = &value {
            self.files.save(&id, value).map_err(|e| io_failure(&e))?;
        }
        if url.is_some() || auth.is_some() {
            let new_url = url.as_ref().map_or(row.url.as_str(), UpstreamUrl::as_str);
            let new_auth = match &auth {
                Some(auth) => json_of(auth)?,
                None => row.auth.clone(),
            };
            if !self.rows.set_shape(id.as_str(), new_url, &new_auth)? {
                // A remove raced this replace: its row is gone, so the value just written must go.
                let _ = self.files.remove(&id);
                return Err(TokenFailure::UnknownUpstream);
            }
        }
        self.audit(actor, REPLACED, &row.name, "");
        self.list()
    }

    /// Remove credential `name` and its mappings.
    pub fn remove(
        &self,
        actor: &str,
        name: &str,
    ) -> Result<Vec<UpstreamCredentialRow>, TokenFailure> {
        let (id, row) = self.known(name)?;
        let Some(projects) = self.rows.remove(id.as_str())? else {
            return Err(TokenFailure::UnknownUpstream);
        };
        // The row and mappings are gone: audit that first. A value file that cannot be deleted
        // now is an orphan the start-up repair deletes.
        self.audit(actor, REMOVED, &row.name, &projects.join(" "));
        if let Err(error) = self.files.remove(&id) {
            tracing::warn!(upstream = %row.name, error = %error, "upstream value file not deleted");
        }
        self.list()
    }

    /// Make exactly `names` the credentials of `project` (an identity): the list, and whether the
    /// project's mapped set changed (#2630, FR-006: then its running locations are told).
    pub fn map(
        &self,
        actor: &str,
        project: &str,
        names: &[String],
    ) -> Result<(Vec<UpstreamCredentialRow>, bool), TokenFailure> {
        let project = ProjectIdentity::new(project.trim().to_owned())
            .map_err(|_| TokenFailure::UnknownProject)?;
        let mut ids = Vec::new();
        for name in names {
            let (id, _) = self.known(name)?;
            if !ids.iter().any(|known: &String| known == id.as_str()) {
                ids.push(id.to_string());
            }
        }
        let Some(before) = self.rows.set_mapping(project.as_str(), &ids)? else {
            return Err(TokenFailure::UnknownUpstream);
        };
        let mut sorted = ids.clone();
        sorted.sort();
        let changed = before != sorted;
        if changed {
            self.audit(actor, MAPPED, &names.join(" "), project.as_str());
        }
        Ok((self.list()?, changed))
    }

    /// The names of the credentials mapped to `identity`, in name order.
    pub fn mapped_names(&self, identity: &str) -> Result<Vec<String>, TokenFailure> {
        let mappings = self.rows.mappings()?;
        Ok(self
            .rows
            .list()?
            .into_iter()
            .filter(|row| {
                mappings
                    .iter()
                    .any(|(project, id)| project == identity && *id == row.id)
            })
            .map(|row| row.name)
            .collect())
    }

    /// The names of the credentials mapped to `identity` and to no other project, in name order
    /// (#2277): the ones a delete of the project removes.
    pub fn sole_use_names(&self, identity: &str) -> Result<Vec<String>, TokenFailure> {
        let mappings = self.rows.mappings()?;
        Ok(self
            .rows
            .list()?
            .into_iter()
            .filter(|row| {
                let users = mappings.iter().filter(|(_, id)| *id == row.id);
                let mut users = users.map(|(project, _)| project.as_str()).peekable();
                users.peek().is_some() && users.all(|project| project == identity)
            })
            .map(|row| row.name)
            .collect())
    }

    /// The credentials mapped to `identity` with their values, for a work order (FR-039); the
    /// hand-over of each is audited naming the credential and the project, never the value. One
    /// with no saved value is skipped with a warning.
    pub fn grants_for(
        &self,
        actor: &str,
        identity: &str,
    ) -> Result<Vec<UpstreamGrant>, TokenFailure> {
        let mappings = self.rows.mappings()?;
        let mut grants = Vec::new();
        for row in self.rows.list()? {
            if !mappings
                .iter()
                .any(|(project, id)| project == identity && *id == row.id)
            {
                continue;
            }
            let Some(id) = TokenId::parse(&row.id) else {
                continue;
            };
            let Some(value) = self.files.read(&id).map_err(|e| io_failure(&e))? else {
                tracing::warn!(upstream = %row.name, "an upstream has no saved value: none is handed over");
                continue;
            };
            let credential = self.credential_of(&row)?;
            self.audit(actor, HANDED, &row.name, identity);
            grants.push(UpstreamGrant { credential, value });
        }
        Ok(grants)
    }

    /// The value of credential `name`, when it has one (for an `UpstreamUpdate`).
    pub fn value_of(&self, name: &str) -> Result<Option<SecretToken>, TokenFailure> {
        let (id, _) = self.known(name)?;
        self.files.read(&id).map_err(|e| io_failure(&e))
    }

    fn credential_of(&self, row: &UpstreamRow) -> Result<UpstreamCredential, TokenFailure> {
        let bad =
            |what: &str| TokenFailure::Store(format!("a stored upstream {what} is unreadable"));
        Ok(UpstreamCredential {
            name: UpstreamName::parse(&row.name).map_err(|_| bad("name"))?,
            url: UpstreamUrl::parse(&row.url).map_err(|_| bad("url"))?,
            auth: serde_json::from_str(&row.auth).map_err(|_| bad("auth"))?,
        })
    }

    fn known(&self, name: &str) -> Result<(TokenId, UpstreamRow), TokenFailure> {
        self.rows
            .list()?
            .into_iter()
            .find(|row| row.name == name)
            .and_then(|row| TokenId::parse(&row.id).map(|id| (id, row)))
            .ok_or(TokenFailure::UnknownUpstream)
    }

    fn audit(&self, actor: &str, action: &str, target: &str, detail: &str) {
        let appended = NewAuditEntry::new(self.clock.wall_secs(), actor, action, target, detail)
            .and_then(|entry| self.audit.append(&entry));
        if let Err(error) = appended {
            tracing::warn!(action, target, error = %error, "upstream audit row not written");
        }
    }
}
