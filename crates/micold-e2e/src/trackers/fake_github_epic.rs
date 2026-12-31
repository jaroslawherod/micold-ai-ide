//! What GitHub's REST answers about an epic (#3062 US8): all issues of a repository since a time,
//! sub-issues, blocked-by links, an issue's parent and its timeline.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use serde_json::{json, Value};

use super::fake_github::{issue_read, issues_of, Reply, Request};

/// An issue's id is its number past this: a link names the id, a path the number.
pub(super) const ID_BASE: u64 = 9_000_000;

/// The links between issues: the repository, the path's kind, from and to.
static LINKS: Mutex<BTreeSet<(String, &'static str, u64, u64)>> = Mutex::new(BTreeSet::new());
/// The merged pull requests that name an issue: the repository, the issue and the pull request.
static REFERENCES: Mutex<BTreeSet<(String, u64, u64)>> = Mutex::new(BTreeSet::new());

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From now on the timeline of `issue` says that the merged pull request `pr` names it.
pub(super) fn references(repo: &str, issue: u64, pr: u64) {
    lock(&REFERENCES).insert((repo.to_owned(), issue, pr));
}

/// The page of `rows` that the query asks for.
fn page(rows: Vec<Value>, query: &str) -> Reply {
    let asked = |key: &str, default: usize| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
            .unwrap_or(default)
    };
    let (size, page) = (asked("per_page", 30), asked("page", 1).max(1));
    let rows = rows.into_iter().skip((page - 1) * size).take(size);
    Reply::json(200, &Value::Array(rows.collect()))
}

/// The requests about an epic; `None` for any other request.
pub(super) fn epic_request(request: &Request) -> Option<Reply> {
    let rest = request.path().strip_prefix("/repos/")?;
    let (repo, rest) = rest.split_once("/issues")?;
    let get = request.method == "GET";
    if rest.is_empty() {
        // The list since a time: all issues, the closed ones too.
        let since = request.query().split('&').any(|p| p.starts_with("since="));
        return (get && since).then(|| {
            let numbers = issues_of(repo).into_iter();
            let rows = numbers.map(|number| issue_read(repo, number)).collect();
            page(rows, request.query())
        });
    }
    let (number, kind) = rest.strip_prefix('/')?.split_once('/')?;
    let number: u64 = number.parse().ok()?;
    let (kind, id) = match kind {
        "sub_issues" => ("sub_issues", "sub_issue_id"),
        "dependencies/blocked_by" => ("blocked_by", "issue_id"),
        "parent" if get => {
            let parent = lock(&LINKS)
                .iter()
                .find(|(of, kind, _, to)| of == repo && *kind == "sub_issues" && *to == number)
                .map(|link| link.2);
            return Some(match parent {
                Some(parent) => Reply::json(200, &issue_read(repo, parent)),
                None => Reply::json(404, &json!({"message": "Not Found"})),
            });
        }
        "timeline" if get => {
            let merged = |pr: u64| {
                json!({"event": "cross-referenced", "source": {"issue": {"number": pr,
                    "pull_request": {"merged_at": "2026-12-01T12:00:00Z"}}}})
            };
            let rows = lock(&REFERENCES)
                .iter()
                .filter(|(of, issue, _)| of == repo && *issue == number)
                .map(|reference| merged(reference.2))
                .collect();
            return Some(page(rows, request.query()));
        }
        _ => return None,
    };
    if get {
        let linked: Vec<u64> = lock(&LINKS)
            .iter()
            .filter(|(of, k, from, _)| of == repo && *k == kind && *from == number)
            .map(|link| link.3)
            .collect();
        let rows = linked.into_iter().map(|to| issue_read(repo, to)).collect();
        return Some(page(rows, request.query()));
    }
    if request.method != "POST" {
        return None;
    }
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let to = body[id].as_u64().and_then(|id| id.checked_sub(ID_BASE));
    let new = to.is_some_and(|to| lock(&LINKS).insert((repo.to_owned(), kind, number, to)));
    Some(if new {
        Reply::json(201, &issue_read(repo, number))
    } else {
        Reply::json(422, &json!({"message": "Validation Failed"}))
    })
}
