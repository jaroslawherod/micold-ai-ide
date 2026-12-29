//! Restart a session with a configuration refresh (#2630 FR-007, research R3).
//!
//! Its location's task gets its order again with what the project maps now, unless a work order
//! holds the worktree (FR-005: that order carries its upstreams); a refused or failed hold fails
//! the request before anything is stopped. Then a live session is stopped and started again,
//! which binds afresh and resumes the conversation (FR-008).

use std::future::Future;

use micold_core::coordination::work_order::TaskId;
use micold_core::platform::protocol::messages::{ProjectSnapshot, SessionSummary, WireLifecycle};
use micold_core::sessions::session::SessionId;

use super::host::{find_session, no_session, SessionHost};
use crate::fleet::directory::{location_id, project_id, ApiError, Hold};

/// What restarting a session asks of its daemon and of the orchestrator's books.
pub(crate) trait RestartHost: SessionHost {
    /// Hand a unit's session over several repositories its access again; whether it is one.
    fn hold_workspace_access(
        &self,
        daemon: &str,
        project: &ProjectSnapshot,
        summary: &SessionSummary,
    ) -> impl Future<Output = Result<bool, ApiError>> + Send;

    /// Whether a work order holds the worktree `dir`.
    fn has_work_order(&self, daemon: &str, project: &ProjectSnapshot, dir: &str) -> bool;

    /// Whether the task book lists `task` on `daemon`.
    fn is_booked(&self, daemon: &str, project: &ProjectSnapshot, task: &TaskId) -> bool;

    /// Order the location's task again.
    fn hold(
        &self,
        link: &mut Self::Link,
        daemon: &str,
        project: &ProjectSnapshot,
        dir: &str,
        hold: Hold,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;

    /// Give the daemon the flow the session runs by, when it lost it (#3060). It resumes a session that
    /// waited for one, so what the session needs besides is held before.
    fn give_flow(
        &self,
        daemon: &str,
        summary: &SessionSummary,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;

    /// Stop `session` when `stop`, start it again, and wait until the daemon has read both.
    fn relaunch(
        &self,
        link: &mut Self::Link,
        session: SessionId,
        stop: bool,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;
}

/// Whether a process hosts the session, or is being started for it: its CLI already has its
/// environment, the location's token included.
pub(crate) fn summary_is_hosted(lifecycle: &WireLifecycle) -> bool {
    matches!(
        lifecycle,
        WireLifecycle::Running | WireLifecycle::Starting | WireLifecycle::Restarting { .. }
    )
}

/// Restart `session` on `daemon`.
pub(crate) async fn run<H: RestartHost>(
    host: &H,
    daemon: &str,
    session: &str,
) -> Result<(), ApiError> {
    let (mut link, catalog) = host.open(daemon).await?;
    let (project, summary) = find_session(&catalog, session).ok_or_else(|| no_session(session))?;
    let dir = summary.worktree_dir.as_deref().unwrap_or("");
    if !host.hold_workspace_access(daemon, project, summary).await?
        && !host.has_work_order(daemon, project, dir)
    {
        let task = TaskId::for_location(&location_id(&project_id(project), Some(dir)));
        let hold = if host.is_booked(daemon, project, &task) {
            Hold::Change
        } else {
            Hold::Begin
        };
        host.hold(&mut link, daemon, project, dir, hold).await?;
    }
    host.give_flow(daemon, summary).await?;
    host.relaunch(&mut link, summary.id, summary_is_hosted(&summary.lifecycle))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::host::fixtures::{catalog, id, session};
    use micold_core::platform::protocol::messages::CatalogSnapshot;
    use micold_core::sessions::session::SessionKind;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host {
        booked: bool,
        ordered: bool,
        refuses: bool,
        log: Mutex<Vec<String>>,
    }

    impl SessionHost for Host {
        type Link = ();

        async fn open(&self, _: &str) -> Result<((), CatalogSnapshot), ApiError> {
            let one = session(1, None, SessionKind::Structured, WireLifecycle::Running);
            Ok(((), catalog(vec![one])))
        }
    }

    impl RestartHost for Host {
        async fn hold_workspace_access(
            &self,
            _: &str,
            _: &ProjectSnapshot,
            _: &SessionSummary,
        ) -> Result<bool, ApiError> {
            Ok(false)
        }

        fn has_work_order(&self, _: &str, _: &ProjectSnapshot, _: &str) -> bool {
            self.ordered
        }

        fn is_booked(&self, _: &str, _: &ProjectSnapshot, _: &TaskId) -> bool {
            self.booked
        }

        async fn give_flow(&self, _: &str, _: &SessionSummary) -> Result<(), ApiError> {
            self.log.lock().unwrap().push("flow".to_owned());
            Ok(())
        }

        async fn hold(
            &self,
            _: &mut (),
            _: &str,
            _: &ProjectSnapshot,
            _: &str,
            hold: Hold,
        ) -> Result<(), ApiError> {
            self.log.lock().unwrap().push(format!("hold {hold:?}"));
            match self.refuses {
                true => Err(ApiError::refused("token_missing", "no")),
                false => Ok(()),
            }
        }

        async fn relaunch(&self, _: &mut (), _: SessionId, stop: bool) -> Result<(), ApiError> {
            self.log.lock().unwrap().push(format!("relaunch {stop}"));
            Ok(())
        }
    }

    #[tokio::test]
    async fn the_task_is_ordered_again_before_anything_is_stopped() {
        let log = |host: Host| async move {
            let done = run(&host, "d", &id(1).to_string()).await;
            (done.is_ok(), host.log.lock().unwrap().clone())
        };
        let (ok, seen) = log(Host::default()).await;
        assert!(ok);
        assert_eq!(seen, ["hold Begin", "flow", "relaunch true"]);
        let booked = Host {
            booked: true,
            ..Host::default()
        };
        assert_eq!(
            log(booked).await.1,
            ["hold Change", "flow", "relaunch true"]
        );
        let ordered = Host {
            ordered: true,
            ..Host::default()
        };
        assert_eq!(log(ordered).await.1, ["flow", "relaunch true"]);
        let refused = Host {
            refuses: true,
            ..Host::default()
        };
        assert_eq!(log(refused).await, (false, vec!["hold Begin".to_owned()]));
    }
}
