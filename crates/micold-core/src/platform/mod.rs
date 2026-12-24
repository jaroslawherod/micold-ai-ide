//! Platform: the technical kernel every other domain uses: protocol, storage, configuration, process.

pub mod backend;
pub mod cancel;
pub mod client_api;
pub mod clock;
pub mod daemon_config;
pub mod format;
pub mod limits;
pub mod local_time;
pub mod mcp;
pub mod memory;
pub mod metrics;
pub mod owner_only;
pub mod paths;
pub mod process;
pub mod protocol;
pub mod ratelimit;
pub mod retired_env;
pub mod settings;
pub mod theme;
pub mod tokens;
pub mod unix_time;
