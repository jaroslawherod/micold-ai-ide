//! #2126 T016 (US6, FR-018): with the GitHub token store, the orchestrator reads GitHub itself for
//! the web client, over HTTP with the project's token, from a loopback fake GitHub. The daemon has
//! no GitHub source (no `gh`), so a read relayed to it would be refused `gh_missing`.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use micold_daemon::orchestrator::ws::ApiOptions;
use micold_daemon::state::DaemonState;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_github::ask;
use crate::ws_session_control::project_and_root;
use crate::ws_support::{fast, Api, Ws};

/// The token the fake answers; any other value gets the status its name says (`tok-401`, ...).
const GOOD: &str = "tok-good-value";

const DIFF: &str = "diff --git a/src/z.rs b/src/z.rs\n\
index 1111111..2222222 100644\n\
--- a/src/z.rs\n\
+++ b/src/z.rs\n\
@@ -1 +1,2 @@\n\
-old\n\
+new\n\
+more\n";

/// A loopback GitHub: GraphQL for issues and pull requests, REST for a pull request's diff. It
/// records the `Authorization` header of every request.
struct FakeGithub {
    base: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl FakeGithub {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (head, body) = request(&mut stream);
                let auth = header(&head, "authorization").unwrap_or_default();
                log.lock().unwrap().push(auth.clone());
                let (status, answer) = answer(&head, &body, &auth);
                let reason = if status == 200 { "OK" } else { "Refused" };
                let reply = format!(
                    "HTTP/1.1 {status} {reason}\r\ncontent-length: {}\r\n\
                     x-ratelimit-remaining: 4000\r\nconnection: close\r\n\r\n{answer}",
                    answer.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        Self { base, seen }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn request(stream: &mut std::net::TcpStream) -> (String, String) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let length = header(&head, "content-length")
        .and_then(|l| l.parse().ok())
        .unwrap_or(0usize);
    let mut body = vec![0u8; length];
    let _ = stream.read_exact(&mut body);
    (head, String::from_utf8_lossy(&body).into_owned())
}

fn header(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name)
            .then(|| value.trim().to_owned())
    })
}

/// The status and body for one request.
fn answer(head: &str, body: &str, auth: &str) -> (u16, String) {
    let token = auth.strip_prefix("Bearer ").unwrap_or_default();
    if token != GOOD {
        let status = token
            .strip_prefix("tok-")
            .and_then(|s| s.parse().ok())
            .unwrap_or(401);
        return (status, json!({"message":"refused"}).to_string());
    }
    let line = head.lines().next().unwrap_or_default();
    if line.starts_with("GET /repos/octo/repo/pulls/30 ") {
        return (200, DIFF.to_owned());
    }
    if !line.starts_with("POST /graphql ") {
        return (404, json!({"message":"Not Found"}).to_string());
    }
    let query: Value = serde_json::from_str(body).unwrap_or_default();
    let text = query["query"].as_str().unwrap_or_default();
    let data = if text.contains("issues(") {
        json!({"repository":{"issues":{"totalCount":2,
            "pageInfo":{"hasNextPage":false,"endCursor":null},
            "nodes":[issue(12, "Login fails"), issue(7, "Slow start")]}}})
    } else if text.contains("issue(number") {
        json!({"repository":{"issue":{"number":12,"title":"Login fails","state":"CLOSED",
            "labels":{"nodes":[]},"bodyText":""}}})
    } else if text.contains("o0: pullRequests") {
        let pr = pull_request();
        json!({"repository":{"o0":{"nodes":[pr]},"r0":{"nodes":[pr]},"m0":{"nodes":[]}},
            "rateLimit":{"remaining":4000,"resetAt":"2026-12-04T10:00:00Z"}})
    } else if text.contains("p0: pullRequests") {
        let mut pr = pull_request();
        pr["baseRefName"] = json!("main");
        pr["headRefName"] = json!("fix/12_login");
        json!({"repository":{"defaultBranchRef":{"name":"main"},"p0":{"nodes":[pr]}},
            "rateLimit":{"remaining":4000,"resetAt":"2026-12-04T10:00:00Z"}})
    } else {
        return (
            200,
            json!({"errors":[{"message":"unknown query"}]}).to_string(),
        );
    };
    (200, json!({ "data": data }).to_string())
}

fn issue(number: u64, title: &str) -> Value {
    json!({"number":number,"title":title,"updatedAt":"2026-12-01T10:00:00Z",
        "labels":{"nodes":[{"name":"bug"}]},"author":{"login":"octo"}})
}

fn pull_request() -> Value {
    json!({"number":30,"title":"Fix login","url":"https://github.com/octo/repo/pull/30",
        "state":"OPEN","isDraft":true,"createdAt":"2026-12-01T10:00:00Z",
        "isCrossRepository":false,"headRefOid":"abc","reviewDecision":"REVIEW_REQUIRED",
        "mergeable":"MERGEABLE","commits":{"nodes":[]}})
}

/// An orchestrator with the token store reading `fake`, and daemon `d1` with no GitHub source,
/// linked with a repository whose `origin` is `octo/repo` and pull request status on.
async fn linked(dir: &std::path::Path, fake: &FakeGithub) -> (Api, crate::linked_daemon::Daemon) {
    linked_with(
        dir,
        fake,
        &[("origin", "https://github.com/octo/repo.git")],
        |_| {},
    )
    .await
}

/// [`linked`] with the repository's `remotes`, and `setup` run on the daemon.
async fn linked_with(
    dir: &std::path::Path,
    fake: &FakeGithub,
    remotes: &[(&str, &str)],
    setup: impl FnOnce(&DaemonState),
) -> (Api, crate::linked_daemon::Daemon) {
    init_repo(dir);
    for (remote, url) in remotes {
        git(dir, &["remote", "add", remote, url]);
    }
    let options = ApiOptions {
        github_api: fake.base.clone(),
        ..fast()
    };
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let daemon = api
        .daemon_with("d1", catalog(dir, vec![]), |state: &DaemonState| {
            state.set_pr_status_enabled(true).unwrap();
            // No `gh` on this daemon, whatever the host has: a read relayed to it is refused.
            state.set_github_source(|_| None);
            setup(state);
        })
        .await;
    (api, daemon)
}

/// Token `name` with `value`, declared for `owner`: its id.
async fn add_token(ws: &mut Ws, id: u64, name: &str, value: &str, owner: &str) -> String {
    let added = ws
        .ask(json!({"id":id,"type":"add_github_token","name":name,"value":value,"owner":owner}))
        .await;
    let tokens = added["tokens"].as_array().expect("a token list");
    let row = tokens.iter().find(|t| t["name"] == name).expect("added");
    row["id"].as_str().unwrap().to_owned()
}

async fn replace_token(ws: &mut Ws, id: u64, token: &str, value: &str, owner: &str) {
    let replaced = ws
        .ask(
            json!({"id":id,"type":"replace_github_token","token":token,"value":value,
            "owner":owner}),
        )
        .await;
    assert_eq!(replaced["type"], "github_token_list", "{replaced}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_five_reads_are_answered_from_github_with_the_projects_token() {
    let fake = FakeGithub::start();
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path(), &fake).await;
    let mut ws = api.client().await;
    add_token(&mut ws, 1, "work", GOOD, "octo").await;
    add_token(&mut ws, 2, "other", "tok-401", "someone-else").await;
    let (project, _root) = project_and_root(&mut ws).await;

    let listed = ask(&mut ws, 3, "list_issues", &project, json!({})).await;
    assert_eq!(listed["type"], "issues", "{listed}");
    assert_eq!(listed["total_open"], 2, "{listed}");
    assert_eq!(
        listed["issues"][0],
        json!({"number":12,"title":"Login fails","labels":["bug"],
               "updated_at":"2026-12-01T10:00:00Z","author":"octo"}),
        "{listed}"
    );

    let created = ask(
        &mut ws,
        4,
        "create_worktree",
        &project,
        json!({"branch":"fix/12_login","from":"new"}),
    )
    .await;
    let location = created["location"].as_str().expect("a location").to_owned();

    let reviewed = ask(&mut ws, 5, "review_status", &project, json!({})).await;
    assert_eq!(reviewed["type"], "review_status", "{reviewed}");
    assert_eq!(
        reviewed["rows"][0]["pull_request"]["number"], 30,
        "{reviewed}"
    );
    assert_eq!(
        reviewed["rows"][0]["issue"],
        json!({"number":12,"open":false}),
        "{reviewed}"
    );

    let changes = ask(&mut ws, 6, "list_pr_changes", &project, json!({"pr":30})).await;
    assert_eq!(changes["type"], "pr_change_list", "{changes}");
    assert_eq!(changes["files"][0]["path"], "src/z.rs", "{changes}");

    let diff = ask(
        &mut ws,
        7,
        "pr_file_diff",
        &project,
        json!({"location":location,"pr":30,"path":"src/z.rs","force_large":false}),
    )
    .await;
    assert_eq!(diff["type"], "pr_file_diff", "{diff}");
    assert_eq!(diff["pr"]["head_commit"], "abc", "{diff}");

    let seen = fake.seen();
    assert!(!seen.is_empty(), "the orchestrator asked GitHub");
    assert!(
        seen.iter().all(|auth| *auth == format!("Bearer {GOOD}")),
        "every read carried the project's token: {seen:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn each_refusal_names_the_token_and_never_its_value() {
    let fake = FakeGithub::start();
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path(), &fake).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;

    let none = ask(&mut ws, 1, "list_issues", &project, json!({})).await;
    assert_eq!(none["reason"], "no_github_token", "{none}");

    let work = add_token(&mut ws, 2, "work", GOOD, "octo").await;
    for (id, status, reason) in [
        (10, 401, "token_refused"),
        (20, 403, "no_access"),
        (30, 404, "no_access"),
        (40, 429, "rate_limited"),
    ] {
        let value = format!("tok-{status}");
        replace_token(&mut ws, id, &work, &value, "octo").await;
        let refused = ask(&mut ws, id + 1, "list_issues", &project, json!({})).await;
        assert_eq!(refused["reason"], reason, "HTTP {status}: {refused}");
        let message = refused["message"].as_str().unwrap_or_default();
        assert!(message.contains("\"work\""), "names the token: {refused}");
        assert!(!message.contains(&value), "never its value: {refused}");
    }

    add_token(&mut ws, 50, "work-2", GOOD, "OCTO").await;
    let ambiguous = ask(&mut ws, 51, "list_issues", &project, json!({})).await;
    assert_eq!(ambiguous["reason"], "github_token_ambiguous", "{ambiguous}");
}

/// A repository's remotes, its `micold.projectId` and an SSH alias of github.com the daemon knows.
type Case<'a> = (&'a [(&'a str, &'a str)], Option<&'a str>, Option<&'a str>);

/// #2126 review A F1: the orchestrator reads the repository the daemon would read, not one parsed
/// from the project's identity: a `micold.projectId` override, an SSH alias of github.com, and an
/// `origin` off GitHub beside a GitHub remote all read `octo/repo`.
#[tokio::test(flavor = "multi_thread")]
async fn the_repository_is_the_one_the_daemon_chose_not_the_identity() {
    let cases: [Case; 3] = [
        (
            &[("origin", "https://github.com/octo/repo.git")],
            Some("team-x"),
            None,
        ),
        (
            &[("origin", "git@gh-work:octo/repo.git")],
            None,
            Some("gh-work"),
        ),
        (
            &[
                ("origin", "https://gitlab.com/x/y.git"),
                ("upstream", "https://github.com/octo/repo.git"),
            ],
            None,
            None,
        ),
    ];
    for (remotes, project_id, alias) in cases {
        let fake = FakeGithub::start();
        let dir = tempfile::tempdir().unwrap();
        if let Some(id) = project_id {
            init_repo(dir.path());
            git(dir.path(), &["config", "--local", "micold.projectId", id]);
        }
        let (api, _daemon) = linked_with(dir.path(), &fake, remotes, |state| {
            if let Some(alias) = alias {
                state.remember_ssh_github_aliases(vec![alias.to_owned()]);
            }
        })
        .await;
        let mut ws = api.client().await;
        add_token(&mut ws, 1, "work", GOOD, "octo").await;
        let (project, _root) = project_and_root(&mut ws).await;
        let listed = ask(&mut ws, 2, "list_issues", &project, json!({})).await;
        assert_eq!(listed["type"], "issues", "{remotes:?}: {listed}");
        assert_eq!(listed["total_open"], 2, "{remotes:?}: {listed}");
    }
}
