//! Micold session daemon — the user-space host that owns every PTY/VT session so they outlive the
//! UI (feature 010). Headless by design: no GUI, fully testable without a graphical environment
//! (Constitution Principle I, FR-039).
//!
//! Phase 2 laid the transport spine — endpoint location, the single-instance startup sequence, and
//! the connection accept loop with the strict handshake. Phase 3 (plan W3) adds the PTY/VT stack:
//! the daemon owns every session's `Term` and child process ([`supervisor`], [`terminal`]) so they
//! outlive the UI. The shadow-diff framer that streams the interpreted grid to clients lands next.

pub mod activity;
pub mod ai_key;
pub mod attention;
pub mod carrier;
pub mod catalog;
pub mod change_reads;
pub mod claude_state;
pub mod config_check;
pub mod config_load;
pub mod config_migrate;
pub mod config_watch;
pub mod credential_config;
pub mod data_lock;
/// The kind e2e suites' test daemon: `e2e-link idle | register | list` (#1981).
pub mod e2e_link;
pub mod edge;
/// Tailing a provider's own append-only event log for busy/idle evidence (feature 026, T064).
pub mod enroll;
pub mod env_allowlist_edit;
pub mod env_notice;
pub mod event_log;
pub mod facts_readings;
pub mod framer;
pub mod gh_shim;
pub mod git_credential;
pub mod git_identity;
pub mod github_reads;
pub mod held_trackers;
/// Capturing, seeding and saving a session terminal's history (feature 041).
pub mod history;
pub mod hooks;
/// Bounded HTTP/1.1 request handling shared by the loopback listeners (hooks, tool server).
pub mod http;
pub mod idle;
pub mod init;
pub mod input_driver;
pub mod jira_reads;
pub mod listener;
pub mod logging;
pub mod mcp;
pub mod mcp_relay;
pub mod memory;
pub mod migration_files;
pub mod ops;
pub mod orchestrator;
pub mod orchestrator_link;
pub mod output_log;
pub mod permission;
pub mod plan_usage;
pub mod platform;
pub mod progress;
pub mod project_clone;
pub mod relay;
pub mod remote;
pub mod repo_clone;
pub mod resume;
pub mod review;
pub mod runs;
pub mod runtime_status;
pub mod secrets;
pub mod server;
pub mod session_exec;
pub mod session_extras;
pub mod session_records;
pub mod settings;
pub mod setup;
pub mod singleton;
pub mod startup_edit;
pub mod startup_script;
pub mod state;
pub mod state_area;
pub mod stateless;
pub mod status_relay;
pub mod structured;
pub mod supervision;
pub mod supervisor;
pub mod task_tokens;
pub mod terminal;
pub mod unsaved_work;
pub mod work_orders;
pub mod workspace_root;
pub mod worktree_procs;

pub use server::run;
