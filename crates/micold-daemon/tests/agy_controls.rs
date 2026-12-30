//! #2740 M2 T014, T016, T020 — controls and permissions of an ACP session, in process against the
//! hand-written fake agent (`tests/fixtures/fake-agy/agy`, **unverified until T001**): cancel keeps
//! the process, a concurrent prompt steers, setters go out only when advertised and a Claude-shaped
//! request never reaches an ACP agent, a permission request reaches its handler and each verdict
//! replies with the option of its kind, a handshake the agent never answers cannot hold an interrupt.
// unix-only: the fake `agy` is a `#!/bin/sh` script put on `PATH`.
#![cfg(unix)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::sessions::session::PermissionMode;
use micold_core::sessions::structured::acp::PermissionVerdict;
use micold_core::sessions::structured::model::{ModelChoice, ModelName};
use micold_core::sessions::structured::permission::PromptCall;
use micold_core::sessions::structured::{NoticeKind, StructuredEvent, TurnId};
use micold_daemon::sessions::structured::{ControlFailed, PermissionHandler};

use super::agy_structured::{count, Run};

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

fn is_cancelled_error(e: &StructuredEvent) -> bool {
    matches!(e, StructuredEvent::Result { subtype, is_error: true, .. } if subtype == "cancelled")
}

#[test]
fn cancel_ends_the_turn_as_an_error_result_and_keeps_the_process() {
    let run = Run::start(&[], None);
    run.say_in_turn("slow one");
    run.until("the turn to start", |events| {
        events
            .iter()
            .any(|e| matches!(e, StructuredEvent::StreamDelta { .. }))
    });
    assert_eq!(run.interrupt(), Some(true));
    run.until("the cancelled result", |events| {
        events.iter().any(is_cancelled_error)
    });
    assert!(run.session.is_alive());
    run.say("again");
    run.results(2);
    assert_eq!(count(&run.methods(), "session/cancel"), 1);
    assert_eq!(count(&run.methods(), "session/new"), 1);
}

#[test]
fn a_message_during_a_turn_is_a_concurrent_prompt_that_steers_and_ends_one_turn() {
    let run = Run::start(&[], None);
    run.say_in_turn("slow one");
    run.until("the turn to start", |events| {
        events
            .iter()
            .any(|e| matches!(e, StructuredEvent::StreamDelta { .. }))
    });
    run.say("steer it");
    run.results(1);
    assert_eq!(count(&run.methods(), "session/prompt"), 2);
    assert_eq!(count(&run.methods(), "session/cancel"), 0);
    assert!(
        run.texts().contains(&"steered".to_string()),
        "{:?}",
        run.texts()
    );
    assert!(
        !run.events().iter().any(is_cancelled_error),
        "the superseded prompt ends no turn"
    );
    assert_eq!(run.notices(NoticeKind::Steered).len(), 1);
}

#[test]
fn a_mode_change_is_sent_only_when_the_agent_advertised_it() {
    let advertised = Run::start(&[("FAKE_AGY_MODES", "1")], None);
    advertised.say("hello");
    advertised.results(1);
    block_on(
        advertised
            .session
            .set_permission_mode(PermissionMode::Bypass),
    )
    .unwrap();
    assert!(advertised
        .log_text()
        .contains(r#""method":"session/set_mode""#));
    assert!(advertised.log_text().contains(r#""modeId":"bypass""#));

    let silent = Run::start(&[], None);
    silent.say("hello");
    silent.results(1);
    block_on(silent.session.set_permission_mode(PermissionMode::Bypass)).unwrap();
    assert_eq!(count(&silent.methods(), "session/set_mode"), 0);
    assert_eq!(count(&silent.methods(), "session/set_config_option"), 0);
}

#[test]
fn a_model_change_uses_the_fallback_setter_only_for_an_advertised_model_and_effort_has_none() {
    let model = |name: &str| ModelChoice::Named(ModelName::parse(name).unwrap());
    let run = Run::start(&[("FAKE_AGY_MODELS", "1")], None);
    run.say("hello");
    run.results(1);
    let (request, answer) = run.session.ask_model(&model("fake-model-2")).unwrap();
    block_on(run.session.model_answer(&request, answer)).unwrap();
    assert!(run.log_text().contains(r#""modelId":"fake-model-2""#));
    assert!(matches!(
        run.session.ask_model(&model("unlisted")),
        Err(ControlFailed::Unsupported)
    ));
    assert!(matches!(
        run.session.ask_effort(
            &micold_core::sessions::structured::effort::EffortChoice::Default,
            None
        ),
        Err(ControlFailed::Unsupported)
    ));
}

#[test]
fn deferred_model_and_effort_are_never_written_to_an_acp_agent_in_claudes_shape() {
    let run = Run::start(&[], None);
    run.say("hello");
    run.results(1);
    run.session
        .defer_model(ModelChoice::Named(ModelName::parse("some-model").unwrap()));
    run.session.defer_effort_level(Some(
        micold_core::sessions::structured::effort::EffortLevel::parse("high").unwrap(),
    ));
    run.session.flush_deferred();
    run.say("again");
    run.results(2);
    assert!(
        !run.log_text().contains("control_request"),
        "{}",
        run.log_text()
    );
}

#[test]
fn an_interrupt_during_a_handshake_the_agent_never_answers_ends_the_process_after_the_grace() {
    let run = Run::start(&[("FAKE_AGY_SILENT_INIT", "1")], None);
    run.say_in_turn("hello");
    assert!(run.session.handshake_open());
    assert_eq!(run.interrupt(), Some(true));
    run.session
        .watch_stalled_interrupt_after(TurnId(1), Duration::from_millis(200));
    run.until("the process to end with the turn", |events| {
        events
            .iter()
            .any(|e| matches!(e, StructuredEvent::TurnEndedWithoutResult))
    });
    assert_eq!(count(&run.methods(), "session/prompt"), 0);
}

/// A handler that keeps each request for the test to answer.
type Asked = Arc<Mutex<Vec<(PromptCall, Box<dyn FnOnce(PermissionVerdict) + Send>)>>>;

fn collecting() -> (Asked, PermissionHandler) {
    let asked: Asked = Arc::default();
    let sink = Arc::clone(&asked);
    let handler: PermissionHandler =
        Arc::new(move |call, reply| sink.lock().unwrap().push((call, reply)));
    (asked, handler)
}

fn answer_when_asked(run: &Run, asked: &Asked, verdict: PermissionVerdict) {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let (call, reply) = loop {
        if let Some(entry) = asked.lock().unwrap().pop() {
            break entry;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no permission request"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(call.tool_name, "Run ls");
    assert_eq!(
        call.input.get("command").and_then(|v| v.as_str()),
        Some("ls")
    );
    assert_eq!(call.tool_use_id.as_deref(), Some("call-p"));
    reply(verdict);
    run.results(1);
}

#[test]
fn each_verdict_replies_with_the_option_of_its_kind() {
    for (verdict, option) in [
        (PermissionVerdict::Allow, r#""optionId":"allow-once""#),
        (
            PermissionVerdict::AllowAlways,
            r#""optionId":"allow-always""#,
        ),
        (PermissionVerdict::Deny, r#""optionId":"reject-once""#),
    ] {
        let (asked, handler) = collecting();
        let run = Run::start_with(&[], None, Some(handler));
        run.say("permit me");
        answer_when_asked(&run, &asked, verdict);
        assert!(
            run.log_text().contains(option),
            "{verdict:?}: {}",
            run.log_text()
        );
        assert!(run.log_text().contains(r#""outcome":"selected""#));
        assert!(
            run.notices(NoticeKind::Info).is_empty(),
            "no decline notice"
        );
    }
}

#[test]
fn a_cancelled_verdict_replies_cancelled_never_an_option() {
    let (asked, handler) = collecting();
    let run = Run::start_with(&[], None, Some(handler));
    run.say("permit me");
    answer_when_asked(&run, &asked, PermissionVerdict::Cancelled);
    assert!(run
        .log_text()
        .contains(r#""outcome":{"outcome":"cancelled"}"#));
    assert_eq!(run.texts(), ["not permitted"]);
}

mod prompts {
    //! The daemon side of a permission request: the registry, Bypass and the turn's end.

    use std::sync::Arc;

    use micold_core::platform::protocol::messages::{PromptChoice, WithdrawReason};
    use micold_core::sessions::session::{PermissionMode, SessionLocation};
    use micold_core::sessions::structured::acp::PermissionVerdict;
    use micold_core::sessions::structured::permission::PromptCall;
    use micold_daemon::platform::state::DaemonState;
    use micold_daemon::sessions::permission::serve_acp;
    use tokio::sync::oneshot;

    use crate::mcp::state_over;
    use crate::structured_support::structured_session;

    struct Fixture {
        state: Arc<DaemonState>,
        session: micold_core::sessions::session::SessionId,
        _dirs: (tempfile::TempDir, tempfile::TempDir),
    }

    fn fixture(mode: PermissionMode) -> Fixture {
        let (project, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut session = structured_session(SessionLocation::Default);
        session.permission_mode = mode;
        let id = session.id;
        let state = state_over(
            vec![(project.path().to_path_buf(), true, vec![session])],
            store.path(),
        );
        Fixture {
            state,
            session: id,
            _dirs: (project, store),
        }
    }

    type Reply = Box<dyn FnOnce(PermissionVerdict) + Send>;

    fn ask() -> (PromptCall, Reply, oneshot::Receiver<PermissionVerdict>) {
        let (tx, rx) = oneshot::channel();
        let call = PromptCall {
            tool_name: "Run ls".into(),
            input: serde_json::Map::from_iter([("command".to_string(), "ls".into())]),
            tool_use_id: Some("call-p".into()),
        };
        let reply: Reply = Box::new(move |verdict| {
            let _ = tx.send(verdict);
        });
        (call, reply, rx)
    }

    async fn pending(f: &Fixture) -> micold_core::platform::protocol::messages::PromptId {
        for _ in 0..500 {
            if let Some(
                micold_core::platform::protocol::messages::DaemonMsg::PermissionRequested {
                    request,
                },
            ) = f.state.prompt_replay().into_iter().next()
            {
                return request.id;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("no request opened");
    }

    #[tokio::test]
    async fn bypass_allows_once_and_shows_no_prompt() {
        let f = fixture(PermissionMode::Bypass);
        let (call, reply, rx) = ask();
        serve_acp(&f.state, f.session, call, reply).await;
        assert_eq!(rx.await.unwrap(), PermissionVerdict::Allow);
        assert!(f.state.prompt_replay().is_empty());
    }

    #[tokio::test]
    async fn auto_and_default_open_a_prompt_and_each_decision_maps_to_its_verdict() {
        for mode in [PermissionMode::Default, PermissionMode::Auto] {
            for (choice, want) in [
                (PromptChoice::Allow, PermissionVerdict::Allow),
                (PromptChoice::AlwaysAllow, PermissionVerdict::AllowAlways),
                (
                    PromptChoice::Deny { message: None },
                    PermissionVerdict::Deny,
                ),
            ] {
                let f = fixture(mode);
                let (call, reply, rx) = ask();
                let (state, session) = (Arc::clone(&f.state), f.session);
                let served =
                    tokio::spawn(async move { serve_acp(&state, session, call, reply).await });
                let id = pending(&f).await;
                f.state.decide_prompt(f.session, id, &choice).unwrap();
                served.await.unwrap();
                assert_eq!(rx.await.unwrap(), want, "{mode:?} {choice:?}");
            }
        }
    }

    #[tokio::test]
    async fn an_always_allow_answers_the_next_identical_request_without_a_prompt() {
        let f = fixture(PermissionMode::Default);
        let (call, reply, rx) = ask();
        let (state, session) = (Arc::clone(&f.state), f.session);
        let served = tokio::spawn(async move { serve_acp(&state, session, call, reply).await });
        let id = pending(&f).await;
        f.state
            .decide_prompt(f.session, id, &PromptChoice::AlwaysAllow)
            .unwrap();
        served.await.unwrap();
        rx.await.unwrap();
        let (call, reply, rx) = ask();
        serve_acp(&f.state, f.session, call, reply).await;
        assert_eq!(rx.await.unwrap(), PermissionVerdict::Allow);
        assert!(f.state.prompt_replay().is_empty());
    }

    #[tokio::test]
    async fn the_turns_end_withdraws_the_prompt_and_replies_cancelled() {
        let f = fixture(PermissionMode::Default);
        let (call, reply, rx) = ask();
        let (state, session) = (Arc::clone(&f.state), f.session);
        let served = tokio::spawn(async move { serve_acp(&state, session, call, reply).await });
        pending(&f).await;
        f.state
            .prompt_endings()
            .end(f.session, WithdrawReason::TurnEnded);
        served.await.unwrap();
        assert_eq!(rx.await.unwrap(), PermissionVerdict::Cancelled);
        assert!(f.state.prompt_replay().is_empty());
    }
}
