//! A worker finished the hand-off of its task (`report_hand_off`, #3060 FR-029): its last turn is over. The
//! issue is read afterwards ([`crate::coordination::hand_offs`]), whatever the worker says of it.

use micold_core::coordination::hand_off::{step, HandOffOutcome, HandOffState, Observation};
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use crate::coordination::hand_offs::{stops_later, MAX_REPORT_BYTES};
use crate::coordination::hand_offs_store::SqlHandOffsStore;
use crate::coordination::queue::{internal, refusal, QueueEnv};

/// How often a report that meets the look at the worker is made again.
const MEETINGS: usize = 5;

/// The worker `unit` reports `outcome`, and in `body` what it checked. Refused when it was not asked for a
/// hand-off, or when that is over. One that says the same again, as it did not get the answer, gets it.
pub fn run(
    env: &QueueEnv<'_>,
    store: &SqlHandOffsStore,
    unit: &StoredUnit,
    outcome: &str,
    body: &str,
) -> Result<Value, CoordinatorCallError> {
    let outcome = HandOffOutcome::parse(outcome)
        .ok_or_else(|| refusal("invalid_argument", "outcome is `finished` or `left`"))?;
    let body = body.trim();
    if body.is_empty() {
        return Err(refusal(
            "invalid_argument",
            "body says how each acceptance line was checked, and what is left",
        ));
    }
    if body.len() > MAX_REPORT_BYTES {
        return Err(refusal(
            "too_large",
            "body is over 8 KiB: say it in fewer words",
        ));
    }
    let none = || {
        refusal(
            "no_hand_off",
            "no hand-off of your task runs: it begins when the runtime tells you so, once the task is \
             Done, and ends with your report or when its time is over",
        )
    };
    let id = unit.record.id.as_str();
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let of_it = board.tasks.iter().find(|t| t.unit.as_deref() == Some(id));
    let task = of_it.ok_or_else(none)?.task.id.as_str();
    for _ in 0..MEETINGS {
        let hand_off = store.get(task).map_err(internal)?.ok_or_else(none)?;
        let next = step(
            hand_off.clone(),
            Observation::Reported(outcome, body),
            env.now,
        );
        let same = hand_off.state == HandOffState::Ended
            && hand_off.outcome == Some(outcome)
            && hand_off.note.as_deref() == Some(body);
        let reported = next.state == HandOffState::Ended && next != hand_off;
        if !same && !reported {
            return Err(none());
        }
        // One that was brought back for another try and answers the first one is parked yet, and nobody looks
        // at its hand-off after this.
        let now = units.iter().find(|u| u.record.id == unit.record.id);
        if let Some(unit) = now.filter(|_| reported) {
            stops_later(env, unit)?;
        }
        if same || store.change(task, &hand_off, &next).map_err(internal)? {
            return Ok(json!({
                "task": task,
                "hand_off": HandOffState::Ended.as_str(),
                "next": "end your turn: your unit is closed and your session ends",
            }));
        }
    }
    Err(internal("the hand-off changed too often"))
}
