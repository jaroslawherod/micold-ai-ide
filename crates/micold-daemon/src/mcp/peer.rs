//! The caller side of peer calls (feature 1727, contracts/peer.md): a [`PeerGateway`] asks the
//! orchestrator on this daemon's link to reach the other daemons of the caller's project. It exists
//! only while the link is up and its orchestrator listed `mcp-peer/1` (FR-009, research R8).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::BoxFuture;
use micold_core::mcp::errors::ErrorCategory;
use micold_core::mcp::peer::{PeerError, PeerOp, PeerReply};
use micold_core::project_identity::ProjectIdentity;
use micold_core::protocol::messages::ClientMsg;
use micold_core::protocol::routing::{control_payload, WireDaemonId};
use tokio::sync::{mpsc, oneshot};

/// The longest a call waits for the orchestrator's answer: more than its own deadlines (15 s).
const ANSWER_DEADLINE: Duration = Duration::from_secs(20);

/// What the tools use to reach the other daemons of a project.
pub trait PeerGateway: Send + Sync {
    /// This daemon's id on the link: refs naming it are local.
    fn own_daemon(&self) -> &WireDaemonId;

    /// Ask the orchestrator for `call` on the project `identity`.
    fn call(
        &self,
        identity: ProjectIdentity,
        call: PeerOp,
    ) -> BoxFuture<'_, Result<PeerReply, PeerError>>;
}

type Pending = Mutex<HashMap<u64, oneshot::Sender<Result<PeerReply, PeerError>>>>;

/// The gateway over one orchestrator link: requests leave on the link's outbound queue, answers
/// come back through [`LinkGateway::answered`].
pub struct LinkGateway {
    own: WireDaemonId,
    out: mpsc::Sender<Bytes>,
    next: AtomicU64,
    pending: Pending,
}

impl LinkGateway {
    /// A gateway writing to `out`.
    pub fn new(own: WireDaemonId, out: mpsc::Sender<Bytes>) -> Arc<Self> {
        Arc::new(Self {
            own,
            out,
            next: AtomicU64::new(1),
            pending: Mutex::new(HashMap::new()),
        })
    }

    /// The orchestrator's answer to request `req`; one for no request in flight is dropped.
    pub fn answered(&self, req: u64, result: Result<PeerReply, PeerError>) {
        let waiting = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&req);
        if let Some(waiting) = waiting {
            let _ = waiting.send(result);
        }
    }

    fn lost(&self, req: u64, why: &str) -> PeerError {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&req);
        PeerError {
            category: ErrorCategory::ServiceError,
            message: why.to_owned(),
            daemon: None,
        }
    }
}

impl PeerGateway for LinkGateway {
    fn own_daemon(&self) -> &WireDaemonId {
        &self.own
    }

    fn call(
        &self,
        identity: ProjectIdentity,
        call: PeerOp,
    ) -> BoxFuture<'_, Result<PeerReply, PeerError>> {
        Box::pin(async move {
            let req = self.next.fetch_add(1, Ordering::Relaxed);
            let (tx, rx) = oneshot::channel();
            self.pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(req, tx);
            let frame = control_payload(&ClientMsg::PeerCall {
                req,
                identity,
                call,
            })
            .map_err(|_| self.lost(req, "the peer call could not be encoded"))?;
            if self.out.send(Bytes::from(frame)).await.is_err() {
                return Err(self.lost(req, "the orchestrator link is down"));
            }
            match tokio::time::timeout(ANSWER_DEADLINE, rx).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) => Err(self.lost(req, "the orchestrator link is down")),
                Err(_) => Err(self.lost(req, "the orchestrator did not answer")),
            }
        })
    }
}

/// A gateway for tests: a fixed answer per call, and the calls it saw.
#[cfg(test)]
pub(crate) struct FakeGateway {
    pub own: WireDaemonId,
    pub answers: Mutex<Vec<Result<PeerReply, PeerError>>>,
    pub seen: Mutex<Vec<PeerOp>>,
}

#[cfg(test)]
impl PeerGateway for FakeGateway {
    fn own_daemon(&self) -> &WireDaemonId {
        &self.own
    }

    fn call(
        &self,
        _identity: ProjectIdentity,
        call: PeerOp,
    ) -> BoxFuture<'_, Result<PeerReply, PeerError>> {
        self.seen.lock().unwrap().push(call);
        let answer = self.answers.lock().unwrap().remove(0);
        Box::pin(async move { answer })
    }
}
