//! Whether a worker could commit, push and use `gh` on a project (#2816, research R1): one pure
//! decision for `start_task`, a coordinator's `create_worktree` and `start_capacity`. The daemon
//! crate gathers the [`ProjectAccess`]; nothing here holds a token's value.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::coordination::placement::DaemonAuthor;
use crate::workspaces::project_registry::GitIdentity;

/// Where the user guide says how a daemon gets a git author of its own.
pub const DAEMON_AUTHOR_GUIDE: &str =
    "https://jaroslawherod.github.io/micold-ai-ide/admin-guide/daemon-configuration.html#git-author-of-a-session";

/// What is known of one thing a start needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    /// It is there and usable.
    Present,
    /// It is not there, or not usable.
    Missing,
    /// Nobody could be asked; it refuses nothing.
    NotVerified,
}

/// Why a repository has no usable token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TokenReason {
    /// No token is chosen for it.
    None,
    /// The chosen token has no saved value.
    Unsaved,
    /// Several tokens match the owner and none is chosen.
    Ambiguous,
    /// GitHub does not accept the token.
    Rejected,
    /// GitHub accepts the token, and it may not push to the repository.
    CannotPush,
}

/// Why a repository has no usable token, and the names of the tokens concerned; never a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenGap {
    /// The reason.
    pub reason: TokenReason,
    /// The tokens it is about; empty for [`TokenReason::None`].
    pub names: Vec<String>,
}

/// The GitHub access of one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryAccess {
    /// The repository as the coordinator reads it.
    pub label: String,
    /// Its token.
    pub token: ItemState,
    /// Why the token is missing.
    pub gap: Option<TokenGap>,
}

impl RepositoryAccess {
    /// A repository with a usable token, or one not on github.com, which needs none.
    #[must_use]
    pub fn present(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            token: ItemState::Present,
            gap: None,
        }
    }

    /// A repository whose token GitHub gave no verdict on.
    #[must_use]
    pub fn not_verified(label: impl Into<String>) -> Self {
        Self {
            token: ItemState::NotVerified,
            ..Self::present(label)
        }
    }

    /// A repository with no usable token.
    #[must_use]
    pub fn missing(label: impl Into<String>, reason: TokenReason, names: Vec<String>) -> Self {
        Self {
            token: ItemState::Missing,
            gap: Some(TokenGap { reason, names }),
            ..Self::present(label)
        }
    }
}

/// Where a worker's git author would come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorAccess {
    /// The project has one.
    Project,
    /// The project has none and a daemon that can take the work does.
    Daemon,
    /// Neither has one.
    Missing,
    /// The project has none and no daemon can take the work, so none was asked.
    NoneEligible,
    /// The project has none, and a daemon that can take the work has not reported yet.
    Unknown,
}

impl AuthorAccess {
    /// The author of a project whose setting is `project`, with what the daemons that could take
    /// its work have.
    #[must_use]
    pub fn of(project: Option<&GitIdentity>, daemons: DaemonAuthor) -> Self {
        let complete = |a: &GitIdentity| !a.name.trim().is_empty() && !a.email.trim().is_empty();
        if project.is_some_and(complete) {
            return Self::Project;
        }
        match daemons {
            DaemonAuthor::Present => Self::Daemon,
            DaemonAuthor::Missing => Self::Missing,
            DaemonAuthor::NoneEligible => Self::NoneEligible,
            DaemonAuthor::Unknown => Self::Unknown,
        }
    }

    /// What `start_capacity` reports.
    #[must_use]
    pub fn state(self) -> ItemState {
        match self {
            Self::Project | Self::Daemon => ItemState::Present,
            Self::Missing => ItemState::Missing,
            Self::NoneEligible | Self::Unknown => ItemState::NotVerified,
        }
    }
}

/// What a start on a project finds, read once per decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectAccess {
    /// The project as the coordinator reads it.
    pub project: String,
    /// Its repositories.
    pub repositories: Vec<RepositoryAccess>,
    /// Its author.
    pub author: AuthorAccess,
}

/// One thing a refused start misses. It names no daemon and no value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "item", rename_all = "snake_case")]
pub enum MissingItem {
    /// A repository has no usable GitHub token.
    Token {
        /// The repository's label.
        repository: String,
        /// Why.
        reason: TokenReason,
        /// The names of the tokens it is about.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        names: Vec<String>,
    },
    /// Neither the project nor a daemon that could take the work has a git author.
    Author,
}

impl MissingItem {
    /// What is missing and where to set it.
    fn message(&self) -> String {
        let (repository, reason, names) = match self {
            Self::Author => {
                return format!(
                    "no git author (project settings, Git author, or [git] config_file in the \
                     daemon configuration: {DAEMON_AUTHOR_GUIDE})"
                )
            }
            Self::Token {
                repository,
                reason,
                names,
            } => (repository, reason, names.join(", ")),
        };
        let what = match reason {
            TokenReason::None => "has no GitHub token".to_owned(),
            TokenReason::Unsaved => format!("uses the token {names}, which has no saved value"),
            TokenReason::Ambiguous => {
                format!("matches several tokens ({names}): choose one for the project")
            }
            TokenReason::Rejected => format!("uses the token {names}, which GitHub rejects"),
            TokenReason::CannotPush => {
                format!("uses the token {names}, which cannot push to it")
            }
        };
        format!("repository {repository} {what} (project settings, GitHub token)")
    }
}

/// Why a start on a project was refused: everything it misses. [`decide`] never makes an empty one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccessRefusal {
    /// The project as the coordinator reads it.
    pub project: String,
    /// What is missing; at least one item.
    pub missing: Vec<MissingItem>,
}

impl AccessRefusal {
    /// The code of this refusal in [`crate::platform::mcp::errors::REFUSALS`].
    pub const CODE: &'static str = "access_missing";

    /// What the coordinator reads: every missing item and where to set it.
    #[must_use]
    pub fn message(&self) -> String {
        let missing: Vec<String> = self.missing.iter().map(MissingItem::message).collect();
        format!(
            "project {} cannot start work: {}",
            self.project,
            missing.join("; ")
        )
    }
}

/// Refuses a start that could not commit or push. Only what is known to be missing refuses it; what
/// could not be verified does not.
pub fn decide(access: &ProjectAccess) -> Result<(), AccessRefusal> {
    let tokens = access
        .repositories
        .iter()
        .filter(|r| r.token == ItemState::Missing)
        .map(|r| {
            let gap = r.gap.clone().unwrap_or(TokenGap {
                reason: TokenReason::None,
                names: Vec::new(),
            });
            MissingItem::Token {
                repository: r.label.clone(),
                reason: gap.reason,
                names: gap.names,
            }
        });
    let author = (access.author.state() == ItemState::Missing).then_some(MissingItem::Author);
    let missing: Vec<MissingItem> = tokens.chain(author).collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(AccessRefusal {
        project: access.project.clone(),
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn access(repositories: Vec<RepositoryAccess>, author: AuthorAccess) -> ProjectAccess {
        ProjectAccess {
            project: "app".into(),
            repositories,
            author,
        }
    }

    fn token(repository: &str, reason: TokenReason, names: &[&str]) -> MissingItem {
        MissingItem::Token {
            repository: repository.into(),
            reason,
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    fn missing(access: &ProjectAccess) -> Vec<MissingItem> {
        decide(access).err().map(|r| r.missing).unwrap_or_default()
    }

    #[test]
    fn a_start_with_a_token_and_an_author_is_taken() {
        for author in [AuthorAccess::Project, AuthorAccess::Daemon] {
            assert_eq!(
                decide(&access(vec![RepositoryAccess::present("app")], author)),
                Ok(())
            );
        }
    }

    #[test]
    fn every_token_gap_refuses_and_is_named() {
        for (reason, names) in [
            (TokenReason::None, vec![]),
            (TokenReason::Unsaved, vec!["work"]),
            (TokenReason::Ambiguous, vec!["home", "work"]),
            (TokenReason::Rejected, vec!["work"]),
            (TokenReason::CannotPush, vec!["work"]),
        ] {
            let owned: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
            let found = access(
                vec![RepositoryAccess::missing("app", reason, owned)],
                AuthorAccess::Project,
            );
            assert_eq!(missing(&found), [token("app", reason, &names)]);
            let message = decide(&found).unwrap_err().message();
            for name in names {
                assert!(message.contains(name), "{message}");
            }
        }
    }

    #[test]
    fn what_could_not_be_verified_refuses_nothing() {
        let unknown = access(
            vec![RepositoryAccess::not_verified("app")],
            AuthorAccess::NoneEligible,
        );
        assert_eq!(decide(&unknown), Ok(()));
        assert_eq!(unknown.author.state(), ItemState::NotVerified);
    }

    #[test]
    fn one_refusal_holds_every_gap() {
        let found = access(
            vec![
                RepositoryAccess::missing("api", TokenReason::None, vec![]),
                RepositoryAccess::present("docs"),
                RepositoryAccess::missing("web", TokenReason::Rejected, vec!["work".into()]),
            ],
            AuthorAccess::Missing,
        );
        assert_eq!(
            missing(&found),
            [
                token("api", TokenReason::None, &[]),
                token("web", TokenReason::Rejected, &["work"]),
                MissingItem::Author,
            ]
        );
    }

    /// FR-004: an author needs a name and an email, neither of them blank.
    #[test]
    fn an_incomplete_author_is_no_author() {
        let author = |name: &str, email: &str| {
            let identity = GitIdentity {
                name: name.into(),
                email: email.into(),
            };
            AuthorAccess::of(Some(&identity), DaemonAuthor::Missing)
        };
        assert_eq!(author("Ada", "ada@example.org"), AuthorAccess::Project);
        assert_eq!(author("Ada", " "), AuthorAccess::Missing);
        assert_eq!(author("", "ada@example.org"), AuthorAccess::Missing);
    }

    #[test]
    fn with_no_project_author_the_daemons_that_could_take_the_work_decide() {
        for (daemons, author, state) in [
            (
                DaemonAuthor::Present,
                AuthorAccess::Daemon,
                ItemState::Present,
            ),
            (
                DaemonAuthor::Missing,
                AuthorAccess::Missing,
                ItemState::Missing,
            ),
            (
                DaemonAuthor::NoneEligible,
                AuthorAccess::NoneEligible,
                ItemState::NotVerified,
            ),
            (
                DaemonAuthor::Unknown,
                AuthorAccess::Unknown,
                ItemState::NotVerified,
            ),
        ] {
            let found = AuthorAccess::of(None, daemons);
            assert_eq!((found, found.state()), (author, state));
        }
    }

    /// The `access` of contracts/mcp-tools.md, and its message with both places of an author.
    #[test]
    fn the_refusal_reads_as_the_contract_says() {
        let refusal = AccessRefusal {
            project: "app".into(),
            missing: vec![token("app", TokenReason::None, &[]), MissingItem::Author],
        };
        assert_eq!(
            serde_json::to_value(&refusal).unwrap(),
            json!({"project":"app","missing":[
                {"item":"token","repository":"app","reason":"none"},
                {"item":"author"}]})
        );
        assert_eq!(
            refusal.message(),
            format!(
                "project app cannot start work: repository app has no GitHub token (project \
                 settings, GitHub token); no git author (project settings, Git author, or [git] \
                 config_file in the daemon configuration: {DAEMON_AUTHOR_GUIDE})"
            )
        );
    }
}
