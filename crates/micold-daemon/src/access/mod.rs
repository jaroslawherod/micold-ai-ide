//! Access: users, sign-in, permissions, certificates, credentials and the audit trail.

pub mod ai_key;
pub mod credential_config;
/// Tailing a provider's own append-only event log for busy/idle evidence (feature 026, T064).
pub mod enroll;
pub mod gh_shim;
pub mod git_credential;
pub mod git_identity;
pub mod mcp_relay;
pub mod secrets;
pub mod task_credentials;
pub mod task_tokens;
