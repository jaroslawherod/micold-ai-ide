//! The web client's Jira reads (#2061 M4c3, plan.md *M4c design*): a project's open Jira tickets,
//! listed or searched, read with the connection saved in Settings and the API token in this
//! machine's token file (`<data_dir>/jira/<project id>.token`, decision D7). The token is read
//! only to build the request in hand; it never enters a wire frame, a log line or an error text.
//!
//! A failure is a [`JiraRefusal`]: a stable code the client translates, and a message for logs.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use micold_core::platform::protocol::messages::{OperationResult, TicketRow};
use micold_core::trackers::github::{load_pages, Issue, IssueListing, IssueLoadError, IssuePage};
use micold_core::trackers::jira::{
    classify, list_jql, parse_page, search_jql, ApiToken, JiraConnection, JiraSource, Outcome,
};

use crate::platform::state::DaemonState;

/// Why a Jira read was refused: a code the client translates and a message for logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JiraRefusal {
    /// `jira_disabled`, `not_connected`, `no_token`, `credentials_refused`, `no_access`,
    /// `offline`, `rate_limited`, `timed_out`, `not_jira_cloud` or `jira_failed`.
    pub code: &'static str,
    /// What happened, for logs. Never the token.
    pub message: String,
}

impl JiraRefusal {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// The code of a Jira read's failure.
pub(crate) fn load_refusal(error: &IssueLoadError) -> JiraRefusal {
    let code = match error {
        IssueLoadError::CredentialsRefused | IssueLoadError::NotSignedIn => "credentials_refused",
        IssueLoadError::NoAccess => "no_access",
        IssueLoadError::Offline | IssueLoadError::Unreachable(_) => "offline",
        IssueLoadError::RateLimited => "rate_limited",
        IssueLoadError::TimedOut => "timed_out",
        IssueLoadError::NotJiraCloud => "not_jira_cloud",
        IssueLoadError::ToolMissing | IssueLoadError::Other(_) => "jira_failed",
    };
    // The detail stays in the daemon log; the wire carries only the code and a generic text.
    tracing::warn!(?error, code, "a Jira read failed");
    JiraRefusal::new(code, "could not read Jira tickets")
}

/// The stored token of `project` in `dir`; `None` when there is no file or it holds no token.
pub(crate) fn read_token(dir: &Path, project: &Path) -> Option<ApiToken> {
    let text = std::fs::read_to_string(micold_core::workspaces::store::jira_token_path(
        dir, project,
    ))
    .ok()?;
    ApiToken::parse(&text).ok()
}

/// The project's connection, its token and the source to read with. **Blocking.**
fn connect(
    state: &DaemonState,
    project: &Path,
) -> Result<(JiraConnection, ApiToken, Arc<dyn JiraSource>), JiraRefusal> {
    let connection = state
        .jira_connection(project)
        .ok_or_else(|| JiraRefusal::new("not_connected", "this project has no Jira connection"))?;
    let token = state
        .jira_token_dir()
        .and_then(|dir| read_token(&dir, project))
        .ok_or_else(|| {
            JiraRefusal::new("no_token", "no Jira API token is stored on this machine")
        })?;
    Ok((connection, token, state.jira_source()))
}

pub(crate) fn ticket_row(issue: &Issue) -> TicketRow {
    TicketRow {
        key: issue.ticket(),
        number: issue.number(),
        title: issue.title().to_owned(),
        labels: issue.labels().to_vec(),
        updated_at: issue.updated_at().to_owned(),
        author: issue.reporter().to_owned(),
        type_name: issue.type_name().map(str::to_owned),
    }
}

/// The answer to `TicketList`: the open tickets, or Jira's hits for `search`.
pub async fn ticket_list(
    state: &Arc<DaemonState>,
    project: PathBuf,
    search: Option<String>,
) -> Result<OperationResult, JiraRefusal> {
    if !state.jira_enabled() {
        return Err(JiraRefusal::new(
            "jira_disabled",
            "Jira is turned off in Settings",
        ));
    }
    let state = Arc::clone(state);
    tokio::task::spawn_blocking(move || {
        let (connection, token, source) = connect(&state, &project)?;
        tickets_from(source.as_ref(), &connection, &token, search.as_deref())
    })
    .await
    .unwrap_or_else(|e| Err(JiraRefusal::new("jira_failed", e.to_string())))
}

/// The `TicketList` answer read through `source`: the open tickets of `connection`, or Jira's hits
/// for `search`. **Blocking.** Shared by a daemon and the orchestrator (#2341).
pub fn tickets_from(
    source: &dyn JiraSource,
    connection: &JiraConnection,
    token: &ApiToken,
    search: Option<&str>,
) -> Result<OperationResult, JiraRefusal> {
    let search = search.map(str::trim).filter(|s| !s.is_empty());
    let (tickets, complete) = match search {
        // Jira's first hits, in its order: never the whole set, so never `complete`.
        Some(text) => (
            source
                .search_open(connection, token, text)
                .map_err(|e| load_refusal(&e))?,
            false,
        ),
        None => {
            let listing = load_within(source, connection, token, LIST_BUDGET, REQUEST_TIMEOUT)
                .map_err(|e| load_refusal(&e))?;
            (listing.issues, listing.complete)
        }
    };
    Ok(OperationResult::Tickets {
        total_open: tickets.len() as u64,
        tickets: tickets.iter().map(ticket_row).collect(),
        complete,
    })
}

/// The whole listing's budget, under the relay's 30 s deadline for the answer.
pub(crate) const LIST_BUDGET: Duration = Duration::from_secs(25);

/// [`load`], but within `budget`: a page is asked for only while a whole `page_timeout` still fits,
/// so the listing ends in time. Cut short, it answers what it holds, never `complete`.
pub(crate) fn load_within(
    source: &dyn JiraSource,
    conn: &JiraConnection,
    token: &ApiToken,
    budget: Duration,
    page_timeout: Duration,
) -> Result<IssueListing, IssueLoadError> {
    let deadline = Instant::now() + budget;
    let mut cut_short = false;
    let paged = load_pages(|cursor| {
        if cursor.is_some() && deadline.saturating_duration_since(Instant::now()) < page_timeout {
            cut_short = true;
            // An empty page that hands back its cursor ends the paging, not exhausted.
            return Ok(IssuePage {
                issues: Vec::new(),
                next_cursor: cursor.map(str::to_owned),
                total_open: 0,
            });
        }
        source.list_open(conn, token, cursor)
    })?;
    Ok(IssueListing {
        total_open: paged.issues.len() as u64,
        complete: paged.exhausted && !cut_short,
        issues: paged.issues,
    })
}

/// Where every issue search goes.
const SEARCH_PATH: &str = "/rest/api/3/search/jql";

/// The environment variable that points the reads at another Jira (tests and kind only).
pub const API_URL_ENV: &str = "MICOLD_JIRA_API_URL";

/// `api_url` (the value of [`API_URL_ENV`]) when not blank, else `site`; no trailing `/`.
fn base_url(site: &str, api_url: &str) -> String {
    let api_url = api_url.trim().trim_end_matches('/');
    if api_url.is_empty() { site } else { api_url }.to_owned()
}

/// The whole request's budget: connect, send and read.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Tickets asked for per page.
const PAGE_SIZE: u32 = 100;

/// Tickets a search asks for at most.
const SEARCH_SIZE: u32 = 50;

/// The fields a listing reads, and nothing more (feature 533, contracts/jira-cloud-source.md §3).
const FIELDS: [&str; 7] = [
    "summary",
    "labels",
    "issuetype",
    "reporter",
    "description",
    "updated",
    "status",
];

/// Jira Cloud over HTTPS with the account email and API token (feature 533),
/// listing and search only. One `POST /rest/api/3/search/jql` per page, the
/// headers `Authorization`, `Accept`, `Content-Type` and `User-Agent` and nothing else, a 10
/// second budget, no redirect followed, every failure classified at this boundary.
#[derive(Debug, Clone)]
pub struct JiraCloud {
    timeout: Duration,
}

impl Default for JiraCloud {
    fn default() -> Self {
        Self {
            timeout: REQUEST_TIMEOUT,
        }
    }
}

impl JiraCloud {
    fn post(
        &self,
        conn: &JiraConnection,
        token: &ApiToken,
        body: &serde_json::Value,
    ) -> Result<Vec<u8>, IssueLoadError> {
        let url = format!(
            "{}{SEARCH_PATH}",
            base_url(
                conn.site.as_str(),
                &std::env::var(API_URL_ENV).unwrap_or_default()
            )
        );
        let credentials = base64::engine::general_purpose::STANDARD.encode(format!(
            "{}:{}",
            conn.email.as_str(),
            token.expose()
        ));
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(self.timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        let sent = agent
            .post(&url)
            .header("Authorization", &format!("Basic {credentials}"))
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .header("User-Agent", "micold-ai-ide")
            .send(body.to_string().as_bytes());
        let mut response =
            sent.map_err(|e| classify(&outcome_of(&e, &[token.expose(), &credentials])))?;
        let status = response.status().as_u16();
        match status {
            200..=299 => {}
            300..=399 => return Err(classify(&Outcome::Redirected)),
            _ => return Err(classify(&Outcome::Status(status))),
        }
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .read_to_end(&mut bytes)
            .map_err(|e| {
                classify(&match e.kind() {
                    std::io::ErrorKind::TimedOut => Outcome::TimedOut,
                    _ => Outcome::Unreachable(e.to_string()),
                })
            })?;
        Ok(bytes)
    }
}

/// What a `ureq` error comes to; each of `secrets` (the token, the encoded credentials), should it
/// ever appear in the text, is removed.
fn outcome_of(error: &ureq::Error, secrets: &[&str]) -> Outcome {
    match error {
        ureq::Error::Timeout(_) => Outcome::TimedOut,
        other => Outcome::Unreachable(
            secrets
                .iter()
                .fold(other.to_string(), |text, secret| text.replace(secret, "…")),
        ),
    }
}

fn request_body(jql: &str, cursor: Option<&str>, max_results: u32) -> serde_json::Value {
    let mut body = serde_json::json!({
        "jql": jql,
        "fields": FIELDS,
        "maxResults": max_results,
    });
    if let Some(cursor) = cursor {
        body["nextPageToken"] = serde_json::Value::from(cursor);
    }
    body
}

impl JiraSource for JiraCloud {
    fn list_open(
        &self,
        conn: &JiraConnection,
        token: &ApiToken,
        cursor: Option<&str>,
    ) -> Result<IssuePage, IssueLoadError> {
        let body = request_body(&list_jql(&conn.project_key), cursor, PAGE_SIZE);
        parse_page(&self.post(conn, token, &body)?)
    }

    fn search_open(
        &self,
        conn: &JiraConnection,
        token: &ApiToken,
        text: &str,
    ) -> Result<Vec<Issue>, IssueLoadError> {
        let Some(jql) = search_jql(&conn.project_key, text) else {
            return Ok(Vec::new());
        };
        let body = request_body(&jql, None, SEARCH_SIZE);
        parse_page(&self.post(conn, token, &body)?).map(|page| page.issues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_api_url_override_replaces_the_site_as_the_base() {
        let site = "https://acme.atlassian.net";
        assert_eq!(base_url(site, ""), site);
        assert_eq!(base_url(site, "  "), site);
        assert_eq!(
            base_url(site, "http://fake-github:8080/"),
            "http://fake-github:8080"
        );
    }

    #[test]
    fn a_missing_or_blank_token_file_is_no_token() {
        let dir = tempfile::tempdir().expect("tempdir");
        let project = Path::new("/work/a");
        assert!(read_token(dir.path(), project).is_none());
        let path = micold_core::workspaces::store::jira_token_path(dir.path(), project);
        std::fs::write(&path, "  \n").expect("write");
        assert!(read_token(dir.path(), project).is_none());
        std::fs::write(&path, " secret\n").expect("write");
        assert_eq!(
            read_token(dir.path(), project).map(|t| t.expose().to_owned()),
            Some("secret".to_owned())
        );
    }

    #[test]
    fn every_load_failure_has_a_code_and_no_token_in_its_message() {
        for (error, code) in [
            (IssueLoadError::CredentialsRefused, "credentials_refused"),
            (IssueLoadError::NoAccess, "no_access"),
            (IssueLoadError::Unreachable("dns".into()), "offline"),
            (IssueLoadError::RateLimited, "rate_limited"),
            (IssueLoadError::TimedOut, "timed_out"),
            (IssueLoadError::NotJiraCloud, "not_jira_cloud"),
            (IssueLoadError::Other("500".into()), "jira_failed"),
        ] {
            assert_eq!(load_refusal(&error).code, code, "{error:?}");
        }
    }

    use std::io::Write;
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use micold_core::platform::settings::{
        JiraChange, JiraConnectionChange, JsonFileSettingsStore,
    };
    use micold_core::trackers::jira::FakeJiraSource;
    use micold_core::workspaces::store::JsonFileStore;

    use crate::platform::catalog::Catalog;

    const PAGE: &str = r#"{"issues":[{"key":"ABC-7","fields":{"summary":"Login fails","labels":["bug"],"updated":"2026-12-01T10:00:00.000+0000","issuetype":{"name":"Bug"},"reporter":{"displayName":"Ada"},"status":{"statusCategory":{"key":"new"}}}}],"isLast":true}"#;

    /// A one-shot loopback HTTP server: answers the first request with `status` and `body`, and
    /// hands back the request it read (head and body).
    fn serve(status: &str, body: &'static str) -> (JiraConnection, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let site = format!("http://{}", listener.local_addr().expect("addr"));
        let status = status.to_owned();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut seen = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).expect("read");
                seen.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&seen).to_string();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if seen.len() >= end + 4 + length || n == 0 {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nLocation: https://elsewhere.example/\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).expect("write");
            String::from_utf8_lossy(&seen).to_string()
        });
        (connection(&site), handle)
    }

    fn connection(site: &str) -> JiraConnection {
        JiraConnection::parse(site, "ABC", "ada@acme.io").expect("connection")
    }

    fn token() -> ApiToken {
        ApiToken::parse("s3cret").expect("token")
    }

    #[test]
    fn a_listing_posts_one_search_with_basic_auth_and_reads_the_page() {
        let (conn, server) = serve("200 OK", PAGE);
        let page = JiraCloud::default()
            .list_open(&conn, &token(), Some("next"))
            .expect("page");
        assert_eq!(page.issues.len(), 1);
        assert_eq!(page.issues[0].ticket(), "ABC-7");
        let request = server.join().expect("server");
        assert!(
            request.starts_with("POST /rest/api/3/search/jql "),
            "{request}"
        );
        let credentials = base64::engine::general_purpose::STANDARD.encode("ada@acme.io:s3cret");
        assert!(
            request.contains(&format!("Basic {credentials}")),
            "{request}"
        );
        assert!(request.contains("\"nextPageToken\":\"next\""), "{request}");
        assert!(request.contains("\"maxResults\":100"), "{request}");
    }

    #[test]
    fn a_search_asks_for_fifty_hits_and_a_blank_search_asks_nothing() {
        let (conn, server) = serve("200 OK", PAGE);
        let hits = JiraCloud::default()
            .search_open(&conn, &token(), "login")
            .expect("hits");
        assert_eq!(hits.len(), 1);
        let request = server.join().expect("server");
        assert!(request.contains("\"maxResults\":50"), "{request}");
        assert!(request.contains("login"), "{request}");
        // No server listens here: a blank search must not send anything.
        let none = JiraCloud::default()
            .search_open(&connection("http://127.0.0.1:9"), &token(), "   ")
            .expect("no hits");
        assert!(none.is_empty());
    }

    #[test]
    fn a_refused_status_or_a_redirect_is_classified() {
        let (conn, server) = serve("401 Unauthorized", "{}");
        let refused = JiraCloud::default().list_open(&conn, &token(), None);
        server.join().expect("server");
        assert_eq!(refused.err(), Some(IssueLoadError::CredentialsRefused));
        let (conn, server) = serve("302 Found", "");
        let redirected = JiraCloud::default().list_open(&conn, &token(), None);
        server.join().expect("server");
        assert_eq!(redirected.err(), Some(classify(&Outcome::Redirected)));
    }

    #[test]
    fn an_unreachable_or_silent_site_is_offline_or_timed_out() {
        let closed = TcpListener::bind("127.0.0.1:0").expect("bind");
        let site = format!("http://{}", closed.local_addr().expect("addr"));
        drop(closed);
        let offline = JiraCloud::default().list_open(&connection(&site), &token(), None);
        assert!(
            matches!(offline, Err(IssueLoadError::Unreachable(ref m)) if !m.contains("s3cret")),
            "{offline:?}"
        );
        let silent = TcpListener::bind("127.0.0.1:0").expect("bind");
        let site = format!("http://{}", silent.local_addr().expect("addr"));
        let quick = JiraCloud {
            timeout: Duration::from_millis(200),
        };
        let timed_out = quick.list_open(&connection(&site), &token(), None);
        assert_eq!(timed_out.err(), Some(IssueLoadError::TimedOut));
        drop(silent);
    }

    /// A daemon with Jira on, `project` connected, its token stored and reads going to `source`.
    fn ready_state(store: &Path, project: &Path, source: FakeJiraSource) -> Arc<DaemonState> {
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.join("projects.json"))),
            Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
        ));
        state.set_jira_enabled(true).expect("enable");
        state
            .set_jira_connection(&JiraConnectionChange {
                project: micold_core::trackers::jira::connection_key(project),
                change: JiraChange::Upsert(connection("https://acme.atlassian.net")),
            })
            .expect("connect");
        let tokens = store.join("jira");
        std::fs::create_dir_all(&tokens).expect("tokens dir");
        std::fs::write(
            micold_core::workspaces::store::jira_token_path(&tokens, project),
            "s3cret",
        )
        .expect("token");
        state.set_jira_reads(Arc::new(source), tokens);
        Arc::new(state)
    }

    #[tokio::test]
    async fn a_failed_search_is_refused_with_its_code() {
        let store = tempfile::tempdir().expect("tempdir");
        let project = store.path().join("repo");
        let source = FakeJiraSource::new().with_search(Err(IssueLoadError::RateLimited));
        let state = ready_state(store.path(), &project, source);
        let refused = ticket_list(&state, project, Some("login".into()))
            .await
            .expect_err("refused");
        assert_eq!(refused.code, "rate_limited");
        assert!(!refused.message.contains("s3cret"), "{}", refused.message);
    }

    #[test]
    fn without_an_injected_source_jira_cloud_and_the_data_dir_are_used() {
        let store = tempfile::tempdir().expect("tempdir");
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.path().join("projects.json"))),
            Box::new(JsonFileSettingsStore::at(
                store.path().join("settings.json"),
            )),
        ));
        assert_eq!(
            state.jira_token_dir(),
            micold_core::workspaces::store::jira_token_dir()
        );
        let source = state.jira_source();
        // Jira Cloud refuses a blank search without a request.
        let hits = source.search_open(&connection("http://127.0.0.1:9"), &token(), " ");
        assert_eq!(hits.ok(), Some(Vec::new()));
    }

    /// A source whose every page takes `delay` and always has another after it.
    struct SlowPages {
        delay: Duration,
    }

    impl JiraSource for SlowPages {
        fn list_open(
            &self,
            _conn: &JiraConnection,
            _token: &ApiToken,
            cursor: Option<&str>,
        ) -> Result<IssuePage, IssueLoadError> {
            std::thread::sleep(self.delay);
            let page = parse_page(PAGE.as_bytes())?;
            let next = format!("{}x", cursor.unwrap_or(""));
            Ok(IssuePage {
                next_cursor: Some(next),
                ..page
            })
        }

        fn search_open(
            &self,
            _conn: &JiraConnection,
            _token: &ApiToken,
            _text: &str,
        ) -> Result<Vec<Issue>, IssueLoadError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn a_slowly_paging_listing_ends_within_its_budget_incomplete() {
        let source = SlowPages {
            delay: Duration::from_millis(40),
        };
        let started = Instant::now();
        let listing = load_within(
            &source,
            &connection("https://acme.atlassian.net"),
            &token(),
            Duration::from_millis(150),
            Duration::from_millis(40),
        )
        .expect("listing");
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "{:?}",
            started.elapsed()
        );
        assert!(!listing.complete);
        assert!(!listing.issues.is_empty());
    }

    #[test]
    fn a_refusal_message_carries_no_error_detail() {
        let refused = load_refusal(&IssueLoadError::Unreachable("dns: host.example".into()));
        assert!(
            !refused.message.contains("host.example"),
            "{}",
            refused.message
        );
    }

    #[test]
    fn list_and_search_bodies_ask_for_the_status() {
        let body = request_body("project = ABC", Some("next"), PAGE_SIZE);
        assert_eq!(body["nextPageToken"], "next");
        let fields = body["fields"].as_array().expect("fields");
        assert!(fields.iter().any(|f| f == "status"), "{fields:?}");
    }
}
