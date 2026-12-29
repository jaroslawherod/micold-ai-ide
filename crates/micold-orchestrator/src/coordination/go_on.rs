//! Sees to it that a worker whose task got its place in IMPLEMENT after a wait goes on (#2903, FR-009
//! to FR-012). The line that tells it of the `phase_open` event can be given up on, kept back by an
//! earlier one or typed into a session that rests on. A look at the unread events closes all three:
//! one without a line gets one, and one whose worker rests gets one more. It parks the lines in the
//! outbox and types nothing itself.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use micold_core::coordination::message::StatePatch;
use micold_core::platform::client_api::messages::Snapshot;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::board_store::GoOn;
use super::coordinator_wakes::{rests, REMIND_SECS};
use super::messages::unread_pointer;
use super::queue::{internal, QueueEnv};

/// What the looks remember of one event.
#[derive(Debug, Clone, Copy, Default)]
struct Row {
    /// The last look saw it without a line: the step that stores an event makes its line just after.
    without_line: bool,
    /// Since when its line is typed and its worker rests.
    quiet_since: Option<i64>,
    /// It got its one more line.
    reminded: bool,
}

/// What the looks at the unread go-on events remember, by message id. In memory: the boot of a new
/// process parks every outstanding line, which FR-010 allows.
#[derive(Debug, Default)]
pub struct GoOns(Mutex<BTreeMap<String, Row>>);

/// `event` has a line: typed, parked or due.
fn mark(env: &QueueEnv<'_>, event: &GoOn) -> Result<(), CoordinatorCallError> {
    let patch = StatePatch {
        pointer_pending: Some(true),
        ..StatePatch::default()
    };
    env.messages
        .patch(&event.message, &patch)
        .map_err(internal)?;
    Ok(())
}

/// The words that resume the parked worker in `session` were sent: they are the line of its go-on
/// event.
pub(super) fn resumed(env: &QueueEnv<'_>, session: &str) -> Result<(), CoordinatorCallError> {
    let events = env.queue.unread_go_ons(true).map_err(internal)?;
    for event in events.iter().filter(|e| e.session == session) {
        mark(env, event)?;
    }
    Ok(())
}

/// Looks at every unread go-on event and parks the lines that are due. `snapshot` lists the sessions;
/// it is asked only when there is such an event. Rows that cannot be read leave it to the next look.
/// **Blocking.**
pub fn look(env: &QueueEnv<'_>, go_ons: &GoOns, snapshot: &dyn Fn() -> Snapshot) {
    if let Err(error) = try_look(env, go_ons, snapshot) {
        tracing::warn!(code = %error.code, "go-on events not looked at: {}", error.message);
    }
}

fn try_look(
    env: &QueueEnv<'_>,
    go_ons: &GoOns,
    snapshot: &dyn Fn() -> Snapshot,
) -> Result<(), CoordinatorCallError> {
    // Copied before the query: a note made meanwhile is about an event it may not list yet.
    let at_once = env.outbox.moved_at_once();
    let mut events = env.queue.unread_go_ons(false).map_err(internal)?;
    let listed: BTreeSet<(String, i64)> = events.iter().map(|e| (e.task.clone(), e.seq)).collect();
    env.outbox.forget_at_once(at_once.difference(&listed));
    events.retain(|e| !at_once.contains(&(e.task.clone(), e.seq)));

    let mut rows = go_ons.0.lock().unwrap_or_else(PoisonError::into_inner);
    rows.retain(|id, _| events.iter().any(|e| e.message == *id));
    if events.is_empty() {
        return Ok(());
    }
    let sessions = snapshot().sessions;
    for event in &events {
        let row = rows.entry(event.message.clone()).or_default();
        let parked = env.outbox.holds(&event.coordinator, &event.session);
        if parked {
            // The outbox tries that line each second, whichever message it was made for.
            (row.without_line, row.quiet_since) = (false, None);
            if !event.line_made {
                mark(env, event)?;
            }
            continue;
        }
        if !event.line_made {
            row.quiet_since = None;
            if std::mem::replace(&mut row.without_line, true) {
                park(env, event)?;
                row.without_line = false;
            }
            continue;
        }
        row.without_line = false;
        let seen = sessions.iter().find(|s| s.id == event.session);
        row.quiet_since = seen
            .is_some_and(rests)
            .then(|| row.quiet_since.unwrap_or(env.now));
        let long = |since: i64| env.now.saturating_sub(since) >= REMIND_SECS;
        if !row.reminded && row.quiet_since.is_some_and(long) {
            park(env, event)?;
            row.reminded = true;
        }
    }
    Ok(())
}

/// Parks a line for `event`. An event that was read meanwhile needs none.
fn park(env: &QueueEnv<'_>, event: &GoOn) -> Result<(), CoordinatorCallError> {
    let line = unread_pointer(&env.message_env(), &event.coordinator, &event.session)?;
    mark(env, event)?;
    env.outbox.park(env.now, line);
    Ok(())
}
