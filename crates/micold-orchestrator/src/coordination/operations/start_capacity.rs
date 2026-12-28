//! Whether `start_task` would start work on a project now, and what the project has (#2816, FR-011).
//! Starts nothing.

use std::collections::BTreeMap;

use micold_core::access::worker_access::{ProjectAccess, RepositoryAccess};
use micold_core::coordination::board::{full_for, Phase};
use micold_core::coordination::placement::{choose_daemon, Candidate};
use micold_core::fleet::facts::DaemonFacts;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use crate::access::project_access;
use crate::coordination::coordinator_calls::{
    authorize_create, internal, key_or_named, project_arg, CallRefusal, CallerRole,
};
use crate::coordination::placing::{
    apply_room, host_sessions, leave_kept, name_limit, or_kept, placed_of, row_of,
};
use crate::coordination::queue::{kept_host_room, refusal};
use crate::coordination::reservations_store::SqlReservationStore;
use crate::coordination::service::CoordinationService;
use crate::coordination::start_flow::StartRefusal;
use crate::coordination::worker_calls::Room;
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;

/// `start_capacity` with a project (#2816, FR-011): whether `start_task` would start work on it now,
/// by the same decisions in the same order, and what the project has. `own` is the room for pods where
/// every worker gets one of its own. Starts nothing. **Blocking.**
pub(crate) fn run(
    coordination: &CoordinationService,
    rows: &[ProjectRow],
    candidates: Vec<Candidate>,
    facts: &BTreeMap<String, DaemonFacts>,
    caller: &CallerRole,
    args: &str,
    own: Option<(&Shared, &Room)>,
) -> Result<String, CoordinatorCallError> {
    let CallerRole::Coordinator(coordinator) = caller else {
        return Err(CallRefusal::Role("worker_queue").into());
    };
    let named = project_arg(args);
    let row = row_of(rows, &named);
    let key = key_or_named(row, &named);
    authorize_create(&*coordination.coordinators, caller, &key)?;
    let row = row.ok_or(CallRefusal::NotFound)?;
    let repositories =
        project_access::repositories(&coordination.github_api(), coordination.tokens(), rows, row)?;
    let Some((shared, room)) = own else {
        return Ok(on_daemons(coordination, row, repositories, candidates, facts)?.to_string());
    };
    let id = coordinator.as_str();
    let full = || no_place_in_plan(coordination, row);
    let (access, judged) = room.judge(shared, coordination, row, id, repositories, full);
    let mut answer = answer(judged.as_ref().err(), &access);
    room.shown(&mut answer);
    Ok(answer.to_string())
}

fn answer(refused: Option<&CoordinatorCallError>, access: &ProjectAccess) -> Value {
    let mut answer = json!({
        "admit": refused.is_none(),
        "reason": refused.map(|r| r.code.clone()),
    });
    if let Some(refused) = refused {
        answer["message"] = refused.message.clone().into();
    }
    answer["access"] = access_value(access);
    answer
}

/// Refused while the board has no place in PLAN for one more task of `row`. A task that skips PLAN
/// needs a place in IMPLEMENT instead; which one it is, is the task's.
fn no_place_in_plan(
    coordination: &CoordinationService,
    row: &ProjectRow,
) -> Result<(), CoordinatorCallError> {
    let units = coordination.units.units().map_err(internal)?;
    let board = coordination.queue.board(&units).map_err(internal)?;
    match full_for(&board.board, &row.identity, Phase::Plan) {
        Some(full) => Err(refusal("no_capacity", full.text())),
        None => Ok(()),
    }
}

/// The answer where the workers share the daemons: whether one of `candidates` takes a worker of
/// `row`, whose access to its `repositories` was read.
fn on_daemons(
    coordination: &CoordinationService,
    row: &ProjectRow,
    repositories: Vec<RepositoryAccess>,
    mut candidates: Vec<Candidate>,
    facts: &BTreeMap<String, DaemonFacts>,
) -> Result<Value, CoordinatorCallError> {
    let now = coordination.now();
    let units = &*coordination.units;
    let reservations = SqlReservationStore::new(
        std::sync::Arc::clone(&coordination.reservations_db),
        Default::default(),
    );
    apply_room(&mut candidates, facts, units, &reservations, now).map_err(internal)?;
    let kept = kept_host_room(&coordination.queue_env(), None)?;
    let first = leave_kept(&mut candidates, &kept);
    let placed = placed_of(row);
    let hosts = host_sessions(&candidates, &placed, facts, units, &reservations, now);
    let hosts = hosts.map_err(internal)?;
    let access = project_access::project(row, repositories, &candidates, &placed);
    let judged = project_access::admit(&access)
        .and_then(|()| no_place_in_plan(coordination, row))
        .and_then(|()| {
            let offered = project_access::offered(&candidates, access.author);
            choose_daemon(&offered, &placed).map(drop).map_err(|none| {
                let none = StartRefusal::from(none);
                or_kept(refusal(none.code(), none.cause()), first.as_deref(), false)
            })
        });
    let judged = judged.map_err(|refused| name_limit(refused, &hosts));
    let mut answer = answer(judged.as_ref().err(), &access);
    if hosts.limit > 0 {
        answer["sessions"] = json!({ "limit": hosts.limit, "taken": hosts.taken });
    }
    Ok(answer)
}

/// What a coordinator reads of a project's access: states, reasons and token names.
fn access_value(access: &ProjectAccess) -> Value {
    let repositories: Vec<Value> = access
        .repositories
        .iter()
        .map(|r| {
            let mut one = json!({ "repository": r.label, "token": r.token });
            if let Some(gap) = &r.gap {
                one["reason"] = json!(gap.reason);
                if !gap.names.is_empty() {
                    one["names"] = json!(gap.names);
                }
            }
            one
        })
        .collect();
    json!({ "repositories": repositories, "author": access.author.state() })
}

#[cfg(test)]
mod tests {
    use micold_core::workspaces::repository::Repository;

    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_start_is_admitted_while_a_daemon_that_can_take_the_project_answers() {
        let board = Board::new();
        let repository = Repository {
            id: "p".to_owned(),
            label: "p".to_owned(),
            url: Some("https://github.com/o/p".to_owned()),
            default_branch: None,
            harness: true,
        };
        let row = ProjectRow {
            identity: "p".to_owned(),
            repositories: vec![repository],
            ..ProjectRow::default()
        };
        let judge = |healthy| {
            let candidate = Candidate {
                daemon: "d1".to_owned(),
                healthy,
                current_version: true,
                headroom: true,
                load: 0,
                placements: ["p".to_owned()].into(),
                clonable: Default::default(),
                git_author: Some(true),
            };
            let access = vec![RepositoryAccess::present("p")];
            on_daemons(
                &board.coordination,
                &row,
                access,
                vec![candidate],
                &BTreeMap::new(),
            )
        };
        assert_eq!(judge(true).unwrap()["admit"], true);
        let refused = judge(false).unwrap();
        assert_eq!(refused["admit"], false);
        assert!(
            !refused["message"].as_str().unwrap().contains("d1"),
            "{refused}"
        );
    }
}
