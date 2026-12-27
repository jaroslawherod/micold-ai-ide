//! The web client's tracker requests that a daemon or a tracker answers: each names one use case
//! and its answer.

use micold_core::platform::client_api::messages::{RequestBody, ServerBody};

use super::daemon_tokens::{self, GithubTokensChange};
use super::jira_token::{self, JiraTokenChange};
use super::{held_tokens, label_mapping, list_issues, list_tickets};
use crate::fleet::directory::{unsupported, ApiError, InProcess};

/// The answer to `body`; a request that is not a tracker one is `unsupported`.
pub(crate) async fn answer(host: &InProcess, body: RequestBody) -> Result<ServerBody, ApiError> {
    Ok(match body {
        RequestBody::ListIssues {
            daemon,
            project,
            search,
        } => {
            let (issues, total_open, complete) =
                list_issues::run(host, &daemon, &project, search).await?;
            ServerBody::Issues {
                issues,
                total_open,
                complete,
            }
        }
        RequestBody::ListTickets {
            daemon,
            project,
            search,
        } => {
            let (tickets, total_open, complete) =
                list_tickets::run(host, &daemon, &project, search).await?;
            ServerBody::Tickets {
                tickets,
                total_open,
                complete,
            }
        }
        RequestBody::GetLabelMapping { daemon } => ServerBody::LabelMapping {
            entries: label_mapping::run(host, &daemon, None).await?,
        },
        RequestBody::SetLabelMapping { daemon, entries } => ServerBody::LabelMapping {
            entries: label_mapping::run(host, &daemon, Some(entries)).await?,
        },
        RequestBody::GetJiraToken { daemon, project } => ServerBody::JiraToken {
            saved: jira_token::run(host, &daemon, &project, JiraTokenChange::Read).await?,
        },
        RequestBody::SetJiraToken {
            daemon,
            project,
            token,
        } => ServerBody::JiraToken {
            saved: jira_token::run(host, &daemon, &project, JiraTokenChange::Set(token)).await?,
        },
        RequestBody::GetGithubTokens { daemon } => {
            daemon_tokens(host, &daemon, GithubTokensChange::Read).await?
        }
        RequestBody::SetGithubTokens { daemon, enabled } => {
            daemon_tokens(host, &daemon, GithubTokensChange::Enable(enabled)).await?
        }
        RequestBody::SetGithubToken { daemon, token } => {
            daemon_tokens(host, &daemon, GithubTokensChange::Token(token)).await?
        }
        RequestBody::GetHeldTokens { daemon } => ServerBody::HeldTokens {
            tokens: held_tokens::run(host, &daemon).await?,
        },
        _ => return Err(unsupported()),
    })
}

async fn daemon_tokens(
    host: &InProcess,
    daemon: &str,
    change: GithubTokensChange,
) -> Result<ServerBody, ApiError> {
    let state = daemon_tokens::run(host, daemon, change).await?;
    Ok(ServerBody::GithubTokens {
        enabled: state.enabled,
        saved: state.saved,
    })
}
