//! The orchestrator's own Jira reads for the web client (#2341, FR-005, FR-006).
//!
//! For a project whose tracker is *Jira* and whose Jira API token the orchestrator holds, the
//! orchestrator lists or searches its open tickets itself, as `jira_reads::ticket_list` does on a
//! daemon: the connection from the registry, the token from the
//! [`JiraTokenStore`](super::jira_tokens::JiraTokenStore), read only to build the request in hand.
//! The token never enters a reply, a log line or an error text.

use std::sync::Arc;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::platform::protocol::messages::OperationResult;
use micold_core::trackers::jira::{ApiToken, JiraSource};
use micold_core::workspaces::project_registry::ProjectJira;

use micold_daemon::trackers::jira_reads::{tickets_from, JiraCloud, JiraRefusal};

/// Where the orchestrator reads Jira: Jira Cloud, or a fake in tests.
#[derive(Clone)]
pub struct JiraReader(Arc<dyn JiraSource>);

impl JiraReader {
    /// Reads through `source`.
    pub fn new(source: Arc<dyn JiraSource>) -> Self {
        Self(source)
    }
}

impl Default for JiraReader {
    fn default() -> Self {
        Self(Arc::new(JiraCloud::default()))
    }
}

impl std::fmt::Debug for JiraReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JiraReader")
    }
}

/// The answer to `TicketList` for a project with Jira settings `jira` and the API token `token`:
/// its open tickets, or Jira's hits for `search`, read through `reader`. **Blocking.**
pub fn answer(
    reader: &JiraReader,
    jira: Option<&ProjectJira>,
    token: &SecretToken,
    search: Option<&str>,
) -> Result<OperationResult, JiraRefusal> {
    let connection = jira
        .and_then(|jira| jira.check().ok())
        .and_then(|(connection, _)| connection)
        .ok_or_else(|| {
            JiraRefusal::new(
                "not_connected",
                "the project's Issue tracker has no complete Jira connection",
            )
        })?;
    let token = ApiToken::parse(token.expose()).map_err(|_| {
        JiraRefusal::new(
            "no_token",
            "the project's Issue tracker has no usable Jira API token",
        )
    })?;
    tickets_from(reader.0.as_ref(), &connection, &token, search)
}

#[cfg(test)]
mod tests {
    use micold_core::trackers::github::IssueLoadError;
    use micold_core::trackers::jira::FakeJiraSource;
    use micold_core::workspaces::project_registry::JiraLink;

    use super::*;

    const TOKEN: &str = "jira-secret-token-value";

    fn connected() -> ProjectJira {
        ProjectJira {
            connection: Some(JiraLink {
                site: "https://acme.atlassian.net".into(),
                project_key: "ABC".into(),
                email: "ada@acme.io".into(),
            }),
            base_url: None,
        }
    }

    #[test]
    fn no_connection_is_not_connected_and_a_failure_never_carries_the_token() {
        let reader = JiraReader::new(Arc::new(
            FakeJiraSource::new().with_error(IssueLoadError::Other(format!("echo {TOKEN}"))),
        ));
        let token = SecretToken::new(TOKEN);
        let unconnected = answer(&reader, None, &token, None).unwrap_err();
        assert_eq!(unconnected.code, "not_connected");
        let failed = answer(&reader, Some(&connected()), &token, None).unwrap_err();
        assert_eq!(failed.code, "jira_failed");
        assert!(!format!("{failed:?}").contains(TOKEN), "{failed:?}");
    }
}
