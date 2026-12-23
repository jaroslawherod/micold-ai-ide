//! Micold AI IDE — render-free shared core.
//!
//! This crate holds the pure, GUI-independent domain model shared by the client and the
//! daemon: application/session/worktree state, local-first persistence, project discovery,
//! the AI-CLI provider abstraction, and (feature 010) the client<->daemon wire protocol.
//!
//! It has **no dependency on a GUI crate or on any PTY/VT crate** — that boundary is enforced by
//! this crate's `Cargo.toml` (FR-040), so the entire core is unit-testable with
//! `cargo test -p micold-core` without building the GUI stack (Constitution Principle I).
//!
//! The web client (`apps/client`) renders; the PTY/VT session host lives in
//! `micold-daemon`.

pub mod agent_run;
pub mod ai_cli_sign_in;
pub mod attach;
pub mod attention;
pub mod auto_compact;
pub mod backoff;
pub mod cancel;
pub mod claude_state;
pub mod cli_reason;
pub mod client_api;
pub mod clock;
pub mod connect;
pub mod coordinator_permissions;
pub mod daemon_config;
pub mod daemon_instance;
pub mod daemon_resources;
pub mod daemons;
pub mod depth;
pub mod edge;
pub mod endpoint;
pub mod env_include;
pub mod first_turn;
pub mod format;
pub mod fs_scan;
pub mod git;
pub mod github;
pub mod github_filter;
pub mod github_token_store;
pub mod github_tokens;
pub mod github_url;
pub mod hook_activity;
pub mod input;
pub mod issue_details;
pub mod issue_types;
pub mod jira;
pub mod jira_filter;
pub mod jira_query;
pub mod jira_status;
pub mod kube;
pub mod kube_settings;
pub mod link;
pub mod link_status;
pub mod local_time;
pub mod markup;
pub mod mcp;
pub mod memory;
pub mod migration;
pub mod naming;
pub mod occupancy;
pub mod orchestrator;
pub mod origin;
pub mod owner_only;
pub mod pane_layout;
pub mod path_insert;
pub mod paths;
pub mod plan_usage;
pub mod pod_env;
pub mod pr_list;
pub mod process;
pub mod project;
pub mod project_identity;
pub mod project_registry;
pub mod prompt_template;
pub mod protocol;
pub mod provider;
pub mod provision;
pub mod pull_request;
pub mod query_text;
pub mod resume;
pub mod retired_env;
pub mod review;
pub mod runs;
pub mod sandbox;
pub mod scoped_credential;
pub mod secret_mask;
pub mod session;
pub mod session_env;
pub mod settings;
pub mod setup;
pub mod socket_peers;
pub mod spawn;
pub mod ssh;
pub mod start_gate;
pub mod startup_result;
pub mod store;
pub mod structured;
pub mod terminal;
pub mod terminal_history;
pub mod terminal_log;
pub mod theme;
pub mod tokens;
pub mod unix_time;
pub mod upstream_credentials;
pub mod work_order;
pub mod workspace;
pub mod worktree;
pub mod worktree_guard;
pub mod worktree_parent;
