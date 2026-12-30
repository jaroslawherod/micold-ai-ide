//! The pull requests that are monitored for a coordinator (`list_prs`, FR-071).

use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use crate::coordination::pr_monitors_store::Monitor;
use crate::coordination::pr_watch::{
    internal, monitor_value, readiness, unit_ref, PrEnv, ProjectRepos,
};

/// A row for each monitor of `coordinator`.
pub fn run(
    env: &PrEnv<'_>,
    coordinator: &str,
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
) -> Result<Vec<Value>, CoordinatorCallError> {
    rows(env, coordinator, project_of, |_| true)
}

/// As [`run`], those that are `wanted`.
pub(super) fn rows(
    env: &PrEnv<'_>,
    coordinator: &str,
    project_of: &dyn Fn(&str) -> Option<ProjectRepos>,
    wanted: impl Fn(&Monitor) -> bool,
) -> Result<Vec<Value>, CoordinatorCallError> {
    let monitors = env.prs.list(Some(coordinator)).map_err(internal)?;
    let links = env.prs.links().map_err(internal)?;
    let units = env.units.units().map_err(internal)?;
    let more = env.prs.units_with_more_to_come().map_err(internal)?;
    let ready = readiness(&monitors, &links, &units, &more);
    let ref_of = |id: &str| unit_ref(&units, project_of, id);
    let wanted = monitors.iter().filter(|m| wanted(m));
    Ok(wanted
        .map(|m| monitor_value(m, &links, &ready, &ref_of))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{repos, Board};

    #[test]
    fn a_coordinator_lists_its_own_monitors_with_the_ref_of_each_unit() {
        let board = Board::new();
        let (_, unit) = board.worker("one", "s1");
        let env = board.coordination.pr_env(1_000);
        env.prs.register("c1", "p", "p", 5, Some(&unit), 1).unwrap();
        let mine = run(&env, "c1", &repos).unwrap();
        assert_eq!(mine[0]["units"][0]["unit"], "p / one");
        assert!(run(&env, "c2", &repos).unwrap().is_empty());
    }
}
