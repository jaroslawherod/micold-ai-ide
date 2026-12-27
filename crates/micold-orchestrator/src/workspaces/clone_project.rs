//! Clone a GitHub repository on a daemon and add it as a project (#2081).
//!
//! The daemon registers the project `cloning` and answers at once, before the clone ends.

use std::future::Future;
use std::path::PathBuf;

use micold_core::coordination::work_order::WorkOrder;
use micold_core::platform::mcp::peer::CREATE_DEADLINE;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::trackers::github_url::RepoIdentity;

use super::host::Placements;
use crate::fleet::ask::{no_answer, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};

/// What cloning asks beside the daemon.
pub(crate) trait CloneHost: DaemonAsk + Placements {
    /// The clone order for `repo` at `url` on `daemon`, when there is a token to hand over to a
    /// daemon that takes it; an ambiguous choice is refused `github_token_ambiguous` (FR-006). The
    /// hand-over is noted so a change of the token reaches the clone (FR-010).
    fn clone_order(
        &self,
        daemon: &str,
        repo: &RepoIdentity,
        url: &str,
    ) -> impl Future<Output = Result<Option<WorkOrder>, ApiError>> + Send;
}

/// Clone `repo` on `daemon`; the new project's id.
pub(crate) async fn run<H: CloneHost>(
    host: &H,
    daemon: &str,
    repo: &RepoIdentity,
) -> Result<String, ApiError> {
    let (mut link, _) = host.open(daemon).await?;
    let url = repo.clone_url();
    // #2126 M5b (FR-011): a daemon that takes task tokens clones by an order carrying the
    // project's token, chosen from the URL's owner and repository. With no token to hand over, or
    // an older daemon, the request is the old one and the daemon's own credentials apply.
    let add = match host.clone_order(daemon, repo, &url).await? {
        Some(order) => ClientMsg::WorkOrder {
            req: REQ,
            project: PathBuf::new(),
            order: Box::new(order),
        },
        None => ClientMsg::ProjectAddUrl { req: REQ, url },
    };
    let OperationResult::ProjectAdded {
        daemon: holder,
        identity,
    } = host.ask(&mut link, &add, CREATE_DEADLINE).await?
    else {
        return Err(no_answer("project added"));
    };
    host.place_added(daemon, |p| p.identity == identity).await;
    Ok(format!("{holder}:{identity}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::workspaces::fixtures::{order, Placing};
    use micold_core::trackers::github_url::parse_github_url;
    use micold_core::workspaces::project_identity::ProjectIdentity;

    /// Holds a token for the owner `o`, and two for `two`.
    impl CloneHost for Placing {
        async fn clone_order(
            &self,
            _: &str,
            _: &RepoIdentity,
            url: &str,
        ) -> Result<Option<WorkOrder>, ApiError> {
            if url.contains("/two/") {
                return Err(ApiError::refused("github_token_ambiguous", "two"));
            }
            Ok(url.contains("/o/").then(|| order("")))
        }
    }

    #[tokio::test]
    async fn a_token_is_handed_over_by_order_and_an_ambiguous_one_clones_nothing() {
        let host = Placing::new(|_| {
            Ok(OperationResult::ProjectAdded {
                daemon: Default::default(),
                identity: ProjectIdentity::new("remote:github.com/o/shop").unwrap(),
            })
        });
        let clone = |url: &str| parse_github_url(url).unwrap();
        let mine = clone("https://github.com/o/shop");
        assert_eq!(run(&host, "d", &mine).await.as_deref(), Ok(PROJECT));
        let open = clone("https://github.com/open/shop");
        run(&host, "d", &open).await.unwrap();
        let two = run(&host, "d", &clone("https://github.com/two/shop")).await;
        let reason = two.unwrap_err().reason;
        assert_eq!(reason.as_deref(), Some("github_token_ambiguous"));
        let asked = host.daemon.asked();
        assert!(matches!(asked[0], ClientMsg::WorkOrder { .. }));
        assert!(matches!(asked[1], ClientMsg::ProjectAddUrl { .. }));
        assert_eq!((asked.len(), host.placed()), (2, 2));
    }
}
