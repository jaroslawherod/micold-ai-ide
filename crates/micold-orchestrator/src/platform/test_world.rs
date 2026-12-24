//! What the in-crate tests of the orchestrator share: a token service over a fresh store.

use std::sync::Arc;
use std::time::Instant;

use crate::platform::runtime::Clock;
use crate::platform::store::StoreHandle;
use crate::trackers::tokens::TokenService;

/// A clock that stands at Unix second 1000.
pub(crate) struct Fixed;

impl Clock for Fixed {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn wall_secs(&self) -> u64 {
        1_000
    }
}

/// A token service over a new SQLite store in `dir`.
pub(crate) fn service(dir: &std::path::Path) -> TokenService {
    let db = StoreHandle::open_sqlite(dir).unwrap();
    TokenService::open(db, dir, Arc::new(Fixed)).unwrap()
}
