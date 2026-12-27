//! The orchestrator's own GitHub reads for the web client (#2126, FR-018, plan D3).
//!
//! The orchestrator image has no `gh`, and the daemon must not read GitHub for the web client, so
//! the orchestrator sends the very requests `gh api` sends (the same GraphQL documents, the same
//! REST path for a diff) over HTTP with the project's token, and reads their answers with the
//! same readers. A project's token is its mapping, else the one token declared for its
//! repository's owner; there is no default.

use std::path::Path;
use std::sync::{Arc, Mutex};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::platform::protocol::messages::{
    CatalogSnapshot, ClientMsg, DaemonSettings, OperationResult,
};
use micold_core::trackers::github::{GhCli, GhRunner, GithubRepo};

use super::tokens::{ChosenToken, TokenService};
use micold_daemon::trackers::github_http::HttpGh;
use micold_daemon::trackers::github_reads::{GithubRefusal, GithubSource, Reads};

/// Where the issue side of a read comes from (#2341, FR-003, FR-010).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Issues {
    /// No tracker set for the project: the serving daemon's switch and the project's remote, as
    /// before the tracker setting.
    #[default]
    DaemonSwitch,
    /// The project's tracker is *GitHub issues*: on, read from the entered repository, else from
    /// the remote's.
    Tracker(Option<GithubRepo>),
    /// The project's tracker is another one, or none: no issue is read.
    Off,
}

/// `ask`, one of the five GitHub reads of the web client, answered by the orchestrator itself
/// from GitHub at `base` (FR-018): the project's repository as its daemon chose it in `catalog`
/// (from the identity's remote for a daemon that predates that), its
/// token from `tokens` (FR-006), the daemon's `settings` for what is turned on, and `issues` for
/// where its issues come from. **Blocking.** A refusal after a token was chosen names the token,
/// never its value.
///
/// An entered repository is read for issues only, with the token chosen for its owner; pull
/// requests keep the remote. With *GitHub issues* chosen, an issue list of a project with neither
/// is refused `no_github_repository`, and a 403 or 404 on the entered repository
/// `github_repository_forbidden`.
pub fn answer(
    base: &str,
    tokens: &TokenService,
    catalog: &CatalogSnapshot,
    settings: &DaemonSettings,
    issues: &Issues,
    ask: &ClientMsg,
) -> Result<OperationResult, GithubRefusal> {
    let github = Github {
        base,
        tokens,
        catalog,
    };
    let pull_requests = settings.pr_status_enabled;
    let answer = match (issues, ask) {
        (Issues::Tracker(Some(entered)), ClientMsg::IssueList { .. }) => {
            github.read(pull_requests, true, Some(entered), ask)
        }
        (Issues::Tracker(Some(entered)), ClientMsg::ReviewStatus { .. }) => {
            let reviewed = github.read(pull_requests, false, None, ask)?;
            let issue_rows = github.read(false, true, Some(entered), ask)?;
            Ok(with_issue_rows(reviewed, issue_rows))
        }
        (issues, ask) => {
            let on = match issues {
                Issues::DaemonSwitch => settings.github_issues_enabled,
                Issues::Tracker(_) => true,
                Issues::Off => false,
            };
            github.read(pull_requests, on, None, ask)
        }
    };
    let issue_list = matches!(ask, ClientMsg::IssueList { .. });
    answer.map_err(|refusal| match issues {
        Issues::Tracker(None) if issue_list && refusal.code == "no_github_remote" => {
            GithubRefusal::new(
                "no_github_repository",
                "the Issue tracker names no repository and the project has no GitHub remote",
            )
        }
        _ => refusal,
    })
}

/// `reviewed`, the review rows read with no issue, each given its issue from `issue_rows`.
fn with_issue_rows(mut reviewed: OperationResult, issue_rows: OperationResult) -> OperationResult {
    if let (
        OperationResult::ReviewStatus { rows, issues, .. },
        OperationResult::ReviewStatus { rows: read, .. },
    ) = (&mut reviewed, &issue_rows)
    {
        for row in rows.iter_mut() {
            row.issue = read
                .iter()
                .find(|r| r.dir_name == row.dir_name)
                .and_then(|r| r.issue);
        }
        *issues = true;
    }
    reviewed
}

/// The GitHub one read is made at, with the tokens and the catalog it is made with.
struct Github<'a> {
    base: &'a str,
    tokens: &'a TokenService,
    catalog: &'a CatalogSnapshot,
}

impl Github<'_> {
    /// `ask` with `pull_requests` and `issues` turned on as given, from `entered` when it is
    /// `Some`, else from the project's repository.
    fn read(
        &self,
        pull_requests: bool,
        issues: bool,
        entered: Option<&GithubRepo>,
        ask: &ClientMsg,
    ) -> Result<OperationResult, GithubRefusal> {
        let used: Mutex<Option<(String, Arc<HttpGh>)>> = Mutex::new(None);
        let source_of =
            |project: &Path| -> Result<(GithubRepo, Arc<dyn GithubSource>), GithubRefusal> {
                let row = self
                    .catalog
                    .projects
                    .iter()
                    .find(|p| p.path == project)
                    .ok_or_else(|| GithubRefusal::new("github_failed", "not a known project"))?;
                let identity = row.identity.as_str().to_owned();
                let repo = entered
                    .cloned()
                    .or_else(|| row.github_repo.clone())
                    .or_else(|| repo_of(&identity))
                    .ok_or_else(|| {
                        GithubRefusal::new(
                            "no_github_remote",
                            "this repository has no GitHub remote",
                        )
                    })?;
                let (name, value) = token_of(self.tokens, &identity, &repo)?;
                let http = Arc::new(HttpGh::new(self.base, value));
                *lock(&used) = Some((name, Arc::clone(&http)));
                let runner: Arc<dyn GhRunner> = http;
                Ok((repo, Arc::new(GhCli::over(runner))))
            };
        let reads = Reads {
            catalog: self.catalog,
            pull_requests,
            issues,
            source_of: &source_of,
        };
        let answer = reads
            .answer(ask)
            .unwrap_or_else(|| Err(GithubRefusal::new("github_failed", "not a GitHub read")));
        answer.map_err(|refusal| {
            let refusal = match lock(&used).take() {
                Some((name, http)) => http.explain(refusal, &name),
                None => refusal,
            };
            match entered {
                Some(repo) if refusal.code == "no_access" => GithubRefusal::new(
                    "github_repository_forbidden",
                    format!(
                        "the Issue tracker's repository {}/{} cannot be read: {}",
                        repo.owner(),
                        repo.name(),
                        refusal.message
                    ),
                ),
                _ => refusal,
            }
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The GitHub repository of project identity `identity` (`remote:github.com/<owner>/<repo>`):
/// the fallback for a project row from a daemon that does not name its repository.
fn repo_of(identity: &str) -> Option<GithubRepo> {
    let remote = identity.strip_prefix("remote:")?;
    GithubRepo::from_remote_url(&format!("https://{remote}"))
}

/// The name and value of the token project `identity` reads `repo` with, or why there is none.
fn token_of(
    tokens: &TokenService,
    identity: &str,
    repo: &GithubRepo,
) -> Result<(String, SecretToken), GithubRefusal> {
    let chosen = tokens
        .choose(identity, repo.owner())
        .map_err(|e| GithubRefusal::new("github_failed", format!("token store: {e}")))?;
    match chosen {
        ChosenToken::Token { name, value } => Ok((name, value)),
        ChosenToken::Unsaved { name } => Err(GithubRefusal::new(
            "no_github_token",
            format!("token \"{name}\" has no saved value"),
        )),
        ChosenToken::Ambiguous(names) => Err(GithubRefusal::new(
            "github_token_ambiguous",
            format!(
                "tokens {} all declare owner {}; map one to the project",
                names
                    .iter()
                    .map(|n| format!("\"{n}\""))
                    .collect::<Vec<_>>()
                    .join(", "),
                repo.owner()
            ),
        )),
        ChosenToken::None => Err(GithubRefusal::new(
            "no_github_token",
            format!(
                "no token is mapped to this project or declared for {}",
                repo.owner()
            ),
        )),
    }
}
