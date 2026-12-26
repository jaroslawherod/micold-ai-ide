//! Sessions: a run of an AI CLI, its terminal or structured stream, and what it needs from the user.

pub mod agent_run;
pub mod ai_cli_sign_in;
pub mod attention;
pub mod auto_compact;
pub mod claude_state;
pub mod cli_reason;
pub mod first_turn;
pub mod hook_activity;
pub mod input;
pub mod link;
pub mod markup;
pub mod occupancy;
pub mod origin;
pub mod path_insert;
pub mod plan_usage;
pub mod prompt_template;
pub mod provider;
pub mod resume;
pub mod secret_mask;
pub mod session;
pub mod session_env;
pub mod start_gate;
pub mod structured;
pub mod terminal;
pub mod terminal_history;
pub mod terminal_log;
