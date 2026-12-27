//! Change a registry project's settings (#2126 M4).
//!
//! A running session's order carries some of them: the token, the git author, the environment names.
//! A change of one of those is handed to the project's work in hand; placements, prompts and the
//! like leave it alone (#2614).

use std::future::Future;

use micold_core::platform::client_api::messages::{ProjectPatch, RegistryProject};

use super::host::WorkInHand;
use crate::trackers::tokens::TokenFailure;

/// What changing a project asks of the registry.
pub(crate) trait UpdateStore: WorkInHand {
    /// Apply `patch` to `project`, asked for by `actor`; the registry after it.
    fn update(
        &self,
        actor: &str,
        project: &str,
        patch: ProjectPatch,
    ) -> impl Future<Output = Result<Vec<RegistryProject>, TokenFailure>> + Send;
}

/// Apply `patch` to `project`.
pub(crate) async fn run<H: UpdateStore>(
    host: &H,
    actor: &str,
    project: &str,
    patch: ProjectPatch,
) -> Result<Vec<RegistryProject>, TokenFailure> {
    let in_orders =
        patch.token.is_some() || patch.git_identity.is_some() || patch.env_allowlist.is_some();
    let projects = host.update(actor, project, patch).await?;
    if in_orders {
        host.hand_over_again(project.trim()).await;
    }
    Ok(projects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::fixtures::Work;

    impl UpdateStore for Work {
        async fn update(
            &self,
            _: &str,
            project: &str,
            _: ProjectPatch,
        ) -> Result<Vec<RegistryProject>, TokenFailure> {
            match project {
                "gone" => Err(TokenFailure::UnknownProject),
                _ => Ok(Vec::new()),
            }
        }
    }

    #[tokio::test]
    async fn only_a_stored_change_that_an_order_carries_reaches_work_in_hand() {
        let token = || ProjectPatch {
            token: Some(None),
            ..ProjectPatch::default()
        };
        let git = ProjectPatch {
            git_identity: Some(None),
            ..ProjectPatch::default()
        };
        let names = ProjectPatch {
            env_allowlist: Some(Vec::new()),
            ..ProjectPatch::default()
        };
        let host = Work::default();
        assert!(run(&host, "me", "gone", token()).await.is_err());
        run(&host, "me", "p", ProjectPatch::default())
            .await
            .unwrap();
        assert!(host.told().is_empty());
        for patch in [token(), git, names] {
            run(&host, "me", " p ", patch).await.unwrap();
        }
        assert_eq!(host.told(), ["p", "p", "p"]);
    }
}
