//! The daemon's `mcp` integration tests, linked as one test binary (#1175): one module per former test file.
#[path = "../support/conn.rs"]
mod conn;
#[path = "../../../micold-core/tests/support/log_capture.rs"]
mod log_capture;
#[path = "../support/mcp.rs"]
mod mcp_support;

mod env_include_cache_coherence;
mod env_include_failure_report;
mod env_include_restart_refresh;
mod label_mapping;
mod mcp_adopt_worktree;
mod mcp_binding_file_mode;
mod mcp_command;
mod mcp_confirmations;
mod mcp_create_worktree;
mod mcp_create_worktree_setup;
mod mcp_depth_limit;
mod mcp_endpoint;
mod mcp_issue_writes;
mod mcp_lifecycle_tools;
mod mcp_read_tools;
mod mcp_role_rules;
mod mcp_start_capacity;
mod mcp_start_gate;
mod mcp_stored_role;
mod mcp_worktree_parent;
mod mcp_worktree_parent_neighbourhood;
mod mcp_worktree_parent_visibility;
mod ops_extraction;
mod review_edit;
mod setup_run;
mod worktree_discovery;
mod worktree_guard_sessions;
mod worktree_guard_setting;
