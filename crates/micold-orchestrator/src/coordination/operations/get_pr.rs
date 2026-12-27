//! One pull request that is monitored for a coordinator (`get_pr`, FR-071).

use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use super::list_prs::rows;
use crate::coordination::pr_watch::{refusal, target, NamedPr, PrEnv, ProjectRepos};

/// The latest monitor of `coordinator` for `pr`.
pub fn run(
    env: &PrEnv<'_>,
    coordinator: &str,
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    pr: &NamedPr<'_>,
) -> Result<Value, CoordinatorCallError> {
    let (project, repository) = target(pr, &[], project_of)?;
    let mut found = rows(env, coordinator, project_of, |m| {
        m.project == project && m.repository == repository && m.number == pr.number
    })?;
    found
        .pop()
        .ok_or_else(|| refusal("unknown_pr", "no monitored pull request matches"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{repos, Board};

    #[test]
    fn a_monitor_is_read_by_its_coordinator_alone_and_the_latest_one_wins() {
        let board = Board::new();
        let env = board.coordination.pr_env(1_000);
        let pr = NamedPr {
            project: "p",
            repository: Some("p"),
            number: 5,
        };
        let get = |coordinator| run(&env, coordinator, &repos, &pr);
        let register = |at| env.prs.register("c1", "p", "p", 5, None, at).unwrap();
        register(1);
        let first = env.prs.open().unwrap().remove(0).id;
        env.prs.end(&first, 2).unwrap();
        assert_eq!(get("c1").unwrap()["ended"], true);
        register(3);
        assert_eq!(get("c1").unwrap()["ended"], false);
        assert_eq!(get("c2").unwrap_err().code, "unknown_pr");
    }
}
