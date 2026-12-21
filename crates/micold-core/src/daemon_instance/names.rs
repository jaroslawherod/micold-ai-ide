//! Names and labels of a daemon instance and the objects the listener makes for it.

use std::collections::BTreeMap;

use crate::orchestrator::provisioning::pod;

/// The label naming the instance an object belongs to.
pub const INSTANCE_LABEL: &str = "micold.dev/instance";
/// The label naming the daemon an object belongs to (the pod backend's label).
pub const DAEMON_LABEL: &str = pod::DAEMON_LABEL;
/// The finalizer the listener holds on an instance until its objects are gone.
pub const FINALIZER: &str = "micold.dev/daemon-instance";

/// The instance's name for `daemon_id`: the pod's name, so a restarted orchestrator re-finds it.
pub fn instance_name(daemon_id: &str) -> String {
    pod::names(daemon_id).pod
}

/// The labels of every object the listener makes for `instance` of `daemon_id`.
pub fn labels(daemon_id: &str, instance: &str) -> BTreeMap<String, String> {
    let mut labels = pod::labels(daemon_id);
    labels.insert(INSTANCE_LABEL.to_owned(), instance.to_owned());
    labels
}

/// The label selector of the objects of `instance`.
pub fn selector(instance: &str) -> String {
    format!("{INSTANCE_LABEL}={instance}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_instance_is_named_like_the_pod() {
        assert_eq!(instance_name("D1"), "micold-d1");
        assert_eq!(instance_name("a b"), pod::names("a b").pod);
    }

    #[test]
    fn labels_carry_the_daemon_and_the_instance() {
        let labels = labels("d1", "micold-d1");
        assert_eq!(labels[INSTANCE_LABEL], "micold-d1");
        assert_eq!(labels[DAEMON_LABEL], pod::labels("d1")[DAEMON_LABEL]);
        assert_eq!(labels[pod::MANAGED_BY_LABEL], pod::MANAGED_BY_VALUE);
        assert_eq!(selector("micold-d1"), "micold.dev/instance=micold-d1");
    }
}
