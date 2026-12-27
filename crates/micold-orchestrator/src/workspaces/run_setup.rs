//! Run a project's setup command at one of its locations, or end the run there (#2061 M6a2).

use micold_core::platform::client_api::messages::ErrorCode;
use micold_core::platform::protocol::messages::ClientMsg;
use micold_core::sessions::session::SessionLocation;

use super::host::SetupKeeper;
use super::project_setup::send_kept;
use super::setup::location_of;
use crate::fleet::ask::{open_project, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};
use crate::fleet::list::LIST_DEADLINE;

/// Run the command at `location`; the daemon is given the one kept for `project` first.
pub(crate) async fn start<H: DaemonAsk + SetupKeeper>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
) -> Result<(), ApiError> {
    let location = known(project, location)?;
    let (mut link, path) = open_project(host, daemon, project).await?;
    send_kept(host, &mut link, daemon, project, &path).await?;
    let run = ClientMsg::SetupRun {
        req: REQ,
        project: path,
        location,
    };
    host.ask(&mut link, &run, LIST_DEADLINE).await?;
    Ok(())
}

/// End the run at `location`.
pub(crate) async fn stop<H: DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
) -> Result<(), ApiError> {
    let location = known(project, location)?;
    let (mut link, project) = open_project(host, daemon, project).await?;
    let stop = ClientMsg::SetupStop {
        req: REQ,
        project,
        location,
    };
    host.ask(&mut link, &stop, LIST_DEADLINE).await?;
    Ok(())
}

/// The location `location` of `project`, or `not_found`.
pub(super) fn known(project: &str, location: &str) -> Result<SessionLocation, ApiError> {
    location_of(project, location)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no location {location}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::workspaces::fixtures::Keeping;
    use micold_core::platform::protocol::messages::OperationResult;

    #[tokio::test]
    async fn a_run_sends_the_kept_command_first_and_a_stop_does_not() {
        let host = Keeping::new(Some("make"), |_| Ok(OperationResult::Ack));
        let at = format!("{PROJECT}#feat");
        start(&host, "d", PROJECT, &at).await.unwrap();
        stop(&host, "d", PROJECT, &at).await.unwrap();
        let asked = host.daemon.asked();
        assert!(matches!(asked[0], ClientMsg::ProjectSetupSet { .. }));
        assert!(matches!(asked[1], ClientMsg::SetupRun { .. }));
        assert!(matches!(asked[2], ClientMsg::SetupStop { .. }));
        for refused in [
            start(&host, "d", PROJECT, "other#feat").await,
            stop(&host, "d", PROJECT, "other#feat").await,
        ] {
            assert_eq!(refused.unwrap_err().code, ErrorCode::NotFound);
        }
        assert_eq!(host.daemon.asked().len(), 3);
    }
}
