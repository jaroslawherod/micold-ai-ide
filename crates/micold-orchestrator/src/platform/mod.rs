//! Platform: the technical kernel every other domain uses: protocol, storage, configuration, process.

pub mod approval_consent;
pub mod config;
pub mod feed;
pub mod fix_rule;
pub mod http_min;
pub mod import;
pub mod migrate;
pub mod ops;
pub mod runtime;
pub(crate) mod save;
pub mod shutdown;
pub(crate) mod state_lock;
pub mod store;
pub mod ws;
