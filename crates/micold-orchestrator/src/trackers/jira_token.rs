//! Whether a project's Jira token is stored on its daemon's machine (#2061 M5c2): read it, store a
//! token or remove it. The token goes to the daemon and nowhere else.

use micold_core::platform::protocol::messages::{ClientMsg, OperationResult, SecretText};

use crate::fleet::ask::{no_answer, open_project, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};

/// What to do with the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JiraTokenChange {
    /// Nothing: say whether one is stored.
    Read,
    /// Store this one, or remove it for `None`.
    Set(Option<SecretText>),
}

/// Whether `project`'s token is stored, after `change`.
pub(crate) async fn run<H: DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    change: JiraTokenChange,
) -> Result<bool, ApiError> {
    let (mut link, project) = open_project(host, daemon, project).await?;
    let ask = match change {
        JiraTokenChange::Read => ClientMsg::JiraTokenState { req: REQ, project },
        JiraTokenChange::Set(token) => ClientMsg::JiraTokenSet {
            req: REQ,
            project,
            token,
        },
    };
    match host.ask_slow(&mut link, &ask).await? {
        OperationResult::JiraToken { saved } => Ok(saved),
        _ => Err(no_answer("Jira token state")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::{Scripted, PROJECT};
    use micold_core::platform::client_api::messages::ErrorCode;

    #[tokio::test]
    async fn no_token_removes_it_and_a_read_does_not() {
        let host = Scripted::new(|ask| {
            let saved = match ask {
                ClientMsg::JiraTokenState { .. } => true,
                ClientMsg::JiraTokenSet { token, .. } => token.is_some(),
                other => panic!("{other:?}"),
            };
            Ok(OperationResult::JiraToken { saved })
        });
        let read = run(&host, "d", PROJECT, JiraTokenChange::Read).await;
        assert_eq!(read, Ok(true));
        let removed = run(&host, "d", PROJECT, JiraTokenChange::Set(None)).await;
        assert_eq!(removed, Ok(false));
        let unknown = run(&host, "d", "nope", JiraTokenChange::Read).await;
        assert_eq!(unknown.unwrap_err().code, ErrorCode::NotFound);
    }
}
