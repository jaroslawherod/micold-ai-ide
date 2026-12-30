//! A worker reports that it is done (`report_done`): the report, then the pull requests it names
//! (FR-070).

use micold_core::coordination::message::{
    MessageKind, MessageStore, NewMessage, Outcome, PrRef, StoredMessage,
};
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::board::check_report;
use crate::coordination::holds::worker_may_act;
use crate::coordination::messages::{store, Pointer};
use crate::coordination::operations::judge_report::{self, Judgement, Refused};
use crate::coordination::pr_watch::{internal, PrEnv};
use crate::coordination::queue::QueueEnv;
use crate::coordination::task_steps_store::pr_text;

/// What is reported.
pub struct Report<'a> {
    pub request_id: String,
    pub outcome: Outcome,
    pub body: &'a str,
    pub prs: Vec<PrRef>,
}

/// Store `report` of the worker `unit`, whose session is `session`: the message, and the pointer of
/// its reader. One that names pull requests is refused in PLAN (#2814 FR-007).
pub fn run(
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    session: &str,
    report: Report<'_>,
) -> Result<(StoredMessage, Option<Pointer>), CoordinatorCallError> {
    worker_may_act(env.queue, unit.record.id.as_str())?;
    if !report.prs.is_empty() {
        check_report(env, unit.record.id.as_str())?;
    }
    let done = NewMessage {
        coordinator: unit.record.coordinator.as_str().to_owned(),
        kind: MessageKind::Done,
        from_session: session.to_owned(),
        to_session: None,
        unit: Some(unit.record.id.as_str().to_owned()),
        request_id: report.request_id,
        reply_to: None,
        subject: format!("done: {}", report.outcome.as_str()),
        body: report.body.to_owned(),
        options: vec![],
        outcome: Some(report.outcome),
        prs: report.prs,
        event_type: None,
    };
    let stored = store(&env.message_env(), done)?;
    // FR-039: success says that nothing follows.
    if report.outcome == Outcome::Succeeded {
        let unit = unit.record.id.as_str();
        env.queue.said_follows(unit, None).map_err(internal)?;
    }
    Ok(stored)
}

/// Judges the pull requests `named` by a report of `unit` before anything of it is stored (#3061): those of its own
/// project, whose steps have to have passed. The refused ones are kept as that, and which are not the task's. A
/// success is refused as a whole when one cannot be judged: then it can be made again. A failure is told in any case.
/// **Blocking.**
pub fn judge(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    outcome: Outcome,
    named: &[PrRef],
) -> Result<Judgement, CoordinatorCallError> {
    worker_may_act(env.queue, unit.record.id.as_str())?;
    check_report(env, unit.record.id.as_str())?;
    let own = named.iter().filter(|pr| pr.project == unit.record.project);
    let own: Vec<_> = own.map(|pr| (pr.repository.clone(), pr.number)).collect();
    let mut judged = match outcome {
        Outcome::Succeeded => judge_report::run(prs, env, unit, &own)?,
        Outcome::Failed => judge_report::look(prs, env, unit, &own)?,
    };
    judge_report::refuse(prs, env, unit, &mut judged.refused)?;
    // Before the report: nobody else could tell later that no link follows for them.
    let not_own = judged.refused.iter().filter(|one| one.is_not_own());
    let not_own = not_own.map(|one| pr_text(&one.pr)).collect();
    let id = unit.record.id.as_str();
    env.queue.said_not_own(id, not_own).map_err(internal)?;
    Ok(judged)
}

/// What the worker reads about a pull request of its report that could not be judged for `why`.
pub fn next_of_unread(why: &CoordinatorCallError) -> String {
    format!(
        "your report is stored without this pull request ({}): its commit, or which steps ran for it, could not be \
         read. Call report_pr for it if it belongs to the task",
        why.code
    )
}

/// What the worker reads about `refused`, which its report named.
pub fn next_of(refused: &Refused) -> String {
    match &refused.holds_nothing {
        Some(why) => why.text(&pr_text(&refused.pr)),
        None => "your report is stored, and the task goes on once this pull request is accepted or closed: \
                 run the steps with the flow program (`next`), push the commit they passed for, then call \
                 report_pr"
            .to_owned(),
    }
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
        };
        let pr = PrRef {
            project: "p".to_owned(),
            repository: "p".to_owned(),
            number: 5,
        };
        let refused = run(&env, unit, "s1", report(vec![pr])).unwrap_err();
        assert_eq!(refused.code, "wrong_phase");
        let (stored, _) = run(&env, unit, "s1", report(vec![])).unwrap();
        assert!(named_prs(env.messages, unit, &stored.id).is_empty());
    }
}
