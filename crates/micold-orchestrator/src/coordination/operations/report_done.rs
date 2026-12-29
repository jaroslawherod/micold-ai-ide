//! A worker reports that it is done (`report_done`): the report, then the pull requests it names
//! (FR-070). After a merge it carries the three answers of the handoff (#3159).

use micold_core::coordination::board::{latest, Handoff, Phase};
use micold_core::coordination::message::{
    MessageKind, MessageStore, NewMessage, Outcome, PrRef, StoredMessage,
};
use micold_core::coordination::pr_monitor::PrState;
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::board::{change, check_report, Projects};
use crate::coordination::holds::worker_may_act;
use crate::coordination::messages::{refusal, store, Pointer};
use crate::coordination::pr_watch::internal;
use crate::coordination::queue::QueueEnv;

/// What is reported.
pub struct Report<'a> {
    pub request_id: String,
    pub outcome: Outcome,
    pub body: &'a str,
    pub prs: Vec<PrRef>,
    pub handoff: Option<Handoff>,
}

/// Store `report` of the worker `unit`, whose session is `session`: the message, and the pointers of
/// its reader and of what the board tells of the handoff. One that names pull requests is refused in
/// PLAN (#2814 FR-007); one that owes the handoff answers, or contradicts what was read, is refused
/// (#3159 FR-005, FR-006).
pub fn run(
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    session: &str,
    report: Report<'_>,
) -> Result<(StoredMessage, Vec<Pointer>), CoordinatorCallError> {
    worker_may_act(env.queue, unit.record.id.as_str())?;
    if !report.prs.is_empty() {
        check_report(env, unit.record.id.as_str())?;
    }
    let handoff = check_handoff(env, unit, &report)?;
    let body = match &handoff {
        Some((_, handoff)) => format!("{}\n\n{}", report.body, handoff.text()),
        None => report.body.to_owned(),
    };
    let done = NewMessage {
        coordinator: unit.record.coordinator.as_str().to_owned(),
        kind: MessageKind::Done,
        from_session: session.to_owned(),
        to_session: None,
        unit: Some(unit.record.id.as_str().to_owned()),
        request_id: report.request_id,
        reply_to: None,
        subject: format!("done: {}", report.outcome.as_str()),
        body,
        options: vec![],
        outcome: Some(report.outcome),
        prs: report.prs,
        event_type: None,
    };
    let (stored, pointer) = store(&env.message_env(), done)?;
    // FR-039: success says that nothing follows.
    if report.outcome == Outcome::Succeeded {
        let unit = unit.record.id.as_str();
        env.queue.said_follows(unit, None).map_err(internal)?;
    }
    let mut pointers: Vec<Pointer> = pointer.into_iter().collect();
    if let Some((task, handoff)) = handoff {
        let (_, told, _) = change(env, &Projects::default(), None, |board| {
            board.hand_off(&task, handoff);
        })?;
        pointers.extend(told);
    }
    Ok((stored, pointers))
}

/// The task and the handoff answers to keep with it; none for a report that owes none.
fn check_handoff(
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    report: &Report<'_>,
) -> Result<Option<(String, Handoff)>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let mine = board
        .tasks
        .iter()
        .find(|t| t.is_open() && t.unit.as_deref() == Some(unit.record.id.as_str()));
    let Some(task) = mine else {
        return Ok(None);
    };
    let prs = board.facts.get(&task.task.id).map(|f| f.prs.as_slice());
    // Those of an earlier part are over (#3155).
    let prs: Vec<_> = latest(prs.unwrap_or_default())
        .into_iter()
        .filter(|pr| !task.evidence.in_earlier_part(&pr.key()))
        .collect();
    // Nothing is left to merge: no pull request, or only ones HANDOFF was entered for.
    let handed = prs.iter().all(|pr| task.evidence.has_handed(pr));
    let at_work = task.place_in(Phase::Plan) || task.place_in(Phase::Implement);
    let finishes =
        at_work && report.outcome == Outcome::Succeeded && report.prs.is_empty() && handed;
    let in_handoff = task.place_in(Phase::Handoff);
    if !in_handoff && !finishes {
        return Ok(None);
    }
    let Some(handoff) = &report.handoff else {
        return Err(refusal(
            "handoff_required",
            "say whether the task is complete: report_done with handoff {prs_merged, \
             changes_needed, issue: closed|open|none, remaining}",
        ));
    };
    let unmerged = prs.iter().any(|pr| pr.state != PrState::Merged);
    let wrong = handoff.contradiction(unmerged).or_else(|| {
        (!in_handoff && !handoff.changes_needed.is_empty())
            .then_some("changes_needed is not empty: make those changes before you report done")
    });
    let kept = task.handoff.as_ref().map(|given| &given.report);
    // A replay of the report that sent the item back.
    if let Some(reason) = wrong.filter(|_| kept != Some(handoff)) {
        return Err(refusal("handoff_contradicts", reason));
    }
    Ok(Some((task.task.id.clone(), handoff.clone())))
}

/// The pull requests that the stored report `id` of `unit` names: what is linked once it is told.
pub fn named_prs(messages: &dyn MessageStore, unit: &StoredUnit, id: &str) -> Vec<PrRef> {
    let all = messages.list(unit.record.coordinator.as_str());
    let mut all = all.unwrap_or_default().into_iter();
    let found = all.find(|(m, _)| m.id == id);
    found.map(|(m, _)| m.message.prs).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_worker_in_plan_reports_done_only_without_a_pull_request() {
        let board = Board::new();
        board.worker("one", "s1");
        let env = board.coordination.queue_env();
        let unit = &board.unit("s1");
        let report = |prs| Report {
            request_id: "r1".to_owned(),
            outcome: Outcome::Succeeded,
            body: "",
            prs,
            handoff: None,
        };
        let pr = PrRef {
            project: "p".to_owned(),
            repository: "p".to_owned(),
            number: 5,
        };
        let refused = run(&env, unit, "s1", report(vec![pr])).unwrap_err();
        assert_eq!(refused.code, "wrong_phase");
        let done = Report {
            handoff: Some(Handoff {
                prs_merged: true,
                changes_needed: Vec::new(),
                issue: micold_core::coordination::board::IssueAnswer::None,
                remaining: Vec::new(),
            }),
            ..report(vec![])
        };
        let (stored, _) = run(&env, unit, "s1", done).unwrap();
        assert!(named_prs(env.messages, unit, &stored.id).is_empty());
    }
}
