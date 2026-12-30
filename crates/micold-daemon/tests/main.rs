//! The integration tests of `micold-daemon`, linked as one executable (#1631).
//!
//! Each top-level `tests/*.rs` used to be its own test target, so a workspace test run linked hundreds of
//! executables. They are modules of this one now. The tests that change process-global state
//! (`std::env::set_var`, the working directory), time a budget, or need a container runtime stay separate
//! targets, listed in `Cargo.toml`. `every_test_file_is_wired` fails for a file that is neither.

#[cfg(unix)]
#[allow(clippy::duplicate_mod)]
#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/mcp.rs"]
mod mcp;
#[path = "support/review.rs"]
mod review_support;
#[cfg(unix)]
#[path = "support/structured.rs"]
mod structured_support;
#[allow(dead_code)]
#[path = "../../micold-core/tests/support/test_wiring.rs"]
mod test_wiring;

mod additions;
mod agy_controls;
mod agy_structured;
mod clone_restart;
mod config_load;
mod config_migrate;
mod config_projects;
mod config_reload;
mod every_test_file_is_wired;
mod fake_agy;
mod image_binaries;
mod log_redaction;
mod mcp_relay;
mod pasted_cleanup;
mod project_registered_before_create;
mod relay;
mod state_area;
mod structured_backend;
mod token_use;
mod unsaved_work;
mod upstream_holdings;
mod worker_startup_script;
