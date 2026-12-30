//! One batch in one transaction (contracts/link.md *Storing*).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use micold_core::sessions::token_use::day::DayUse;
use micold_core::sessions::token_use::part::{coordinator_part, task_part, Move};
use micold_core::sessions::token_use::split::split;
use micold_core::sessions::token_use::{
    Incomplete, Kinds, Opener, Owner, Part, PartKind, Source, Thing, UseBatch, UseRecord,
};
use sqlx::AnyConnection;

use super::store::{self, Seen, SessionRow};
use crate::coordination::token_facts::{self, SessionOwner};
use crate::platform::store::StoreHandle;

/// A smaller difference of the two clocks is the time the batch took.
const CLOCK_SLACK_MS: i64 = 2_000;
/// How long a worker's session waits for its unit to be linked to it.
const UNLINKED_WAIT_MS: i64 = 60_000;
const DAY_MS: i64 = 86_400_000;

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

/// What one change of the feed is about: a session, its project and its coordinator.
type Of = (String, Option<String>, Option<String>);

/// The one writer of the token-use tables.
pub struct TokenUse {
    pub(super) db: Arc<StoreHandle>,
    /// Held for a whole batch: one writes at a time. The sessions that wait for their unit, by
    /// tenant and session, with the arrival of their first batch.
    writer: Mutex<HashMap<(String, String), i64>>,
    /// The instances that were asked for their rest, each by one call.
    pub(super) asked: Mutex<HashMap<String, Arc<tokio::sync::OnceCell<()>>>>,
    /// What was stored since the feed looked last, one for a session or a mark's subject.
    changes: Mutex<BTreeMap<Of, Touched>>,
    stored: tokio::sync::Notify,
}

impl TokenUse {
    pub fn new(db: Arc<StoreHandle>) -> Self {
        Self {
            db,
            writer: Mutex::default(),
            asked: Mutex::default(),
            changes: Mutex::default(),
            stored: tokio::sync::Notify::new(),
        }
    }

    /// Keeps `touched` for the feed and wakes it.
    pub(crate) fn tell(&self, touched: Touched) {
        let mut changes = self.changes.lock().unwrap_or_else(PoisonError::into_inner);
        // A mark has no session: it is told by its project or coordinator.
        let of = (
            touched.session.clone(),
            touched.project.clone(),
            touched.coordinator.clone(),
        );
        changes.insert(of, touched);
        self.stored.notify_one();
    }

    /// Resolves once something was told.
    pub(crate) async fn changed(&self) {
        self.stored.notified().await;
    }

    /// What was told since the last call.
    pub(crate) fn take_changes(&self) -> Vec<Touched> {
        let mut changes = self.changes.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *changes).into_values().collect()
    }

    /// Store `batch` of `daemon`, which arrived at `received` (Unix ms). **Blocking.**
    pub fn store(&self, tenant: &str, daemon: &str, batch: &UseBatch, received: i64) -> Stored {
        let mut waiting = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (tenant.to_owned(), batch.session.clone());
        let first = *waiting.get(&key).unwrap_or(&received);
        let may_wait = received - first < UNLINKED_WAIT_MS;
        let postgres = self.db.is_postgres();
        let written = self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let write = Write {
                postgres,
                tenant,
                daemon,
                batch,
                received,
            };
            let touched = write.run(&mut tx, may_wait).await?;
            if touched.is_some() {
                tx.commit().await?;
            }
            Ok(touched)
        });
        match written {
            Ok(Some(touched)) => {
                waiting.remove(&key);
                Stored::Done(touched)
            }
            Ok(None) => {
                waiting.insert(key, first);
                Stored::NotYet
            }
            Err(error) => {
                tracing::warn!(daemon, session = %batch.session, %error, "token use was not stored");
                Stored::NotYet
            }
        }
    }
}

struct Write<'a> {
    postgres: bool,
    tenant: &'a str,
    daemon: &'a str,
    batch: &'a UseBatch,
    received: i64,
}

impl Write<'_> {
    /// `None`: the session's unit is not linked to it yet, and it may still wait.
    async fn run(
        &self,
        conn: &mut AnyConnection,
        may_wait: bool,
    ) -> Result<Option<Touched>, sqlx::Error> {
        let Self {
            tenant,
            batch,
            received,
            ..
        } = *self;
        let session = batch.session.as_str();
        let owner = match store::session_row(conn, tenant, session).await? {
            Some(row) => row,
            None => match self.owner(conn, may_wait).await? {
                Some(owner) => owner,
                None => return Ok(None),
            },
        };
        let offset = received - batch.sent_at;
        let offset = if offset.abs() < CLOCK_SLACK_MS {
            0
        } else {
            offset
        };

        let moves = match &owner.task {
            Some(task) => token_facts::task_moves(conn, tenant, task).await?,
            None => Vec::new(),
        };
        let mut days: BTreeMap<i64, DayUse> = BTreeMap::new();
        for record in &batch.requests {
            if !store::new_request(conn, tenant, &record.id, session).await? {
                continue;
            }
            let mut record = record.clone();
            record.at += offset;
            record.turn_at += offset;
            make_sources_sum(&mut record);
            let part = self.part(conn, &owner, &moves, &record).await?;
            let on = record.at.div_euclid(DAY_MS);
            let day = self.day(conn, &mut days, on).await?;
            day.add_record(part, &record);
            if record.starts_turn {
                day.add_turn(part);
            }
            day.limit();
            for saving in &record.savings {
                let mut saving = saving.clone();
                saving.began_at += offset;
                let on = saving.began_at.div_euclid(DAY_MS);
                let day = self.day(conn, &mut days, on).await?;
                day.add_saving(&saving);
                day.limit();
            }
        }
        for (kind, entry) in &batch.entries {
            let of = store::request_session(conn, tenant, &entry.request_id).await?;
            if of.is_some_and(|of| of != session) {
                continue;
            }
            let mut entry = entry.clone();
            entry.began_at += offset;
            let on = entry.began_at.div_euclid(DAY_MS);
            let day = self.day(conn, &mut days, on).await?;
            day.add_entry(*kind, &entry);
            day.limit();
        }
        for (on, body) in &days {
            store::put_day(conn, tenant, session, *on, body).await?;
        }

        let times = || batch.requests.iter().map(|r| r.at + offset);
        let seen = Seen {
            daemon: self.daemon,
            terminal: batch.terminal,
            first_at: times().min().unwrap_or(received),
            last_at: times().max().unwrap_or(received),
            timed: !batch.requests.is_empty(),
            at_least: batch.at_least,
            incomplete: batch.incomplete.map(|reason| match reason {
                Incomplete::Unreadable => "unreadable",
                Incomplete::OtherCli => "other_cli",
            }),
        };
        store::put_session(conn, tenant, session, &owner, seen).await?;
        Ok(Some(Touched {
            session: session.to_owned(),
            task: owner.task,
            project: owner.project,
            coordinator: owner.coordinator,
            handed_by: owner.handed_by,
        }))
    }

    /// Whose a session is that has no row yet.
    async fn owner(
        &self,
        conn: &mut AnyConnection,
        may_wait: bool,
    ) -> Result<Option<SessionRow>, sqlx::Error> {
        let by_batch = SessionRow {
            project: self.batch.project.clone(),
            ..SessionRow::default()
        };
        let session = &self.batch.session;
        let found = token_facts::session_owner(conn, self.tenant, self.daemon, session).await?;
        Ok(match found {
            SessionOwner::Unit {
                unit,
                task,
                project,
                handed_by,
            } => Some(SessionRow {
                project: Some(project),
                handed_by: Some(handed_by),
                task,
                unit: Some(unit),
                coordinator: None,
            }),
            SessionOwner::Coordinator { coordinator } => Some(SessionRow {
                coordinator: Some(coordinator),
                ..SessionRow::default()
            }),
            SessionOwner::Unlinked if may_wait => None,
            SessionOwner::Unlinked | SessionOwner::Other => Some(by_batch),
        })
    }

    /// The part of the record's turn.
    async fn part(
        &self,
        conn: &mut AnyConnection,
        owner: &SessionRow,
        moves: &[Move],
        record: &UseRecord,
    ) -> Result<Part, sqlx::Error> {
        if owner.task.is_some() {
            return Ok(task_part(moves, record.turn_at));
        }
        let Some(coordinator) = &owner.coordinator else {
            return Ok(Part::None);
        };
        let messages = if record.opener == Opener::Pointer {
            token_facts::waiting_messages(conn, self.tenant, coordinator, record.turn_at).await?
        } else {
            Vec::new()
        };
        Ok(coordinator_part(record.opener, &messages, record.turn_at))
    }

    async fn day<'a>(
        &self,
        conn: &mut AnyConnection,
        days: &'a mut BTreeMap<i64, DayUse>,
        on: i64,
    ) -> Result<&'a mut DayUse, sqlx::Error> {
        use std::collections::btree_map::Entry;
        Ok(match days.entry(on) {
            Entry::Occupied(day) => day.into_mut(),
            Entry::Vacant(free) => {
                let session = &self.batch.session;
                let day = store::day(conn, self.postgres, self.tenant, session, on).await?;
                free.insert(day)
            }
        })
    }
}

/// The fields of `Kinds`, to treat each alike.
const FIELDS: [fn(&mut Kinds) -> &mut u64; 5] = [
    |k| &mut k.input,
    |k| &mut k.write_5m,
    |k| &mut k.write_1h,
    |k| &mut k.read,
    |k| &mut k.output,
];

/// The total holds: what the sources miss is *not explained*, what they have over is taken from
/// them in proportion.
fn make_sources_sum(record: &mut UseRecord) {
    let mut total = record.kinds;
    let mut missing = Kinds::default();
    let mut wrong = false;
    for field in FIELDS {
        let want = *field(&mut total);
        let weights: Vec<u64> = record.sources.iter_mut().map(|(_, k)| *field(k)).collect();
        let have: u64 = weights.iter().sum();
        if have == want {
            continue;
        }
        wrong = true;
        if have < want {
            *field(&mut missing) = want - have;
        } else {
            for ((_, k), share) in record.sources.iter_mut().zip(split(want, &weights)) {
                *field(k) = share;
            }
        }
    }
    if !wrong {
        return;
    }
    tracing::warn!(request = %record.id, "a request's sources did not sum to its figures");
    if missing.total() == 0 {
        return;
    }
    let owner = Owner::new(Source::ClaudeCode, PartKind::NotExplained, Thing::Other, "");
    match record.sources.iter_mut().find(|(o, _)| *o == owner) {
        Some((_, sum)) => {
            for field in FIELDS {
                *field(sum) += *field(&mut missing);
            }
        }
        None => record.sources.push((owner, missing)),
    }
}
