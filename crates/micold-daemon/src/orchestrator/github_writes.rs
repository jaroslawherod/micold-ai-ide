//! What the board reads and writes on a GitHub issue (#2814, research R7): its labels, and the
//! comment that carries a task's plan. One small interface, so the rules are tested without GitHub.

use std::time::Duration;

use micold_core::github::GithubRepo;
use micold_core::orchestrator::pr_monitor::CiReason;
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
fn reason(status: u16, body: &Value) -> CiReason {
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
