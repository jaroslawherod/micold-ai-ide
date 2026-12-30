//! Platform: the technical kernel every other domain uses: protocol, storage, configuration, process.

/// The rootless package prefix of a session (#2597).
pub mod apt_prefix;
pub mod catalog;
pub mod cli;
pub mod config_check;
pub mod config_load;
pub mod config_migrate;
pub mod config_watch;
pub mod data_lock;
pub mod held_fix_rule;
/// Bounded HTTP/1.1 request handling shared by the loopback listeners (hooks, tool server).
pub mod http;
pub mod idle;
pub mod init;
pub mod logging;
pub mod mcp;
pub mod memory;
pub mod os;
pub mod progress;
pub mod ranked_lock;
mod runtime;
/// The executable scripts the daemon writes for its sessions.
pub mod script_file;
pub mod server;
pub mod settings;
pub mod singleton;
pub mod startup_edit;
pub mod startup_script;
pub mod state;
pub mod task_flows;
pub mod token_use;
pub mod write_order;
