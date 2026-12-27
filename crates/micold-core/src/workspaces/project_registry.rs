//! The orchestrator's project registry (#2126, FR-005, FR-006, FR-023): a project's entry (identity,
//! repository, git identity, token mapping, placements), which token it uses and which daemon runs
//! its work. Pure rules only; the SQL rows and the service live in the daemon crate.
//!
//! `ProjectTokenChoice`, not `TokenChoice`, which is `scoped_credential::token_choice`'s.

use crate::trackers::github::GithubRepo;
use crate::trackers::github_token_store::{TokenId, TokenOwner};
use crate::workspaces::project_identity::ProjectIdentity;

/// The token a project would use (FR-006). Only [`Mapped`](Self::Mapped) and
/// [`ByOwner`](Self::ByOwner) name a token that may be handed over; `Ambiguous` and `None` cannot
/// become a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectTokenChoice {
    /// The project's explicit mapping, to a token that exists.
    Mapped(TokenId),
    /// The one token whose declared owner is the repository's owner.
    ByOwner(TokenId),
    /// Two or more tokens declare the repository's owner and there is no mapping: none is chosen,
    /// and the client shows these.
    Ambiguous(Vec<TokenId>),
    /// No mapping and no owner match.
    None,
}

/// A stored token as the choice sees it.
#[derive(Debug, Clone, Copy)]
pub struct TokenCandidate<'a> {
    /// Its id.
    pub id: &'a TokenId,
    /// Its declared owner, if any.
    pub owner: Option<&'a TokenOwner>,
}

/// The token for a project mapped to `mapped` (if any) whose repository is owned by `repo_owner`
/// (if known), among `tokens`: the mapping when its token exists; else the one token whose owner
/// equals `repo_owner` ignoring ASCII case; else `Ambiguous` for two or more such tokens, or
/// `None`. There is no default token.
pub fn choose_project_token(
    mapped: Option<&TokenId>,
    repo_owner: Option<&str>,
    tokens: &[TokenCandidate<'_>],
) -> ProjectTokenChoice {
    if let Some(id) = mapped.filter(|id| tokens.iter().any(|t| t.id == *id)) {
        return ProjectTokenChoice::Mapped(id.clone());
    }
    let Some(repo_owner) = repo_owner else {
        return ProjectTokenChoice::None;
    };
    let mut owners: Vec<TokenId> = tokens
        .iter()
        .filter(|t| t.owner.is_some_and(|o| o.matches(repo_owner)))
        .map(|t| t.id.clone())
        .collect();
    match owners.len() {
        0 => ProjectTokenChoice::None,
        1 => ProjectTokenChoice::ByOwner(owners.remove(0)),
        _ => {
            owners.sort();
            ProjectTokenChoice::Ambiguous(owners)
        }
    }
}

/// A project's git author (FR-023): trimmed, one line each; the email has an `@` and no space.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct GitIdentity {
    /// The author name.
    pub name: String,
    /// The author email.
    pub email: String,
}

/// Why a [`GitIdentity`] is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitIdentityError {
    /// The name is blank or holds a control character.
    Name,
    /// The email is not one token with an `@` inside.
    Email,
}

impl GitIdentity {
    /// The identity `name` <`email`>, trimmed, or why it is refused.
    pub fn new(name: &str, email: &str) -> Result<Self, GitIdentityError> {
        let (name, email) = (name.trim(), email.trim());
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err(GitIdentityError::Name);
        }
        let at = email.find('@');
        if !at.is_some_and(|i| i > 0 && i + 1 < email.len())
            || email.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(GitIdentityError::Email);
        }
        Ok(Self {
            name: name.to_owned(),
            email: email.to_owned(),
        })
    }
}

/// A daemon that may run a project's work, and the project's path there (data-model.md).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
pub struct Placement {
    /// The daemon's id.
    pub daemon: String,
    /// The project's path on that daemon (empty: the daemon chooses).
    pub path: String,
}

/// A project's Jira connection as the registry and the wire carry it (#2126 M8): the three parts of
/// a [`JiraConnection`](crate::trackers::jira::JiraConnection), never a token.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct JiraLink {
    /// The Jira site, `https://<name>.atlassian.net`.
    pub site: String,
    /// The Jira project whose issues are listed.
    pub project_key: String,
    /// The account the Jira token belongs to.
    pub email: String,
}

/// A project's Jira settings (#2126 M8, FR-023, FR-026): what the daemon keeps per project in its
/// `settings.json` today, its connection and its issue-link base URL. Absent parts are unset; the
/// empty value unsets both.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct ProjectJira {
    /// The connection, when the project is connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<JiraLink>,
    /// The base URL its issue links are built on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

/// The parsed parts of a [`ProjectJira`].
pub type CheckedJira = (
    Option<crate::trackers::jira::JiraConnection>,
    Option<crate::trackers::jira::JiraBaseUrl>,
);

impl ProjectJira {
    /// The settings of a daemon's project, from its stored connection and base URL; `None` when it
    /// has neither.
    pub fn from_daemon(
        connection: Option<&crate::trackers::jira::JiraConnection>,
        base_url: Option<&crate::trackers::jira::JiraBaseUrl>,
    ) -> Option<Self> {
        let jira = Self {
            connection: connection.map(|c| JiraLink {
                site: c.site.as_str().to_owned(),
                project_key: c.project_key.as_str().to_owned(),
                email: c.email.as_str().to_owned(),
            }),
            base_url: base_url.map(|u| u.as_str().to_owned()),
        };
        (jira != Self::default()).then_some(jira)
    }

    /// The parts parsed by the rules the daemon stores them by, or the first refused part's reason.
    pub fn check(&self) -> Result<CheckedJira, &'static str> {
        let connection = match &self.connection {
            Some(link) => Some(
                crate::trackers::jira::JiraConnection::parse(
                    &link.site,
                    &link.project_key,
                    &link.email,
                )
                .map_err(|problems| problems.first().map_or("", |p| p.reason))?,
            ),
            None => None,
        };
        let base_url = match &self.base_url {
            Some(url) => {
                Some(crate::trackers::jira::JiraBaseUrl::parse(url).map_err(|p| p.reason)?)
            }
            None => None,
        };
        Ok((connection, base_url))
    }

    /// These settings with every part in the form [`Self::check`] stores it (trimmed, the site's
    /// origin), or the first refused part's reason.
    pub fn normalized(&self) -> Result<Self, &'static str> {
        let (connection, base_url) = self.check()?;
        Ok(Self::from_daemon(connection.as_ref(), base_url.as_ref()).unwrap_or_default())
    }
}

/// Which issue tracker a project uses: exactly one (FR-001), so a two-tracker state cannot be built.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum TrackerKind {
    /// The project's GitHub repository (or the override in [`GithubIssuesLink`]).
    GithubIssues,
    /// The project's Jira connection.
    Jira,
    /// No tracker.
    None,
}

/// Who decided a project's tracker (data-model.md).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum TrackerOrigin {
    /// A project created outside the migration; the first migration report replaces it whole.
    Default,
    /// Decided by the migration (FR-012).
    Migrated,
    /// Saved through the API; the migration never changes it again.
    User,
}

/// A one-time notice about the tracker.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum TrackerNotice {
    /// The migration chose Jira over GitHub issues (FR-012).
    GithubIssuesTurnedOff,
}

/// The GitHub issues side of a tracker setting; kept when another tracker is chosen (FR-015).
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub struct GithubIssuesLink {
    /// The repository to read issues from; `None` = the project remote's repository (FR-003).
    #[serde(default)]
    pub repository: Option<GithubRepo>,
}

/// A required Jira connection part, named by its wire code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JiraField {
    /// The Jira site.
    Site,
    /// The Jira project key.
    ProjectKey,
    /// The account email.
    Email,
}

impl JiraField {
    /// The wire name of the field.
    pub fn name(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::ProjectKey => "projectKey",
            Self::Email => "email",
        }
    }
}

/// Why a [`ProjectTracker`] is refused by [`ProjectTracker::check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerProblem {
    /// Jira is chosen and this part of its connection is blank or absent.
    MissingJiraField(JiraField),
    /// The GitHub repository is on a host other than the project remote's (the host named).
    OtherHost(String),
    /// The repository text could not be read (the reason).
    BadRepository(String),
}

impl TrackerProblem {
    /// The refusal code the orchestrator reports.
    pub fn code(&self) -> String {
        match self {
            Self::MissingJiraField(field) => format!("missing_jira_field:{}", field.name()),
            Self::OtherHost(_) => "other_host".to_owned(),
            Self::BadRepository(_) => "bad_repository".to_owned(),
        }
    }
}

/// A project's issue tracker setting (#2341): one tracker, plus what each side keeps.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTracker {
    /// The chosen tracker.
    pub kind: TrackerKind,
    /// The GitHub issues side.
    pub github: GithubIssuesLink,
    /// Who decided `kind`.
    pub origin: TrackerOrigin,
    /// A pending one-time notice.
    #[serde(default)]
    pub notice: Option<TrackerNotice>,
    /// Set once the notice was dismissed; the migration then never sets it again.
    #[serde(default)]
    pub notice_dismissed: bool,
}

impl ProjectTracker {
    /// Refuses a setting the project cannot serve: Jira without a full connection (blank text is
    /// "not entered"; the first missing of site, project key, email is named), or a GitHub
    /// repository on another host than `remote_host` (compared ignoring case).
    pub fn check(
        &self,
        jira: Option<&ProjectJira>,
        remote_host: Option<&str>,
    ) -> Result<(), TrackerProblem> {
        if self.kind == TrackerKind::Jira {
            let link = jira.and_then(|j| j.connection.as_ref());
            let part = |pick: fn(&JiraLink) -> &str| link.map_or("", |l| pick(l).trim());
            let parts = [
                (JiraField::Site, part(|l| &l.site)),
                (JiraField::ProjectKey, part(|l| &l.project_key)),
                (JiraField::Email, part(|l| &l.email)),
            ];
            if let Some((field, _)) = parts.into_iter().find(|(_, text)| text.is_empty()) {
                return Err(TrackerProblem::MissingJiraField(field));
            }
        }
        if let (Some(_), Some(host)) = (&self.github.repository, remote_host) {
            // A `GithubRepo` is always on github.com (its constructors accept no other host).
            if !host.trim().eq_ignore_ascii_case("github.com") {
                return Err(TrackerProblem::OtherHost("github.com".to_owned()));
            }
        }
        Ok(())
    }
}

/// One project in the orchestrator's registry (FR-023), keyed by its identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectEntry {
    /// Its identity, the registry's key.
    pub identity: ProjectIdentity,
    /// Its display name.
    pub name: String,
    /// The forge host of a `remote:` identity.
    pub forge: Option<String>,
    /// The repository owner of a `remote:` identity.
    pub repo_owner: Option<String>,
    /// The repository name of a `remote:` identity.
    pub repo_name: Option<String>,
    /// The repository URL to clone.
    pub repository_url: Option<String>,
    /// The default branch.
    pub default_branch: Option<String>,
    /// The git author for its commits.
    pub git_identity: Option<GitIdentity>,
    /// Its explicit token mapping (FR-005).
    pub token: Option<TokenId>,
    /// The names of the daemon variables its sessions and setup scripts also get (#2175).
    pub env_allowlist: Vec<String>,
    /// Its Jira settings, once the registry holds them (#2126 M8): `None` until migration step 2
    /// or an edit set them, so an order then leaves the daemon's own as they are.
    pub jira: Option<ProjectJira>,
    /// Its issue tracker (#2341): `None` until one is set.
    pub tracker: Option<ProjectTracker>,
    /// Its default prompt (#2277): the text a new session there starts from, in place of the
    /// daemon-wide one; `None` when none is set.
    pub default_prompt: Option<String>,
    /// The daemons that may run it, in daemon order.
    pub placements: Vec<Placement>,
}

impl ProjectEntry {
    /// A fresh entry for `identity`: forge, owner and repository derived from a `remote:` identity,
    /// named after the repository (or the last path part of the identity's value); nothing else set.
    pub fn new(identity: ProjectIdentity) -> Self {
        let text = identity.as_str();
        let (forge, repo_owner, repo_name) = match text.strip_prefix("remote:") {
            Some(rest) => {
                let parts: Vec<&str> = rest.split('/').collect();
                match parts.as_slice() {
                    [forge, owner @ .., repo] if !owner.is_empty() => (
                        Some((*forge).to_owned()),
                        Some(owner.join("/")),
                        Some((*repo).to_owned()),
                    ),
                    _ => (None, None, None),
                }
            }
            None => (None, None, None),
        };
        let value = text.split_once(':').map_or(text, |(_, v)| v);
        let name = repo_name.clone().unwrap_or_else(|| {
            value
                .trim_end_matches('/')
                .rsplit(['/', ':'])
                .find(|p| !p.is_empty())
                .unwrap_or(value)
                .to_owned()
        });
        Self {
            identity,
            name,
            forge,
            repo_owner,
            repo_name,
            repository_url: None,
            default_branch: None,
            git_identity: None,
            token: None,
            env_allowlist: Vec::new(),
            jira: None,
            tracker: None,
            default_prompt: None,
            placements: Vec::new(),
        }
    }

    /// The registry key: the identity's text.
    pub fn key(&self) -> &str {
        self.identity.as_str()
    }
}

/// A daemon as [`pick_daemon`] sees it.
#[derive(Debug, Clone, Copy)]
pub struct DaemonLoad<'a> {
    /// Its id.
    pub id: &'a str,
    /// It is linked now.
    pub online: bool,
    /// Its running sessions.
    pub sessions: usize,
}

/// No placement of the project is online: refused `no_daemon_online`, naming the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoDaemonOnline {
    /// The project's name.
    pub project: String,
}

impl NoDaemonOnline {
    /// The wire error code.
    pub fn code(&self) -> &'static str {
        "no_daemon_online"
    }
}

/// The daemon to run work for `entry` (plan D9): `requested` when it is an online placement; else
/// the online placement with the fewest running sessions, ties by daemon id.
pub fn pick_daemon(
    entry: &ProjectEntry,
    requested: Option<&str>,
    daemons: &[DaemonLoad<'_>],
) -> Result<String, NoDaemonOnline> {
    let online = |id: &str| daemons.iter().find(|d| d.id == id && d.online);
    let placed = |id: &str| entry.placements.iter().any(|p| p.daemon == id);
    if let Some(id) = requested.filter(|id| placed(id) && online(id).is_some()) {
        return Ok(id.to_owned());
    }
    entry
        .placements
        .iter()
        .filter_map(|p| online(&p.daemon))
        .min_by(|a, b| a.sessions.cmp(&b.sessions).then_with(|| a.id.cmp(b.id)))
        .map(|d| d.id.to_owned())
        .ok_or_else(|| NoDaemonOnline {
            project: entry.name.clone(),
        })
}

#[cfg(test)]
mod registry_tests {
    use super::*;

    fn acme_jira() -> ProjectJira {
        ProjectJira {
            connection: Some(JiraLink {
                site: " https://acme.atlassian.net/ ".to_owned(),
                project_key: "APP".to_owned(),
                email: "dev@acme.test".to_owned(),
            }),
            base_url: Some("https://jira.acme.test/".to_owned()),
        }
    }

    /// #2126 M8 (FR-026): Jira settings are checked by the daemon's own rules and kept in its form.
    #[test]
    fn jira_settings_are_checked_and_normalized_by_the_daemons_rules() {
        let normalized = acme_jira().normalized().expect("valid");
        let link = normalized.connection.as_ref().expect("connection");
        assert_eq!(link.site, "https://acme.atlassian.net");
        assert_eq!(link.project_key, "APP");
        assert_eq!(normalized.normalized(), Ok(normalized.clone()), "stable");
        let mut bad_site = acme_jira();
        bad_site.connection.as_mut().unwrap().site = "http://acme.atlassian.net".to_owned();
        assert!(bad_site.check().is_err());
        let mut bad_url = acme_jira();
        bad_url.base_url = Some("ftp://jira.acme.test".to_owned());
        assert!(bad_url.check().is_err());
        assert_eq!(
            ProjectJira::default().normalized(),
            Ok(ProjectJira::default())
        );
    }

    /// #2126 M8: a daemon's project with neither part has no Jira settings to carry.
    #[test]
    fn a_daemon_project_without_jira_has_no_settings() {
        assert_eq!(ProjectJira::from_daemon(None, None), None);
        let (connection, base_url) = acme_jira().check().unwrap();
        let carried = ProjectJira::from_daemon(connection.as_ref(), base_url.as_ref()).unwrap();
        assert_eq!(carried.check().unwrap(), (connection, base_url));
    }

    #[test]
    fn a_remote_identity_derives_forge_owner_repository_and_name() {
        let entry =
            ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme-org/app").unwrap());
        assert_eq!(entry.forge.as_deref(), Some("github.com"));
        assert_eq!(entry.repo_owner.as_deref(), Some("acme-org"));
        assert_eq!(entry.repo_name.as_deref(), Some("app"));
        assert_eq!(entry.name, "app");
        assert_eq!(entry.key(), "remote:github.com/acme-org/app");
        assert!(
            entry.placements.is_empty() && entry.token.is_none() && entry.git_identity.is_none()
        );
    }

    #[test]
    fn a_local_or_override_identity_has_no_forge_and_is_named_by_its_value() {
        let local = ProjectEntry::new(ProjectIdentity::new("local:d1:/srv/proj").unwrap());
        assert_eq!(
            (local.forge, local.repo_owner, local.repo_name),
            (None, None, None)
        );
        assert_eq!(local.name, "proj");
        let over = ProjectEntry::new(ProjectIdentity::new("override:team-x").unwrap());
        assert_eq!(over.name, "team-x");
        assert_eq!(over.repo_owner, None);
    }

    #[test]
    fn a_git_identity_needs_a_name_and_an_email() {
        let ok = GitIdentity::new(" Ada ", "ada@example.org").unwrap();
        assert_eq!(
            (ok.name.as_str(), ok.email.as_str()),
            ("Ada", "ada@example.org")
        );
        assert_eq!(GitIdentity::new("", "a@b"), Err(GitIdentityError::Name));
        assert_eq!(GitIdentity::new("A\nB", "a@b"), Err(GitIdentityError::Name));
        assert_eq!(
            GitIdentity::new("Ada", "nobody"),
            Err(GitIdentityError::Email)
        );
        assert_eq!(
            GitIdentity::new("Ada", "a b@c"),
            Err(GitIdentityError::Email)
        );
    }

    fn placed(daemons: &[&str]) -> ProjectEntry {
        let mut entry =
            ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
        entry.placements = daemons
            .iter()
            .map(|d| Placement {
                daemon: (*d).to_owned(),
                path: format!("/srv/{d}"),
            })
            .collect();
        entry
    }

    fn load(id: &str, online: bool, sessions: usize) -> DaemonLoad<'_> {
        DaemonLoad {
            id,
            online,
            sessions,
        }
    }

    #[test]
    fn an_explicit_daemon_that_is_a_placement_wins() {
        let entry = placed(&["d1", "d2"]);
        let daemons = [load("d1", true, 0), load("d2", true, 9)];
        assert_eq!(
            pick_daemon(&entry, Some("d2"), &daemons),
            Ok("d2".to_owned())
        );
    }

    #[test]
    fn an_explicit_daemon_that_is_not_a_placement_is_ignored() {
        let entry = placed(&["d1"]);
        let daemons = [load("d1", true, 3), load("d9", true, 0)];
        assert_eq!(
            pick_daemon(&entry, Some("d9"), &daemons),
            Ok("d1".to_owned())
        );
    }

    #[test]
    fn the_online_placement_with_the_fewest_sessions_is_picked_and_ties_go_by_id() {
        let entry = placed(&["d3", "d1", "d2"]);
        let daemons = [
            load("d1", true, 2),
            load("d2", false, 0),
            load("d3", true, 1),
        ];
        assert_eq!(pick_daemon(&entry, None, &daemons), Ok("d3".to_owned()));
        let tied = [
            load("d3", true, 1),
            load("d1", true, 1),
            load("d2", true, 4),
        ];
        assert_eq!(pick_daemon(&entry, None, &tied), Ok("d1".to_owned()));
    }

    #[test]
    fn no_placement_online_refuses_naming_the_project() {
        let entry = placed(&["d1"]);
        let refused = Err(NoDaemonOnline {
            project: "app".to_owned(),
        });
        assert_eq!(pick_daemon(&entry, None, &[load("d1", false, 0)]), refused);
        assert_eq!(pick_daemon(&entry, Some("d1"), &[]), refused);
        assert_eq!(
            pick_daemon(&placed(&[]), None, &[load("d1", true, 0)]),
            refused
        );
        assert_eq!(
            NoDaemonOnline {
                project: String::new()
            }
            .code(),
            "no_daemon_online"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(text: &str) -> TokenOwner {
        TokenOwner::parse(Some(text)).unwrap().unwrap()
    }

    #[test]
    fn a_mapping_to_an_existing_token_wins_over_an_owner_match() {
        let (a, b) = (TokenId::generate(), TokenId::generate());
        let acme = owner("acme");
        let tokens = [
            TokenCandidate {
                id: &a,
                owner: Some(&acme),
            },
            TokenCandidate {
                id: &b,
                owner: None,
            },
        ];
        assert_eq!(
            choose_project_token(Some(&b), Some("acme"), &tokens),
            ProjectTokenChoice::Mapped(b.clone())
        );
    }

    #[test]
    fn a_mapping_to_a_removed_token_falls_back_to_the_owner_rule() {
        let (a, gone) = (TokenId::generate(), TokenId::generate());
        let acme = owner("acme");
        let tokens = [TokenCandidate {
            id: &a,
            owner: Some(&acme),
        }];
        assert_eq!(
            choose_project_token(Some(&gone), Some("acme"), &tokens),
            ProjectTokenChoice::ByOwner(a.clone())
        );
    }

    #[test]
    fn the_owner_matches_ignoring_case_and_a_token_without_owner_never_matches() {
        let (a, b) = (TokenId::generate(), TokenId::generate());
        let acme = owner("Acme-Org");
        let tokens = [
            TokenCandidate {
                id: &a,
                owner: Some(&acme),
            },
            TokenCandidate {
                id: &b,
                owner: None,
            },
        ];
        assert_eq!(
            choose_project_token(None, Some("acme-org"), &tokens),
            ProjectTokenChoice::ByOwner(a.clone())
        );
        assert_eq!(
            choose_project_token(None, Some("other"), &tokens),
            ProjectTokenChoice::None
        );
        assert_eq!(
            choose_project_token(None, None, &tokens),
            ProjectTokenChoice::None
        );
    }

    #[test]
    fn two_tokens_of_one_owner_and_no_mapping_choose_none() {
        let (a, b) = (TokenId::generate(), TokenId::generate());
        let (x, y) = (owner("acme"), owner("ACME"));
        let tokens = [
            TokenCandidate {
                id: &a,
                owner: Some(&x),
            },
            TokenCandidate {
                id: &b,
                owner: Some(&y),
            },
        ];
        let mut both = vec![a.clone(), b.clone()];
        both.sort();
        assert_eq!(
            choose_project_token(None, Some("acme"), &tokens),
            ProjectTokenChoice::Ambiguous(both)
        );
    }
}
