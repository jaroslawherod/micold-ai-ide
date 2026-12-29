//! One batch in one transaction (contracts/link.md *Storing*).

use std::sync::Arc;

use micold_core::sessions::token_use::UseBatch;

use crate::platform::store::StoreHandle;

/// Whose view a stored batch changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Touched {
    pub session: String,
    pub task: Option<String>,
    pub project: Option<String>,
    /// The session IS this coordinator's.
    pub coordinator: Option<String>,
    pub handed_by: Option<String>,
}

/// What became of a batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    Done(Touched),
    /// The daemon sends it again.
    NotYet,
}

/// The one writer of the token-use tables.
pub struct TokenUse;

impl TokenUse {
    pub fn new(_db: Arc<StoreHandle>) -> Self {
        Self
    }

    /// Store `batch` of `daemon`, which arrived at `received` (Unix ms). **Blocking.**
    pub fn store(&self, _tenant: &str, _daemon: &str, _batch: &UseBatch, _received: i64) -> Stored {
        todo!("T041")
    }
}
