//! Whether `start_task` would start work on a project now, and what the project has (#2816, FR-011).
//! Starts nothing.

use std::collections::BTreeMap;

use micold_core::access::worker_access::ProjectAccess;
use micold_core::coordination::board::{full_for, Phase};
use micold_core::coordination::placement::{choose_daemon, Candidate};
use micold_core::fleet::facts::DaemonFacts;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::protocol::messages::CoordinatorCallError;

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
    mut candidates: Vec<Candidate>,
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
    let answer = |refused: Option<&CoordinatorCallError>, access: &ProjectAccess| {
        let mut answer = serde_json::json!({
            "admit": refused.is_none(),
            "reason": refused.map(|r| r.code.clone()),
        });
        if let Some(refused) = refused {
            answer["message"] = refused.message.clone().into();
        }
        answer["access"] = access_value(access);
        if let Some((_, room)) = own {
            room.shown(&mut answer);
        }
        Ok(answer.to_string())
    };
    let repositories = project_access::repositories(coordination.tokens(), rows, row)?;
    // A task that skips PLAN needs a place in IMPLEMENT instead; which one it is, is the task's.
    let full = || {
        let board = coordination
            .queue
            .board(&coordination.units.units().map_err(internal)?)
            .map_err(internal)?;
        match full_for(&board.board, &row.identity, Phase::Plan) {
            Some(full) => Err(refusal("no_capacity", full.text())),
            None => Ok(()),
        }
    };
    if let Some((shared, room)) = own {
        let id = coordinator.as_str();
        let (access, judged) = room.judge(shared, coordination, row, id, repositories, full);
        return answer(judged.as_ref().err(), &access);
    }
    let now = coordination.now();
    let reservations = SqlReservationStore::new(
        std::sync::Arc::clone(&coordination.reservations_db),
        Default::default(),
    );
    apply_room(
        &mut candidates,
        facts,
        &*coordination.units,
        &reservations,
        now,
    )
    .map_err(internal)?;
    let kept = kept_host_room(&coordination.queue_env(), None)?;
    let first = leave_kept(&mut candidates, &kept);
    let placed = placed_of(row);
    let hosts = host_sessions(
        &candidates,
        &placed,
        facts,
        &*coordination.units,
        &reservations,
        now,
    )
    .map_err(internal)?;
    let access = project_access::project(row, repositories, &candidates, &placed);
    let judged = project_access::admit(&access)
        .and_then(|()| full())
        .and_then(|()| {
            let offered = project_access::offered(&candidates, access.author);
            choose_daemon(&offered, &placed).map(drop).map_err(|none| {
                let none = StartRefusal::from(none);
                or_kept(refusal(none.code(), none.cause()), first.as_deref(), false)
            })
        });
    let judged = judged.map_err(|refused| name_limit(refused, &hosts));
    let mut answered: serde_json::Value =
        serde_json::from_str(&answer(judged.as_ref().err(), &access)?).map_err(internal)?;
    if hosts.limit > 0 {
        answered["sessions"] = serde_json::json!({ "limit": hosts.limit, "taken": hosts.taken });
    }
    Ok(answered.to_string())
}

/// What a coordinator reads of a project's access: states, reasons and token names.
fn access_value(access: &ProjectAccess) -> serde_json::Value {
    let repositories: Vec<serde_json::Value> = access
        .repositories
        .iter()
        .map(|r| {
            let mut one = serde_json::json!({ "repository": r.label, "token": r.token });
            if let Some(gap) = &r.gap {
                one["reason"] = serde_json::json!(gap.reason);
                if !gap.names.is_empty() {
                    one["names"] = serde_json::json!(gap.names);
                }
            }
            one
        })
        .collect();
    serde_json::json!({ "repositories": repositories, "author": access.author.state() })
}
