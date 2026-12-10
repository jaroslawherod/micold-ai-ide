//! The orchestrator's project registry rows over the SQL store (#2126 M4, data-model.md, migration
//! 0004): one row per project identity, its placements, and its token mapping (kept in
//! `project_tokens`, migration 0002); its Jira settings since #2126 M8 (migration 0011) and its default prompt since #2277 (0012).

use std::sync::Arc;

use micold_core::orchestrator::{StoreError, TenantId, UNOWNED};
use micold_core::project_registry::{ProjectJira, ProjectTracker};
use sqlx::Row as _;

use super::StoreHandle;

/// One registry row, with its mapping and placements.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectRow {
    /// Its identity.
    pub identity: String,
    /// Its stored name; empty: derived from the identity.
    pub name: String,
    /// The repository URL.
    pub repository_url: Option<String>,
    /// The default branch.
    pub default_branch: Option<String>,
    /// The git author `(name, email)`.
    pub git_author: Option<(String, String)>,
    /// The id of the token it is mapped to.
    pub token: Option<String>,
    /// The environment allowlist (names only).
    pub env_allowlist: Vec<String>,
    /// The Jira settings, once stored.
    pub jira: Option<ProjectJira>,
    /// The default prompt (#2277, migration 0012); `None`: the daemon-wide one applies.
    pub default_prompt: Option<String>,
    /// The issue tracker setting (#2341, migration 0015); `None`: not set yet.
    pub tracker: Option<ProjectTracker>,
    /// `(daemon, path)` pairs, in daemon then path order.
    pub placements: Vec<(String, String)>,
}

/// A change to one row; `None` keeps a field.
#[derive(Debug, Clone, Default)]
pub struct RowChange {
    /// The repository URL.
    pub repository_url: Option<String>,
    /// The default branch.
    pub default_branch: Option<String>,
    /// The git author; `Some(None)` clears it.
    pub git_author: Option<Option<(String, String)>>,
    /// The token mapping; `Some(None)` clears it. A token that does not exist when the write
    /// transaction runs leaves the row unchanged ([`RowUpdate::UnknownToken`]).
    pub token: Option<Option<String>>,
    /// Every placement, replacing the old ones.
    pub placements: Option<Vec<(String, String)>>,
    /// The environment allowlist, replacing the old one.
    pub env_allowlist: Option<Vec<String>>,
    /// The Jira settings, replacing the old ones.
    pub jira: Option<ProjectJira>,
    /// The issue tracker setting, replacing the old one; written in the same statement as `jira`,
    /// so a save of both is whole.
    pub tracker: Option<ProjectTracker>,
    /// The default prompt; `Some(None)` clears it.
    pub default_prompt: Option<Option<String>>,
}

/// What [`SqlProjectStore::update`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowUpdate {
    /// The change is stored; `old_token` is the mapping before it.
    Done {
        /// The token id the project was mapped to before the change.
        old_token: Option<String>,
    },
    /// The change names a token that does not exist; nothing was written.
    UnknownToken,
}

/// Whether a project holds something stored outside the database (#2341: a Jira token file), so
/// its row is not empty whatever its columns say.
type Holds = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// The registry rows of one tenant.
pub struct SqlProjectStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
    holds: Holds,
}

impl SqlProjectStore {
    /// The rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self {
            db,
            tenant,
            holds: Arc::new(|_| false),
        }
    }

    /// The same store, keeping every row for which `holds` answers `true` when it would otherwise
    /// go as empty and unplaced (#2341, FR-015: a project's Jira token goes only with a delete).
    #[must_use]
    pub fn holding(self, holds: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        Self {
            holds: Arc::new(holds),
            ..self
        }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Every project, in identity order.
    pub fn list(&self) -> Result<Vec<ProjectRow>, StoreError> {
        self.db.run(async {
            let pool = self.db.pool();
            let rows = sqlx::query(
                "SELECT r.identity, r.name, r.repository_url, r.default_branch, \
                 r.git_author_name, r.git_author_email, r.env_allowlist, r.jira_settings, r.issue_tracker, r.default_prompt, m.token_id \
                 FROM project_registry r \
                 LEFT JOIN project_tokens m \
                 ON m.tenant_id = r.tenant_id AND m.project_identity = r.identity \
                 WHERE r.tenant_id = $1 ORDER BY r.identity",
            )
            .bind(self.tenant())
            .fetch_all(pool)
            .await?;
            let placements = sqlx::query(
                "SELECT identity, daemon_id, path FROM project_placements WHERE tenant_id = $1 \
                 ORDER BY identity, daemon_id, path",
            )
            .bind(self.tenant())
            .fetch_all(pool)
            .await?;
            let mut out = Vec::with_capacity(rows.len());
            for row in &rows {
                let identity: String = row.try_get("identity")?;
                let author: (Option<String>, Option<String>) = (
                    row.try_get("git_author_name")?,
                    row.try_get("git_author_email")?,
                );
                let mut placed = Vec::new();
                for p in &placements {
                    if p.try_get::<String, _>("identity")? == identity {
                        placed.push((p.try_get("daemon_id")?, p.try_get("path")?));
                    }
                }
                out.push(ProjectRow {
                    name: row.try_get("name")?,
                    repository_url: row.try_get("repository_url")?,
                    default_branch: row.try_get("default_branch")?,
                    git_author: author.0.zip(author.1),
                    token: row.try_get("token_id")?,
                    env_allowlist: allowlist_of(&identity, &row.try_get::<String, _>("env_allowlist")?),
                    jira: jira_of(&identity, row.try_get("jira_settings")?),
                    default_prompt: row
                        .try_get::<Option<String>, _>("default_prompt")?
                        .filter(|text| !text.is_empty()),
                    tracker: tracker_of(&identity, row.try_get("issue_tracker")?),
                    placements: placed,
                    identity,
                });
            }
            Ok(out)
        })
    }

    /// Apply `change` to project `identity`, adding its row when it is new, in one transaction.
    pub fn update(&self, identity: &str, change: &RowChange) -> Result<RowUpdate, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let (tenant, identity) = (self.tenant(), identity.to_owned());
            if let Some(Some(token)) = &change.token {
                let found: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM github_tokens WHERE tenant_id = $1 AND id = $2",
                )
                .bind(tenant.clone())
                .bind(token.clone())
                .fetch_one(&mut *tx)
                .await?;
                if found == 0 {
                    return Ok(RowUpdate::UnknownToken);
                }
            }
            let old_token: Option<String> = sqlx::query_scalar(
                "SELECT token_id FROM project_tokens WHERE tenant_id = $1 AND project_identity = $2",
            )
            .bind(tenant.clone())
            .bind(identity.clone())
            .fetch_optional(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO project_registry (tenant_id, identity, owner_user_id) \
                 VALUES ($1, $2, $3) ON CONFLICT (tenant_id, identity) DO NOTHING",
            )
            .bind(tenant.clone())
            .bind(identity.clone())
            .bind(UNOWNED.to_owned())
            .execute(&mut *tx)
            .await?;
            for (column, value) in [
                ("repository_url", &change.repository_url),
                ("default_branch", &change.default_branch),
            ] {
                if let Some(value) = value {
                    sqlx::query(&format!(
                        "UPDATE project_registry SET {column} = $1 \
                         WHERE tenant_id = $2 AND identity = $3"
                    ))
                    .bind(value.clone())
                    .bind(tenant.clone())
                    .bind(identity.clone())
                    .execute(&mut *tx)
                    .await?;
                }
            }
            if let Some(author) = &change.git_author {
                let (name, email) = author.clone().unzip();
                sqlx::query(
                    "UPDATE project_registry SET git_author_name = $1, git_author_email = $2 \
                     WHERE tenant_id = $3 AND identity = $4",
                )
                .bind(name)
                .bind(email)
                .bind(tenant.clone())
                .bind(identity.clone())
                .execute(&mut *tx)
                .await?;
            }
            if let Some(token) = &change.token {
                sqlx::query(
                    "DELETE FROM project_tokens WHERE tenant_id = $1 AND project_identity = $2",
                )
                .bind(tenant.clone())
                .bind(identity.clone())
                .execute(&mut *tx)
                .await?;
                if let Some(token) = token {
                    sqlx::query(
                        "INSERT INTO project_tokens \
                         (tenant_id, project_identity, token_id, owner_user_id) \
                         VALUES ($1, $2, $3, $4)",
                    )
                    .bind(tenant.clone())
                    .bind(identity.clone())
                    .bind(token.clone())
                    .bind(UNOWNED.to_owned())
                    .execute(&mut *tx)
                    .await?;
                }
            }
            if let Some(names) = &change.env_allowlist {
                sqlx::query(
                    "UPDATE project_registry SET env_allowlist = $1 \
                     WHERE tenant_id = $2 AND identity = $3",
                )
                .bind(serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()))
                .bind(tenant.clone())
                .bind(identity.clone())
                .execute(&mut *tx)
                .await?;
            }
            // #2341: the Jira settings and the tracker in one statement, so a save of both is whole.
            let mut sets: Vec<(&str, Option<String>)> = Vec::new();
            if let Some(jira) = &change.jira {
                sets.push(("jira_settings", serde_json::to_string(jira).ok()));
            }
            if let Some(tracker) = &change.tracker {
                sets.push(("issue_tracker", serde_json::to_string(tracker).ok()));
            }
            if !sets.is_empty() {
                let assignments: Vec<String> = sets
                    .iter()
                    .enumerate()
                    .map(|(n, (column, _))| format!("{column} = ${}", n + 1))
                    .collect();
                let sql = format!(
                    "UPDATE project_registry SET {} WHERE tenant_id = ${} AND identity = ${}",
                    assignments.join(", "),
                    sets.len() + 1,
                    sets.len() + 2
                );
                let mut update = sqlx::query(&sql);
                for (_, value) in sets {
                    update = update.bind(value);
                }
                update
                    .bind(tenant.clone())
                    .bind(identity.clone())
                    .execute(&mut *tx)
                    .await?;
            }
            if let Some(prompt) = &change.default_prompt {
                sqlx::query(
                    "UPDATE project_registry SET default_prompt = $1 \
                     WHERE tenant_id = $2 AND identity = $3",
                )
                .bind(prompt.clone())
                .bind(tenant.clone())
                .bind(identity.clone())
                .execute(&mut *tx)
                .await?;
            }
            if let Some(placements) = &change.placements {
                sqlx::query(
                    "DELETE FROM project_placements WHERE tenant_id = $1 AND identity = $2",
                )
                .bind(tenant.clone())
                .bind(identity.clone())
                .execute(&mut *tx)
                .await?;
                for (daemon, path) in placements {
                    sqlx::query(
                        "INSERT INTO project_placements \
                         (tenant_id, identity, daemon_id, path, owner_user_id) \
                         VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
                    )
                    .bind(tenant.clone())
                    .bind(identity.clone())
                    .bind(daemon.clone())
                    .bind(path.clone())
                    .bind(UNOWNED.to_owned())
                    .execute(&mut *tx)
                    .await?;
                }
            }
            tx.commit().await?;
            Ok(RowUpdate::Done { old_token })
        })
    }
}

/// How [`SqlProjectStore::reconcile`] treats a daemon's placements its catalog does not list
/// (#2277, research R2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reconcile {
    /// Add the listed ones only: a stateless daemon that restarted lists nothing yet.
    AddOnly,
    /// Add the listed ones and drop the others.
    Full,
}

/// What [`SqlProjectStore::delete`] did (#2277, contracts/client-api.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowDelete {
    /// The row, its token mapping and its upstream mappings are gone.
    Done,
    /// No such row.
    Unknown,
    /// It still has a placement.
    StillPlaced,
}

/// The rows that hold nothing but their identity (data-model.md, *Entry is "empty"*): no token or
/// upstream mapping, repository URL, default branch, git author, Jira settings, issue tracker, default
/// prompt or allowlist.
const EMPTY: &str = "(r.repository_url IS NULL OR r.repository_url = '') \
     AND (r.default_branch IS NULL OR r.default_branch = '') \
     AND r.git_author_name IS NULL AND r.jira_settings IS NULL AND r.issue_tracker IS NULL \
     AND (r.default_prompt IS NULL OR r.default_prompt = '') \
     AND (r.env_allowlist = '[]' OR r.env_allowlist = '') \
     AND NOT EXISTS (SELECT 1 FROM project_tokens t \
       WHERE t.tenant_id = r.tenant_id AND t.project_identity = r.identity) \
     AND NOT EXISTS (SELECT 1 FROM project_upstreams u \
       WHERE u.tenant_id = r.tenant_id AND u.project_identity = r.identity)";

/// No placement of the row.
const UNPLACED: &str = "NOT EXISTS (SELECT 1 FROM project_placements p \
     WHERE p.tenant_id = r.tenant_id AND p.identity = r.identity)";

impl SqlProjectStore {
    /// Project `identity` placed at `path` on `daemon`, its row added when absent (#2277,
    /// FR-001); `true` when the row is new. Idempotent.
    pub fn ensure(&self, identity: &str, daemon: &str, path: &str) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let created = ensure_in(&mut tx, &self.tenant(), identity, daemon, path).await?;
            tx.commit().await?;
            Ok(created)
        })
    }

    /// Remove the placement of `identity` at `path` on `daemon`, and the row when that leaves it
    /// empty and unplaced (#2277, FR-002); `true` when the row went. Idempotent.
    pub fn drop_placement(
        &self,
        identity: &str,
        daemon: &str,
        path: &str,
    ) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let gone = drop_in(
                &mut tx,
                &self.tenant(),
                identity,
                daemon,
                path,
                &*self.holds,
            )
            .await?;
            tx.commit().await?;
            Ok(gone)
        })
    }

    /// Make the registry follow `listed`, the `(identity, path)` pairs `daemon`'s catalog holds
    /// (#2277, FR-004): each is ensured; under [`Reconcile::Full`] a placement on `daemon` that
    /// is not listed is dropped as [`Self::drop_placement`] drops it. One write transaction: the
    /// placements it drops are read inside it, so a placement another writer adds meanwhile is
    /// either seen and judged, or added after, never dropped from a stale read.
    pub fn reconcile(
        &self,
        daemon: &str,
        listed: &[(String, String)],
        mode: Reconcile,
    ) -> Result<(), StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            for (identity, path) in listed {
                ensure_in(&mut tx, &tenant, identity, daemon, path).await?;
            }
            if mode == Reconcile::Full {
                let placed = sqlx::query(
                    "SELECT identity, path FROM project_placements \
                     WHERE tenant_id = $1 AND daemon_id = $2",
                )
                .bind(tenant.clone())
                .bind(daemon.to_owned())
                .fetch_all(&mut *tx)
                .await?;
                for row in placed {
                    let (identity, path): (String, String) =
                        (row.try_get("identity")?, row.try_get("path")?);
                    let kept = listed.iter().any(|(i, p)| *i == identity && *p == path);
                    if !kept {
                        drop_in(&mut tx, &tenant, &identity, daemon, &path, &*self.holds).await?;
                    }
                }
            }
            tx.commit().await?;
            Ok(())
        })
    }

    /// Delete every row that is empty and unplaced (#2277, data-model.md); how many went.
    pub fn prune_empty_unplaced(&self) -> Result<u64, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let empty = sqlx::query(&format!(
                "SELECT r.identity FROM project_registry r WHERE r.tenant_id = $1 \
                 AND {EMPTY} AND {UNPLACED}"
            ))
            .bind(self.tenant())
            .fetch_all(&mut *tx)
            .await?;
            let mut gone = 0;
            for row in empty {
                let identity: String = row.try_get("identity")?;
                if !(self.holds)(&identity) {
                    gone += delete_row(&mut tx, &self.tenant(), &identity).await?;
                }
            }
            tx.commit().await?;
            Ok(gone)
        })
    }

    /// Delete the unplaced row `identity` with its token and upstream mappings, in one
    /// transaction (#2277, FR-003). Credentials themselves are the caller's.
    pub fn delete(&self, identity: &str) -> Result<RowDelete, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let (tenant, identity) = (self.tenant(), identity.to_owned());
            let found: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM project_registry WHERE tenant_id = $1 AND identity = $2",
            )
            .bind(tenant.clone())
            .bind(identity.clone())
            .fetch_one(&mut *tx)
            .await?;
            if found == 0 {
                return Ok(RowDelete::Unknown);
            }
            let placed: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM project_placements WHERE tenant_id = $1 AND identity = $2",
            )
            .bind(tenant.clone())
            .bind(identity.clone())
            .fetch_one(&mut *tx)
            .await?;
            if placed > 0 {
                return Ok(RowDelete::StillPlaced);
            }
            for statement in [
                "DELETE FROM project_tokens WHERE tenant_id = $1 AND project_identity = $2",
                "DELETE FROM project_upstreams WHERE tenant_id = $1 AND project_identity = $2",
                "DELETE FROM project_registry WHERE tenant_id = $1 AND identity = $2",
            ] {
                sqlx::query(statement)
                    .bind(tenant.clone())
                    .bind(identity.clone())
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            Ok(RowDelete::Done)
        })
    }
}

/// A project's kept allowlist. A row that is not a list of names yields none (so no variable is
/// passed on), and the project is named in the log, never the row's contents.
type WriteTx = sqlx::Transaction<'static, sqlx::Any>;

/// [`SqlProjectStore::ensure`] inside `tx`.
async fn ensure_in(
    tx: &mut WriteTx,
    tenant: &str,
    identity: &str,
    daemon: &str,
    path: &str,
    holds: &(dyn Fn(&str) -> bool + Send + Sync),
) -> Result<bool, sqlx::Error> {
    let created = sqlx::query(
        "INSERT INTO project_registry (tenant_id, identity, owner_user_id) \
         VALUES ($1, $2, $3) ON CONFLICT (tenant_id, identity) DO NOTHING",
    )
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .bind(UNOWNED.to_owned())
    .execute(&mut **tx)
    .await?
    .rows_affected()
        > 0;
    sqlx::query(
        "INSERT INTO project_placements \
         (tenant_id, identity, daemon_id, path, owner_user_id) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
    )
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .bind(daemon.to_owned())
    .bind(path.to_owned())
    .bind(UNOWNED.to_owned())
    .execute(&mut **tx)
    .await?;
    Ok(created)
}

/// [`SqlProjectStore::drop_placement`] inside `tx`.
async fn drop_in(
    tx: &mut WriteTx,
    tenant: &str,
    identity: &str,
    daemon: &str,
    path: &str,
    holds: &(dyn Fn(&str) -> bool + Send + Sync),
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "DELETE FROM project_placements \
         WHERE tenant_id = $1 AND identity = $2 AND daemon_id = $3 AND path = $4",
    )
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .bind(daemon.to_owned())
    .bind(path.to_owned())
    .execute(&mut **tx)
    .await?;
    let empty = sqlx::query(&format!(
        "SELECT 1 FROM project_registry r WHERE r.tenant_id = $1 AND r.identity = $2 \
         AND {EMPTY} AND {UNPLACED}"
    ))
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .fetch_optional(&mut **tx)
    .await?
    .is_some();
    if !empty || holds(identity) {
        return Ok(false);
    }
    Ok(delete_row(tx, tenant, identity).await? > 0)
}

/// Delete row `identity` of `tenant`; how many went (0 or 1).
async fn delete_row(tx: &mut WriteTx, tenant: &str, identity: &str) -> Result<u64, sqlx::Error> {
    Ok(
        sqlx::query("DELETE FROM project_registry WHERE tenant_id = $1 AND identity = $2")
            .bind(tenant.to_owned())
            .bind(identity.to_owned())
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    )
}

fn allowlist_of(project: &str, kept: &str) -> Vec<String> {
    serde_json::from_str(kept).unwrap_or_else(|_| {
        tracing::warn!(
            project,
            "a project's kept environment allowlist is not a list of names; none is applied"
        );
        Vec::new()
    })
}

/// A project's kept Jira settings. A row that does not parse yields none (so an order leaves the
/// daemon's own as they are), and the project is named in the log, never the row's contents.
fn jira_of(project: &str, kept: Option<String>) -> Option<ProjectJira> {
    kept_json(
        project,
        kept,
        "a project's kept Jira settings do not parse; none are applied",
    )
}

/// A project's kept tracker setting (#2341). A row that does not parse yields none ("not set
/// yet"), and the project is named in the log, never the row's contents.
fn tracker_of(project: &str, kept: Option<String>) -> Option<ProjectTracker> {
    kept_json(
        project,
        kept,
        "a project's kept issue tracker does not parse; none is applied",
    )
}

/// `kept` parsed as JSON; `None` when absent or unparseable, the latter logged as `warning`.
fn kept_json<T: serde::de::DeserializeOwned>(
    project: &str,
    kept: Option<String>,
    warning: &'static str,
) -> Option<T> {
    serde_json::from_str(&kept?)
        .map_err(|_| tracing::warn!(project, "{warning}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::{allowlist_of, jira_of, tracker_of};

    #[test]
    fn a_kept_tracker_that_does_not_parse_is_not_set() {
        assert_eq!(tracker_of("p", None), None);
        assert_eq!(tracker_of("p", Some("{not json".to_owned())), None);
        let kept = tracker_of(
            "p",
            Some(r#"{"kind":"jira","github":{},"origin":"user"}"#.to_owned()),
        );
        assert_eq!(
            kept.map(|t| t.kind),
            Some(micold_core::project_registry::TrackerKind::Jira)
        );
    }

    #[test]
    fn kept_jira_settings_that_do_not_parse_apply_none() {
        assert_eq!(jira_of("p", None), None);
        assert_eq!(jira_of("p", Some("{not json".to_owned())), None);
        let kept = jira_of(
            "p",
            Some(r#"{"base_url":"https://jira.example.org"}"#.to_owned()),
        );
        assert_eq!(
            kept.and_then(|j| j.base_url).as_deref(),
            Some("https://jira.example.org")
        );
    }

    #[test]
    fn a_kept_allowlist_that_is_not_a_list_applies_none() {
        assert_eq!(
            allowlist_of("p", r#"["A_VAR","B_VAR"]"#),
            ["A_VAR", "B_VAR"]
        );
        assert!(allowlist_of("p", "{not json").is_empty());
        assert!(allowlist_of("p", r#"{"A_VAR":1}"#).is_empty());
    }
}
