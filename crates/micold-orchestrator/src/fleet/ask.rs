//! The ports a use case asks a daemon through: open a conversation, and one operation on it.
//! [`super::directory::InProcess`] implements them over the daemon link.

use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use micold_core::platform::client_api::messages::ErrorCode;
use micold_core::platform::protocol::messages::{CatalogSnapshot, ClientMsg, OperationResult};

use super::directory::{find_project, ApiError};

/// Reaches the daemon a use case acts on.
pub(crate) trait DaemonHost: Sync {
    /// An open conversation with one daemon.
    type Link: Send;

    /// Open a conversation with `daemon`, with its catalog as of now.
    fn open(
        &self,
        daemon: &str,
    ) -> impl Future<Output = Result<(Self::Link, CatalogSnapshot), ApiError>> + Send;
}

/// Asks a daemon one operation at a time, each numbered [`super::directory::REQ`].
pub(crate) trait DaemonAsk: DaemonHost {
    /// The result of `request`, awaited for `within`; the daemon's refusal is `refused` with its
    /// kind as the reason.
    fn ask(
        &self,
        link: &mut Self::Link,
        request: &ClientMsg,
        within: Duration,
    ) -> impl Future<Output = Result<OperationResult, ApiError>> + Send;

    /// [`Self::ask`] for a request that may run git or reach the network: it has 30 seconds, and
    /// the reason of a refusal is the daemon's own code where it sent one.
    fn ask_slow(
        &self,
        link: &mut Self::Link,
        request: &ClientMsg,
    ) -> impl Future<Output = Result<OperationResult, ApiError>> + Send;
}

/// What a daemon said it can do when it linked.
pub(crate) trait Capabilities: Sync {
    /// Whether `daemon` announced `capability`.
    fn announced(&self, daemon: &str, capability: &str) -> bool;
}

/// A conversation with `daemon` and the path of its project `project`.
pub(crate) async fn open_project<H: DaemonHost>(
    host: &H,
    daemon: &str,
    project: &str,
) -> Result<(H::Link, PathBuf), ApiError> {
    let (link, catalog) = host.open(daemon).await?;
    let path = find_project(&catalog, project)?.path.clone();
    Ok((link, path))
}

/// The daemon answered another question than the one asked; `what` is the answer it should be.
pub(crate) fn no_answer(what: &str) -> ApiError {
    ApiError::new(ErrorCode::Internal, format!("no {what}"))
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! A daemon for the use cases' tests: a catalog, and an answer to each request.

    use std::sync::Mutex;

    use super::*;
    use crate::sessions::host::fixtures::catalog;
    use micold_core::platform::protocol::messages::{WorktreeSnapshot, WorktreeStatus};

    /// The project of the scripted daemon's catalog, by its id.
    pub(crate) const PROJECT: &str = "local:remote:github.com/o/shop";

    type Answer = Box<dyn Fn(&ClientMsg) -> Result<OperationResult, ApiError> + Send + Sync>;

    /// A daemon that lists [`PROJECT`] with the worktree `feat`, and answers with `answer`.
    pub(crate) struct Scripted {
        answer: Answer,
        asked: Mutex<Vec<ClientMsg>>,
    }

    impl Scripted {
        pub(crate) fn new(
            answer: impl Fn(&ClientMsg) -> Result<OperationResult, ApiError> + Send + Sync + 'static,
        ) -> Self {
            Self {
                answer: Box::new(answer),
                asked: Mutex::default(),
            }
        }

        /// What it was asked, in order.
        pub(crate) fn asked(&self) -> Vec<ClientMsg> {
            self.asked.lock().unwrap().clone()
        }

        pub(crate) fn answer(&self, request: &ClientMsg) -> Result<OperationResult, ApiError> {
            self.asked.lock().unwrap().push(request.clone());
            (self.answer)(request)
        }
    }

    fn worktree(dir: &str) -> WorktreeSnapshot {
        WorktreeSnapshot {
            daemon: Default::default(),
            dir_name: dir.into(),
            branch: Some(dir.into()),
            display_name: dir.into(),
            status: WorktreeStatus::Clean,
            path: format!("/srv/shop/{dir}").into(),
            included: false,
            parent: None,
            parent_dir: None,
        }
    }

    pub(crate) fn listed() -> CatalogSnapshot {
        let mut catalog = catalog(Vec::new());
        catalog.projects[0].worktrees = vec![worktree("feat")];
        catalog
    }

    impl DaemonHost for Scripted {
        type Link = ();

        async fn open(&self, _: &str) -> Result<((), CatalogSnapshot), ApiError> {
            Ok(((), listed()))
        }
    }

    impl DaemonAsk for Scripted {
        async fn ask(
            &self,
            _: &mut (),
            request: &ClientMsg,
            _: Duration,
        ) -> Result<OperationResult, ApiError> {
            self.answer(request)
        }

        async fn ask_slow(
            &self,
            _: &mut (),
            request: &ClientMsg,
        ) -> Result<OperationResult, ApiError> {
            self.answer(request)
        }
    }
}
