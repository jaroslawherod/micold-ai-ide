//! Whether a worker could commit, push and use `gh` on a project (#2816, research R1 to R4): the
//! facts [`micold_core::access::worker_access::decide`] judges, read from the project's row, GitHub
//! and the daemons. Names of tokens only; a value goes nowhere but into the request to GitHub.

use std::collections::BTreeMap;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use micold_core::access::worker_access::{
    decide, AccessRefusal, AuthorAccess, ProjectAccess, RepositoryAccess, TokenReason,
};
use micold_core::coordination::placement::{self, Candidate, PlacedRepository};
use micold_core::coordination::pr_monitor::CiReason;
use micold_core::coordination::unit::{StoredUnit, UnitError, UnitState};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::trackers::github::GithubRepo;
use micold_core::workspaces::naming::dir_name_from_branch;
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::GitIdentity;

use crate::coordination::service::CoordinationService;
use crate::trackers::github_writes::repository;
use crate::trackers::tokens::{ChosenToken, TokenService};
use crate::workspaces::projects_store::ProjectRow;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer, TIMEOUT};
use serde_json::Value;

/// One question to GitHub: may `token` push to `repo`?
pub struct Ask {
    /// The repository as the coordinator reads it.
    pub label: String,
    /// The repository on github.com.
    pub repo: GithubRepo,
    /// The token's name.
    pub token: String,
    /// GitHub, with the token's value.
    pub gh: Box<dyn GhRest + Send>,
}

impl Ask {
    /// GitHub's answer. No verdict (no answer, a rate limit, an error of GitHub's) refuses nothing.
    fn answer(self) -> RepositoryAccess {
        let missing = |reason| RepositoryAccess::missing(&self.label, reason, vec![self.token]);
        match repository(&*self.gh, &self.repo) {
            Ok(seen) => match seen["permissions"]["push"].as_bool() {
                Some(true) => RepositoryAccess::present(self.label),
                Some(false) => missing(TokenReason::CannotPush),
                None => RepositoryAccess::not_verified(self.label),
            },
            Err(CiReason::TokenRefused) => missing(TokenReason::Rejected),
            Err(CiReason::NoAccess) => missing(TokenReason::CannotPush),
            Err(_) => RepositoryAccess::not_verified(self.label),
        }
    }
}

/// Every question at once, under one `limit`: one not answered by then is not verified. In the
/// order asked. **Blocking.**
pub fn ask_all(asks: Vec<Ask>, limit: Duration) -> Vec<RepositoryAccess> {
    let mut answers: Vec<RepositoryAccess> = asks
        .iter()
        .map(|ask| RepositoryAccess::not_verified(&ask.label))
        .collect();
    let until = Instant::now() + limit;
    let (tx, rx) = mpsc::channel();
    for (at, ask) in asks.into_iter().enumerate() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((at, ask.answer()));
        });
    }
    drop(tx);
    while let Ok((at, answer)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        answers[at] = answer;
    }
    answers
}

/// The token of repository `label` before GitHub is asked: what is missing already, or the name and
/// value to ask with.
pub fn chosen(
    label: &str,
    token: ChosenToken,
) -> Result<(String, micold_core::access::scoped_credential::SecretToken), RepositoryAccess> {
    let missing = |reason, names| Err(RepositoryAccess::missing(label, reason, names));
    match token {
        ChosenToken::Token { name, value } => Ok((name, value)),
        ChosenToken::Unsaved { name } => missing(TokenReason::Unsaved, vec![name]),
        ChosenToken::Ambiguous(names) => missing(TokenReason::Ambiguous, names),
        ChosenToken::None => missing(TokenReason::None, vec![]),
    }
}

/// The unit whose work is at `location`, the directory `dir` of `repository`'s project on `daemon`
/// (research R5); its project may be another than `repository`. Units of several projects may have
/// worked there one after the other: the one that runs counts, else the last one started.
/// **Blocking.**
pub fn unit_at_location(
    coordination: &CoordinationService,
    daemon: &str,
    repository: &ProjectIdentity,
    location: &str,
    dir: &str,
) -> Result<Option<StoredUnit>, UnitError> {
    let mut units = coordination.units.units()?;
    units.retain(|unit| unit.daemon == daemon);
    if units.is_empty() {
        return Ok(None);
    }
    let rows = coordination.projects().rows.list()?;
    let there = |unit: &StoredUnit| match &unit.workspace {
        Some(workspace) => workspace.sources.iter().any(|(_, at)| at == location),
        None => {
            dir_name_from_branch(&unit.record.worktree) == dir
                && works_on(&rows, &unit.record.project, repository)
        }
    };
    // A worktree has at most one live unit; an ended one still names what its session worked for.
    // The oldest comes first, and of equals the last is taken.
    let found = units.into_iter().filter(there);
    Ok(found.max_by_key(|unit| unit.record.state == UnitState::Running))
}

/// Whether `repository` is one of project `identity`'s repositories. A project's own needs no
/// address, and one with none listed has it.
fn works_on(rows: &[ProjectRow], identity: &str, repository: &ProjectIdentity) -> bool {
    if identity != repository.as_str() {
        return foreign_repositories(rows, identity).contains(repository);
    }
    let row = rows.iter().find(|row| row.identity == identity);
    row.is_none_or(|row| {
        let own = |url: Option<ProjectIdentity>| url.is_none_or(|url| url == *repository);
        let mut listed = row.repositories.iter().map(|one| one.url.as_deref());
        row.repositories.is_empty()
            || listed.any(|url| own(url.and_then(ProjectIdentity::from_remote_url)))
    })
}

/// The repositories of project `identity` that are other projects' own, by their identity.
pub fn foreign_repositories(rows: &[ProjectRow], identity: &str) -> Vec<ProjectIdentity> {
    let row = rows.iter().find(|row| row.identity == identity);
    let repositories = row.map_or(&[][..], |row| &row.repositories);
    let named = repositories.iter().filter_map(|one| one.url.as_deref());
    named
        .filter_map(ProjectIdentity::from_remote_url)
        .filter(|of_url| of_url.as_str() != identity)
        .collect()
}

/// The GitHub access of the repositories of `row`, one of `rows`; nothing is remembered, so a saved
/// setting counts at once (SC-003). GitHub is at `base`. **Blocking**, up to [`TIMEOUT`].
pub fn repositories(
    base: &str,
    tokens: &TokenService,
    rows: &[ProjectRow],
    row: &ProjectRow,
) -> Result<Vec<RepositoryAccess>, CoordinatorCallError> {
    repositories_within(base, tokens, rows, row, TIMEOUT, &Branches::default())
}

/// The default branch of each repository, by its label, as GitHub's answers for the access named it
/// (#3228): a start does not ask for it a second time.
pub type Branches = Arc<Mutex<BTreeMap<String, String>>>;

/// GitHub, noting the default branch that its answer about the repository `label` names.
struct Noting {
    gh: micold_daemon::trackers::github_http::HttpGh,
    label: String,
    into: Branches,
}

impl GhRest for Noting {
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Value), NoAnswer> {
        let answer = self.gh.send(method, path, body)?;
        if let (200, Some(branch)) = (answer.0, answer.1["default_branch"].as_str()) {
            let mut into = self.into.lock().unwrap_or_else(|e| e.into_inner());
            into.insert(self.label.clone(), branch.to_owned());
        }
        Ok(answer)
    }
}

/// [`repositories`] with `limit` for GitHub (#2915): one not answered by then is not verified.
/// **Blocking**, up to `limit`.
pub fn repositories_within(
    base: &str,
    tokens: &TokenService,
    rows: &[ProjectRow],
    row: &ProjectRow,
    limit: Duration,
    branches: &Branches,
) -> Result<Vec<RepositoryAccess>, CoordinatorCallError> {
    let (mut known, mut asks) = (Vec::new(), Vec::new());
    for one in &row.repositories {
        let url = crate::coordination::pr_watch::repository_url_of(&row.identity, &one.label, rows);
        let Some(repo) = url.as_deref().and_then(GithubRepo::from_remote_url) else {
            known.push(RepositoryAccess::present(&one.label));
            continue;
        };
        let token = tokens
            .resolve_for_repository(&row.identity, url.as_deref())
            .map_err(crate::coordination::queue::internal)?;
        match chosen(&one.label, token) {
            Ok((token, value)) => asks.push(Ask {
                label: one.label.clone(),
                repo,
                token,
                gh: Box::new(Noting {
                    gh: micold_daemon::trackers::github_http::HttpGh::new(base, value),
                    label: one.label.clone(),
                    into: Arc::clone(branches),
                }),
            }),
            Err(missing) => known.push(missing),
        }
    }
    known.extend(ask_all(asks, limit));
    Ok(known)
}

/// What a start on `row` finds, given its repositories' access and the daemons as they are now.
#[must_use]
pub fn project(
    row: &ProjectRow,
    repositories: Vec<RepositoryAccess>,
    candidates: &[Candidate],
    placed: &[PlacedRepository],
) -> ProjectAccess {
    let own = row.git_author.clone();
    let own = own.map(|(name, email)| GitIdentity { name, email });
    ProjectAccess {
        project: crate::coordination::coordinator_calls::display_name(&row.identity, &row.name),
        repositories,
        author: AuthorAccess::of(own.as_ref(), placement::author(candidates, placed)),
    }
}

/// The refusal of a start that misses something, naming all of it.
pub fn admit(access: &ProjectAccess) -> Result<(), CoordinatorCallError> {
    decide(access).map_err(|refused| CoordinatorCallError {
        access: Some(refused.clone()),
        ..CoordinatorCallError::new(AccessRefusal::CODE, refused.message())
    })
}

/// The daemons a start with `author` may go to (FR-022): those with one of their own when the
/// project has none, and none while it is not known whether one has.
#[must_use]
pub fn offered(candidates: &[Candidate], author: AuthorAccess) -> Vec<Candidate> {
    match author {
        AuthorAccess::Daemon => placement::with_author(candidates.to_vec()),
        // Nobody is known to have one: no room anywhere until the daemons have reported.
        AuthorAccess::Unknown => {
            let mut none = candidates.to_vec();
            none.iter_mut().for_each(|c| c.headroom = false);
            none
        }
        _ => candidates.to_vec(),
    }
}
