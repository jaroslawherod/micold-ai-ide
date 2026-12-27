//! Change a location's review comments (#2061 M5e2).

use micold_core::platform::client_api::messages::ReviewEdit;

use super::entry::{self, Known, ReviewEntry};
use super::host::open_location;
use super::review_relay::wire_edit;
use crate::fleet::ask::DaemonAsk;
use crate::fleet::directory::ApiError;
use crate::trackers::host::GithubReads;

/// Apply `edit` to `location`'s comments; the entry read after it.
pub(crate) async fn run<H: GithubReads + DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
    edit: &ReviewEdit,
) -> Result<ReviewEntry, ApiError> {
    let at = open_location(host, daemon, project, location).await?;
    let change = entry::edit(&at, wire_edit(edit)?);
    entry::change(host, at, change, Known::default()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::review::entry::fixtures::marked;
    use crate::trackers::host::fixtures::Tracked;
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};

    /// Asked to clear the sent comments of `pr`; the edit is `stored` or refused, the read back
    /// is refused.
    async fn clear(pr: Option<u64>, stored: bool) -> (ApiError, usize) {
        let host = Tracked::new(None, move |ask| match ask {
            ClientMsg::ReviewEdit { .. } if stored => Ok(OperationResult::Ack),
            _ => Err(ApiError::refused("busy", "a send is in progress")),
        });
        let edit = ReviewEdit::ClearSent { pr };
        let at = format!("{PROJECT}#feat");
        let refused = run(&host, "d", PROJECT, &at, &edit).await.unwrap_err();
        (refused, host.daemon.asked().len())
    }

    #[tokio::test]
    async fn a_stored_edit_that_cannot_be_read_back_is_no_refusal() {
        let (refused, asked) = clear(None, false).await;
        assert_eq!((refused.reason.as_deref(), asked), (Some("busy"), 1));
        let (stored, asked) = clear(None, true).await;
        assert_eq!((stored.code, asked), (ErrorCode::Internal, 2));
        assert!(stored.message.contains("was stored"), "{stored:?}");
        let (invalid, asked) = clear(Some(0), true).await;
        assert_eq!(invalid.reason.as_deref(), Some("invalid_input"));
        assert_eq!(asked, 0);
    }

    #[tokio::test]
    async fn an_edit_answers_the_entry_after_it() {
        let host = Tracked::new(None, |ask| match ask {
            ClientMsg::ReviewEdit { worktree_dir, .. } => {
                assert_eq!(worktree_dir, "", "the project root");
                Ok(OperationResult::Ack)
            }
            _ => Ok(marked(&[])),
        });
        let edit = ReviewEdit::DiscardPending { pr: None };
        let after = run(&host, "d", PROJECT, &format!("{PROJECT}#"), &edit).await;
        assert_eq!(after, Ok((Vec::new(), false, Vec::new())));
    }
}
