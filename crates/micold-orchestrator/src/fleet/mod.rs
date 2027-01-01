//! Fleet: the daemons, where they run, and the links that join them to the orchestrator.

pub(crate) mod ask;
pub mod client;
pub mod daemon_migrations_store;
pub mod directory;
/// The kind e2e suites' test daemon: `e2e-link idle | register | list` (#1981).
pub mod e2e_link;
pub mod edge_controller;
pub mod edge_proxy;
pub mod edge_registry;
pub mod facts;
pub mod hub;
pub mod link;
pub mod link_listener;
pub mod link_start;
pub mod list;
pub mod listener;
pub mod listener_api;
pub mod migrate_daemon;
pub mod peer;
pub mod provisioned_store;
pub mod provisioning;
pub mod query;
pub mod registry_store;
pub(crate) mod source;
#[cfg(test)]
pub(crate) mod test_log;
pub mod upkeep;
pub mod watch;
