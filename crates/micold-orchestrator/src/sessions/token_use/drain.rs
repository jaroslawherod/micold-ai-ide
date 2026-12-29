//! Before a daemon's instance is deleted, what it still holds is asked for (contracts/link.md
//! *TokenUseDrain*, FR-003).

use std::future::Future;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use super::ingest::TokenUse;

/// How long a daemon has to hand everything over.
pub const DRAIN_LIMIT: Duration = Duration::from_secs(30);

impl TokenUse {
    /// Wait for `ask`, which gives how many requests the daemon of instance `daemon` could not
    /// hand over (`None`: away, or it cannot be asked), for [`DRAIN_LIMIT`]. Unless none is left,
    /// its sessions are incomplete. Once for an instance in one process: a second caller waits
    /// for the first.
    pub async fn drain<F>(&self, daemon: &str, ask: F)
    where
        F: Future<Output = Option<u32>> + Send,
    {
        let asked = Arc::clone(
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(daemon.to_owned())
                .or_default(),
        );
        asked
            .get_or_init(|| async {
                let left = tokio::time::timeout(DRAIN_LIMIT, ask).await;
                if left.ok().flatten() != Some(0) {
                    self.lost(daemon).await;
                }
            })
            .await;
    }

    /// Mark the sessions of `daemon` that are whole as far as is known.
    async fn lost(&self, daemon: &str) {
        let (db, id) = (Arc::clone(&self.db), daemon.to_owned());
        let marked = tokio::task::spawn_blocking(move || {
            db.run(async {
                sqlx::query(
                    "UPDATE token_use_sessions SET incomplete = 'lost', incomplete_at = last_at \
                     WHERE daemon_id = $1 AND incomplete IS NULL",
                )
                .bind(id)
                .execute(db.pool())
                .await
            })
        })
        .await;
        if !matches!(marked, Ok(Ok(_))) {
            tracing::warn!(daemon, "the lost token use of a daemon was not noted");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use sqlx::Row;

    use super::*;
    use crate::platform::store::StoreHandle;

    fn store() -> (tempfile::TempDir, Arc<StoreHandle>, TokenUse) {
        let dir = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(dir.path()).unwrap();
        db.block_on(async {
            sqlx::raw_sql(
                "INSERT INTO token_use_sessions (tenant_id, session_id, daemon_id, terminal, \
                 first_at, last_at, at_least) VALUES \
                 ('default','s1','d1',0,5,7,0), ('default','s2','d2',0,5,7,0)",
            )
            .execute(db.pool())
            .await
        })
        .unwrap()
        .unwrap();
        let writer = TokenUse::new(Arc::clone(&db));
        (dir, db, writer)
    }

    /// (session, incomplete, incomplete_at), by session.
    fn rows(db: &StoreHandle) -> Vec<(String, Option<String>, Option<i64>)> {
        let rows = db
            .block_on(async {
                sqlx::query(
                    "SELECT session_id, incomplete, incomplete_at FROM token_use_sessions \
                     ORDER BY session_id",
                )
                .fetch_all(db.pool())
                .await
            })
            .unwrap()
            .unwrap();
        rows.iter()
            .map(|r| (r.get(0), r.get(1), r.get(2)))
            .collect()
    }

    fn drained(ask: impl Future<Output = Option<u32>> + Send, lost: bool) {
        let (_dir, db, writer) = store();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        runtime.block_on(writer.drain("d1", ask));
        let incomplete = lost.then(|| "lost".to_owned());
        assert_eq!(
            rows(&db),
            vec![
                ("s1".to_owned(), incomplete, lost.then_some(7)),
                ("s2".to_owned(), None, None),
            ]
        );
    }

    #[test]
    fn a_daemon_that_hands_all_over_loses_nothing() {
        drained(async { Some(0) }, false);
    }

    #[test]
    fn a_daemon_with_requests_left_has_lost_them() {
        drained(async { Some(3) }, true);
    }

    /// Away, or older than the capability.
    #[test]
    fn a_daemon_that_cannot_be_asked_is_lost() {
        drained(async { None }, true);
    }

    #[test]
    fn a_daemon_that_hangs_is_lost_after_30_seconds() {
        drained(std::future::pending(), true);
    }

    #[test]
    fn an_instance_is_asked_once() {
        let (_dir, _db, writer) = store();
        let asked = AtomicUsize::new(0);
        let ask = || async {
            asked.fetch_add(1, Ordering::SeqCst);
            Some(0)
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            tokio::join!(writer.drain("d1", ask()), writer.drain("d1", ask()));
            writer.drain("d1", ask()).await;
            writer.drain("d2", ask()).await;
        });
        assert_eq!(asked.load(Ordering::SeqCst), 2);
    }
}
