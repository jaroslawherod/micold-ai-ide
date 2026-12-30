//! GitHub over HTTP with one token: what the daemon's background reads and the orchestrator's own
//! reads and writes send, shared by both. It sends the very requests `gh api` sends and answers as
//! `gh` would.

use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use micold_core::access::scoped_credential::pat::ApiBase;
use micold_core::access::scoped_credential::SecretToken;
use micold_core::platform::process::RunOutcome;
use micold_core::trackers::github::GhRunner;
use serde_json::Value;

use crate::trackers::github_reads::GithubRefusal;

/// The environment variable that points the reads at another GitHub API (tests and kind only).
pub const API_URL_ENV: &str = "MICOLD_GITHUB_API_URL";

/// [`API_URL_ENV`] when set and not blank, else GitHub's API; no trailing `/`.
pub fn base_url() -> String {
    ApiBase::new(&std::env::var(API_URL_ENV).unwrap_or_default())
        .as_str()
        .to_owned()
}

/// How long one request may take.
pub const TIMEOUT: Duration = Duration::from_secs(30);
/// How often a read follows GitHub to where a repository went.
const REDIRECTS: usize = 3;
/// How many connections wait for the next request: a start reads as many files at once.
const IDLE_CONNECTIONS: usize = 8;

/// What sends every request: they share its connections, so only the first to a host waits for a
/// connection to be made (#3228). The token goes with each request, never with the connection.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .max_idle_connections_per_host(IDLE_CONNECTIONS)
        .http_status_as_error(false)
        .build()
        .new_agent()
});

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

/// `path` as its repository (`repos/{owner}/{name}` or `repositories/{id}`) and what is asked of it.
fn in_repository(path: &str) -> Option<(&str, &str)> {
    let parts = match path.split('/').next()? {
        "repos" => 3,
        "repositories" => 2,
        _ => return None,
    };
    let mut ends = path.match_indices(['/', '?']);
    let end = ends.nth(parts - 1).map_or(path.len(), |(at, _)| at);
    Some(path.split_at(end))
}

/// The number GitHub gives the repository of `path`, when the path names it by that.
fn repository_id(path: &str) -> Option<&str> {
    in_repository(path)?.0.strip_prefix("repositories/")
}

/// What becomes of a read that GitHub sends on.
enum Moved {
    /// It goes on there.
    Follow,
    /// It does not: the place is not of what was asked for.
    Stay,
    /// GitHub refused, or failed, the look that decides it, and that is the answer to the read.
    Failed(u16, serde_json::Value),
}

/// `gh api` requests sent over HTTP to `base` with one token, as `gh` would print and exit
/// (`--include` answers with their status line and headers). It keeps the status of the last
/// answer, so a refusal names what GitHub said to the request that failed, not to an earlier one
/// the read took in its stride (a 404 for a file a pull request added).
pub struct HttpGh {
    base: String,
    token: SecretToken,
    last_status: Mutex<Option<u16>>,
    /// When every request is over, whatever [`TIMEOUT`] leaves it.
    until: Option<Instant>,
}

impl std::fmt::Debug for HttpGh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpGh")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

/// One `gh api` request, from its arguments.
#[derive(Debug, Default)]
struct GhRequest {
    path: String,
    include: bool,
    accept: Option<String>,
    fields: serde_json::Map<String, serde_json::Value>,
}

impl GhRequest {
    /// `args` after `gh`: `api`, then `--hostname <h>`, `--include`, `-H <header>`, `-f k=v`,
    /// `-F k=v` and the path (`graphql` for a query). `None` for anything else.
    fn parse(args: &[String]) -> Option<Self> {
        let mut args = args.iter().map(String::as_str);
        if args.next()? != "api" {
            return None;
        }
        let mut request = Self::default();
        while let Some(arg) = args.next() {
            match arg {
                "--hostname" => {
                    args.next()?;
                }
                "--include" | "-i" => request.include = true,
                "-H" => {
                    let (name, value) = args.next()?.split_once(':')?;
                    if name.trim().eq_ignore_ascii_case("accept") {
                        request.accept = Some(value.trim().to_owned());
                    }
                }
                "-f" => {
                    let (key, value) = args.next()?.split_once('=')?;
                    request.fields.insert(key.to_owned(), value.into());
                }
                "-F" => {
                    let (key, value) = args.next()?.split_once('=')?;
                    request.fields.insert(key.to_owned(), typed(value));
                }
                path if !path.starts_with('-') && request.path.is_empty() => {
                    path.clone_into(&mut request.path);
                }
                _ => return None,
            }
        }
        (!request.path.is_empty()).then_some(request)
    }
}

/// A `-F` value as `gh` types it: a boolean, `null`, an integer, else the text.
fn typed(value: &str) -> serde_json::Value {
    match value {
        "true" => true.into(),
        "false" => false.into(),
        "null" => serde_json::Value::Null,
        _ => value
            .parse::<i64>()
            .map_or_else(|_| value.into(), serde_json::Value::from),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl HttpGh {
    /// Requests to `base` with `token`.
    pub fn new(base: &str, token: SecretToken) -> Self {
        Self {
            base: ApiBase::new(base).as_str().to_owned(),
            token,
            last_status: Mutex::new(None),
            until: None,
        }
    }

    /// Where an answer with `status` and `location` sends a read, as a path below [`Self::base`]: GitHub
    /// answers so for a repository that was renamed or transferred. `None` for a place that is not below
    /// it, which must not see the token.
    fn moved_to(&self, status: u16, location: Option<&str>) -> Option<String> {
        let location = location.filter(|_| matches!(status, 301 | 302 | 307 | 308))?;
        let path = location.strip_prefix(&self.base)?.strip_prefix('/')?;
        Some(path.to_owned())
    }

    /// Whether a read of `path` goes on at `moved`. GitHub sends the reader of an issue that was transferred
    /// on as it does for a repository that was renamed, but that is an issue of another repository, by
    /// another number: only the same number of the same repository is the issue that was asked for.
    fn goes_on(&self, path: &str, moved: &str) -> Result<Moved, NoAnswer> {
        let follow_if = |same| if same { Moved::Follow } else { Moved::Stay };
        let Some((repository, issue)) =
            in_repository(path).filter(|(_, rest)| rest.starts_with("/issues/"))
        else {
            return Ok(Moved::Follow);
        };
        let without_query = |rest: &str| rest.split('?').next().map(str::to_owned);
        let (Some(to), Some((_, at))) = (repository_id(moved), in_repository(moved)) else {
            return Ok(Moved::Stay);
        };
        if without_query(at) != without_query(issue) {
            return Ok(Moved::Stay);
        }
        if let Some(own) = repository_id(path) {
            return Ok(follow_if(own == to));
        }
        let (status, body, renamed) = self.send_once("GET", repository, None)?;
        if status >= 400 {
            return Ok(Moved::Failed(status, body));
        }
        let by_name = body["id"].as_u64().map(|id| id.to_string());
        let own = renamed.as_deref().and_then(repository_id);
        Ok(follow_if(own.or(by_name.as_deref()) == Some(to)))
    }

    /// [`GhRest::send`] of one request, and where its answer sends a read.
    fn send_once(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<(u16, serde_json::Value, Option<String>), NoAnswer> {
        let left = self.until.map_or(TIMEOUT, |until| {
            TIMEOUT.min(until.saturating_duration_since(Instant::now()))
        });
        if left.is_zero() {
            return Err(NoAnswer);
        }
        let agent = &*AGENT;
        let url = format!("{}/{path}", self.base);
        let bearer = format!("Bearer {}", self.token.expose());
        let sent = match (method, body) {
            ("GET", _) => agent
                .get(&url)
                .config()
                .timeout_global(Some(left))
                .build()
                .header("Authorization", &bearer)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", "micold-ai-ide")
                .call(),
            (_, body) => match method {
                "PATCH" => agent.patch(&url),
                "PUT" => agent.put(&url),
                _ => agent.post(&url),
            }
            .config()
            .timeout_global(Some(left))
            .build()
            .header("Authorization", &bearer)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "micold-ai-ide")
            .header("Content-Type", "application/json")
            .send(body.map(ToString::to_string).unwrap_or_default()),
        };
        let mut response = sent.map_err(|_| NoAnswer)?;
        let status = response.status().as_u16();
        let location = response.headers().get("location");
        let moved = self.moved_to(status, location.and_then(|to| to.to_str().ok()));
        let bytes = response.body_mut().read_to_vec().map_err(|_| NoAnswer)?;
        let body = serde_json::from_slice(&bytes).unwrap_or_default();
        Ok((status, body, moved))
    }

    /// These requests with one end for all of them: none waits for an answer past `until`.
    #[must_use]
    pub fn until(self, until: Instant) -> Self {
        Self {
            until: Some(until),
            ..self
        }
    }

    /// `refusal` of a read made with token `name`: GitHub's own refusal of the request that
    /// failed decides the code (401 `token_refused`, 403 and 404 `no_access`, 429
    /// `rate_limited`), and the message names the token.
    pub fn explain(&self, refusal: GithubRefusal, name: &str) -> GithubRefusal {
        let code = match *lock(&self.last_status) {
            Some(401) => "token_refused",
            Some(403 | 404) if refusal.code != "rate_limited" => "no_access",
            Some(429) => "rate_limited",
            _ => refusal.code,
        };
        GithubRefusal::new(code, format!("{} (token \"{name}\")", refusal.message))
    }

    /// The outcome `gh` would give for `status`, `headers` and `body`.
    fn outcome(
        request: &GhRequest,
        status: u16,
        headers: &[(String, String)],
        body: Vec<u8>,
    ) -> RunOutcome {
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        let errors: Vec<&str> = json["errors"]
            .as_array()
            .map(|errors| {
                errors
                    .iter()
                    .map(|e| e["message"].as_str().unwrap_or("GraphQL error"))
                    .collect()
            })
            .unwrap_or_default();
        let ok = (200..300).contains(&status);
        let stderr = if !ok {
            let message = json["message"].as_str().unwrap_or("request failed");
            format!("gh: {message} (HTTP {status})")
        } else if !errors.is_empty() && request.path == "graphql" {
            format!("gh: {}", errors.join("\n"))
        } else {
            String::new()
        };
        let code = i32::from(!stderr.is_empty());
        let stdout = if request.include {
            let mut out = format!("HTTP/1.1 {status} \r\n").into_bytes();
            for (name, value) in headers {
                out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
            }
            out.extend_from_slice(b"\r\n");
            out.extend_from_slice(&body);
            out
        } else {
            body
        };
        RunOutcome::Exited {
            code,
            stdout,
            stderr,
        }
    }
}

impl GhRest for HttpGh {
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<(u16, serde_json::Value), NoAnswer> {
        let mut answer = self.send_once(method, path, body)?;
        let mut at = path.to_owned();
        for _ in 0..REDIRECTS {
            // Only a read: a write is for the place that was asked for.
            let Some(moved) = answer.2.take().filter(|_| method == "GET") else {
                break;
            };
            match self.goes_on(&at, &moved)? {
                Moved::Follow => {}
                Moved::Stay => break,
                Moved::Failed(status, body) => return Ok((status, body)),
            }
            answer = self.send_once(method, &moved, None)?;
            at = moved;
        }
        Ok((answer.0, answer.1))
    }
}

impl GhRunner for HttpGh {
    fn run(&self, args: Vec<String>, timeout: Duration) -> RunOutcome {
        let Some(request) = GhRequest::parse(&args) else {
            return RunOutcome::SpawnFailed("a request this runner cannot send".into());
        };
        let agent = &*AGENT;
        let url = format!("{}/{}", self.base, request.path.trim_start_matches('/'));
        let accept = request
            .accept
            .clone()
            .unwrap_or_else(|| "application/vnd.github+json".to_owned());
        let bearer = format!("Bearer {}", self.token.expose());
        let sent = if request.path == "graphql" {
            let mut variables = request.fields.clone();
            let query = variables.remove("query").unwrap_or_default();
            let body = serde_json::json!({ "query": query, "variables": variables });
            agent
                .post(&url)
                .config()
                .timeout_global(Some(timeout))
                .build()
                .header("Authorization", &bearer)
                .header("Accept", &accept)
                .header("User-Agent", "micold-ai-ide")
                .header("Content-Type", "application/json")
                .send(body.to_string())
        } else {
            agent
                .get(&url)
                .config()
                .timeout_global(Some(timeout))
                .build()
                .header("Authorization", &bearer)
                .header("Accept", &accept)
                .header("User-Agent", "micold-ai-ide")
                .call()
        };
        let failed = |e: ureq::Error| match e {
            ureq::Error::Timeout(_) => RunOutcome::TimedOut {
                stderr: String::new(),
            },
            other => RunOutcome::Exited {
                code: 1,
                stdout: Vec::new(),
                stderr: format!(
                    "error connecting to {}: {}",
                    self.base,
                    micold_core::access::scoped_credential::pat::short_error(
                        &other.to_string(),
                        &self.token
                    )
                ),
            },
        };
        let mut response = match sent {
            Ok(response) => response,
            Err(e) => {
                *lock(&self.last_status) = None;
                return failed(e);
            }
        };
        let status = response.status().as_u16();
        *lock(&self.last_status) = Some(status);
        let headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_owned())))
            .collect();
        match response.body_mut().read_to_vec() {
            Ok(body) => Self::outcome(&request, status, &headers, body),
            Err(e) => {
                *lock(&self.last_status) = None;
                failed(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn a_graphql_request_keeps_its_variables_typed_as_gh_types_them() {
        let request = GhRequest::parse(&args(&[
            "api",
            "graphql",
            "--hostname",
            "github.com",
            "--include",
            "-f",
            "query=query { x }",
            "-f",
            "owner=1",
            "-F",
            "n=12",
        ]))
        .unwrap();
        assert_eq!(request.path, "graphql");
        assert!(request.include);
        assert_eq!(request.fields["owner"], "1");
        assert_eq!(request.fields["n"], 12);
    }

    #[test]
    fn a_rest_request_keeps_its_path_and_accept_header() {
        let request = GhRequest::parse(&args(&[
            "api",
            "--hostname",
            "github.com",
            "-H",
            "Accept: application/vnd.github.v3.diff",
            "repos/o/r/pulls/3",
        ]))
        .unwrap();
        assert_eq!(request.path, "repos/o/r/pulls/3");
        assert_eq!(
            request.accept.as_deref(),
            Some("application/vnd.github.v3.diff")
        );
        assert!(GhRequest::parse(&args(&["pr", "view"])).is_none());
    }

    #[test]
    fn a_refused_answer_reads_like_gh_and_a_graphql_error_fails_the_run() {
        let rest = GhRequest {
            path: "repos/o/r/pulls/3".into(),
            ..GhRequest::default()
        };
        let RunOutcome::Exited { code, stderr, .. } =
            HttpGh::outcome(&rest, 406, &[], br#"{"message":"too large"}"#.to_vec())
        else {
            panic!("exited")
        };
        assert_eq!((code, stderr.as_str()), (1, "gh: too large (HTTP 406)"));
        let graphql = GhRequest {
            path: "graphql".into(),
            include: true,
            ..GhRequest::default()
        };
        let RunOutcome::Exited { code, stdout, .. } = HttpGh::outcome(
            &graphql,
            200,
            &[("x-a".into(), "1".into())],
            br#"{"errors":[{"message":"bad"}]}"#.to_vec(),
        ) else {
            panic!("exited")
        };
        assert_eq!(code, 1);
        assert!(stdout.starts_with(b"HTTP/1.1 200 \r\nx-a: 1\r\n\r\n{"));
    }

    /// Review A F2: a 404 the read took in its stride (a file a pull request added) does not
    /// relabel a later failure `no_access`; a refusal of the request that failed still does.
    #[test]
    fn only_the_failed_requests_status_decides_the_refusal() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    head.push(byte[0]);
                }
                let status = if head.starts_with(b"GET /missing ") {
                    404
                } else {
                    502
                };
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        let http = HttpGh::new(&base, SecretToken::new("t"));
        let failed = || GithubRefusal::new("github_failed", "GitHub failed");
        http.run(args(&["api", "missing"]), Duration::from_secs(5));
        assert_eq!(http.explain(failed(), "work").code, "no_access");
        http.run(args(&["api", "broken"]), Duration::from_secs(5));
        let refusal = http.explain(failed(), "work");
        assert_eq!(refusal.code, "github_failed");
        assert!(
            refusal.message.contains("(token \"work\")"),
            "{}",
            refusal.message
        );
    }

    #[test]
    fn a_base_url_override_loses_its_trailing_slash() {
        let http = HttpGh::new("http://127.0.0.1:9/", SecretToken::new("t"));
        assert_eq!(http.base, "http://127.0.0.1:9");
    }

    /// #3060: a read follows GitHub to a renamed repository, and takes the token to no other place.
    #[test]
    fn a_read_follows_a_renamed_repository_on_the_same_host_alone() {
        let gh = HttpGh::new("https://api.example", SecretToken::new("t".to_owned()));
        let to = |status, location| gh.moved_to(status, Some(location));
        let moved = "https://api.example/repositories/7/git/trees/a?recursive=1";
        for status in [301, 302, 307, 308] {
            let path = Some("repositories/7/git/trees/a?recursive=1".to_owned());
            assert_eq!(to(status, moved), path, "{status}");
        }
        assert_eq!(to(200, moved), None);
        assert_eq!(gh.moved_to(301, None), None);
        for other in [
            "https://api.example.evil/repositories/7",
            "https://evil/https://api.example/repositories/7",
            "http://api.example/repositories/7",
            "//evil/repositories/7",
        ] {
            assert_eq!(to(301, other), None, "{other}");
        }
    }

    /// A GitHub whose repository `o/r` has the number 7. It answers `by_name` for that name: 200, 301 for a
    /// repository that was renamed, and everything in it, or a refusal. It sends each request for a path
    /// of `moved` on to the other; the base and what it was asked.
    fn moving(
        by_name: u16,
        moved: &'static [(&'static str, &'static str)],
    ) -> (String, std::sync::Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead as _, BufReader, Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::sync::Arc::new(Mutex::new(Vec::new()));
        let (log, host) = (asked.clone(), base.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut first, mut length) = (String::new(), 0);
                reader.read_line(&mut first).unwrap();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    let line = line.to_lowercase();
                    if let Some(n) = line.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                }
                reader.read_exact(&mut vec![0; length]).unwrap();
                let first = first.trim_end_matches(" HTTP/1.1\r\n").to_owned();
                let path = first.split_once(" /").unwrap().1.to_owned();
                lock(&log).push(first);
                let to = moved.iter().find(|(from, _)| *from == path);
                let to = to.map(|(_, to)| (*to).to_owned()).or_else(|| {
                    let rest = path.strip_prefix("repos/o/r")?;
                    (by_name == 301).then(|| format!("repositories/7{rest}"))
                });
                let other = if path == "repos/o/r" { by_name } else { 200 };
                let (status, location) = to.map_or((other, String::new()), |to| {
                    (301, format!("location: {host}/{to}\r\n"))
                });
                let body = format!(r#"{{"id":7,"path":"{path}"}}"#);
                let length = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\n{location}content-length: {length}\r\nconnection: close\r\n\r\n{body}"
                );
            }
        });
        (base, asked)
    }

    /// #3060: a write is for the place that was asked for, so it is not sent a second time.
    #[test]
    fn a_write_follows_no_redirect() {
        let (base, asked) = moving(301, &[]);
        let gh = HttpGh::new(&base, SecretToken::new("t"));
        let body = serde_json::json!({ "body": "b" });
        for method in ["POST", "PATCH", "PUT"] {
            let (status, _) = gh.send(method, "repos/o/r/issues/5", Some(&body)).unwrap();
            assert_eq!(status, 301, "{method}");
            let sent = std::mem::take(&mut *lock(&asked));
            assert_eq!(sent, [format!("{method} /repos/o/r/issues/5")]);
        }
    }

    /// #3060: an issue is read where its repository went, and not in another repository that it was
    /// transferred to.
    #[test]
    fn an_issue_is_read_in_its_own_repository_alone() {
        const ISSUE: &str = "repos/o/r/issues/5";
        let read = |by_name, moved, path| {
            let (base, asked) = moving(by_name, moved);
            let gh = HttpGh::new(&base, SecretToken::new("t"));
            let (status, body) = gh.send("GET", path, None).unwrap();
            let asked = std::mem::take(&mut *lock(&asked));
            (status, body["path"].as_str().unwrap().to_owned(), asked)
        };
        let comments = "repos/o/r/issues/5/comments?per_page=100&page=1";
        for path in [ISSUE, comments] {
            let (status, answered, _) = read(301, &[], path);
            let want = path.replace("repos/o/r", "repositories/7");
            assert_eq!((status, answered), (200, want));
        }
        // Another repository's, by another number or by chance the same; the same repository's, by
        // another number; and one that left a repository that was renamed.
        for (by_name, moved) in [
            (200, &[(ISSUE, "repositories/9/issues/8")]),
            (200, &[(ISSUE, "repositories/9/issues/5")]),
            (200, &[(ISSUE, "repositories/7/issues/8")]),
            (200, &[(ISSUE, "repos/o/other/issues/5")]),
            (
                301,
                &[("repositories/7/issues/5", "repositories/9/issues/5")],
            ),
        ] {
            let (status, _, asked) = read(by_name, moved, ISSUE);
            assert_eq!(status, 301, "{moved:?}");
            let elsewhere =
                |a: &String| a.contains("/9/") || a.contains("other") || a.ends_with('8');
            assert!(!asked.iter().any(elsewhere), "{asked:?}");
        }
        // A branch may have such a name.
        let branch = "repos/o/r/git/ref/heads/x/issues/5";
        assert_eq!(read(301, &[], branch).0, 200);
        // What GitHub says to the look by name says why the issue cannot be read, not that it moved.
        for by_name in [401, 403, 404, 429, 500, 502] {
            let moved = &[(ISSUE, "repositories/7/issues/5")];
            let (status, answered, asked) = read(by_name, moved, ISSUE);
            assert_eq!((status, &*answered), (by_name, "repos/o/r"));
            assert_eq!(asked.len(), 2, "{asked:?}");
        }
    }

    /// #3060, #3228: a start reads tens of files with several readers; they do not each pay for a new
    /// connection.
    #[test]
    fn the_requests_of_all_readers_share_a_connection() {
        use std::io::{BufRead as _, BufReader, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let mut requests = 0;
            // The end of a request's head. All three come on this one connection, which stays open.
            while requests < 3 {
                let Some(Ok(line)) = lines.next() else { break };
                if line.is_empty() {
                    requests += 1;
                    let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
                    stream.write_all(answer).unwrap();
                }
            }
            requests
        });
        let until = Instant::now() + Duration::from_secs(5);
        let reader = || HttpGh::new(&base, SecretToken::new("t".to_owned())).until(until);
        let (first, second) = (reader(), reader());
        for gh in [&first, &second, &first] {
            assert_eq!(gh.send("GET", "x", None).unwrap().0, 200);
        }
        assert_eq!(served.join().unwrap(), 3);
    }
}
