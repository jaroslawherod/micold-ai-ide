//! A worker finished the hand-off of its task (`report_hand_off`, #3060 FR-029, #3159). Its report says
//! whether the task is complete: with changes still needed the task returns to IMPLEMENT, else it is Done
//! and the issue is read afterwards ([`crate::coordination::hand_offs`]), whatever the worker says of it.

use micold_core::coordination::board::{Handoff, IssueAnswer, Phase};
use micold_core::coordination::hand_off::{step, HandOffOutcome, HandOffState, Observation};
use micold_core::coordination::pr_monitor::PrState;
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use crate::coordination::board::{change, Projects};
use crate::coordination::hand_offs::{stops_later, MAX_REPORT_BYTES};
use crate::coordination::hand_offs_store::SqlHandOffsStore;
use crate::coordination::messages::Pointer;
use crate::coordination::queue::{internal, refusal, QueueEnv};

/// How often a report that meets the look at the worker is made again.
const MEETINGS: usize = 5;

/// The worker `unit` reports `handoff`, and in `body` what it checked. Refused when it was not asked for
/// a hand-off, when that is over, or when the report contradicts itself or what was read. One that says the
/// same again, as it did not get the answer, gets it. The answer and the pointers to deliver.
pub fn run(
    env: &QueueEnv<'_>,
    store: &SqlHandOffsStore,
    unit: &StoredUnit,
    handoff: Handoff,
    body: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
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
             in HANDOFF, and ends with your report or when its time is over",
        )
    };
    let id = unit.record.id.as_str();
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let of_it = board.tasks.iter().find(|t| t.unit.as_deref() == Some(id));
    let stored = of_it.ok_or_else(none)?;
    let task = stored.task.id.clone();
    let returns = !handoff.changes_needed.is_empty();
    let answer = |next: &str| json!({ "task": task.as_str(), "next": next });
    let ended = "end your turn: your unit is closed and your session ends";
    let returned =
        "make the changes you named, on a new branch from the base branch, and call report_pr";
    let next = if returns { returned } else { ended };
    let same = stored.handoff.as_ref().is_some_and(|g| g.report == handoff);
    // A report that sent the task back took its hand-off with it.
    if same && returns && !stored.place_in(Phase::Handoff) {
        return Ok((answer(next), vec![]));
    }
    let prs = board.facts.get(&task).map(|facts| facts.prs.as_slice());
    let unmerged = prs.unwrap_or_default().iter().any(|pr| {
        !stored.evidence.in_earlier_part(&pr.key())
            && pr.state != PrState::Merged
            && !stored.evidence.has_handed(pr)
    });
    for _ in 0..MEETINGS {
        let hand_off = store.get(&task).map_err(internal)?.ok_or_else(none)?;
        let outcome = if handoff.issue == IssueAnswer::Open || !handoff.remaining.is_empty() {
            HandOffOutcome::Left
        } else {
            HandOffOutcome::Finished
        };
        let over = step(
            hand_off.clone(),
            Observation::Reported(outcome, body),
            env.now,
        );
        if hand_off.state == HandOffState::Ended && same && hand_off.note.as_deref() == Some(body) {
            return Ok((answer(next), vec![]));
        }
        if over.state != HandOffState::Ended || over == hand_off {
            return Err(none());
        }
        if let Some(reason) = handoff.contradiction(unmerged) {
            return Err(refusal("handoff_contradicts", reason));
        }
        // One that was brought back for another try and answers the first one is parked yet, and nobody
        // looks at its hand-off after this.
        let now = units.iter().find(|u| u.record.id == unit.record.id);
        if let Some(unit) = now.filter(|_| !returns) {
            stops_later(env, unit)?;
        }
        // The report first: the board must know it when the hand-off stops being open.
        let (_, pointers, _) = change(env, &Projects::default(), None, |board| {
            board.hand_off(&task, handoff.clone());
        })?;
        if returns {
            store.remove(&task).map_err(internal)?;
            return Ok((answer(next), pointers));
        }
        if store.change(&task, &hand_off, &over).map_err(internal)? {
            return Ok((answer(next), pointers));
        }
    }
    Err(internal("the hand-off changed too often"))
}
