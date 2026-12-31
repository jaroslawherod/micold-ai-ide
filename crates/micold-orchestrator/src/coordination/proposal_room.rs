//! Whether the cluster has room now for the larger size of an open proposal (#3079 FR-018 to
//! FR-022): read when the user looks at the proposal, and stored nowhere.

use std::sync::Arc;
use std::time::Duration;

use micold_core::coordination::cluster_room::{answer, is_larger, lacks};
use micold_core::coordination::worker_resize::Size;
use micold_core::coordination::worker_tuning::proposal::{size_change, Proposal, ProposalState};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::platform::client_api::messages::{RoomAnswer, ServerBody};

use crate::coordination::coordinator_runtime::{blocking, internal};
use crate::coordination::service::CoordinationService;
use crate::coordination::worker_diagnostics::Cluster;
use crate::coordination::worker_pods::WorkerPods;
use crate::fleet::directory::ApiError;

/// How long the cluster is waited for, for all that is read of it.
const LIMIT: Duration = Duration::from_secs(5);

/// `get_proposal_room`.
pub(crate) async fn read(
    coordination: Arc<CoordinationService>,
    id: String,
) -> Result<ServerBody, ApiError> {
    let asked = id.clone();
    let store = Arc::clone(&coordination);
    let found = blocking(move || {
        let found = store.worker_proposals.get(&asked).map_err(internal)?;
        let Some(proposal) = found.filter(|found| found.state == ProposalState::Open) else {
            return Ok(None);
        };
        let workers = store.worker_pods.list().map_err(internal)?;
        let (_, units) = store.affected(&proposal, &workers).map_err(internal)?;
        // A worker that starts again has its daemon.
        let daemons = workers
            .into_iter()
            .filter(|row| units.contains(&row.unit))
            .map(|row| row.instance)
            .collect::<Vec<_>>();
        Ok(Some((proposal, daemons)))
    })
    .await?;
    let (proposal, restarting) =
        found.ok_or_else(|| ApiError::refused("not_open", "the proposal is not open"))?;
    let at = coordination.queue_env().now;
    let room = match coordination.worker_service().cloned() {
        Some(pods) => {
            let reading = room_for(&pods, &coordination, &proposal, &restarting);
            let read = tokio::time::timeout(LIMIT, reading).await;
            read.unwrap_or(Some(RoomAnswer::Unknown))
        }
        None => Some(RoomAnswer::Unknown),
    };
    let Some(answer) = room else {
        return Err(ApiError::refused(
            "not_a_larger_size",
            "the proposal asks for no larger size",
        ));
    };
    Ok(ServerBody::ProposalRoom {
        proposal: id,
        answer,
        at,
    })
}

/// What the cluster shows of room for `proposal`; `None` when it asks for no larger size.
/// `restarting` has the daemon of each worker that would start again.
async fn room_for(
    pods: &WorkerPods,
    coordination: &CoordinationService,
    proposal: &Proposal,
    restarting: &[Option<String>],
) -> Option<RoomAnswer> {
    let unknown = Some(RoomAnswer::Unknown);
    let cluster = Cluster::read(pods, coordination, &proposal.project).await;
    let (Some(template), Some(_)) = (&cluster.template, &cluster.values) else {
        return unknown;
    };
    let Some((now, next)) = size_change(proposal, cluster.spec(), template) else {
        return unknown;
    };
    // Decided before the list: a list that fails says nothing of a size that is not larger (FR-018).
    if !is_larger(now, next) {
        return None;
    }
    let Ok(listed) = pods.hands.template.instances.list().await else {
        return unknown;
    };
    let given_back = restarting
        .iter()
        .map(|daemon| {
            let name = instance_name(daemon.as_deref()?);
            let (_, view) = listed.iter().find(|(listed, _)| *listed == name)?;
            Size::of(view.status.as_ref()?.applied.as_ref()?)
        })
        .collect::<Vec<_>>();
    let lacked = listed
        .iter()
        .filter(|(_, view)| !view.spec.suspended)
        .filter_map(|(_, view)| view.status.as_ref())
        .flat_map(lacks)
        .collect::<Vec<_>>();
    answer(now, next, &given_back, &lacked)
}
