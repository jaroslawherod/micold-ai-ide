//! Sessions: a run of an AI CLI, its terminal or structured stream, and what it needs from the user.

pub mod env_notices_store;
pub(crate) mod lifecycle;
pub mod terminal;
pub mod transcript;
pub mod view;
