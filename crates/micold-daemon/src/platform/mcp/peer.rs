//! The caller side of peer calls (feature 1727, contracts/peer.md): a [`PeerGateway`] asks the
//! orchestrator on this daemon's link to reach the other daemons of the caller's project. It exists
//! only while the link is up and its orchestrator listed `mcp-peer/1` (FR-009, research R8).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::BoxFuture;
use micold_core::platform::mcp::errors::ErrorCategory;
use micold_core::platform::mcp::peer::{
    PeerError, PeerOp, PeerReply, CREATE_DEADLINE, WORKTREE_DEADLINE,
};
use micold_core::platform::mcp::tools::ISSUE_TOOLS;
use micold_core::platform::protocol::messages::ClientMsg;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::platform::protocol::routing::{control_payload, WireDaemonId};
use micold_core::workspaces::project_identity::ProjectIdentity;
use tokio::sync::{mpsc, oneshot};

use crate::trackers::github_http;

/// The longest a call waits for the orchestrator's answer: more than its own deadlines (15 s).
const ANSWER_DEADLINE: Duration = Duration::from_secs(20);

/// The coordinator's calls that check a project's access with GitHub, two of them to start a worker.
const START_TOOLS: [&str; 3] = ["start_task", "create_worktree", "start_capacity"];

/// The longest one of [`START_TOOLS`] waits: more than a start may take, which asks GitHub, creates
/// a worktree and starts a session (#2816). A start answered as failed must not go on. The end of
/// the link ends the wait at once ([`LinkGateway::link_ended`]).
const START_DEADLINE: Duration = Duration::from_secs(
    github_http::TIMEOUT.as_secs() + WORKTREE_DEADLINE.as_secs() + CREATE_DEADLINE.as_secs() + 30,
);

/// The longest one of the issue tools waits (#2816): a list of many pages, or a read and a write,
/// for each of which GitHub may take its whole limit.
const ISSUE_DEADLINE: Duration = Duration::from_secs(github_http::TIMEOUT.as_secs() * 4);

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
            Err(CoordinatorCallError::new(
                "internal",
                "this orchestrator does not serve coordinator calls",
            ))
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
    ended: AtomicBool,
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
            ended: AtomicBool::new(false),
        })
    }

    /// The link is gone: no answer can come any more, so every call in flight ends now.
    pub fn link_ended(&self) {
        // Set before the calls are dropped: one that joins them later finds it set.
        self.ended.store(true, Ordering::SeqCst);
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.coordinator_pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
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
        CoordinatorCallError::new(NO_ANSWER, why)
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
        let deadline = if START_TOOLS.contains(&tool.as_str()) {
            START_DEADLINE
        } else if ISSUE_TOOLS.contains(&tool.as_str()) {
            ISSUE_DEADLINE
        } else {
            ANSWER_DEADLINE
        };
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
            if self.ended.load(Ordering::SeqCst) || self.out.send(Bytes::from(frame)).await.is_err()
            {
                return Err(self.coordinator_lost(req, "the orchestrator link is down"));
            }
            match tokio::time::timeout(deadline, rx).await {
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
            if self.ended.load(Ordering::SeqCst) || self.out.send(Bytes::from(frame)).await.is_err()
            {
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
    use micold_core::platform::protocol::envelope::HEADER_LEN;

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

    /// A gateway, its frames, and a `start_task` in flight on it whose frame has left.
    async fn started() -> (
        Arc<LinkGateway>,
        mpsc::Receiver<Bytes>,
        tokio::task::JoinHandle<Result<String, CoordinatorCallError>>,
    ) {
        let (out, mut frames) = mpsc::channel(4);
        let gateway = LinkGateway::new(WireDaemonId::new("d1").unwrap(), out);
        let g = Arc::clone(&gateway);
        let call = tokio::spawn(async move {
            g.coordinator_call("s1".into(), "start_task".into(), "{}".into())
                .await
        });
        frames.recv().await.unwrap();
        (gateway, frames, call)
    }

    /// #2816: GitHub answers nothing for its whole limit and the start still takes its time: the
    /// coordinator hears of the worker, not of a failure.
    #[tokio::test(start_paused = true)]
    async fn a_start_that_waited_for_github_is_answered() {
        let (gateway, _frames, call) = started().await;
        tokio::time::sleep(github_http::TIMEOUT + WORKTREE_DEADLINE).await;
        gateway.coordinator_answered(1, Ok("started".into()));
        assert_eq!(call.await.unwrap().unwrap(), "started");
    }

    /// GitHub may take its whole limit for each request of an issue tool (#2816).
    #[tokio::test(start_paused = true)]
    async fn an_issue_tool_waits_for_githubs_answer() {
        for tool in ISSUE_TOOLS {
            let (out, mut frames) = mpsc::channel(4);
            let gateway = LinkGateway::new(WireDaemonId::new("d1").unwrap(), out);
            let g = Arc::clone(&gateway);
            let call = tokio::spawn(async move {
                g.coordinator_call("s1".into(), tool.into(), "{}".into())
                    .await
            });
            frames.recv().await.unwrap();
            tokio::time::sleep(github_http::TIMEOUT * 2).await;
            gateway.coordinator_answered(1, Ok("done".into()));
            assert_eq!(call.await.unwrap().unwrap(), "done", "{tool}");
        }
    }

    /// The long wait is for a start only: any other call ends after 20 s.
    #[tokio::test(start_paused = true)]
    async fn a_call_that_starts_nothing_waits_no_longer_than_before() {
        let (out, _frames) = mpsc::channel(4);
        let gateway = LinkGateway::new(WireDaemonId::new("d1").unwrap(), out);
        let before = tokio::time::Instant::now();
        let call = gateway.coordinator_call("s1".into(), "start_session".into(), "{}".into());
        assert_eq!(call.await.unwrap_err().code, NO_ANSWER);
        assert_eq!(before.elapsed(), ANSWER_DEADLINE);
    }

    /// A link that ends ends a start's long wait, and a call after that.
    #[tokio::test(start_paused = true)]
    async fn the_end_of_the_link_ends_the_calls_in_flight() {
        let (gateway, _frames, call) = started().await;
        let before = tokio::time::Instant::now();
        gateway.link_ended();
        let lost = call.await.unwrap().unwrap_err();
        assert_eq!(lost.message, "the orchestrator link is down");
        let late = gateway.coordinator_call("s1".into(), "list_queue".into(), "{}".into());
        assert_eq!(
            late.await.unwrap_err().message,
            "the orchestrator link is down"
        );
        assert_eq!(before.elapsed(), Duration::ZERO);
    }
}
