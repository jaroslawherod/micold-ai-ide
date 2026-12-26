//! Fleet: the daemons, where they run, and the links that join them to the orchestrator.

pub mod announce;
pub mod backoff;
pub mod connect;
pub mod daemon_instance;
pub mod daemon_resources;
pub mod daemons;
pub mod dial;
pub mod edge;
pub mod endpoint;
pub mod facts;
pub mod image_ref;
pub mod kube_credential;
pub mod kube_settings;
pub mod link_status;
pub mod list_merge;
pub mod liveness;
pub mod migration;
pub mod pod_env;
pub mod provisioning;
pub mod record;
pub mod registry;
pub mod resume;
pub mod route;
pub mod spawn;
pub mod startup_result;
pub mod store;
