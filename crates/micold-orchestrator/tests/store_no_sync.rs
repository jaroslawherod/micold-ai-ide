//! #3417: a temporary store must not wait for the disk. Opening one syncs several times inside or
//! beside the pool's `acquire_timeout`, and on a busy disk one sync alone can outlast it ("pool
//! timed out while waiting for an open connection"). This binary replaces `fsync` and `fdatasync`,
//! for the bundled SQLite too, and counts the calls: a test build asks for none.
//!
//! A target of its own: the replacement holds for the whole process.
#![cfg(target_os = "linux")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use micold_orchestrator::platform::store::StoreHandle;

static SYNCS: AtomicUsize = AtomicUsize::new(0);

#[no_mangle]
extern "C" fn fsync(_fd: libc::c_int) -> libc::c_int {
    SYNCS.fetch_add(1, Ordering::SeqCst);
    0
}

#[no_mangle]
extern "C" fn fdatasync(_fd: libc::c_int) -> libc::c_int {
    SYNCS.fetch_add(1, Ordering::SeqCst);
    0
}

#[test]
fn a_temporary_store_asks_for_no_disk_sync() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::File::create(tmp.path().join("probe"))
        .unwrap()
        .sync_all()
        .unwrap();
    assert_eq!(SYNCS.swap(0, Ordering::SeqCst), 1, "the count works");

    // A fresh database: the switch to WAL and every migration; then the close, which checkpoints.
    let store = StoreHandle::open_sqlite(tmp.path()).unwrap();
    store
        .block_on(async {
            sqlx::query("DELETE FROM bootstrap WHERE 1 = 0")
                .execute(store.pool())
                .await
        })
        .unwrap()
        .unwrap();
    drop(store);

    assert_eq!(SYNCS.load(Ordering::SeqCst), 0);
}

/// A drop that returns with a connection still open leaves the database in its WAL and removes the
/// sidecar files later, under a test that is copying them. sqlx's close misses a connection that
/// comes back to the pool while it waits for it.
#[test]
fn a_dropped_temporary_store_has_closed_every_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let store = StoreHandle::open_sqlite(tmp.path()).unwrap();
    let pool = store.pool().clone();
    store
        .block_on(async {
            let conn = pool.acquire().await.unwrap();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                drop(conn);
            });
        })
        .unwrap();
    drop(store);

    assert_eq!(pool.size(), 0);
}
