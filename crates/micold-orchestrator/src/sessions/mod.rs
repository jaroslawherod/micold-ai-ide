//! Sessions: a run of an AI CLI, its terminal or structured stream, and what it needs from the user.

pub(crate) mod create_session;
pub(crate) mod end_session;
pub mod env_notices_store;
pub(crate) mod host;
pub(crate) mod lifecycle;
pub(crate) mod prompt_session;
pub(crate) mod rename_session;
pub(crate) mod restart_session;
pub(crate) mod stop_session;
pub mod terminal;
pub mod token_use;
pub mod transcript;
pub mod view;
