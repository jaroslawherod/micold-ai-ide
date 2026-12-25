//! Cancelling one start attempt (feature 806, FR-019, data-model *AttemptLedger and CancelToken*).

use crate::fleet::sandbox::runtime::{ContainerId, ContainerRuntime};
pub use crate::platform::cancel::CancelToken;

/// What one start attempt created, so a failed or cancelled attempt removes exactly that (FR-020,
/// data-model *AttemptLedger and CancelToken*).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttemptLedger {
    /// The container this attempt created. Never an adopted one.
    pub created_container: Option<ContainerId>,
    /// The container whose daemon this attempt started. Never a daemon found running.
    pub started_daemon: Option<ContainerId>,
}

impl AttemptLedger {
    /// An attempt that has created nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// This attempt created (or may have created) container `id`.
    pub fn record_created(&mut self, id: ContainerId) {
        self.created_container = Some(id);
    }

    /// This attempt started the daemon in container `id`.
    pub fn record_daemon_started(&mut self, id: ContainerId) {
        self.started_daemon = Some(id);
    }

    /// Whether the attempt made anything that [`rollback`] would undo.
    pub fn is_empty(&self) -> bool {
        self.created_container.is_none() && self.started_daemon.is_none()
    }
}

/// Undo what `ledger` records: remove a container the attempt created (which ends any daemon in
/// it), else stop the container whose daemon the attempt started. An adopted container and a daemon
/// found running are not in the ledger and are left alone; the host's state directory is never
/// touched. Both calls are idempotent, so a rollback after a half-made container is safe.
pub fn rollback<R: ContainerRuntime + ?Sized>(
    ledger: &AttemptLedger,
    runtime: &R,
) -> Result<(), crate::fleet::sandbox::runtime::RuntimeError> {
    match (&ledger.created_container, &ledger.started_daemon) {
        (Some(id), _) => runtime.remove(id),
        (None, Some(id)) => runtime.stop(id),
        (None, None) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::sandbox::image::ImageChoice;
    use crate::fleet::sandbox::parse::{ContainerFacts, ImageFacts};
    use crate::fleet::sandbox::runtime::{
        ContainerRuntime, Progress, RuntimeCapabilities, RuntimeError, RuntimeVersion,
    };
    use crate::fleet::sandbox::SandboxSpec;
    use std::cell::RefCell;
    use std::time::Duration;

    /// Records the two calls a rollback may make; any other call is a bug in `rollback`.
    #[derive(Default)]
    struct Recording(RefCell<Vec<String>>);

    impl ContainerRuntime for Recording {
        fn stop(&self, id: &ContainerId) -> Result<(), RuntimeError> {
            self.0.borrow_mut().push(format!("stop {}", id.0));
            Ok(())
        }
        fn remove(&self, id: &ContainerId) -> Result<(), RuntimeError> {
            self.0.borrow_mut().push(format!("remove {}", id.0));
            Ok(())
        }
        fn detect(&self) -> Result<RuntimeVersion, RuntimeError> {
            unimplemented!()
        }
        fn probe(&self) -> Result<RuntimeCapabilities, RuntimeError> {
            unimplemented!()
        }
        fn inspect_image(&self, _: &str) -> Result<Option<ImageFacts>, RuntimeError> {
            unimplemented!()
        }
        fn acquire_image(
            &self,
            _: &ImageChoice,
            _: &mut dyn FnMut(Progress),
        ) -> Result<ImageFacts, RuntimeError> {
            unimplemented!()
        }
        fn create(&self, _: &SandboxSpec) -> Result<ContainerId, RuntimeError> {
            unimplemented!()
        }
        fn start(&self, _: &ContainerId) -> Result<(), RuntimeError> {
            unimplemented!()
        }
        fn inspect(&self, _: &ContainerId) -> Result<ContainerFacts, RuntimeError> {
            unimplemented!()
        }
        fn find(&self, _: &str) -> Result<Option<ContainerFacts>, RuntimeError> {
            unimplemented!()
        }
        fn logs(&self, _: &ContainerId, _: usize) -> Result<Vec<String>, RuntimeError> {
            unimplemented!()
        }
    }

    /// The runtime calls `rollback` made, as `verb id` lines.
    fn rolled_back(ledger: &AttemptLedger) -> Vec<String> {
        let runtime = Recording::default();
        rollback(ledger, &runtime).unwrap();
        runtime.0.into_inner()
    }

    fn id(s: &str) -> ContainerId {
        ContainerId(s.to_string())
    }

    #[test]
    fn rollback_removes_a_container_created_in_this_attempt() {
        let mut ledger = AttemptLedger::new();
        ledger.record_created(id("c1"));
        assert_eq!(rolled_back(&ledger), ["remove c1"]);
    }

    #[test]
    fn rollback_stops_a_container_whose_daemon_this_attempt_started() {
        let mut ledger = AttemptLedger::new();
        ledger.record_daemon_started(id("c2"));
        assert_eq!(rolled_back(&ledger), ["stop c2"]);
    }

    #[test]
    fn rollback_removing_a_created_container_does_not_also_stop_it() {
        let mut ledger = AttemptLedger::new();
        ledger.record_created(id("c3"));
        ledger.record_daemon_started(id("c3"));
        assert_eq!(rolled_back(&ledger), ["remove c3"]);
    }

    #[test]
    fn rollback_of_an_adopted_container_and_a_found_daemon_touches_nothing() {
        let ledger = AttemptLedger::new();
        assert!(ledger.is_empty());
        assert!(rolled_back(&ledger).is_empty());
    }

    #[test]
    fn cancel_is_idempotent_and_visible() {
        let token = CancelToken::new();
        assert!(!token.is_cancelled());
        token.cancel();
        token.cancel();
        assert!(token.is_cancelled());
        assert!(token.clone().is_cancelled(), "clones share the flag");
    }

    #[tokio::test]
    async fn cancel_wakes_every_waiter() {
        let token = CancelToken::new();
        let waiters: Vec<_> = (0..3)
            .map(|_| {
                let t = token.clone();
                tokio::spawn(async move { t.cancelled().await })
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(20)).await;
        token.cancel();
        for waiter in waiters {
            tokio::time::timeout(Duration::from_secs(2), waiter)
                .await
                .expect("woken")
                .unwrap();
        }
    }

    #[tokio::test]
    async fn a_waiter_after_the_cancel_returns_at_once() {
        let token = CancelToken::new();
        token.cancel();
        tokio::time::timeout(Duration::from_millis(100), token.cancelled())
            .await
            .expect("already cancelled");
    }
}
