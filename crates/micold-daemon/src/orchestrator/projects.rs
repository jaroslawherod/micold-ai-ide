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

use super::db::projects::{ProjectRow, RowChange};
use super::tokens::{TokenFailure, TokenService, MAPPED};

impl TokenService {
    /// Every registry project, in identity order, with the token it would use (FR-006).
    pub fn registry(&self) -> Result<Vec<RegistryProject>, TokenFailure> {
        let tokens = self.rows.list()?;
        let parsed: Vec<(TokenId, Option<TokenOwner>)> = tokens
            .iter()
            .filter_map(|row| {
                let id = TokenId::parse(&row.id)?;
                Some((id, TokenOwner::parse(row.owner.as_deref()).ok().flatten()))
            })
            .collect();
        let candidates: Vec<TokenCandidate<'_>> = parsed
            .iter()
            .map(|(id, owner)| TokenCandidate {
                id,
                owner: owner.as_ref(),
            })
            .collect();
        Ok(self
            .projects
            .list()?
            .into_iter()
            .filter_map(|row| to_wire(row, &candidates))
            .collect())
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
        let change = RowChange {
            repository_url: patch.repository_url.as_deref().map(|s| s.trim().to_owned()),
            default_branch: patch.default_branch.as_deref().map(|s| s.trim().to_owned()),
            git_author,
            token: token
                .as_ref()
                .map(|t| t.as_ref().map(|(id, _)| id.as_str().to_owned())),
            placements,
        };
        self.projects.update(identity.as_str(), &change)?;
        if let Some(token) = token {
            let target = token.map_or_else(String::new, |(_, name)| name);
            self.audit(actor, MAPPED, &target, identity.as_str());
        }
        self.registry()
    }
}

/// The placements of a patch, trimmed: a daemon id is one line, not blank.
fn placements(list: &[Placement]) -> Result<Vec<(String, String)>, TokenFailure> {
    list.iter()
        .map(|p| {
            let daemon = p.daemon.trim();
            if daemon.is_empty() || daemon.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err(TokenFailure::Invalid("not a daemon id"));
            }
            if p.path.chars().any(char::is_control) {
                return Err(TokenFailure::Invalid("not a path"));
            }
            Ok((daemon.to_owned(), p.path.trim().to_owned()))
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
        token_choice: choice.to_owned(),
        placements: row
            .placements
            .into_iter()
            .map(|(daemon, path)| Placement { daemon, path })
            .collect(),
    })
}
