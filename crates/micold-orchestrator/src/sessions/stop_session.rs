//! Stop a session's process and keep its record (#3001).
//!
//! A coordinator's session is not stopped on its own (#3001 FR-005): its supervisor would start
//! another one in its place, without the conversation and the waiting messages.

use std::future::Future;

use crate::fleet::directory::ApiError;

/// What stopping a session asks of its host.
pub(crate) trait StopHost: Sync {
    /// Whether a coordinator's runtime runs `session`.
    fn runs_a_coordinator(
        &self,
        session: &str,
    ) -> impl Future<Output = Result<bool, ApiError>> + Send;

    /// Stop the session's process on `daemon`.
    fn stop(
        &self,
        daemon: &str,
        session: &str,
    ) -> impl Future<Output = Result<(), ApiError>> + Send;
}

/// Stop `session`, unless it is a coordinator's.
pub(crate) async fn run<H: StopHost>(
    host: &H,
    daemon: &str,
    session: &str,
) -> Result<(), ApiError> {
    if host.runs_a_coordinator(session).await? {
        return Err(ApiError::refused(
            "coordinator_session",
            "a coordinator's session is not stopped on its own: another one would take its place",
        ));
    }
    host.stop(daemon, session).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Vec<String>>);

    impl StopHost for Host {
        async fn runs_a_coordinator(&self, session: &str) -> Result<bool, ApiError> {
            Ok(session == "lead")
        }

        async fn stop(&self, _: &str, session: &str) -> Result<(), ApiError> {
            self.0.lock().unwrap().push(session.to_owned());
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_coordinators_session_is_not_stopped() {
        let host = Host::default();
        let refused = run(&host, "d", "lead").await.unwrap_err();
        assert_eq!(refused.reason.as_deref(), Some("coordinator_session"));
        assert!(host.0.lock().unwrap().is_empty(), "nothing was stopped");
        run(&host, "d", "other").await.unwrap();
        assert_eq!(*host.0.lock().unwrap(), ["other"]);
    }
}
