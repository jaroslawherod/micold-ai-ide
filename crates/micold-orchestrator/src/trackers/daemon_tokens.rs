//! A daemon's own GitHub token (#2061 M5d2): its opt-in and whether one is stored, never the token.
//!
//! A daemon that is handed the orchestrator's tokens per task has its own token retired (#2126 M6,
//! FR-013, FR-025), and these requests are refused `github_tokens_moved`. An older daemon, one with
//! no task sockets and any daemon of an orchestrator with no token store keep it: nothing would be
//! handed to them instead.

use micold_core::platform::protocol::messages::{ClientMsg, OperationResult, SecretText};

use super::host::TokenHandover;
use crate::fleet::ask::{no_answer, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};

/// The refusal for a daemon that takes work orders: the client names the orchestrator's GitHub
/// tokens section.
pub(crate) const GITHUB_TOKENS_MOVED: &str = "github_tokens_moved";

/// What a web client changes about a daemon's stored GitHub token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GithubTokensChange {
    /// Nothing: read the state.
    Read,
    /// Turn the opt-in on or off.
    Enable(bool),
    /// Store the token, or remove it for `None`.
    Token(Option<SecretText>),
}

/// A daemon's stored GitHub token as the web sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GithubTokensState {
    /// The opt-in is on.
    pub(crate) enabled: bool,
    /// A token is stored.
    pub(crate) saved: bool,
}

/// The state of `daemon`'s own token, after `change`.
pub(crate) async fn run<H: DaemonAsk + TokenHandover>(
    host: &H,
    daemon: &str,
    change: GithubTokensChange,
) -> Result<GithubTokensState, ApiError> {
    if host.hands_tokens_to(daemon) {
        return Err(ApiError::refused(
            GITHUB_TOKENS_MOVED,
            "this daemon's GitHub tokens are set in the orchestrator's GitHub tokens section",
        ));
    }
    let (mut link, _) = host.open(daemon).await?;
    let ask = match change {
        GithubTokensChange::Read => ClientMsg::GithubTokensState { req: REQ },
        GithubTokensChange::Enable(enabled) => ClientMsg::GithubTokensEnable { req: REQ, enabled },
        GithubTokensChange::Token(token) => ClientMsg::GithubTokenSet { req: REQ, token },
    };
    match host.ask_slow(&mut link, &ask).await? {
        OperationResult::GithubTokens { enabled, saved } => {
            Ok(GithubTokensState { enabled, saved })
        }
        _ => Err(no_answer("GitHub tokens state")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trackers::host::fixtures::Handing;

    fn host(hands: bool) -> Handing {
        Handing::new(hands, &[], |ask| {
            let enabled = !matches!(ask, ClientMsg::GithubTokensEnable { enabled: false, .. });
            let saved = !matches!(ask, ClientMsg::GithubTokenSet { token: None, .. });
            Ok(OperationResult::GithubTokens { enabled, saved })
        })
    }

    #[tokio::test]
    async fn a_daemon_handed_the_orchestrators_tokens_has_none_of_its_own() {
        let moved = host(true);
        for change in [
            GithubTokensChange::Read,
            GithubTokensChange::Enable(true),
            GithubTokensChange::Token(None),
        ] {
            let refused = run(&moved, "d", change).await.unwrap_err();
            assert_eq!(refused.reason.as_deref(), Some(GITHUB_TOKENS_MOVED));
        }
        assert!(moved.daemon.asked().is_empty());
        let own = host(false);
        let state = |enabled, saved| Ok(GithubTokensState { enabled, saved });
        let read = run(&own, "d", GithubTokensChange::Read).await;
        assert_eq!(read, state(true, true));
        let off = run(&own, "d", GithubTokensChange::Enable(false)).await;
        assert_eq!(off, state(false, true));
        let removed = run(&own, "d", GithubTokensChange::Token(None)).await;
        assert_eq!(removed, state(true, false));
    }
}
