//! The coordinator's tools on GitHub issues (#2816, contracts/mcp-tools.md): the orchestrator reads
//! and writes with the project's token, which no session gets. A session's first write to a
//! repository is answered with the draft, and nothing is sent: the daemon asks the user, and repeats
//! the call once it is allowed. The allow then covers that session's later writes there.

use micold_core::access::scoped_credential::SecretToken;
use micold_core::access::worker_access::{AuthorAccess, ProjectAccess};
use micold_core::coordination::pr_monitor::CiReason;
use micold_core::fleet::store::StoreError;
use micold_core::platform::protocol::messages::{CoordinatorCallError, IssueDraft};
use micold_core::trackers::github::{GhCli, GithubRepo, IssueLoadError};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::github_writes::{reason, words};
use crate::coordination::coordinator_calls::{
    authorize, role_of, CallRefusal, CallerRole, ProjectKey,
};
use crate::coordination::service::CoordinationService;
use crate::trackers::issue_writes_store::Writer;
use micold_daemon::trackers::github_http::HttpGh;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer};

/// The audit actions of a write: the issue filed, the comment made, and either with no answer.
pub const CREATED: &str = "issue.created";
pub const COMMENTED: &str = "issue.commented";
pub const UNKNOWN: &str = "issue.unknown";

/// The most characters GitHub takes in a title, and in a body.
const TITLE_CHARS: usize = 256;
const BODY_CHARS: usize = 65_536;
/// The most comments `get_issue` answers, which is GitHub's largest page, and the most bytes of
/// them: an answer has to fit a frame of the link.
const COMMENTS: u64 = 100;
const COMMENT_BYTES: usize = 1024 * 1024;

fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
    tracing::warn!(%error, "issue tool failed");
    refusal("internal", crate::coordination::start_flow::INTERNAL_CAUSE)
}

impl From<StoreError> for CallRefusal {
    fn from(error: StoreError) -> Self {
        Self::Store(error.to_string())
    }
}

/// The argument `name`, a text of 1 to `most` characters that is not blank.
fn text<'a>(args: &'a Value, name: &str, most: usize) -> Result<&'a str, CoordinatorCallError> {
    let given = args[name].as_str().filter(|text| !text.trim().is_empty());
    let given = given.ok_or_else(|| {
        let why = format!("{name} must be one non-empty string");
        refusal("invalid_argument", why)
    })?;
    no_longer_than(given, name, most)
}

fn no_longer_than<'a>(
    text: &'a str,
    name: &str,
    most: usize,
) -> Result<&'a str, CoordinatorCallError> {
    if text.chars().count() <= most {
        return Ok(text);
    }
    let why = format!("{name} has more than {most} characters, which GitHub does not take");
    Err(refusal("invalid_argument", why))
}

fn number(args: &Value) -> Result<u64, CoordinatorCallError> {
    let number = args["number"].as_u64().filter(|n| *n >= 1);
    number.ok_or_else(|| {
        refusal(
            "invalid_argument",
            "number must be an integer of at least 1",
        )
    })
}

/// A write as its arguments give it, before GitHub is asked for the title a comment is shown with.
struct Write<'a> {
    /// The issue a comment is for; none files one.
    number: Option<u64>,
    title: &'a str,
    body: &'a str,
}

impl<'a> Write<'a> {
    fn of(tool: &str, args: &'a Value) -> Result<Self, CoordinatorCallError> {
        if tool == "comment_on_issue" {
            return Ok(Self {
                number: Some(number(args)?),
                title: "",
                body: text(args, "body", BODY_CHARS)?,
            });
        }
        // An issue may have no text, but the call says so.
        let body = args["body"]
            .as_str()
            .ok_or_else(|| refusal("invalid_argument", "body must be one string"))?;
        Ok(Self {
            number: None,
            title: text(args, "title", TITLE_CHARS)?,
            body: no_longer_than(body, "body", BODY_CHARS)?,
        })
    }

    /// What tells this write to `repo` from another: the store keeps no text.
    fn hash(&self, repo: &GithubRepo) -> String {
        let number = self.number.map(|n| n.to_string()).unwrap_or_default();
        let repo = repo.to_string().to_lowercase();
        let mut hash = Sha256::new();
        for part in [repo.as_str(), number.as_str(), self.title, self.body] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
        hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// The repository a call names, and what it is reached with.
struct Target {
    /// The project's identity.
    project: String,
    /// The repository as the coordinator reads it.
    label: String,
    repo: GithubRepo,
    /// The token's name and value.
    token: (String, SecretToken),
    writer: Writer,
}

impl Target {
    /// Everything that can be refused before GitHub is asked: who calls, the project, the
    /// repository and its token.
    fn of(
        coordination: &CoordinationService,
        session: &str,
        tool: &str,
        args: &Value,
    ) -> Result<Self, CoordinatorCallError> {
        let caller = role_of(coordination, session);
        if let CallerRole::Worker = caller {
            let why = "a worker has gh; these tools are a coordinator's";
            return Err(refusal("worker_issues", why));
        }
        let named = text(args, "project", usize::MAX)?;
        let rows = coordination
            .projects()
            .rows
            .list()
            .map_err(CallRefusal::from)?;
        let project = crate::coordination::pr_watch::project_repos(&rows, named);
        let key = project.as_ref().map_or_else(
            || ProjectKey {
                identity: named.to_owned(),
                name: named.to_owned(),
            },
            |p| ProjectKey {
                identity: p.identity.clone(),
                name: p.name.clone(),
            },
        );
        let coordinator = authorize(&*coordination.coordinators, &caller, tool, &key)?.id;
        let project = project.ok_or(CallRefusal::NotFound)?;
        let named = args["repository"].as_str();
        let label = crate::coordination::pr_watch::repository_of(&project.labels, named)?;
        let url =
            crate::coordination::pr_watch::repository_url_of(&project.identity, &label, &rows);
        let repo = url.as_deref().and_then(GithubRepo::from_remote_url);
        let repo = repo.ok_or_else(|| {
            let why = format!("repository {label} is not on github.com, so it has no issues here");
            refusal("invalid_argument", why)
        })?;
        let token = coordination
            .tokens()
            .resolve_for_repository(&project.identity, url.as_deref())
            .map_err(internal)?;
        let token = crate::access::project_access::chosen(&label, token).map_err(|missing| {
            // An author is of no use to these tools: only the token is asked for.
            let access = ProjectAccess {
                project: project.name.clone(),
                repositories: vec![missing],
                author: AuthorAccess::Project,
            };
            let refused = crate::access::project_access::admit(&access);
            refused.expect_err("a missing token is refused")
        })?;
        Ok(Self {
            project: project.identity,
            label,
            repo,
            token,
            writer: Writer {
                coordinator: coordinator.as_str().to_owned(),
                session: session.to_owned(),
            },
        })
    }

    fn path(&self, rest: &str) -> String {
        format!("repos/{}/issues{rest}", self.repo)
    }

    /// GitHub's refusal of a request, in its words and with the token's name.
    fn refused(&self, status: u16, body: &Value) -> CoordinatorCallError {
        let said = words(status, body["message"].as_str().unwrap_or_default());
        let (token, repo) = (&self.token.0, &self.repo);
        if matches!(status, 300..=399) {
            return refusal(
                "github_refused",
                format!(
                    "nothing was written: {repo} was renamed or transferred, and a write does not follow \
                     it. Correct the repository's address in the project ({said})"
                ),
            );
        }
        match reason(status, body) {
            CiReason::RateLimited => refusal(
                "github_unavailable",
                format!("GitHub limits the requests of token \"{token}\" at present: {said}"),
            ),
            _ => refusal(
                "github_refused",
                format!("GitHub refused it for {repo} with token \"{token}\": {said}"),
            ),
        }
    }

    /// The answer to a read of issue `number`; `rest` follows its number in the path.
    fn read(&self, gh: &HttpGh, number: u64, rest: &str) -> Result<Value, CoordinatorCallError> {
        let silent = || {
            let why = format!(
                "GitHub did not answer about {}; nothing was written",
                self.repo
            );
            refusal("github_unavailable", why)
        };
        match gh.send("GET", &self.path(&format!("/{number}{rest}")), None) {
            Ok((200..=299, answer)) => Ok(answer),
            // GitHub hides what a token may not see behind the same answer.
            Ok((300..=399 | 404 | 410, _)) => Err(refusal(
                "not_found",
                format!(
                    "{} has no issue {number}, or token \"{}\" cannot see it",
                    self.repo, self.token.0
                ),
            )),
            Ok((500.., _)) | Err(NoAnswer) => Err(silent()),
            Ok((status, answer)) => Err(self.refused(status, &answer)),
        }
    }

    /// Issue `number`, which is no pull request.
    fn issue(&self, gh: &HttpGh, number: u64) -> Result<Value, CoordinatorCallError> {
        let issue = self.read(gh, number, "")?;
        if issue.get("pull_request").is_some() {
            let why = format!("number {number} of {} is a pull request", self.repo);
            return Err(refusal("not_found", why));
        }
        Ok(issue)
    }
}

/// Serve `tool`, one of the four issue tools, for the coordinator whose session is `session`, from
/// GitHub's API at `base`. `args` are masked already: what the user is shown is what is sent.
/// **Blocking.**
pub fn serve(
    coordination: &CoordinationService,
    base: &str,
    session: &str,
    tool: &str,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    let args: Value =
        serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))?;
    let target = Target::of(coordination, session, tool, &args)?;
    let gh = HttpGh::new(base, target.token.1.clone());
    match tool {
        "list_issues" => list(&target, gh, &args),
        "get_issue" => get(&target, &gh, number(&args)?),
        _ => write(coordination, &target, &gh, &args, &Write::of(tool, &args)?),
    }
    .map(|answer| answer.to_string())
}

fn list(target: &Target, gh: HttpGh, args: &Value) -> Result<Value, CoordinatorCallError> {
    let search = match &args["search"] {
        Value::Null => None,
        Value::String(text) => Some(plain_words(text)),
        _ => return Err(refusal("invalid_argument", "search must be one string")),
    };
    let source = GhCli::over(std::sync::Arc::new(gh));
    let found = micold_daemon::trackers::github_reads::open_issues(
        &source,
        &target.repo,
        search.as_deref(),
    );
    let (issues, total_open, complete) = found.map_err(|error| {
        let (repo, token) = (&target.repo, &target.token.0);
        match error {
            IssueLoadError::NotSignedIn
            | IssueLoadError::CredentialsRefused
            | IssueLoadError::NoAccess => refusal(
                "github_refused",
                format!("GitHub does not show {repo} to token \"{token}\""),
            ),
            error => {
                tracing::warn!(%repo, ?error, "issues not listed");
                let why = format!("GitHub did not answer about {repo}, or limits the requests");
                refusal("github_unavailable", why)
            }
        }
    })?;
    let rows: Vec<Value> = issues
        .iter()
        .map(|issue| {
            json!({"number": issue.number(), "title": issue.title(), "labels": issue.labels(),
                "reporter": issue.reporter(), "updated_at": issue.updated_at()})
        })
        .collect();
    Ok(
        json!({"repository": target.label, "issues": rows, "total_open": total_open,
        "complete": complete}),
    )
}

/// The words of a search, each that could be more than a word in quotes: GitHub reads another
/// repository for `repo:other/one`, and the coordinator may read those of its projects only.
fn plain_words(text: &str) -> String {
    let plain = |word: &str| {
        let bare = word
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./#'".contains(c));
        bare && !word.starts_with('-') && !["AND", "OR", "NOT"].contains(&word)
    };
    let text = text.replace('"', " ");
    let words = text.split_whitespace().map(|word| {
        if plain(word) {
            word.to_owned()
        } else {
            format!("\"{word}\"")
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn get(target: &Target, gh: &HttpGh, number: u64) -> Result<Value, CoordinatorCallError> {
    let issue = target.issue(gh, number)?;
    let total = issue["comments"].as_u64().unwrap_or_default();
    let mut comments = Vec::new();
    // The last hundred are on the last page and, unless it is full, on the one before.
    let last = total.div_ceil(COMMENTS);
    let first = if total % COMMENTS == 0 {
        last
    } else {
        last.saturating_sub(1).max(1)
    };
    if total > 0 {
        for page in first..=last {
            let rest = format!("/comments?per_page={COMMENTS}&page={page}");
            let read = target.read(gh, number, &rest)?;
            comments.extend(read.as_array().cloned().unwrap_or_default());
        }
    }
    let mut kept = Vec::new();
    let mut bytes = 0;
    for comment in comments.iter().rev().take(COMMENTS as usize) {
        let row = json!({"author": comment["user"]["login"], "created_at": comment["created_at"],
            "body": comment["body"]});
        bytes += row.to_string().len();
        if bytes > COMMENT_BYTES {
            break;
        }
        kept.push(row);
    }
    kept.reverse();
    let labels: Vec<&str> = issue["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|label| label["name"].as_str().or_else(|| label.as_str()))
        .collect();
    Ok(
        json!({"repository": target.label, "number": number, "title": issue["title"],
        "body": issue["body"].as_str().unwrap_or_default(), "state": issue["state"],
        "labels": labels, "url": issue["html_url"], "comments": kept,
        "comments_total": total.max(comments.len() as u64)}),
    )
}

/// Files the issue or makes the comment, or answers with the draft to ask the user about.
fn write(
    coordination: &CoordinationService,
    target: &Target,
    gh: &HttpGh,
    args: &Value,
    write: &Write<'_>,
) -> Result<Value, CoordinatorCallError> {
    let (store, writer) = (&coordination.issue_writes, &target.writer);
    let (repository, hash) = (target.repo.to_string(), write.hash(&target.repo));
    if args["heard"] == json!(true) {
        // The daemon has the answer to this write: the next one like it is another write.
        store.answered(writer, &hash).map_err(internal)?;
        return Ok(json!({}));
    }
    // Marked until the user allowed this very draft and the daemon had GitHub's answer to it. One
    // that is marked already was asked about, or is under way, or its answer may be lost.
    if args["allowed"] == json!(true) {
        store
            .approve(writer, &repository, coordination.now())
            .map_err(internal)?;
        store
            .sending(writer, &hash, coordination.now())
            .map_err(internal)?;
    } else {
        // Read first, so that a number that is no issue is never asked about.
        let title = match write.number {
            Some(number) => target.issue(gh, number)?["title"].clone(),
            None => json!(write.title),
        };
        // The daemon says when its user did not allow the draft, or it had no answer.
        let asked = args["unanswered"] == json!(true);
        let new = store
            .sending(writer, &hash, coordination.now())
            .map_err(internal)?;
        let covered = new && !asked && store.approved(writer, &repository).map_err(internal)?;
        if !covered {
            let draft = IssueDraft {
                repository,
                number: write.number,
                title: title.as_str().unwrap_or_default().to_owned(),
                body: write.body.to_owned(),
            };
            return Ok(json!({ "confirm": draft }));
        }
    }
    let (path, body) = match write.number {
        Some(number) => (
            target.path(&format!("/{number}/comments")),
            json!({ "body": write.body }),
        ),
        None => (
            target.path(""),
            json!({"title": write.title, "body": write.body}),
        ),
    };
    let answer = gh.send("POST", &path, Some(&body));
    let actor = format!("coordinator:{}", writer.coordinator);
    let audit = |action: &str, number: Option<u64>| {
        let number = number.map(|n| format!("#{n}")).unwrap_or_default();
        let detail = format!("{} {}{number}", target.project, target.label);
        coordination.audit(&actor, action, &target.token.0, &detail);
    };
    let made = match &answer {
        Ok((200..=299, made)) => {
            let number = write.number.or_else(|| made["number"].as_u64());
            number.map(|number| (number, made["html_url"].clone()))
        }
        Ok((status, body)) if *status < 500 => {
            store.answered(writer, &hash).map_err(internal)?;
            return Err(target.refused(*status, body));
        }
        _ => None,
    };
    let Some((number, url)) = made else {
        audit(UNKNOWN, write.number);
        let why = format!(
            "GitHub did not say what became of it: it may be on {} or not. Look before you repeat \
             the call; the user is asked again",
            target.repo
        );
        return Err(refusal("issue_unknown", why));
    };
    let action = if write.number.is_some() {
        COMMENTED
    } else {
        CREATED
    };
    audit(action, Some(number));
    Ok(json!({"repository": target.label, "number": number, "url": url}))
}
