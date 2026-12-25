//! What a cancelled or failed provisioning attempt takes back (feature 806).

use micold_core::fleet::provision::attempt::{rollback, AttemptLedger};
use micold_core::fleet::sandbox::image::ImageChoice;
use micold_core::fleet::sandbox::parse::{ContainerFacts, ImageFacts};
use micold_core::fleet::sandbox::runtime::{
    ContainerId, ContainerRuntime, Progress, RuntimeCapabilities, RuntimeError, RuntimeVersion,
};
use micold_core::fleet::sandbox::SandboxSpec;
use std::cell::RefCell;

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
