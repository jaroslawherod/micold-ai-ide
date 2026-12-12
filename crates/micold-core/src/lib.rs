//! Micold AI IDE — render-free shared core.
//!
//! This crate holds the pure, GUI-independent domain model shared by the client and the
//! daemon: application/session/worktree state, local-first persistence, project discovery,
//! the AI-CLI provider abstraction, and (feature 010) the client<->daemon wire protocol.
//!
//! It has **no dependency on iced or on any PTY/VT crate** — that boundary is enforced by
//! this crate's `Cargo.toml` (FR-040), so the entire core is unit-testable with
//! `cargo test -p micold-core` without building the GUI stack (Constitution Principle I).
//!
//! The iced rendering layer lives in `micold-client`; the PTY/VT session host lives in
//! `micold-daemon`.

pub mod agent_run;
pub mod attach;
pub mod attention;
pub mod cli_reason;
pub mod client_api;
pub mod clock;
pub mod connect;
pub mod context_header;
pub mod daemon_config;
pub mod daemon_resources;
pub mod daemons;
pub mod depth;
pub mod endpoint;
pub mod env_include;
pub mod first_turn;
pub mod format;
pub mod frame_probe;
pub mod fs_scan;
pub mod git;
pub mod github;
pub mod github_filter;
pub mod github_token_store;
pub mod github_tokens;
pub mod github_url;
pub mod history;
pub mod hook_activity;
pub mod hostname;
pub mod input;
pub mod install_location;
pub mod issue_details;
pub mod issue_link;
pub mod issue_types;
pub mod jira;
pub mod jira_filter;
pub mod jira_query;
pub mod jira_status;
pub mod kube;
pub mod link;
pub mod local_time;
pub mod location_state;
pub mod location_title;
pub mod logout_survival;
pub mod markdown;
pub mod markup;
pub mod mcp;
pub mod memory;
pub mod metadata;
pub mod migration;
pub mod naming;
pub mod navigation;
pub mod notify;
pub mod occupancy;
pub mod orchestrator;
pub mod origin;
pub mod os_theme;
pub mod overlay;
pub mod overview;
pub mod overview_expansion;
pub mod overview_text;
pub mod owner_only;
pub mod pane_layout;
pub mod path_insert;
pub mod paths;
pub mod permission_failure;
pub mod plan_usage;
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
pub mod quick_switch;
pub mod required;
pub mod resume;
pub mod retired_env;
pub mod review;
pub mod review_tabs;
pub mod runs;
pub mod sandbox;
pub mod scoped_credential;
pub mod script_path_check;
pub mod selector;
pub mod session;
pub mod session_env;
pub mod settings;
pub mod setup;
pub mod sidebar_groups;
pub mod sidebar_layout;
pub mod spawn;
pub mod ssh;
pub mod startup_result;
pub mod store;
pub mod structured;
pub mod task_progress;
pub mod terminal;
pub mod terminal_history;
pub mod terminal_log;
pub mod theme;
pub mod tokens;
pub mod tooltip;
pub mod typeahead;
pub mod unix_time;
pub mod upstream_credentials;
pub mod work_order;
pub mod workspace;
pub mod worktree;
pub mod worktree_branches;
pub mod worktree_guard;
pub mod worktree_parent;
