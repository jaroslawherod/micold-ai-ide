//! A fake Jira Cloud for the kind e2e (#2341 M2, research R10; tests only, never in a release
//! image), served by the `micold-fake-github` binary beside the fake GitHub: the orchestrator reads
//! it through `MICOLD_JIRA_API_URL`. Every request is logged in the fake GitHub's request log, so
//! `GET /__requests` counts it ([`is_jira_path`] tells its rows apart).
//!
//! - `POST /rest/api/3/search/jql` (what `jira_reads::JiraCloud` sends): the open issues of the
//!   project the JQL's `project = "KEY"` clause names, `KEY-2` then `KEY-1`, on one last page.
//! - `GET /rest/api/3/issue/<KEY>-<n>`: that issue, for `n` 1 or 2; any other is 404.
//!
//! Basic authentication as Jira Cloud takes it (`email:token`): a token starting with `fake-good`
//! is accepted, one named `fake-<status>` gets that status, and any other, or none, gets 401.

use serde_json::Value;

/// Where every issue search goes.
pub const SEARCH_PATH: &str = "/rest/api/3/search/jql";

/// Whether a request on `path` is one for the fake Jira.
pub fn is_jira_path(path: &str) -> bool {
    path == SEARCH_PATH || path.starts_with(ISSUE_PREFIX)
}

const ISSUE_PREFIX: &str = "/rest/api/3/issue/";

/// The status a token asks for: 200 for `fake-good*`, the number of `fake-<status>`, else 401.
fn token_status(authorization: &str) -> u16 {
    let Some(token) = authorization
        .strip_prefix("Basic ")
        .and_then(|_| crate::trackers::fake_github::git_token(authorization))
    else {
        return 401;
    };
    if token.starts_with("fake-good") {
        return 200;
    }
    token
        .strip_prefix("fake-")
        .and_then(|status| status.parse().ok())
        .filter(|status| (400..600).contains(status))
        .unwrap_or(401)
}

/// The project key of the JQL's `project = "KEY"` clause.
fn jql_project(jql: &str) -> Option<&str> {
    let after = jql.split_once("project = \"")?.1;
    after.split_once('"').map(|(key, _)| key)
}

fn issue(key: &str, n: u32) -> Value {
    serde_json::json!({
        "id": format!("1000{n}"),
        "key": format!("{key}-{n}"),
        "fields": {
            "summary": format!("Fake Jira issue {key}-{n}"),
            "labels": [],
            "description": null,
            "reporter": {"displayName": "Fake Reporter"},
            "issuetype": {"name": "Task"},
            "status": {"name": "To Do", "statusCategory": {"key": "new"}},
            "updated": format!("2026-01-0{n}T10:00:00.000+0000"),
        },
    })
}

/// The status and JSON body the fake Jira answers.
pub(crate) fn respond(method: &str, path: &str, authorization: &str, body: &[u8]) -> (u16, Value) {
    let status = token_status(authorization);
    if status != 200 {
        return (
            status,
            serde_json::json!({"errorMessages": [format!("fake jira: {status}")]}),
        );
    }
    if method == "POST" && path == SEARCH_PATH {
        let request: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let key = request["jql"]
            .as_str()
            .and_then(jql_project)
            .unwrap_or("APP");
        return (
            200,
            serde_json::json!({"issues": [issue(key, 2), issue(key, 1)], "isLast": true}),
        );
    }
    if method == "GET" {
        if let Some((key, n)) = path
            .strip_prefix(ISSUE_PREFIX)
            .and_then(|id| id.rsplit_once('-'))
            .and_then(|(key, n)| Some((key, n.parse::<u32>().ok()?)))
            .filter(|(_, n)| matches!(n, 1 | 2))
        {
            return (200, issue(key, n));
        }
    }
    (
        404,
        serde_json::json!({"errorMessages": ["fake jira: not found"]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::cluster::{http_get_with, http_post, HttpReply};
    use crate::trackers::fake_github::{start, Running};
    use base64::Engine as _;
    use std::net::SocketAddr;

    const LIST_JQL: &str = "project = \"APP\" AND statusCategory != Done ORDER BY updated DESC";

    fn basic(token: &str) -> String {
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(format!("dev@acme.test:{token}"));
        format!("Basic {encoded}")
    }

    fn stand() -> (tempfile::TempDir, Running, SocketAddr) {
        let dir = tempfile::tempdir().unwrap();
        let forge = start(dir.path(), false);
        let addr = forge
            .base
            .trim_start_matches("http://")
            .parse()
            .expect("an address");
        (dir, forge, addr)
    }

    /// The search `JiraCloud` posts for a listing, with `authorization`.
    fn search(addr: SocketAddr, authorization: &str) -> HttpReply {
        let body = serde_json::json!({"jql": LIST_JQL, "fields": ["summary", "status"],
            "maxResults": 100});
        let mut headers = vec![
            ("Accept", "application/json"),
            ("Content-Type", "application/json"),
        ];
        if !authorization.is_empty() {
            headers.push(("Authorization", authorization));
        }
        http_post(addr, SEARCH_PATH, &headers, &body.to_string()).expect("the fake answers")
    }

    fn json(reply: &HttpReply) -> Value {
        serde_json::from_str(&reply.body).unwrap_or_else(|e| panic!("{e}: {}", reply.body))
    }

    #[test]
    fn a_search_with_a_good_token_answers_the_open_issues_of_the_jql_project() {
        let (_dir, _forge, addr) = stand();
        let reply = search(addr, &basic("fake-good-jira"));
        assert_eq!(reply.status, 200, "{}", reply.body);
        let page = json(&reply);
        let keys: Vec<&str> = page["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .filter_map(|i| i["key"].as_str())
            .collect();
        assert_eq!(keys, ["APP-2", "APP-1"]);
        assert_eq!(page["isLast"], true);
        let first = &page["issues"][0]["fields"];
        assert!(first["summary"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(first["status"]["statusCategory"]["key"], "new");
        assert!(first["updated"].is_string() && first["issuetype"]["name"].is_string());
    }

    #[test]
    fn a_search_without_a_good_token_is_refused_with_its_status() {
        let (_dir, _forge, addr) = stand();
        assert_eq!(search(addr, "").status, 401);
        assert_eq!(search(addr, &basic("wrong")).status, 401);
        assert_eq!(search(addr, &basic("fake-403")).status, 403);
    }

    #[test]
    fn an_issue_is_read_by_its_key_and_an_unknown_key_is_not_found() {
        let (_dir, _forge, addr) = stand();
        let auth = basic("fake-good-jira");
        let headers = [("Authorization", auth.as_str())];
        let reply = http_get_with(addr, "/rest/api/3/issue/APP-1", &headers).expect("answers");
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert_eq!(json(&reply)["key"], "APP-1");
        let missing = http_get_with(addr, "/rest/api/3/issue/APP-99", &headers).expect("answers");
        assert_eq!(missing.status, 404);
    }

    #[test]
    fn every_jira_request_is_counted_in_the_request_log() {
        let (_dir, forge, addr) = stand();
        search(addr, &basic("fake-good-jira"));
        search(addr, "");
        let jira: Vec<_> = forge
            .requests()
            .into_iter()
            .filter(|seen| is_jira_path(&seen.path))
            .collect();
        assert_eq!(jira.len(), 2);
        assert!(jira
            .iter()
            .all(|s| s.method == "POST" && s.path == SEARCH_PATH));
        assert!(!is_jira_path("/graphql") && !is_jira_path("/repos/octo/repo/issues"));
    }
}
