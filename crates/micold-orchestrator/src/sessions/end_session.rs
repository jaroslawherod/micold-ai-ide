//! End a session: kill it and delete its record (#2061), and let its location's task go.
//!
//! A session that is not there is ended already: the answer is `Ok`, and an id that is no session
//! id reaches no daemon at all.

use std::future::Future;

use micold_core::coordination::work_order::TaskId;
use micold_core::sessions::session::SessionId;

use super::host::{find_session, SessionHost};
use crate::fleet::directory::{location_id, project_id, ApiError};

/// What ending a session asks of its daemon.
pub(crate) trait EndHost: SessionHost {
    /// Kill `session` and delete its record; `Ok` when the daemon has none.
    fn delete(
        &self,
        link: &mut Self::Link,
        session: SessionId,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;
}

/// The token a daemon holds for the sessions of a location, which creating and ending one let go.
pub(crate) trait TaskRelease: SessionHost {
    /// Whether `daemon` holds a task's token for the sessions of a location.
    fn takes_task_tokens(&self, daemon: &str) -> bool;

    /// Tell the daemon `task` may be over; `vacant` when no session is left at its location, so
    /// that the orchestrator's own books let it go too (FR-009, FR-023).
    fn release(&self, link: &mut Self::Link, daemon: &str, task: TaskId, vacant: bool);
}

/// End `session` on `daemon`.
pub(crate) async fn run<H: EndHost + TaskRelease>(
    host: &H,
    daemon: &str,
    session: &str,
) -> Result<(), ApiError> {
    let Ok(uuid) = uuid::Uuid::parse_str(session) else {
        return Ok(());
    };
    let session = SessionId(uuid);
    let (mut link, catalog) = host.open(daemon).await?;
    // #2126 M6 (FR-009): the daemon ends the location's task once the location has no session
    // left, by whatever route the last one goes (review A F2); `EndTask` after the delete says so
    // again and never ends a task a session still uses, so no catalogue snapshot is read.
    let location = find_session(&catalog, &session.to_string()).map(|(p, s)| {
        let dir = s.worktree_dir.as_deref().unwrap_or("");
        let vacant = !p
            .sessions
            .iter()
            .any(|o| o.id != s.id && o.worktree_dir.as_deref().unwrap_or("") == dir);
        let task = TaskId::for_location(&location_id(&project_id(p), Some(dir)));
        (task, vacant)
    });
    host.delete(&mut link, session).await?;
    if let Some((task, vacant)) = location.filter(|_| host.takes_task_tokens(daemon)) {
        host.release(&mut link, daemon, task, vacant);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::host::fixtures::{catalog, id, session};
    use micold_core::platform::protocol::messages::{CatalogSnapshot, WireLifecycle};
    use micold_core::sessions::session::SessionKind;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host {
        refuses: bool,
        log: Mutex<Vec<String>>,
    }

    impl SessionHost for Host {
        type Link = ();

        async fn open(&self, _: &str) -> Result<((), CatalogSnapshot), ApiError> {
            self.log.lock().unwrap().push("open".into());
            let run = |n, dir| session(n, dir, SessionKind::Structured, WireLifecycle::Running);
            let sessions = vec![run(1, Some("a")), run(2, Some("b")), run(3, Some("b"))];
            Ok(((), catalog(sessions)))
        }
    }

    impl EndHost for Host {
        async fn delete(&self, _: &mut (), _: SessionId) -> Result<(), ApiError> {
            match self.refuses {
                true => Err(ApiError::refused("io_failed", "no")),
                false => Ok(()),
            }
        }
    }

    impl TaskRelease for Host {
        fn takes_task_tokens(&self, _: &str) -> bool {
            true
        }

        fn release(&self, _: &mut (), _: &str, task: TaskId, vacant: bool) {
            let line = format!("release {task:?} {vacant}");
            self.log.lock().unwrap().push(line);
        }
    }

    #[tokio::test]
    async fn a_location_is_vacant_only_when_its_last_session_ends_and_a_refusal_releases_nothing() {
        let host = Host::default();
        run(&host, "d", &id(1).to_string()).await.unwrap();
        run(&host, "d", &id(2).to_string()).await.unwrap();
        let log = host.log.lock().unwrap().clone();
        assert!(log[1].ends_with("true"), "{log:?}");
        assert!(log[3].ends_with("false"), "{log:?}");

        let host = Host {
            refuses: true,
            ..Host::default()
        };
        assert!(run(&host, "d", &id(1).to_string()).await.is_err());
        run(&host, "d", "not-an-id").await.unwrap();
        assert_eq!(*host.log.lock().unwrap(), ["open"]);
    }
}
