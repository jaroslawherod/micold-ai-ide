//! The Agent Client Protocol (ACP) wire, agent-neutral (#2740): JSON-RPC 2.0, one message per line
//! over stdio, Micold being the client.
//!
//! Render-free and process-free, like the rest of `structured`: this module only encodes the
//! client's requests and decodes the agent's lines. Which agent is spawned, with what arguments,
//! environment and home, is the provider's; request id correlation and the session lifecycle are
//! the daemon's backend. Any ACP agent can reuse it.
//!
//! **Unverified until T001**: the shapes follow the ACP spec and
//! `specs/2740-antigravity-cli/contracts/agy-acp.md`, not a recording of a real agent.

mod decode;
mod encode;
mod login;
mod permission;
mod synth;

pub use decode::{
    advertised_controls, agent_capabilities, parse_incoming, parse_permission_request,
    parse_update, session_id_of, stop_outcome, AdvertisedControls, AgentCapabilities, Incoming,
    PermissionOption, PermissionRequest, RpcError, StopOutcome, ToolStatus, Update,
};
pub use encode::{
    encode_cancel, encode_error_reply, encode_initialize, encode_load_session, encode_new_session,
    encode_permission_cancelled, encode_permission_selected, encode_prompt,
    encode_set_config_option, encode_set_mode, encode_set_model,
};
pub use login::login_link;
pub use permission::{permission_call, permission_reply, PermissionVerdict};
pub use synth::{assistant_line, delta_line, result_line, tool_result_line, tool_use_line};

/// `-32002`: the agent does not know the session (`session/load` of a forgotten id).
pub const SESSION_NOT_FOUND: i64 = -32002;
/// `-32000`: the agent needs a sign-in.
pub const AUTH_REQUIRED: i64 = -32000;
