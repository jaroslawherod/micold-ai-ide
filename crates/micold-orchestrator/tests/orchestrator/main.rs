//! The orchestrator's integration suite (#1724): a fake daemon dials a real local socket in a
//! temporary directory, with a controllable clock. One binary, one module per user story.

// The real-daemon helpers of `structured_history.rs`, for the one module that drives a daemon state.
#[path = "../../../micold-daemon/tests/support/conn.rs"]
mod conn;
#[path = "../../../micold-daemon/tests/support/history.rs"]
mod history;
#[path = "../../../micold-daemon/tests/support/mcp.rs"]
mod mcp;
#[path = "../../../micold-daemon/tests/support/structured.rs"]
mod structured;

// The real linked daemon of the `orchestrator_route` suite, for the client API tests.
#[path = "../support/daemon_process.rs"]
mod daemon_process;
#[path = "../support/linked_daemon.rs"]
mod linked_daemon;
mod store_support;
mod support;
mod ws_support;

mod access_gate;
mod access_github;
mod access_placement;
mod access_start;
mod auto_fix;
mod board;
mod board_sessions;
mod claude_state_relay;
mod coordinator_area_backup;
mod coordinator_calls;
mod coordinator_pods;
mod coordinator_runtime_store;
mod default_models_store;
mod dispatch;
mod git_author_fact;
mod github_reads_local;
mod github_tokens;
mod github_tokens_authz;
mod heartbeat;
mod issues;
mod link;
mod link_and_list;
mod link_bandwidth;
mod merge_gate;
mod messages;
mod metrics;
mod netns;
mod no_outbound;
mod old_settings_file;
mod one_link_per_id;
mod pr_monitors;
mod project_registry;
mod project_repositories;
mod protocol_senders;
mod queue;
mod read_structured_events;
mod restart;
mod secrecy;
mod shutdown;
mod start_flow;
mod store_config;
mod store_import;
mod store_migrations;
mod store_scan;
mod store_slow;
mod store_sql_errors;
mod store_suite;
mod task_book_persist;
mod task_tokens_git;
mod token_use_store;
mod upkeep;
mod version_mismatch;
mod worker_news;
mod worker_pod_store;
mod worker_pods;
mod workspace_access;
mod workspace_peers;
mod workspace_socket;
mod ws_admin;
mod ws_admission;
mod ws_auth;
mod ws_board_contract;
mod ws_changes;
mod ws_clone_token;
mod ws_confirmations;
mod ws_coordinator_runtime;
mod ws_coordinators;
mod ws_coordinators_web;
mod ws_daemons;
mod ws_default_models;
mod ws_drive;
mod ws_env_notice;
mod ws_facts;
mod ws_github;
mod ws_github_api;
mod ws_idle;
mod ws_jira;
mod ws_lifecycle;
mod ws_listener;
mod ws_liveness;
mod ws_migration;
mod ws_origin;
mod ws_plan_usage;
mod ws_project_delete;
mod ws_project_prompt;
mod ws_project_settings;
mod ws_project_token_change;
mod ws_project_tracker;
mod ws_projects;
mod ws_prompt_prefill;
mod ws_protocol;
mod ws_rate_limit;
mod ws_read_session;
mod ws_registry_sync;
mod ws_resume;
mod ws_review;
mod ws_review_pr;
mod ws_session_control;
mod ws_session_token;
mod ws_settings;
mod ws_setup;
mod ws_signin;
mod ws_startup;
mod ws_stateless_restart;
mod ws_structured;
mod ws_terminal;
mod ws_token_use;
mod ws_turn_queue;
mod ws_units;
mod ws_upgrade_limit;
mod ws_upstreams;
mod ws_users;
mod ws_view;
mod ws_viewer;
mod ws_work_orders;
mod ws_worktree_token;
