//! What the orchestrator does by itself for the daemons (#3074): it makes the user's daemon when
//! none exists, tries a failed start again, and forgets a daemon nobody saw for 30 days.
//!
//! One step per look: an observation in, effects out. No clock and no I/O; the memory is when the
//! loop started and, per daemon, the growing pause between two tries.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use super::backoff::Backoff;
use super::provisioning::StateKind;

/// A daemon not seen for this long is stale, seconds (FR-016).
pub const STALE_SECS: u64 = 30 * 24 * 3600;
/// Nothing is stale for this long after the start, so that daemons can link first (FR-018), seconds.
pub const SETTLE_SECS: u64 = 3600;
/// No start is tried again for this long after the start (FR-012), seconds.
pub const FIRST_TRY_SECS: u64 = 60;
/// The pause after the first failed try, and the longest one.
pub const RETRY_FIRST: Duration = Duration::from_secs(15);
/// See [`RETRY_FIRST`].
pub const RETRY_AT_MOST: Duration = Duration::from_secs(15 * 60);

/// The causes of a failed start or stop after which a person's stop holds (FR-009).
pub const CAUSE_CANCELLED: &str = "cancelled";
/// See [`CAUSE_CANCELLED`].
pub const CAUSE_STOP_FAILED: &str = "stop_failed";
/// The cause of a daemon whose volume is another one than it enrolled on.
pub const CAUSE_VOLUME_REPLACED: &str = "volume_replaced";

/// A daemon as the registry lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its id.
    pub id: String,
    /// When it was last seen, unix seconds; 0 when nobody recorded it.
    pub last_seen: u64,
    /// Whether it is linked now.
    pub linked: bool,
    /// Whether an operator runs it: the orchestrator did not make it.
    pub self_run: bool,
    /// Whether its access was revoked.
    pub revoked: bool,
    /// Whether its runtime is one this release still has.
    pub supported: bool,
}

/// A daemon the orchestrator made for a user, whoever added it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRow {
    /// Its id.
    pub id: String,
    /// Its state.
    pub state: StateKind,
    /// The cause of its last failure, when it is [`StateKind::Failed`].
    pub cause: Option<String>,
    /// How many starts it had.
    pub attempt: u64,
    /// Whether the orchestrator added it by itself.
    pub by_orchestrator: bool,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds.
    pub updated_at: u64,
    /// Whether its access was revoked.
    pub revoked: bool,
    /// Whether its volume holds no identity.
    pub emptied: bool,
}

/// What one look saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// Unix seconds.
    pub now: u64,
    /// Whether the orchestrator can make daemons here.
    pub offered: bool,
    /// Every listed daemon, edges left out.
    pub listed: Vec<Listed>,
    /// Every daemon made for a user.
    pub rows: Vec<UserRow>,
    /// The daemons of coordinators that exist and of their workers; `None` when that is not known,
    /// and then none is forgotten.
    pub owned: Option<BTreeSet<String>>,
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Make a user's daemon and start it.
    Make,
    /// Start this user's daemon.
    Start {
        /// Its id.
        id: String,
    },
    /// Take this daemon off the list.
    Forget {
        /// Its id.
        id: String,
    },
}

impl UserRow {
    /// It can never link again under its id.
    fn lost(&self) -> bool {
        let volume_gone =
            self.state == StateKind::Failed && self.cause.as_deref() == Some(CAUSE_VOLUME_REPLACED);
        self.revoked || self.emptied || volume_gone
    }

    /// The orchestrator starts it: its start failed, or it made it and a restart came before the
    /// start. Not one that a person stopped, also when that failed.
    fn to_be_started(&self) -> bool {
        match self.state {
            StateKind::Failed => !matches!(
                self.cause.as_deref(),
                Some(CAUSE_CANCELLED | CAUSE_STOP_FAILED)
            ),
            StateKind::Stopped => self.by_orchestrator && self.attempt == 0,
            _ => false,
        }
    }

    /// It runs, or is on its way to.
    fn up(&self) -> bool {
        matches!(
            self.state,
            StateKind::Running
                | StateKind::VersionMismatch
                | StateKind::Starting
                | StateKind::Stopping
        )
    }
}

impl Seen {
    /// The user's daemons that can never link again.
    pub fn lost(&self) -> BTreeSet<String> {
        let lost = self.rows.iter().filter(|row| row.lost());
        lost.map(|row| row.id.clone()).collect()
    }
}

/// The pauses of one daemon's tries.
#[derive(Debug)]
struct Tries {
    backoff: Backoff,
    pause: Duration,
    /// A start was asked since the pause was taken: the next failure takes a longer one.
    asked: bool,
}

/// The memory of the loop.
#[derive(Debug)]
pub struct Upkeep {
    started: u64,
    tries: BTreeMap<String, Tries>,
}

impl Upkeep {
    /// A loop that starts at `now`, unix seconds.
    pub fn new(now: u64) -> Self {
        Self {
            started: now,
            tries: BTreeMap::new(),
        }
    }

    /// Whether `daemon` is stale at `now`: only then is it worth asking who owns it. One without a
    /// last-seen time is not: the start gives it one (FR-017).
    pub fn is_stale(&self, daemon: &Listed, now: u64) -> bool {
        !daemon.linked
            && daemon.last_seen != 0
            && now >= daemon.last_seen.saturating_add(STALE_SECS)
            && now >= self.started.saturating_add(SETTLE_SECS)
    }

    /// What to do after `seen`, in order: at most one daemon is made or started.
    pub fn step(&mut self, seen: &Seen) -> Vec<Effect> {
        self.settle(seen);
        let mut effects = Vec::new();
        if seen.offered {
            effects.extend(if self.one_exists(seen) {
                self.start(seen)
            } else {
                Some(Effect::Make)
            });
        }
        if let Some(owned) = &seen.owned {
            let stale = seen
                .listed
                .iter()
                .filter(|daemon| self.is_stale(daemon, seen.now) && !owned.contains(&daemon.id));
            effects.extend(stale.map(|daemon| Effect::Forget {
                id: daemon.id.clone(),
            }));
        }
        effects
    }

    /// The count of tries ends when the daemon runs, and when its row goes.
    fn settle(&mut self, seen: &Seen) {
        self.tries.retain(|id, _| {
            let row = seen.rows.iter().find(|row| row.id == *id);
            row.is_some_and(|row| row.state != StateKind::Running) && !linked(seen, id)
        });
    }

    /// Whether a user's daemon exists (FR-008).
    fn one_exists(&self, seen: &Seen) -> bool {
        seen.rows.iter().any(|row| !row.lost())
            || seen.listed.iter().any(|daemon| {
                daemon.self_run
                    && !daemon.revoked
                    && daemon.supported
                    && !self.is_stale(daemon, seen.now)
            })
    }

    /// The start that is due (FR-012): none while a user's daemon is up, and only the one daemon
    /// that was last seen most recently, or was created last.
    fn start(&mut self, seen: &Seen) -> Option<Effect> {
        let users = |id: &str| seen.rows.iter().any(|row| row.id == id);
        let up = seen.rows.iter().any(|row| !row.lost() && row.up())
            || seen
                .listed
                .iter()
                .any(|daemon| daemon.linked && (daemon.self_run || users(&daemon.id)));
        if up {
            return None;
        }
        let last_seen = |id: &str| {
            let daemon = seen.listed.iter().find(|daemon| daemon.id == id);
            daemon.map_or(0, |daemon| daemon.last_seen)
        };
        let row = seen
            .rows
            .iter()
            .filter(|row| !row.lost() && row.to_be_started())
            .max_by_key(|row| (last_seen(&row.id), row.created_at))?;
        if row.state == StateKind::Failed && !self.pause_is_over(row, seen.now) {
            return None;
        }
        Some(Effect::Start { id: row.id.clone() })
    }

    /// Whether `row`, whose last start failed, may be tried again at `now`.
    fn pause_is_over(&mut self, row: &UserRow, now: u64) -> bool {
        let tries = self.tries.entry(row.id.clone()).or_insert_with(|| {
            let mut backoff = Backoff::within(RETRY_FIRST, RETRY_AT_MOST);
            let pause = backoff.next_delay();
            Tries {
                backoff,
                pause,
                asked: false,
            }
        });
        if tries.asked {
            tries.pause = tries.backoff.next_delay();
            tries.asked = false;
        }
        let over = now >= self.started.saturating_add(FIRST_TRY_SECS)
            && now >= row.updated_at.saturating_add(tries.pause.as_secs());
        tries.asked = over;
        over
    }
}

fn linked(seen: &Seen, id: &str) -> bool {
    seen.listed
        .iter()
        .any(|daemon| daemon.id == id && daemon.linked)
}
