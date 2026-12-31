//! A fake GitHub for the local stack and the kind e2e (#2126 M3, FR-021; tests only, never in a
//! release image): REST (issues, pulls, check runs, a pull request's diff), `POST /graphql` (the
//! documents the orchestrator sends in place of `gh api`) and git smart-HTTP over bare repositories
//! it creates at start, through `git http-backend`. It logs the `Authorization` header of every
//! request, and `GET /__requests` returns that log, so a test can say which token each request used.
//!
//!   micold-fake-github [--listen 0.0.0.0:8080] [--repos /srv/git] [--private-git]
//!                      [--seed owner/repo]... [--seed-private owner/repo]...
//!
//! `GET /repos/{owner}/{name}` answers a seeded repository with the token's `permissions` (#2816):
//! `push` is true, except for a token starting with `fake-good-ro`; one starting with
//! `fake-good-silent` gets no answer at all (the connection stays open until the caller closes it).
//! `GET /`, `GET /user` and GraphQL's `viewer` answer what `gh auth status` asks. `gh` sends `Authorization: token <value>`,
//! which is read as a bearer token is.
//!
//! A bearer token starting with `fake-good` is accepted; any other gets 401, and one named
//! `fake-<status>` (for example `fake-403`) gets that status. A request with no `Authorization`
//! header is accepted only for git, which GitHub serves anonymously for a public repository.
//! The repository `octo/repo` exists, with a `main` branch and one commit.
//! Git pushes (`git-receive-pack`) always need a `fake-good*` token, public repository or not, as
//! GitHub's do (#2199): an authorised one is served by `git http-backend` with `REMOTE_USER` set
//! (which is what lets it accept a push), an unauthenticated one gets 401. A push that went through
//! is recorded with the token that made it, and `GET /__pushes` returns those records:
//! `[{"repo":"octo/repo","ref":"refs/heads/x","commit":"<sha>","token":"fake-good..."}]`.
//! `--private-git` (and [`start`] with `private_git`): git needs a `fake-good*` token, as a private
//! repository does; a client without a credential helper gets 401 (#2126 M5b, add by URL).
//! `--seed owner/repo` adds a public repository, `--seed-private owner/repo` one that needs a
//! `fake-good*` token whatever `--private-git` says ([`seed_private`], #2126 M7: a project of each
//! owner on one fake, only the private ones proving which token cloned them).
//!
//! `POST /__bind` with `{"token":"fake-good-a","repos":["octo/repo"]}` binds a token to these
//! repositories (#2816): on any other its git requests get 401 and its REST requests 404. A token
//! never bound works everywhere.
//!
//! Scripted pull requests (#2778 M6, T072; `branch` lists one for its head, #2900): `POST /__pr` with
//! `{"repo":"octo/repo","number":12,"state":"OPEN|MERGED|CLOSED","checks":[{"name":"build",
//! "conclusion":"FAILURE"}],"review":"CHANGES_REQUESTED","head":"abc"}` sets what the PR monitor's
//! batched read (`pr<i>: repository(...) { pullRequest(number: N) ... }`) answers for that PR; a PR
//! never scripted reads open, with no check, head `h0`, into `main` (`"base"` names another). `GET /__pr_reads` answers
//! `{"requests": <batched reads>, "prs": <PRs read>}`, so a test asserts that reads depend on the
//! number of PRs only (SC-011). With `"head":"pushed"` it is at the commit of the next push to a branch other than `main`, and of
//! that branch (#3061).
//!
//! A scripted pull request can be merged and closed over REST, and a draft (`"draft": true`) made ready
//! over GraphQL (#2814 M3): `PUT /repos/{repo}/pulls/{number}/merge` merges it at exactly its head
//! once, and refuses while it is a draft or `"review"` is `REVIEW_REQUIRED`.
//!
//! For `micold-flow rerun` (#3062), a scripted pull request is also read over REST, with the check
//! runs of its head, and one of their jobs can be run again; see [`check_runs`]. A comment can be
//! removed with `DELETE`.
//!
//! Scripted issues (#2814): `POST /__issue` with `{"repo":"octo/repo","number":7,"labels":["bug"]}`
//! sets the labels `GET /repos/{repo}/issues/{number}` answers; an issue never scripted has none. The
//! comments of every issue are kept as they are added and edited over REST, and `GET /__comments`
//! returns them: `[{"repo":"octo/repo","number":7,"id":1,"body":"..."}]`, each with GitHub's own fields
//! beside these.
//!
//! With `"title"`, and optionally `"body"` and `"state":"closed"`, a scripted issue also has these
//! (#2816), and `POST /repos/{repo}/issues` files one. Such an issue, while open, is in the
//! repository's issue list and is found by a search for a text in its title or body. `GET /__issues`
//! returns them all: `[{"repo":"octo/repo","number":100,"title":"...","body":"...","state":"open"}]`.
//!
//! Scripted workflow runs (#2905): `POST /__main_ci`, see [`super::fake_github_runs`].
//!
//! A repository's branch heads, trees and blobs are read over REST from the bare repository itself
//! (#3060): `GET /repos/{repo}/git/ref/heads/{branch}`, `/git/trees/{sha}[?recursive=1]` and
//! `/git/blobs/{sha}`. `POST /__fail` with `{"path":"/repos/octo/repo/issues/7","status":502}` makes every
//! request whose path starts with `path` answer `status`, until it is sent with status 200; with status 0 it gets no answer (#3061).
//!
//! It is also the model of the sessions on kind whose `ANTHROPIC_BASE_URL` names it (#3060):
//! `POST /__model` with the rules of [`crate::sessions::fake_model`] sets how `POST /v1/messages` is
//! answered and forgets what was asked before, and `GET /__model` returns the bodies of these requests.
//! The pods reach this fake already, so no other image, chart value or network exception is needed.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::sessions::fake_model::{respond, Rule, MESSAGES};

const DIFF: &str = "diff --git a/src/z.rs b/src/z.rs\n\
index 1111111..2222222 100644\n\
--- a/src/z.rs\n\
+++ b/src/z.rs\n\
@@ -1 +1,2 @@\n\
-old\n\
+new\n\
+more\n";

/// One request as the log keeps it.
#[derive(Debug, Clone)]
pub struct Seen {
    /// The HTTP method.
    pub method: String,
    /// The path, without the query.
    pub path: String,
    /// The `Authorization` header, empty when there was none.
    pub authorization: String,
    /// The fake upstream's credential header (`X-Api-Key`), empty when there was none; the fake
    /// upstream's calls only (`crate::trackers::fake_upstream`, #2175 M17).
    pub credential: String,
    /// The status the fake upstream answered; 0 for any other request.
    pub upstream_status: u16,
    /// The JSON-RPC `id` of the fake upstream call's body, null when there was none or it was no
    /// JSON-RPC request, so a test can tell its own calls from a client's.
    pub rpc_id: Value,
    /// The refs a served `git-receive-pack` updated, as `(ref, new commit)`; empty for any other
    /// request (#2199).
    pub pushed: Vec<(String, String)>,
}

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Request {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        crate::fleet::cluster::find_header(&self.headers, name)
    }

    pub(crate) fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }

    pub(crate) fn query(&self) -> &str {
        self.target.split_once('?').map_or("", |(_, q)| q)
    }
}

pub(super) struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    pub(super) fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.to_string().into_bytes(),
        }
    }

    fn text(status: u16, body: &str) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body: body.as_bytes().to_vec(),
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=fake",
            "-c",
            "user.email=fake@example.invalid",
        ])
        .args(args)
        .status()
        .unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(status.success(), "git {args:?} failed");
}

/// The bare repository `octo/repo` with a `main` branch and one commit.
pub fn seed(repos: &Path) {
    seed_repo(repos, "octo/repo");
}

/// The bare repository `<owner>/<repo>` with a `main` branch and one commit, unless it has that branch.
pub fn seed_repo(repos: &Path, name: &str) {
    seed_with(repos, name, None);
}

/// A project flow whose review is skipped (#3061). A test in which nobody walks the flow reports its pull
/// requests with it: without a passed review they are refused.
pub const REVIEW_SKIPPED: (&str, &str) = (
    ".micold/flow/flow.toml",
    "framework = 1\npreset = \"light\"\n\n[actions.review]\nskip = \"nobody walks the flow in this test\"\n",
);

/// [`seed_repo`], and the project's flow is [`REVIEW_SKIPPED`].
pub fn seed_review_skipped(repos: &Path, name: &str) {
    seed_with(repos, name, Some(REVIEW_SKIPPED));
}

fn seed_with(repos: &Path, name: &str, more: Option<(&str, &str)>) {
    let (owner, repo) = name.split_once('/').expect("owner/repo");
    let bare = repos.join(format!("{owner}/{repo}.git"));
    let has = match more {
        Some((file, _)) => format!("refs/heads/main:{file}"),
        None => "refs/heads/main".to_owned(),
    };
    if git_read(&bare, &["rev-parse", "--verify", &has]).is_some() {
        return;
    }
    if bare.exists() {
        // A build cache that is restored in CI keeps the folders and none of the files.
        std::fs::remove_dir_all(&bare).expect("the broken repository removed");
    }
    let work = repos.join(format!("{owner}/.seed-{repo}"));
    std::fs::create_dir_all(&work).expect("a seed directory");
    git(&work, &["init", "-q", "-b", "main"]);
    std::fs::write(work.join("README.md"), "# hello from the fake GitHub\n").expect("README");
    if let Some((file, text)) = more {
        let path = work.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the file's folder");
        std::fs::write(path, text).expect("the file");
    }
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "first commit"]);
    let bare_arg = bare.to_str().expect("a UTF-8 path");
    git(&work, &["clone", "-q", "--bare", ".", bare_arg]);
    std::fs::remove_dir_all(&work).expect("the seed removed");
}

/// The file inside a bare repository that makes the fake treat it as private.
const PRIVATE_MARKER: &str = "micold-private";

/// [`seed_repo`], and git needs a `fake-good*` token for it (a private repository).
pub fn seed_private(repos: &Path, name: &str) {
    seed_repo(repos, name);
    let (owner, repo) = name.split_once('/').expect("owner/repo");
    std::fs::write(
        repos.join(format!("{owner}/{repo}.git/{PRIVATE_MARKER}")),
        "",
    )
    .expect("marker");
}

/// The value of a `Bearer` header, or of the `token` one `gh` sends.
fn bearer(authorization: &str) -> Option<&str> {
    authorization
        .strip_prefix("Bearer ")
        .or_else(|| authorization.strip_prefix("token "))
}

/// The token a git request's `Authorization` carries: a bearer token, or the password of a Basic
/// header (what git sends from a credential helper). `None` when it carries neither.
pub fn git_token(authorization: &str) -> Option<String> {
    if let Some(token) = bearer(authorization) {
        return Some(token.to_owned());
    }
    let decoded = base64_decode(authorization.strip_prefix("Basic ")?.trim());
    let decoded = String::from_utf8_lossy(&decoded).into_owned();
    decoded
        .split_once(':')
        .map(|(_, password)| password.to_owned())
}

fn serve(mut stream: TcpStream, repos: &Path, log: &Mutex<Vec<Seen>>, private_git: bool) {
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let authorization = request
        .header("authorization")
        .unwrap_or_default()
        .to_owned();
    let reply = if request.path() == "/__pr" && request.method == "POST" {
        script_pr(&request.body)
    } else if request.path() == "/__main_ci" && request.method == "POST" {
        script_runs(&request.body)
    } else if request.path() == "/__issue" && request.method == "POST" {
        script_issue(&request.body)
    } else if request.path() == "/__fail" && request.method == "POST" {
        script_failure(repos, &request.body)
    } else if request.path() == "/__issues" {
        Reply::json(200, &Value::Array(lock(&ISSUES).clone()))
    } else if request.path() == "/__bind" && request.method == "POST" {
        bind_token(&request.body)
    } else if request.path() == "/__comments" {
        Reply::json(200, &Value::Array(lock(&COMMENTS).clone()))
    } else if request.path() == "/__pr_reads" {
        let reads = PR_READS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Reply::json(200, &json!({"requests": reads.0, "prs": reads.1}))
    } else if request.path() == "/__requests" {
        let seen = log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rows: Vec<Value> = seen
            .iter()
            .map(|s| {
                json!({"method": s.method, "path": s.path, "authorization": s.authorization,
                    "credential": s.credential, "status": s.upstream_status,
                    "rpc_id": s.rpc_id})
            })
            .collect();
        Reply::json(200, &Value::Array(rows))
    } else if request.path() == "/__model" || request.path().starts_with(MESSAGES) {
        model(&request)
    } else if request.path().starts_with("/mcp/") {
        // #2175 M17: the fake upstream MCP server. Its credential is never printed.
        let answered = crate::trackers::fake_upstream::respond(
            &request.method,
            |name| request.header(name).map(str::to_owned),
            &request.body,
        );
        let credential = request
            .header(crate::trackers::fake_upstream::CREDENTIAL_HEADER)
            .unwrap_or_default();
        log.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Seen {
                method: request.method.clone(),
                path: request.path().to_owned(),
                authorization: authorization.clone(),
                credential: credential.to_owned(),
                upstream_status: answered.status,
                rpc_id: serde_json::from_slice::<Value>(&request.body)
                    .map_or(Value::Null, |call| call["id"].clone()),
                pushed: Vec::new(),
            });
        eprintln!(
            "fake-upstream: {} {} credential={} status={}",
            request.method,
            request.path(),
            if credential.is_empty() {
                "none"
            } else {
                "present"
            },
            answered.status
        );
        Reply {
            status: answered.status,
            headers: answered.headers,
            body: if answered.body.is_null() {
                Vec::new()
            } else {
                answered.body.to_string().into_bytes()
            },
        }
    } else if crate::trackers::fake_jira::is_jira_path(request.path()) {
        // #2341 M2: the fake Jira Cloud. The token is never printed.
        let (status, body) = crate::trackers::fake_jira::respond(
            &request.method,
            request.path(),
            &authorization,
            &request.body,
        );
        eprintln!(
            "fake-jira: {} {} status={status}",
            request.method,
            request.path()
        );
        log.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Seen {
                method: request.method.clone(),
                path: request.path().to_owned(),
                authorization: authorization.clone(),
                credential: String::new(),
                upstream_status: status,
                rpc_id: Value::Null,
                pushed: Vec::new(),
            });
        Reply::json(status, &body)
    } else if request.path() == "/__pushes" {
        let seen = log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Reply::json(200, &Value::Array(pushes(&seen)))
    } else {
        // The value is never printed: the pod's log is scanned for secrets.
        eprintln!(
            "fake-github: {} {} authorization={}",
            request.method,
            request.path(),
            if authorization.is_empty() {
                "none"
            } else {
                "present"
            }
        );
        let silent = stays_silent(&request, &authorization)
            || failure_of(repos, request.path()) == Some(NO_ANSWER);
        let reply = route(&request, &authorization, repos, private_git);
        let pushed = if is_receive_pack(&request) && reply.status == 200 {
            pushed_refs(&request.body)
        } else {
            Vec::new()
        };
        opened_at(&request, &pushed);
        log.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Seen {
                method: request.method.clone(),
                path: request.path().to_owned(),
                authorization: authorization.clone(),
                credential: String::new(),
                upstream_status: 0,
                rpc_id: Value::Null,
                pushed,
            });
        if let Some(by) = slowness(repos, request.path()) {
            std::thread::sleep(by);
        }
        if silent {
            // Held open until the caller gives up, as a GitHub that hangs: the whole limit counts.
            let _ = stream.set_read_timeout(None);
            while stream.read(&mut [0; 64]).is_ok_and(|n| n > 0) {}
            return;
        }
        reply
    };
    let mut head = format!("HTTP/1.1 {} X\r\n", reply.status);
    for (k, v) in &reply.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nx-ratelimit-remaining: 4000\r\nConnection: close\r\n\r\n",
        reply.body.len()
    ));
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply.body);
}

/// The largest request body the fake reads; a bigger `Content-Length` is dropped.
const MAX_BODY: usize = 64 * 1024 * 1024;
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

pub(crate) fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next()?.to_owned(), parts.next()?.to_owned());
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (k, v) = header.split_once(':')?;
        headers.push((k.trim().to_owned(), v.trim().to_owned()));
    }
    let find = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let body = if find("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        read_chunked(&mut reader)?
    } else {
        let length: usize = find("content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if length > MAX_BODY {
            return None;
        }
        let mut body = vec![0u8; length];
        reader.read_exact(&mut body).ok()?;
        body
    };
    Some(Request {
        method,
        target,
        headers,
        body,
    })
}

fn read_chunked(reader: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let mut size = String::new();
        reader.read_line(&mut size).ok()?;
        let size = usize::from_str_radix(size.trim().split(';').next()?, 16).ok()?;
        if size > MAX_BODY || body.len() + size > MAX_BODY {
            return None;
        }
        if size == 0 {
            let mut end = String::new();
            let _ = reader.read_line(&mut end);
            return Some(body);
        }
        let mut chunk = vec![0u8; size];
        reader.read_exact(&mut chunk).ok()?;
        body.extend_from_slice(&chunk);
        let mut crlf = [0u8; 2];
        reader.read_exact(&mut crlf).ok()?;
    }
}

fn route(request: &Request, authorization: &str, repos: &Path, private_git: bool) -> Reply {
    if let Some(reply) = git_http(request, repos, private_git, authorization) {
        return reply;
    }
    let token = bearer(authorization).unwrap_or_default();
    if !token.starts_with("fake-good") {
        let status = token
            .strip_prefix("fake-")
            .and_then(|s| s.parse().ok())
            .unwrap_or(401);
        return Reply::json(status, &json!({"message": "Bad credentials"}));
    }
    if let Some(renamed) = renamed(request, repos) {
        return match renamed {
            Ok(moved) => moved,
            Err(request) => route(&request, authorization, repos, private_git),
        };
    }
    let path = request.path();
    let mut named = path
        .strip_prefix("/repos/")
        .into_iter()
        .flat_map(|p| p.split('/'));
    if let (Some(owner), Some(name)) = (named.next(), named.next()) {
        if !may_use(token, &format!("{owner}/{name}")) {
            return Reply::json(404, &json!({"message": "Not Found"}));
        }
    }
    if let Some(status) = failure_of(repos, path) {
        return Reply::json(status, &json!({"message": "Scripted failure"}));
    }
    if request.method == "POST" && path == "/graphql" {
        return graphql(&request.body);
    }
    let filed = file_issue(request).or_else(|| super::fake_github_epic::epic_request(request));
    if let Some(reply) = filed.or_else(|| issue_request(request)) {
        return reply;
    }
    if let Some(reply) = pull_write(request).or_else(|| check_runs(request)) {
        return reply;
    }
    if request.method != "GET" {
        return Reply::json(404, &json!({"message": "Not Found"}));
    }
    if let Some(reply) =
        repository(path, token, repos).or_else(|| git_object(path, request.query(), repos))
    {
        return reply;
    }
    if let Some((status, body)) = lock(&RUNS).answer(&request.target) {
        return Reply::json(status, &body);
    }
    match path {
        // What `gh auth status` reads: the token's scopes and whose it is.
        "/" => {
            let mut reply = Reply::json(200, &json!({}));
            reply
                .headers
                .push(("X-Oauth-Scopes".into(), "repo, read:org, gist".into()));
            reply
        }
        "/user" => Reply::json(200, &json!({"login": VIEWER})),
        "/repos/octo/repo/pulls/30" => Reply::text(200, DIFF),
        "/repos/octo/repo/issues" => Reply::json(
            200,
            &json!([issue_rest(12, "Login fails"), issue_rest(7, "Slow start")]),
        ),
        "/repos/octo/repo/pulls" => Reply::json(200, &json!([pull_request()])),
        p if p.starts_with("/repos/octo/repo/commits/") && p.ends_with("/check-runs") => {
            Reply::json(
                200,
                &json!({"total_count": 1, "check_runs": [{"name": "build", "status": "completed", "conclusion": "success"}]}),
            )
        }
        _ => Reply::json(404, &json!({"message": "Not Found"})),
    }
}

/// Whose token every accepted one is.
const VIEWER: &str = "fake-user";
/// A token that may read and not push.
const READ_ONLY: &str = "fake-good-ro";
/// A token whose repository read gets no answer while the caller waits.
const SILENT: &str = "fake-good-silent";

/// `GET /repos/{owner}/{name}` (#2816): a seeded repository and what `token` may do there; `None`
/// for any other path or a repository that does not exist.
fn repository(path: &str, token: &str, repos: &Path) -> Option<Reply> {
    let (owner, name) = path.strip_prefix("/repos/")?.split_once('/')?;
    if name.contains('/') || owner.contains("..") || name.contains("..") {
        return None;
    }
    let bare = repos.join(owner).join(format!("{name}.git"));
    if !bare.is_dir() {
        return None;
    }
    let push = !token.starts_with(READ_ONLY);
    let head = git_read(&bare, &["symbolic-ref", "--short", "HEAD"]).unwrap_or_default();
    let branch = String::from_utf8_lossy(&head).trim().to_owned();
    Some(Reply::json(
        200,
        &json!({"id": number_of(repos, &format!("{owner}/{name}"), false),
            "name": name, "full_name": format!("{owner}/{name}"),
            "private": bare.join(PRIVATE_MARKER).exists(), "default_branch": branch,
            "allow_squash_merge": true, "allow_merge_commit": true, "allow_rebase_merge": false,
            "permissions": {"admin": false, "push": push, "pull": true}}),
    ))
}

/// What `git args` prints in the bare repository `bare`; `None` when it fails.
fn git_read(bare: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut git = Command::new("git");
    let ran = git.arg("--git-dir").arg(bare).args(args).output().ok()?;
    ran.status.success().then_some(ran.stdout)
}

/// `GET /repos/{owner}/{name}/git/...` (#3060): the head of a branch, a tree or a blob of the bare
/// repository, as GitHub answers it; `None` for any other path or an object that does not exist.
fn git_object(path: &str, query: &str, repos: &Path) -> Option<Reply> {
    let (repo, asked) = path.strip_prefix("/repos/")?.split_once("/git/")?;
    let bare = repos.join(format!("{repo}.git"));
    if repo.contains("..") || !bare.is_dir() {
        return None;
    }
    let text = |out: Vec<u8>| String::from_utf8_lossy(&out).trim().to_owned();
    if let Some(branch) = asked.strip_prefix("ref/heads/") {
        let name = format!("refs/heads/{branch}");
        let sha = text(git_read(&bare, &["rev-parse", "--verify", "-q", &name])?);
        return Some(Reply::json(
            200,
            &json!({"ref": name, "object": {"type": "commit", "sha": sha}}),
        ));
    }
    let (kind, sha) = asked.split_once('/')?;
    if sha.is_empty() || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match kind {
        "trees" => {
            let mut args = vec!["ls-tree", "-z", "-l"];
            if query.contains("recursive=") {
                args.extend(["-r", "-t"]);
            }
            args.push(sha);
            let listed = git_read(&bare, &args)?;
            let entry = |line: &[u8]| {
                let line = String::from_utf8_lossy(line);
                let (facts, path) = line.split_once('\t')?;
                let facts: Vec<&str> = facts.split_whitespace().collect();
                let &[mode, kind, sha, size] = &facts[..] else {
                    return None;
                };
                let mut entry = json!({"path": path, "mode": mode, "type": kind, "sha": sha});
                if let Ok(size) = size.parse::<u64>() {
                    entry["size"] = json!(size);
                }
                Some(entry)
            };
            let tree: Vec<Value> = listed.split(|b| *b == 0).filter_map(entry).collect();
            let answer = json!({"sha": sha, "tree": tree, "truncated": false});
            Some(Reply::json(200, &answer))
        }
        "blobs" => {
            use base64::Engine as _;
            let content = git_read(&bare, &["cat-file", "blob", sha])?;
            let size = content.len();
            let mut encoded = base64::engine::general_purpose::STANDARD.encode(content);
            // GitHub breaks the lines.
            let mut at = 60;
            while at < encoded.len() {
                encoded.insert(at, '\n');
                at += 61;
            }
            Some(Reply::json(
                200,
                &json!({"sha": sha, "size": size, "encoding": "base64", "content": encoded}),
            ))
        }
        _ => None,
    }
}

/// Whether the fake leaves `request` without an answer ([`SILENT`]).
fn stays_silent(request: &Request, authorization: &str) -> bool {
    request.method == "GET"
        && request.path().starts_with("/repos/")
        && bearer(authorization).is_some_and(|token| token.starts_with(SILENT))
}

/// `git http-backend` as a CGI for `/<owner>/<repo>[.git]/...` when that bare repository exists.
fn git_http(
    request: &Request,
    repos: &Path,
    private_git: bool,
    authorization: &str,
) -> Option<Reply> {
    let path = request.path().trim_start_matches('/');
    let mut segments = path.splitn(3, '/');
    let (owner, repo, rest) = (segments.next()?, segments.next()?, segments.next()?);
    if owner.starts_with('_') || owner == "repos" || owner.contains("..") || repo.contains("..") {
        return None;
    }
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    if !repos.join(owner).join(format!("{repo}.git")).is_dir() {
        return None;
    }
    let is_git = rest == "info/refs"
        || rest.starts_with("git-")
        || rest.starts_with("objects/")
        || rest == "HEAD";
    if !is_git {
        return None;
    }
    let private = private_git
        || repos
            .join(owner)
            .join(format!("{repo}.git/{PRIVATE_MARKER}"))
            .exists();
    let receive = is_receive_pack(request) || request.query().contains("service=git-receive-pack");
    let elsewhere =
        git_token(authorization).is_some_and(|token| !may_use(&token, &format!("{owner}/{repo}")));
    if elsewhere || ((private || receive) && !git_authorised(authorization)) {
        return Some(Reply {
            status: 401,
            headers: vec![(
                "WWW-Authenticate".into(),
                "Basic realm=\"fake-github\"".into(),
            )],
            body: b"authentication required".to_vec(),
        });
    }
    let mut command = Command::new("git");
    command
        .arg("http-backend")
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("GIT_PROJECT_ROOT", repos)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &request.method)
        .env("PATH_INFO", format!("/{owner}/{repo}.git/{rest}"))
        .env("QUERY_STRING", request.query())
        .env("REMOTE_ADDR", "127.0.0.1")
        .env("CONTENT_LENGTH", request.body.len().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if receive {
        // Authorised above: this is what lets `git http-backend` accept a push.
        command.env("REMOTE_USER", "fake");
    }
    if let Some(v) = request.header("content-type") {
        command.env("CONTENT_TYPE", v);
    }
    if let Some(v) = request.header("content-encoding") {
        command.env("HTTP_CONTENT_ENCODING", v);
    }
    if let Some(v) = request.header("git-protocol") {
        command.env("GIT_PROTOCOL", v);
    }
    let mut child = command.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let body = request.body.clone();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&body);
    });
    let output = child.wait_with_output().ok()?;
    let _ = writer.join();
    Some(cgi_reply(&output.stdout))
}

/// Whether `request` is the POST of a push.
fn is_receive_pack(request: &Request) -> bool {
    request.method == "POST" && request.path().ends_with("/git-receive-pack")
}

/// The refs a `git-receive-pack` request updates, as `(ref, new commit)`: its first pkt-lines are
/// `<old> <new> <ref>` (the first followed by `\0` and the capabilities) until the flush `0000`.
/// A body git compressed (only past a megabyte) is not read.
fn pushed_refs(body: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = body;
    while rest.len() >= 4 {
        let Some(len) = std::str::from_utf8(&rest[..4])
            .ok()
            .and_then(|h| usize::from_str_radix(h, 16).ok())
        else {
            break;
        };
        if len < 4 || len > rest.len() {
            break;
        }
        let line = String::from_utf8_lossy(&rest[4..len]).into_owned();
        rest = &rest[len..];
        let line = line.split('\0').next().unwrap_or_default().trim();
        let mut words = line.split(' ');
        if let (Some(_old), Some(new), Some(name)) = (words.next(), words.next(), words.next()) {
            if name.starts_with("refs/") {
                out.push((name.to_owned(), new.to_owned()));
            }
        }
    }
    out
}

/// The token of an `Authorization` header: the bearer token, or the password of a Basic one.
fn token_of(authorization: &str) -> String {
    if let Some(token) = bearer(authorization) {
        return token.to_owned();
    }
    let decoded = base64_decode(
        authorization
            .strip_prefix("Basic ")
            .unwrap_or_default()
            .trim(),
    );
    String::from_utf8_lossy(&decoded)
        .split_once(':')
        .map(|(_, password)| password.to_owned())
        .unwrap_or_default()
}

/// The repository that a git request is for.
fn repo_of(path: &str) -> &str {
    path.trim_start_matches('/')
        .trim_end_matches("/git-receive-pack")
        .trim_end_matches(".git")
}

/// A pull request scripted with the head `pushed` gets the branch and the commit of this push.
fn opened_at(request: &Request, pushed: &[(String, String)]) {
    let of_worker = |(name, commit): &(String, String)| {
        let branch = name.strip_prefix("refs/heads/").filter(|b| *b != "main")?;
        Some((branch.to_owned(), commit.clone()))
    };
    let Some((branch, commit)) = pushed.iter().find_map(of_worker) else {
        return;
    };
    for ((repo, _), script) in lock(&SCRIPTED).iter_mut() {
        if repo == repo_of(request.path()) && script["head"] == "pushed" {
            script["head"] = json!(commit);
            script["branch"] = json!(branch);
        }
    }
}

/// The pushes in `seen` as `/__pushes` answers them.
fn pushes(seen: &[Seen]) -> Vec<Value> {
    seen.iter()
        .flat_map(|s| {
            let repo = repo_of(&s.path).to_owned();
            let token = token_of(&s.authorization);
            s.pushed.iter().map(move |(name, commit)| {
                json!({"repo": repo, "ref": name, "commit": commit, "token": token})
            })
        })
        .collect()
}

/// A CGI answer: header lines, a blank line, the body; `Status:` carries the status.
fn cgi_reply(out: &[u8]) -> Reply {
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, 4))
        .or_else(|| out.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2)));
    let Some((at, gap)) = split else {
        return Reply::text(500, "git http-backend answered nothing");
    };
    let mut status = 200;
    let mut headers = Vec::new();
    for line in String::from_utf8_lossy(&out[..at]).lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        if k.eq_ignore_ascii_case("status") {
            status = v
                .trim()
                .split(' ')
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(200);
        } else {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    Reply {
        status,
        headers,
        body: out[at + gap..].to_vec(),
    }
}

/// The scripted pull requests by `(owner/name, number)` (T072).
static SCRIPTED: Mutex<BTreeMap<(String, u64), Value>> = Mutex::new(BTreeMap::new());
/// The batched PR reads served and the PRs they read (T072, SC-011).
static PR_READS: Mutex<(u64, u64)> = Mutex::new((0, 0));

/// The labels of the scripted issues by `(owner/name, number)` (#2814).
static LABELS: Mutex<BTreeMap<(String, u64), Vec<String>>> = Mutex::new(BTreeMap::new());
/// The comments of every issue, oldest first, as `/__comments` answers them (#2814). Never removed,
/// so a comment's id is its place plus one.
static COMMENTS: Mutex<Vec<Value>> = Mutex::new(Vec::new());
/// The issues scripted with a title and those filed, as `/__issues` answers them (#2816).
static ISSUES: Mutex<Vec<Value>> = Mutex::new(Vec::new());
/// The number of the first filed issue: above those the fake answers by itself.
const FIRST_FILED: u64 = 100;
/// The number that the next filing takes.
static NEXT_FILED: AtomicU64 = AtomicU64::new(FIRST_FILED);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The repositories each bound token works on; see `POST /__bind`.
static BOUND: Mutex<BTreeMap<String, Vec<String>>> = Mutex::new(BTreeMap::new());

fn bind_token(body: &[u8]) -> Reply {
    let asked: Value = serde_json::from_slice(body).unwrap_or_default();
    let (Some(token), Some(repos)) = (asked["token"].as_str(), asked["repos"].as_array()) else {
        return Reply::json(400, &json!({"message": "token and repos are required"}));
    };
    let repos = repos.iter().filter_map(|r| r.as_str().map(str::to_owned));
    lock(&BOUND).insert(token.to_owned(), repos.collect());
    Reply::json(200, &json!({"ok": true}))
}

fn may_use(token: &str, repo: &str) -> bool {
    lock(&BOUND)
        .get(token)
        .is_none_or(|repos| repos.iter().any(|r| r.eq_ignore_ascii_case(repo)))
}

fn script_issue(body: &[u8]) -> Reply {
    let script: Value = serde_json::from_slice(body).unwrap_or_default();
    let (Some(repo), Some(number)) = (script["repo"].as_str(), script["number"].as_u64()) else {
        return Reply::json(400, &json!({"message": "repo and number are required"}));
    };
    let labels = script["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str().map(str::to_owned))
        .collect();
    lock(&LABELS).insert((repo.to_owned(), number), labels);
    if let Some(title) = script["title"].as_str() {
        let mut issues = lock(&ISSUES);
        issues.retain(|i| !(i["repo"] == json!(repo) && i["number"] == json!(number)));
        issues.push(json!({"repo": repo, "number": number, "title": title,
            "body": script["body"].as_str().unwrap_or_default(),
            "state": script["state"].as_str().unwrap_or("open")}));
    }
    Reply::json(200, &json!({"ok": true}))
}

/// The status that stands for no answer at all: the request hangs until its caller gives up.
pub const NO_ANSWER: u16 = 0;

/// The statuses that requests of a path answer instead of their own; see `POST /__fail`. Each fake has
/// its own, by the folder of its repositories.
static FAILURES: Mutex<BTreeMap<(PathBuf, String), u16>> = Mutex::new(BTreeMap::new());

fn script_failure(repos: &Path, body: &[u8]) -> Reply {
    let asked: Value = serde_json::from_slice(body).unwrap_or_default();
    let status = asked["status"].as_u64().and_then(|s| u16::try_from(s).ok());
    let (Some(path), Some(status)) = (asked["path"].as_str(), status) else {
        return Reply::json(400, &json!({"message": "path and status are required"}));
    };
    fail(repos, path, status);
    Reply::json(200, &json!({"ok": true}))
}

fn fail(repos: &Path, path: &str, status: u16) {
    let mut failures = lock(&FAILURES);
    let key = (repos.to_path_buf(), path.to_owned());
    if status == 200 {
        failures.remove(&key);
    } else {
        failures.insert(key, status);
    }
}

/// A repository whose number somebody asked for: its fake, its name, and whether it was renamed.
type Numbered = (PathBuf, String, bool);

/// The repositories by their numbers. What is asked of a renamed one by its name is sent to its number, as
/// GitHub does.
static NUMBERED: Mutex<Vec<Numbered>> = Mutex::new(Vec::new());

/// The paths of a fake that send whoever asks to another place: a path of the fake, or a whole URL.
static MOVED: Mutex<Vec<(PathBuf, String, String)>> = Mutex::new(Vec::new());

/// The number of `repo`; with `renamed` it is asked for by that alone from now on.
fn number_of(repos: &Path, repo: &str, renamed: bool) -> usize {
    let mut all = lock(&NUMBERED);
    let known = all
        .iter()
        .position(|(of, name, _)| of == repos && name == repo);
    let number = known.unwrap_or_else(|| {
        all.push((repos.to_owned(), repo.to_owned(), false));
        all.len() - 1
    });
    all[number].2 |= renamed;
    number
}

fn moved(request: &Request, to: &str) -> Reply {
    let host = request.header("host").unwrap_or_default();
    let to = match to.strip_prefix('/') {
        Some(path) => format!("http://{host}/{path}"),
        None => to.to_owned(),
    };
    let mut reply = Reply::json(301, &json!({"message": "Moved Permanently", "url": to}));
    reply.headers.push(("Location".into(), to));
    reply
}

/// For a request of a path that moved, or of a renamed repository by its old name, the way to it, and for
/// one of a repository by its number the request to answer instead.
fn renamed(request: &Request, repos: &Path) -> Option<Result<Reply, Request>> {
    let of_path =
        |(of, path, _): &&(PathBuf, String, String)| of == repos && path == request.path();
    if let Some((_, _, to)) = lock(&MOVED).iter().find(of_path) {
        return Some(Ok(moved(request, to)));
    }
    let all = lock(&NUMBERED);
    if let Some(rest) = request.target.strip_prefix("/repositories/") {
        let (number, rest) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
        let (_, repo, _) = all.get(number.parse::<usize>().ok()?)?;
        let target = format!("/repos/{repo}{rest}");
        return Some(Err(Request {
            method: request.method.clone(),
            target,
            headers: vec![("x-by-number".into(), "1".into())],
            body: request.body.clone(),
        }));
    }
    if request.header("x-by-number").is_some() {
        return None;
    }
    let (number, rest) = all
        .iter()
        .enumerate()
        .find_map(|(number, (of, repo, renamed))| {
            let rest = request.target.strip_prefix(&format!("/repos/{repo}"))?;
            let whole = rest.is_empty() || rest.starts_with(['/', '?']);
            (*renamed && of == repos && whole).then_some((number, rest))
        })?;
    Some(Ok(moved(request, &format!("/repositories/{number}{rest}"))))
}

fn failure_of(repos: &Path, path: &str) -> Option<u16> {
    let failures = lock(&FAILURES);
    let hits = |of: &Path, prefix: &str| of == repos && path.starts_with(prefix);
    let mut of_path = failures.iter().filter(|((of, p), _)| hits(of, p));
    of_path.next().map(|(_, status)| *status)
}

/// `POST /repos/{repo}/issues` (#2816); `None` for any other request.
/// The numbers of the issues of `repo` that have a title of their own: scripted, filed or changed.
pub(super) fn issues_of(repo: &str) -> Vec<u64> {
    let issues = lock(&ISSUES);
    let of_repo = issues.iter().filter(|i| i["repo"] == json!(repo));
    let mut numbers: Vec<u64> = of_repo.filter_map(|i| i["number"].as_u64()).collect();
    numbers.sort_unstable();
    numbers
}

/// The titles whose next filing fails; see [`Running::refuse_filing`].
static REFUSED_TITLES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn file_issue(request: &Request) -> Option<Reply> {
    let repo = request
        .path()
        .strip_prefix("/repos/")?
        .strip_suffix("/issues")
        .filter(|_| request.method == "POST")?;
    let asked: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let Some(title) = asked["title"].as_str().filter(|t| !t.is_empty()) else {
        return Some(Reply::json(422, &json!({"message": "Validation Failed"})));
    };
    {
        let mut refused = lock(&REFUSED_TITLES);
        if let Some(at) = refused.iter().position(|one| one == title) {
            refused.remove(at);
            return Some(Reply::json(502, &json!({"message": "Bad Gateway"})));
        }
    }
    let number = {
        let mut issues = lock(&ISSUES);
        // Past the numbers filed before, and not past one that a test scripted for itself far above.
        let taken = |n: u64| issues.iter().any(|i| i["number"] == json!(n));
        let mut number = NEXT_FILED.fetch_add(1, Ordering::Relaxed);
        while taken(number) {
            number = NEXT_FILED.fetch_add(1, Ordering::Relaxed);
        }
        issues.push(json!({"repo": repo, "number": number, "title": title,
            "body": asked["body"].as_str().unwrap_or_default(), "state": "open"}));
        number
    };
    let labels: Vec<String> = asked["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str().map(str::to_owned))
        .collect();
    if !labels.is_empty() {
        lock(&LABELS).insert((repo.to_owned(), number), labels);
    }
    Some(Reply::json(201, &issue_read(repo, number)))
}

/// What GitHub's REST answers for one issue; one never scripted is open and has a title of its own.
pub(super) fn issue_read(repo: &str, number: u64) -> Value {
    let labels: Vec<Value> = lock(&LABELS)
        .get(&(repo.to_owned(), number))
        .into_iter()
        .flatten()
        .map(|name| json!({ "name": name }))
        .collect();
    let known = lock(&ISSUES)
        .iter()
        .find(|i| i["repo"] == json!(repo) && i["number"] == json!(number))
        .cloned()
        .unwrap_or_else(
            || json!({"title": format!("Issue {number}"), "body": "", "state": "open"}),
        );
    let comments = lock(&COMMENTS)
        .iter()
        .filter(|c| c["repo"] == json!(repo) && c["number"] == json!(number))
        .count();
    json!({"number": number, "id": super::fake_github_epic::ID_BASE + number,
        "title": known["title"], "body": known["body"], "created_at": "2026-11-01T09:00:00Z",
        "author_association": "OWNER",
        "state": known["state"], "labels": labels, "comments": comments,
        "user": {"login": VIEWER}, "html_url": format!("https://github.com/{repo}/issues/{number}")})
}

/// The open issues of `repo` that a scripted title or a filing made, as GraphQL's nodes; only
/// those that hold `text` in their title or body, when there is one.
fn open_issues(repo: &str, text: Option<&str>) -> Vec<Value> {
    let holds = |i: &Value, key: &str, text: &str| {
        i[key]
            .as_str()
            .is_some_and(|v| v.to_lowercase().contains(&text.to_lowercase()))
    };
    lock(&ISSUES)
        .iter()
        .filter(|i| i["repo"] == json!(repo) && i["state"] == json!("open"))
        .filter(|i| text.is_none_or(|t| holds(i, "title", t) || holds(i, "body", t)))
        .map(|i| {
            let mut node = issue(
                i["number"].as_u64().unwrap_or_default(),
                i["title"].as_str().unwrap_or_default(),
            );
            node["state"] = json!("OPEN");
            node["bodyText"] = i["body"].clone();
            node
        })
        .collect()
}

/// The state that a request closes or opens an issue with, and the text that it gives it.
fn changes_of(body: &[u8]) -> (Option<String>, Option<String>) {
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let state = body["state"].as_str();
    let state = state.filter(|state| matches!(*state, "open" | "closed"));
    let text = body["body"].as_str();
    (state.map(str::to_owned), text.map(str::to_owned))
}

/// The issue `number` of `repo` is `state` from now on, and has the text `body` when there is one;
/// one never scripted keeps the title of its own.
fn set_issue(repo: &str, number: u64, state: Option<&str>, body: Option<&str>) {
    let read = issue_read(repo, number);
    let mut issues = lock(&ISSUES);
    issues.retain(|i| !(i["repo"] == json!(repo) && i["number"] == json!(number)));
    issues.push(
        json!({"repo": repo, "number": number, "title": read["title"],
        "body": body.map_or_else(|| read["body"].clone(), |body| json!(body)),
        "state": state.map_or_else(|| read["state"].clone(), |state| json!(state))}),
    );
}

/// The REST requests about one issue: its state (#3060), its labels, and its comments listed, added and edited (#2814).
/// `None` for any other request.
fn issue_request(request: &Request) -> Option<Reply> {
    let rest = request.path().strip_prefix("/repos/")?;
    let (repo, rest) = rest.split_once("/issues/")?;
    let text = || {
        serde_json::from_slice::<Value>(&request.body)
            .ok()
            .and_then(|b| b["body"].as_str().map(str::to_owned))
    };
    let missing = || Reply::json(404, &json!({"message": "Not Found"}));
    if let Some(id) = rest.strip_prefix("comments/") {
        let id: u64 = id.parse().ok()?;
        let mut comments = lock(&COMMENTS);
        if request.method == "DELETE" {
            let before = comments.len();
            comments.retain(|c| c["id"] != json!(id) || c["repo"] != json!(repo));
            return Some(if comments.len() < before {
                Reply::text(204, "")
            } else {
                missing()
            });
        }
        let found = comments
            .iter_mut()
            .find(|c| c["id"] == json!(id) && c["repo"] == json!(repo));
        return Some(match (request.method.as_str(), found, text()) {
            ("PATCH", Some(comment), Some(body)) => {
                comment["body"] = json!(body);
                Reply::json(200, comment)
            }
            _ => missing(),
        });
    }
    if let Some(reply) = labels_request(request, repo, rest) {
        return Some(reply);
    }
    let (number, comments) = match rest.strip_suffix("/comments") {
        Some(number) => (number, true),
        None => (rest, false),
    };
    let number: u64 = number.parse().ok()?;
    Some(match (request.method.as_str(), comments) {
        ("GET", false) => Reply::json(200, &issue_read(repo, number)),
        ("PATCH", false) => match changes_of(&request.body) {
            (None, None) => Reply::json(422, &json!({"message": "Validation Failed"})),
            (state, body) => {
                set_issue(repo, number, state.as_deref(), body.as_deref());
                Reply::json(200, &issue_read(repo, number))
            }
        },
        ("GET", true) => {
            let asked = |key: &str, default: usize| {
                request
                    .query()
                    .split('&')
                    .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
                    .unwrap_or(default)
            };
            let (size, page) = (asked("per_page", 30), asked("page", 1).max(1));
            let rows: Vec<Value> = lock(&COMMENTS)
                .iter()
                .filter(|c| c["repo"] == json!(repo) && c["number"] == json!(number))
                .skip((page - 1) * size)
                .take(size)
                .cloned()
                .collect();
            Reply::json(200, &Value::Array(rows))
        }
        ("POST", true) => match text() {
            Some(body) => {
                let mut comments = lock(&COMMENTS);
                // Past the highest there is, so that a removed comment's id is not given again.
                let last = comments.iter().filter_map(|c| c["id"].as_u64()).max();
                let id = last.unwrap_or(0) + 1;
                let url = format!("https://github.com/{repo}/issues/{number}#issuecomment-{id}");
                let comment = json!({"repo": repo, "number": number, "id": id, "body": body,
                    "user": {"login": VIEWER}, "created_at": "2026-12-01T10:00:00Z",
                    "html_url": url});
                comments.push(comment.clone());
                Reply::json(201, &comment)
            }
            None => Reply::json(422, &json!({"message": "Validation Failed"})),
        },
        _ => missing(),
    })
}

/// `POST /issues/{n}/labels` adds labels and `DELETE /issues/{n}/labels/{name}` takes one away
/// (#3062): the flow that a worker chose is written to its issue. `None` for any other request.
fn labels_request(request: &Request, repo: &str, rest: &str) -> Option<Reply> {
    let (number, name) = rest.split_once("/labels")?;
    let number: u64 = number.parse().ok()?;
    let mut labels = lock(&LABELS);
    let held = labels.entry((repo.to_owned(), number)).or_default();
    match (request.method.as_str(), name.strip_prefix('/')) {
        ("POST", None) if name.is_empty() => {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
            for added in body["labels"].as_array().into_iter().flatten() {
                let added = added.as_str()?;
                if !held.iter().any(|l| l == added) {
                    held.push(added.to_owned());
                }
            }
        }
        ("DELETE", Some(name)) => {
            // A name stands in a path as `%3A` and the like.
            let name = super::fake_github_runs::asked(&format!("name={name}"), "name")?;
            let before = held.len();
            held.retain(|l| *l != name);
            if held.len() == before {
                return Some(Reply::json(
                    404,
                    &json!({"message": "Label does not exist"}),
                ));
            }
        }
        _ => return None,
    }
    let now: Vec<Value> = held.iter().map(|name| json!({ "name": name })).collect();
    Some(Reply::json(200, &Value::Array(now)))
}

/// The scripted workflow runs; see [`super::fake_github_runs`].
static RUNS: Mutex<super::fake_github_runs::Runs> =
    Mutex::new(super::fake_github_runs::Runs::new());

fn script_runs(body: &[u8]) -> Reply {
    let script: Value = serde_json::from_slice(body).unwrap_or_default();
    if lock(&RUNS).script(&script) {
        Reply::json(200, &json!({"ok": true}))
    } else {
        Reply::json(400, &json!({"message": "repo and runs are required"}))
    }
}

/// The rules by which the model answers, and what it was asked since they were set.
static MODEL: Mutex<(Vec<Rule>, Vec<Value>)> = Mutex::new((Vec::new(), Vec::new()));

fn model(request: &Request) -> Reply {
    let mut model = lock(&MODEL);
    let posted = request.method == "POST";
    if request.path() == "/__model" {
        if !posted {
            return Reply::json(200, &json!(model.1));
        }
        return match serde_json::from_slice(&request.body) {
            Ok(rules) => {
                *model = (rules, Vec::new());
                Reply::json(200, &json!({"ok": true}))
            }
            Err(wrong) => Reply::json(400, &json!({"message": wrong.to_string()})),
        };
    }
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let (status, kind, text) = respond(&model.0, request.path(), &body);
    if posted && request.path() == MESSAGES {
        model.1.push(body);
    }
    Reply {
        status,
        headers: vec![("Content-Type".into(), kind.into())],
        body: text.into_bytes(),
    }
}

fn script_pr(body: &[u8]) -> Reply {
    let script: Value = serde_json::from_slice(body).unwrap_or_default();
    let (Some(repo), Some(number)) = (script["repo"].as_str(), script["number"].as_u64()) else {
        return Reply::json(400, &json!({"message": "repo and number are required"}));
    };
    lock(&SCRIPTED).insert((repo.to_owned(), number), script.clone());
    Reply::json(200, &json!({"ok": true}))
}

/// Merges or closes a scripted pull request (#2814 M3). `None` for any other request.
fn pull_write(request: &Request) -> Option<Reply> {
    let rest = request.path().strip_prefix("/repos/")?;
    let (repo, rest) = rest.split_once("/pulls/")?;
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let (number, merge) = match (request.method.as_str(), rest.strip_suffix("/merge")) {
        ("PUT", Some(number)) => (number, true),
        ("PATCH", None) if body["state"] == "closed" => (rest, false),
        _ => return None,
    };
    let number: u64 = number.parse().ok()?;
    let mut scripted = lock(&SCRIPTED);
    let Some(script) = scripted.get_mut(&(repo.to_owned(), number)) else {
        return Some(Reply::json(404, &json!({"message": "Not Found"})));
    };
    let state = script["state"].as_str().unwrap_or("OPEN").to_owned();
    if !merge {
        if state == "OPEN" {
            script["state"] = json!("CLOSED");
        }
        return Some(Reply::json(200, &json!({"number": number})));
    }
    let held = script["draft"] == true || script["review"] == "REVIEW_REQUIRED";
    if state != "OPEN" || held {
        let message = "Pull Request is not mergeable";
        return Some(Reply::json(405, &json!({ "message": message })));
    }
    if body["sha"] != script["head"] {
        let message = "Head branch was modified. Review and try the merge again.";
        return Some(Reply::json(409, &json!({ "message": message })));
    }
    script["state"] = json!("MERGED");
    Some(Reply::json(200, &json!({"merged": true})))
}

/// What `micold-flow rerun` asks for (#3062): a scripted pull request, the check runs of its head,
/// and the repeat of one of their jobs. The runs are those of the script's `checks`; `"app"` names
/// another app than GitHub Actions, `"rerun": "forbidden"` refuses the repeat with 403. A repeat is
/// listed as a newer, queued run until the pull request is scripted again. `None` for any other
/// request, and for a pull request that was never scripted.
fn check_runs(request: &Request) -> Option<Reply> {
    let rest = request.path().strip_prefix("/repos/")?;
    let mut parts = rest.splitn(3, '/');
    let repo = format!("{}/{}", parts.next()?, parts.next()?);
    let rest = parts.next()?;
    let mut scripted = lock(&SCRIPTED);
    if let Some(number) = rest.strip_prefix("pulls/") {
        let number: u64 = number.parse().ok()?;
        let script = scripted
            .get(&(repo, number))
            .filter(|_| request.method == "GET")?;
        let state = script["state"].as_str().unwrap_or("OPEN");
        let head = script["head"].as_str().unwrap_or("h0");
        let open = if state == "OPEN" { "open" } else { "closed" };
        return Some(Reply::json(
            200,
            &json!({"number": number, "state": open, "merged": state == "MERGED",
                "head": {"sha": head, "ref": script["branch"]}}),
        ));
    }
    if let Some(sha) = rest
        .strip_prefix("commits/")
        .and_then(|r| r.strip_suffix("/check-runs"))
    {
        let name = super::fake_github_runs::asked(request.query(), "check_name");
        let of_head = scripted
            .iter()
            .filter(|((of, _), script)| *of == repo && script["head"] == json!(sha));
        let mut runs = Vec::new();
        let mut known = false;
        for ((_, number), script) in of_head {
            known = true;
            runs.extend(rows_of(*number, script));
        }
        if !known || request.method != "GET" {
            return None;
        }
        runs.retain(|run| name.as_deref().is_none_or(|name| run["name"] == name));
        return Some(Reply::json(
            200,
            &json!({"total_count": runs.len(), "check_runs": runs}),
        ));
    }
    let job = rest
        .strip_prefix("actions/jobs/")?
        .strip_suffix("/rerun")?
        .parse::<u64>()
        .ok()
        .filter(|_| request.method == "POST")?;
    let found = scripted.iter_mut().filter(|((of, _), _)| *of == repo);
    for ((_, number), script) in found {
        let number = *number;
        let Some(run) = rows_of(number, script)
            .into_iter()
            .find(|run| run["id"] == json!(job))
        else {
            continue;
        };
        let checks = script["checks"].as_array_mut()?;
        let check = checks.iter().find(|c| c["name"] == run["name"])?;
        if check["rerun"] == "forbidden" {
            let message = "Resource not accessible by personal access token";
            return Some(Reply::json(403, &json!({ "message": message })));
        }
        let again = script["again"].as_array().cloned().unwrap_or_default();
        script["again"] = Value::Array([again, vec![run["name"].clone()]].concat());
        return Some(Reply::json(201, &json!({})));
    }
    Some(Reply::json(404, &json!({"message": "Not Found"})))
}

/// The check runs of a scripted pull request as REST lists them: one for each of its checks, and a
/// newer one for each repeat that was asked for.
fn rows_of(number: u64, script: &Value) -> Vec<Value> {
    let row = |id: u64, check: &Value, status: &str, conclusion: &Value| {
        json!({"id": id, "name": check["name"], "status": status, "conclusion": conclusion,
            "app": {"slug": check["app"].as_str().unwrap_or("github-actions")}})
    };
    let checks = script["checks"].as_array().cloned().unwrap_or_default();
    let mut rows = Vec::new();
    for (at, check) in (1..).zip(&checks) {
        let status = check["status"].as_str().unwrap_or("COMPLETED");
        let conclusion = check["conclusion"].as_str().map(str::to_lowercase);
        rows.push(row(
            number * 1000 + at,
            check,
            &status.to_lowercase(),
            &json!(conclusion),
        ));
    }
    let again = script["again"].as_array().cloned().unwrap_or_default();
    for (at, name) in (1..).zip(&again) {
        if let Some(check) = checks.iter().find(|c| c["name"] == *name) {
            rows.push(row(number * 1000 + 500 + at, check, "queued", &Value::Null));
        }
    }
    rows
}

/// The id and draft state of a scripted pull request, or its change to ready for review. `None` for
/// any other GraphQL request.
fn ready_for_review(query: &Value) -> Option<Reply> {
    let text = query["query"].as_str()?;
    let variables = &query["variables"];
    let mut scripted = lock(&SCRIPTED);
    if text.contains("markPullRequestReadyForReview") {
        let (repo, number) = variables["id"].as_str()?.split_once('#')?;
        let script = scripted.get_mut(&(repo.to_owned(), number.parse().ok()?))?;
        script["draft"] = json!(false);
        let done =
            json!({"data": {"markPullRequestReadyForReview": {"pullRequest": {"isDraft": false}}}});
        return Some(Reply::json(200, &done));
    }
    if !text.contains("{ id isDraft }") {
        return None;
    }
    let repo = format!(
        "{}/{}",
        variables["owner"].as_str()?,
        variables["name"].as_str()?
    );
    let number = variables["number"].as_u64()?;
    let draft = scripted.get(&(repo.clone(), number))?["draft"] == true;
    let pr = json!({"id": format!("{repo}#{number}"), "isDraft": draft});
    Some(Reply::json(
        200,
        &json!({"data": {"repository": {"pullRequest": pr}}}),
    ))
}

/// The `(owner/name, number)` of each `pr<i>` alias of a PR monitor read, in alias order.
pub fn pr_targets(text: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for i in 0.. {
        let Some(at) = text.find(&format!(" pr{i}: repository(owner: ")) else {
            break;
        };
        let rest = &text[at..];
        let quoted = |key: &str| -> Option<String> {
            let from = rest.find(key)? + key.len();
            let v: String = serde_json::Deserializer::from_str(&rest[from..])
                .into_iter::<String>()
                .next()?
                .ok()?;
            Some(v)
        };
        let number = rest
            .find("pullRequest(number: ")
            .map(|n| &rest[n + "pullRequest(number: ".len()..])
            .and_then(|n| n.split(')').next())
            .and_then(|n| n.trim().parse().ok());
        match (quoted("owner: "), quoted("name: "), number) {
            (Some(owner), Some(name), Some(number)) => {
                out.push((format!("{owner}/{name}"), number))
            }
            _ => break,
        }
    }
    out
}

/// A scripted (or default) PR as the monitor's read asks for it.
fn scripted_pr(repo: &str, number: u64) -> Value {
    let script = SCRIPTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&(repo.to_owned(), number))
        .cloned()
        .unwrap_or_default();
    let state = script["state"].as_str().unwrap_or("OPEN");
    let checks: Vec<Value> = script["checks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|c| {
            json!({"__typename": "CheckRun", "name": c["name"],
                "status": c["status"].as_str().unwrap_or("COMPLETED"),
                "conclusion": c["conclusion"], "detailsUrl": c["url"], "startedAt": c["started"]})
        })
        .collect();
    json!({"pullRequest": {
        "state": state, "merged": state == "MERGED",
        "url": format!("https://github.com/{repo}/pull/{number}"),
        "headRefOid": script["head"].as_str().unwrap_or("h0"),
        "headRefName": script["branch"],
        "baseRefName": script["base"].as_str().unwrap_or("main"),
        "reviewDecision": script["review"],
        "latestOpinionatedReviews": {"nodes": script["reviews"].as_array().cloned().unwrap_or_default()},
        "mergeable": script["mergeable"].as_str().unwrap_or("MERGEABLE"),
        "mergeStateStatus": script["merge_state"].as_str().unwrap_or("CLEAN"),
        "isDraft": script["draft"].as_bool().unwrap_or(false),
        "commits": {"nodes": [{"commit": {"statusCheckRollup":
            if checks.is_empty() { Value::Null } else { json!({"contexts": {"nodes": checks}}) }}}]}
    }})
}

/// The pull requests of `repo` scripted with the head `branch` (#2900), as a list's nodes.
fn scripted_of_branch(repo: &str, branch: &str) -> Vec<Value> {
    lock(&SCRIPTED)
        .iter()
        .filter(|((of, _), script)| of == repo && script["branch"] == json!(branch))
        .map(|((_, number), script)| {
            let mut pr = pull_request();
            pr["number"] = json!(number);
            pr["state"] = json!(script["state"].as_str().unwrap_or("OPEN"));
            pr["isDraft"] = json!(script["draft"].as_bool().unwrap_or(false));
            pr["baseRefName"] = json!("main");
            pr["headRefName"] = json!(branch);
            pr
        })
        .collect()
}

fn graphql(body: &[u8]) -> Reply {
    let query: Value = serde_json::from_slice(body).unwrap_or_default();
    if let Some(reply) = ready_for_review(&query) {
        return reply;
    }
    let text = query["query"].as_str().unwrap_or_default();
    let targets = pr_targets(text);
    if !targets.is_empty() {
        {
            let mut reads = PR_READS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            reads.0 += 1;
            reads.1 += targets.len() as u64;
        }
        let mut data = serde_json::Map::new();
        for (i, (repo, number)) in targets.iter().enumerate() {
            data.insert(format!("pr{i}"), scripted_pr(repo, *number));
        }
        data.insert(
            "rateLimit".into(),
            json!({"remaining":4000,"resetAt":"2026-12-04T10:00:00Z"}),
        );
        return Reply::json(200, &json!({ "data": data }));
    }
    let variable = |key: &str| query["variables"][key].as_str().unwrap_or_default();
    let data = if text.contains("search(type: ISSUE") {
        // `repo:<owner/name> is:issue is:open <text>`, as `micold_core::trackers::github::search_args` asks.
        let asked = variable("q");
        let repo = asked
            .split_whitespace()
            .find_map(|w| w.strip_prefix("repo:"))
            .unwrap_or_default();
        let words = asked.split_whitespace().filter(|w| !w.contains(':'));
        let text = words.collect::<Vec<_>>().join(" ");
        json!({"search":{"nodes": open_issues(repo, Some(&text))}})
    } else if text.contains("issues(") {
        let mut nodes = vec![issue(12, "Login fails"), issue(7, "Slow start")];
        nodes.extend(open_issues(
            &format!("{}/{}", variable("owner"), variable("name")),
            None,
        ));
        json!({"repository":{"issues":{"totalCount":nodes.len(),
            "pageInfo":{"hasNextPage":false,"endCursor":null},
            "nodes":nodes}}})
    } else if text.contains("issue(number") && query["variables"]["n"] == 7 {
        // Open, so a worktree can be created from it (BUG-2222); any other number is #12, closed.
        json!({"repository":{"issue":{"number":7,"title":"Slow start","state":"OPEN",
            "labels":{"nodes":[{"name":"bug"}]},"bodyText":""}}})
    } else if text.contains("issue(number") {
        json!({"repository":{"issue":{"number":12,"title":"Login fails","state":"CLOSED",
            "labels":{"nodes":[]},"bodyText":""}}})
    } else if text.contains("o0: pullRequests") {
        let pr = pull_request();
        json!({"repository":{"o0":{"nodes":[pr]},"r0":{"nodes":[pr]},"m0":{"nodes":[]}},
            "rateLimit":{"remaining":4000,"resetAt":"2026-12-04T10:00:00Z"}})
    } else if text.contains("p0: pullRequests") {
        let repo = format!("{}/{}", variable("owner"), variable("name"));
        let mut nodes = scripted_of_branch(&repo, variable("b0"));
        if nodes.is_empty() {
            let mut pr = pull_request();
            pr["baseRefName"] = json!("main");
            pr["headRefName"] = json!("fix/12_login");
            nodes.push(pr);
        }
        json!({"repository":{"defaultBranchRef":{"name":"main"},"p0":{"nodes":nodes}},
            "rateLimit":{"remaining":4000,"resetAt":"2026-12-04T10:00:00Z"}})
    } else if text.contains("viewer") {
        json!({"viewer":{"login": VIEWER}})
    } else {
        return Reply::json(200, &json!({"errors":[{"message":"unknown query"}]}));
    };
    Reply::json(200, &json!({ "data": data }))
}

fn issue(number: u64, title: &str) -> Value {
    json!({"number":number,"title":title,"updatedAt":"2026-12-01T10:00:00Z",
        "labels":{"nodes":[{"name":"bug"}]},"author":{"login":"octo"}})
}

fn issue_rest(number: u64, title: &str) -> Value {
    json!({"number":number,"title":title,"state":"open","labels":[{"name":"bug"}],"user":{"login":"octo"}})
}

fn pull_request() -> Value {
    json!({"number":30,"title":"Fix login","url":"https://github.com/octo/repo/pull/30",
        "state":"OPEN","isDraft":true,"createdAt":"2026-12-01T10:00:00Z",
        "isCrossRepository":false,"headRefOid":"abc","reviewDecision":"REVIEW_REQUIRED",
        "mergeable":"MERGEABLE","commits":{"nodes":[]}})
}

/// Whether a git request's `Authorization` carries a token the fake accepts: `fake-good*` as a
/// bearer token or as the password of a Basic header (what git sends from a credential helper).
fn git_authorised(authorization: &str) -> bool {
    if let Some(token) = bearer(authorization) {
        return token.starts_with("fake-good");
    }
    let Some(encoded) = authorization.strip_prefix("Basic ") else {
        return false;
    };
    let decoded = base64_decode(encoded.trim());
    String::from_utf8_lossy(&decoded)
        .split_once(':')
        .is_some_and(|(_, password)| password.starts_with("fake-good"))
}

fn base64_decode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut bits, mut have) = (0u32, 0u32);
    for c in text.bytes().filter(|c| *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = (bits << 6) | u32::from(value);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push(u8::try_from((bits >> have) & 0xff).unwrap_or(0));
        }
    }
    out
}

/// How late each fake answers a REST request, by its repositories; the last entry counts.
static SLOW: Mutex<Vec<(PathBuf, std::time::Duration)>> = Mutex::new(Vec::new());

fn slowness(repos: &Path, path: &str) -> Option<std::time::Duration> {
    let slow = lock(&SLOW);
    let of_repos = slow.iter().rev().find(|(of, _)| of == repos);
    of_repos
        .map(|(_, by)| *by)
        .filter(|_| path.starts_with("/repos/"))
}

/// A running fake GitHub (tests): where it listens and what it saw.
pub struct Running {
    /// `http://127.0.0.1:<port>`, the base a daemon clones from.
    pub base: String,
    log: Arc<Mutex<Vec<Seen>>>,
    repos: PathBuf,
}

impl Running {
    /// The pushes served so far, as `(repo, ref, commit, token)`, oldest first (#2199).
    pub fn pushes(&self) -> Vec<(String, String, String, String)> {
        let seen = self.requests_seen();
        pushes(&seen)
            .iter()
            .map(|p| {
                let field = |k: &str| p[k].as_str().unwrap_or_default().to_owned();
                (field("repo"), field("ref"), field("commit"), field("token"))
            })
            .collect()
    }

    fn requests_seen(&self) -> Vec<Seen> {
        self.log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Every REST request whose path starts with `path` answers `status` from now on; 200 ends that.
    pub fn fail(&self, path: &str, status: u16) {
        fail(&self.repos, path, status);
    }

    /// Every REST request answers `by` late from now on, as over a slow connection; zero ends that.
    pub fn slow(&self, by: std::time::Duration) {
        lock(&SLOW).push((self.repos.clone(), by));
    }

    /// `repo` was renamed: a request by this name is sent on to the repository's number.
    pub fn rename(&self, repo: &str) {
        number_of(&self.repos, repo, true);
    }

    /// Issue `number` of `repo` was transferred to `other`, where it is `there`.
    pub fn transfer(&self, repo: &str, number: u64, other: &str, there: u64) {
        let other = number_of(&self.repos, other, false);
        let to = format!("/repositories/{other}/issues/{there}");
        self.send_on(&format!("/repos/{repo}/issues/{number}"), &to);
    }

    /// A request of `path` is sent on `to` another path or, as a whole URL, to another host.
    pub fn send_on(&self, path: &str, to: &str) {
        lock(&MOVED).push((self.repos.clone(), path.to_owned(), to.to_owned()));
    }

    /// The issue `number` of `repo` has these labels. Every fake of the process shows them.
    pub fn label(&self, repo: &str, number: u64, labels: &[&str]) {
        let labels = labels.iter().map(|&l| l.to_owned()).collect();
        lock(&LABELS).insert((repo.to_owned(), number), labels);
    }

    /// The issue `number` of `repo` is `state`, `open` or `closed`. Every fake of the process shows it.
    pub fn issue_is(&self, repo: &str, number: u64, state: &str) {
        set_issue(repo, number, Some(state), None);
    }

    /// Issue `number` of `repo` is open and has this title, text and labels. Every fake of the
    /// process shows it.
    pub fn file(&self, repo: &str, number: u64, title: &str, body: &str, labels: &[&str]) {
        self.label(repo, number, labels);
        let mut issues = lock(&ISSUES);
        issues.retain(|i| !(i["repo"] == json!(repo) && i["number"] == json!(number)));
        issues.push(
            json!({"repo": repo, "number": number, "title": title, "body": body,
            "state": "open"}),
        );
    }

    /// The next filing of an issue with this title is not answered as GitHub would: 502.
    pub fn refuse_filing(&self, title: &str) {
        lock(&REFUSED_TITLES).push(title.to_owned());
    }

    /// The timeline of `issue` of `repo` says that the merged pull request `pr` names it.
    pub fn referenced(&self, repo: &str, issue: u64, pr: u64) {
        super::fake_github_epic::references(repo, issue, pr);
    }

    /// Pull request `number` of `repo` reads as `script` says, as after `POST /__pr`. Every fake of the
    /// process shows it.
    pub fn pull(&self, repo: &str, number: u64, script: Value) {
        lock(&SCRIPTED).insert((repo.to_owned(), number), script);
    }

    /// Every request so far, oldest first.
    pub fn requests(&self) -> Vec<Seen> {
        self.log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

/// Serve `repos` on a free loopback port in background threads until the process ends. With
/// `private_git`, git requests without a `fake-good*` token get 401: a private repository.
pub fn start(repos: &Path, private_git: bool) -> Running {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
    let base = format!("http://{}", listener.local_addr().expect("a local address"));
    let log = Arc::new(Mutex::new(Vec::<Seen>::new()));
    let repos = repos.to_path_buf();
    let (served, of) = (Arc::clone(&log), repos.clone());
    std::thread::spawn(move || accept_loop(&listener, &of, &served, private_git));
    Running { base, log, repos }
}

/// Accept connections on `listener` forever, one thread each.
pub fn accept_loop(
    listener: &TcpListener,
    repos: &Path,
    log: &Arc<Mutex<Vec<Seen>>>,
    private_git: bool,
) {
    for stream in listener.incoming().flatten() {
        let (log, repos) = (Arc::clone(log), repos.to_path_buf());
        std::thread::spawn(move || serve(stream, &repos, &log, private_git));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2814: an issue's scripted labels are read, and its comment is added once and edited in place.
    #[test]
    fn a_scripted_pull_request_is_made_ready_and_merged_once_at_its_head() {
        let ask = |method: &str, path: &str, body: Value| {
            let request = Request {
                method: method.to_owned(),
                target: path.to_owned(),
                headers: Vec::new(),
                body: body.to_string().into_bytes(),
            };
            let reply = route(&request, "Bearer fake-good", Path::new("/nowhere"), false);
            let answer: Value = serde_json::from_slice(&reply.body).unwrap_or_default();
            (reply.status, answer)
        };
        let script = json!({"repo": "octo/merge", "number": 5, "head": "h1", "draft": true});
        script_pr(script.to_string().as_bytes());
        let merge = "/repos/octo/merge/pulls/5/merge";
        let at = |sha: &str| json!({"sha": sha, "merge_method": "squash"});
        assert_eq!(ask("PUT", merge, at("h1")).0, 405, "a draft");
        let read = json!({"query": "query { repository { pullRequest { id isDraft } } }",
            "variables": {"owner": "octo", "name": "merge", "number": 5}});
        let (_, seen) = ask("POST", "/graphql", read);
        let pr = &seen["data"]["repository"]["pullRequest"];
        assert_eq!(pr["isDraft"], true, "{seen}");
        let ready = json!({"query": "mutation { markPullRequestReadyForReview }",
            "variables": {"id": pr["id"]}});
        assert_eq!(ask("POST", "/graphql", ready).0, 200);
        assert_eq!(ask("PUT", merge, at("h0")).0, 409, "another head");
        assert_eq!(ask("PUT", merge, at("h1")).0, 200);
        assert_eq!(ask("PUT", merge, at("h1")).0, 405, "once");
    }

    /// #3062: a failed job of a scripted pull request is run again, and the flow label of an issue is
    /// written.
    #[test]
    fn a_check_is_read_and_run_again_and_a_label_is_written() {
        let ask = |method: &str, path: &str, body: Value| {
            let request = Request {
                method: method.to_owned(),
                target: path.to_owned(),
                headers: Vec::new(),
                body: body.to_string().into_bytes(),
            };
            let reply = route(&request, "Bearer fake-good", Path::new("/nowhere"), false);
            let answer: Value = serde_json::from_slice(&reply.body).unwrap_or_default();
            (reply.status, answer)
        };
        let checks = json!([{"name": "a test", "conclusion": "FAILURE"},
            {"name": "outside", "conclusion": "FAILURE", "app": "ci"},
            {"name": "mine", "conclusion": "FAILURE", "rerun": "forbidden"}]);
        let script = json!({"repo": "octo/again", "number": 3, "head": "c1", "checks": checks});
        script_pr(script.to_string().as_bytes());
        let (_, pull) = ask("GET", "/repos/octo/again/pulls/3", Value::Null);
        assert_eq!(pull["head"]["sha"], "c1", "{pull}");
        let runs = "/repos/octo/again/commits/c1/check-runs?check_name=a%20test";
        let (_, before) = ask("GET", runs, Value::Null);
        assert_eq!(before["total_count"], 1, "{before}");
        assert_eq!(before["check_runs"][0]["conclusion"], "failure");
        assert_eq!(before["check_runs"][0]["app"]["slug"], "github-actions");
        let job = before["check_runs"][0]["id"].as_u64().unwrap();
        let again = |job: u64| format!("/repos/octo/again/actions/jobs/{job}/rerun");
        assert_eq!(ask("POST", &again(job), json!({})).0, 201);
        let (_, after) = ask("GET", runs, Value::Null);
        assert_eq!(after["total_count"], 2, "{after}");
        assert!(after["check_runs"][1]["id"].as_u64() > Some(job), "{after}");
        assert_eq!(after["check_runs"][1]["status"], "queued");
        assert_eq!(
            ask("POST", &again(job + 2), json!({})).0,
            403,
            "not allowed"
        );
        assert_eq!(ask("POST", &again(1), json!({})).0, 404, "no such job");

        let labels = "/repos/octo/again/issues/9/labels";
        ask(
            "POST",
            labels,
            json!({"labels": ["flow:bug", "flow:chore"]}),
        );
        let dropped = format!("{labels}/flow%3Achore");
        assert_eq!(ask("DELETE", &dropped, Value::Null).0, 200);
        assert_eq!(ask("DELETE", &dropped, Value::Null).0, 404);
        let (_, issue) = ask("GET", "/repos/octo/again/issues/9", Value::Null);
        assert_eq!(issue["labels"], json!([{"name": "flow:bug"}]));
        let comments = "/repos/octo/again/issues/9/comments";
        let (_, comment) = ask("POST", comments, json!({"body": "one"}));
        let removed = format!("/repos/octo/again/issues/comments/{}", comment["id"]);
        assert_eq!(ask("DELETE", &removed, Value::Null).0, 204);
        assert_eq!(ask("GET", comments, Value::Null).1, json!([]));
    }

    #[test]
    fn scripted_runs_are_read_over_rest() {
        let run = json!({"id": 1, "workflow_id": 7, "branch": "main", "status": "completed"});
        let script = json!({"repo": "octo/runs", "runs": [run]});
        assert_eq!(script_runs(script.to_string().as_bytes()).status, 200);
        assert_eq!(script_runs(b"{}").status, 400);
        let request = Request {
            method: "GET".to_owned(),
            target: "/repos/octo/runs/actions/runs?branch=main".to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
        };
        let reply = route(&request, "Bearer fake-good", Path::new("/nowhere"), false);
        let answer: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!((reply.status, &answer["total_count"]), (200, &json!(1)));
    }

    #[test]
    fn the_model_answers_by_the_rules_that_were_set_and_keeps_what_it_was_asked() {
        let ask = |method: &str, path: &str, body: Value| {
            let reply = model(&Request {
                method: method.to_owned(),
                target: path.to_owned(),
                headers: Vec::new(),
                body: body.to_string().into_bytes(),
            });
            (reply.status, String::from_utf8(reply.body).unwrap())
        };
        assert_eq!(ask("POST", "/__model", json!([{"lst": "x"}])).0, 400);
        let rules = json!([{"last": "start", "answer": {"text": "begun"}}]);
        assert_eq!(ask("POST", "/__model", rules.clone()).0, 200);
        let body = json!({"model": "m", "messages": [{"role": "user", "content": "start"}]});
        let (status, said) = ask("POST", "/v1/messages?beta=true", body.clone());
        assert!(status == 200 && said.contains("begun"), "{said}");
        assert_eq!(
            ask("POST", "/v1/messages/count_tokens", body.clone()).0,
            200
        );
        let asked = || serde_json::from_str::<Value>(&ask("GET", "/__model", Value::Null).1);
        assert_eq!(asked().unwrap(), json!([body]));
        ask("POST", "/__model", rules);
        assert_eq!(asked().unwrap(), json!([]));
    }

    #[test]
    fn an_issue_keeps_its_labels_and_comments() {
        let ask = |method: &str, target: &str, body: Value| {
            let reply = issue_request(&Request {
                method: method.into(),
                target: target.into(),
                headers: Vec::new(),
                body: body.to_string().into_bytes(),
            })
            .expect("an issue request");
            let body: Value = serde_json::from_slice(&reply.body).unwrap();
            (reply.status, body)
        };
        let issue = "/repos/octo/labels/issues/7";
        assert_eq!(ask("GET", issue, Value::Null).1["labels"], json!([]));
        script_issue(br#"{"repo":"octo/labels","number":7,"labels":["fast-path"]}"#);
        assert_eq!(
            ask("GET", issue, Value::Null).1["labels"],
            json!([{"name": "fast-path"}])
        );
        assert_eq!(ask("GET", issue, Value::Null).1["state"], "open");
        assert_eq!(ask("PATCH", issue, json!({"state": "closed"})).0, 200);
        let closed = ask("GET", issue, Value::Null).1;
        assert_eq!(
            (&closed["state"], &closed["title"]),
            (&json!("closed"), &json!("Issue 7"))
        );
        assert_eq!(ask("PATCH", issue, json!({"state": "gone"})).0, 422);
        let (status, made) = ask("POST", &format!("{issue}/comments"), json!({"body": "one"}));
        assert_eq!(status, 201);
        let comment = format!("/repos/octo/labels/issues/comments/{}", made["id"]);
        assert_eq!(ask("PATCH", &comment, json!({"body": "two"})).0, 200);
        let page = |n: u8| format!("{issue}/comments?per_page=100&page={n}");
        let (_, listed) = ask("GET", &page(1), Value::Null);
        assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
        assert_eq!(listed[0]["body"], "two");
        assert_eq!(ask("GET", &page(2), Value::Null).1, json!([]));
        assert_eq!(
            ask(
                "PATCH",
                "/repos/octo/labels/issues/comments/99999",
                json!({"body": "x"})
            )
            .0,
            404
        );
    }

    /// #3060: the files of a branch are read from the bare repository, all of one commit, and a scripted
    /// failure answers until it is taken away.
    #[test]
    fn a_branch_a_tree_and_a_file_are_read_from_the_repository() {
        let dir = tempfile::tempdir().unwrap();
        let repos = dir.path().join("repos");
        seed_repo(&repos, "octo/files");
        let ask = |method: &str, target: &str| {
            let request = Request {
                method: method.into(),
                target: format!("/repos/octo/files{target}"),
                headers: Vec::new(),
                body: Vec::new(),
            };
            let reply = route(&request, "Bearer fake-good", &repos, false);
            let body: Value = serde_json::from_slice(&reply.body).unwrap();
            (reply.status, body)
        };
        assert_eq!(ask("GET", "").1["default_branch"], "main");
        let (status, head) = ask("GET", "/git/ref/heads/main");
        assert_eq!((status, &head["object"]["type"]), (200, &json!("commit")));
        let sha = head["object"]["sha"].as_str().unwrap();
        let (_, tree) = ask("GET", &format!("/git/trees/{sha}?recursive=1"));
        let file = &tree["tree"][0];
        assert_eq!(
            (&file["path"], &file["mode"], &file["type"]),
            (&json!("README.md"), &json!("100644"), &json!("blob"))
        );
        let blob = format!("/git/blobs/{}", file["sha"].as_str().unwrap());
        let content = ask("GET", &blob).1["content"].as_str().unwrap().to_owned();
        assert_eq!(base64_decode(&content), b"# hello from the fake GitHub\n");
        assert_eq!(ask("GET", "/git/ref/heads/gone").0, 404);

        let fail = |status: u16| {
            let script = json!({"path": "/repos/octo/files/git/ref", "status": status});
            script_failure(&repos, script.to_string().as_bytes());
        };
        fail(502);
        assert_eq!(ask("GET", "/git/ref/heads/main").0, 502);
        assert_eq!(ask("GET", &blob).0, 200, "of its path alone");
        fail(200);
        assert_eq!(ask("GET", "/git/ref/heads/main").0, 200);
    }

    fn run_git(dir: &Path, args: &[&str]) -> std::process::Output {
        Command::new("git")
            .current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "credential.helper=",
            ])
            .args(args)
            .output()
            .expect("git runs")
    }

    /// A clone of `octo/repo` with one new commit, and the fake serving it.
    fn stand() -> (tempfile::TempDir, Running, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let repos = dir.path().join("repos");
        seed(&repos);
        let forge = start(&repos, false);
        let work = dir.path().join("work");
        let cloned = run_git(
            dir.path(),
            &[
                "clone",
                "-q",
                &format!("{}/octo/repo.git", forge.base),
                "work",
            ],
        );
        assert!(cloned.status.success(), "{cloned:?}");
        std::fs::write(work.join("new.txt"), "pushed\n").unwrap();
        run_git(&work, &["add", "new.txt"]);
        assert!(run_git(&work, &["commit", "-q", "-m", "add"])
            .status
            .success());
        (dir, forge, work)
    }

    /// A cache that CI restores keeps the folders of a repository and not its files.
    #[test]
    fn a_repository_that_lost_its_files_is_seeded_again_and_a_whole_one_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("octo/repo.git");
        for folder in ["objects/pack", "refs/heads"] {
            std::fs::create_dir_all(bare.join(folder)).unwrap();
        }
        let head = || git_read(&bare, &["rev-parse", "--verify", "refs/heads/main"]);
        seed(dir.path());
        let first = head().expect("a branch main");
        git(&bare, &["branch", "kept"]);
        seed(dir.path());
        assert_eq!(head(), Some(first.clone()));
        let kept = git_read(&bare, &["rev-parse", "--verify", "refs/heads/kept"]);
        assert_eq!(kept, Some(first));
    }

    /// #2816: a repository answers what the token may do there, `gh` is told whose the token is, and
    /// a silent token gets no answer.
    #[test]
    fn a_repository_answers_the_permissions_of_the_token() {
        let dir = tempfile::tempdir().unwrap();
        let repos = dir.path().join("repos");
        seed(&repos);
        let forge = start(&repos, false);
        let addr = forge.base.trim_start_matches("http://").parse().unwrap();
        let get = |path: &str, authorization: &str| {
            crate::fleet::cluster::http_get_with(addr, path, &[("Authorization", authorization)])
        };
        let push = |authorization: &str| {
            let reply = get("/repos/octo/repo", authorization).expect("an answer");
            assert_eq!(reply.status, 200, "{}", reply.body);
            serde_json::from_str::<Value>(&reply.body).unwrap()["permissions"]["push"].clone()
        };
        assert_eq!(push("Bearer fake-good-a"), true);
        assert_eq!(push("token fake-good-a"), true);
        assert_eq!(push("Bearer fake-good-ro-a"), false);
        let status = |path: &str, authorization: &str| get(path, authorization).unwrap().status;
        assert_eq!(status("/repos/octo/none", "Bearer fake-good-a"), 404);
        assert_eq!(status("/repos/octo/repo", "Bearer revoked"), 401);
        assert_eq!(status("/", "token fake-good-a"), 200);

        let mut held = TcpStream::connect(addr).unwrap();
        held.write_all(
            b"GET /repos/octo/repo HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer fake-good-silent\r\n\r\n",
        )
        .unwrap();
        let patience = std::time::Duration::from_secs(1);
        held.set_read_timeout(Some(patience)).unwrap();
        let waited = held
            .read(&mut [0; 1])
            .expect_err("neither an answer nor a hang-up");
        assert!(
            matches!(
                waited.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
            "{waited}"
        );
    }

    #[test]
    fn a_bound_token_works_on_its_repositories_only() {
        let (_dir, fake, clone) = stand();
        let addr = fake.base.trim_start_matches("http://").parse().unwrap();
        let bound = crate::fleet::cluster::http_post(
            addr,
            "/__bind",
            &[],
            r#"{"token":"fake-good-bound","repos":["octo/other"]}"#,
        )
        .unwrap();
        assert_eq!(bound.status, 200);
        let push = |token: &str, branch: &str| {
            let url = run_git(&clone, &["remote", "get-url", "origin"]);
            let url = String::from_utf8_lossy(&url.stdout)
                .trim()
                .replace("http://", &format!("http://x-access-token:{token}@"));
            run_git(&clone, &["push", "-q", &url, &format!("HEAD:{branch}")])
                .status
                .success()
        };
        let rest = |token: &str| {
            let auth = format!("Bearer {token}");
            crate::fleet::cluster::http_get_with(
                addr,
                "/repos/octo/repo",
                &[("Authorization", &auth)],
            )
            .unwrap()
            .status
        };
        assert_eq!(rest("fake-good-bound"), 404);
        assert!(!push("fake-good-bound", "refs/heads/bound"));
        assert_eq!(rest("fake-good-free"), 200);
        assert!(push("fake-good-free", "refs/heads/free"));
    }

    #[test]
    fn a_push_with_a_good_token_is_accepted_and_recorded_with_the_token() {
        let (_dir, forge, work) = stand();
        let url = format!(
            "{}/octo/repo.git",
            forge
                .base
                .replace("http://", "http://x-access-token:fake-good-push@")
        );
        let pushed = run_git(&work, &["push", &url, "HEAD:refs/heads/feature"]);
        assert!(pushed.status.success(), "{pushed:?}");
        let head = String::from_utf8(run_git(&work, &["rev-parse", "HEAD"]).stdout).unwrap();
        assert_eq!(
            forge.pushes(),
            [(
                "octo/repo".to_owned(),
                "refs/heads/feature".to_owned(),
                head.trim().to_owned(),
                "fake-good-push".to_owned()
            )]
        );
    }

    /// #3061: a pull request that is scripted before its branch is pushed is at what is pushed.
    #[test]
    fn a_pull_request_scripted_as_pushed_is_at_the_next_push_of_a_worker() {
        let (_dir, forge, work) = stand();
        forge.pull("octo/repo", 3061, json!({"head": "pushed"}));
        let good = "http://x-access-token:fake-good-push@";
        let url = format!("{}/octo/repo.git", forge.base.replace("http://", good));
        for branch in ["main", "feature"] {
            let to = format!("HEAD:refs/heads/{branch}");
            assert!(run_git(&work, &["push", &url, &to]).status.success());
        }
        let head = String::from_utf8(run_git(&work, &["rev-parse", "HEAD"]).stdout).unwrap();
        let read = scripted_pr("octo/repo", 3061);
        let pr = &read["pullRequest"];
        assert_eq!(pr["headRefOid"], head.trim());
        assert_eq!(pr["headRefName"], "feature");
    }

    /// #3061: the flow without a review is there beside the first commit, also in a repository that had none.
    #[test]
    fn a_repository_is_seeded_with_the_flow_without_a_review() {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("octo/repo.git");
        seed(dir.path());
        seed_review_skipped(dir.path(), "octo/repo");
        let (file, text) = REVIEW_SKIPPED;
        let read = git_read(&bare, &["show", &format!("refs/heads/main:{file}")]);
        assert_eq!(read, Some(text.into()));
        assert!(git_read(&bare, &["show", "refs/heads/main:README.md"]).is_some());
    }

    #[test]
    fn a_push_without_a_token_or_with_a_bad_one_is_refused_and_not_recorded() {
        let (_dir, forge, work) = stand();
        let anonymous = format!("{}/octo/repo.git", forge.base);
        let bad = format!(
            "{}/octo/repo.git",
            forge.base.replace("http://", "http://x:fake-403@")
        );
        for url in [anonymous, bad] {
            let pushed = run_git(&work, &["push", &url, "HEAD:refs/heads/feature"]);
            assert!(!pushed.status.success(), "{url}: {pushed:?}");
        }
        assert!(forge.pushes().is_empty());
    }

    #[test]
    fn a_filed_issue_is_read_listed_and_found_until_it_is_closed() {
        use micold_core::trackers::github::{
            list_args, parse_list_page, parse_search, search_args, GithubRepo,
        };
        let request = |method: &str, target: &str, body: &str| Request {
            method: method.into(),
            target: target.into(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        };
        let parsed = |reply: Reply| -> Value { serde_json::from_slice(&reply.body).unwrap() };
        let filed = parsed(
            file_issue(&request(
                "POST",
                "/repos/octo/filing/issues",
                r#"{"title":"Crash on save","body":"It crashes with a zebra"}"#,
            ))
            .expect("a filing"),
        );
        let number = filed["number"].as_u64().expect("a number");
        let read = |number| {
            parsed(
                issue_request(&request(
                    "GET",
                    &format!("/repos/octo/filing/issues/{number}"),
                    "",
                ))
                .expect("a read"),
            )
        };
        assert_eq!(read(number)["title"], json!("Crash on save"));
        assert_eq!(read(number)["body"], json!("It crashes with a zebra"));
        assert_eq!(read(number)["html_url"], filed["html_url"]);

        // The documents and variables the product sends, answered in the shape it parses.
        let repo = GithubRepo::parse_entry("octo/filing").unwrap();
        let ask = |args: Vec<String>| {
            let fields: Vec<(&str, &str)> = args.iter().filter_map(|a| a.split_once('=')).collect();
            let of = |key: &str| fields.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
            let variables: serde_json::Map<String, Value> = fields
                .iter()
                .filter(|(k, _)| *k != "query")
                .map(|(k, v)| ((*k).to_owned(), json!(v)))
                .collect();
            graphql(
                json!({"query": of("query"), "variables": variables})
                    .to_string()
                    .as_bytes(),
            )
            .body
        };
        let listed = || -> Vec<u64> {
            let page = parse_list_page(&ask(list_args(&repo, None))).unwrap();
            page.issues.iter().map(|i| i.number()).collect()
        };
        let found = |text: &str| -> Vec<u64> {
            let hits = parse_search(&ask(search_args(&repo, text))).unwrap();
            hits.iter().map(|i| i.number()).collect()
        };
        assert!(listed().contains(&number), "{:?}", listed());
        assert_eq!(found("zebra"), [number]);
        assert!(found("giraffe").is_empty());

        let close = json!({"repo":"octo/filing","number":number,"title":"Crash on save",
            "body":"It crashes with a zebra","state":"closed"});
        let _ = script_issue(close.to_string().as_bytes());
        assert_eq!(read(number)["state"], json!("closed"));
        assert!(!listed().contains(&number));
        assert!(found("zebra").is_empty());

        let untitled = file_issue(&request("POST", "/repos/octo/filing/issues", "{}"));
        assert_eq!(untitled.expect("a filing").status, 422);
    }

    #[test]
    fn a_monitor_read_answers_each_alias_from_its_script() {
        use micold_core::coordination::pr_monitor::{
            parse_read, read_query, Ci, PrRead, PrState, PrTarget,
        };
        let target = |name: &str, number| PrTarget {
            owner: "octo".into(),
            name: name.into(),
            number,
        };
        let doc = read_query(&[target("scripted", 12), target("scripted", 13)]);
        assert_eq!(
            pr_targets(&doc),
            vec![
                ("octo/scripted".to_owned(), 12),
                ("octo/scripted".to_owned(), 13)
            ]
        );
        let _ = script_pr(
            br#"{"repo":"octo/scripted","number":12,"state":"OPEN","head":"b",
                "checks":[{"name":"build","conclusion":"FAILURE"}]}"#,
        );
        let body = json!({ "query": doc }).to_string();
        let reply: Value = serde_json::from_slice(&graphql(body.as_bytes()).body).unwrap();
        match parse_read(&reply["data"], 0) {
            PrRead::Read {
                state,
                ci,
                failing_checks,
                head,
                ..
            } => {
                assert_eq!((state, ci), (PrState::Open, Ci::Failing));
                assert_eq!(failing_checks, vec!["build".to_owned()]);
                assert_eq!(head.as_deref(), Some("b"));
            }
            other => panic!("{other:?}"),
        }
        match parse_read(&reply["data"], 1) {
            PrRead::Read { ci, head, .. } => {
                assert_eq!((ci, head.as_deref()), (Ci::None, Some("h0")))
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_refs_of_a_receive_pack_request_are_read_from_its_pkt_lines() {
        let first = format!(
            "{} {} refs/heads/a\0report-status",
            "0".repeat(40),
            "1".repeat(40)
        );
        let second = format!("{} {} refs/heads/b", "1".repeat(40), "2".repeat(40));
        let pkt = |s: &str| format!("{:04x}{s}", s.len() + 4);
        let body = format!("{}{}0000PACK", pkt(&first), pkt(&second));
        assert_eq!(
            pushed_refs(body.as_bytes()),
            [
                ("refs/heads/a".to_owned(), "1".repeat(40)),
                ("refs/heads/b".to_owned(), "2".repeat(40))
            ]
        );
        assert!(pushed_refs(b"").is_empty());
    }
}
