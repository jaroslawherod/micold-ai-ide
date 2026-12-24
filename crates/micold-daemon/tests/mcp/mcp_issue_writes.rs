//! #2816 (contracts/mcp-tools.md, *When a write asks the user*): `create_issue` and
//! `comment_on_issue` on the daemon's side. The orchestrator says whether a write asks; the daemon
//! shows every window the orchestrator's draft, and sends that draft once a user allowed it.

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use micold_core::platform::mcp::errors::{ConfirmOutcomeKind, ErrorCategory, OpError};
use micold_core::platform::mcp::peer::{PeerError, PeerOp, PeerReply};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ConfirmOperation, CoordinatorCallError, DaemonMsg, IssueDraft,
};
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_core::sessions::session::{AiCli, TerminalMode};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_daemon::platform::mcp::peer::PeerGateway;
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::mcp_support::{fake_window, session, sid, state_over};

type Answer = Result<Value, CoordinatorCallError>;

/// An orchestrator that answers each call with the next of `answers` and keeps what it was asked.
struct Scripted {
    own: WireDaemonId,
    answers: Mutex<Vec<Answer>>,
    seen: Mutex<Vec<(String, Value)>>,
    /// The writes whose answer the daemon said that it has.
    heard: Mutex<Vec<Value>>,
}

impl PeerGateway for Scripted {
    fn own_daemon(&self) -> &WireDaemonId {
        &self.own
    }

    fn call(&self, _: ProjectIdentity, _: PeerOp) -> BoxFuture<'_, Result<PeerReply, PeerError>> {
        unreachable!("no peer is asked")
    }

    fn coordinator_call(
        &self,
        session: String,
        tool: String,
        args: String,
    ) -> BoxFuture<'_, Result<String, CoordinatorCallError>> {
        assert_eq!(session, sid(1).0.to_string());
        let args: Value = serde_json::from_str(&args).unwrap();
        if args["heard"] == true {
            self.heard.lock().unwrap().push(args);
            return Box::pin(async { Ok("{}".to_owned()) });
        }
        self.seen.lock().unwrap().push((tool, args));
        let answer = self.answers.lock().unwrap().remove(0);
        Box::pin(async move { answer.map(|value| value.to_string()) })
    }
}

type Window = tokio::sync::mpsc::UnboundedReceiver<Frame<DaemonMsg>>;

struct World {
    state: Arc<DaemonState>,
    gateway: Arc<Scripted>,
    _dirs: [tempfile::TempDir; 2],
}

fn world(answers: Vec<Answer>) -> World {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let one = session(sid(1), None, TerminalMode::AiCli, AiCli::ClaudeCode);
    let state = state_over(
        vec![(project.path().to_path_buf(), false, vec![one])],
        store.path(),
    );
    let gateway = Arc::new(Scripted {
        own: WireDaemonId::new("d1").unwrap(),
        answers: Mutex::new(answers),
        seen: Mutex::default(),
        heard: Mutex::default(),
    });
    state.set_peer_gateway(Some(gateway.clone()));
    World {
        state,
        gateway,
        _dirs: [project, store],
    }
}

impl World {
    async fn call(&self, tool: &str, args: &Value) -> Result<Value, OpError> {
        let hangup = CancellationToken::new();
        let state = Arc::clone(&self.state);
        micold_daemon::platform::mcp::tools::call(
            state,
            sid(1),
            tool.to_owned(),
            args.clone(),
            hangup,
        )
        .await
        .0
    }

    /// The call with a window that answers its first prompt: the result, and what it was shown.
    async fn answered(
        &self,
        tool: &str,
        args: &Value,
        allow: bool,
    ) -> (Result<Value, OpError>, DaemonMsg) {
        let mut window = fake_window(&self.state);
        let (result, shown) = tokio::join!(self.call(tool, args), async {
            let (id, prompt) = prompt(&mut window).await;
            self.state.answer_confirmation(id, allow);
            prompt
        });
        (result, shown)
    }

    /// What the orchestrator was asked since the last look.
    fn seen(&self) -> Vec<(String, Value)> {
        self.gateway.seen.lock().unwrap().split_off(0)
    }
}

async fn prompt(window: &mut Window) -> (u64, DaemonMsg) {
    loop {
        let next = tokio::time::timeout(std::time::Duration::from_secs(20), window.recv());
        let frame = next.await.expect("a prompt").expect("an open window");
        if let Frame::Control(msg @ DaemonMsg::ConfirmationRequested { id, .. }) = &frame {
            return (*id, msg.clone());
        }
    }
}

fn withdrawn(window: &mut Window) -> bool {
    std::iter::from_fn(|| window.try_recv().ok())
        .any(|f| matches!(f, Frame::Control(DaemonMsg::ConfirmationWithdrawn { .. })))
}

fn filing() -> Value {
    json!({"project":"app","title":"Broken","body":"with token abc"})
}

/// The orchestrator's draft, in which it masked a token.
fn confirm(number: Option<u64>, body: &str) -> Answer {
    Ok(json!({"confirm":{"repository":"acme/app","number":number,"title":"Broken","body":body}}))
}

fn filed() -> Answer {
    Ok(json!({"repository":"app","number":41,"url":"u"}))
}

fn with(args: &Value, more: &Value) -> Value {
    let mut args = args.clone();
    for (key, value) in more.as_object().unwrap() {
        args[key] = value.clone();
    }
    args
}

fn outcome(result: &Result<Value, OpError>) -> (ConfirmOutcomeKind, Option<u64>) {
    let failed = result.as_ref().unwrap_err().confirmation.as_ref();
    let failed = failed.expect("a confirmation's failure");
    (failed.outcome, failed.id)
}

#[tokio::test]
async fn an_allowed_draft_is_shown_in_full_and_sent_as_it_was_shown() {
    let w = world(vec![confirm(None, "with token ***"), filed()]);
    let (result, shown) = w.answered("create_issue", &filing(), true).await;
    assert_eq!(result.unwrap()["number"], 41);
    let DaemonMsg::ConfirmationRequested {
        operation, issue, ..
    } = shown
    else {
        unreachable!()
    };
    assert_eq!(operation, ConfirmOperation::CreateIssue);
    let draft = IssueDraft {
        repository: "acme/app".into(),
        number: None,
        title: "Broken".into(),
        body: "with token ***".into(),
    };
    assert_eq!(issue, Some(draft));
    let sent = with(&filing(), &json!({"allowed":true,"body":"with token ***"}));
    assert_eq!(
        w.seen(),
        [
            ("create_issue".to_owned(), filing()),
            ("create_issue".to_owned(), sent)
        ]
    );

    // A comment: the prompt names the issue, whose title is not among what is sent.
    let w = world(vec![confirm(Some(7), "Me too"), filed()]);
    let args = json!({"project":"app","number":7,"body":"Me too"});
    let (result, shown) = w.answered("comment_on_issue", &args, true).await;
    result.unwrap();
    let DaemonMsg::ConfirmationRequested {
        operation, issue, ..
    } = shown
    else {
        unreachable!()
    };
    assert_eq!(operation, ConfirmOperation::CommentOnIssue);
    let issue = issue.unwrap();
    assert_eq!((issue.number, issue.title.as_str()), (Some(7), "Broken"));
    assert_eq!(w.seen()[1].1, with(&args, &json!({"allowed":true})));
}

#[tokio::test]
async fn nothing_is_sent_without_an_allow_and_nobody_is_asked_without_need() {
    let w = world(vec![confirm(None, "b"), confirm(None, "b"), filed()]);
    let (result, _) = w.answered("create_issue", &filing(), false).await;
    assert_eq!(outcome(&result).0, ConfirmOutcomeKind::Declined);
    assert_eq!(w.seen().len(), 1);

    // An allow the orchestrator remembers: no prompt.
    let mut window = fake_window(&w.state);
    drop(w.gateway.answers.lock().unwrap().remove(0));
    w.call("create_issue", &filing()).await.unwrap();
    assert!(std::iter::from_fn(|| window.try_recv().ok())
        .all(|f| !matches!(f, Frame::Control(DaemonMsg::ConfirmationRequested { .. }))));

    let w = world(vec![confirm(None, "b")]);
    let result = w.call("create_issue", &filing()).await;
    assert_eq!(outcome(&result).0, ConfirmOutcomeKind::NoWindow);
    assert_eq!(w.seen().len(), 1);
}

#[tokio::test]
async fn an_agent_cannot_say_that_the_user_allowed_it() {
    let w = world(vec![]);
    for word in ["allowed", "unanswered", "heard"] {
        let claimed = with(&filing(), &json!({ word: true }));
        let refused = w.call("create_issue", &claimed).await.unwrap_err();
        assert_eq!(refused.category, ErrorCategory::InvalidInput);
    }
    assert!(w.seen().is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_answer_after_the_minute_counts_when_the_call_comes_again_with_its_id() {
    let w = world(vec![
        confirm(None, "with token abc"),
        confirm(None, "with token abc"),
        filed(),
    ]);
    let mut window = fake_window(&w.state);
    let pending = w.call("create_issue", &filing()).await;
    let (kind, id) = outcome(&pending);
    assert_eq!(kind, ConfirmOutcomeKind::Pending);
    let id = id.unwrap();
    let again = with(&filing(), &json!({ "confirmation_id": id }));
    // Another text is another call.
    let changed = with(&again, &json!({"body":"changed"}));
    let refused = w.call("create_issue", &changed).await.unwrap_err();
    assert_eq!(refused.category, ErrorCategory::InvalidInput);
    assert_eq!(w.seen().len(), 1);
    w.state.answer_confirmation(id, true);
    assert!(withdrawn(&mut window));
    assert_eq!(w.call("create_issue", &again).await.unwrap()["number"], 41);
    assert_eq!(w.seen()[1].1["allowed"], true);
    assert_eq!(
        outcome(&w.call("create_issue", &again).await).0,
        ConfirmOutcomeKind::Expired,
        "used once"
    );
}

/// Another draft was allowed while this one waited, or after it was declined: each is asked about
/// until the user answered it, whatever the orchestrator would let through by now.
#[tokio::test(start_paused = true)]
async fn a_draft_shown_to_the_user_is_sent_on_its_own_allow_only() {
    let asks = |w: &World| w.seen()[0].1["unanswered"] == true;
    let w = world(vec![
        confirm(None, "b"),
        confirm(None, "b"),
        confirm(None, "b"),
    ]);
    let mut window = fake_window(&w.state);
    let (_, id) = outcome(&w.call("create_issue", &filing()).await);
    prompt(&mut window).await;
    w.seen();
    let again = with(&filing(), &json!({ "confirmation_id": id }));
    let result = w.call("create_issue", &again).await;
    assert_eq!(outcome(&result).0, ConfirmOutcomeKind::Pending);
    assert!(asks(&w), "with its id");
    w.state.answer_confirmation(id.unwrap(), false);
    let result = w.call("create_issue", &again).await;
    assert_eq!(outcome(&result).0, ConfirmOutcomeKind::Declined);
    assert!(w.seen().is_empty(), "a declined one is not sent at all");
    let result = w.call("create_issue", &filing()).await;
    assert_eq!(outcome(&result).0, ConfirmOutcomeKind::Pending);
    assert!(asks(&w), "without its id, once declined");
}

/// FR-023: the orchestrator forgets that it wrote something once the daemon has the answer.
#[tokio::test]
async fn the_daemon_says_that_it_has_the_answer_to_a_write() {
    let w = world(vec![filed(), confirm(None, "with token ***"), filed()]);
    w.call("create_issue", &filing()).await.unwrap();
    let heard = || w.gateway.heard.lock().unwrap().split_off(0);
    assert_eq!(heard(), [with(&filing(), &json!({"heard":true}))]);
    let (result, _) = w.answered("create_issue", &filing(), true).await;
    result.unwrap();
    let sent = json!({"heard":true,"body":"with token ***"});
    let heard = heard();
    assert_eq!(heard.len(), 1, "a draft is no answer: {heard:?}");
    assert_eq!(heard[0]["body"], sent["body"]);
    assert_eq!(heard[0]["heard"], true);
}

#[tokio::test]
async fn a_write_the_orchestrator_does_not_answer_is_unknown_and_says_so_when_it_comes_again() {
    let lost = || {
        let why = "the orchestrator link is down";
        Err(CoordinatorCallError::new("no_answer", why))
    };
    let refused = || Err(CoordinatorCallError::new("github_refused", "Not Found"));
    let w = world(vec![lost(), refused(), filed(), filed()]);
    let unknown = w.call("create_issue", &filing()).await.unwrap_err();
    assert_eq!(unknown.code, Some("issue_unknown"));
    let refused = w.call("create_issue", &filing()).await.unwrap_err();
    assert_eq!(refused.code, Some("github_refused"));
    w.call("create_issue", &filing()).await.unwrap();
    w.call("create_issue", &filing()).await.unwrap();
    let said: Vec<bool> = w
        .seen()
        .iter()
        .map(|(_, a)| a["unanswered"] == true)
        .collect();
    assert_eq!(said, [false, true, true, false]);
}
