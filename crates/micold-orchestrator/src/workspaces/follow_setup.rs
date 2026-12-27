//! Follow the latest setup run of a location (#2061 M6a2): the answer has the run and its output so
//! far, and later changes and output go to the client until its handle drops.

use std::future::Future;
use std::path::PathBuf;

use micold_core::platform::client_api::messages::{ServerBody, ServerMessage};
use micold_core::sessions::session::SessionLocation;
use tokio::sync::mpsc;

use super::run_setup::known;
use super::setup::SetupHandle;
use crate::fleet::ask::{open_project, DaemonHost};
use crate::fleet::directory::ApiError;

/// The `setup_opened` body, and the handle that keeps its relay running.
pub(crate) type OpenedSetup = (ServerBody, SetupHandle);

/// The run a client follows.
pub(crate) struct Followed {
    /// The project's path.
    pub(crate) project: PathBuf,
    pub(crate) location: SessionLocation,
    /// The location's id, which the client's messages carry.
    pub(crate) name: String,
    /// Where they go.
    pub(crate) sink: mpsc::Sender<ServerMessage>,
}

/// What following a run asks of its daemon.
pub(crate) trait FollowHost: DaemonHost {
    /// Watch `run` on `link`, from its first line.
    fn follow(
        &self,
        link: Self::Link,
        run: Followed,
    ) -> impl Future<Output = Result<OpenedSetup, ApiError>> + Send;
}

/// Follow `location`'s latest run.
pub(crate) async fn run<H: FollowHost>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
    sink: mpsc::Sender<ServerMessage>,
) -> Result<OpenedSetup, ApiError> {
    let name = location.to_owned();
    let location = known(project, location)?;
    let (link, project) = open_project(host, daemon, project).await?;
    let followed = Followed {
        project,
        location,
        name,
        sink,
    };
    host.follow(link, followed).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::{listed, PROJECT};
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::CatalogSnapshot;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Vec<(SessionLocation, String)>>);

    impl DaemonHost for Host {
        type Link = ();

        async fn open(&self, _: &str) -> Result<((), CatalogSnapshot), ApiError> {
            Ok(((), listed()))
        }
    }

    impl FollowHost for Host {
        async fn follow(&self, _: (), run: Followed) -> Result<OpenedSetup, ApiError> {
            assert_eq!(run.project, PathBuf::from("/srv/shop"));
            self.0.lock().unwrap().push((run.location, run.name));
            Err(ApiError::new(ErrorCode::Timeout, "no run"))
        }
    }

    #[tokio::test]
    async fn a_run_is_followed_under_the_id_its_client_named_and_only_in_a_known_project() {
        let host = Host::default();
        let follow = |project: &'static str, location: String| {
            let (host, (sink, _)) = (&host, mpsc::channel(1));
            async move {
                let followed = run(host, "d", project, &location, sink).await;
                followed.unwrap_err().code
            }
        };
        let root = format!("{PROJECT}#");
        assert_eq!(follow(PROJECT, root.clone()).await, ErrorCode::Timeout);
        assert_eq!(follow(PROJECT, "x#".into()).await, ErrorCode::NotFound);
        assert_eq!(follow("nope", "nope#".into()).await, ErrorCode::NotFound);
        let followed = host.0.lock().unwrap();
        assert_eq!(*followed, [(SessionLocation::Default, root)]);
    }
}
