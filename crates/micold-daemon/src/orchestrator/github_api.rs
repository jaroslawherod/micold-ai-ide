//! The orchestrator's own GitHub reads for the web client (#2126, FR-018, plan D3).
//!
//! The orchestrator image has no `gh`, and the daemon must not read GitHub for the web client, so
//! the orchestrator sends the very requests `gh api` sends (the same GraphQL documents, the same
//! REST path for a diff) over HTTP with the project's token, and reads their answers with the
//! same readers. A project's token is its mapping, else the one token declared for its
//! repository's owner; there is no default.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::github::{GhCli, GhRunner, GithubRepo};
use micold_core::process::RunOutcome;
use micold_core::protocol::messages::{
    CatalogSnapshot, ClientMsg, DaemonSettings, OperationResult,
};
use micold_core::scoped_credential::pat::ApiBase;
use micold_core::scoped_credential::SecretToken;

use super::tokens::{ChosenToken, TokenService};
use crate::github_reads::{GithubRefusal, GithubSource, Reads};

/// The environment variable that points the reads at another GitHub API (tests and kind only).
pub const API_URL_ENV: &str = "MICOLD_GITHUB_API_URL";

/// [`API_URL_ENV`] when set and not blank, else GitHub's API; no trailing `/`.
pub fn base_url() -> String {
    ApiBase::new(&std::env::var(API_URL_ENV).unwrap_or_default())
        .as_str()
        .to_owned()
}

/// Where the issue side of a read comes from (#2341, FR-003, FR-010).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Issues {
    /// No tracker set for the project: the serving daemon's switch and the project's remote, as
    /// before the tracker setting.
    #[default]
    DaemonSwitch,
    /// The project's tracker is *GitHub issues*: on, read from the entered repository, else from
    /// the remote's.
    Tracker(Option<GithubRepo>),
    /// The project's tracker is another one, or none: no issue is read.
    Off,
}

/// `ask`, one of the five GitHub reads of the web client, answered by the orchestrator itself
/// from GitHub at `base` (FR-018): the project's repository as its daemon chose it in `catalog`
/// (from the identity's remote for a daemon that predates that), its
/// token from `tokens` (FR-006), the daemon's `settings` for what is turned on, and `issues` for
/// where its issues come from. **Blocking.** A refusal after a token was chosen names the token,
/// never its value.
///
/// An entered repository is read for issues only, with the token chosen for its owner; pull
/// requests keep the remote. With *GitHub issues* chosen, an issue list of a project with neither
/// is refused `no_github_repository`, and a 403 or 404 on the entered repository
/// `github_repository_forbidden`.
pub fn answer(
    base: &str,
    tokens: &TokenService,
    catalog: &CatalogSnapshot,
    settings: &DaemonSettings,
    issues: &Issues,
    ask: &ClientMsg,
) -> Result<OperationResult, GithubRefusal> {
    let github = Github {
        base,
        tokens,
        catalog,
    };
    let pull_requests = settings.pr_status_enabled;
    let answer = match (issues, ask) {
        (Issues::Tracker(Some(entered)), ClientMsg::IssueList { .. }) => {
            github.read(pull_requests, true, Some(entered), ask)
        }
        (Issues::Tracker(Some(entered)), ClientMsg::ReviewStatus { .. }) => {
            let reviewed = github.read(pull_requests, false, None, ask)?;
            let issue_rows = github.read(false, true, Some(entered), ask)?;
            Ok(with_issue_rows(reviewed, issue_rows))
        }
        (issues, ask) => {
            let on = match issues {
                Issues::DaemonSwitch => settings.github_issues_enabled,
                Issues::Tracker(_) => true,
                Issues::Off => false,
            };
            github.read(pull_requests, on, None, ask)
        }
    };
    let issue_list = matches!(ask, ClientMsg::IssueList { .. });
    answer.map_err(|refusal| match issues {
        Issues::Tracker(None) if issue_list && refusal.code == "no_github_remote" => {
            GithubRefusal::new(
                "no_github_repository",
                "the Issue tracker names no repository and the project has no GitHub remote",
            )
        }
        _ => refusal,
    })
}

/// `reviewed`, the review rows read with no issue, each given its issue from `issue_rows`.
fn with_issue_rows(mut reviewed: OperationResult, issue_rows: OperationResult) -> OperationResult {
    if let (
        OperationResult::ReviewStatus { rows, issues, .. },
        OperationResult::ReviewStatus { rows: read, .. },
    ) = (&mut reviewed, &issue_rows)
    {
        for row in rows.iter_mut() {
            row.issue = read
                .iter()
                .find(|r| r.dir_name == row.dir_name)
                .and_then(|r| r.issue);
        }
        *issues = true;
    }
    reviewed
}

/// The GitHub one read is made at, with the tokens and the catalog it is made with.
struct Github<'a> {
    base: &'a str,
    tokens: &'a TokenService,
    catalog: &'a CatalogSnapshot,
}

impl Github<'_> {
    /// `ask` with `pull_requests` and `issues` turned on as given, from `entered` when it is
    /// `Some`, else from the project's repository.
    fn read(
        &self,
        pull_requests: bool,
        issues: bool,
        entered: Option<&GithubRepo>,
        ask: &ClientMsg,
    ) -> Result<OperationResult, GithubRefusal> {
        let used: Mutex<Option<(String, Arc<HttpGh>)>> = Mutex::new(None);
        let source_of =
            |project: &Path| -> Result<(GithubRepo, Arc<dyn GithubSource>), GithubRefusal> {
                let row = self
                    .catalog
                    .projects
                    .iter()
                    .find(|p| p.path == project)
                    .ok_or_else(|| GithubRefusal::new("github_failed", "not a known project"))?;
                let identity = row.identity.as_str().to_owned();
                let repo = entered
                    .cloned()
                    .or_else(|| row.github_repo.clone())
                    .or_else(|| repo_of(&identity))
                    .ok_or_else(|| {
                        GithubRefusal::new(
                            "no_github_remote",
                            "this repository has no GitHub remote",
                        )
                    })?;
                let (name, value) = token_of(self.tokens, &identity, &repo)?;
                let http = Arc::new(HttpGh::new(self.base, value));
                *lock(&used) = Some((name, Arc::clone(&http)));
                let runner: Arc<dyn GhRunner> = http;
                Ok((repo, Arc::new(GhCli::over(runner))))
            };
        let reads = Reads {
            catalog: self.catalog,
            pull_requests,
            issues,
            source_of: &source_of,
        };
        let answer = reads
            .answer(ask)
            .unwrap_or_else(|| Err(GithubRefusal::new("github_failed", "not a GitHub read")));
        answer.map_err(|refusal| {
            let refusal = match lock(&used).take() {
                Some((name, http)) => http.explain(refusal, &name),
                None => refusal,
            };
            match entered {
                Some(repo) if refusal.code == "no_access" => GithubRefusal::new(
                    "github_repository_forbidden",
                    format!(
                        "the Issue tracker's repository {}/{} cannot be read: {}",
                        repo.owner(),
                        repo.name(),
                        refusal.message
                    ),
                ),
                _ => refusal,
            }
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The GitHub repository of project identity `identity` (`remote:github.com/<owner>/<repo>`):
/// the fallback for a project row from a daemon that does not name its repository.
fn repo_of(identity: &str) -> Option<GithubRepo> {
    let remote = identity.strip_prefix("remote:")?;
    GithubRepo::from_remote_url(&format!("https://{remote}"))
}

/// The name and value of the token project `identity` reads `repo` with, or why there is none.
fn token_of(
    tokens: &TokenService,
    identity: &str,
    repo: &GithubRepo,
) -> Result<(String, SecretToken), GithubRefusal> {
    let chosen = tokens
        .choose(identity, repo.owner())
        .map_err(|e| GithubRefusal::new("github_failed", format!("token store: {e}")))?;
    match chosen {
        ChosenToken::Token { name, value } => Ok((name, value)),
        ChosenToken::Unsaved { name } => Err(GithubRefusal::new(
            "no_github_token",
            format!("token \"{name}\" has no saved value"),
        )),
        ChosenToken::Ambiguous(names) => Err(GithubRefusal::new(
            "github_token_ambiguous",
            format!(
                "tokens {} all declare owner {}; map one to the project",
                names
                    .iter()
                    .map(|n| format!("\"{n}\""))
                    .collect::<Vec<_>>()
                    .join(", "),
                repo.owner()
            ),
        )),
        ChosenToken::None => Err(GithubRefusal::new(
            "no_github_token",
            format!(
                "no token is mapped to this project or declared for {}",
                repo.owner()
            ),
        )),
    }
}

/// `gh api` requests sent over HTTP to `base` with one token, as `gh` would print and exit
/// (`--include` answers with their status line and headers). It keeps the status of the last
/// answer, so a refusal names what GitHub said to the request that failed, not to an earlier one
/// the read took in its stride (a 404 for a file a pull request added).
pub struct HttpGh {
    base: String,
    token: SecretToken,
    last_status: Mutex<Option<u16>>,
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

impl HttpGh {
    /// Requests to `base` with `token`.
    pub fn new(base: &str, token: SecretToken) -> Self {
        Self {
            base: ApiBase::new(base).as_str().to_owned(),
            token,
            last_status: Mutex::new(None),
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

impl super::github_writes::GhRest for HttpGh {
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<(u16, serde_json::Value), super::github_writes::NoAnswer> {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(super::github_writes::TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .new_agent();
        let url = format!("{}/{path}", self.base);
        let bearer = format!("Bearer {}", self.token.expose());
        let sent = match (method, body) {
            ("GET", _) => agent
                .get(&url)
                .header("Authorization", &bearer)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", "micold-ai-ide")
                .call(),
            (_, body) => match method {
                "PATCH" => agent.patch(&url),
                "PUT" => agent.put(&url),
                _ => agent.post(&url),
            }
            .header("Authorization", &bearer)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "micold-ai-ide")
            .header("Content-Type", "application/json")
            .send(body.map(ToString::to_string).unwrap_or_default()),
        };
        let mut response = sent.map_err(|_| super::github_writes::NoAnswer)?;
        let status = response.status().as_u16();
        let bytes = response
            .body_mut()
            .read_to_vec()
            .map_err(|_| super::github_writes::NoAnswer)?;
        Ok((status, serde_json::from_slice(&bytes).unwrap_or_default()))
    }
}

impl GhRunner for HttpGh {
    fn run(&self, args: Vec<String>, timeout: Duration) -> RunOutcome {
        let Some(request) = GhRequest::parse(&args) else {
            return RunOutcome::SpawnFailed("a request this runner cannot send".into());
        };
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .new_agent();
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
                .header("Authorization", &bearer)
                .header("Accept", &accept)
                .header("User-Agent", "micold-ai-ide")
                .header("Content-Type", "application/json")
                .send(body.to_string())
        } else {
            agent
                .get(&url)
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
                    micold_core::scoped_credential::pat::short_error(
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
}
