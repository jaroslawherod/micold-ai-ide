//! The ordinary integration tests of this crate, linked into one binary (#1631).

#[allow(dead_code)]
#[path = "../../micold-core/tests/support/test_wiring.rs"]
mod test_wiring;

mod config_check;
mod every_test_file_is_wired;
mod kube_adapters;
mod pod_unreachable;
mod provisioned_store;
mod provisioning_minter;
