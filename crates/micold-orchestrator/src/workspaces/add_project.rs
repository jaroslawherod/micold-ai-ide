//! Add a git repository root of a daemon's machine as a project (#2061 M4a).
//!
//! The open-project gate (FR-001a): the daemon's git must call the path a repository root, because
//! its `ProjectAdd` takes any folder.

use std::path::{Component, Path, PathBuf};

use micold_core::platform::mcp::peer::CREATE_DEADLINE;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};

use super::host::Placements;
use crate::fleet::ask::DaemonAsk;
use crate::fleet::directory::{ApiError, REQ};

/// Add the repository at `path` on `daemon`.
pub(crate) async fn run<H: DaemonAsk + Placements>(
    host: &H,
    daemon: &str,
    path: &str,
) -> Result<(), ApiError> {
    let path = normal(path)?;
    let (mut link, _) = host.open(daemon).await?;
    // `git rev-parse` and the worktree scan `ProjectAdd` runs are slow on a cold or network mount:
    // allow for them as for a session's create.
    let query = ClientMsg::RepoRootQuery {
        req: REQ,
        path: path.clone(),
    };
    let OperationResult::RepoRoot {
        is_repo_root: true, ..
    } = host.ask(&mut link, &query, CREATE_DEADLINE).await?
    else {
        return Err(ApiError::refused(
            "not_a_repository",
            format!("{} is not a git repository root", path.display()),
        ));
    };
    let add = ClientMsg::ProjectAdd {
        req: REQ,
        path: path.clone(),
    };
    host.ask(&mut link, &add, CREATE_DEADLINE).await?;
    host.place_added(daemon, |p| p.path == path).await;
    Ok(())
}

/// A path is stored as given, so one repository typed two ways would be two projects: take only an
/// absolute path with no `..`, rebuilt from its parts (no `.`, no trailing separator).
fn normal(path: &str) -> Result<PathBuf, ApiError> {
    let typed = Path::new(path);
    if !typed.is_absolute() || typed.components().any(|c| c == Component::ParentDir) {
        return Err(ApiError::refused(
            "invalid_path",
            format!("{path} is not an absolute path without `..`"),
        ));
    }
    Ok(typed.components().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::fixtures::Placing;

    /// Only `/srv/shop` is a repository.
    fn host() -> Placing {
        Placing::new(|ask| {
            Ok(match ask {
                ClientMsg::RepoRootQuery { path, .. } => OperationResult::RepoRoot {
                    path: path.clone(),
                    is_repo_root: path == Path::new("/srv/shop"),
                },
                _ => OperationResult::Ack,
            })
        })
    }

    #[tokio::test]
    async fn a_repository_typed_two_ways_is_one_project_and_is_placed() {
        let host = host();
        run(&host, "d", "/srv/./shop/").await.unwrap();
        let asked = host.daemon.asked();
        assert!(
            matches!(&asked[1], ClientMsg::ProjectAdd { path, .. } if path.as_os_str() == "/srv/shop"),
            "{asked:?}"
        );
        assert_eq!(host.placed(), 1);
    }

    #[tokio::test]
    async fn a_folder_that_is_no_repository_root_and_a_path_that_is_not_plain_are_refused() {
        let host = host();
        for (path, reason, asked) in [
            ("srv/shop", "invalid_path", 0),
            ("/srv/a/../shop", "invalid_path", 0),
            ("/srv", "not_a_repository", 1),
        ] {
            let refused = run(&host, "d", path).await.unwrap_err();
            assert_eq!(refused.reason.as_deref(), Some(reason));
            assert_eq!(host.daemon.asked().len(), asked);
        }
        assert_eq!(host.placed(), 0);
    }
}
