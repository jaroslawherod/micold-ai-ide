//! Whether a worker could commit, push and use `gh` on a project (#2816, research R1 to R4): the
//! facts [`micold_core::orchestrator::access::decide`] judges, read from the project's row, GitHub
//! and the daemons. Names of tokens only; a value goes nowhere but into the request to GitHub.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use micold_core::github::GithubRepo;
use micold_core::orchestrator::access::{
    decide, AccessRefusal, AuthorAccess, ProjectAccess, RepositoryAccess, TokenReason,
};
use micold_core::orchestrator::placement::{self, Candidate, PlacedRepository};
use micold_core::orchestrator::pr_monitor::CiReason;
use micold_core::project_identity::ProjectIdentity;
use micold_core::project_registry::GitIdentity;
use micold_core::protocol::messages::CoordinatorCallError;

use super::db::projects::ProjectRow;
use super::github_writes::{repository, GhRest, TIMEOUT};
use super::tokens::{ChosenToken, TokenService};

/// The code of a start on a project with several repositories, or whose one repository is another
/// project's, until their workers get access too.
pub const SEVERAL_REPOSITORIES: &str = "several_repositories";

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
) -> Result<(String, micold_core::scoped_credential::SecretToken), RepositoryAccess> {
    let missing = |reason, names| Err(RepositoryAccess::missing(label, reason, names));
    match token {
        ChosenToken::Token { name, value } => Ok((name, value)),
        ChosenToken::Unsaved { name } => missing(TokenReason::Unsaved, vec![name]),
        ChosenToken::Ambiguous(names) => missing(TokenReason::Ambiguous, names),
        ChosenToken::None => missing(TokenReason::None, vec![]),
    }
}

/// Refuses `row` unless its one repository is the project's own: a worker is handed the token and
/// the author of the project its repository's URL names, not those of the project it works for.
pub fn one_of_its_own(row: &ProjectRow) -> Result<(), CoordinatorCallError> {
    let project = super::coordinator_calls::display_name(&row.identity, &row.name);
    let why = match &row.repositories[..] {
        [_, _, ..] => format!(
            "project {project} has several repositories; workers over several repositories cannot \
             get GitHub access yet"
        ),
        [one]
            if one
                .url
                .as_deref()
                .and_then(ProjectIdentity::from_remote_url)
                .is_some_and(|of_url| of_url.as_str() != row.identity) =>
        {
            format!(
                "repository {} is not the one project {project} was made for; workers over it \
                 cannot get the project's GitHub access yet",
                one.label
            )
        }
        _ => return Ok(()),
    };
    Err(CoordinatorCallError::new(SEVERAL_REPOSITORIES, why))
}

/// The GitHub access of the repositories of `row`, one of `rows`; nothing is remembered, so a saved
/// setting counts at once (SC-003). A project that is not [`one_of_its_own`] is refused.
/// **Blocking**, up to [`TIMEOUT`].
pub fn repositories(
    tokens: &TokenService,
    rows: &[ProjectRow],
    row: &ProjectRow,
) -> Result<Vec<RepositoryAccess>, CoordinatorCallError> {
    repositories_within(tokens, rows, row, TIMEOUT)
}

/// [`repositories`] with `limit` for GitHub (#2915): one not answered by then is not verified.
/// **Blocking**, up to `limit`.
pub fn repositories_within(
    tokens: &TokenService,
    rows: &[ProjectRow],
    row: &ProjectRow,
    limit: Duration,
) -> Result<Vec<RepositoryAccess>, CoordinatorCallError> {
    one_of_its_own(row)?;
    let base = super::github_api::base_url();
    let (mut known, mut asks) = (Vec::new(), Vec::new());
    for one in &row.repositories {
        let url = super::pr_watch::repository_url_of(&row.identity, &one.label, rows);
        let Some(repo) = url.as_deref().and_then(GithubRepo::from_remote_url) else {
            known.push(RepositoryAccess::present(&one.label));
            continue;
        };
        let token = tokens
            .resolve_for_repository(&row.identity, url.as_deref())
            .map_err(super::queue::internal)?;
        match chosen(&one.label, token) {
            Ok((token, value)) => asks.push(Ask {
                label: one.label.clone(),
                repo,
                token,
                gh: Box::new(super::github_api::HttpGh::new(&base, value)),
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
        project: super::coordinator_calls::display_name(&row.identity, &row.name),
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
