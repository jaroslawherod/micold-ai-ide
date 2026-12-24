//! What the board reads and writes on GitHub (#2814, research R7): an issue's labels, the comment
//! that carries a task's plan, and the ready mark, merge and closing of a pull request. One small interface, so the rules are tested without GitHub.

use std::time::Duration;

use micold_core::github::GithubRepo;
use micold_core::orchestrator::pr_monitor::{parse_read, read_query, CiReason, PrRead, PrTarget};
use serde_json::{json, Value};

/// How long one request may take.
pub const TIMEOUT: Duration = Duration::from_secs(30);
/// The most comments of an issue the marker is looked for in, in pages of 100.
const MAX_PAGES: u32 = 30;

/// GitHub gave no answer to a request: it may have acted on it or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoAnswer;

/// One REST request with the project's token: the status and the JSON body.
pub trait GhRest {
    /// Sends `method` to `path` (no leading slash), with `body` when there is one.
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Value), NoAnswer>;
}

/// Why GitHub did not answer a request, by its status.
pub(super) fn reason(status: u16, body: &Value) -> CiReason {
    let limited = body["message"]
        .as_str()
        .is_some_and(|m| m.to_lowercase().contains("rate limit"));
    match status {
        429 => CiReason::RateLimited,
        403 if limited => CiReason::RateLimited,
        401 => CiReason::TokenRefused,
        403 | 404 | 410 => CiReason::NoAccess,
        _ => CiReason::Unavailable,
    }
}

fn answered(
    gh: &dyn GhRest,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<Value, CiReason> {
    match gh.send(method, path, body) {
        Ok((200..=299, value)) => Ok(value),
        Ok((status, value)) => Err(reason(status, &value)),
        Err(NoAnswer) => Err(CiReason::Unavailable),
    }
}

/// The repository as the token sees it; its `permissions` say what the token's user may do there.
pub fn repository(gh: &dyn GhRest, repo: &GithubRepo) -> Result<Value, CiReason> {
    let path = format!("repos/{}/{}", repo.owner(), repo.name());
    answered(gh, "GET", &path, None)
}

/// The labels of issue `number`.
pub fn labels(gh: &dyn GhRest, repo: &GithubRepo, number: u64) -> Result<Vec<String>, CiReason> {
    let path = format!("repos/{}/{}/issues/{number}", repo.owner(), repo.name());
    let issue = answered(gh, "GET", &path, None)?;
    Ok(issue["labels"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|l| l["name"].as_str().or_else(|| l.as_str()))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default())
}

/// Puts `body`, which holds `marker`, on issue `number` as one comment: edits `known` or the one
/// that holds the marker, else adds it. The comment's id.
pub fn put_comment(
    gh: &dyn GhRest,
    repo: &GithubRepo,
    number: u64,
    known: Option<&str>,
    marker: &str,
    body: &str,
) -> Result<String, CiReason> {
    let base = format!("repos/{}/{}/issues", repo.owner(), repo.name());
    let content = json!({ "body": body });
    let edit = |id: &str| {
        answered(
            gh,
            "PATCH",
            &format!("{base}/comments/{id}"),
            Some(&content),
        )
    };
    if let Some(id) = known {
        match gh.send("PATCH", &format!("{base}/comments/{id}"), Some(&content)) {
            Ok((200..=299, _)) => return Ok(id.to_owned()),
            // Deleted by hand: look for it, then add it again.
            Ok((404 | 410, _)) => {}
            Ok((status, value)) => return Err(reason(status, &value)),
            Err(NoAnswer) => return Err(CiReason::Unavailable),
        }
    }
    // A post whose answer was lost is found by its marker and not repeated.
    for page in 1..=MAX_PAGES {
        let path = format!("{base}/{number}/comments?per_page=100&page={page}");
        let comments = answered(gh, "GET", &path, None)?;
        let comments = comments.as_array().cloned().unwrap_or_default();
        let found = comments
            .iter()
            .find(|c| c["body"].as_str().is_some_and(|b| b.contains(marker)))
            .and_then(|c| c["id"].as_u64());
        if let Some(id) = found {
            let id = id.to_string();
            return edit(&id).map(|_| id);
        }
        if comments.len() < 100 {
            break;
        }
    }
    let made = answered(
        gh,
        "POST",
        &format!("{base}/{number}/comments"),
        Some(&content),
    )?;
    made["id"]
        .as_u64()
        .map(|id| id.to_string())
        .ok_or(CiReason::Unavailable)
}

/// A pull request as the one read of the merge gate sees it: the poller's query, for one.
pub fn read_pull(gh: &dyn GhRest, repo: &GithubRepo, number: u64) -> PrRead {
    let target = PrTarget {
        owner: repo.owner().to_owned(),
        name: repo.name().to_owned(),
        number,
    };
    let query = json!({ "query": read_query(&[target]) });
    match answered(gh, "POST", "graphql", Some(&query)) {
        Ok(body) if body["data"].is_object() => parse_read(&body["data"], 0),
        Ok(body) => PrRead::Unreadable(graphql_reason(&body)),
        Err(reason) => PrRead::Unreadable(reason),
    }
}

/// Why GitHub answered a GraphQL request with errors alone.
fn graphql_reason(body: &Value) -> CiReason {
    match body["errors"][0]["type"].as_str() {
        Some("RATE_LIMITED") => CiReason::RateLimited,
        Some("NOT_FOUND" | "FORBIDDEN") => CiReason::NoAccess,
        _ => CiReason::Unavailable,
    }
}

/// Makes the draft `number` ready for review (FR-056); one that is ready gets no call. Whether it
/// was a draft, or GitHub's reason.
pub fn mark_ready(gh: &dyn GhRest, repo: &GithubRepo, number: u64) -> Result<bool, String> {
    let ask = |query: String, variables: Value| {
        let body = json!({ "query": query, "variables": variables });
        let body =
            answered(gh, "POST", "graphql", Some(&body)).map_err(|r| r.as_str().to_owned())?;
        match body["errors"][0]["message"].as_str() {
            Some(message) => Err(message.to_owned()),
            None => Ok(body),
        }
    };
    let read = ask(
        "query($owner: String!, $name: String!, $number: Int!) { repository(owner: $owner, \
         name: $name) { pullRequest(number: $number) { id isDraft } } }"
            .to_owned(),
        json!({ "owner": repo.owner(), "name": repo.name(), "number": number }),
    )?;
    let pr = &read["data"]["repository"]["pullRequest"];
    match (pr["id"].as_str(), pr["isDraft"].as_bool()) {
        (Some(_), Some(false)) => Ok(false),
        (Some(id), Some(true)) => ask(
            "mutation($id: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $id }) \
             { pullRequest { isDraft } } }"
                .to_owned(),
            json!({ "id": id }),
        )
        .map(|_| true),
        _ => Err(CiReason::Unavailable.as_str().to_owned()),
    }
}

/// The merge method the repository allows: squash, else a merge commit, else rebase (FR-043). A
/// token that may not read the settings leaves squash.
pub fn merge_method(gh: &dyn GhRest, repo: &GithubRepo) -> Result<&'static str, CiReason> {
    let path = format!("repos/{}/{}", repo.owner(), repo.name());
    let settings = answered(gh, "GET", &path, None)?;
    let allows = |key: &str| settings[key].as_bool().unwrap_or(false);
    Ok(if allows("allow_squash_merge") {
        "squash"
    } else if allows("allow_merge_commit") {
        "merge"
    } else if allows("allow_rebase_merge") {
        "rebase"
    } else {
        "squash"
    })
}

/// What GitHub answered a request to merge or close.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// None went out, and why.
    Unsent(String),
    /// It may have acted on it or not, or asks to try later: its words, or what failed.
    Unknown(String),
    /// It says it did.
    Accepted,
    /// It refused, in its words.
    Refused(String),
}

fn sent(answer: Result<(u16, Value), NoAnswer>) -> Sent {
    let (status, body) = match answer {
        Ok((200..=299, _)) => return Sent::Accepted,
        Ok(answer) => answer,
        Err(NoAnswer) => return Sent::Unknown(CiReason::Unavailable.as_str().to_owned()),
    };
    let message = body["message"].as_str().unwrap_or_default();
    let words = words(status, message);
    // GitHub's words for a base another merge just moved: it asks for the same request again.
    let again = message.contains("Base branch was modified");
    if status >= 500 || again || reason(status, &body) == CiReason::RateLimited {
        return Sent::Unknown(words);
    }
    Sent::Refused(words)
}

pub(super) fn words(status: u16, message: &str) -> String {
    if message.is_empty() {
        return format!("HTTP {status}");
    }
    message.chars().take(300).collect()
}

/// Asks GitHub to merge `number` at exactly `head`; it refuses any other head itself.
pub fn merge(gh: &dyn GhRest, repo: &GithubRepo, number: u64, head: &str, method: &str) -> Sent {
    let path = format!(
        "repos/{}/{}/pulls/{number}/merge",
        repo.owner(),
        repo.name()
    );
    let body = json!({ "sha": head, "merge_method": method });
    sent(gh.send("PUT", &path, Some(&body)))
}

/// Closes `number` unmerged; its branch stays (FR-045). A token that may not is no answer about the
/// pull request: nobody else closes it, so it is asked again.
pub fn close(gh: &dyn GhRest, repo: &GithubRepo, number: u64) -> Sent {
    let path = format!("repos/{}/{}/pulls/{number}", repo.owner(), repo.name());
    let answer = gh.send("PATCH", &path, Some(&json!({ "state": "closed" })));
    let no_access = matches!(answer, Ok((401 | 403 | 404, _)));
    match sent(answer) {
        Sent::Refused(words) if no_access => Sent::Unknown(words),
        sent => sent,
    }
}
