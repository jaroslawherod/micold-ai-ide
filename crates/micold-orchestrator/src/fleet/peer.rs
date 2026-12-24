//! The orchestrator's relay of peer calls (feature 1727, contracts/peer.md section 3): the
//! daemons of the caller's project, minus the caller's own, are asked in parallel, each through a
//! conversation of the orchestrator's own on its link, and the answers are merged. An offline or
//! out-of-date daemon is named, never asked.

use std::sync::Arc;

use futures_util::future::join_all;
use micold_core::coordination::work_order::CAP_MCP_PEER;
use micold_core::fleet::record::Health;
use micold_core::platform::mcp::errors::ErrorCategory;
use micold_core::platform::mcp::peer::{qualify_rows, JsonBlob, PeerError, PeerOp, PeerReply};
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::platform::protocol::routing::{
    ListKind, MissingDaemon, MissingReason, WireDaemonId,
};
use micold_core::workspaces::project_identity::ProjectIdentity;
use serde_json::Value;

use super::list::{converse, LIST_DEADLINE};
use crate::platform::runtime::Shared;

/// What one target daemon answered.
enum Served {
    /// The answer.
    Answer(Result<PeerReply, PeerError>),
    /// The daemon hides itself from other daemons' agents.
    Hidden,
}

fn not_found() -> PeerError {
    PeerError {
        category: ErrorCategory::NotFound,
        message: "no such session in this project".to_owned(),
        daemon: None,
    }
}

/// Ask `daemon` to serve `call` for `caller`, within `LIST_DEADLINE`.
async fn ask(
    shared: &Arc<Shared>,
    daemon: &WireDaemonId,
    caller: &WireDaemonId,
    identity: &ProjectIdentity,
    call: &PeerOp,
) -> Result<Served, MissingReason> {
    let req = 1;
    let request = ClientMsg::PeerServe {
        req,
        caller_daemon: caller.clone(),
        identity: identity.clone(),
        call: call.clone(),
    };
    let wait = converse(shared, daemon, Some(request), move |msg| match msg {
        DaemonMsg::PeerServed { req: r, result } if r == req => Some(Served::Answer(result)),
        DaemonMsg::PeerHidden { req: r } if r == req => Some(Served::Hidden),
        _ => None,
    });
    tokio::time::timeout(LIST_DEADLINE, wait)
        .await
        .unwrap_or(Err(MissingReason::Timeout))
}

/// The daemon's standing, from the registry: `Err` names why it is not asked.
fn askable(shared: &Shared, daemon: &WireDaemonId) -> Result<(), MissingReason> {
    let record = shared
        .registry()
        .list()
        .into_iter()
        .find(|record| &record.id == daemon);
    match record {
        None => Err(MissingReason::Offline),
        Some(record) => match record.health {
            Health::Offline => Err(MissingReason::Offline),
            Health::NeedsUpdate => Err(MissingReason::NeedsUpdate),
            Health::Online if !record.capabilities.contains(CAP_MCP_PEER) => {
                Err(MissingReason::NeedsUpdate)
            }
            Health::Online => Ok(()),
        },
    }
}

/// Answer `call` of the daemon `caller` about the project `identity`.
pub async fn answer(
    shared: &Arc<Shared>,
    caller: &WireDaemonId,
    identity: &ProjectIdentity,
    call: PeerOp,
) -> Result<PeerReply, PeerError> {
    // Only daemons of the caller's tenant that hold the project, and only for a caller that holds
    // it too (FR-004): the caller's claim of an identity is checked, not trusted.
    let Some(in_project) = shared.registry().peers_in_project(caller, identity) else {
        return Err(not_found());
    };
    let candidates: Vec<WireDaemonId> = in_project
        .into_iter()
        .filter(|daemon| daemon != caller)
        .collect();
    match &call {
        PeerOp::List {
            kind: ListKind::Sessions,
        } => Ok(list(shared, caller, identity, &call, &candidates).await),
        PeerOp::Read { target, .. } => {
            if !candidates.contains(&target.daemon) {
                return Err(not_found());
            }
            if let Err(reason) = askable(shared, &target.daemon) {
                return Err(PeerError {
                    category: ErrorCategory::ServiceError,
                    message: micold_core::platform::mcp::peer::unreachable_message(
                        &target.daemon,
                        &reason,
                    ),
                    daemon: Some(target.daemon.clone()),
                });
            }
            match ask(shared, &target.daemon, caller, identity, &call).await {
                Ok(Served::Answer(Ok(PeerReply::Value(blob)))) => {
                    let mut value = blob.value();
                    qualify_rows(std::slice::from_mut(&mut value), &target.daemon, true);
                    Ok(PeerReply::Value(JsonBlob::new(&value)))
                }
                Ok(Served::Answer(other)) => other,
                Ok(Served::Hidden) => Err(not_found()),
                Err(reason) => Err(PeerError {
                    category: ErrorCategory::ServiceError,
                    message: micold_core::platform::mcp::peer::unreachable_message(
                        &target.daemon,
                        &reason,
                    ),
                    daemon: Some(target.daemon.clone()),
                }),
            }
        }
        _ => Err(PeerError {
            category: ErrorCategory::InvalidInput,
            message: "the orchestrator does not relay that peer call".to_owned(),
            daemon: None,
        }),
    }
}

/// The rows of every candidate daemon, each naming its daemon, and the daemons not asked.
async fn list(
    shared: &Arc<Shared>,
    caller: &WireDaemonId,
    identity: &ProjectIdentity,
    call: &PeerOp,
    candidates: &[WireDaemonId],
) -> PeerReply {
    let asks = candidates.iter().map(|daemon| async move {
        let outcome = match askable(shared, daemon) {
            Err(reason) => Err(reason),
            Ok(()) => ask(shared, daemon, caller, identity, call).await,
        };
        (daemon, outcome)
    });
    let mut rows: Vec<Value> = Vec::new();
    let mut unreachable = Vec::new();
    for (daemon, outcome) in join_all(asks).await {
        let missing = |reason| MissingDaemon {
            daemon: daemon.clone(),
            reason,
        };
        match outcome {
            Ok(Served::Hidden) => {}
            Ok(Served::Answer(Ok(PeerReply::Rows { rows: blob, .. }))) => {
                let Value::Array(mut theirs) = blob.value() else {
                    continue;
                };
                qualify_rows(&mut theirs, daemon, true);
                rows.extend(theirs);
            }
            // A daemon that no longer holds the project has no rows of it.
            Ok(Served::Answer(Err(e))) if e.category == ErrorCategory::NotFound => {}
            Ok(Served::Answer(Err(e))) => {
                unreachable.push(missing(MissingReason::Error(e.message)))
            }
            Ok(Served::Answer(Ok(_))) => {
                unreachable.push(missing(MissingReason::Error(
                    "unexpected answer".to_owned(),
                )));
            }
            Err(reason) => unreachable.push(missing(reason)),
        }
    }
    PeerReply::Rows {
        rows: JsonBlob::new(&Value::Array(rows)),
        unreachable,
    }
}
