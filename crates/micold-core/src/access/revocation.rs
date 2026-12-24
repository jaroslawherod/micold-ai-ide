//! Revocation as the link sees it (#1729 FR-013..FR-015, contracts/link-renew.md): the lookup a
//! link makes before it welcomes a daemon, and the signal that closes a revoked daemon's link.
//!
//! The trait's path and signature are agreed with #1730 (research R7): its TLS link calls
//! [`RevocationSource::is_revoked`] after the announcement and before `Welcome`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use tokio::sync::broadcast;

use super::auth::{CertSerial, RevokedCert};
use crate::platform::protocol::routing::WireDaemonId;

/// Answers whether a daemon, or one certificate of it, is revoked.
pub trait RevocationSource: Send + Sync {
    /// Whether `daemon` is revoked, or the certificate with `serial` (lower-case hex, no leading
    /// zeros) is. A lookup that fails answers `true`: a link is refused rather than let through.
    fn is_revoked(&self, daemon: &WireDaemonId, serial: &str) -> bool;
}

/// The source of a link with no enrollment behind it: nothing is ever revoked.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRevocations;

impl RevocationSource for NoRevocations {
    fn is_revoked(&self, _daemon: &WireDaemonId, _serial: &str) -> bool {
        false
    }
}

/// A daemon was revoked, with the certificates that were revoked with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revoked {
    /// The daemon.
    pub daemon_id: WireDaemonId,
    /// The certificates revoked in that step; empty when the daemon was revoked before.
    pub serials: Vec<CertSerial>,
}

/// How many revocations may wait for a slow subscriber before it misses some.
const CHANNEL: usize = 256;

/// The disconnect signal: a revoke on this replica is published at once, and one made on another
/// replica of the same store is published by [`RevocationWatch::poll`], which the orchestrator runs
/// every 2 seconds (FR-014, SC-003).
#[derive(Debug)]
pub struct RevocationWatch {
    tx: broadcast::Sender<Revoked>,
    cursor: Mutex<Cursor>,
}

#[derive(Debug, Default)]
struct Cursor {
    /// `None` until the first poll, which only records where the store is.
    since: Option<u64>,
    /// The serials already published (a store's revocations are few, and permanent).
    seen: BTreeSet<CertSerial>,
}

impl Default for RevocationWatch {
    fn default() -> Self {
        Self {
            tx: broadcast::channel(CHANNEL).0,
            cursor: Mutex::default(),
        }
    }
}

impl RevocationWatch {
    /// Every revocation from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Revoked> {
        self.tx.subscribe()
    }

    /// Publish a revocation made here.
    pub fn publish(&self, revoked: Revoked) {
        self.mark_seen(&revoked.serials);
        // No subscriber is not an error: no link is open.
        let _ = self.tx.send(revoked);
    }

    /// Publish what `revoked_since` returned that was not published before. The first call only
    /// records the newest revocation time, so a restarted replica does not replay old ones.
    pub fn poll(&self, revoked: &[RevokedCert]) {
        let fresh = {
            let mut cursor = self.lock();
            let first = cursor.since.is_none();
            let mut fresh: BTreeMap<WireDaemonId, Vec<CertSerial>> = BTreeMap::new();
            for row in revoked {
                let since = cursor.since.unwrap_or(0);
                if row.revoked_at > since {
                    cursor.since = Some(row.revoked_at);
                }
                if cursor.seen.insert(row.serial.clone()) && !first {
                    if let Some(daemon) = &row.daemon_id {
                        fresh
                            .entry(daemon.clone())
                            .or_default()
                            .push(row.serial.clone());
                    }
                }
            }
            if cursor.since.is_none() {
                cursor.since = Some(0);
            }
            fresh
        };
        for (daemon_id, serials) in fresh {
            let _ = self.tx.send(Revoked { daemon_id, serials });
        }
    }

    /// Where the next `revoked_since` call starts.
    pub fn since(&self) -> u64 {
        self.lock().since.unwrap_or(0)
    }

    fn mark_seen(&self, serials: &[CertSerial]) {
        let mut cursor = self.lock();
        cursor.seen.extend(serials.iter().cloned());
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Cursor> {
        self.cursor
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(serial: &str, daemon: &str, at: u64) -> RevokedCert {
        RevokedCert {
            serial: CertSerial::new(serial).unwrap(),
            daemon_id: Some(WireDaemonId::new(daemon).unwrap()),
            revoked_at: at,
        }
    }

    #[test]
    fn no_revocations_revokes_nothing() {
        assert!(!NoRevocations.is_revoked(&WireDaemonId::new("d1").unwrap(), "0a"));
    }

    #[test]
    fn the_first_poll_primes_and_later_polls_publish_each_serial_once() {
        let watch = RevocationWatch::default();
        let mut rx = watch.subscribe();
        watch.poll(&[row("0a", "old", 10)]);
        assert!(rx.try_recv().is_err(), "an old revocation is not replayed");
        assert_eq!(watch.since(), 10);
        watch.poll(&[
            row("0a", "old", 10),
            row("0b", "d1", 12),
            row("0c", "d1", 12),
        ]);
        let got = rx.try_recv().unwrap();
        assert_eq!(got.daemon_id.as_str(), "d1");
        assert_eq!(got.serials.len(), 2);
        watch.poll(&[row("0b", "d1", 12), row("0c", "d1", 12)]);
        assert!(rx.try_recv().is_err(), "a serial is published once");
    }

    #[test]
    fn a_local_publish_is_not_published_again_by_the_poll() {
        let watch = RevocationWatch::default();
        watch.poll(&[]);
        let mut rx = watch.subscribe();
        watch.publish(Revoked {
            daemon_id: WireDaemonId::new("d1").unwrap(),
            serials: vec![CertSerial::new("0a").unwrap()],
        });
        assert!(rx.try_recv().is_ok());
        watch.poll(&[row("0a", "d1", 5)]);
        assert!(rx.try_recv().is_err());
    }
}
