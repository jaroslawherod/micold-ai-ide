//! A worker names a pull request of its work (`report_pr`, FR-070): it is monitored for its
//! coordinator and linked to its unit.

use micold_core::coordination::board::Phase;
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::board::check_report;
use crate::coordination::holds::worker_may_act;
use crate::coordination::pr_monitors_store::Monitor;
use crate::coordination::pr_watch::{link_check, refusal, register, PrEnv, ProjectRepos};
use crate::coordination::queue::QueueEnv;

/// Report pull request `number` of `repository` (or of its only one) by the worker `unit`. Refused
/// while its task is on hold or in PLAN, and for one that another coordinator monitors.
pub fn run(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    repository: Option<&str>,
    number: u64,
) -> Result<Monitor, CoordinatorCallError> {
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
             report_done; the item then returns to IMPLEMENT",
        ));
    }
    let repository = link_check(unit, project_of, repository)?;
    register(prs, unit, &repository, number)?.ok_or_else(|| {
        refusal(
            "pr_watched_elsewhere",
            "another coordinator already monitors this pull request; nothing was linked",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{repos, Board};
    use crate::coordination::operations::record_plan;

    #[test]
    fn a_worker_past_plan_reports_a_pull_request_of_its_own_repository() {
        let board = Board::new();
        let (_, id) = board.worker("one", "s1");
        let env = board.coordination.queue_env();
        let prs = board.coordination.pr_env(1_000);
        let unit = board.unit("s1");
        let report = |repository| run(&prs, &env, &unit, &repos, repository, 5);
        assert_eq!(report(None).unwrap_err().code, "wrong_phase");
        record_plan::run(&env, &id, "do it").unwrap();
        assert_eq!(report(Some("web")).unwrap_err().code, "not_in_unit");
        assert_eq!(report(None).unwrap().number, 5);
        assert_eq!(prs.prs.links().unwrap()[0].unit, id);
    }
}
