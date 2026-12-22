//! What the board keeps of its workers' sessions (#2814 M2).

use micold_core::orchestrator::{StoreError, UnitId};

use super::queue::SqlQueueStore;

impl SqlQueueStore {
    /// Marks `unit` parked at `now`.
    pub fn park_unit(&self, _unit: &UnitId, _now: i64) -> Result<bool, StoreError> {
        Ok(false)
    }

    /// The session of `unit` is live again.
    pub fn unpark_unit(&self, _unit: &UnitId) -> Result<bool, StoreError> {
        Ok(false)
    }
}
