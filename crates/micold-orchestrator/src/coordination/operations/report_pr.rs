//! A worker names a pull request of its work (`report_pr`, FR-070): it is monitored for its
//! coordinator and linked to its unit.

use micold_core::coordination::board::Phase;
use micold_core::coordination::task_steps::Reader;
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::board::check_report;
use crate::coordination::board_store::AcceptedPr;
use crate::coordination::holds::worker_may_act;
use crate::coordination::operations::judge_report;
use crate::coordination::pr_monitors_store::Monitor;
use crate::coordination::pr_watch::{internal, link_check, refusal, register, PrEnv, ProjectRepos};
use crate::coordination::queue::QueueEnv;

/// Report pull request `number` of `repository` (or of its only one) by the worker `unit`, with
/// whether `more` follow it (#2814 FR-039). Refused while its task is on hold or in PLAN, and for one
/// that another coordinator monitors; with `steps_missing` when steps of its task's flow did not pass for its
/// commit (#3061). The monitor, whether an earlier part of the task held the pull request, as then nothing
/// changes, and what was accepted.
pub fn run(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    repository: Option<&str>,
    number: u64,
    more: Option<bool>,
) -> Result<(Monitor, bool, Vec<AcceptedPr>), CoordinatorCallError> {
    let id = unit.record.id.as_str();
    worker_may_act(env.queue, id)?;
    check_report(env, id)?;
    let task = env
        .queue
        .of_unit(id)
        .map_err(crate::coordination::messages::internal)?;
    if task.is_some_and(|t| t.is_open() && t.place_in(Phase::Handoff)) {
        return Err(refusal(
            "wrong_phase",
            "the item is in HANDOFF: if changes are still needed, say them in changes_needed of \
             report_hand_off; the item then returns to IMPLEMENT",
        ));
    }
    let repository = link_check(unit, project_of, repository)?;
    let earlier = in_earlier_part(env, id, &repository, number)?;
    let named = (repository.clone(), number);
    let accepted = judge_report::one(prs, env, unit, &named, Reader::Worker)?;
    let task = env.queue.of_unit(id).map_err(internal)?;
    let key = format!("{repository}#{number}");
    let before = task.as_ref().map(|t| t.follow.clone()).unwrap_or_default();
    // A first report that leaves it out says that nothing follows; a repeated one says nothing.
    let said = match more {
        _ if earlier => None,
        Some(more) => Some(more),
        None => (!before.reported.contains(&key)).then_some(false),
    };
    let say = |said| env.queue.said_follows(id, Some(said)).map_err(internal);
    // More to come is stored before the link, nothing to come after it: no look in between ends the
    // task too soon.
    if said == Some(true) {
        say(true)?;
    }
    let registered = register(prs, unit, &repository, number).and_then(|monitor| {
        monitor.ok_or_else(|| {
            refusal(
                "pr_watched_elsewhere",
                "another coordinator already monitors this pull request; nothing was linked",
            )
        })
    });
    let task = task.map(|t| t.task.id);
    let monitor = match registered {
        Ok(monitor) => monitor,
        Err(refused) => {
            if let Some(task) = &task {
                env.queue.unsaid(task, &before).map_err(internal)?;
            }
            return Err(refused);
        }
    };
    if said == Some(false) {
        say(false)?;
    }
    if let Some(task) = task.filter(|_| !earlier) {
        env.queue.reported_pr(&task, &key).map_err(internal)?;
    }
    Ok((monitor, earlier, accepted))
}

/// Whether pull request `number` of `repository` merged with an earlier part of the task of `unit`.
pub(super) fn in_earlier_part(
    env: &QueueEnv<'_>,
    unit: &str,
    repository: &str,
    number: u64,
) -> Result<bool, CoordinatorCallError> {
    let task = env.queue.of_unit(unit).map_err(internal)?;
    let key = format!("{repository}#{number}");
    Ok(task.is_some_and(|t| t.evidence.in_earlier_part(&key)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{repos, Board};
    use crate::coordination::operations::{record_plan, report_done};
    use micold_core::coordination::message::Outcome;

    #[test]
    fn a_worker_past_plan_reports_a_pull_request_of_its_own_repository() {
        let board = Board::new();
        let (_, id) = board.worker("one", "s1");
        let env = board.coordination.queue_env();
        let prs = board.coordination.pr_env(1_000);
        let unit = board.unit("s1");
        let report = |repository| run(&prs, &env, &unit, &repos, repository, 5, None);
        assert_eq!(report(None).unwrap_err().code, "wrong_phase");
        record_plan::run(&env, &id, "do it").unwrap();
        assert_eq!(report(Some("web")).unwrap_err().code, "not_in_unit");
        assert_eq!(report(None).unwrap().0.number, 5);
        assert_eq!(prs.prs.links().unwrap()[0].unit, id);
    }

    #[test]
    fn the_latest_word_of_the_part_is_kept_and_a_success_withdraws_it() {
        let board = Board::new();
        let (_, id) = board.worker("one", "s1");
        let env = board.coordination.queue_env();
        let prs = board.coordination.pr_env(1_000);
        let unit = board.unit("s1");
        record_plan::run(&env, &id, "do it").unwrap();
        let report = |number, more| run(&prs, &env, &unit, &repos, None, number, more).unwrap();
        let follow = || env.queue.of_unit(&id).unwrap().unwrap().follow;
        report(7, Some(true));
        report(7, None);
        assert!(follow().more, "a repeated report says nothing");
        report(8, None);
        assert!(
            !follow().more,
            "the first of another one says nothing follows"
        );
        report(8, Some(true));
        assert!(follow().more && follow().done_void);
        let done = |request: &str, outcome| {
            let report = report_done::Report {
                request_id: request.to_owned(),
                outcome,
                body: "",
                prs: vec![],
            };
            report_done::run(&env, &unit, "s1", report).unwrap();
        };
        done("r1", Outcome::Failed);
        assert!(follow().more, "a failure withdraws nothing");
        done("r2", Outcome::Succeeded);
        let follow = follow();
        assert!(!follow.more && !follow.done_void);
    }
}
