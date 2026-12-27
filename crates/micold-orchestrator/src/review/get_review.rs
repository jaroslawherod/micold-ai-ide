//! Read the review comments and marks of a location (#2061 M5e2).

use super::entry::{self, ReviewEntry};
use super::host::open_location;
use crate::fleet::ask::DaemonAsk;
use crate::fleet::directory::ApiError;
use crate::trackers::host::GithubReads;

/// The review entry of `location`.
pub(crate) async fn run<H: GithubReads + DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
) -> Result<ReviewEntry, ApiError> {
    entry::read(host, open_location(host, daemon, project, location).await?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::review::entry::fixtures::{marked, on};
    use crate::trackers::host::fixtures::Tracked;
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
    use micold_core::review::comment::Scope;

    async fn currency(host: &Tracked) -> Vec<Option<bool>> {
        let at = format!("{PROJECT}#feat");
        let (_, _, marks) = run(host, "d", PROJECT, &at).await.unwrap();
        marks.iter().map(|mark| mark.current).collect()
    }

    /// `PrChanges` of pull request 1 is `first`; 2 answers.
    fn two_pull_requests(first: ApiError) -> Tracked {
        Tracked::new(None, move |ask| match ask {
            ClientMsg::ReviewRead { .. } => {
                Ok(marked(&[Scope::PullRequest(1), Scope::PullRequest(2)]))
            }
            ClientMsg::PrChanges { number: 1, .. } => Err(first.clone()),
            ClientMsg::PrChanges { .. } => Ok(OperationResult::PrChanges {
                files: Vec::new(),
                total: 1,
                omitted: 0,
                ids: on(&["a.rs"], 'a'),
            }),
            other => panic!("{other:?}"),
        })
    }

    #[tokio::test]
    async fn a_mark_whose_change_cannot_be_read_is_unknown_and_the_review_still_answers() {
        let host = Tracked::new(None, |ask| match ask {
            ClientMsg::ReviewRead { .. } => Ok(marked(&[Scope::WorkingTree])),
            _ => Err(ApiError::refused("git_failed", "no")),
        });
        assert_eq!(currency(&host).await, [None]);
    }

    #[tokio::test]
    async fn a_refused_pull_request_read_goes_on_to_the_next_and_a_lost_one_stops() {
        let refused = two_pull_requests(ApiError::refused("gh_failed", "no"));
        assert_eq!(currency(&refused).await, [None, Some(true)]);
        let lost = two_pull_requests(ApiError::new(ErrorCode::Timeout, "late"));
        assert_eq!(currency(&lost).await, [None, None]);
    }
}
