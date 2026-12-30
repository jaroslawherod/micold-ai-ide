//! The orchestrator's project registry service (#2126 M4, FR-005, FR-023): list the registry with
//! each project's token choice, and change one project (its mapping, repository, git identity and
//! placements), adding it when its identity is new. Rows live in `projects_store`; the database is
//! the tokens', so a mapping always names a token that exists.
//!
//! Every method blocks on the store: call it from `spawn_blocking`.

use micold_core::access::scoped_credential::SecretToken;
use micold_core::platform::client_api::messages::{
    GithubTokenRow, ProjectPatch, ProjectRepositories, RegistryProject, RepositoryView,
};
use micold_core::platform::protocol::messages::SecretText;
use micold_core::sessions::prompt_template::{validate_project_prompt, MAX_PROJECT_PROMPT_CHARS};
use micold_core::trackers::github::{split_remote, GithubRepo, RepoEntryProblem};
use micold_core::trackers::github_token_store::{TokenId, TokenOwner};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::{
    choose_project_token, GitIdentity, Placement, ProjectEntry, ProjectTokenChoice, ProjectTracker,
    TokenCandidate, TrackerOrigin, TrackerProblem,
};

use micold_core::coordination::work_order::{
    build_clone_order, build_location_order, build_work_order, BuiltOrder, HandedToken,
    OrderRefusal, OrderRequest, RepositoryGrant, TaskId, WorkOrder, WorkspaceAccess,
};

use crate::platform::runtime::Services;
use crate::trackers::jira_tokens::CREDENTIAL_NAME as JIRA_TOKEN;
use crate::trackers::tokens::{mapping_changed, TokenFailure, MAPPED};
use crate::workspaces::projects_store::{ProjectRow, RowChange, RowDelete};
use crate::workspaces::service::ProjectService;

/// Audit action for a change to a project's other fields; the detail names the fields, never
/// their values (FR-016).
pub const PROJECT_UPDATED: &str = "project.updated";
/// Audit action for a deleted project; the detail names its removed credentials, never a value
/// (#2277).
pub const PROJECT_DELETED: &str = "project.deleted";
/// Audit action for a token handed to a daemon with a work order; the detail is the project's
/// identity, never the value (FR-016).
pub const HANDED: &str = "token.handed";
/// Audit action for a project's Jira token set or cleared (#2341); the detail says which, never
/// the value (FR-006).
pub const PROJECT_JIRA_TOKEN: &str = "project.jira_token";
/// The most placements one project holds.
pub const PLACEMENTS_MAX: usize = 64;
/// The longest daemon id a placement names, in characters.
pub const DAEMON_MAX: usize = 128;
/// The longest placement path, in characters.
pub const PATH_MAX: usize = 1024;
/// The longest repository URL, in characters.
pub const URL_MAX: usize = 2048;
/// The longest default branch name, in characters.
pub const BRANCH_MAX: usize = 255;

/// One tracker read-modify-write at a time (#2341): a save keeps the stored `notice_dismissed`
/// and a dismissal rewrites the tracker whole, so neither may undo the other. Not the import's
/// lock: the import calls `update_project` while it holds that one.
static TRACKER_WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn tracker_writes() -> std::sync::MutexGuard<'static, ()> {
    TRACKER_WRITES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An order with its token's value in it, and which token that was.
pub struct Handed {
    /// The order, carrying the token when one was handed.
    pub order: WorkOrder,
    /// The token's id and name, to follow it when it changes (FR-010).
    pub token: Option<(TokenId, String)>,
}

impl ProjectService {
    /// Map `project` (an identity) to token `token`, or clear its mapping for `None`.
    pub fn map(
        &self,
        actor: &str,
        project: &str,
        token: Option<&str>,
    ) -> Result<Vec<GithubTokenRow>, TokenFailure> {
        self.map_changed(actor, project, token)
            .map(|(rows, _)| rows)
    }

    /// [`Self::map`], also saying whether the project's mapping changed.
    pub fn map_changed(
        &self,
        actor: &str,
        project: &str,
        token: Option<&str>,
    ) -> Result<(Vec<GithubTokenRow>, bool), TokenFailure> {
        let project = ProjectIdentity::new(project.trim().to_owned())
            .map_err(|_| TokenFailure::UnknownProject)?;
        let name = match token {
            Some(token) => Some(self.tokens.known(token)?),
            None => None,
        };
        let change = RowChange {
            token: Some(name.as_ref().map(|(id, _)| id.as_str().to_owned())),
            ..RowChange::default()
        };
        let new_id = name.as_ref().map(|(id, _)| id.as_str());
        let moved = mapping_changed(self.rows.update(project.as_str(), &change)?, new_id)?;
        if moved {
            let target = name.map_or_else(String::new, |(_, name)| name);
            self.audit(actor, MAPPED, &target, project.as_str());
        }
        Ok((self.tokens.list()?, moved))
    }

    /// Each registry project's repositories, by identity, for the client feed (#2778, SC-014).
    pub fn project_repository_views(&self) -> Result<Vec<ProjectRepositories>, TokenFailure> {
        Ok(self
            .rows
            .list()?
            .into_iter()
            .map(|row| ProjectRepositories {
                id: row.identity.clone(),
                repositories: row.repositories.into_iter().map(repository_view).collect(),
            })
            .collect())
    }

    /// Every registry project, in identity order, with the token it would use (FR-006).
    pub fn registry(&self) -> Result<Vec<RegistryProject>, TokenFailure> {
        let parsed = self.parsed_tokens()?;
        let candidates = candidates(&parsed);
        Ok(self
            .rows
            .list()?
            .into_iter()
            .filter_map(|row| {
                let jira_token_saved = self.jira_tokens.saved(&row.identity);
                to_wire(row, &candidates, jira_token_saved)
            })
            .collect())
    }

    /// The work order for `request` on project `identity` (#2126 M5a, FR-007, FR-019): built from
    /// its registry row, or from the identity alone when the registry has none, with the token
    /// the project would use (FR-006). An ambiguous choice builds no order.
    pub fn work_order(
        &self,
        identity: &ProjectIdentity,
        request: OrderRequest,
    ) -> Result<Result<BuiltOrder, OrderRefusal>, TokenFailure> {
        let (entry, choice) = self.entry_and_choice(identity)?;
        Ok(build_work_order(&entry, &choice, request))
    }

    /// [`Self::work_order`] for a daemon that takes task tokens (#2126 M5b, FR-008, FR-011): the
    /// order carries the project's token, its value read now, and the hand-over is audited like a
    /// clone's (FR-016). A project no token serves, or a chosen token with no saved value, gets
    /// an order with none.
    ///
    /// `access` is the project the work belongs to (#2816, research R5): its token and author go
    /// with the order, and the audit entry names it.
    pub fn work_order_handed(
        &self,
        actor: &str,
        identity: &ProjectIdentity,
        access: &str,
        request: OrderRequest,
    ) -> Result<Result<Handed, OrderRefusal>, TokenFailure> {
        let (entry, choice) = self.entry_and_choice_for(identity, access)?;
        match build_work_order(&entry, &choice, request) {
            Ok(mut built) => {
                built.order.for_another_project = identity.as_str() != access;
                self.hand_over(actor, access, built).map(Ok)
            }
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    /// The order that clones `url` for project `identity` (#2126 M5b, FR-011): built like
    /// [`Self::work_order`], with the token the project's owner and mapping choose, its value
    /// read now and handed over in the order (FR-008) and the hand-over audited (FR-016). A
    /// project no token serves gets an order with none; an ambiguous choice builds none; a chosen
    /// token with no saved value hands none.
    pub fn clone_order(
        &self,
        actor: &str,
        identity: &ProjectIdentity,
        task: TaskId,
        url: &str,
    ) -> Result<Result<Handed, OrderRefusal>, TokenFailure> {
        let (entry, choice) = self.entry_and_choice(identity)?;
        match build_clone_order(&entry, &choice, task, url) {
            Ok(built) => self.hand_over(actor, identity.as_str(), built).map(Ok),
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    /// The order that holds project `identity`'s token for the sessions in its location
    /// `dir_name` (#2126 M6, FR-008): built like [`Self::clone_order`], the hand-over audited.
    /// `access` is as in [`Self::work_order_handed`].
    pub fn location_order(
        &self,
        actor: &str,
        identity: &ProjectIdentity,
        access: &str,
        task: TaskId,
        dir_name: &str,
    ) -> Result<Result<Handed, OrderRefusal>, TokenFailure> {
        let (entry, choice) = self.entry_and_choice_for(identity, access)?;
        match build_location_order(&entry, &choice, task, dir_name) {
            Ok(mut built) => {
                built.order.for_another_project = identity.as_str() != access;
                self.hand_over(actor, access, built).map(Ok)
            }
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    /// The access of a session over the repositories `labels` of project `identity` (#2816,
    /// FR-002): each repository's own token, its value read now, and the project's author. The caller
    /// audits the hand-over once it happened. A repository with no address is left out; one no token
    /// serves has none.
    pub fn workspace_access(
        &self,
        identity: &str,
        labels: &[String],
        task: TaskId,
    ) -> Result<WorkspaceAccess, TokenFailure> {
        let rows = self.rows.list()?;
        let author = rows.iter().find(|row| row.identity == identity);
        let author = author.and_then(|row| row.git_author.clone());
        let mut grants = Vec::new();
        for label in labels {
            let url = crate::coordination::pr_watch::repository_url_of(identity, label, &rows);
            let named = url.as_deref().and_then(ProjectIdentity::from_remote_url);
            let named = named.as_ref().map(|named| named.as_str());
            let Some(repository) = named.and_then(|named| named.strip_prefix("remote:")) else {
                continue;
            };
            let token = match self
                .tokens
                .resolve_for_repository(identity, url.as_deref())?
            {
                crate::trackers::tokens::ChosenToken::Token { name, value } => {
                    Some(HandedToken::new(name, value))
                }
                _ => None,
            };
            grants.push(RepositoryGrant {
                repository: repository.to_owned(),
                token,
            });
        }
        Ok(WorkspaceAccess {
            rules: None,
            task_id: task,
            git_identity: author.map(|(name, email)| GitIdentity { name, email }),
            grants,
            auto_fix: None,
        })
    }

    /// `built` with its token's value in it, and the hand-over audited naming the token and
    /// `project`, never the value (FR-016).
    fn hand_over(
        &self,
        actor: &str,
        project: &str,
        built: BuiltOrder,
    ) -> Result<Handed, TokenFailure> {
        let BuiltOrder { order, token } = built;
        let Some(id) = token else {
            return Ok(Handed { order, token: None });
        };
        let (_, name) = self.tokens.known(id.as_str())?;
        let Some(value) = self
            .tokens
            .files
            .read(&id)
            .map_err(|e| crate::trackers::tokens::io_failure(&e))?
        else {
            tracing::warn!(token = %name, "a chosen token has no saved value: none is handed over");
            return Ok(Handed { order, token: None });
        };
        self.audit(actor, HANDED, &name, project);
        Ok(Handed {
            order: order.with_token(HandedToken::new(name.clone(), value)),
            token: Some((id, name)),
        })
    }

    /// The registry entry of `identity` (or one made from the identity alone) and the token
    /// choice for it (FR-006).
    fn entry_and_choice(
        &self,
        identity: &ProjectIdentity,
    ) -> Result<(ProjectEntry, ProjectTokenChoice), TokenFailure> {
        let parsed = self.parsed_tokens()?;
        let candidates = candidates(&parsed);
        let row = self
            .rows
            .list()?
            .into_iter()
            .find(|row| row.identity == identity.as_str());
        let mut entry = ProjectEntry::new(identity.clone());
        let mut mapped = None;
        if let Some(row) = row {
            entry.repository_url = row.repository_url.filter(|s| !s.is_empty());
            entry.default_branch = row.default_branch.filter(|s| !s.is_empty());
            entry.git_identity = row
                .git_author
                .map(|(name, email)| GitIdentity { name, email });
            entry.env_allowlist = row.env_allowlist;
            entry.jira = row.jira;
            entry.tracker = row.tracker;
            entry.default_prompt = row.default_prompt;
            mapped = row.token.as_deref().and_then(TokenId::parse);
        }
        let choice =
            choose_project_token(mapped.as_ref(), entry.repo_owner.as_deref(), &candidates);
        Ok((entry, choice))
    }

    /// [`Self::entry_and_choice`] of `identity`'s repository with the author and the token project
    /// `access` uses there.
    fn entry_and_choice_for(
        &self,
        identity: &ProjectIdentity,
        access: &str,
    ) -> Result<(ProjectEntry, ProjectTokenChoice), TokenFailure> {
        let (mut entry, choice) = self.entry_and_choice(identity)?;
        if identity.as_str() == access {
            return Ok((entry, choice));
        }
        let rows = self.rows.list()?;
        let row = rows.into_iter().find(|row| row.identity == access);
        let (author, token) = row.map_or((None, None), |row| (row.git_author, row.token));
        entry.git_identity = author.map(|(name, email)| GitIdentity { name, email });
        let parsed = self.parsed_tokens()?;
        let choice = choose_project_token(
            token.as_deref().and_then(TokenId::parse).as_ref(),
            entry.repo_owner.as_deref(),
            &candidates(&parsed),
        );
        Ok((entry, choice))
    }

    /// Every stored token's id and declared owner; a row whose id does not parse is left out.
    fn parsed_tokens(&self) -> Result<Vec<(TokenId, Option<TokenOwner>)>, TokenFailure> {
        Ok(self
            .tokens
            .rows
            .list()?
            .iter()
            .filter_map(|row| {
                let id = TokenId::parse(&row.id)?;
                Some((id, TokenOwner::parse(row.owner.as_deref()).ok().flatten()))
            })
            .collect())
    }

    /// `tracker` as it is stored (#2341): checked with the patch's Jira settings, or the stored
    /// ones, against the host of the patch's repository URL, or the stored one, or the identity's
    /// forge; `origin` `user` and no notice whatever the client sent, and a dismissal once made
    /// is kept.
    pub(crate) fn checked_tracker(
        &self,
        identity: &ProjectIdentity,
        tracker: &ProjectTracker,
        patch: &ProjectPatch,
    ) -> Result<ProjectTracker, TokenFailure> {
        let row = self
            .rows
            .list()?
            .into_iter()
            .find(|r| r.identity == identity.as_str());
        let jira = patch
            .jira
            .as_ref()
            .or_else(|| row.as_ref().and_then(|r| r.jira.as_ref()));
        let url = patch
            .repository_url
            .as_deref()
            .or_else(|| row.as_ref().and_then(|r| r.repository_url.as_deref()))
            .map(str::trim)
            .filter(|url| !url.is_empty());
        let forge = ProjectEntry::new(identity.clone()).forge;
        let host = url
            .and_then(split_remote)
            .map(|(host, _, _)| host.to_owned())
            .or(forge);
        tracker
            .check(jira, host.as_deref())
            .map_err(|problem| tracker_refusal(&problem))?;
        let dismissed = row
            .and_then(|r| r.tracker)
            .is_some_and(|kept| kept.notice_dismissed);
        Ok(ProjectTracker {
            origin: TrackerOrigin::User,
            notice: None,
            notice_dismissed: dismissed || tracker.notice_dismissed,
            ..tracker.clone()
        })
    }

    /// Project `identity`'s stored tracker, if any.
    pub(crate) fn stored_tracker(
        &self,
        identity: &ProjectIdentity,
    ) -> Result<Option<ProjectTracker>, TokenFailure> {
        Ok(self
            .rows
            .list()?
            .into_iter()
            .find(|r| r.identity == identity.as_str())
            .and_then(|r| r.tracker))
    }

    /// Store project `identity`'s Jira API token, or remove it for `None` or a blank text
    /// (#2341, FR-006); whether one is saved now. The value is never logged or audited.
    pub fn set_project_jira_token(
        &self,
        actor: &str,
        identity: &str,
        token: Option<&SecretText>,
    ) -> Result<bool, TokenFailure> {
        let identity = identity.trim();
        self.registered(identity)?;
        let value = token
            .map(|t| t.expose().trim())
            .filter(|value| !value.is_empty());
        let written = match value {
            Some(value) => self.jira_tokens.set(identity, &SecretToken::new(value)),
            None => self.jira_tokens.clear(identity),
        };
        written.map_err(|e| crate::trackers::tokens::io_failure(&e))?;
        let detail = if value.is_some() { "set" } else { "cleared" };
        self.audit(actor, PROJECT_JIRA_TOKEN, identity, detail);
        Ok(self.jira_tokens.saved(identity))
    }

    /// Dismiss project `identity`'s tracker notice for good (#2341); nothing to do when none is
    /// pending.
    pub fn dismiss_tracker_notice(&self, identity: &str) -> Result<(), TokenFailure> {
        let _tracker_write = tracker_writes();
        let row = self.registered(identity.trim())?;
        let Some(tracker) = row.tracker.filter(|t| t.notice.is_some()) else {
            return Ok(());
        };
        let change = RowChange {
            tracker: Some(ProjectTracker {
                notice: None,
                notice_dismissed: true,
                ..tracker
            }),
            ..RowChange::default()
        };
        self.rows.update(&row.identity, &change)?;
        Ok(())
    }

    /// The registry row of `identity`, or `unknown_project`.
    fn registered(&self, identity: &str) -> Result<ProjectRow, TokenFailure> {
        self.rows
            .list()?
            .into_iter()
            .find(|r| r.identity == identity)
            .ok_or(TokenFailure::ProjectRefused {
                reason: "unknown_project",
                names: Vec::new(),
            })
    }
}

/// The project changes the coordinators hear of: each spans the workspaces and coordination.
impl Services {
    /// Wakes the client feed after a registry change (#2778, SC-014): its next list re-reads
    /// [`ProjectService::project_repository_views`].
    fn feed_changed(&self) {
        self.coordination
            .coordinator_runtime
            .changes()
            .notify_waiters();
    }

    /// Delete project `identity`, placed nowhere, with its token and upstream mappings and the
    /// credentials only it used (#2277, FR-003). `remove_credentials` must name exactly those, as
    /// the user confirmed them; otherwise it is refused `credentials_changed` with the names.
    pub fn delete_project(
        &self,
        actor: &str,
        identity: &str,
        remove_credentials: &[String],
    ) -> Result<Vec<RegistryProject>, TokenFailure> {
        let refused = |reason, names| TokenFailure::ProjectRefused { reason, names };
        let identity = identity.trim();
        let Some(row) = self
            .projects
            .rows
            .list()?
            .into_iter()
            .find(|r| r.identity == identity)
        else {
            return Err(refused("unknown_project", Vec::new()));
        };
        if !row.placements.is_empty() {
            return Err(refused("still_placed", Vec::new()));
        }
        let mut sole = self.upstreams.sole_use_names(identity)?;
        // #2341 (FR-015): the project's Jira token is its own credential.
        let jira_token = self.projects.jira_tokens.saved(identity);
        if jira_token {
            sole.push(JIRA_TOKEN.to_owned());
            sole.sort();
        }
        let mut confirmed = remove_credentials.to_vec();
        confirmed.sort();
        confirmed.dedup();
        if confirmed != sole {
            return Err(refused("credentials_changed", sole));
        }
        match self.projects.rows.delete(identity)? {
            RowDelete::Done => {}
            RowDelete::Unknown => return Err(refused("unknown_project", Vec::new())),
            RowDelete::StillPlaced => return Err(refused("still_placed", Vec::new())),
        }
        if jira_token {
            if let Err(error) = self.projects.jira_tokens.clear(identity) {
                tracing::warn!(project = %identity, error = %error, "a deleted project's Jira token was not removed");
            }
        }
        for name in sole.iter().filter(|name| *name != JIRA_TOKEN) {
            // The row is gone; a credential that cannot be removed now is logged by name and left
            // for the user, as an upstream removal leaves its file (#2175).
            if let Err(error) = self.upstreams.remove(actor, name) {
                tracing::warn!(upstream = %name, error = %error, "a deleted project's credential was not removed");
            }
        }
        self.audit(actor, PROJECT_DELETED, identity, &sole.join(" "));
        self.feed_changed();
        self.projects.registry()
    }

    /// Add, remove or make harness one of project `identity`'s repositories (#2778, FR-083,
    /// FR-084, FR-097), audited; the registry after it, or the typed refusal (nothing changed).
    pub fn change_repository(
        &self,
        actor: &str,
        identity: &str,
        change: RepositoryRequest,
    ) -> Result<Vec<RegistryProject>, TokenFailure> {
        use crate::workspaces::projects_store::RepositoryChange;
        let identity = identity.trim();
        let (done, action, detail) = match &change {
            RepositoryRequest::Add {
                url,
                default_branch,
            } => {
                let done = self.projects.rows.add_repository(identity, url.trim())?;
                if let (RepositoryChange::Done(after), Some(branch)) = (&done, default_branch) {
                    if let Some(added) = after.last() {
                        self.projects
                            .rows
                            .set_repository_branch(identity, &added.id, branch)?;
                    }
                }
                (done, PROJECT_REPOSITORY_ADDED, url.trim().to_owned())
            }
            RepositoryRequest::Remove { repository } => (
                self.projects.rows.remove_repository(identity, repository)?,
                PROJECT_REPOSITORY_REMOVED,
                repository.clone(),
            ),
            RepositoryRequest::Harness { repository } => (
                self.projects.rows.set_harness(identity, repository)?,
                PROJECT_HARNESS_SET,
                repository.clone(),
            ),
        };
        if let Some(reason) = done.code() {
            return Err(TokenFailure::ProjectRefused {
                reason,
                names: Vec::new(),
            });
        }
        self.audit(actor, action, identity, &detail);
        self.feed_changed();
        self.projects.registry()
    }

    /// Apply `patch` to project `identity`, adding it when it is new; a mapping change is audited
    /// `token.mapped` like [`ProjectService::map`].
    pub fn update_project(
        &self,
        actor: &str,
        identity: &str,
        patch: &ProjectPatch,
    ) -> Result<Vec<RegistryProject>, TokenFailure> {
        let identity = ProjectIdentity::new(identity.trim().to_owned())
            .map_err(|_| TokenFailure::UnknownProject)?;
        let token = match &patch.token {
            Some(Some(token)) => Some(Some(self.tokens.known(token)?)),
            Some(None) => Some(None),
            None => None,
        };
        let git_author = match &patch.git_identity {
            Some(Some(git)) => Some(Some(
                GitIdentity::new(&git.name, &git.email)
                    .map(|g| (g.name, g.email))
                    .map_err(|_| TokenFailure::Invalid("not a git author name and email"))?,
            )),
            Some(None) => Some(None),
            None => None,
        };
        let placements = match &patch.placements {
            Some(list) => Some(placements(list)?),
            None => None,
        };
        let repository_url = match patch.repository_url.as_deref() {
            Some(url) => Some(repository_url(url)?),
            None => None,
        };
        let default_branch = match patch.default_branch.as_deref() {
            Some(branch) => Some(default_branch(branch)?),
            None => None,
        };
        // #2341: checked against the connection and remote the project will have, before the Jira
        // settings' own check, so a blank part is named as the contract says.
        // A change of the connection or the remote alone is checked against the stored tracker, so
        // it cannot leave one the check would refuse.
        let touches_tracker =
            patch.tracker.is_some() || patch.jira.is_some() || patch.repository_url.is_some();
        let _tracker_write = touches_tracker.then(tracker_writes);
        let tracker = match &patch.tracker {
            Some(tracker) => Some(self.projects.checked_tracker(&identity, tracker, patch)?),
            None if touches_tracker => {
                if let Some(kept) = self.projects.stored_tracker(&identity)? {
                    self.projects.checked_tracker(&identity, &kept, patch)?;
                }
                None
            }
            None => None,
        };
        let env_allowlist = match &patch.env_allowlist {
            Some(names) => Some(
                micold_core::sessions::session_env::normalize_allowlist(names)
                    .map_err(TokenFailure::EnvName)?,
            ),
            None => None,
        };
        // #2126 M8 (FR-026): stored in the form the daemon keeps them, so the order it gets passes
        // its own check.
        let jira = match &patch.jira {
            Some(jira) => Some(
                jira.normalized()
                    .map_err(|_| TokenFailure::Invalid("not Jira settings"))?,
            ),
            None => None,
        };
        // #2277 (FR-016, FR-018): the daemon-wide default's rules plus the length; an empty text
        // clears it. Refused before anything is written.
        let default_prompt = match &patch.default_prompt {
            Some(Some(text)) if !text.is_empty() => {
                validate_project_prompt(text).map_err(TokenFailure::Prompt)?;
                Some(Some(text.clone()))
            }
            Some(_) => Some(None),
            None => None,
        };
        // #2814 (FR-012): checked against the install's defaults before anything is written.
        let kanban = match &patch.kanban {
            Some(own) => {
                own.resolve(&self.coordination.queue.kanban().limits)
                    .map_err(TokenFailure::Kanban)?;
                let text =
                    serde_json::to_string(own).map_err(|e| TokenFailure::Store(e.to_string()))?;
                Some((*own != Default::default()).then_some(text))
            }
            None => None,
        };
        let limits_changed = kanban.is_some();
        let mut fields = Vec::new();
        for (field, set) in [
            ("kanban", limits_changed),
            (
                match patch.require_approval {
                    Some(false) => "require_approval=off",
                    _ => "require_approval=on",
                },
                patch.require_approval.is_some(),
            ),
            ("default_prompt", default_prompt.is_some()),
            ("env_allowlist", env_allowlist.is_some()),
            ("jira", jira.is_some()),
            ("tracker", tracker.is_some()),
            ("repository_url", repository_url.is_some()),
            ("default_branch", default_branch.is_some()),
            ("git_identity", git_author.is_some()),
            ("placements", placements.is_some()),
        ] {
            if set {
                fields.push(field);
            }
        }
        let change = RowChange {
            repository_url,
            default_branch,
            git_author,
            token: token
                .as_ref()
                .map(|t| t.as_ref().map(|(id, _)| id.as_str().to_owned())),
            placements,
            env_allowlist,
            jira,
            tracker,
            default_prompt,
            kanban,
            require_approval: patch.require_approval,
        };
        let outcome = self.projects.rows.update(identity.as_str(), &change)?;
        if let Some(token) = token {
            let new_id = token.as_ref().map(|(id, _)| id.as_str());
            if mapping_changed(outcome, new_id)? {
                let target = token.map_or_else(String::new, |(_, name)| name);
                self.audit(actor, MAPPED, &target, identity.as_str());
            }
        }
        if limits_changed {
            // A raised limit is room: the waiting coordinators hear of it (FR-016).
            self.coordination.queue.bump_capacity()?;
        }
        if !fields.is_empty() {
            self.audit(actor, PROJECT_UPDATED, identity.as_str(), &fields.join(","));
        }
        self.feed_changed();
        self.projects.registry()
    }
}

/// A refused tracker as the client sees it (#2341, contracts/client-api.md): `invalid_input`,
/// the message naming the code and then the host or entry.
pub(crate) fn tracker_refusal(problem: &TrackerProblem) -> TokenFailure {
    let mut names = vec![problem.code()];
    match problem {
        TrackerProblem::OtherHost(detail) | TrackerProblem::BadRepository(detail) => {
            names.push(detail.clone());
        }
        TrackerProblem::MissingJiraField(_) => {}
    }
    TokenFailure::ProjectRefused {
        reason: "invalid_input",
        names,
    }
}

/// The GitHub repository of an `update_project` request's tracker as the user typed it (#2341,
/// research R7): `owner/name`, an HTTPS or SSH URL, or the `{owner, name}` object, each rewritten
/// to the object; `null` or absent is left alone. Read before the request is, so a bad entry is
/// refused `bad_repository` (or `other_host`) rather than as a malformed request.
pub(crate) fn read_repository_entry(request: &mut serde_json::Value) -> Result<(), TrackerProblem> {
    let Some(entry) = request.pointer_mut("/patch/tracker/github/repository") else {
        return Ok(());
    };
    let repo = match &*entry {
        serde_json::Value::Null => return Ok(()),
        serde_json::Value::String(text) => {
            GithubRepo::parse_entry(text).map_err(|problem| match problem {
                RepoEntryProblem::OtherHost(host) => TrackerProblem::OtherHost(host),
                RepoEntryProblem::NotARepository => TrackerProblem::BadRepository(text.clone()),
            })?
        }
        other => serde_json::from_value::<GithubRepo>(other.clone())
            .map_err(|e| TrackerProblem::BadRepository(e.to_string()))?,
    };
    *entry =
        serde_json::to_value(repo).map_err(|e| TrackerProblem::BadRepository(e.to_string()))?;
    Ok(())
}

/// A patch's repository URL, trimmed; empty clears it. Only `https://`, `ssh://`, `git://` and
/// scp-like `git@host:path` URLs, with no embedded credentials, control characters or leading
/// `-` (which git would read as an option); `ext::` and other transports are refused.
fn repository_url(url: &str) -> Result<String, TokenFailure> {
    const BAD: TokenFailure = TokenFailure::Invalid("not a repository URL");
    let url = url.trim();
    if url.is_empty() {
        return Ok(String::new());
    }
    if url.chars().count() > URL_MAX
        || url.starts_with('-')
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(BAD);
    }
    let authority = if let Some(rest) = url.strip_prefix("git@") {
        // scp-like: git@host:path, the only user allowed and never a password.
        let (host, path) = rest.split_once(':').ok_or(BAD)?;
        if host.is_empty() || path.is_empty() || host.contains(['@', '/']) {
            return Err(BAD);
        }
        return Ok(url.to_owned());
    } else if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("git://"))
    {
        rest
    } else if let Some(rest) = url.strip_prefix("ssh://") {
        rest.strip_prefix("git@").unwrap_or(rest)
    } else {
        return Err(BAD);
    };
    let host = authority.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains('@') {
        return Err(BAD);
    }
    Ok(url.to_owned())
}

/// A patch's default branch, trimmed; empty clears it. No leading `-`, whitespace or control
/// character.
fn default_branch(branch: &str) -> Result<String, TokenFailure> {
    let branch = branch.trim();
    if branch.chars().count() > BRANCH_MAX
        || branch.starts_with('-')
        || branch.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(TokenFailure::Invalid("not a branch name"));
    }
    Ok(branch.to_owned())
}

/// The placements of a patch, trimmed: at most [`PLACEMENTS_MAX`]; a daemon id is one line, not
/// blank, at most [`DAEMON_MAX`]; a path at most [`PATH_MAX`], empty meaning the daemon's own
/// checkout location.
fn placements(list: &[Placement]) -> Result<Vec<(String, String)>, TokenFailure> {
    if list.len() > PLACEMENTS_MAX {
        return Err(TokenFailure::Invalid("too many placements"));
    }
    list.iter()
        .map(|p| {
            let daemon = p.daemon.trim();
            if daemon.is_empty()
                || daemon.chars().count() > DAEMON_MAX
                || daemon.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Err(TokenFailure::Invalid("not a daemon id"));
            }
            if p.path.chars().count() > PATH_MAX || p.path.chars().any(char::is_control) {
                return Err(TokenFailure::Invalid("not a path"));
            }
            Ok((daemon.to_owned(), p.path.trim().to_owned()))
        })
        .collect()
}

/// The choice's view of `parsed`.
fn candidates(parsed: &[(TokenId, Option<TokenOwner>)]) -> Vec<TokenCandidate<'_>> {
    parsed
        .iter()
        .map(|(id, owner)| TokenCandidate {
            id,
            owner: owner.as_ref(),
        })
        .collect()
}

/// One change [`Services::change_repository`] makes (#2778).
#[derive(Debug, Clone)]
pub enum RepositoryRequest {
    /// `add_project_repository`.
    Add {
        /// The URL.
        url: String,
        /// Its default branch.
        default_branch: Option<String>,
    },
    /// `remove_project_repository`.
    Remove {
        /// The repository id.
        repository: String,
    },
    /// `set_project_harness`.
    Harness {
        /// The repository id.
        repository: String,
    },
}

/// Audit actions of a project's repositories (#2778).
const PROJECT_REPOSITORY_ADDED: &str = "project.repository_added";
const PROJECT_REPOSITORY_REMOVED: &str = "project.repository_removed";
const PROJECT_HARNESS_SET: &str = "project.harness_set";

/// A stored repository as the client sees it (#2778, FR-080).
fn repository_view(r: micold_core::workspaces::repository::Repository) -> RepositoryView {
    RepositoryView {
        id: r.id,
        label: r.label,
        url: r.url,
        default_branch: r.default_branch,
        harness: r.harness,
    }
}

/// A row as the client sees it; a row whose identity no longer parses is left out.
fn to_wire(
    row: ProjectRow,
    tokens: &[TokenCandidate<'_>],
    jira_token_saved: bool,
) -> Option<RegistryProject> {
    let entry = ProjectEntry::new(ProjectIdentity::new(row.identity.clone()).ok()?);
    let mapped = row.token.as_deref().and_then(TokenId::parse);
    let choice = match choose_project_token(mapped.as_ref(), entry.repo_owner.as_deref(), tokens) {
        ProjectTokenChoice::Mapped(_) => "mapped",
        ProjectTokenChoice::ByOwner(_) => "by_owner",
        ProjectTokenChoice::Ambiguous(_) => "ambiguous",
        ProjectTokenChoice::None => "none",
    };
    Some(RegistryProject {
        identity: row.identity,
        name: if row.name.is_empty() {
            entry.name
        } else {
            row.name
        },
        repository_url: row.repository_url.filter(|s| !s.is_empty()),
        default_branch: row.default_branch.filter(|s| !s.is_empty()),
        git_identity: row
            .git_author
            .map(|(name, email)| GitIdentity { name, email }),
        token: row.token,
        env_allowlist: row.env_allowlist,
        jira: row.jira,
        default_prompt: row.default_prompt,
        default_prompt_max: MAX_PROJECT_PROMPT_CHARS as u32,
        tracker: row.tracker,
        jira_token_saved,
        tracker_lagging: Vec::new(),
        token_choice: choice.to_owned(),
        placements: row
            .placements
            .into_iter()
            .map(|(daemon, path)| Placement { daemon, path })
            .collect(),
        repositories: row.repositories.into_iter().map(repository_view).collect(),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use micold_core::access::audit::AuditStore;
    use micold_core::fleet::record::TenantId;

    use super::*;
    use crate::access::audit_log::AuditLog;
    use crate::access::audit_store::SqlAuditStore;
    use crate::platform::runtime::Clock;
    use crate::platform::store::StoreHandle;
    use crate::trackers::tokens::TokenService;

    struct Wall;

    impl Clock for Wall {
        fn now(&self) -> std::time::Instant {
            std::time::Instant::now()
        }

        fn wall_secs(&self) -> u64 {
            1_700_000_000
        }
    }

    /// The registry and the tokens it reads, with no coordination opened.
    fn projects_over_tokens(
        db: &Arc<StoreHandle>,
        data_dir: &std::path::Path,
    ) -> (Arc<TokenService>, ProjectService) {
        let tokens =
            Arc::new(TokenService::open(Arc::clone(db), data_dir, Arc::new(Wall)).unwrap());
        let log = Arc::new(AuditLog::open(Arc::clone(db), Arc::new(Wall)));
        let projects = ProjectService::open(Arc::clone(db), data_dir, Arc::clone(&tokens), log);
        (tokens, projects)
    }

    #[test]
    fn a_mapping_is_audited_only_when_it_changes_and_other_fields_by_name() {
        use micold_core::platform::client_api::messages::ProjectPatch;
        let tmp = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        // The change spans domains (the coordinators hear of it), so it is written on `Services`.
        let service = Services::open(Arc::clone(&db), tmp.path(), Arc::new(Wall)).unwrap();
        let project = "remote:github.com/a/b";
        let clear = ProjectPatch {
            token: Some(None),
            ..ProjectPatch::default()
        };
        service.update_project("t", project, &clear).unwrap();
        let url = ProjectPatch {
            repository_url: Some("https://github.com/a/b.git".into()),
            ..ProjectPatch::default()
        };
        service.update_project("t", project, &url).unwrap();
        let trail = SqlAuditStore::new(db, TenantId::default())
            .recent(10, None)
            .unwrap();
        assert!(!trail.iter().any(|e| e.action == MAPPED), "{trail:?}");
        let updated: Vec<_> = trail
            .iter()
            .filter(|e| e.action == PROJECT_UPDATED)
            .collect();
        assert_eq!(updated.len(), 1, "{trail:?}");
        assert_eq!(updated[0].target, project);
        assert_eq!(updated[0].detail, "repository_url");
    }

    /// #2126 M5b (T043, FR-008, FR-011, FR-016): a clone order carries the token the URL's owner
    /// chooses, its hand-over is audited by token and project without the value, a project no
    /// token serves gets none, and two tokens for one owner build no order.
    #[test]
    fn a_clone_order_hands_over_the_owners_token_and_is_audited_without_the_value() {
        use micold_core::coordination::work_order::{TaskId, WorkOrderKind};
        let tmp = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        let (tokens, projects) = projects_over_tokens(&db, tmp.path());
        let url = "https://github.com/max-speed/max-speed.git";
        let identity = ProjectIdentity::new("remote:github.com/max-speed/max-speed").unwrap();
        let none = projects
            .clone_order("t", &identity, TaskId::new("t0"), url)
            .unwrap()
            .unwrap();
        assert!(
            none.order.token.is_none() && none.token.is_none(),
            "no token serves it"
        );

        tokens
            .add(
                "t",
                "org",
                &SecretText::new("github_pat_ORGVALUE"),
                Some("max-speed"),
            )
            .unwrap();
        let handed = projects
            .clone_order("t", &identity, TaskId::new("t1"), url)
            .unwrap()
            .unwrap();
        assert_eq!(handed.order.kind, WorkOrderKind::Clone);
        let token = handed.order.token.as_ref().expect("the owner's token");
        assert_eq!(
            (token.name.as_str(), token.value.expose()),
            ("org", "github_pat_ORGVALUE")
        );
        assert_eq!(
            token.lease_secs,
            micold_core::coordination::work_order::LEASE_SECS
        );
        assert_eq!(
            handed.token.as_ref().map(|(_, name)| name.as_str()),
            Some("org")
        );

        let trail = SqlAuditStore::new(Arc::clone(&db), TenantId::default())
            .recent(10, None)
            .unwrap();
        let rows: Vec<_> = trail.iter().filter(|e| e.action == HANDED).collect();
        assert_eq!(rows.len(), 1, "{trail:?}");
        assert_eq!(
            (rows[0].target.as_str(), rows[0].detail.as_str()),
            ("org", identity.as_str())
        );
        assert!(
            !format!("{trail:?}").contains("ORGVALUE"),
            "the audit trail holds no value"
        );

        tokens
            .add(
                "t",
                "org2",
                &SecretText::new("github_pat_OTHER"),
                Some("max-speed"),
            )
            .unwrap();
        let refused = projects
            .clone_order("t", &identity, TaskId::new("t2"), url)
            .unwrap();
        assert_eq!(
            refused.err().map(|r| r.code()),
            Some("github_token_ambiguous")
        );
    }
}
