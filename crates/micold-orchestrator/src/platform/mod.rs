//! Platform: the technical kernel every other domain uses: protocol, storage, configuration, process.

pub mod config;
pub mod feed;
pub mod http_min;
pub mod import;
pub mod migrate;
pub mod ops;
pub mod runtime;
pub(crate) mod save;
pub mod shutdown;
pub(crate) mod state_lock;
pub mod store;
#[cfg(test)]
pub(crate) mod test_world;
pub mod ws;
