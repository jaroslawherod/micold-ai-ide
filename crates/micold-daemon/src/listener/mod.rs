//! The daemon listener (#2689, research D4): watches `DaemonInstance` resources and makes each
//! coordinator's pod, volume and Secrets from its `DaemonTemplate`, repairs drift and releases
//! everything on delete. Decisions are `micold_core::daemon_instance::reconcile::plan`; this module
//! only reads the cluster and executes the actions.

pub mod executor;
pub mod lease;
pub mod store;
pub mod token_client;
