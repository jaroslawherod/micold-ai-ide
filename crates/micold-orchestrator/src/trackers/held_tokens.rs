//! The GitHub tokens a daemon holds for its work now, never a value (#2126 M6, FR-017).
//!
//! `unsupported` for a daemon that did not announce `held-tokens/1` or keeps its own token, so the
//! client shows the per-daemon block there.

use micold_core::coordination::work_order::CAP_HELD_TOKENS;
use micold_core::platform::protocol::messages::{ClientMsg, HeldToken, OperationResult};

use super::host::TokenHandover;
use crate::fleet::ask::{no_answer, Capabilities, DaemonAsk};
use crate::fleet::directory::{unsupported, ApiError, REQ};

/// The tokens `daemon` holds.
pub(crate) async fn run<H: DaemonAsk + TokenHandover + Capabilities>(
    host: &H,
    daemon: &str,
) -> Result<Vec<HeldToken>, ApiError> {
    if !host.hands_tokens_to(daemon) || !host.announced(daemon, CAP_HELD_TOKENS) {
        return Err(unsupported());
    }
    let (mut link, _) = host.open(daemon).await?;
    let ask = ClientMsg::HeldTokensList { req: REQ };
    match host.ask_slow(&mut link, &ask).await? {
        OperationResult::HeldTokens { tokens } => Ok(tokens),
        _ => Err(no_answer("held tokens")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trackers::host::fixtures::Handing;

    #[tokio::test]
    async fn only_a_daemon_that_is_handed_tokens_and_can_say_so_is_asked() {
        let held = |hands, capabilities: &[&'static str]| {
            Handing::new(hands, capabilities, |_| {
                Ok(OperationResult::HeldTokens { tokens: Vec::new() })
            })
        };
        assert_eq!(
            run(&held(true, &[CAP_HELD_TOKENS]), "d").await,
            Ok(Vec::new())
        );
        for host in [held(true, &[]), held(false, &[CAP_HELD_TOKENS])] {
            assert_eq!(run(&host, "d").await, Err(unsupported()));
            assert!(host.daemon.asked().is_empty());
        }
    }
}
