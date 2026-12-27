//! A project's setup command (#2061 M6a2): read the one kept for it, replace it or clear it.

use std::path::Path;

use micold_core::platform::protocol::messages::ClientMsg;
use micold_core::workspaces::setup::SetupCommand;

use super::host::SetupKeeper;
use crate::fleet::ask::{open_project, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};
use crate::fleet::list::LIST_DEADLINE;

/// The command kept for `project`.
pub(crate) async fn read<H: SetupKeeper>(
    host: &H,
    daemon: &str,
    project: &str,
) -> Result<Option<String>, ApiError> {
    host.held_setup(daemon, project).await
}

/// Replace `project`'s command with `command`, or clear it when it is `None` or blank; the command
/// kept after it.
///
/// One change, send or forget of a project runs at a time, and the project is looked up under the
/// lock, so a forget in flight is not undone.
pub(crate) async fn set<H: DaemonAsk + SetupKeeper>(
    host: &H,
    daemon: &str,
    project: &str,
    command: Option<&str>,
) -> Result<Option<String>, ApiError> {
    let command = command.and_then(SetupCommand::parse);
    let lock = host.setup_lock(daemon, project);
    let _one_at_a_time = lock.lock().await;
    let (mut link, path) = open_project(host, daemon, project).await?;
    let kept = command.as_ref().map(|c| c.as_str().to_owned());
    let set = ClientMsg::ProjectSetupSet {
        req: REQ,
        project: path,
        command,
    };
    match kept.as_deref() {
        // A command is kept first: a timeout or a lost link leaves it kept, and the next run or
        // worktree sends it again.
        Some(text) => {
            host.keep_setup(daemon, project, Some(text)).await?;
            host.ask(&mut link, &set, LIST_DEADLINE).await?;
        }
        // A clear follows the user's intent, whether or not the daemon's answer arrives: the kept
        // command is cleared either way, so nothing the user cleared is sent again (#2061 D18). A
        // refused clear is reported after the store is cleared.
        None => {
            let sent = host.ask(&mut link, &set, LIST_DEADLINE).await;
            host.keep_setup(daemon, project, None).await?;
            sent?;
        }
    }
    Ok(kept)
}

/// Give the daemon the command kept for `project`, so a run or a new worktree finds it after the
/// daemon restarted. Keeping none sends nothing: the daemon's own command stands (it may have been
/// set elsewhere); only [`set`] clears it.
pub(crate) async fn send_kept<H: DaemonAsk + SetupKeeper>(
    host: &H,
    link: &mut H::Link,
    daemon: &str,
    project: &str,
    path: &Path,
) -> Result<(), ApiError> {
    let lock = host.setup_lock(daemon, project);
    let _one_at_a_time = lock.lock().await;
    // An unreadable store sends nothing: the daemon's own command stands, and a worktree is still
    // created.
    let held = host.held_setup(daemon, project).await.unwrap_or_else(|e| {
        tracing::warn!(daemon, project, error = %e.message, "the kept setup command was not read");
        None
    });
    let Some(command) = held.and_then(|text| SetupCommand::parse(&text)) else {
        return Ok(());
    };
    let set = ClientMsg::ProjectSetupSet {
        req: REQ,
        project: path.to_path_buf(),
        command: Some(command),
    };
    host.ask(link, &set, LIST_DEADLINE).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::workspaces::fixtures::Keeping;
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::platform::protocol::messages::OperationResult;

    fn lost() -> Keeping {
        Keeping::new(Some("old"), |_| {
            Err(ApiError::new(ErrorCode::Timeout, "no answer"))
        })
    }

    #[tokio::test]
    async fn a_command_is_kept_before_it_is_sent_and_a_clear_stands_without_an_answer() {
        let host = lost();
        assert!(set(&host, "d", PROJECT, Some("make")).await.is_err());
        assert_eq!(host.notes(), ["keep make", "ask"]);
        assert_eq!(read(&host, "d", PROJECT).await, Ok(Some("make".into())));
        let host = lost();
        assert!(set(&host, "d", PROJECT, Some(" ")).await.is_err());
        assert_eq!(host.notes(), ["ask", "keep -"]);
        assert_eq!(read(&host, "d", PROJECT).await, Ok(None));
    }

    #[tokio::test]
    async fn an_unknown_project_keeps_nothing() {
        let host = Keeping::new(None, |_| Ok(OperationResult::Ack));
        let unknown = set(&host, "d", "nope", Some("make")).await.unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
        assert!(host.notes().is_empty());
    }

    #[tokio::test]
    async fn only_a_command_that_is_kept_and_readable_is_sent() {
        let path = Path::new("/srv/shop");
        for (kept, fails, sent) in [
            (Some("make"), false, 1),
            (None, false, 0),
            (Some("make"), true, 0),
        ] {
            let mut host = Keeping::new(kept, |_| Ok(OperationResult::Ack));
            host.fails = fails;
            send_kept(&host, &mut (), "d", PROJECT, path).await.unwrap();
            assert_eq!(host.daemon.asked().len(), sent);
        }
    }
}
