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
use micold_core::protocol::messages::CoordinatorCallError;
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

    /// A coordinator session's call of `tool` with JSON `args`, served by the orchestrator
    /// (#2778 M2); the result is JSON text.
    fn coordinator_call(
        &self,
        _session: String,
        _tool: String,
        _args: String,
    ) -> BoxFuture<'_, Result<String, CoordinatorCallError>> {
        Box::pin(async {
            Err(CoordinatorCallError {
                code: "internal".to_owned(),
                message: "this orchestrator does not serve coordinator calls".to_owned(),
            })
        })
    }
}

/// The code of a coordinator call the orchestrator gave no answer to; it never sends this one.
pub(crate) const NO_ANSWER: &str = "no_answer";

type CoordinatorPending =
    Mutex<HashMap<u64, oneshot::Sender<Result<String, CoordinatorCallError>>>>;

type Pending = Mutex<HashMap<u64, oneshot::Sender<Result<PeerReply, PeerError>>>>;

/// The gateway over one orchestrator link: requests leave on the link's outbound queue, answers
/// come back through [`LinkGateway::answered`].
pub struct LinkGateway {
    own: WireDaemonId,
    out: mpsc::Sender<Bytes>,
    next: AtomicU64,
    pending: Pending,
    coordinator_pending: CoordinatorPending,
}

impl LinkGateway {
    /// A gateway writing to `out`.
    pub fn new(own: WireDaemonId, out: mpsc::Sender<Bytes>) -> Arc<Self> {
        Arc::new(Self {
            own,
            out,
            next: AtomicU64::new(1),
            pending: Mutex::new(HashMap::new()),
            coordinator_pending: Mutex::new(HashMap::new()),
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

    /// The orchestrator's `CoordinatorAnswer` to request `req`.
    pub fn coordinator_answered(&self, req: u64, result: Result<String, CoordinatorCallError>) {
        let waiting = self
            .coordinator_pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&req);
        if let Some(waiting) = waiting {
            let _ = waiting.send(result);
        }
    }

    fn coordinator_lost(&self, req: u64, why: &str) -> CoordinatorCallError {
        self.coordinator_pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&req);
        CoordinatorCallError {
            code: NO_ANSWER.to_owned(),
            message: why.to_owned(),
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

    fn coordinator_call(
        &self,
        session: String,
        tool: String,
        args: String,
    ) -> BoxFuture<'_, Result<String, CoordinatorCallError>> {
        Box::pin(async move {
            let req = self.next.fetch_add(1, Ordering::Relaxed);
            let (tx, rx) = oneshot::channel();
            self.coordinator_pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(req, tx);
            let frame = control_payload(&ClientMsg::CoordinatorCall {
                req,
                session,
                tool,
                args,
            })
            .map_err(|_| self.coordinator_lost(req, "the call could not be encoded"))?;
            if self.out.send(Bytes::from(frame)).await.is_err() {
                return Err(self.coordinator_lost(req, "the orchestrator link is down"));
            }
            match tokio::time::timeout(ANSWER_DEADLINE, rx).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) => Err(self.coordinator_lost(req, "the orchestrator link is down")),
                Err(_) => Err(self.coordinator_lost(req, "the orchestrator did not answer")),
            }
        })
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

#[cfg(test)]
mod coordinator_tests {
    use super::*;
    use micold_core::protocol::envelope::HEADER_LEN;

    /// A coordinator call leaves as a `CoordinatorCall` frame and returns the matching answer.
    #[tokio::test]
    async fn a_coordinator_call_waits_for_its_answer() {
        let (out, mut frames) = mpsc::channel(4);
        let gateway = LinkGateway::new(WireDaemonId::new("d1").unwrap(), out);
        let g = Arc::clone(&gateway);
        let call = tokio::spawn(async move {
            g.coordinator_call("s1".into(), "create_worktree".into(), "{}".into())
                .await
        });
        let frame = frames.recv().await.unwrap();
        let Ok(ClientMsg::CoordinatorCall {
            req, session, tool, ..
        }) = serde_json::from_slice(&frame[HEADER_LEN..])
        else {
            panic!("not a CoordinatorCall")
        };
        assert_eq!((session.as_str(), tool.as_str()), ("s1", "create_worktree"));
        gateway.coordinator_answered(req, Ok("{\"ref\":\"a / b\"}".into()));
        assert_eq!(call.await.unwrap().unwrap(), "{\"ref\":\"a / b\"}");
    }
}
