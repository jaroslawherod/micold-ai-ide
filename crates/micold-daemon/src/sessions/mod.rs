//! Sessions: a run of an AI CLI, its terminal or structured stream, and what it needs from the user.

pub mod activity;
pub mod additions;
pub mod attention;
pub mod claude_state;
pub mod env_notice;
pub mod event_log;
pub mod framer;
/// Capturing, seeding and saving a session terminal's history (feature 041).
pub mod history;
pub mod hook_guard;
pub mod hooks;
pub mod input_driver;
pub mod input_queues;
pub mod live;
pub mod output_log;
pub mod permission;
pub mod plan_usage;
pub mod resume;
pub mod resume_hold;
pub mod session_exec;
pub mod session_extras;
pub mod session_records;
pub mod startup_script;
pub mod status_relay;
pub mod stream_activity;
pub mod structured;
pub mod supervision;
pub mod supervisor;
pub mod terminal;
pub mod token_use;
pub mod worktree_procs;
