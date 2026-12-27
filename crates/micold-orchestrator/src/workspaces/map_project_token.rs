//! Map a project to a GitHub token, or clear its mapping (#2126 M4).
//!
//! Work in hand holds the token of the old mapping: when the mapping moved, it is handed the new one
//! (#2614).

use std::future::Future;

use micold_core::platform::client_api::messages::GithubTokenRow;

use super::host::WorkInHand;
use crate::trackers::tokens::TokenFailure;

/// What mapping a project asks of the registry.
pub(crate) trait MapStore: WorkInHand {
    /// Map `project` to `token`, asked for by `actor`: every token after it, and whether the
    /// mapping changed.
    fn map(
        &self,
        actor: &str,
        project: &str,
        token: Option<String>,
    ) -> impl Future<Output = Result<(Vec<GithubTokenRow>, bool), TokenFailure>> + Send;
}

/// Map `project` to `token`.
pub(crate) async fn run<H: MapStore>(
    host: &H,
    actor: &str,
    project: &str,
    token: Option<String>,
) -> Result<Vec<GithubTokenRow>, TokenFailure> {
    let (rows, moved) = host.map(actor, project, token).await?;
    if moved {
        host.hand_over_again(project.trim()).await;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::fixtures::Work;

    impl MapStore for Work {
        async fn map(
            &self,
            _: &str,
            _: &str,
            token: Option<String>,
        ) -> Result<(Vec<GithubTokenRow>, bool), TokenFailure> {
            match token.as_deref() {
                Some("gone") => Err(TokenFailure::UnknownToken),
                token => Ok((Vec::new(), token != Some("same"))),
            }
        }
    }

    #[tokio::test]
    async fn work_in_hand_is_handed_a_token_again_only_when_the_mapping_moved() {
        let host = Work::default();
        for token in ["gone", "same"] {
            let _ = run(&host, "me", "p", Some(token.into())).await;
        }
        assert!(host.told().is_empty());
        run(&host, "me", " p ", None).await.unwrap();
        assert_eq!(host.told(), ["p"]);
    }
}
