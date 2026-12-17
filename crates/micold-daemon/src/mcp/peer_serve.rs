//! The target side of peer calls (feature 1727, contracts/peer.md section 4): the orchestrator
//! opens a conversation on this daemon's link and sends `PeerServe`; the call runs through the
//! same tool functions a local call runs, with a remote requester scoped to the project the
//! caller's identity names.

use std::sync::Arc;

use micold_core::mcp::errors::{ErrorCategory, OpError};
use micold_core::mcp::peer::{JsonBlob, PeerError, PeerOp, PeerReply, ReadOp};
use micold_core::mcp::tools::SessionRef;
use micold_core::project_identity::ProjectIdentity;
use micold_core::protocol::messages::DaemonMsg;
use micold_core::protocol::routing::{ListKind, WireDaemonId};
use serde_json::Value;
use uuid::Uuid;

use super::tools::{read_get_session, read_output, read_sessions, Requester};
use crate::state::DaemonState;

fn failed(error: OpError) -> PeerError {
    PeerError {
        category: error.category,
        message: error.message,
        daemon: None,
    }
}

fn unsupported() -> PeerError {
    PeerError {
        category: ErrorCategory::InvalidInput,
        message: "this daemon does not serve that peer call".to_owned(),
        daemon: None,
    }
}

/// The answer to a `PeerServe` on conversation `req` (#1727, FR-007): `PeerHidden` while this
/// daemon's `[mcp] hide_from_other_daemons` is on, decided before the call is read; else the
/// served result.
pub async fn answer(
    state: Arc<DaemonState>,
    req: u64,
    caller_daemon: WireDaemonId,
    identity: ProjectIdentity,
    call: PeerOp,
) -> DaemonMsg {
    if state.hidden_from_peers() {
        return DaemonMsg::PeerHidden { req };
    }
    let result = serve(state, caller_daemon, identity, call).await;
    DaemonMsg::PeerServed { req, result }
}

/// Serve `call` for a session of `caller_daemon` in the project `identity` names.
pub async fn serve(
    state: Arc<DaemonState>,
    caller_daemon: WireDaemonId,
    identity: ProjectIdentity,
    call: PeerOp,
) -> Result<PeerReply, PeerError> {
    tracing::debug!(caller = %caller_daemon, "serving a peer call");
    let requester = Requester::Remote {
        daemon: caller_daemon,
        identity,
    };
    tokio::task::spawn_blocking(move || serve_blocking(&state, &requester, call))
        .await
        .unwrap_or_else(|_| {
            Err(PeerError {
                category: ErrorCategory::ServiceError,
                message: "the peer call failed unexpectedly".to_owned(),
                daemon: None,
            })
        })
}

fn session_of(local_ref: &str) -> Result<SessionRef, PeerError> {
    Uuid::parse_str(local_ref).map(SessionRef).map_err(|_| {
        failed(OpError::not_found(format!(
            "no session {local_ref} in this project"
        )))
    })
}

/// **Blocking.**
pub(crate) fn serve_blocking(
    state: &DaemonState,
    requester: &Requester,
    call: PeerOp,
) -> Result<PeerReply, PeerError> {
    match call {
        PeerOp::List {
            kind: ListKind::Sessions,
        } => {
            let value = read_sessions(state, requester, None).map_err(failed)?;
            let rows = value
                .get("sessions")
                .cloned()
                .unwrap_or(Value::Array(Vec::new()));
            Ok(PeerReply::Rows {
                rows: JsonBlob::new(&rows),
                unreachable: Vec::new(),
            })
        }
        PeerOp::Read { target, op } => {
            let session = session_of(&target.local_ref)?;
            let value = match op {
                ReadOp::GetSession => read_get_session(state, requester, session),
                ReadOp::ReadOutput { lines } => read_output(state, requester, session, lines),
            }
            .map_err(failed)?;
            Ok(PeerReply::Value(JsonBlob::new(&value)))
        }
        _ => Err(unsupported()),
    }
}
