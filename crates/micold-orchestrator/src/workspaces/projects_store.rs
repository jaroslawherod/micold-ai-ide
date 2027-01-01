//! The orchestrator's project registry rows over the SQL store (#2126 M4, data-model.md, migration
//! 0004): one row per project identity, its placements, and its token mapping (kept in
//! `project_tokens`, migration 0002); its Jira settings since #2126 M8 (migration 0011) and its default prompt since #2277 (0012).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use micold_core::fleet::record::{TenantId, UNOWNED};
use micold_core::fleet::store::StoreError;
use micold_core::workspaces::project_registry::{ProjectJira, ProjectTracker};
use micold_core::workspaces::repository::{
    check_repository_url, identity_label, repository_label, Repository,
};
use sqlx::Row as _;

use crate::coordination::queue_store::SqlQueueStore;
use crate::fleet::provisioning::PROVISIONED_ID_PREFIX;
use crate::platform::store::StoreHandle;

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
    /// Its repositories in the order they were added (#2778, FR-080); exactly one is the harness.
    pub repositories: Vec<Repository>,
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
    /// The project's own limits and rules of its board, as JSON; `Some(None)` clears them.
    pub kanban: Option<Option<String>>,
    /// Whether a merge needs the owner's approval (#2814 FR-049).
    pub require_approval: Option<bool>,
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

/// The projects whose rows went since the start, however they went, for whoever keeps something of
/// them outside the database (#2996: their workers' values in the cluster). In memory only.
#[derive(Default)]
pub struct GoneProjects {
    /// With each, when it was told last: a [`Self::done`] is for what was told before it.
    waiting: Mutex<BTreeMap<String, u64>>,
    told: AtomicU64,
    added: tokio::sync::Notify,
}

impl GoneProjects {
    fn waiting(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, u64>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether something of `identity` may be left: what is stored for it now would go with that.
    pub fn holds(&self, identity: &str) -> bool {
        self.waiting().contains_key(identity)
    }

    /// Something of `identities` is left.
    pub(crate) fn add(&self, identities: Vec<String>) {
        if !identities.is_empty() {
            let told = self.told.fetch_add(1, Ordering::Relaxed);
            let identities = identities.into_iter().map(|identity| (identity, told));
            self.waiting().extend(identities);
            self.added.notify_one();
        }
    }

    /// Those that are not [`Self::done`], once there are any, each with what [`Self::done`] takes.
    /// For one caller at a time.
    pub async fn next(&self) -> Vec<(String, u64)> {
        loop {
            let waiting: Vec<_> = self.waiting().clone().into_iter().collect();
            if !waiting.is_empty() {
                return waiting;
            }
            self.added.notified().await;
        }
    }

    /// Nothing is left of what `identity` had when [`Self::next`] gave it with `told`; it stays when
    /// it was told again since.
    pub fn done(&self, identity: &str, told: u64) {
        let mut waiting = self.waiting();
        if waiting.get(identity) == Some(&told) {
            waiting.remove(identity);
        }
    }
}

/// The registry rows of one tenant.
pub struct SqlProjectStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
    holds: Holds,
    gone: Arc<GoneProjects>,
}

impl SqlProjectStore {
    /// The rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self {
            db,
            tenant,
            holds: Arc::new(|_| false),
            gone: Arc::default(),
        }
    }

    /// The projects whose rows went.
    pub fn gone(&self) -> Arc<GoneProjects> {
        Arc::clone(&self.gone)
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
                "SELECT r.identity, r.name, coalesce(h.url, r.repository_url) AS repository_url, \
                 coalesce(h.default_branch, r.default_branch) AS default_branch, \
                 r.git_author_name, r.git_author_email, r.env_allowlist, r.jira_settings, r.issue_tracker, r.default_prompt, m.token_id \
                 FROM project_registry r \
                 LEFT JOIN project_tokens m \
                 ON m.tenant_id = r.tenant_id AND m.project_identity = r.identity \
                 LEFT JOIN project_repositories h \
                 ON h.tenant_id = r.tenant_id AND h.project = r.identity AND h.harness = TRUE \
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
            let repositories = sqlx::query(&format!(
                "SELECT project, {REPOSITORY_COLUMNS} FROM project_repositories \
                 WHERE tenant_id = $1 ORDER BY project, added_seq"
            ))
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
                let mut repos = Vec::new();
                for r in &repositories {
                    if r.try_get::<String, _>("project")? == identity {
                        repos.push(repository_of(r)?);
                    }
                }
                out.push(ProjectRow {
                    repositories: repos,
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

    /// The projects whose approval before a merge an owner set (#3499).
    pub fn approval_set(&self) -> Result<BTreeSet<String>, StoreError> {
        self.db.run(async {
            let set: Vec<String> = sqlx::query_scalar(
                "SELECT identity FROM project_registry \
                 WHERE tenant_id = $1 AND require_approval_set = 1",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?;
            Ok(set.into_iter().collect())
        })
    }

    /// Apply `change` to project `identity`, adding its row when it is new, in one transaction.
    pub fn update(&self, identity: &str, change: &RowChange) -> Result<RowUpdate, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let (tenant, identity) = (self.tenant(), identity.to_owned());
            if change.require_approval.is_some() {
                crate::coordination::board_store::lock_board_in(&mut tx, &tenant).await?;
            }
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
            ensure_repository_in(&mut tx, &tenant, &identity).await?;
            // #2778 R16: the built settings form's URL and branch edit the harness repository.
            for (column, value) in [
                ("url", &change.repository_url),
                ("default_branch", &change.default_branch),
            ] {
                if let Some(value) = value {
                    sqlx::query(&format!(
                        "UPDATE project_repositories SET {column} = $1 \
                         WHERE tenant_id = $2 AND project = $3 AND harness = TRUE"
                    ))
                    .bind(Some(value.clone()).filter(|v| !v.is_empty()))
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
            if let Some(required) = change.require_approval {
                // What is void under the old value stays void under the new one (#3247 R5).
                let board = SqlQueueStore::new(Arc::clone(&self.db), self.tenant.clone());
                board.settle_in(&mut tx).await?;
                sqlx::query(
                    "UPDATE project_registry SET require_approval = $1, require_approval_set = 1 \
                     WHERE tenant_id = $2 AND identity = $3",
                )
                .bind(i64::from(required))
                .bind(tenant.clone())
                .bind(identity.clone())
                .execute(&mut *tx)
                .await?;
            }
            if let Some(kanban) = &change.kanban {
                sqlx::query(
                    "UPDATE project_registry SET kanban = $1 \
                     WHERE tenant_id = $2 AND identity = $3",
                )
                .bind(kanban.clone())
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
                    sqlx::query(PLACEMENT_INSERT)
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
/// prompt, allowlist or board limits, that no coordinator selects, and whose workers have no value
/// that a user confirmed (#2996).
const EMPTY: &str = "(r.repository_url IS NULL OR r.repository_url = '') \
     AND (r.default_branch IS NULL OR r.default_branch = '') \
     AND r.git_author_name IS NULL AND r.jira_settings IS NULL AND r.issue_tracker IS NULL \
     AND (r.default_prompt IS NULL OR r.default_prompt = '') \
     AND r.kanban IS NULL AND r.require_approval = 1 AND r.require_approval_set = 0 \
     AND (r.env_allowlist = '[]' OR r.env_allowlist = '') \
     AND NOT EXISTS (SELECT 1 FROM project_tokens t \
       WHERE t.tenant_id = r.tenant_id AND t.project_identity = r.identity) \
     AND NOT EXISTS (SELECT 1 FROM project_upstreams u \
       WHERE u.tenant_id = r.tenant_id AND u.project_identity = r.identity) \
     AND NOT EXISTS (SELECT 1 FROM project_repositories x \
       WHERE x.tenant_id = r.tenant_id AND x.project = r.identity AND x.url IS NOT NULL) \
     AND NOT EXISTS (SELECT 1 FROM coordinator_projects c \
       WHERE c.tenant_id = r.tenant_id AND c.project = r.identity) \
     AND NOT EXISTS (SELECT 1 FROM worker_changes h \
       WHERE h.tenant_id = r.tenant_id AND h.project = r.identity) \
     AND NOT EXISTS (SELECT 1 FROM worker_settings_writes h \
       WHERE h.tenant_id = r.tenant_id AND h.project = r.identity)";

/// No placement of the row, and no worker's pod that is to have one (#2915).
const UNPLACED: &str = "NOT EXISTS (SELECT 1 FROM project_placements p \
     WHERE p.tenant_id = r.tenant_id AND p.identity = r.identity) \
     AND NOT EXISTS (SELECT 1 FROM worker_pods w \
     WHERE w.tenant_id = r.tenant_id AND w.project = r.identity)";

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
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            lock_deletion_in(&mut tx, &tenant).await?;
            let gone = drop_in(&mut tx, &tenant, identity, daemon, path, &*self.holds).await?;
            tx.commit().await?;
            if gone {
                self.gone.add(vec![identity.to_owned()]);
            }
            Ok(gone)
        })
    }

    /// Make the registry follow `listed`, the `(identity, path)` pairs `daemon`'s catalog holds
    /// (#2277, FR-004): each is ensured; under [`Reconcile::Full`] a placement on `daemon` that
    /// is not listed is dropped as [`Self::drop_placement`] drops it. One write transaction: the
    /// placements it drops are read inside it, so a placement another writer adds meanwhile is
    /// either seen and judged, or added after, never dropped from a stale read. A provisioned daemon
    /// that is gone for good places nothing: the catalog of one that just linked may be read while its
    /// instance is removed, and arrive after its placements were dropped.
    pub fn reconcile(
        &self,
        daemon: &str,
        listed: &[(String, String)],
        mode: Reconcile,
    ) -> Result<(), StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            let is_provisioned = daemon.starts_with(PROVISIONED_ID_PREFIX);
            if mode == Reconcile::Full || is_provisioned {
                lock_deletion_in(&mut tx, &tenant).await?;
            }
            let is_gone = is_provisioned && !is_made_in(&mut tx, &tenant, daemon).await?;
            let listed = if is_gone { &[] } else { listed };
            for (identity, path) in listed {
                ensure_in(&mut tx, &tenant, identity, daemon, path).await?;
            }
            let mut gone = Vec::new();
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
                    if !kept
                        && drop_in(&mut tx, &tenant, &identity, daemon, &path, &*self.holds).await?
                    {
                        gone.push(identity);
                    }
                }
            }
            tx.commit().await?;
            self.gone.add(gone);
            Ok(())
        })
    }

    /// Remove every placement on `daemon`, which was forgotten or revoked, and each row that
    /// leaves empty and unplaced; how many placements went. A daemon that links again places what
    /// it lists.
    pub fn drop_daemon(&self, daemon: &str) -> Result<u64, StoreError> {
        self.drop_where("p.daemon_id = $2", Some(daemon))
    }

    /// Remove the placements nothing will reconcile away: those on a revoked daemon, and those of
    /// a coordinator's state area, which is no project (#2460 FR-018); how many went.
    pub fn drop_stale_placements(&self) -> Result<u64, StoreError> {
        self.drop_where(
            "EXISTS (SELECT 1 FROM enrolled_daemons d WHERE d.tenant_id = p.tenant_id \
                 AND d.daemon_id = p.daemon_id AND d.revoked_at IS NOT NULL) \
             OR EXISTS (SELECT 1 FROM coordinators c WHERE c.tenant_id = p.tenant_id \
                 AND p.path LIKE '%/coordinator-areas/' || c.id)",
            None,
        )
    }

    /// Drop, as [`Self::drop_placement`] does, the placements `p` that `stale` picks, its `$2`
    /// bound to `daemon`; how many went.
    fn drop_where(&self, stale: &str, daemon: Option<&str>) -> Result<u64, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            lock_deletion_in(&mut tx, &tenant).await?;
            let sql = format!(
                "SELECT p.identity, p.daemon_id, p.path FROM project_placements p \
                 WHERE p.tenant_id = $1 AND ({stale})"
            );
            let mut query = sqlx::query(&sql).bind(tenant.clone());
            if let Some(daemon) = daemon {
                query = query.bind(daemon.to_owned());
            }
            let found = query.fetch_all(&mut *tx).await?;
            let mut gone = Vec::new();
            for row in &found {
                let identity: String = row.try_get("identity")?;
                let daemon: String = row.try_get("daemon_id")?;
                let path: String = row.try_get("path")?;
                if drop_in(&mut tx, &tenant, &identity, &daemon, &path, &*self.holds).await? {
                    gone.push(identity);
                }
            }
            tx.commit().await?;
            self.gone.add(gone);
            Ok(found.len() as u64)
        })
    }

    /// Delete every row that is empty and unplaced (#2277, data-model.md); how many went.
    pub fn prune_empty_unplaced(&self) -> Result<u64, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            lock_deletion_in(&mut tx, &self.tenant()).await?;
            let empty = sqlx::query(&format!(
                "SELECT r.identity FROM project_registry r WHERE r.tenant_id = $1 \
                 AND {EMPTY} AND {UNPLACED}"
            ))
            .bind(self.tenant())
            .fetch_all(&mut *tx)
            .await?;
            let mut gone = Vec::new();
            for row in empty {
                let identity: String = row.try_get("identity")?;
                if !(self.holds)(&identity)
                    && delete_row(&mut tx, &self.tenant(), &identity).await? > 0
                {
                    gone.push(identity);
                }
            }
            tx.commit().await?;
            let count = gone.len() as u64;
            self.gone.add(gone);
            Ok(count)
        })
    }

    /// Delete the unplaced row `identity` with its token and upstream mappings, in one
    /// transaction (#2277, FR-003). Credentials themselves are the caller's.
    pub fn delete(&self, identity: &str) -> Result<RowDelete, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let (tenant, identity) = (self.tenant(), identity.to_owned());
            lock_deletion_in(&mut tx, &tenant).await?;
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
                "SELECT (SELECT count(*) FROM project_placements \
                 WHERE tenant_id = $1 AND identity = $2) \
                 + (SELECT count(*) FROM worker_pods WHERE tenant_id = $1 AND project = $2)",
            )
            .bind(tenant.clone())
            .bind(identity.clone())
            .fetch_one(&mut *tx)
            .await?;
            if placed > 0 {
                return Ok(RowDelete::StillPlaced);
            }
            crate::coordination::worker_proposals_store::delete_of_project_in(
                &mut tx, &tenant, &identity,
            )
            .await?;
            for statement in [
                "DELETE FROM project_tokens WHERE tenant_id = $1 AND project_identity = $2",
                "DELETE FROM project_upstreams WHERE tenant_id = $1 AND project_identity = $2",
                "DELETE FROM project_repositories WHERE tenant_id = $1 AND project = $2",
                EVIDENCE_DELETE,
                "DELETE FROM project_registry WHERE tenant_id = $1 AND identity = $2",
            ] {
                sqlx::query(statement)
                    .bind(tenant.clone())
                    .bind(identity.clone())
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            self.gone.add(vec![identity]);
            Ok(RowDelete::Done)
        })
    }
}

/// A project's kept allowlist. A row that is not a list of names yields none (so no variable is
/// passed on), and the project is named in the log, never the row's contents.
type WriteTx = sqlx::Transaction<'static, sqlx::Any>;

/// Takes, first in a transaction that can delete a project, the lock under which the start of a
/// worker and a proposal for its workers read that there is one (#2915, #2996).
async fn lock_deletion_in(tx: &mut WriteTx, tenant: &str) -> Result<(), sqlx::Error> {
    crate::coordination::board_store::lock_board_in(tx, tenant).await
}

/// Whether the provisioned `daemon` has its row.
async fn is_made_in(tx: &mut WriteTx, tenant: &str, daemon: &str) -> Result<bool, sqlx::Error> {
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM provisioned_daemons WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant.to_owned())
    .bind(daemon.to_owned())
    .fetch_one(&mut **tx)
    .await?;
    Ok(rows > 0)
}

/// [`SqlProjectStore::ensure`] inside `tx`.
async fn ensure_in(
    tx: &mut WriteTx,
    tenant: &str,
    identity: &str,
    daemon: &str,
    path: &str,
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
    ensure_repository_in(tx, tenant, identity).await?;
    sqlx::query(PLACEMENT_INSERT)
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

/// What its workers failed of goes with the project (#2996 FR-040).
const EVIDENCE_DELETE: &str = "DELETE FROM worker_evidence WHERE tenant_id = $1 AND project = $2";

/// Delete row `identity` of `tenant`; how many went (0 or 1).
async fn delete_row(tx: &mut WriteTx, tenant: &str, identity: &str) -> Result<u64, sqlx::Error> {
    crate::coordination::worker_proposals_store::delete_of_project_in(&mut *tx, tenant, identity)
        .await?;
    sqlx::query(EVIDENCE_DELETE)
        .bind(tenant.to_owned())
        .bind(identity.to_owned())
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM project_repositories WHERE tenant_id = $1 AND project = $2")
        .bind(tenant.to_owned())
        .bind(identity.to_owned())
        .execute(&mut **tx)
        .await?;
    Ok(
        sqlx::query("DELETE FROM project_registry WHERE tenant_id = $1 AND identity = $2")
            .bind(tenant.to_owned())
            .bind(identity.to_owned())
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    )
}

/// A placement a daemon reports, filed under the project's own repository: the one whose URL is
/// the registry row's, else the earliest added (#2778, migration 0021). Never the harness as such:
/// the harness can be switched to another repository, and a daemon's checkout does not move.
const PLACEMENT_INSERT: &str = "INSERT INTO project_placements \
     (tenant_id, identity, daemon_id, path, owner_user_id, repository) \
     VALUES ($1, $2, $3, $4, $5, coalesce(\
       (SELECT r.id FROM project_repositories r JOIN project_registry g \
          ON g.tenant_id = r.tenant_id AND g.identity = r.project \
        WHERE r.tenant_id = $1 AND r.project = $2 AND r.url = g.repository_url), \
       (SELECT r.id FROM project_repositories r WHERE r.tenant_id = $1 AND r.project = $2 \
        ORDER BY r.added_seq LIMIT 1))) ON CONFLICT DO NOTHING";

/// The columns [`repository_of`] reads.
const REPOSITORY_COLUMNS: &str =
    "id, label, url, default_branch, CAST(CASE WHEN harness THEN 1 ELSE 0 END AS BIGINT) AS harness";

fn repository_of(row: &sqlx::any::AnyRow) -> Result<Repository, sqlx::Error> {
    Ok(Repository {
        id: row.try_get("id")?,
        label: row.try_get("label")?,
        url: row.try_get("url")?,
        default_branch: row.try_get("default_branch")?,
        harness: row.try_get::<i64, _>("harness")? != 0,
    })
}

/// Give project `identity` its one repository when it has none (FR-080: never zero), from the
/// registry row's URL and branch, as migration 0021 does for the rows it found.
async fn ensure_repository_in(
    tx: &mut WriteTx,
    tenant: &str,
    identity: &str,
) -> Result<(), sqlx::Error> {
    let has: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM project_repositories WHERE tenant_id = $1 AND project = $2",
    )
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .fetch_one(&mut **tx)
    .await?;
    if has > 0 {
        return Ok(());
    }
    let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT repository_url, default_branch FROM project_registry \
         WHERE tenant_id = $1 AND identity = $2",
    )
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .fetch_optional(&mut **tx)
    .await?;
    let Some((url, branch)) = row else {
        return Ok(());
    };
    let url = url.filter(|u| !u.is_empty());
    let label = match &url {
        Some(url) => repository_label(url, &[]),
        None => identity_label(identity),
    };
    sqlx::query(
        "INSERT INTO project_repositories \
         (tenant_id, project, id, label, url, default_branch, added_seq, harness) \
         VALUES ($1, $2, 'r1', $3, $4, $5, 1, TRUE)",
    )
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .bind(label)
    .bind(url)
    .bind(branch.filter(|b| !b.is_empty()))
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE project_placements SET repository = 'r1' \
         WHERE tenant_id = $1 AND identity = $2 AND repository IS NULL",
    )
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// What a change to a project's repositories did (#2778, contracts/client-api.md); every refusal
/// changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepositoryChange {
    /// Stored; the project's repositories after it.
    Done(Vec<Repository>),
    /// `unknown_project`.
    UnknownProject,
    /// `invalid_repository_url`.
    InvalidUrl,
    /// `duplicate_repository`: the URL is already one of this project's.
    Duplicate,
    /// `repository_in_use`: the URL belongs to another project.
    InUse,
    /// `unknown_repository`.
    UnknownRepository,
    /// `last_repository`.
    Last,
    /// `harness_repository`: pick another harness first (FR-097).
    Harness,
}

impl RepositoryChange {
    /// The typed refusal code, `None` for [`Self::Done`].
    pub fn code(&self) -> Option<&'static str> {
        Some(match self {
            Self::Done(_) => return None,
            Self::UnknownProject => "unknown_project",
            Self::InvalidUrl => "invalid_repository_url",
            Self::Duplicate => "duplicate_repository",
            Self::InUse => "repository_in_use",
            Self::UnknownRepository => "unknown_repository",
            Self::Last => "last_repository",
            Self::Harness => "harness_repository",
        })
    }
}

async fn repositories_in(
    tx: &mut WriteTx,
    tenant: &str,
    identity: &str,
) -> Result<Vec<Repository>, sqlx::Error> {
    let rows = sqlx::query(&format!(
        "SELECT {REPOSITORY_COLUMNS} FROM project_repositories \
         WHERE tenant_id = $1 AND project = $2 ORDER BY added_seq"
    ))
    .bind(tenant.to_owned())
    .bind(identity.to_owned())
    .fetch_all(&mut **tx)
    .await?;
    rows.iter().map(repository_of).collect()
}

impl SqlProjectStore {
    /// Run `change` on the repositories of the existing project `identity` in one write
    /// transaction; a refusal rolls back.
    fn change_repositories<F>(
        &self,
        identity: &str,
        change: F,
    ) -> Result<RepositoryChange, StoreError>
    where
        F: for<'t> FnOnce(
            &'t mut WriteTx,
            String,
            Vec<Repository>,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<Option<RepositoryChange>, sqlx::Error>>
                    + Send
                    + 't,
            >,
        >,
    {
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
                return Ok(RepositoryChange::UnknownProject);
            }
            ensure_repository_in(&mut tx, &tenant, &identity).await?;
            let before = repositories_in(&mut tx, &tenant, &identity).await?;
            if let Some(refused) = change(&mut tx, identity.clone(), before).await? {
                return Ok(refused);
            }
            let after = repositories_in(&mut tx, &tenant, &identity).await?;
            debug_assert_eq!(after.iter().filter(|r| r.harness).count(), 1);
            tx.commit().await?;
            Ok(RepositoryChange::Done(after))
        })
    }

    /// Add `url` to project `identity` (FR-083); clones nothing.
    pub fn add_repository(
        &self,
        identity: &str,
        url: &str,
    ) -> Result<RepositoryChange, StoreError> {
        if check_repository_url(url).is_err() {
            return Ok(RepositoryChange::InvalidUrl);
        }
        let (tenant, url) = (self.tenant(), url.to_owned());
        self.change_repositories(identity, move |tx, identity, before| {
            Box::pin(async move {
                if before
                    .iter()
                    .any(|r| r.url.as_deref() == Some(url.as_str()))
                {
                    return Ok(Some(RepositoryChange::Duplicate));
                }
                let elsewhere: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM project_repositories \
                     WHERE tenant_id = $1 AND project <> $2 AND url = $3",
                )
                .bind(tenant.clone())
                .bind(identity.clone())
                .bind(url.clone())
                .fetch_one(&mut **tx)
                .await?;
                if elsewhere > 0 {
                    return Ok(Some(RepositoryChange::InUse));
                }
                // The high-water mark, so a removed repository's id is never given out again.
                let seq: i64 = sqlx::query_scalar(
                    "SELECT CAST(CASE WHEN g.repository_seq > coalesce(max(r.added_seq), 0) \
                       THEN g.repository_seq ELSE coalesce(max(r.added_seq), 0) END AS BIGINT) \
                     FROM project_registry g LEFT JOIN project_repositories r \
                       ON r.tenant_id = g.tenant_id AND r.project = g.identity \
                     WHERE g.tenant_id = $1 AND g.identity = $2 GROUP BY g.repository_seq",
                )
                .bind(tenant.clone())
                .bind(identity.clone())
                .fetch_one(&mut **tx)
                .await?;
                sqlx::query(
                    "UPDATE project_registry SET repository_seq = $3 \
                     WHERE tenant_id = $1 AND identity = $2",
                )
                .bind(tenant.clone())
                .bind(identity.clone())
                .bind(seq + 1)
                .execute(&mut **tx)
                .await?;
                let taken: Vec<&str> = before.iter().map(|r| r.label.as_str()).collect();
                let label = repository_label(&url, &taken);
                sqlx::query(
                    "INSERT INTO project_repositories \
                     (tenant_id, project, id, label, url, default_branch, added_seq, harness) \
                     VALUES ($1, $2, $3, $4, $5, NULL, $6, FALSE)",
                )
                .bind(tenant)
                .bind(identity)
                .bind(format!("r{}", seq + 1))
                .bind(label)
                .bind(url)
                .bind(seq + 1)
                .execute(&mut **tx)
                .await?;
                Ok(None)
            })
        })
    }

    /// Set the default branch of repository `id` of project `identity`; blank clears it.
    pub fn set_repository_branch(
        &self,
        identity: &str,
        id: &str,
        branch: &str,
    ) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "UPDATE project_repositories SET default_branch = $1 \
                 WHERE tenant_id = $2 AND project = $3 AND id = $4",
            )
            .bind(Some(branch.trim().to_owned()).filter(|b| !b.is_empty()))
            .bind(self.tenant())
            .bind(identity.to_owned())
            .bind(id.to_owned())
            .execute(self.db.pool())
            .await
            .map(drop)
        })
    }

    /// Remove repository `id` from project `identity` (FR-084): never the last, never the harness.
    pub fn remove_repository(
        &self,
        identity: &str,
        id: &str,
    ) -> Result<RepositoryChange, StoreError> {
        let (tenant, id) = (self.tenant(), id.to_owned());
        self.change_repositories(identity, move |tx, identity, before| {
            Box::pin(async move {
                let Some(target) = before.iter().find(|r| r.id == id) else {
                    return Ok(Some(RepositoryChange::UnknownRepository));
                };
                if before.len() == 1 {
                    return Ok(Some(RepositoryChange::Last));
                }
                if target.harness {
                    return Ok(Some(RepositoryChange::Harness));
                }
                // Its placements go with it: no placement names a repository that is gone.
                sqlx::query(
                    "DELETE FROM project_placements \
                     WHERE tenant_id = $1 AND identity = $2 AND repository = $3",
                )
                .bind(tenant.clone())
                .bind(identity.clone())
                .bind(id.clone())
                .execute(&mut **tx)
                .await?;
                sqlx::query(
                    "DELETE FROM project_repositories \
                     WHERE tenant_id = $1 AND project = $2 AND id = $3",
                )
                .bind(tenant)
                .bind(identity)
                .bind(id)
                .execute(&mut **tx)
                .await?;
                Ok(None)
            })
        })
    }

    /// Make repository `id` the harness of project `identity` (FR-097): one clear and one set in
    /// the same transaction.
    pub fn set_harness(&self, identity: &str, id: &str) -> Result<RepositoryChange, StoreError> {
        let (tenant, id) = (self.tenant(), id.to_owned());
        self.change_repositories(identity, move |tx, identity, before| {
            Box::pin(async move {
                if !before.iter().any(|r| r.id == id) {
                    return Ok(Some(RepositoryChange::UnknownRepository));
                }
                sqlx::query(
                    "UPDATE project_repositories SET harness = (id = $3) \
                     WHERE tenant_id = $1 AND project = $2",
                )
                .bind(tenant)
                .bind(identity)
                .bind(id)
                .execute(&mut **tx)
                .await?;
                Ok(None)
            })
        })
    }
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
    use super::{allowlist_of, jira_of, tracker_of, Reconcile, SqlProjectStore};
    use crate::platform::store::StoreHandle;
    use futures_util::FutureExt;
    use micold_core::fleet::record::TenantId;

    fn store(dir: &std::path::Path) -> SqlProjectStore {
        SqlProjectStore::new(StoreHandle::open_sqlite(dir).unwrap(), TenantId::default())
    }

    fn exec(store: &SqlProjectStore, sql: &'static str) {
        store
            .db
            .run(async {
                sqlx::query(sql).execute(store.db.pool()).await?;
                Ok::<_, sqlx::Error>(())
            })
            .unwrap();
    }

    /// The `(identity, daemon)` of every placement, and the identity of every row.
    fn kept(store: &SqlProjectStore) -> (Vec<(String, String)>, Vec<String>) {
        let rows = store.list().unwrap();
        let placements = rows
            .iter()
            .flat_map(|r| {
                r.placements
                    .iter()
                    .map(|(daemon, _)| (r.identity.clone(), daemon.clone()))
            })
            .collect();
        (placements, rows.into_iter().map(|r| r.identity).collect())
    }

    #[test]
    fn a_dropped_daemon_loses_its_placements_and_the_rows_left_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        store.ensure("remote:h/o/shared", "gone", "/s").unwrap();
        store.ensure("remote:h/o/shared", "live", "/s").unwrap();
        store.ensure("local:gone:/only", "gone", "/only").unwrap();

        assert_eq!(store.drop_daemon("gone").unwrap(), 2);

        let (placements, rows) = kept(&store);
        assert_eq!(placements, [("remote:h/o/shared".into(), "live".into())]);
        assert_eq!(rows, ["remote:h/o/shared"]);
    }

    /// #2968: the catalog of a provisioned daemon that was removed meanwhile arrives after its
    /// placements were dropped, and places nothing.
    #[test]
    fn a_removed_provisioned_daemon_places_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        exec(
            &store,
            "INSERT INTO provisioned_daemons (tenant_id, id, name, kind, settings, desired, state, \
             attempt, created_by, created_at, updated_at) \
             VALUES ('default', 'prov-1', 'n', 'kubernetes', '{}', 'running', '{}', 0, 'u', 1, 1)",
        );
        let shared = "remote:h/o/shared";
        store.ensure(shared, "d1", "/s").unwrap();
        let listed = [(shared.to_owned(), "/s".to_owned())];
        let on = |daemon: &str| (shared.to_owned(), daemon.to_owned());
        for mode in [Reconcile::AddOnly, Reconcile::Full] {
            store.reconcile("prov-1", &listed, mode).unwrap();
            store.reconcile("prov-2", &listed, mode).unwrap();
            assert_eq!(kept(&store).0, [on("d1"), on("prov-1")], "{mode:?}");
        }
        exec(&store, "DELETE FROM provisioned_daemons");
        store.reconcile("prov-1", &[], Reconcile::Full).unwrap();
        for mode in [Reconcile::AddOnly, Reconcile::Full] {
            store.reconcile("prov-1", &listed, mode).unwrap();
            assert_eq!(kept(&store).0, [on("d1")], "{mode:?}");
        }
    }

    /// #2996: a daemon that links and no longer lists a project takes its row, and whoever keeps
    /// something of it elsewhere is told; one that is still placed or listed is not.
    #[test]
    fn a_project_that_a_full_catalog_no_longer_lists_is_told_as_gone() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        store.ensure("remote:h/o/unlisted", "d1", "/u").unwrap();
        store.ensure("remote:h/o/elsewhere", "d1", "/e").unwrap();
        store.ensure("remote:h/o/elsewhere", "d2", "/e").unwrap();
        let listed = [("remote:h/o/listed".to_owned(), "/l".to_owned())];
        store.reconcile("d1", &listed, Reconcile::AddOnly).unwrap();
        assert_eq!(store.gone().next().now_or_never(), None);
        store.reconcile("d1", &listed, Reconcile::Full).unwrap();
        let gone = store.gone().next().now_or_never();
        assert_eq!(gone, Some(vec![("remote:h/o/unlisted".to_owned(), 0)]));
    }

    /// #2996: what is left of a project while what was left before is being deleted is not taken for
    /// deleted with it.
    #[test]
    fn a_project_that_is_gone_again_meanwhile_is_not_done() {
        let gone = super::GoneProjects::default();
        gone.add(vec!["p".to_owned()]);
        let (project, told) = gone.next().now_or_never().unwrap().remove(0);
        gone.add(vec!["p".to_owned()]);
        gone.done(&project, told);
        assert!(gone.holds("p"));
        let (project, told) = gone.next().now_or_never().unwrap().remove(0);
        gone.done(&project, told);
        assert!(!gone.holds("p"));
        assert_eq!(gone.next().now_or_never(), None);
    }

    #[test]
    fn a_row_a_coordinator_selects_stays_when_its_last_daemon_goes() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        store.ensure("remote:h/o/picked", "gone", "/p").unwrap();
        exec(
            &store,
            "INSERT INTO coordinators (tenant_id, id) VALUES ('default','c1')",
        );
        exec(
            &store,
            "INSERT INTO coordinator_projects (tenant_id, coordinator_id, project) \
             VALUES ('default','c1','remote:h/o/picked')",
        );

        store.drop_daemon("gone").unwrap();
        store.prune_empty_unplaced().unwrap();

        assert_eq!(kept(&store), (vec![], vec!["remote:h/o/picked".into()]));
    }

    #[test]
    fn stale_placements_are_those_of_revoked_daemons_and_of_state_areas() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        exec(
            &store,
            "INSERT INTO coordinators (tenant_id, id) VALUES ('default','c1')",
        );
        exec(
            &store,
            "INSERT INTO enrolled_daemons (tenant_id, daemon_id, enrolled_at, token_id, \
             current_serial, current_expires_at, revoked_at) \
             VALUES ('default','lost',1,'t','s',2,3)",
        );
        let area = "/var/lib/d/coordinator-areas/c1";
        store.ensure("local:live:area", "live", area).unwrap();
        store.ensure("remote:h/o/app", "lost", "/app").unwrap();
        store.ensure("remote:h/o/app", "live", "/app").unwrap();
        // A user's own folder of that name is not a state area.
        store
            .ensure("local:live:own", "live", "/home/u/coordinator-areas/mine")
            .unwrap();

        assert_eq!(store.drop_stale_placements().unwrap(), 2);

        let (placements, rows) = kept(&store);
        assert_eq!(
            placements,
            [
                ("local:live:own".into(), "live".into()),
                ("remote:h/o/app".into(), "live".into())
            ]
        );
        assert_eq!(rows, ["local:live:own", "remote:h/o/app"]);
    }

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
            Some(micold_core::workspaces::project_registry::TrackerKind::Jira)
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
