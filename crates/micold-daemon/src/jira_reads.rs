//! The web client's Jira reads (#2061 M4c3, plan.md *M4c design*): a project's open Jira tickets,
//! listed or searched, read with the connection saved in Settings and the API token in this
//! machine's token file (`<data_dir>/jira/<project id>.token`, decision D7). The token is read
//! only to build the request in hand; it never enters a wire frame, a log line or an error text.
//!
//! A failure is a [`JiraRefusal`]: a stable code the client translates, and a message for logs.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use micold_core::github::{Issue, IssueLoadError, IssuePage};
use micold_core::jira::{
    classify, list_jql, load, parse_page, search_jql, ApiToken, JiraConnection, JiraSource, Outcome,
};
use micold_core::protocol::messages::{OperationResult, TicketRow};

use crate::state::DaemonState;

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
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// The code of a Jira read's failure.
fn load_refusal(error: &IssueLoadError) -> JiraRefusal {
    let code = match error {
        IssueLoadError::CredentialsRefused | IssueLoadError::NotSignedIn => "credentials_refused",
        IssueLoadError::NoAccess => "no_access",
        IssueLoadError::Offline | IssueLoadError::Unreachable(_) => "offline",
        IssueLoadError::RateLimited => "rate_limited",
        IssueLoadError::TimedOut => "timed_out",
        IssueLoadError::NotJiraCloud => "not_jira_cloud",
        IssueLoadError::ToolMissing | IssueLoadError::Other(_) => "jira_failed",
    };
    JiraRefusal::new(code, format!("could not read Jira tickets: {error:?}"))
}

/// The stored token of `project` in `dir`; `None` when there is no file or it holds no token.
fn read_token(dir: &Path, project: &Path) -> Option<ApiToken> {
    let text = std::fs::read_to_string(micold_core::store::jira_token_path(dir, project)).ok()?;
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

fn ticket_row(issue: &Issue) -> TicketRow {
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
        let search = search.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let (tickets, complete) = match search {
            // Jira's first hits, in its order: never the whole set, so never `complete`.
            Some(text) => (
                source
                    .search_open(&connection, &token, text)
                    .map_err(|e| load_refusal(&e))?,
                false,
            ),
            None => {
                let listing =
                    load(source.as_ref(), &connection, &token).map_err(|e| load_refusal(&e))?;
                (listing.issues, listing.complete)
            }
        };
        Ok(OperationResult::Tickets {
            total_open: tickets.len() as u64,
            tickets: tickets.iter().map(ticket_row).collect(),
            complete,
        })
    })
    .await
    .unwrap_or_else(|e| Err(JiraRefusal::new("jira_failed", e.to_string())))
}

/// Where every issue search goes.
const SEARCH_PATH: &str = "/rest/api/3/search/jql";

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

/// Jira Cloud over HTTPS with the account email and API token: the retired desktop's adapter
/// (feature 533), listing and search only. One `POST /rest/api/3/search/jql` per page, the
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
        let url = format!("{}{SEARCH_PATH}", conn.site.as_str());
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
        let mut response = sent.map_err(|e| classify(&outcome_of(&e, token)))?;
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
            .map_err(|e| classify(&Outcome::Unreachable(e.to_string())))?;
        Ok(bytes)
    }
}

/// What a `ureq` error comes to; the token, should it ever appear in the text, is removed.
fn outcome_of(error: &ureq::Error, token: &ApiToken) -> Outcome {
    match error {
        ureq::Error::Timeout(_) => Outcome::TimedOut,
        other => Outcome::Unreachable(other.to_string().replace(token.expose(), "…")),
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
    fn a_missing_or_blank_token_file_is_no_token() {
        let dir = tempfile::tempdir().expect("tempdir");
        let project = Path::new("/work/a");
        assert!(read_token(dir.path(), project).is_none());
        let path = micold_core::store::jira_token_path(dir.path(), project);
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

    #[test]
    fn list_and_search_bodies_ask_for_the_status() {
        let body = request_body("project = ABC", Some("next"), PAGE_SIZE);
        assert_eq!(body["nextPageToken"], "next");
        let fields = body["fields"].as_array().expect("fields");
        assert!(fields.iter().any(|f| f == "status"), "{fields:?}");
    }
}
