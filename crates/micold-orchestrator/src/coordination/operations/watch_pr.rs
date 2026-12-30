//! A coordinator has a pull request monitored (`watch_pr`, FR-070), for the item of a task when it
//! names one (#2814).

use micold_core::coordination::task_steps::Reader;
use micold_core::coordination::unit::StoredUnit;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::{judge_report, Asker};
use crate::coordination::board::check_report;
use crate::coordination::board_store::AcceptedPr;
use crate::coordination::operations::report_pr::in_earlier_part;
use crate::coordination::pr_monitors_store::{Monitor, Registered};
use crate::coordination::pr_watch::{
    internal, link_check, refusal, target, NamedPr, PrEnv, ProjectRepos,
};
use crate::coordination::queue::QueueEnv;

/// Watch `pr`, of a project of `selection`, for `coordinator`: the monitor, and the unit of `task`,
/// which it is linked to; none for one that an earlier part of the task held, which is no report
/// (#2814 FR-039). One that cannot be of that task is refused, and so is one that another
/// coordinator monitors; so is one of a task whose steps did not pass for its commit (#3061), as the report of
/// its worker would be. What was accepted is the last.
pub fn run(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    pr: &NamedPr<'_>,
    task: Option<&str>,
) -> Result<(Monitor, Option<String>, Vec<AcceptedPr>), CoordinatorCallError> {
    let unit = task.map(|task| watched_unit(env, coordinator, task));
    let unit = unit.transpose()?;
    let (project, repository) = target(pr, selection, project_of)?;
    if let Some(unit) = &unit {
        belongs(unit, project_of, &project, &repository)?;
    }
    let accepted = match &unit {
        Some(unit) => {
            let named = (repository.clone(), pr.number);
            judge_report::one(prs, env, unit, &named, Reader::Coordinator)?
        }
        None => Vec::new(),
    };
    let unit = unit.map(|unit| unit.record.id.as_str().to_owned());
    let (linked, now) = (unit.as_deref(), prs.now);
    let registered = prs
        .prs
        .register(coordinator, &project, &repository, pr.number, linked, now);
    match registered.map_err(internal)? {
        Registered::Monitor(monitor) => {
            let earlier = match &unit {
                Some(unit) => in_earlier_part(env, unit, &repository, pr.number)?,
                None => false,
            };
            Ok((*monitor, unit.filter(|_| !earlier), accepted))
        }
        Registered::Elsewhere => Err(refusal(
            "pr_watched_elsewhere",
            "another coordinator already monitors this pull request",
        )),
    }
}

/// Refuses a pull request that cannot be of the item of `unit` (#2814): one of another project, or of
/// a repository the unit does not hold.
pub fn belongs(
    unit: &StoredUnit,
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    project: &str,
    repository: &str,
) -> Result<(), CoordinatorCallError> {
    if project != unit.record.project {
        return Err(refusal(
            "not_in_unit",
            "the pull request is of another project than the task",
        ));
    }
    link_check(unit, project_of, Some(repository)).map(drop)
}

/// The unit of the item `task` (#2814): one of the coordinator's, past PLAN.
fn watched_unit(
    env: &QueueEnv<'_>,
    coordinator: &str,
    task: &str,
) -> Result<StoredUnit, CoordinatorCallError> {
    let stored = env.queue.get(task).map_err(internal)?;
    let task = Asker::Coordinator(coordinator).named(stored.as_ref())?;
    let unit = task.unit.as_ref().filter(|_| task.is_open());
    let unit = unit.ok_or_else(|| {
        refusal(
            "wrong_phase",
            "the task has no worker: start it with start_task first",
        )
    })?;
    check_report(env, unit)?;
    let mut units = env.units.units().map_err(internal)?.into_iter();
    let found = units.find(|u| u.record.id.as_str() == unit);
    found.ok_or_else(|| refusal("wrong_phase", "the task's worker is gone: close its unit"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{repos, Board};
    use crate::coordination::operations::record_plan;

    #[test]
    fn a_pull_request_is_watched_for_a_task_of_its_own_project_and_by_one_coordinator() {
        let board = Board::new();
        let (task, unit) = board.worker("one", "s1");
        let env = board.coordination.queue_env();
        let prs = board.coordination.pr_env(1_000);
        let watch = |coordinator: &str, project, task: Option<&str>| {
            let pr = NamedPr {
                project,
                repository: Some(project),
                number: 5,
            };
            let selection = ["p".to_owned(), "q".to_owned()];
            run(&prs, &env, coordinator, &selection, &repos, &pr, task)
        };
        let code = |refused: Result<_, CoordinatorCallError>| refused.map(drop).unwrap_err().code;
        assert_eq!(code(watch("c1", "p", Some(&task))), "wrong_phase");
        record_plan::run(&env, &unit, "do it").unwrap();
        assert_eq!(code(watch("c1", "q", Some(&task))), "not_in_unit");
        assert_eq!(code(watch("c2", "p", Some(&task))), "unknown_task");
        assert!(prs.prs.open().unwrap().is_empty(), "nothing registered");
        assert_eq!(watch("c1", "p", Some(&task)).unwrap().1, Some(unit));
        assert_eq!(code(watch("c2", "p", None)), "pr_watched_elsewhere");
    }
}
