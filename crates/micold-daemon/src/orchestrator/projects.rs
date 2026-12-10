//! The orchestrator's project registry service (#2126 M4, FR-005, FR-023): list the registry with
//! each project's token choice, and change one project (its mapping, repository, git identity and
//! placements), adding it when its identity is new. Rows live in `db::projects`; the service
//! shares the token store's handle so a mapping always names a token that exists.
//!
//! Every method blocks on the store: call it from `spawn_blocking`.

use micold_core::client_api::messages::{ProjectPatch, RegistryProject};
use micold_core::github_token_store::{TokenId, TokenOwner};
use micold_core::project_identity::ProjectIdentity;
use micold_core::project_registry::{
    choose_project_token, GitIdentity, Placement, ProjectEntry, ProjectTokenChoice, TokenCandidate,
};
use micold_core::prompt_template::{validate_project_prompt, MAX_PROJECT_PROMPT_CHARS};

use micold_core::work_order::{
    build_clone_order, build_location_order, build_work_order, BuiltOrder, HandedToken,
    OrderRefusal, OrderRequest, TaskId, WorkOrder,
};

use super::db::projects::{ProjectRow, RowChange, RowDelete};
use super::jira_tokens::CREDENTIAL_NAME as JIRA_TOKEN;
use super::tokens::{mapping_changed, TokenFailure, TokenService, MAPPED};

/// Audit action for a change to a project's other fields; the detail names the fields, never
/// their values (FR-016).
pub const PROJECT_UPDATED: &str = "project.updated";
/// Audit action for a deleted project; the detail names its removed credentials, never a value
/// (#2277).
pub const PROJECT_DELETED: &str = "project.deleted";
/// Audit action for a token handed to a daemon with a work order; the detail is the project's
/// identity, never the value (FR-016).
pub const HANDED: &str = "token.handed";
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

/// An order with its token's value in it, and which token that was.
pub struct Handed {
    /// The order, carrying the token when one was handed.
    pub order: WorkOrder,
    /// The token's id and name, to follow it when it changes (FR-010).
    pub token: Option<(TokenId, String)>,
}

impl TokenService {
    /// Every registry project, in identity order, with the token it would use (FR-006).
    pub fn registry(&self) -> Result<Vec<RegistryProject>, TokenFailure> {
        let parsed = self.parsed_tokens()?;
        let candidates = candidates(&parsed);
        Ok(self
            .projects
            .list()?
            .into_iter()
            .filter_map(|row| to_wire(row, &candidates))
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
    pub fn work_order_handed(
        &self,
        actor: &str,
        identity: &ProjectIdentity,
        request: OrderRequest,
    ) -> Result<Result<Handed, OrderRefusal>, TokenFailure> {
        let (entry, choice) = self.entry_and_choice(identity)?;
        match build_work_order(&entry, &choice, request) {
            Ok(built) => self.hand_over(actor, built).map(Ok),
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
            Ok(built) => self.hand_over(actor, built).map(Ok),
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    /// The order that holds project `identity`'s token for the sessions in its location
    /// `dir_name` (#2126 M6, FR-008): built like [`Self::clone_order`], the hand-over audited.
    pub fn location_order(
        &self,
        actor: &str,
        identity: &ProjectIdentity,
        task: TaskId,
        dir_name: &str,
    ) -> Result<Result<Handed, OrderRefusal>, TokenFailure> {
        let (entry, choice) = self.entry_and_choice(identity)?;
        match build_location_order(&entry, &choice, task, dir_name) {
            Ok(built) => self.hand_over(actor, built).map(Ok),
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    /// `built` with its token's value in it, and the hand-over audited naming the token and the
    /// project, never the value (FR-016).
    fn hand_over(&self, actor: &str, built: BuiltOrder) -> Result<Handed, TokenFailure> {
        let BuiltOrder { order, token } = built;
        let Some(id) = token else {
            return Ok(Handed { order, token: None });
        };
        let (_, name) = self.known(id.as_str())?;
        let Some(value) = self
            .files
            .read(&id)
            .map_err(|e| super::tokens::io_failure(&e))?
        else {
            tracing::warn!(token = %name, "a chosen token has no saved value: none is handed over");
            return Ok(Handed { order, token: None });
        };
        self.audit(actor, HANDED, &name, &order.project_identity);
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
            .projects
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
            entry.default_prompt = row.default_prompt;
            mapped = row.token.as_deref().and_then(TokenId::parse);
        }
        let choice =
            choose_project_token(mapped.as_ref(), entry.repo_owner.as_deref(), &candidates);
        Ok((entry, choice))
    }

    /// Every stored token's id and declared owner; a row whose id does not parse is left out.
    fn parsed_tokens(&self) -> Result<Vec<(TokenId, Option<TokenOwner>)>, TokenFailure> {
        Ok(self
            .rows
            .list()?
            .iter()
            .filter_map(|row| {
                let id = TokenId::parse(&row.id)?;
                Some((id, TokenOwner::parse(row.owner.as_deref()).ok().flatten()))
            })
            .collect())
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
        let jira_token = self.jira_tokens.saved(identity);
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
        match self.projects.delete(identity)? {
            RowDelete::Done => {}
            RowDelete::Unknown => return Err(refused("unknown_project", Vec::new())),
            RowDelete::StillPlaced => return Err(refused("still_placed", Vec::new())),
        }
        if jira_token {
            if let Err(error) = self.jira_tokens.clear(identity) {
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
        self.registry()
    }

    /// Apply `patch` to project `identity`, adding it when it is new; a mapping change is audited
    /// `token.mapped` like [`TokenService::map`].
    pub fn update_project(
        &self,
        actor: &str,
        identity: &str,
        patch: &ProjectPatch,
    ) -> Result<Vec<RegistryProject>, TokenFailure> {
        let identity = ProjectIdentity::new(identity.trim().to_owned())
            .map_err(|_| TokenFailure::UnknownProject)?;
        let token = match &patch.token {
            Some(Some(token)) => Some(Some(self.known(token)?)),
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
        let env_allowlist = match &patch.env_allowlist {
            Some(names) => Some(
                micold_core::session_env::normalize_allowlist(names)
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
        let mut fields = Vec::new();
        for (field, set) in [
            ("default_prompt", default_prompt.is_some()),
            ("env_allowlist", env_allowlist.is_some()),
            ("jira", jira.is_some()),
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
            tracker: None,
            default_prompt,
        };
        let outcome = self.projects.update(identity.as_str(), &change)?;
        if let Some(token) = token {
            let new_id = token.as_ref().map(|(id, _)| id.as_str());
            if mapping_changed(outcome, new_id)? {
                let target = token.map_or_else(String::new, |(_, name)| name);
                self.audit(actor, MAPPED, &target, identity.as_str());
            }
        }
        if !fields.is_empty() {
            self.audit(actor, PROJECT_UPDATED, identity.as_str(), &fields.join(","));
        }
        self.registry()
    }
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

/// A row as the client sees it; a row whose identity no longer parses is left out.
fn to_wire(row: ProjectRow, tokens: &[TokenCandidate<'_>]) -> Option<RegistryProject> {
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
        token_choice: choice.to_owned(),
        placements: row
            .placements
            .into_iter()
            .map(|(daemon, path)| Placement { daemon, path })
            .collect(),
    })
}
