//! Spec 2449 FR-007, FR-008 (M2): `start_capacity` over the real tool server. It is read-only and
//! open to any caller, and its `admit` and `reason` are the decision `create_session` and
//! `create_worktree` refuse by, from the same readings; it creates nothing.

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use micold_core::platform::mcp::peer::{PeerError, PeerOp, PeerReply};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_daemon::platform::mcp::peer::PeerGateway;
use serde_json::json;

use super::mcp_depth_limit::{set_session_config, Fixture, DEFAULT, IN_A};
use super::mcp_start_gate::{sample, BLOCK};
use super::mcp_support::host_config;

/// A daemon with room admits: the cap, the live counts and the free slots come from its cgroup.
#[tokio::test]
async fn a_daemon_with_room_reports_its_cap_and_admits() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&Some(sample(13824, 5000)));
    let out = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(out["mode"], "block", "{out}");
    assert_eq!(out["cap"], 3, "{out}");
    assert_eq!(out["live_workers"], 0, "{out}");
    assert_eq!(out["live_coordinators"], 0, "{out}");
    assert_eq!(out["free_workers"], 3, "{out}");
    assert_eq!(out["admit"], true, "{out}");
    assert_eq!(out["reason"], json!(null), "{out}");
}

/// A daemon short of memory does not admit, and its `reason` is the refusal's own text: the view
/// and the refusal never disagree. Asking creates no worktree.
#[tokio::test]
async fn the_view_agrees_with_a_refusal_and_creates_nothing() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&Some(sample(13824, 500)));
    let out = f.call(IN_A, "start_capacity", json!({})).await;
    assert_eq!(out["admit"], false, "{out}");
    let reason = out["reason"].as_str().unwrap_or_default().to_string();
    assert!(reason.contains("500 MiB"), "{out}");
    f.assert_nothing_of("s1");
    let refusal = f.refused(DEFAULT, "s1", json!({"prompt": "go"})).await;
    assert_eq!(refusal["code"], "no_capacity", "{refusal}");
    assert_eq!(
        refusal["message"],
        format!("no_capacity: {reason}"),
        "{refusal}"
    );
    f.assert_nothing_of("s1");
}

/// `start_capacity` with no setting, on a host whose one minute load is `load1`: the load is given,
/// since the default limit is the core count and the test host's own load may be above it (#2871).
async fn unset_view_at_load(load1: &str) -> serde_json::Value {
    let f = Fixture::unconfigured().await;
    f.state.set_config(host_config(""));
    f.state.memory().replace(&Some(sample(13824, 5000)));
    let dir = tempfile::tempdir().unwrap();
    let loadavg = dir.path().join("loadavg");
    std::fs::write(&loadavg, format!("{load1} 0.00 0.00 1/1 1\n")).unwrap();
    f.state.set_loadavg_path(loadavg);
    f.call(DEFAULT, "start_capacity", json!({})).await
}

/// Owner decision D7: with no setting the view reports the default mode, `warn`.
#[tokio::test]
async fn with_no_setting_the_view_reports_the_default_mode_warn() {
    let out = unset_view_at_load("0.00").await;
    assert_eq!(out["mode"], "warn", "{out}");
    assert_eq!(out["admit"], true, "{out}");
}

/// With no setting the load limit is the core count, and the view names the load above it.
#[tokio::test]
async fn with_no_setting_a_load_above_the_cores_is_not_admitted() {
    let out = unset_view_at_load("100000.00").await;
    assert_eq!(out["mode"], "warn", "{out}");
    assert_eq!(out["admit"], false, "{out}");
    let reason = out["reason"].as_str().unwrap_or_default();
    assert!(reason.starts_with("the load is 100000"), "{out}");
}

/// `warn` mode only changes what a start does: the view still says what the decision is.
#[tokio::test]
async fn warn_mode_reports_the_mode_and_the_verdict_a_start_would_get() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, "[session.start_gate]\nmode = \"warn\"\n");
    f.state.memory().replace(&Some(sample(13824, 500)));
    let out = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(out["mode"], "warn", "{out}");
    assert_eq!(out["admit"], false, "{out}");
    assert!(out["reason"].is_string(), "{out}");
}

/// No cgroup figures: no cap, and the view admits on what it can see.
#[tokio::test]
async fn without_a_cgroup_limit_the_cap_and_free_slots_are_null() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&None);
    let out = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(out["cap"], json!(null), "{out}");
    assert_eq!(out["free_workers"], json!(null), "{out}");
    assert_eq!(out["admit"], true, "{out}");
}

/// An orchestrator that answers every coordinator call with `answer`, or never without one, and
/// keeps what it was asked.
pub(crate) struct Answers {
    own: WireDaemonId,
    answer: Option<Result<String, CoordinatorCallError>>,
    pub(crate) asked: Mutex<Vec<(String, String)>>,
}

impl Answers {
    pub(crate) fn with(answer: Result<String, CoordinatorCallError>) -> Arc<Self> {
        Self::or_silence(Some(answer))
    }

    pub(crate) fn or_silence(answer: Option<Result<String, CoordinatorCallError>>) -> Arc<Self> {
        Arc::new(Self {
            own: WireDaemonId::new("d1").unwrap(),
            answer,
            asked: Mutex::default(),
        })
    }
}

impl PeerGateway for Answers {
    fn own_daemon(&self) -> &WireDaemonId {
        &self.own
    }

    fn call(
        &self,
        _identity: ProjectIdentity,
        _call: PeerOp,
    ) -> BoxFuture<'_, Result<PeerReply, PeerError>> {
        unreachable!("no other daemon is asked")
    }

    fn coordinator_call(
        &self,
        _session: String,
        tool: String,
        args: String,
    ) -> BoxFuture<'_, Result<String, CoordinatorCallError>> {
        self.asked.lock().unwrap().push((tool, args));
        let answer = self.answer.clone();
        Box::pin(async move {
            match answer {
                Some(answer) => answer,
                None => std::future::pending().await,
            }
        })
    }
}

/// #2816 FR-011: about a project a coordinator's question goes to the orchestrator and its answer
/// comes back as it is; without a project it is still this daemon's own room.
#[tokio::test]
async fn a_coordinators_question_about_a_project_is_the_orchestrators_to_answer() {
    let f = Fixture::with_a_coordinator().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&Some(sample(13824, 5000)));
    let verdict = json!({"admit":false,"reason":"access_missing","message":"no git author",
        "access":{"repositories":[{"repository":"app","token":"present"}],"author":"missing"}});
    let orchestrator = Answers::with(Ok(verdict.to_string()));
    f.state.set_peer_gateway(Some(orchestrator.clone()));

    let out = f
        .call(DEFAULT, "start_capacity", json!({"project":"app"}))
        .await;
    assert_eq!(out, verdict);
    let (tool, args) = orchestrator.asked.lock().unwrap().pop().unwrap();
    assert_eq!(tool, "start_capacity");
    let args: serde_json::Value = serde_json::from_str(&args).unwrap();
    assert_eq!(args, json!({"project":"app"}));

    let own = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(own["cap"], 3, "{own}");
    assert!(orchestrator.asked.lock().unwrap().is_empty());

    let refusal = CoordinatorCallError::new("project_not_assigned", "app is not selected");
    f.state.set_peer_gateway(Some(Answers::with(Err(refusal))));
    let error = f
        .err(DEFAULT, "start_capacity", json!({"project":"app"}))
        .await;
    assert_eq!(error["code"], "project_not_assigned", "{error}");
}

/// #2816 FR-011: a worker has no projects to ask about; the orchestrator is not asked.
#[tokio::test]
async fn a_worker_may_not_ask_about_a_project() {
    let f = Fixture::with_a_coordinator().await;
    let orchestrator = Answers::with(Ok("{}".into()));
    f.state.set_peer_gateway(Some(orchestrator.clone()));
    let error = f
        .err(IN_A, "start_capacity", json!({"project":"app"}))
        .await;
    assert_eq!(error["code"], "worker_queue", "{error}");
    assert!(orchestrator.asked.lock().unwrap().is_empty());
}

/// #3243: while an orchestrated daemon has no link, a coordinator's call that only the orchestrator
/// takes says that the link is missing, and does not ask to fix its arguments.
#[tokio::test]
async fn an_unlinked_coordinator_is_told_about_the_link_not_about_its_arguments() {
    let f = Fixture::with_a_coordinator().await;
    set_session_config(
        &f.state,
        "[orchestrator_link]\nenabled = true\nsocket = '/nonexistent/orchestrator.sock'\n",
    );
    // As the daemon's start does; nothing listens, so no link ever stands.
    let _link = micold_daemon::fleet::orchestrator_link::spawn_for(&f.state).expect("it dials");
    let args = json!({"ref":"app / worker"});

    let error = f.err(DEFAULT, "delete_worktree", args.clone()).await;
    assert_eq!(error["code"], "service_error", "{error}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains("linked to an orchestrator"), "{error}");

    // A worker's session has no such call: its arguments are what is wrong.
    let error = f.err(IN_A, "delete_worktree", args).await;
    assert_eq!(error["code"], "invalid_input", "{error}");
}
