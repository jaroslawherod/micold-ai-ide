//! Platform: the technical kernel every other domain uses: protocol, storage, configuration, process.

pub mod area_files;
pub mod backend;
pub mod cancel;
pub mod client_api;
pub mod clock;
pub mod daemon_config;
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
pub mod setting_wire;
pub mod settings;
pub(crate) mod text_enum;
pub mod theme;
pub mod token_use;
pub mod tokens;
pub mod unix_time;
