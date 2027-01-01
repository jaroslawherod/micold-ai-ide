//! Rows that are read again only when their tables changed (#3513). The periodic readers look at
//! the database many times a second, and mostly nothing changed. Triggers count the changes of
//! each table in `table_versions`; a read compares those counts with the ones its rows were read
//! at, and asks for the rows only when they differ. What a reader makes of the rows is its own
//! work at every read, so time and in-memory facts still move it.
//!
//! Every cached read runs in one transaction that sees one moment, so rows and counts agree.
//! A table without a count is read every time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _, Transaction};

use super::StoreHandle;

/// The rows of one query, shared with the cache.
pub(super) type Rows = Arc<Vec<AnyRow>>;

/// How many queries are kept at most.
const MOST_KEPT: usize = 512;

/// A query and its parameters.
type Query = (String, Vec<String>);

/// Its rows, with the counts of its tables when they were read.
type Kept = (Vec<i64>, Rows);

/// The rows last read, by query and parameters, with the counts of its tables then.
#[derive(Default)]
pub(super) struct RowCache {
    kept: Mutex<HashMap<Query, Kept>>,
    /// The rows of kept queries that the database gave, not the cache.
    #[cfg(test)]
    fetched: std::sync::atomic::AtomicUsize,
}

/// The tables `sql` reads: the words after each `FROM` and `JOIN`.
fn tables_of(sql: &str) -> Vec<&str> {
    let mut words = sql.split_whitespace();
    let mut tables = Vec::new();
    while let Some(word) = words.next() {
        if word.eq_ignore_ascii_case("from") || word.eq_ignore_ascii_case("join") {
            match words.next() {
                // A subquery names its tables after its own `FROM`.
                Some(next) if next.starts_with('(') => {}
                Some(next) => tables.push(next.trim_end_matches(')')),
                None => {}
            }
        }
    }
    tables
}

/// A connection to read through: with the counts of a snapshot, or (`fresh`) past the cache, as a
/// write transaction must.
pub(crate) struct Reading<'a> {
    cache: &'a RowCache,
    conn: &'a mut AnyConnection,
    versions: Option<HashMap<String, i64>>,
}

impl<'a> Reading<'a> {
    /// Every row is asked of the database.
    pub(crate) fn fresh(db: &'a StoreHandle, conn: &'a mut AnyConnection) -> Self {
        Self {
            cache: &db.rows,
            conn,
            versions: None,
        }
    }

    /// Reads through the cache. `conn` must be in a transaction of [`StoreHandle::begin_read`].
    pub(crate) async fn cached(
        db: &'a StoreHandle,
        conn: &'a mut AnyConnection,
    ) -> Result<Reading<'a>, sqlx::Error> {
        let versions = sqlx::query(
            "SELECT table_name, CAST(SUM(version) AS BIGINT) AS version \
             FROM table_versions GROUP BY table_name",
        )
        .fetch_all(&mut *conn)
        .await?
        .iter()
        .map(|row| Ok((row.try_get("table_name")?, row.try_get("version")?)))
        .collect::<Result<_, sqlx::Error>>()?;
        Ok(Self {
            cache: &db.rows,
            conn,
            versions: Some(versions),
        })
    }

    /// The connection, for what is not kept.
    pub(crate) fn conn(&mut self) -> &mut AnyConnection {
        self.conn
    }

    /// The rows of `sql` with `binds`.
    pub(crate) async fn rows(&mut self, sql: &str, binds: &[&str]) -> Result<Rows, sqlx::Error> {
        let seen: Option<Vec<i64>> = self.versions.as_ref().and_then(|versions| {
            let tables = tables_of(sql);
            tables.iter().map(|t| versions.get(*t).copied()).collect()
        });
        let key = || {
            let binds = binds.iter().map(|b| (*b).to_owned()).collect();
            (sql.to_owned(), binds)
        };
        if let Some(seen) = &seen {
            let cache = self
                .cache
                .kept
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some((at, rows)) = cache.get(&key()) {
                if at == seen {
                    return Ok(Arc::clone(rows));
                }
            }
        }
        let mut query = sqlx::query(sql);
        for bind in binds {
            query = query.bind((*bind).to_owned());
        }
        let rows = Arc::new(query.fetch_all(&mut *self.conn).await?);
        #[cfg(test)]
        self.cache
            .fetched
            .fetch_add(rows.len(), std::sync::atomic::Ordering::SeqCst);
        if let Some(seen) = seen {
            let mut cache = self
                .cache
                .kept
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // Keys with an id in them would pile up as tasks do.
            if cache.len() >= MOST_KEPT {
                cache.clear();
            }
            cache.insert(key(), (seen, Arc::clone(&rows)));
        }
        Ok(rows)
    }
}

impl StoreHandle {
    /// How many rows kept queries have asked of the database.
    #[cfg(test)]
    pub(crate) fn rows_fetched(&self) -> usize {
        self.rows.fetched.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// A read-only transaction that sees one moment of every table.
    pub(crate) async fn begin_read(&self) -> Result<Transaction<'static, sqlx::Any>, sqlx::Error> {
        let mut tx = self.pool().begin().await?;
        if self.is_postgres() {
            sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .execute(&mut *tx)
                .await?;
        }
        Ok(tx)
    }

    /// The rows of one query, read again only when its tables changed.
    pub(crate) async fn select_cached(
        &self,
        sql: &str,
        binds: &[&str],
    ) -> Result<Rows, sqlx::Error> {
        let mut tx = self.begin_read().await?;
        let rows = Reading::cached(self, &mut tx)
            .await?
            .rows(sql, binds)
            .await?;
        tx.commit().await?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_of_a_query_are_those_after_from_and_join() {
        let sql = "SELECT a FROM units u LEFT JOIN messages m ON 1 WHERE NOT EXISTS \
                   (SELECT 1 FROM task_flows WHERE 1) AND x IN (SELECT y FROM (SELECT 2 FROM t) z)";
        assert_eq!(tables_of(sql), ["units", "messages", "task_flows", "t"]);
    }
}
