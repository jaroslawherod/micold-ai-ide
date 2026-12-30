//! #2740 T010 — in-process e2e of the generic ACP backend, run against the hand-written fake agent
//! `tests/fixtures/fake-agy/agy` (**unverified until T001**, see its README): turns, the session
//! lifecycle (`session/new`, `session/load` only when advertised, replay suppressed, the `-32002`
//! fallback), a crash, a signed-out agent and two sessions at once.
// unix-only: the fake `agy` is a `#!/bin/sh` script put on `PATH`.
#![cfg(unix)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use micold_core::sessions::session::{AiCli, KindRefusal, SessionId, SessionKind};
use micold_core::sessions::structured::model::ModelChoice;
use micold_core::sessions::structured::{
    ContentBlock, Message, NoticeKind, StructuredEvent, TurnId,
};
use micold_core::sessions::terminal::{LaunchMode, LaunchSpec};
use micold_daemon::sessions::structured::{PermissionHandler, StructuredSession};
use uuid::Uuid;

/// A `PATH` directory holding the fake as `agy`, first on `PATH` for the whole test process.
fn fake_on_path() {
    static READY: OnceLock<PathBuf> = OnceLock::new();
    READY.get_or_init(|| {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap().keep();
        let target = dir.join("agy");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-agy/agy");
        std::fs::copy(source, &target).unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut path = vec![dir.clone()];
        path.extend(
            std::env::var_os("PATH")
                .iter()
                .flat_map(std::env::split_paths),
        );
        std::env::set_var("PATH", std::env::join_paths(path).unwrap());
        dir
    });
}

pub(crate) struct Run {
    pub(crate) session: Arc<StructuredSession>,
    pub(crate) events: Arc<Mutex<Vec<StructuredEvent>>>,
    pub(crate) log: PathBuf,
    pub(crate) next_turn: AtomicU64,
    pub(crate) _dir: tempfile::TempDir,
}

impl Run {
    pub(crate) fn start(env: &[(&str, &str)], resume: Option<&str>) -> Self {
        Self::start_with(env, resume, None)
    }

    /// [`Self::start`] with a handler that serves the agent's permission requests.
    pub(crate) fn start_with(
        env: &[(&str, &str)],
        resume: Option<&str>,
        permissions: Option<PermissionHandler>,
    ) -> Self {
        Self::start_by(env, SessionId(Uuid::new_v4()), |id, spec, on_event| {
            StructuredSession::spawn_resuming(
                id,
                spec,
                &[],
                resume.map(str::to_string),
                permissions,
                on_event,
                |_| {},
                || {},
            )
        })
    }

    /// A run whose session `spawn` makes, given the session's id, its launch spec and the sink of
    /// its events.
    pub(crate) fn start_by(
        env: &[(&str, &str)],
        id: SessionId,
        spawn: impl FnOnce(
            SessionId,
            &LaunchSpec,
            Box<dyn FnMut(StructuredEvent) + Send>,
        ) -> std::io::Result<StructuredSession>,
    ) -> Self {
        fake_on_path();
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("requests.log");
        let mut spec_env = vec![("FAKE_AGY_LOG".to_string(), log.display().to_string())];
        spec_env.extend(env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let spec = LaunchSpec {
            cwd: dir.path().to_path_buf(),
            session_id: Uuid::new_v4(),
            resume_handle: Uuid::new_v4(),
            provider: AiCli::Antigravity,
            mode: LaunchMode::Fresh,
            env: spec_env,
            model: ModelChoice::Default,
            effort: None,
            cli_args: Vec::new(),
            flow: None,
        };
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let session = spawn(
            id,
            &spec,
            Box::new(move |event| sink.lock().unwrap().push(event)),
        )
        .expect("the fake agent starts");
        Self {
            session: Arc::new(session),
            events,
            log,
            next_turn: AtomicU64::new(1),
            _dir: dir,
        }
    }

    pub(crate) fn say(&self, text: &str) {
        let turn = TurnId(self.next_turn.fetch_add(1, Ordering::Relaxed));
        let message = Message {
            text: text.to_string(),
            images: Vec::new(),
        };
        self.session.write_user_message(turn, &message).unwrap();
    }

    /// [`Self::say`] for a turn the session's own state has open, as the daemon opens it.
    pub(crate) fn say_in_turn(&self, text: &str) {
        let turn = self.next_turn.load(Ordering::Relaxed);
        self.session
            .turn()
            .accept(TurnId(turn), true)
            .expect("the turn opens");
        self.say(text);
    }

    /// Interrupt the turn [`Self::say_in_turn`] opened.
    pub(crate) fn interrupt(&self) -> Option<bool> {
        let turn = TurnId(self.next_turn.load(Ordering::Relaxed) - 1);
        self.session.write_interrupt(turn).ok()
    }

    pub(crate) fn until(&self, what: &str, done: impl Fn(&[StructuredEvent]) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if done(&self.events.lock().unwrap()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!(
            "timed out waiting for {what}: {:#?}",
            self.events.lock().unwrap()
        );
    }

    pub(crate) fn results(&self, n: usize) {
        self.until(&format!("{n} results"), |events| {
            events
                .iter()
                .filter(|e| matches!(e, StructuredEvent::Result { .. }))
                .count()
                >= n
        });
    }

    pub(crate) fn events(&self) -> Vec<StructuredEvent> {
        self.events.lock().unwrap().clone()
    }

    pub(crate) fn texts(&self) -> Vec<String> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                StructuredEvent::Assistant { blocks, .. } => {
                    blocks.into_iter().find_map(|b| match b {
                        ContentBlock::Text { text } => Some(text),
                        _ => None,
                    })
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn notices(&self, kind: NoticeKind) -> Vec<String> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                StructuredEvent::Notice { kind: k, text } if k == kind => Some(text),
                _ => None,
            })
            .collect()
    }

    /// The methods of the requests the agent received, in order.
    pub(crate) fn methods(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let value: serde_json::Value = serde_json::from_str(line).ok()?;
                value["method"].as_str().map(str::to_string)
            })
            .collect()
    }

    pub(crate) fn log_text(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

pub(crate) fn count(methods: &[String], name: &str) -> usize {
    methods.iter().filter(|m| *m == name).count()
}

#[test]
fn two_turns_run_on_one_process_and_one_session() {
    let run = Run::start(&[], None);
    run.say("one");
    run.results(1);
    run.say("two");
    run.results(2);
    assert_eq!(run.texts(), ["Hello world", "Hello world"]);
    let methods = run.methods();
    assert_eq!(count(&methods, "initialize"), 1);
    assert_eq!(count(&methods, "session/new"), 1);
    assert_eq!(count(&methods, "session/prompt"), 2);
    assert_eq!(
        run.session.provider_session_id().as_deref(),
        Some("fake-session-1")
    );
    assert_eq!(
        run.log_text()
            .matches(r#""sessionId":"fake-session-1""#)
            .count(),
        2
    );
    assert!(run.events().iter().all(|e| !matches!(
        e,
        StructuredEvent::Unreadable { .. } | StructuredEvent::Unrecognised { .. }
    )));
}

#[test]
fn a_tool_call_becomes_a_tool_use_and_its_result() {
    let run = Run::start(&[], None);
    run.say("use a tool");
    run.results(1);
    let events = run.events();
    assert!(events.iter().any(|e| matches!(e, StructuredEvent::Assistant { blocks, .. }
        if matches!(&blocks[0], ContentBlock::ToolUse { id, name, .. } if id == "call-1" && name == "Read file"))));
    assert!(events.iter().any(|e| matches!(e, StructuredEvent::User { blocks, .. }
        if matches!(&blocks[0], ContentBlock::ToolResult { tool_use_id, content, is_error: false } if tool_use_id == "call-1" && content == "file body"))));
    assert_eq!(run.texts(), ["done with the tool"]);
}

#[test]
fn a_leading_slash_is_escaped_for_the_agent() {
    let run = Run::start(&[], None);
    run.say("/help");
    run.results(1);
    assert!(run.log_text().contains("\u{200b}/help"));
}

#[test]
fn a_restart_loads_the_session_when_advertised_and_does_not_double_the_replayed_history() {
    let run = Run::start(&[("FAKE_AGY_REPLAY", "1")], Some("fake-session-earlier-1"));
    run.say("again");
    run.results(1);
    let methods = run.methods();
    assert_eq!(count(&methods, "session/load"), 1);
    assert_eq!(count(&methods, "session/new"), 0);
    assert_eq!(
        run.texts(),
        ["Hello world"],
        "the replayed answer is not appended"
    );
    assert!(!format!("{:?}", run.events()).contains("earlier answer"));
    assert_eq!(
        run.session.provider_session_id().as_deref(),
        Some("fake-session-earlier-1")
    );
}

#[test]
fn a_restart_without_load_session_starts_a_new_session_and_says_so() {
    let run = Run::start(&[("FAKE_AGY_NO_LOAD", "1")], Some("fake-session-earlier-1"));
    run.say("again");
    run.results(1);
    let methods = run.methods();
    assert_eq!(count(&methods, "session/load"), 0);
    assert_eq!(count(&methods, "session/new"), 1);
    assert_eq!(run.notices(NoticeKind::Info).len(), 1);
    assert_eq!(run.texts(), ["Hello world"]);
}

#[test]
fn an_unknown_session_falls_back_to_a_new_one_with_a_notice() {
    let run = Run::start(&[], Some("gone-forever"));
    run.say("again");
    run.results(1);
    let methods = run.methods();
    assert_eq!(count(&methods, "session/load"), 1);
    assert_eq!(count(&methods, "session/new"), 1);
    assert_eq!(run.notices(NoticeKind::Info).len(), 1);
    assert_eq!(
        run.session.provider_session_id().as_deref(),
        Some("fake-session-1")
    );
    assert_eq!(run.texts(), ["Hello world"]);
}

#[test]
fn a_signed_out_agent_says_sign_in_needed_and_the_turn_fails() {
    let run = Run::start(&[("FAKE_AGY_SIGNED_OUT", "1")], None);
    run.say("hello");
    run.results(1);
    // The agent may refuse `session/new` before the message is written, then once more on the
    // restart the message makes: at least one notice, never a prompt.
    assert!(!run.notices(NoticeKind::AuthRequired).is_empty());
    assert!(run
        .events()
        .iter()
        .any(|e| matches!(e, StructuredEvent::Result { is_error: true, .. })));
    assert_eq!(count(&run.methods(), "session/prompt"), 0);
}

#[test]
fn a_message_after_a_failed_handshake_starts_it_again_and_fails_once_more() {
    let run = Run::start(&[("FAKE_AGY_SIGNED_OUT", "1")], None);
    run.say("one");
    run.results(1);
    run.say("two");
    run.results(2);
    let methods = run.methods();
    assert!(count(&methods, "initialize") >= 2, "{methods:?}");
    assert_eq!(count(&methods, "session/prompt"), 0);
}

fn cancelled_results(events: &[StructuredEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, StructuredEvent::Result { subtype, .. } if subtype == "cancelled"))
        .count()
}

#[test]
fn an_interrupt_before_the_session_opens_cancels_the_turn_and_the_prompt_never_runs() {
    let run = Run::start(&[("FAKE_AGY_SLOW_NEW", "1")], None);
    run.say_in_turn("slow one");
    assert_eq!(run.interrupt(), Some(true));
    run.until("the cancelled result", |events| {
        cancelled_results(events) == 1
    });
    assert_eq!(count(&run.methods(), "session/prompt"), 0);
    // The process and the session survive for the next turn.
    run.say("again");
    run.until("the next result", |events| {
        events
            .iter()
            .any(|e| matches!(e, StructuredEvent::Result { subtype, .. } if subtype == "success"))
    });
    assert_eq!(count(&run.methods(), "session/prompt"), 1);
    assert_eq!(count(&run.methods(), "session/new"), 1);
}

#[test]
fn an_interrupt_ends_a_slow_turn_as_cancelled_and_keeps_the_process() {
    let run = Run::start(&[], None);
    run.say_in_turn("slow one");
    run.until("the agent working", |_| {
        run.methods().contains(&"session/prompt".to_string())
    });
    assert_eq!(run.interrupt(), Some(true));
    run.until("the cancelled result", |events| {
        cancelled_results(events) == 1
    });
    assert_eq!(count(&run.methods(), "session/cancel"), 1);
    run.say("again");
    run.results(2);
    assert_eq!(count(&run.methods(), "session/new"), 1);
}

#[test]
fn a_crash_ends_the_turn_and_carries_the_stderr_tail() {
    let run = Run::start(&[("FAKE_AGY_CRASH", "1")], None);
    run.say("hello");
    run.until("the turn's end", |events| {
        events
            .iter()
            .any(|e| matches!(e, StructuredEvent::TurnEndedWithoutResult))
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while run.session.exit_outcome().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let outcome = format!("{:?}", run.session.exit_outcome());
    assert!(outcome.contains("fake agy crashed"), "{outcome}");
}

#[test]
fn a_permission_request_is_declined_when_nothing_serves_it() {
    let run = Run::start(&[], None);
    run.say("permit me");
    run.results(1);
    assert_eq!(run.texts(), ["not permitted"]);
    assert_eq!(run.notices(NoticeKind::Info).len(), 1);
}

#[test]
fn two_sessions_at_once_keep_their_own_ids_and_transcripts() {
    let a = Run::start(&[("FAKE_AGY_TAG", "a")], None);
    let b = Run::start(&[("FAKE_AGY_TAG", "b")], None);
    a.say("one");
    b.say("use a tool");
    a.results(1);
    b.results(1);
    assert_eq!(
        a.session.provider_session_id().as_deref(),
        Some("fake-session-a-1")
    );
    assert_eq!(
        b.session.provider_session_id().as_deref(),
        Some("fake-session-b-1")
    );
    assert_eq!(a.texts(), ["Hello world"]);
    assert_eq!(b.texts(), ["done with the tool"]);
}

#[test]
fn antigravity_cannot_run_as_a_terminal_session() {
    assert!(matches!(
        SessionKind::check(SessionKind::Terminal, AiCli::Antigravity),
        Err(KindRefusal::TerminalNotSupported(AiCli::Antigravity))
    ));
}

#[test]
fn an_agent_that_is_not_installed_is_unavailable() {
    assert!(!AiCli::Antigravity
        .provider()
        .is_available(OsStr::new("/nonexistent-dir")));
}
