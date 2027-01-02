//! Rows that are read again only when their tables changed (#3513). The periodic readers look at
//! the database many times a second, and mostly nothing changed. Triggers count the changes of
//! each table in `table_versions`; a read compares those counts with the ones its rows were read
//! at, and asks for the rows only when they differ. What a reader makes of the rows is its own
//! work at every read, so time and in-memory facts still move it.
//!
//! Every cached read runs in one transaction that sees one moment, so rows and counts agree.
//! A table without a count is read every time.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _, Transaction};

use super::StoreHandle;

/// The rows of one query, shared with the cache.
pub(super) type Rows = Arc<Vec<Arc<AnyRow>>>;

/// How many queries are kept at most.
const MOST_KEPT: usize = 512;

/// A query and its parameters.
type Query = (String, Vec<String>);

/// Its rows, with the counts of its tables when they were read.
type Kept = (Vec<i64>, Rows);

/// The rows of a [`Keyed`] query by their keys.
struct Held {
    /// The counts of its tables when it was last brought up to date.
    at: Vec<i64>,
    /// The last journal entry it has seen.
    seen: i64,
    by_key: HashMap<String, Vec<Arc<AnyRow>>>,
    rows: Rows,
}

/// Past this many changed keys the whole query is cheaper than naming them.
const MOST_NAMED: usize = 200;

/// A query whose rows can be read again key by key: after a change only the rows of the changed
/// keys are asked of the database, not those of every finished task beside them. The first
/// parameter is the tenant, and every table it reads is in the journal `row_changes`.
pub(crate) struct Keyed<'a> {
    /// The query up to and with its `WHERE` clause.
    pub select: &'a str,
    /// The column the journal names, as the query writes it.
    pub key: &'a str,
    /// The same column in the rows.
    pub column: &'a str,
    /// What follows the `WHERE` clause: a `GROUP BY`, or nothing.
    pub group: &'a str,
    /// The columns of the rows they are ordered by.
    pub order: &'a [&'a str],
}

/// The rows last read, by query and parameters, with the counts of its tables then.
#[derive(Default)]
pub(super) struct RowCache {
    kept: Mutex<HashMap<Query, Kept>>,
    keyed: Mutex<HashMap<Query, Held>>,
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

/// Rows in the order of the columns `order`, each a number or a text. A column the rows lack is an
/// error: they would come in an order nobody asked for.
fn sort(rows: &mut [Arc<AnyRow>], order: &[&str]) -> Result<(), sqlx::Error> {
    if let Some(first) = rows.first() {
        for column in order {
            first.try_column(*column)?;
        }
    }
    let value = |row: &AnyRow, column: &str| match row.try_get::<Option<i64>, _>(column) {
        Ok(number) => (number, None),
        Err(_) => (
            None,
            row.try_get::<Option<String>, _>(column).ok().flatten(),
        ),
    };
    rows.sort_by_cached_key(|row| order.iter().map(|c| value(row, c)).collect::<Vec<_>>());
    Ok(())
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

    fn count(&self, _rows: usize) {
        #[cfg(test)]
        self.cache
            .fetched
            .fetch_add(_rows, std::sync::atomic::Ordering::SeqCst);
    }

    /// The rows of `query` with `binds`, the first of which is the tenant.
    pub(crate) async fn keyed(
        &mut self,
        query: &Keyed<'_>,
        binds: &[&str],
    ) -> Result<Rows, sqlx::Error> {
        let Keyed {
            select,
            key,
            column,
            group,
            order,
        } = *query;
        let whole = format!("{select} {group}");
        let tables = tables_of(&whole);
        let at: Option<Vec<i64>> = self
            .versions
            .as_ref()
            .and_then(|v| tables.iter().map(|t| v.get(*t).copied()).collect());
        let Some(at) = at else {
            let mut rows = self.fetch(&whole, binds).await?;
            sort(&mut rows, order)?;
            return Ok(Arc::new(rows));
        };
        let name = (
            whole.clone(),
            binds.iter().map(|b| (*b).to_owned()).collect::<Vec<_>>(),
        );
        // Taken out while it is brought up to date; a second reader meanwhile reads it whole.
        let held = self
            .cache
            .keyed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&name);
        let tenant = binds.first().copied().unwrap_or_default();
        let named: Vec<String> = tables.iter().map(|t| format!("'{t}'")).collect();
        let named = named.join(", ");
        // A reader of an older moment than the kept rows cannot undo what they took.
        let newer = |held: &Held| held.at.iter().zip(&at).any(|(had, now)| had > now);
        let (mut held, stale) = match held {
            Some(held) if !newer(&held) => (Some(held), false),
            held => (held, true),
        };
        if stale {
            let older = held.take();
            let (rows, fresh) = self
                .whole(&whole, column, order, binds, &named, &at)
                .await?;
            let keep = older.filter(|o| newer(o)).unwrap_or(fresh);
            self.hold(name, keep);
            return Ok(rows);
        }
        let mut held = held.expect("not stale");
        if held.at != at {
            let sql = format!(
                "SELECT changed_id, version FROM row_changes WHERE tenant_id = $1 \
                 AND table_name IN ({named}) AND version > CAST($2 AS BIGINT)"
            );
            let mut changed = BTreeSet::new();
            let mut seen = held.seen;
            for row in self.fetch(&sql, &[tenant, &held.seen.to_string()]).await? {
                changed.insert(row.try_get::<String, _>("changed_id")?);
                seen = seen.max(row.try_get("version")?);
            }
            if changed.len() > MOST_NAMED {
                let (rows, fresh) = self
                    .whole(&whole, column, order, binds, &named, &at)
                    .await?;
                self.hold(name, fresh);
                return Ok(rows);
            }
            if !changed.is_empty() {
                let places: Vec<String> = (1..=changed.len())
                    .map(|n| format!("${}", binds.len() + n))
                    .collect();
                let sql = format!("{select} AND {key} IN ({}) {group}", places.join(", "));
                let mut all = binds.to_vec();
                all.extend(changed.iter().map(String::as_str));
                let rows = self.fetch(&sql, &all).await?;
                for gone in &changed {
                    held.by_key.remove(gone);
                }
                for row in rows {
                    let of = row.try_get::<String, _>(column)?;
                    held.by_key.entry(of).or_default().push(row);
                }
                let mut rows: Vec<_> = held.by_key.values().flatten().cloned().collect();
                sort(&mut rows, order)?;
                held.rows = Arc::new(rows);
            }
            held.at = at;
            held.seen = seen;
        }
        let rows = Arc::clone(&held.rows);
        self.hold(name, held);
        Ok(rows)
    }

    async fn fetch(&mut self, sql: &str, binds: &[&str]) -> Result<Vec<Arc<AnyRow>>, sqlx::Error> {
        let mut query = sqlx::query(sql);
        for bind in binds {
            query = query.bind((*bind).to_owned());
        }
        let rows = query.fetch_all(&mut *self.conn).await?;
        self.count(rows.len());
        Ok(rows.into_iter().map(Arc::new).collect())
    }

    /// Every row of a keyed query, and what to keep of it.
    async fn whole(
        &mut self,
        sql: &str,
        column: &str,
        order: &[&str],
        binds: &[&str],
        named: &str,
        at: &[i64],
    ) -> Result<(Rows, Held), sqlx::Error> {
        let last = format!(
            "SELECT CAST(COALESCE(MAX(version), 0) AS BIGINT) FROM row_changes \
             WHERE tenant_id = $1 AND table_name IN ({named})"
        );
        let seen: i64 = sqlx::query_scalar(&last)
            .bind(binds.first().map(|b| (*b).to_owned()).unwrap_or_default())
            .fetch_one(&mut *self.conn)
            .await?;
        let mut rows = self.fetch(sql, binds).await?;
        sort(&mut rows, order)?;
        let mut by_key: HashMap<String, Vec<Arc<AnyRow>>> = HashMap::new();
        for row in &rows {
            let of = row.try_get::<String, _>(column)?;
            by_key.entry(of).or_default().push(Arc::clone(row));
        }
        let rows = Arc::new(rows);
        let held = Held {
            at: at.to_vec(),
            seen,
            by_key,
            rows: Arc::clone(&rows),
        };
        Ok((rows, held))
    }

    fn hold(&self, name: Query, held: Held) {
        let mut all = self
            .cache
            .keyed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if all.len() >= MOST_KEPT {
            all.clear();
        }
        all.insert(name, held);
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
        let rows = query.fetch_all(&mut *self.conn).await?;
        self.count(rows.len());
        let rows: Rows = Arc::new(rows.into_iter().map(Arc::new).collect());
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
    /// [`Reading::keyed`] in a transaction of its own.
    pub(crate) async fn select_keyed(
        &self,
        query: &Keyed<'_>,
        binds: &[&str],
    ) -> Result<Rows, sqlx::Error> {
        let mut tx = self.begin_read().await?;
        let rows = Reading::cached(self, &mut tx)
            .await?
            .keyed(query, binds)
            .await?;
        tx.commit().await?;
        Ok(rows)
    }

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
