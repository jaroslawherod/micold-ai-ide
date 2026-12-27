//! What the in-crate tests of the orchestrator share: the services over a fresh store.

use std::sync::Arc;
use std::time::Instant;

use crate::platform::runtime::{Clock, Services};
use crate::platform::store::StoreHandle;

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

/// The services over a new SQLite store in `dir`.
pub(crate) fn services(dir: &std::path::Path) -> Services {
    let db = StoreHandle::open_sqlite(dir).unwrap();
    Services::open(db, dir, Arc::new(Fixed)).unwrap()
}
