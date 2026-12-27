//! Set or clear a session's display name (#2061 FR-013).
//!
//! Research R7: a session's name is its location's display name, set with `WorktreeRename`;
//! clearing it names the location by its directory again, which is no override. A session at the
//! project root has no location of its own and is refused `not_renamable`, with the sentence the
//! agent tool `rename_worktree` refuses the root with too.

use std::future::Future;
use std::path::PathBuf;

use micold_core::sessions::naming::ROOT_NOT_RENAMABLE;

use super::host::{find_session, no_session, SessionHost};
use crate::fleet::directory::ApiError;

/// What renaming a session asks of its daemon.
pub(crate) trait RenameHost: SessionHost {
    /// Give the location `dir` of the project at `project` the display name `name`.
    fn name_location(
        &self,
        link: &mut Self::Link,
        project: PathBuf,
        dir: String,
        name: String,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;
}

/// Set (`Some`) or clear (`None` or blank) `session`'s display name.
pub(crate) async fn run<H: RenameHost>(
    host: &H,
    daemon: &str,
    session: &str,
    name: Option<&str>,
) -> Result<(), ApiError> {
    let (mut link, catalog) = host.open(daemon).await?;
    let (project, summary) = find_session(&catalog, session).ok_or_else(|| no_session(session))?;
    let Some(dir) = summary.worktree_dir.clone() else {
        return Err(ApiError::refused("not_renamable", ROOT_NOT_RENAMABLE));
    };
    let name = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map_or_else(|| dir.clone(), str::to_owned);
    host.name_location(&mut link, project.path.clone(), dir, name)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::host::fixtures::{catalog, id, session};
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::{CatalogSnapshot, WireLifecycle};
    use micold_core::sessions::session::SessionKind;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Vec<String>>);

    impl SessionHost for Host {
        type Link = ();

        async fn open(&self, _: &str) -> Result<((), CatalogSnapshot), ApiError> {
            let lifecycle = WireLifecycle::Running;
            let sessions = vec![
                session(1, Some("feat"), SessionKind::Structured, lifecycle.clone()),
                session(2, None, SessionKind::Structured, lifecycle),
            ];
            Ok(((), catalog(sessions)))
        }
    }

    impl RenameHost for Host {
        async fn name_location(
            &self,
            _: &mut (),
            _: PathBuf,
            dir: String,
            name: String,
        ) -> Result<(), ApiError> {
            self.0.lock().unwrap().push(format!("{dir}={name}"));
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_name_is_the_locations_and_the_project_root_takes_none() {
        let host = Host::default();
        let worktree = id(1).to_string();
        run(&host, "d", &worktree, Some(" New ")).await.unwrap();
        run(&host, "d", &worktree, Some("  ")).await.unwrap();
        assert_eq!(*host.0.lock().unwrap(), ["feat=New", "feat=feat"]);

        let root = run(&host, "d", &id(2).to_string(), Some("x")).await;
        assert_eq!(
            root,
            Err(ApiError::refused("not_renamable", ROOT_NOT_RENAMABLE))
        );
        let unknown = run(&host, "d", "nope", None).await.unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
    }
}
