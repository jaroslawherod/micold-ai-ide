//! A fake GitHub for the local stack and the kind e2e (#2126 M3, FR-021; tests only, never in a
//! release image): REST (issues, pulls, check runs, a pull request's diff), `POST /graphql` (the
//! documents the orchestrator sends in place of `gh api`) and git smart-HTTP over bare repositories
//! it creates at start, through `git http-backend`. It logs the `Authorization` header of every
//! request, and `GET /__requests` returns that log, so a test can say which token each request used.
//!
//!   micold-fake-github [--listen 0.0.0.0:8080] [--repos /srv/git]
//!
//! A bearer token starting with `fake-good` is accepted; any other gets 401, and one named
//! `fake-<status>` (for example `fake-403`) gets that status. A request with no `Authorization`
//! header is accepted only for git, which GitHub serves anonymously for a public repository.
//! The repository `octo/repo` exists, with a `main` branch and one commit.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

const DIFF: &str = "diff --git a/src/z.rs b/src/z.rs\n\
index 1111111..2222222 100644\n\
--- a/src/z.rs\n\
+++ b/src/z.rs\n\
@@ -1 +1,2 @@\n\
-old\n\
+new\n\
+more\n";

/// One request as the log keeps it.
#[derive(Clone)]
struct Seen {
    method: String,
    path: String,
    authorization: String,
}

struct Request {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }

    fn query(&self) -> &str {
        self.target.split_once('?').map_or("", |(_, q)| q)
    }
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn json(status: u16, body: &Value) -> Self {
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

fn main() {
    let mut listen = "0.0.0.0:8080".to_owned();
    let mut repos = PathBuf::from("/srv/git");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next().expect("--listen needs an address"),
            "--repos" => repos = PathBuf::from(args.next().expect("--repos needs a directory")),
            other => panic!("unknown argument {other}"),
        }
    }
    seed(&repos);
    let listener = TcpListener::bind(&listen).unwrap_or_else(|e| panic!("bind {listen}: {e}"));
    eprintln!(
        "fake-github: listening on {listen}, repositories in {}",
        repos.display()
    );
    let log = Arc::new(Mutex::new(Vec::<Seen>::new()));
    for stream in listener.incoming().flatten() {
        let (log, repos) = (Arc::clone(&log), repos.clone());
        std::thread::spawn(move || serve(stream, &repos, &log));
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
fn seed(repos: &Path) {
    let bare = repos.join("octo/repo.git");
    if bare.exists() {
        return;
    }
    let work = repos.join("octo/.seed");
    std::fs::create_dir_all(&work).expect("a seed directory");
    git(&work, &["init", "-q", "-b", "main"]);
    std::fs::write(work.join("README.md"), "# hello from the fake GitHub\n").expect("README");
    git(&work, &["add", "README.md"]);
    git(&work, &["commit", "-q", "-m", "first commit"]);
    let bare_arg = bare.to_str().expect("a UTF-8 path");
    git(&work, &["clone", "-q", "--bare", ".", bare_arg]);
    std::fs::remove_dir_all(&work).expect("the seed removed");
}

fn serve(mut stream: TcpStream, repos: &Path, log: &Mutex<Vec<Seen>>) {
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let authorization = request
        .header("authorization")
        .unwrap_or_default()
        .to_owned();
    let reply = if request.path() == "/__requests" {
        let seen = log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rows: Vec<Value> = seen
            .iter()
            .map(|s| json!({"method": s.method, "path": s.path, "authorization": s.authorization}))
            .collect();
        Reply::json(200, &Value::Array(rows))
    } else {
        log.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Seen {
                method: request.method.clone(),
                path: request.path().to_owned(),
                authorization: authorization.clone(),
            });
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
        route(&request, &authorization, repos)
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

fn read_request(stream: &mut TcpStream) -> Option<Request> {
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

fn route(request: &Request, authorization: &str, repos: &Path) -> Reply {
    if let Some(reply) = git_http(request, repos) {
        return reply;
    }
    let token = authorization.strip_prefix("Bearer ").unwrap_or_default();
    if !token.starts_with("fake-good") {
        let status = token
            .strip_prefix("fake-")
            .and_then(|s| s.parse().ok())
            .unwrap_or(401);
        return Reply::json(status, &json!({"message": "Bad credentials"}));
    }
    let path = request.path();
    if request.method == "POST" && path == "/graphql" {
        return graphql(&request.body);
    }
    if request.method != "GET" {
        return Reply::json(404, &json!({"message": "Not Found"}));
    }
    match path {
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

/// `git http-backend` as a CGI for `/<owner>/<repo>[.git]/...` when that bare repository exists.
fn git_http(request: &Request, repos: &Path) -> Option<Reply> {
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

fn graphql(body: &[u8]) -> Reply {
    let query: Value = serde_json::from_slice(body).unwrap_or_default();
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
