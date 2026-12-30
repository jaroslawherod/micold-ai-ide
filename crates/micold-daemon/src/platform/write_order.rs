//! The order in which several threads write what was decided one after the other.

use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// The writes that were decided and are not done yet, by a key that grows in the order they were
/// decided in: they are written in that order, also from several threads (#3218 R5).
pub struct WriteOrder<K: Ord>(Arc<Pending<K>>);

struct Pending<K: Ord> {
    keys: Mutex<BTreeSet<K>>,
    changed: Condvar,
}

impl<K: Ord> Pending<K> {
    /// The keys, poison or not: the set stays sound across a panic.
    fn keys(&self) -> MutexGuard<'_, BTreeSet<K>> {
        self.keys.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<K: Ord> Default for WriteOrder<K> {
    fn default() -> Self {
        Self(Arc::new(Pending {
            keys: Mutex::default(),
            changed: Condvar::new(),
        }))
    }
}

impl<K: Ord + Copy> WriteOrder<K> {
    /// Take the place of `key`'s write. Call it in the lock section that decided the write.
    pub fn place(&self, key: K) -> WritePlace<K> {
        self.0.keys().insert(key);
        WritePlace {
            pending: Arc::clone(&self.0),
            key,
        }
    }

    /// Whether the write of `key`, or one before it, is still to be done.
    pub fn up_to(&self, key: K) -> bool {
        self.0.keys().first().is_some_and(|first| *first <= key)
    }

    /// Wait until every write before `key`'s was done or given up.
    pub fn wait_before(&self, key: K) {
        let mut keys = self.0.keys();
        while keys.first().is_some_and(|first| *first < key) {
            keys = self.0.changed.wait(keys).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The place of one decided write in a [`WriteOrder`]: given up when dropped, written or not.
pub struct WritePlace<K: Ord> {
    pending: Arc<Pending<K>>,
    key: K,
}

impl<K: Ord> Drop for WritePlace<K> {
    fn drop(&mut self) {
        self.pending.keys().remove(&self.key);
        self.pending.changed.notify_all();
    }
}
