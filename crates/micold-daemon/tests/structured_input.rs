//! Feature 941, milestones M2 (T024, T025) and M3 (T035): a structured session's messages are
//! delivered once to an idle CLI and queued while it is busy; every window sees the turn's phase,
//! the queue and its hold; the sidebar's activity follows the turn; an interrupt ends the open turn
//! with the process running on, is reported overdue when ignored, and holds the queue; and M7
//! (T063): an interrupt withdraws the turn's pending #942 permission request.
//!
//! Every case runs the stand-in of `support/structured.rs`, first on `PATH` for the whole test
//! process, scripted per project through `.fake-stream`.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ActivitySignal, ClientMsg, DaemonMsg, ErrorKind, HandOverTime, HandedSummary, InterruptAsk,
    OperationResult, PromptChoice, PromptId, QueueEntryId, QueuedSummary, Resolution, TurnPhase,
    WithdrawReason,
};
use micold_core::sessions::session::{SessionId, SessionLocation};
use micold_core::sessions::structured::attachment::{admit, ImageAttachment};
use micold_core::sessions::structured::control::encode_interrupt;
use micold_core::sessions::structured::model::{ModelChoice, ModelName};
use micold_core::sessions::structured::{
    encode_user_message, SequencedEvent, StructuredEvent, TurnId, UserMessageRefusal,
};
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::activity::{ActivityEvent, HookKind};
use micold_daemon::sessions::hooks::HookReceiver;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/mcp.rs"]
mod mcp;
#[path = "support/structured.rs"]
mod structured;
use conn::Client;
use history::service;
use structured::{
    clear_records, fake_stream_cli, fixture, prompt_answers, prompt_call_file, stdin_lines,
    stream_script, structured_session,
};

/// One turn per message, each `result` written once the test creates `turn-<n>`.
fn gated() -> String {
    format!(
        "on-message-gated {}\n",
        fixture("text-turn.jsonl").display()
    )
}

/// One turn per message, answered at once.
fn answering() -> String {
    format!("on-message {}\n", fixture("text-turn.jsonl").display())
}

/// Let the stand-in in `dir` write the `n`-th turn's result.
fn end_turn(dir: &Path, n: usize) {
    std::fs::write(dir.join(format!("turn-{n}")), "").expect("write the turn gate");
}

/// A service with one structured session at `project`'s root, started with `script`, its input
/// driver running.
fn started(project: &Path, script: &str) -> (Arc<DaemonState>, SessionId) {
    let (state, id) = started_without_driver(project, script);
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    (state, id)
}

fn started_without_driver(project: &Path, script: &str) -> (Arc<DaemonState>, SessionId) {
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(project, vec![session]);
    stream_script(project, script);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    (state, id)
}

/// A PNG picture named `name` (the bytes only need its magic number).
fn png(name: &str, fill: u8) -> ImageAttachment {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend(std::iter::repeat_n(fill, 64));
    admit(&[], name, bytes).expect("a PNG is admitted")
}

fn message(req: u64, session: SessionId, text: &str, images: Vec<ImageAttachment>) -> ClientMsg {
    ClientMsg::SessionUserMessage {
        req,
        session,
        text: text.into(),
        images,
    }
}

/// One `StructuredInput` as a window received it.
#[derive(Debug, Clone)]
struct Seen {
    phase: TurnPhase,
    hold: bool,
    queue: Vec<QueuedSummary>,
    handed: Option<Vec<HandedSummary>>,
    interrupt_and_send: bool,
    at: Instant,
}

impl Seen {
    fn texts(&self) -> Vec<&str> {
        self.queue.iter().map(|q| q.text.as_str()).collect()
    }
    fn busy(&self) -> bool {
        matches!(self.phase, TurnPhase::Busy { .. })
    }
}

/// A window: a connection, and everything it received of the kinds these tests read.
struct Window {
    client: Client,
    answers: HashMap<u64, DaemonMsg>,
    inputs: HashMap<SessionId, Vec<Seen>>,
    events: Vec<(SequencedEvent, Instant)>,
    /// Each `PermissionRequested` (#942), as the request's id.
    requested: Vec<PromptId>,
    /// Each `PermissionResolved` (#942), as the request's id and how it ended.
    resolved: Vec<(PromptId, Resolution)>,
    /// The closing question of each session in the last catalog (#2901).
    asked: HashMap<SessionId, Option<String>>,
}

impl Window {
    async fn connect(state: &Arc<DaemonState>) -> Self {
        Self::of(conn::connect(state).await)
    }

    /// A window viewing `id`, so it is also sent its events.
    async fn viewing(state: &Arc<DaemonState>, project: &Path, id: SessionId) -> Self {
        Self::of(structured::viewer(state, project, id).await)
    }

    fn of(client: Client) -> Self {
        Self {
            client,
            answers: HashMap::new(),
            inputs: HashMap::new(),
            events: Vec::new(),
            requested: Vec::new(),
            resolved: Vec::new(),
            asked: HashMap::new(),
        }
    }

    async fn send(&mut self, msg: ClientMsg) {
        self.client.send(Frame::Control(msg)).await.expect("sent");
    }

    /// Receive until `done` holds, within 15 s.
    async fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        while !done(self) {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(
                !left.is_zero(),
                "{what}: never happened; inputs {:#?}",
                self.inputs
            );
            if let Ok(frame) = tokio::time::timeout(left, self.client.next()).await {
                self.take(frame.expect("the connection is open").expect("a frame"));
            }
        }
    }

    /// Receive whatever arrives within `quiet`.
    async fn drain(&mut self, quiet: Duration) {
        while let Ok(Some(Ok(frame))) = tokio::time::timeout(quiet, self.client.next()).await {
            self.take(frame);
        }
    }

    fn take(&mut self, frame: Frame<DaemonMsg>) {
        match frame {
            Frame::Control(
                m @ (DaemonMsg::OperationOk { req, .. } | DaemonMsg::OperationError { req, .. }),
            ) => {
                self.answers.insert(req, m);
            }
            Frame::Control(DaemonMsg::StructuredInput {
                session,
                phase,
                hold,
                queue,
                handed,
                interrupt_and_send,
            }) => self.inputs.entry(session).or_default().push(Seen {
                phase,
                hold,
                queue,
                handed,
                interrupt_and_send,
                at: Instant::now(),
            }),
            Frame::Control(DaemonMsg::StructuredEvents { events, .. }) => {
                let at = Instant::now();
                self.events.extend(events.into_iter().map(|e| (e, at)));
            }
            Frame::Control(DaemonMsg::PermissionRequested { request }) => {
                self.requested.push(request.id);
            }
            Frame::Control(DaemonMsg::PermissionResolved { id, resolution, .. }) => {
                self.resolved.push((id, resolution));
            }
            Frame::Control(DaemonMsg::CatalogChanged { catalog }) => {
                let all = catalog.projects.into_iter().flat_map(|p| p.sessions);
                self.asked = all
                    .map(|s| (s.id, s.closing_question.map(|q| q.text)))
                    .collect();
            }
            _ => {}
        }
    }

    async fn answer(&mut self, req: u64) -> DaemonMsg {
        self.until(&format!("the answer to {req}"), |w| {
            w.answers.contains_key(&req)
        })
        .await;
        self.answers.remove(&req).expect("answered")
    }

    async fn request(&mut self, msg: ClientMsg, req: u64) -> DaemonMsg {
        self.send(msg).await;
        self.answer(req).await
    }

    fn last(&self, id: SessionId) -> Option<&Seen> {
        self.inputs.get(&id).and_then(|seen| seen.last())
    }

    /// Receive until `id`'s latest `StructuredInput` satisfies `done`.
    async fn sees(&mut self, id: SessionId, what: &str, done: impl Fn(&Seen) -> bool) -> Seen {
        self.until(what, |w| w.last(id).is_some_and(&done)).await;
        self.last(id).cloned().expect("seen")
    }

    fn user_sent(&self) -> Vec<(String, Vec<String>)> {
        self.events
            .iter()
            .filter_map(|(e, _)| match &e.event {
                StructuredEvent::UserSent { text, attachments } => {
                    Some((text.clone(), attachments.clone()))
                }
                _ => None,
            })
            .collect()
    }

    fn results(&self) -> Vec<Instant> {
        self.events
            .iter()
            .filter(|(e, _)| matches!(e.event, StructuredEvent::Result { .. }))
            .map(|(_, at)| *at)
            .collect()
    }
}

/// For each turn that ended, in order: whether an `InterruptAsked` note was written while it ran,
/// which is what a client draws as an interrupted turn.
fn closed_interrupted(events: &[SequencedEvent]) -> Vec<bool> {
    let mut closed = Vec::new();
    let mut asked = false;
    for e in events {
        match e.event {
            StructuredEvent::InterruptAsked => asked = true,
            StructuredEvent::Result { .. } | StructuredEvent::TurnEndedWithoutResult => {
                closed.push(asked);
                asked = false;
            }
            _ => {}
        }
    }
    closed
}

fn assert_ack(answer: &DaemonMsg, what: &str) {
    assert!(
        matches!(
            answer,
            DaemonMsg::OperationOk {
                result: OperationResult::Ack,
                ..
            }
        ),
        "{what}: not acknowledged: {answer:?}"
    );
}

fn assert_refused(answer: &DaemonMsg, sentence: &str, what: &str) {
    match answer {
        DaemonMsg::OperationError {
            kind: ErrorKind::Refused,
            message,
            ..
        } => assert_eq!(message, sentence, "{what}: the refusal sentence"),
        other => panic!("{what}: not refused: {other:?}"),
    }
}

/// The text block of each user message the stand-in read (empty for a message of pictures only).
fn delivered(dir: &Path) -> Vec<String> {
    stdin_lines(dir)
        .iter()
        .filter(|line| line.contains("\"type\":\"user\""))
        .map(|line| {
            let value: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
            let first = &value["message"]["content"][0];
            first["text"].as_str().unwrap_or_default().to_owned()
        })
        .collect()
}

/// A user message's line without its `uuid`, which every write makes anew (#3218).
fn without_uuid(line: &str) -> serde_json::Value {
    let mut line: serde_json::Value = serde_json::from_str(line).expect("json");
    let uuid = line.as_object_mut().and_then(|line| line.remove("uuid"));
    assert!(
        uuid.is_some_and(|uuid| uuid.is_string()),
        "a user message has a uuid"
    );
    line
}

/// Wait, within 10 s, until the stand-in in `dir` has read `expected`, and nothing else.
async fn delivered_is(dir: &Path, expected: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let got = delivered(dir);
        if got == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "delivered {got:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// And that it stays so for a moment: nothing more is written. A wait, not a condition: the
/// check is that something does *not* happen, and no event orders after a delivery that never
/// comes (a round-trip ack does not wait for the driver's task). Where the would-be delivery is
/// driven synchronously, a test uses an ack as its barrier instead.
async fn delivered_stays(dir: &Path, expected: &[&str]) {
    delivered_is(dir, expected).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(delivered(dir), expected, "nothing more is delivered");
}

fn activity(state: &DaemonState, id: SessionId) -> ActivitySignal {
    state
        .catalog_snapshot()
        .projects
        .into_iter()
        .flat_map(|p| p.sessions)
        .find(|s| s.id == id)
        .map(|s| s.activity)
        .expect("the session is in the snapshot")
}

/// Wait, within 1 s (SC-002), until `id`'s activity is `expected`.
async fn activity_is(state: &DaemonState, id: SessionId, expected: ActivitySignal, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let now = activity(state, id);
        if now == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: activity {now:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn idle(seen: &Seen) -> bool {
    seen.phase == TurnPhase::Idle
}

/// The interrupt control requests the stand-in in `dir` read, as lines.
fn interrupts(dir: &Path) -> Vec<String> {
    stdin_lines(dir)
        .into_iter()
        .filter(|line| line.contains("\"control_request\"") && line.contains("\"interrupt\""))
        .collect()
}

/// The open turn and its interrupt, when `seen` is busy.
fn busy_with(seen: &Seen) -> Option<(TurnId, InterruptAsk)> {
    match seen.phase {
        TurnPhase::Busy { turn, interrupt } => Some((turn, interrupt)),
        _ => None,
    }
}

fn asked(seen: &Seen) -> bool {
    busy_with(seen).is_some_and(|(_, ask)| ask == InterruptAsk::Asked)
}

fn overdue(seen: &Seen) -> bool {
    busy_with(seen).is_some_and(|(_, ask)| ask == InterruptAsk::Overdue)
}

fn interrupt(session: SessionId, turn: TurnId) -> ClientMsg {
    ClientMsg::TurnInterrupt { session, turn }
}

/// The stand-in answers each interrupt with P-4's lines: the turn ends interrupted.
fn honouring() -> String {
    format!(
        "on-interrupt {}\n",
        fixture("interrupt-turn.jsonl").display()
    )
}

/// The stand-in records each interrupt and does nothing; `turn-<n>` ends the n-th turn.
fn ignoring() -> String {
    format!(
        "ignore-interrupt {}\n",
        fixture("text-turn.jsonl").display()
    )
}

/// The stand-in's pid, as it recorded it at its start in `dir`.
fn stand_in_pid(dir: &Path) -> String {
    structured::record(dir, "pid-record")
}

/// SC-001, FR-002, FR-003, FR-027: each send to an idle session is one stdin line equal to its
/// encoding — pictures as image blocks in attach order, no text block for pictures alone — answered
/// `Ack`, and reaches two viewing windows once as `UserSent` with the pictures' names.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_to_an_idle_session_is_one_line_equal_to_its_encoding() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &answering());
    let mut one = Window::viewing(&state, project.path(), id).await;
    let mut two = Window::viewing(&state, project.path(), id).await;
    let cases: Vec<(&str, Vec<ImageAttachment>)> = vec![
        ("one line", vec![]),
        ("first line\nsecond line\n\nfourth", vec![]),
        ("zażółć gęślą jaźń — 日本語 ✓", vec![]),
        ("\tindented\twith tabs\t", vec![]),
        (
            "look at these",
            vec![png("first.png", 1), png("second.png", 2)],
        ),
        ("", vec![png("only-a.png", 3), png("only-b.png", 4)]),
    ];
    for (n, (text, images)) in cases.iter().enumerate() {
        let req = n as u64 + 1;
        one.sees(id, "idle before the send", idle).await;
        let got = one
            .request(message(req, id, text, images.clone()), req)
            .await;
        assert_ack(&got, text);
        let lines = {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let lines = stdin_lines(project.path());
                if lines.len() > n {
                    break lines;
                }
                assert!(Instant::now() < deadline, "{text:?} never reached stdin");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        assert_eq!(lines.len(), n + 1, "one line per send");
        assert_eq!(
            without_uuid(&lines[n]),
            without_uuid(&encode_user_message(text, images, uuid::Uuid::nil())),
            "the line is the message's encoding"
        );
        // Its turn's result, so the next send finds the session idle again.
        one.until("the turn's result", |w| w.results().len() > n)
            .await;
    }
    let expected: Vec<(String, Vec<String>)> = cases
        .iter()
        .map(|(text, images)| {
            (
                text.to_string(),
                images.iter().map(|i| i.name().to_owned()).collect(),
            )
        })
        .collect();
    two.until("every UserSent", |w| w.user_sent().len() >= expected.len())
        .await;
    assert_eq!(one.user_sent(), expected, "the first window: each once");
    assert_eq!(two.user_sent(), expected, "the second window: each once");
    state.stop_session(id);
}

/// SC-002, FR-009: both windows see `Busy` then `Idle` within 1 s of the result, and a window that
/// connects mid-turn is shown `Busy` right after its handshake.
#[tokio::test(flavor = "multi_thread")]
async fn every_window_sees_busy_then_idle_within_a_second_of_the_result() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut one = Window::viewing(&state, project.path(), id).await;
    let mut two = Window::viewing(&state, project.path(), id).await;
    one.sees(id, "idle at first", idle).await;
    assert_ack(
        &one.request(message(1, id, "hello", vec![]), 1).await,
        "the send",
    );
    let busy = one.sees(id, "busy", Seen::busy).await;
    two.sees(id, "busy in the other window", Seen::busy).await;
    assert!(matches!(
        busy.phase,
        TurnPhase::Busy {
            interrupt: InterruptAsk::None,
            ..
        }
    ));

    let mut late = Window::connect(&state).await;
    late.until("the handshake's replay", |w| w.last(id).is_some())
        .await;
    assert_eq!(
        late.inputs[&id][0].phase, busy.phase,
        "a window connecting mid-turn is shown the open turn first"
    );

    end_turn(project.path(), 1);
    for window in [&mut one, &mut two] {
        window
            .until("the result and idle after it", |w| {
                !w.results().is_empty() && w.last(id).is_some_and(idle)
            })
            .await;
        let result_at = window.results()[0];
        let idle_at = window.last(id).unwrap().at;
        assert!(
            idle_at.saturating_duration_since(result_at) < Duration::from_secs(1),
            "idle within 1 s of the result"
        );
    }
    state.stop_session(id);
}

/// FR-011: the session's activity is Working from the send and AwaitingInput from the result; the
/// CLI's own `UserPromptSubmit` and `Stop` hooks do not move it, and #942's waiting state still wins.
#[tokio::test(flavor = "multi_thread")]
async fn the_sessions_activity_follows_the_turn() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut window = Window::viewing(&state, project.path(), id).await;
    window.sees(id, "idle", idle).await;
    state.note_activity(id, ActivityEvent::Hook(HookKind::UserPromptSubmit));
    assert_ne!(
        activity(&state, id),
        ActivitySignal::Working,
        "the CLI's prompt hook does not start a turn"
    );

    assert_ack(
        &window.request(message(1, id, "work", vec![]), 1).await,
        "the send",
    );
    activity_is(&state, id, ActivitySignal::Working, "from the send").await;
    state.note_activity(id, ActivityEvent::Hook(HookKind::Stop));
    assert_eq!(
        activity(&state, id),
        ActivitySignal::Working,
        "the CLI's Stop hook mid-turn does not end it"
    );
    state.note_activity(id, ActivityEvent::Hook(HookKind::Notification));
    assert_eq!(
        activity(&state, id),
        ActivitySignal::AwaitingInput,
        "the waiting state still wins"
    );
    state.note_activity(id, ActivityEvent::Hook(HookKind::PreToolUse));

    end_turn(project.path(), 1);
    activity_is(&state, id, ActivitySignal::AwaitingInput, "from the result").await;
    assert_ack(
        &window.request(message(2, id, "again", vec![]), 2).await,
        "the second send",
    );
    activity_is(&state, id, ActivitySignal::Working, "from the second send").await;
    end_turn(project.path(), 2);
    activity_is(
        &state,
        id,
        ActivitySignal::AwaitingInput,
        "from the second result",
    )
    .await;
    state.stop_session(id);
}

/// BUG-2995: the CLI begins a turn by itself, as when a background command ends. Its tools set the
/// session to Working, and its `result`, which ends no turn of the daemon's, ends that too.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_the_cli_began_itself_ends_with_its_result() {
    let project = tempfile::tempdir().unwrap();
    let turn = fixture("text-turn.jsonl");
    let turn = turn.display();
    let script =
        format!("await-stdin\nreplay {turn}\nawait-file own\nreplay {turn}\nawait-stdin\n");
    let (state, id) = started(project.path(), &script);
    let mut window = Window::viewing(&state, project.path(), id).await;
    window.sees(id, "idle", idle).await;
    let sent = window.request(message(1, id, "work", vec![]), 1).await;
    assert_ack(&sent, "the send");
    activity_is(&state, id, ActivitySignal::AwaitingInput, "from the result").await;
    let since = |state: &DaemonState| {
        let projects = state.catalog_snapshot().projects;
        let mut all = projects.into_iter().flat_map(|p| p.sessions);
        all.find(|s| s.id == id).unwrap().state_since.unwrap()
    };
    let before = since(&state);
    tokio::time::sleep(Duration::from_millis(1_100)).await;

    state.note_activity(id, ActivityEvent::Hook(HookKind::PreToolUse));
    assert_eq!(activity(&state, id), ActivitySignal::Working);
    std::fs::write(project.path().join("own"), "").unwrap();
    activity_is(&state, id, ActivitySignal::AwaitingInput, "from its result").await;
    assert!(since(&state) > before, "a new spell");
    state.stop_session(id);
}

/// FR-005: a write that fails is answered `IoFailed`, and nothing is queued.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_write_is_answered_io_failed_and_queues_nothing() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut window = Window::viewing(&state, project.path(), id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(
        &window
            .request(message(1, id, "CLOSE-STDIN", vec![]), 1)
            .await,
        "the message that closes the stand-in's stdin",
    );
    end_turn(project.path(), 1);
    window
        .until("idle after the result", |w| {
            !w.results().is_empty() && w.last(id).is_some_and(idle)
        })
        .await;
    let got = window.request(message(2, id, "lost", vec![]), 2).await;
    assert!(
        matches!(
            got,
            DaemonMsg::OperationError {
                kind: ErrorKind::IoFailed,
                ..
            }
        ),
        "a failed write: {got:?}"
    );
    let seen = window.sees(id, "idle again", idle).await;
    assert!(seen.queue.is_empty() && !seen.hold, "nothing queued");
    assert_eq!(delivered(project.path()), ["CLOSE-STDIN"]);
    state.stop_session(id);
}

/// FR-031: a send, a queue and a busy turn of session A never reach session B.
#[tokio::test(flavor = "multi_thread")]
async fn one_sessions_input_never_reaches_another() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    mcp::init_repo(project.path());
    let a_dir = mcp::add_worktree(project.path(), "a");
    let b_dir = mcp::add_worktree(project.path(), "b");
    let sessions = vec![
        structured_session(SessionLocation::Worktree("a".into())),
        structured_session(SessionLocation::Worktree("b".into())),
    ];
    let (a, b) = (sessions[0].id, sessions[1].id);
    let state = service(project.path(), sessions);
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    for (id, dir) in [(a, &a_dir), (b, &b_dir)] {
        stream_script(dir, &gated());
        state
            .start_session_gated(
                id,
                LaunchMode::Fresh,
                micold_core::sessions::occupancy::Additional::Yes,
            )
            .expect("starts");
    }
    let mut window = Window::connect(&state).await;
    window
        .until("both sessions idle", |w| {
            w.last(a).is_some_and(idle) && w.last(b).is_some_and(idle)
        })
        .await;
    assert_ack(
        &window.request(message(1, a, "to a", vec![]), 1).await,
        "a's send",
    );
    assert_ack(
        &window
            .request(message(2, a, "queued on a", vec![]), 2)
            .await,
        "a's queued send",
    );
    window
        .sees(a, "a busy with a queue", |s| s.busy() && s.queue.len() == 1)
        .await;
    window.drain(Duration::from_millis(300)).await;
    let b_seen = window.last(b).expect("b seen");
    assert!(
        idle(b_seen) && b_seen.queue.is_empty() && !b_seen.hold,
        "b is untouched: {b_seen:?}"
    );
    delivered_is(&a_dir, &["to a"]).await;
    assert!(stdin_lines(&b_dir).is_empty(), "nothing reached b's CLI");
    state.stop_session(a);
    state.stop_session(b);
}

/// FR-018, FR-019, FR-021: a busy send writes nothing, is acknowledged and joins every window's
/// queue; queued messages go out alone, one per result, a picture with its image block.
#[tokio::test(flavor = "multi_thread")]
async fn a_busy_send_is_queued_and_each_result_delivers_one() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut one = Window::connect(&state).await;
    let mut two = Window::connect(&state).await;
    one.sees(id, "idle", idle).await;
    assert_ack(&one.request(message(1, id, "m1", vec![]), 1).await, "m1");
    let picture = png("shot.png", 9);
    assert_ack(&one.request(message(2, id, "q1", vec![]), 2).await, "q1");
    assert_ack(
        &one.request(message(3, id, "q2", vec![picture.clone()]), 3)
            .await,
        "q2",
    );
    for window in [&mut one, &mut two] {
        let seen = window.sees(id, "two queued", |s| s.queue.len() == 2).await;
        assert_eq!(seen.texts(), ["q1", "q2"], "in send order");
        assert_eq!(seen.queue[1].attachments[0].name, "shot.png");
        assert!(!seen.hold);
    }
    delivered_stays(project.path(), &["m1"]).await;

    end_turn(project.path(), 1);
    delivered_is(project.path(), &["m1", "q1"]).await;
    let seen = two.sees(id, "q1 left", |s| s.queue.len() == 1).await;
    assert_eq!(seen.texts(), ["q2"]);
    assert!(seen.busy(), "q1's turn is open");
    delivered_stays(project.path(), &["m1", "q1"]).await;

    end_turn(project.path(), 2);
    delivered_is(project.path(), &["m1", "q1", "q2"]).await;
    assert_eq!(
        without_uuid(&stdin_lines(project.path())[2]),
        without_uuid(&encode_user_message("q2", &[picture], uuid::Uuid::nil())),
        "the queued picture goes out with its image block"
    );
    two.sees(id, "the queue empty", |s| s.queue.is_empty() && s.busy())
        .await;
    end_turn(project.path(), 3);
    two.sees(id, "idle", idle).await;
    state.stop_session(id);
}

/// #3001 (contracts/client-api.md): a refused queue change names why in `detail`, for a client to
/// word it; an edit made against other pictures changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_queue_change_names_why() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    let pictures = vec![png("a.png", 5), png("b.png", 6)];
    assert_ack(
        &window.request(message(2, id, "q1", pictures), 2).await,
        "q1",
    );
    let seen = window.sees(id, "queued", |s| s.queue.len() == 1).await;
    let entry = seen.queue[0].id;
    let missing = QueueEntryId(entry.0 + 1);
    let edit = |entry, text: &str, pictures| ClientMsg::QueueEdit {
        req: 0,
        session: id,
        entry,
        text: text.into(),
        keep: vec![],
        pictures,
    };
    let remove = ClientMsg::QueueRemove {
        req: 0,
        session: id,
        entry: missing,
    };
    let take = ClientMsg::QueueTake {
        req: 0,
        session: id,
        entry: missing,
    };
    for (n, (change, name)) in [
        (edit(missing, "/model", None), "gone"),
        (edit(entry, "/model", Some(1)), "app_handled"),
        (edit(entry, "q1b", Some(1)), "pictures_changed"),
        (edit(entry, "  ", Some(2)), "blank"),
        (remove, "gone"),
        (take, "gone"),
    ]
    .into_iter()
    .enumerate()
    {
        let req = 10 + n as u64;
        let mut change = change;
        match &mut change {
            ClientMsg::QueueEdit { req: r, .. }
            | ClientMsg::QueueRemove { req: r, .. }
            | ClientMsg::QueueTake { req: r, .. } => *r = req,
            _ => unreachable!(),
        }
        match window.request(change, req).await {
            DaemonMsg::OperationError { detail, .. } => {
                assert_eq!(detail.as_deref(), Some(name), "change {n}");
            }
            other => panic!("change {n}: not refused: {other:?}"),
        }
    }
    let seen = window.last(id).cloned().expect("seen");
    assert_eq!(seen.texts(), ["q1"]);
    assert_eq!(seen.queue[0].attachments.len(), 2);
    state.stop_session(id);
}

/// R2: a send that opened the next turn before the driver handled the last one's end leaves the
/// queue for that turn's result; nothing is written during it.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_opened_before_the_driver_woke_keeps_the_queue_for_its_result() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started_without_driver(project.path(), &gated());
    let mut window = Window::viewing(&state, project.path(), id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    assert_ack(&window.request(message(2, id, "q1", vec![]), 2).await, "q1");
    end_turn(project.path(), 1);
    window
        .until("t1's result", |w| !w.results().is_empty())
        .await;
    // No driver: the turn is idle with q1 waiting. This send queues behind q1, and its own lock
    // section delivers q1 as the next turn.
    assert_ack(&window.request(message(3, id, "m2", vec![]), 3).await, "m2");
    delivered_is(project.path(), &["m1", "q1"]).await;
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    delivered_stays(project.path(), &["m1", "q1"]).await;
    let seen = window.sees(id, "m2 waits", |s| s.texts() == ["m2"]).await;
    assert!(seen.busy());
    end_turn(project.path(), 2);
    delivered_is(project.path(), &["m1", "q1", "m2"]).await;
    state.stop_session(id);
}

/// FR-020, FR-021: an edit keeps the entry's place, a removed entry is never delivered, a take
/// answers the requester alone; an entry delivered or removed is refused with the sentence; a
/// window's disconnect keeps its entries.
#[tokio::test(flavor = "multi_thread")]
async fn queue_edits_name_their_entry() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut one = Window::connect(&state).await;
    let mut two = Window::connect(&state).await;
    one.sees(id, "idle", idle).await;
    assert_ack(&one.request(message(1, id, "m1", vec![]), 1).await, "m1");
    for (req, text) in [(2, "q1"), (3, "q2"), (4, "q3")] {
        let images = if text == "q1" {
            vec![png("q1.png", 5)]
        } else {
            vec![png("keep.png", 6), png("drop.png", 7)]
        };
        assert_ack(
            &one.request(message(req, id, text, images), req).await,
            text,
        );
    }
    let seen = two.sees(id, "three queued", |s| s.queue.len() == 3).await;
    let ids: Vec<QueueEntryId> = seen.queue.iter().map(|q| q.id).collect();

    let edit = |req, entry, text: &str, keep: Vec<u32>| ClientMsg::QueueEdit {
        req,
        session: id,
        entry,
        text: text.into(),
        keep,
        pictures: None,
    };
    assert_ack(
        &one.request(edit(5, ids[1], "q2 edited", vec![0]), 5).await,
        "the edit",
    );
    let seen = two
        .sees(id, "the edit", |s| s.texts() == ["q1", "q2 edited", "q3"])
        .await;
    assert_eq!(
        seen.queue[1].id, ids[1],
        "the edit keeps the entry and place"
    );
    let names: Vec<&str> = seen.queue[1]
        .attachments
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names, ["keep.png"], "only the kept picture stays");
    assert_refused(
        &one.request(edit(6, ids[1], "  ", vec![]), 6).await,
        &UserMessageRefusal::Blank.to_string(),
        "an edit that leaves nothing",
    );

    let remove = |req, entry| ClientMsg::QueueRemove {
        req,
        session: id,
        entry,
    };
    assert_ack(&one.request(remove(7, ids[2]), 7).await, "the remove");
    let take = ClientMsg::QueueTake {
        req: 8,
        session: id,
        entry: ids[0],
    };
    match one.request(take, 8).await {
        DaemonMsg::OperationOk {
            result: OperationResult::Taken { text, images },
            ..
        } => {
            assert_eq!(text, "q1");
            assert_eq!(images, vec![png("q1.png", 5)], "the picture's bytes");
        }
        other => panic!("the take: {other:?}"),
    }
    let seen = two
        .sees(id, "only the edit left", |s| s.texts() == ["q2 edited"])
        .await;
    assert!(seen.busy());
    two.drain(Duration::from_millis(100)).await;
    assert!(
        !two.answers.values().any(|a| matches!(
            a,
            DaemonMsg::OperationOk {
                result: OperationResult::Taken { .. },
                ..
            }
        )),
        "the take is answered to its requester only"
    );

    // The window that queued it leaves; its entry stays and goes out.
    drop(one);
    end_turn(project.path(), 1);
    delivered_is(project.path(), &["m1", "q2 edited"]).await;
    two.sees(id, "the queue empty", |s| s.queue.is_empty())
        .await;
    let gone = "That message was already sent or removed";
    assert_refused(
        &two.request(edit(9, ids[1], "late", vec![]), 9).await,
        gone,
        "an edit of a delivered entry",
    );
    // #3001: the entry is looked for before its new text is judged.
    assert_refused(
        &two.request(edit(90, ids[1], "/model", vec![]), 90).await,
        gone,
        "an edit of a delivered entry to a command",
    );
    assert_refused(
        &two.request(remove(10, ids[1]), 10).await,
        gone,
        "a remove of a delivered entry",
    );
    let take = ClientMsg::QueueTake {
        req: 11,
        session: id,
        entry: ids[2],
    };
    assert_refused(
        &two.request(take, 11).await,
        gone,
        "a take of a removed entry",
    );
    end_turn(project.path(), 2);
    delivered_stays(project.path(), &["m1", "q2 edited"]).await;
    state.stop_session(id);
}

/// FR-022, US4 AS4: a late `Exit` close of an earlier process leaves a running later process's
/// queue, and its hold, alone. The close is fed to the driver's step directly, naming a process
/// serial that is not the current one; the ack of a later send orders after it (the step is
/// synchronous), so no sleep is needed.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_exit_of_an_earlier_process_leaves_the_running_queue_alone() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &gated());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    assert_ack(&window.request(message(2, id, "q1", vec![]), 2).await, "q1");
    let seen = window.sees(id, "q1 queued", |s| s.queue.len() == 1).await;
    assert!(!seen.hold && seen.busy());

    // Serials start at 1 and count up: 0 is a process of an earlier life of this daemon run.
    let late = micold_daemon::sessions::structured::TurnClosed {
        session: id,
        process: 0,
        turn: None,
        by: micold_daemon::sessions::structured::ClosedBy::Exit,
        interrupted: false,
        closing_text: None,
    };
    let closer = Arc::clone(&state);
    tokio::task::spawn_blocking(move || closer.turn_closed(late, None))
        .await
        .unwrap();
    assert_ack(&window.request(message(3, id, "q2", vec![]), 3).await, "q2");
    let seen = window.sees(id, "q2 queued", |s| s.queue.len() == 2).await;
    assert!(
        !seen.hold,
        "the earlier process's exit does not hold: {seen:?}"
    );
    assert!(seen.busy(), "the running process's turn is untouched");
    assert_eq!(seen.texts(), ["q1", "q2"]);

    end_turn(dir, 1);
    delivered_is(dir, &["m1", "q1"]).await;
    state.stop_session(id);
}

/// FR-022, Q1, Q5: a process exit and a stop hold a non-empty queue; a start keeps it held and
/// nothing goes out until one `QueueRelease`; a send while idle and held goes out at once and the
/// queue stays held; a release while busy waits for the result; two releases at once deliver once.
#[tokio::test(flavor = "multi_thread")]
async fn exit_and_stop_hold_the_queue_until_one_release() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, "await-stdin\nawait-file exit-now\nexit 1\n");
    let mut one = Window::connect(&state).await;
    let mut two = Window::connect(&state).await;
    one.sees(id, "idle", idle).await;
    assert_ack(&one.request(message(1, id, "m1", vec![]), 1).await, "m1");
    one.sees(id, "busy", Seen::busy).await;
    assert_ack(&one.request(message(2, id, "q1", vec![]), 2).await, "q1");
    assert_ack(&one.request(message(3, id, "q2", vec![]), 3).await, "q2");
    std::fs::write(dir.join("exit-now"), "").unwrap();
    let seen = one
        .sees(id, "not running", |s| s.phase == TurnPhase::NotRunning)
        .await;
    assert!(seen.hold, "the exit holds the queue");
    assert_eq!(seen.texts(), ["q1", "q2"]);

    // Supervision restarts the crash; the test drives its sweep, as the daemon's timer does.
    let _ = std::fs::remove_file(dir.join("exit-now"));
    clear_records(dir);
    stream_script(dir, &gated());
    let deadline = Instant::now() + Duration::from_secs(10);
    while structured::starts(dir) < 2 {
        state.supervise_exited_sessions();
        assert!(Instant::now() < deadline, "the crash was never restarted");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let seen = one.sees(id, "running again", idle).await;
    assert!(seen.hold, "a start keeps the queue held");
    assert_eq!(seen.texts(), ["q1", "q2"]);
    delivered_stays(dir, &[]).await;

    assert_ack(&one.request(message(4, id, "now", vec![]), 4).await, "now");
    delivered_is(dir, &["now"]).await;
    let seen = one.sees(id, "busy with now", Seen::busy).await;
    assert!(seen.hold, "the held queue stays held");
    assert_eq!(seen.texts(), ["q1", "q2"], "and unchanged");

    let release = |req| ClientMsg::QueueRelease { req, session: id };
    assert_ack(&two.request(release(5), 5).await, "a release while busy");
    let seen = two.sees(id, "released", |s| !s.hold).await;
    assert!(seen.busy());
    delivered_stays(dir, &["now"]).await;
    end_turn(dir, 1);
    delivered_is(dir, &["now", "q1"]).await;

    state.stop_session(id);
    let seen = one
        .sees(id, "stopped", |s| s.phase == TurnPhase::NotRunning)
        .await;
    assert!(seen.hold, "the stop holds the queue");
    assert_eq!(seen.texts(), ["q2"]);
    clear_records(dir);
    for n in 1..=3 {
        let _ = std::fs::remove_file(dir.join(format!("turn-{n}")));
    }
    state.start_session(id, LaunchMode::Resume).expect("starts");
    let seen = one.sees(id, "started", idle).await;
    assert!(seen.hold);
    delivered_stays(dir, &[]).await;

    one.send(release(6)).await;
    two.send(release(7)).await;
    assert_ack(&one.answer(6).await, "the first release");
    assert_ack(&two.answer(7).await, "the second release");
    delivered_stays(dir, &["q2"]).await;
    let seen = two
        .sees(id, "q2 out", |s| s.queue.is_empty() && s.busy())
        .await;
    assert!(!seen.hold);
    state.stop_session(id);
}

/// Edge case *Refusal or delivery failure*: a queued message whose write fails goes back to the
/// head of the queue, held.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_delivery_returns_to_the_head_held() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    assert_ack(
        &window
            .request(message(1, id, "CLOSE-STDIN", vec![]), 1)
            .await,
        "the first",
    );
    assert_ack(&window.request(message(2, id, "q1", vec![]), 2).await, "q1");
    assert_ack(&window.request(message(3, id, "q2", vec![]), 3).await, "q2");
    end_turn(project.path(), 1);
    let seen = window
        .sees(id, "held after the failure", |s| s.hold && idle(s))
        .await;
    assert_eq!(seen.texts(), ["q1", "q2"], "q1 back at the head");
    assert_eq!(delivered(project.path()), ["CLOSE-STDIN"]);
    state.stop_session(id);
}

/// FR-032: two windows sending to an idle session at once, 50 times: one delivered, one queued,
/// both windows shown the same queue; nothing refused, merged or lost.
#[tokio::test(flavor = "multi_thread")]
async fn two_windows_sending_at_once_deliver_one_and_queue_the_other() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &gated());
    let mut one = Window::connect(&state).await;
    let mut two = Window::connect(&state).await;
    one.sees(id, "idle", idle).await;
    for i in 0..50u64 {
        let (a, b) = (format!("a{i}"), format!("b{i}"));
        let (ra, rb) = (2 * i + 1, 2 * i + 2);
        one.send(message(ra, id, &a, vec![])).await;
        two.send(message(rb, id, &b, vec![])).await;
        assert_ack(&one.answer(ra).await, &a);
        assert_ack(&two.answer(rb).await, &b);
        let mine = one
            .sees(id, "one queued", |s| s.busy() && s.queue.len() == 1)
            .await;
        let theirs = two
            .sees(id, "one queued", |s| s.busy() && s.queue.len() == 1)
            .await;
        assert_eq!(mine.queue, theirs.queue, "the same queue in both windows");
        let queued = mine.queue[0].text.clone();
        assert!(queued == a || queued == b);
        end_turn(dir, (2 * i + 1) as usize);
        one.sees(id, "the queued one out", |s| s.queue.is_empty() && s.busy())
            .await;
        end_turn(dir, (2 * i + 2) as usize);
        one.sees(id, "idle", |s| idle(s) && s.queue.is_empty())
            .await;
        two.sees(id, "idle", |s| idle(s) && s.queue.is_empty())
            .await;
    }
    let got = delivered(dir);
    assert_eq!(got.len(), 100, "every message delivered once");
    for (i, pair) in got.chunks(2).enumerate() {
        let mut pair = pair.to_vec();
        pair.sort();
        assert_eq!(pair, [format!("a{i}"), format!("b{i}")]);
    }
    state.stop_session(id);
}

/// The session's delete drops its input state: a window connecting afterwards is not shown it.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_session_drops_its_input_state() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &gated());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    assert_ack(&window.request(message(2, id, "q1", vec![]), 2).await, "q1");
    window.sees(id, "queued", |s| s.queue.len() == 1).await;
    let mut before = Window::connect(&state).await;
    before.until("the replay", |w| w.last(id).is_some()).await;

    let (_, ptys) = state.delete_session(id).expect("deleted");
    for pty in ptys {
        let _ = pty.kill();
    }
    let mut after = Window::connect(&state).await;
    after.drain(Duration::from_millis(500)).await;
    assert!(
        !after.inputs.contains_key(&id),
        "no input state replayed for a deleted session"
    );
}

// --- M3: interrupt (US3) ------------------------------------------------------------------------

/// SC-003, FR-013, US3 AS1–AS2: an interrupt of the open turn writes one `encode_interrupt` line,
/// pushes `InterruptAsked`, shows `Busy { Asked }`; the stand-in honouring it ends the turn and the
/// session is idle within 3 s, 20 times over, with the same process; the transcript closes each
/// turn `Interrupted`.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_ends_the_turn_and_the_same_process_runs_on() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &honouring());
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    let pid = stand_in_pid(dir);
    let mut slow = 0;
    for run in 1..=20u64 {
        assert_ack(
            &window
                .request(message(run, id, &format!("m{run}"), vec![]), run)
                .await,
            "the message",
        );
        let seen = window.sees(id, "busy", Seen::busy).await;
        let (turn, ask) = busy_with(&seen).expect("busy");
        assert_eq!(ask, InterruptAsk::None, "no interrupt asked yet");
        let asked_at = Instant::now();
        window.send(interrupt(id, turn)).await;
        window.sees(id, "the interrupt asked", asked).await;
        window.sees(id, "idle after the interrupt", idle).await;
        if asked_at.elapsed() > Duration::from_secs(3) {
            slow += 1;
        }
        let lines = interrupts(dir);
        assert_eq!(lines.len() as u64, run, "one interrupt line per turn");
        let request: serde_json::Value =
            serde_json::from_str(lines.last().unwrap()).expect("a JSON line");
        let request_id = request["request_id"].as_str().expect("a request id");
        assert_eq!(
            format!("{}\n", lines.last().unwrap()),
            encode_interrupt(request_id),
            "the line is encode_interrupt's"
        );
    }
    assert!(
        slow <= 1,
        "{slow} of 20 interrupts took over 3 s (SC-003: 95%)"
    );
    assert_eq!(stand_in_pid(dir), pid, "the same process before and after");
    assert_eq!(structured::starts(dir), 1, "never restarted");
    assert!(state.event_stream(id).is_some());

    window
        .until("20 results", |w| w.results().len() == 20)
        .await;
    let events: Vec<SequencedEvent> = window.events.iter().map(|(e, _)| e.clone()).collect();
    let notes = events
        .iter()
        .filter(|e| e.event == StructuredEvent::InterruptAsked)
        .count();
    assert_eq!(notes, 20, "one InterruptAsked note per interrupt");
    assert_eq!(
        closed_interrupted(&events),
        vec![true; 20],
        "each turn closes interrupted"
    );
    state.stop_session(id);
}

/// FR-015, FR-016, US3 AS4–AS5: two windows interrupting the same turn write one line; an ignored
/// interrupt becomes `Overdue` after the bound with the session still running; a second interrupt
/// writes again and is `Asked`; the turn's own end clears it and the session is idle.
#[tokio::test(flavor = "multi_thread")]
async fn an_ignored_interrupt_goes_overdue_and_may_be_asked_again() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(dir, vec![session]);
    // The test's clock: 10 s shortened, never slept.
    state.set_interrupt_overdue(Duration::from_millis(400));
    stream_script(dir, &ignoring());
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    let mut one = Window::connect(&state).await;
    let mut two = Window::connect(&state).await;
    one.sees(id, "idle", idle).await;
    assert_ack(&one.request(message(1, id, "m1", vec![]), 1).await, "m1");
    let (turn, _) = busy_with(&one.sees(id, "busy", Seen::busy).await).unwrap();

    one.send(interrupt(id, turn)).await;
    two.send(interrupt(id, turn)).await;
    one.sees(id, "asked", asked).await;
    two.sees(id, "asked", asked).await;
    let seen = one.sees(id, "overdue", overdue).await;
    assert_eq!(
        busy_with(&seen).map(|(t, _)| t),
        Some(turn),
        "the same turn"
    );
    two.sees(id, "overdue", overdue).await;
    assert_eq!(interrupts(dir).len(), 1, "two windows, one interrupt line");
    assert!(
        one.last(id).unwrap().busy(),
        "an overdue interrupt stops nothing: the session runs, its turn open"
    );

    two.send(interrupt(id, turn)).await;
    two.sees(id, "asked again", asked).await;
    two.sees(id, "overdue again", overdue).await;
    assert_eq!(interrupts(dir).len(), 2, "an overdue ask is written again");

    end_turn(dir, 1);
    let seen = one.sees(id, "idle at the turn's end", idle).await;
    assert!(seen.queue.is_empty());
    two.sees(id, "idle", idle).await;
    state.stop_session(id);
}

/// FR-016, FR-017, US3 AS3: an interrupt of an idle, a not-running or an unknown session, or
/// naming a turn that is not the open one, writes nothing and answers nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_that_names_no_open_turn_writes_nothing() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &ignoring());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    window.send(interrupt(id, TurnId(1))).await;
    window.send(interrupt(SessionId::new(), TurnId(1))).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    let (turn, _) = busy_with(&window.sees(id, "busy", Seen::busy).await).unwrap();
    window.send(interrupt(id, TurnId(turn.0 + 1))).await;
    window.send(interrupt(id, TurnId(turn.0 - 1))).await;
    window.drain(Duration::from_millis(300)).await;
    let seen = window.last(id).cloned().expect("seen");
    assert_eq!(
        busy_with(&seen),
        Some((turn, InterruptAsk::None)),
        "nothing asked"
    );
    end_turn(dir, 1);
    window.sees(id, "idle", idle).await;
    window.send(interrupt(id, turn)).await;
    window.drain(Duration::from_millis(300)).await;
    assert!(
        interrupts(dir).is_empty(),
        "nothing written: {:?}",
        interrupts(dir)
    );
    assert!(
        window.answers.is_empty(),
        "nothing answered: {:?}",
        window.answers
    );
    assert!(!window.last(id).unwrap().hold, "no queue, nothing held");
    state.stop_session(id);
    window
        .sees(id, "not running", |s| s.phase == TurnPhase::NotRunning)
        .await;
    window.send(interrupt(id, turn)).await;
    window.drain(Duration::from_millis(300)).await;
    assert!(interrupts(dir).is_empty(), "nothing written");
    assert_eq!(delivered(dir), ["m1"]);
}

/// R4, contracts/claude-input.md *Interrupt*: an interrupt asked after a message opened its turn,
/// but before that message's write ran, waits for it: the request is written after the message it
/// interrupts, never to an idle CLI ahead of it.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_asked_before_its_message_is_written_follows_it() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &honouring());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    let (client, _rx) = state.register();
    let delivery = state
        .submit_user_message(
            client,
            id,
            micold_core::sessions::structured::input::Message {
                text: "m1".into(),
                images: vec![],
            },
        )
        .expect("accepted")
        .expect("opened as the next turn");
    let (turn, _) = busy_with(&window.sees(id, "busy", Seen::busy).await).unwrap();
    let pending = state
        .ask_interrupt(id, turn)
        .expect("an interrupt to write");
    let writer = tokio::spawn(micold_daemon::sessions::input_driver::interrupt(
        Arc::clone(&state),
        pending,
    ));
    // A wait, kept: the writer task is parked on the message's write and has no observable that
    // orders after "did not write"; the positive half (the request follows the message) is
    // asserted by condition below.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        stdin_lines(dir).is_empty(),
        "nothing written before the message: {:?}",
        stdin_lines(dir)
    );
    let deliverer = Arc::clone(&state);
    tokio::task::spawn_blocking(move || deliverer.deliver(delivery))
        .await
        .unwrap()
        .expect("written");
    window.sees(id, "idle after the interrupt", idle).await;
    let lines = stdin_lines(dir);
    assert_eq!(lines.len(), 2, "the message, then the request: {lines:?}");
    assert!(lines[0].contains("\"type\":\"user\""), "first the message");
    assert_eq!(interrupts(dir), [lines[1].clone()], "then the interrupt");
    writer.abort();
    state.stop_session(id);
}

/// Q2, US4 AS5: an interrupt with a queue holds it unchanged; the interrupted turn's end delivers
/// nothing; one release delivers the head.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_holds_the_queue_and_its_end_delivers_nothing() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &honouring());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    assert_ack(&window.request(message(2, id, "q1", vec![]), 2).await, "q1");
    assert_ack(&window.request(message(3, id, "q2", vec![]), 3).await, "q2");
    let seen = window.sees(id, "two queued", |s| s.queue.len() == 2).await;
    let (turn, _) = busy_with(&seen).expect("busy");
    window.send(interrupt(id, turn)).await;
    let seen = window.sees(id, "idle, held", |s| idle(s) && s.hold).await;
    assert_eq!(seen.texts(), ["q1", "q2"], "kept unchanged");
    delivered_stays(dir, &["m1"]).await;
    assert_ack(
        &window
            .request(
                ClientMsg::QueueRelease {
                    req: 4,
                    session: id,
                },
                4,
            )
            .await,
        "the release",
    );
    delivered_is(dir, &["m1", "q1"]).await;
    let seen = window.sees(id, "q1 out", |s| s.texts() == ["q2"]).await;
    assert!(!seen.hold && seen.busy());
    state.stop_session(id);
}

/// R4, edge case *Interrupt racing the turn's end*: an interrupt naming the turn that just ended,
/// sent between its `result` and the driver's wake-up, holds the queue, and never interrupts the
/// turn the queue would have started.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_interrupt_naming_the_last_turn_holds_the_queue() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started_without_driver(dir, &gated());
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    assert_ack(&window.request(message(2, id, "q1", vec![]), 2).await, "q1");
    let seen = window.sees(id, "q1 queued", |s| s.queue.len() == 1).await;
    let (turn, _) = busy_with(&seen).expect("busy");
    end_turn(dir, 1);
    window
        .until("t1's result", |w| !w.results().is_empty())
        .await;
    window.send(interrupt(id, turn)).await;
    window.sees(id, "held", |s| s.hold).await;
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    delivered_stays(dir, &["m1"]).await;
    assert!(interrupts(dir).is_empty(), "no turn was interrupted");
    let seen = window.last(id).cloned().unwrap();
    assert!(idle(&seen) && seen.hold);
    assert_eq!(seen.texts(), ["q1"]);
    state.stop_session(id);
}

// --- M7: an interrupt withdraws a pending permission request (US3 AS6, I-3) --------------------

/// T063, US3 AS6 (I-3): a turn whose CLI waits on a #942 permission request is interrupted; the
/// turn ends `Interrupted` with the same process running on and the session idle, and #942's rules
/// withdraw the request from both windows (`TurnEnded`): the waiting call is answered deny and a
/// decision after it is refused.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_withdraws_the_turns_pending_permission_request() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let call = prompt_call_file(
        dir,
        "p1",
        "Bash",
        serde_json::json!({"command": "make"}),
        "toolu_p1",
    );
    let script = format!(
        "await-stdin\nprompt-async {}\n{}",
        call.display(),
        honouring()
    );
    // As `started`, with #942's tool server bound first, so the CLI's prompt-tool call is served.
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(dir, vec![session]);
    let bindings = tempfile::tempdir().unwrap();
    mcp::serve_tool_server(&state, bindings.path().to_path_buf()).await;
    stream_script(dir, &script);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    let mut one = Window::viewing(&state, dir, id).await;
    let mut two = Window::viewing(&state, dir, id).await;
    one.sees(id, "idle", idle).await;
    let pid = stand_in_pid(dir);
    assert_ack(
        &one.request(message(1, id, "go", vec![]), 1).await,
        "the message",
    );
    let seen = one.sees(id, "busy", Seen::busy).await;
    let (turn, _) = busy_with(&seen).expect("busy");
    one.until("the request shown", |w| !w.requested.is_empty())
        .await;
    two.until("the request shown", |w| !w.requested.is_empty())
        .await;
    let request = one.requested[0];
    assert_eq!(
        two.requested,
        [request],
        "one request, shown in both windows"
    );
    assert!(one.resolved.is_empty(), "pending until the interrupt");

    one.send(interrupt(id, turn)).await;
    let withdrawn = (
        request,
        Resolution::Withdrawn {
            reason: WithdrawReason::TurnEnded,
        },
    );
    for window in [&mut one, &mut two] {
        window
            .until("the request withdrawn", |w| !w.resolved.is_empty())
            .await;
        assert_eq!(window.resolved, [withdrawn], "withdrawn once, TurnEnded");
        window.sees(id, "idle after the interrupt", idle).await;
    }
    assert_eq!(interrupts(dir).len(), 1, "one interrupt line");
    assert_eq!(
        prompt_answers(dir, 1),
        [serde_json::json!({"behavior": "deny", "message": "The turn ended before you answered."})],
        "the waiting call is answered deny"
    );
    let late = one
        .request(
            ClientMsg::PermissionDecision {
                req: 2,
                session: id,
                id: request,
                choice: PromptChoice::Allow,
            },
            2,
        )
        .await;
    assert!(
        matches!(late, DaemonMsg::OperationError { .. }),
        "a decision after the withdrawal is refused: {late:?}"
    );

    let events: Vec<SequencedEvent> = one.events.iter().map(|(e, _)| e.clone()).collect();
    assert_eq!(
        closed_interrupted(&events).last(),
        Some(&true),
        "the turn closes interrupted"
    );
    assert_eq!(stand_in_pid(dir), pid, "the same process runs on");
    assert_eq!(structured::starts(dir), 1, "never restarted");
    state.stop_session(id);
}

/// `text-turn.jsonl` with `result` as the text its turn ends with, written to `dir`.
fn ending_with(dir: &Path, result: &str, is_error: bool) -> std::path::PathBuf {
    let mut lines = structured::fixture_lines("text-turn.jsonl");
    let mut end: serde_json::Value = serde_json::from_str(&lines.pop().unwrap()).unwrap();
    assert_eq!(end["type"], "result");
    end["result"] = result.into();
    end["is_error"] = is_error.into();
    lines.push(end.to_string());
    let file = dir.join(format!("ending-{}.jsonl", uuid::Uuid::new_v4()));
    std::fs::write(&file, lines.join("\n") + "\n").unwrap();
    file
}

/// The question on the summary of `id`, with its time.
fn asked_of(state: &DaemonState, id: SessionId) -> Option<(String, i64)> {
    let projects = state.catalog_snapshot().projects;
    let mut all = projects.into_iter().flat_map(|p| p.sessions);
    let question = all.find(|s| s.id == id).unwrap().closing_question;
    question.map(|q| (q.text, q.ended_at))
}

fn unix_now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.unwrap().as_secs() as i64
}

async fn asks(state: &DaemonState, id: SessionId, text: &str) -> i64 {
    let asked = || asked_of(state, id).filter(|(asked, _)| asked == text);
    let came = mcp::wait_until(Duration::from_secs(15), || asked().is_some()).await;
    assert!(came, "no {text:?}: {:?}", asked_of(state, id));
    asked().unwrap().1
}

/// #2901: the question is on the summary with the time of the turn's end, until the next turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_ends_with_a_question_shows_it_until_the_next_turn() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let turn = ending_with(dir, "Done.\n\nShould I push?", false);
    let (state, id) = started(dir, &format!("on-message-gated {}\n", turn.display()));
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    assert_eq!(asked_of(&state, id), None);
    let before = unix_now();
    end_turn(dir, 1);
    let ended_at = asks(&state, id, "Should I push?").await;
    assert!((before..=unix_now()).contains(&ended_at), "{ended_at}");

    assert_ack(&window.request(message(2, id, "m2", vec![]), 2).await, "m2");
    assert_eq!(asked_of(&state, id), None, "it works again");
    // A message that waits goes out at the end: the worker is in a turn again.
    assert_ack(&window.request(message(3, id, "m3", vec![]), 3).await, "m3");
    end_turn(dir, 2);
    delivered_is(dir, &["m1", "m2", "m3"]).await;
    assert_eq!(asked_of(&state, id), None, "a queued message went out");
    end_turn(dir, 3);
    asks(&state, id, "Should I push?").await;
    state.stop_session(id);
}

/// #3135: a background agent's tool is not the worker's next turn, so the question stands.
#[tokio::test(flavor = "multi_thread")]
async fn a_background_agents_tool_leaves_the_question_of_the_ended_turn() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let turn = ending_with(dir, "Done.\n\nShould I push?", false);
    let (state, id) = started(dir, &format!("on-message {}\n", turn.display()));
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    let ended_at = asks(&state, id, "Should I push?").await;
    let (receiver, listener) = HookReceiver::bind(dir.join("hooks")).await.unwrap();
    let token = receiver.token_for(id);
    let addr = listener.local_addr().unwrap();
    tokio::spawn(micold_daemon::sessions::hooks::serve(
        listener,
        receiver.tokens(),
        Arc::clone(&state),
    ));
    let hook = |name: &str, agent: &str| {
        let body = format!(r#"{{"hook_event_name":"{name}"{agent}}}"#);
        let request = format!(
            "POST /hook/{} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            id.0,
            body.len()
        );
        async move {
            let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        }
    };

    for name in ["PreToolUse", "PostToolUse"] {
        hook(name, r#","agent_id":"a1""#).await;
    }
    assert_eq!(activity(&state, id), ActivitySignal::Working);
    assert_eq!(
        asked_of(&state, id),
        Some(("Should I push?".to_owned(), ended_at))
    );
    // A tool of the session itself is a turn of its own.
    hook("PreToolUse", "").await;
    assert_eq!(asked_of(&state, id), None);
    state.stop_session(id);
}

/// #2901: a turn that the CLI began itself may leave the activity as it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_question_is_broadcast_although_the_activity_did_not_change() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let turn = |text| ending_with(dir, text, false).display().to_string();
    let script = format!(
        "await-stdin\nreplay {}\nawait-file own\nreplay {}\nawait-file none\nreplay {}\nawait-stdin\n",
        turn("Should I push?"),
        turn("It is built. Should I push now?"),
        turn("It is pushed.")
    );
    let (state, id) = started(dir, &script);
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    asks(&state, id, "Should I push?").await;
    window.drain(Duration::from_millis(500)).await;

    std::fs::write(dir.join("own"), "").unwrap();
    let shown = |w: &Window| w.asked.get(&id).cloned().flatten();
    let next = "It is built. Should I push now?";
    window
        .until("the question is broadcast", |w| {
            shown(w).as_deref() == Some(next)
        })
        .await;
    assert_eq!(activity(&state, id), ActivitySignal::AwaitingInput);
    std::fs::write(dir.join("none"), "").unwrap();
    window
        .until("its end is broadcast", |w| shown(w).is_none())
        .await;
    state.stop_session(id);
}

/// #2901: a turn that failed, was interrupted or was cut off asks nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_did_not_end_by_itself_asks_nothing() {
    let ask = "Should I push?";
    // An error, then a statement of a turn of the CLI's own that shows the error was read.
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let turn = ending_with(dir, ask, true);
    let (state, id) = started(dir, &format!("on-message {}\n", turn.display()));
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    activity_is(&state, id, ActivitySignal::AwaitingInput, "the error").await;
    assert_eq!(asked_of(&state, id), None, "an error");
    state.stop_session(id);

    // An interrupted turn whose result is no error.
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let turn = ending_with(dir, ask, false);
    let (state, id) = started(dir, &format!("ignore-interrupt {}\n", turn.display()));
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    let seen = window.sees(id, "busy", Seen::busy).await;
    let (open, _) = busy_with(&seen).expect("busy");
    window.send(interrupt(id, open)).await;
    window.sees(id, "the interrupt asked", asked).await;
    end_turn(dir, 1);
    window.sees(id, "idle after it", idle).await;
    activity_is(&state, id, ActivitySignal::AwaitingInput, "its result").await;
    assert_eq!(asked_of(&state, id), None, "an interrupted turn");
    state.stop_session(id);
}

/// #2901: the process ends in a turn after one that asked; the one that replaces it asks nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_process_after_a_cut_off_turn_asks_nothing() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let turn = ending_with(dir, "Should I push?", false);
    let script = format!(
        "await-stdin\nreplay {}\nawait-file die\nexit 1\n",
        turn.display()
    );
    let (state, id) = started(dir, &script);
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "m1", vec![]), 1).await, "m1");
    asks(&state, id, "Should I push?").await;
    assert_ack(&window.request(message(2, id, "m2", vec![]), 2).await, "m2");
    std::fs::write(dir.join("die"), "").unwrap();
    window
        .sees(id, "not running", |s| s.phase == TurnPhase::NotRunning)
        .await;
    // The test drives the restart sweep, as the daemon's timer does.
    let _ = std::fs::remove_file(dir.join("die"));
    clear_records(dir);
    stream_script(dir, "await-stdin\n");
    let deadline = Instant::now() + Duration::from_secs(10);
    while structured::starts(dir) < 2 {
        state.supervise_exited_sessions();
        assert!(Instant::now() < deadline, "the crash was never restarted");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    window.sees(id, "idle after the restart", idle).await;
    assert_eq!(asked_of(&state, id), None);
    state.stop_session(id);
}

// #3218: messages sent now.

fn send_now(req: u64, session: SessionId, entries: &[QueueEntryId]) -> ClientMsg {
    ClientMsg::SendNow {
        req,
        session,
        entries: entries.to_vec(),
    }
}

/// The messages sent now that `seen` shows, each with when the agent receives it.
fn handed(seen: &Seen) -> Vec<(&str, HandOverTime)> {
    let handed = seen.handed.as_deref().expect("this daemon hands over");
    handed.iter().map(|h| (h.text.as_str(), h.when)).collect()
}

fn entries(seen: &Seen) -> Vec<QueueEntryId> {
    seen.queue.iter().map(|q| q.id).collect()
}

fn unsure(seen: &Seen) -> Vec<bool> {
    seen.queue.iter().map(|q| q.unsure).collect()
}

/// Let the command that runs in `dir` return (the `n`-th of the process).
fn end_command(dir: &Path, n: usize) {
    std::fs::write(dir.join(format!("pause-{n}")), "").expect("write the command's gate");
}

/// Wait, within 10 s, until the agent in `dir` was given `expected`, and nothing else.
async fn received_is(dir: &Path, expected: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while structured::received_texts(dir) != expected {
        let got = structured::received_texts(dir);
        assert!(
            Instant::now() < deadline,
            "received {got:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Wait, within 10 s, until `done` holds of what the stand-in recorded.
async fn stand_in_has(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}: never happened");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A turn open on `m1` and `waiting` behind it: the window, and the entries that wait.
async fn waiting_behind_m1(
    state: &Arc<DaemonState>,
    dir: &Path,
    id: SessionId,
    waiting: &[&str],
) -> (Window, Vec<QueueEntryId>) {
    let mut window = Window::viewing(state, dir, id).await;
    window.sees(id, "idle", idle).await;
    for (req, text) in (100..).zip(std::iter::once(&"m1").chain(waiting)) {
        assert_ack(
            &window.request(message(req, id, text, vec![]), req).await,
            text,
        );
    }
    delivered_is(dir, &["m1"]).await;
    let seen = window
        .sees(id, "all wait", |s| {
            s.queue.len() == waiting.len() && s.busy()
        })
        .await;
    let entries = entries(&seen);
    (window, entries)
}

/// The history's own notes of sent messages, turn ends and tool results, in order.
fn outline(window: &Window) -> Vec<String> {
    let line = |event: &StructuredEvent| match event {
        StructuredEvent::UserSent { text, .. } => Some(text.clone()),
        StructuredEvent::Result { .. } => Some("result".to_owned()),
        StructuredEvent::User { .. } => Some("command ended".to_owned()),
        StructuredEvent::Assistant { .. } => Some("agent".to_owned()),
        _ => None,
    };
    window
        .events
        .iter()
        .filter_map(|(e, _)| line(&e.event))
        .collect()
}

/// #3218 FR-002, FR-004, FR-006, FR-007, FR-016: written while the command runs, received once when
/// it returned, in the same turn; the transcript has it there; the other one waits for its turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_now_is_received_at_the_next_pause_of_the_same_turn() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    received_is(dir, &["m1"]).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[1..]), 1).await,
        "q2",
    );
    delivered_is(dir, &["m1", "q2"]).await;
    let seen = window.sees(id, "handed over", |s| s.queue.len() == 1).await;
    assert_eq!(handed(&seen), [("q2", HandOverTime::NextPause)]);
    assert_eq!(seen.texts(), ["q1"]);
    assert_eq!(
        structured::received_texts(dir),
        ["m1"],
        "not before the pause"
    );
    assert_eq!(window.user_sent().len(), 1, "nor in the transcript");

    end_command(dir, 1);
    received_is(dir, &["m1", "q2"]).await;
    let seen = window.sees(id, "received", |s| handed(s).is_empty()).await;
    assert!(seen.busy() && !seen.hold);
    assert_ack(
        &window.request(send_now(2, id, &waiting[1..]), 2).await,
        "again",
    );
    delivered_stays(dir, &["m1", "q2"]).await;
    end_turn(dir, 1);
    delivered_is(dir, &["m1", "q2", "q1"]).await;
    window
        .until("q1's turn", |w| w.user_sent().len() == 3)
        .await;
    let outline = outline(&window);
    let at = |what: &str| outline.iter().position(|line| line == what).expect(what);
    assert!(
        at("command ended") < at("q2") && at("q2") < at("result") && at("result") < at("q1"),
        "{outline:?}"
    );
    let events = format!("{:?}", window.events);
    assert!(
        !events.contains("command_lifecycle"),
        "a receipt is no event"
    );
    state.stop_session(id);
}

/// Research R2: until the CLI has told that it reports what it receives, nothing is written during
/// a turn; the first such line lets it go.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_now_before_the_first_receipt_is_written_when_it_comes() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    std::fs::write(dir.join("receipts-late"), "").unwrap();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1"]).await;
    assert_ack(&window.request(send_now(1, id, &waiting), 1).await, "q1");
    let seen = window.sees(id, "kept", |s| s.queue.is_empty()).await;
    assert_eq!(handed(&seen), [("q1", HandOverTime::TurnEnd)]);
    delivered_stays(dir, &["m1"]).await;
    std::fs::remove_file(dir.join("receipts-late")).unwrap();
    delivered_is(dir, &["m1", "q1"]).await;
    window
        .sees(id, "at the next pause", |s| {
            handed(s) == [("q1", HandOverTime::NextPause)]
        })
        .await;
    state.stop_session(id);
}

/// Research R2, FR-011: from a CLI that reports nothing, a message sent now goes out at the turn's
/// end, before any waiting one, is next until it is answered, and is in the transcript before its
/// answer.
#[tokio::test(flavor = "multi_thread")]
async fn without_receipts_a_message_sent_now_opens_the_next_turn() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &gated());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[1..]), 1).await,
        "q2",
    );
    delivered_stays(dir, &["m1"]).await;
    end_turn(dir, 1);
    delivered_is(dir, &["m1", "q2"]).await;
    let next = |s: &Seen| handed(s) == [("q2", HandOverTime::Next)];
    window.sees(id, "next", next).await;
    assert_eq!(window.user_sent().len(), 1, "it is not received yet");
    end_turn(dir, 2);
    delivered_is(dir, &["m1", "q2", "q1"]).await;
    window
        .sees(id, "nothing returned", |s| {
            handed(s).is_empty() && s.queue.is_empty() && !s.hold
        })
        .await;
    // The history comes to a window apart from the input's state.
    window
        .until("both results", |w| w.results().len() == 2)
        .await;
    let outline = outline(&window);
    let at = outline.iter().position(|line| line == "q2").expect("q2");
    assert_eq!(outline[at - 1], "result", "{outline:?}");
    assert_eq!(outline[at + 1], "agent", "{outline:?}");
    state.stop_session(id);
}

/// FR-017: a process that ends before it reported or answered the message returns it, marked and on
/// hold, also on its first turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_process_that_dies_on_its_first_message_sent_now_returns_it() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &gated());
    let (mut window, _) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    state.stop_session(id);
    let ended = |s: &Seen| s.phase == TurnPhase::NotRunning;
    let seen = window.sees(id, "stopped", ended).await;
    let q1 = [seen.queue[0].id];
    let refused = window.request(send_now(1, id, &q1), 1).await;
    assert!(
        matches!(&refused, DaemonMsg::OperationError { detail: Some(why), .. } if why == "not_running"),
        "{refused:?}"
    );
    clear_records(dir);
    stream_script(dir, "await-stdin\nexit 1\n");
    state.start_session(id, LaunchMode::Resume).expect("starts");
    window.sees(id, "running", |s| idle(s) && s.hold).await;
    assert_ack(&window.request(send_now(2, id, &q1), 2).await, "q1");
    delivered_is(dir, &["q1"]).await;
    let seen = window
        .sees(id, "returned", |s| ended(s) && s.queue.len() == 2)
        .await;
    assert!(seen.hold && handed(&seen).is_empty());
    assert_eq!(
        (seen.texts(), unsure(&seen)),
        (vec!["q1", "q2"], vec![true, false])
    );
    assert!(!window.user_sent().iter().any(|(text, _)| text == "q1"));
    state.stop_session(id);
}

/// FR-006, R5: each press writes from its own thread; the order of the presses is the order of the
/// lines.
#[tokio::test(flavor = "multi_thread")]
async fn messages_sent_now_are_written_in_the_order_of_the_presses() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let names: Vec<String> = (1..=20).map(|n| format!("q{n}")).collect();
    let texts: Vec<&str> = names.iter().map(String::as_str).collect();
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &texts).await;
    for (req, entry) in (1..).zip(&waiting) {
        window.send(send_now(req, id, &[*entry])).await;
    }
    let all: Vec<&str> = std::iter::once("m1").chain(texts).collect();
    delivered_is(dir, &all).await;
    end_command(dir, 1);
    received_is(dir, &all).await;
    state.stop_session(id);
}

/// FR-010: pictures, also without a text, reach the CLI as they were attached; and a model picked
/// during the turn waits for the turn's end (#943 FR-015).
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_is_handed_over_unchanged_and_a_deferred_model_stays_behind() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &format!("models haiku\n{}", structured::receipting()));
    let (mut window, _) = waiting_behind_m1(&state, dir, id, &[]).await;
    received_is(dir, &["m1"]).await;
    let shot = png("shot.png", 3);
    assert_ack(
        &window
            .request(message(1, id, "", vec![shot.clone()]), 1)
            .await,
        "shot",
    );
    let seen = window.sees(id, "queued", |s| s.queue.len() == 1).await;
    window
        .request(
            ClientMsg::SetSessionModel {
                req: 2,
                session: id,
                model: ModelChoice::Named(ModelName::parse("haiku").expect("a model")),
            },
            2,
        )
        .await;
    assert_ack(
        &window.request(send_now(3, id, &entries(&seen)), 3).await,
        "shot",
    );
    delivered_is(dir, &["m1", ""]).await;
    let lines = stdin_lines(dir);
    assert!(!lines.iter().any(|l| l.contains("set_model")), "{lines:?}");
    let expected = encode_user_message("", &[shot], uuid::Uuid::nil());
    assert_eq!(without_uuid(&lines[1]), without_uuid(&expected));
    end_command(dir, 1);
    window.until("noted", |w| w.user_sent().len() == 2).await;
    assert_eq!(
        window.user_sent()[1],
        (String::new(), vec!["shot.png".to_owned()])
    );
    end_turn(dir, 1);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !stdin_lines(dir).iter().any(|l| l.contains("set_model")) {
        assert!(Instant::now() < deadline, "the model was never set");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    state.stop_session(id);
}

/// #2996: while the service holds the sessions back nothing is handed over.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_session_refuses_send_now() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1"]).await;
    state.script_begins();
    let refused = window.request(send_now(1, id, &waiting), 1).await;
    assert!(
        matches!(&refused, DaemonMsg::OperationError { detail: Some(why), .. } if why == "held"),
        "{refused:?}"
    );
    assert_eq!(window.last(id).map(Seen::texts), Some(vec!["q1"]));
    delivered_stays(dir, &["m1"]).await;
    state.stop_session(id);
}

/// FR-003, R5: the turn ends without a pause: the CLI takes all that was handed over as its next
/// turn, and what waits follows that turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_ends_without_a_pause_is_followed_by_what_was_sent_now() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2", "q3"]).await;
    // In the queue's order, whatever the request's.
    let asked = [waiting[2], waiting[1]];
    assert_ack(&window.request(send_now(1, id, &asked), 1).await, "both");
    delivered_is(dir, &["m1", "q2", "q3"]).await;
    // Both are in the CLI before the turn ends.
    stand_in_has("both queued", || {
        structured::queued_texts(dir) == ["m1", "q2", "q3"]
    })
    .await;
    end_turn(dir, 1);
    received_is(dir, &["m1", "q2", "q3"]).await;
    window
        .sees(id, "received", |s| handed(s).is_empty() && s.busy())
        .await;
    assert_eq!(activity(&state, id), ActivitySignal::Working);
    delivered_stays(dir, &["m1", "q2", "q3"]).await;
    assert_eq!(window.results().len(), 1);
    end_turn(dir, 2);
    delivered_is(dir, &["m1", "q2", "q3", "q1"]).await;
    let seen = window.sees(id, "q1 out", |s| s.queue.is_empty()).await;
    assert!(!seen.hold);
    state.stop_session(id);
}

/// FR-028: **Stop** delivers what was sent now once, after the interrupted turn, and holds the rest.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_delivers_what_was_sent_now_once_and_holds_the_rest() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[..1]), 1).await,
        "q1",
    );
    delivered_is(dir, &["m1", "q1"]).await;
    let seen = window.sees(id, "handed over", |s| s.queue.len() == 1).await;
    let (turn, _) = busy_with(&seen).expect("busy");
    window.send(interrupt(id, turn)).await;
    received_is(dir, &["m1", "q1"]).await;
    let seen = window.sees(id, "received", |s| handed(s).is_empty()).await;
    assert!(seen.hold, "what waits is on hold");
    assert_eq!((seen.texts(), unsure(&seen)), (vec!["q2"], vec![false]));
    end_turn(dir, 2);
    window.sees(id, "idle", idle).await;
    delivered_stays(dir, &["m1", "q1"]).await;
    // The history comes to a window apart from the input's state.
    window
        .until("both results", |w| w.results().len() == 2)
        .await;
    let events: Vec<_> = window.events.iter().map(|(e, _)| e.clone()).collect();
    assert_eq!(closed_interrupted(&events), [true, false]);
    state.stop_session(id);
}

/// FR-017: the CLI drops them, one by one: they return ahead of what waits, in their order, marked;
/// sent now again, they are received once.
#[tokio::test(flavor = "multi_thread")]
async fn cancelled_messages_return_in_order_and_can_be_sent_again() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2", "q3"]).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[..2]), 1).await,
        "two",
    );
    delivered_is(dir, &["m1", "q1", "q2"]).await;
    std::fs::write(dir.join("cancel-queued"), "").unwrap();
    end_command(dir, 1);
    let seen = window.sees(id, "returned", |s| s.queue.len() == 3).await;
    assert!(seen.hold && seen.busy() && handed(&seen).is_empty());
    assert_eq!(
        (seen.texts(), unsure(&seen)),
        (vec!["q1", "q2", "q3"], vec![true, true, false])
    );
    std::fs::remove_file(dir.join("cancel-queued")).unwrap();
    assert_ack(
        &window.request(send_now(2, id, &waiting[..2]), 2).await,
        "again",
    );
    delivered_is(dir, &["m1", "q1", "q2", "q1", "q2"]).await;
    end_command(dir, 2);
    received_is(dir, &["m1", "q1", "q2"]).await;
    state.stop_session(id);
}

/// FR-016: the CLI runs a turn it began itself (#2995) when a message is sent now, and starts the
/// message after that turn's `result`: it is received, once, and its turn is open.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_now_in_a_turn_of_the_clis_own_is_received_after_it() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    // The stand-in must have started m1: before that it takes `own-turn` for the turn open now,
    // leaves m1 queued and ignores the interrupt.
    received_is(dir, &["m1"]).await;
    std::fs::write(dir.join("own-turn"), "").unwrap();
    let seen = window.sees(id, "busy", Seen::busy).await;
    let (turn, _) = busy_with(&seen).expect("busy");
    window.send(interrupt(id, turn)).await;
    window.sees(id, "held", |s| s.hold && !s.busy()).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[..1]), 1).await,
        "q1",
    );
    delivered_is(dir, &["m1", "q1"]).await;
    // q1 is queued behind the CLI's own turn before that turn ends.
    stand_in_has("q1 queued", || {
        structured::queued_texts(dir) == ["m1", "q1"]
    })
    .await;
    std::fs::remove_file(dir.join("own-turn")).unwrap();
    received_is(dir, &["m1", "q1"]).await;
    let seen = window
        .sees(id, "received", |s| {
            s.queue.len() == 1 && handed(s).is_empty()
        })
        .await;
    assert!(seen.busy() && seen.hold, "its turn is open, q2 on hold");
    activity_is(&state, id, ActivitySignal::Working, "answering q1").await;
    end_turn(dir, 2);
    window.sees(id, "idle", |s| !s.busy()).await;
    window
        .until("three results", |w| w.results().len() == 3)
        .await;
    let sent = outline(&window).into_iter().filter(|l| l == "q1").count();
    assert_eq!(sent, 1, "in the transcript once");
    delivered_stays(dir, &["m1", "q1"]).await;
    state.stop_session(id);
}

/// A message that comes back from another one's turn changes nothing of that turn's activity.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_returned_in_anothers_turn_leaves_the_activity_as_it_is() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1"]).await;
    assert_ack(&window.request(send_now(1, id, &waiting), 1).await, "q1");
    delivered_is(dir, &["m1", "q1"]).await;
    // m1's agent asks the user something.
    state.note_activity(id, ActivityEvent::Hook(HookKind::Notification));
    std::fs::write(dir.join("cancel-queued"), "").unwrap();
    end_command(dir, 1);
    window.sees(id, "returned", |s| s.queue.len() == 1).await;
    // The reader is past the return, activity included, once it passed on the command after it.
    window
        .until("the next command", |w| {
            outline(w).iter().filter(|line| *line == "agent").count() == 2
        })
        .await;
    assert_eq!(activity(&state, id), ActivitySignal::AwaitingInput);
    state.stop_session(id);
}

/// FR-017: a write that fails returns the message, marked and on hold; the turn goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_write_of_a_message_sent_now_returns_it() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let mut window = Window::connect(&state).await;
    window.sees(id, "idle", idle).await;
    assert_ack(
        &window
            .request(message(1, id, "CLOSE-STDIN", vec![]), 1)
            .await,
        "first",
    );
    assert_ack(&window.request(message(2, id, "q1", vec![]), 2).await, "q1");
    let seen = window.sees(id, "queued", |s| s.queue.len() == 1).await;
    // The stand-in closes its stdin after it recorded the line.
    delivered_is(dir, &["CLOSE-STDIN"]).await;
    stand_in_has("stdin closed", || dir.join("stdin-closed").exists()).await;
    assert_ack(
        &window.request(send_now(3, id, &entries(&seen)), 3).await,
        "q1",
    );
    let seen = window
        .sees(id, "returned", |s| s.hold && s.queue.len() == 1)
        .await;
    assert_eq!((seen.texts(), unsure(&seen)), (vec!["q1"], vec![true]));
    assert!(seen.busy(), "the turn is another message's");
    state.stop_session(id);
}

/// A turn end that is handled late, when the turn after it already asks for a permission, leaves the
/// session waiting for the answer (#3218).
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_end_handled_late_leaves_the_next_turns_request_waiting() {
    use micold_daemon::sessions::structured::{ClosedBy, TurnClosed};
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let input = serde_json::json!({"command": "make"});
    let call = prompt_call_file(dir, "p1", "Bash", input, "toolu_p1");
    let call = call.display();
    let script = format!("await-stdin\nprompt-async {call}\n{}", honouring());
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(dir, vec![session]);
    let bindings = tempfile::tempdir().unwrap();
    mcp::serve_tool_server(&state, bindings.path().to_path_buf()).await;
    stream_script(dir, &script);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    let mut window = Window::viewing(&state, dir, id).await;
    window.sees(id, "idle", idle).await;
    assert_ack(&window.request(message(1, id, "go", vec![]), 1).await, "go");
    window
        .until("the request shown", |w| !w.requested.is_empty())
        .await;
    activity_is(&state, id, ActivitySignal::AwaitingInput, "it asks").await;
    let closed = TurnClosed {
        session: id,
        process: state.structured_serial(id).expect("it runs"),
        turn: None,
        by: ClosedBy::Result,
        interrupted: false,
        closing_text: None,
    };
    let late = Arc::clone(&state);
    tokio::task::spawn_blocking(move || late.turn_closed(closed, Some("Which way?".into())))
        .await
        .unwrap();
    assert_eq!(activity(&state, id), ActivitySignal::AwaitingInput);
    assert_eq!(asked_of(&state, id), None, "the ended turn's question");
    // The request was the ended turn's: the open one does not wait for it.
    let late = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        late.withdraw_session_prompts(id, WithdrawReason::TurnEnded);
        assert_eq!(activity(&late, id), ActivitySignal::Working);
    })
    .await
    .unwrap();
    state.stop_session(id);
}

// #3218 US3: interrupt and send now.

fn interrupt_and_send(
    req: u64,
    session: SessionId,
    turn: TurnId,
    entry: QueueEntryId,
) -> ClientMsg {
    ClientMsg::InterruptAndSend {
        req,
        session,
        turn,
        entry,
    }
}

fn open_turn_of(window: &Window, id: SessionId) -> TurnId {
    busy_with(window.last(id).expect("seen")).expect("busy").0
}

fn assert_refused_as(answer: &DaemonMsg, why: &str) {
    assert!(
        matches!(answer, DaemonMsg::OperationError { detail: Some(d), .. } if d == why),
        "{why}: {answer:?}"
    );
}

/// #3218 FR-012, FR-013, FR-015: the turn is interrupted, the same process gets the message once
/// and before what waited ahead of it, and the others stay, on hold.
#[tokio::test(flavor = "multi_thread")]
async fn interrupt_and_send_stops_the_command_and_the_message_is_answered_next() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2", "q3"]).await;
    received_is(dir, &["m1"]).await;
    assert!(window.last(id).expect("seen").interrupt_and_send);
    let pid = stand_in_pid(dir);
    let turn = open_turn_of(&window, id);
    assert_ack(
        &window
            .request(interrupt_and_send(1, id, turn, waiting[1]), 1)
            .await,
        "q2",
    );
    received_is(dir, &["m1", "q2"]).await;
    let seen = window
        .sees(id, "its turn", |s| {
            s.queue.len() == 2 && handed(s).is_empty()
        })
        .await;
    assert_eq!(seen.texts(), ["q1", "q3"]);
    assert!(seen.busy() && seen.hold);
    assert_eq!(stand_in_pid(dir), pid, "the same process");
    assert_eq!(interrupts(dir).len(), 1);
    end_turn(dir, 2);
    window.sees(id, "idle, held", |s| !s.busy() && s.hold).await;
    delivered_stays(dir, &["m1", "q2"]).await;
    window
        .until("both results", |w| w.results().len() == 2)
        .await;
    assert_eq!(closed_interrupted(&events_of(&window)), [true, false]);
    state.stop_session(id);
}

/// FR-013: a message already written is in the agent's queue: the interrupt is all it needs.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_handed_over_is_sent_with_an_interrupt_and_received_once() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    received_is(dir, &["m1"]).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[..1]), 1).await,
        "q1",
    );
    delivered_is(dir, &["m1", "q1"]).await;
    let turn = open_turn_of(&window, id);
    assert_ack(
        &window
            .request(interrupt_and_send(2, id, turn, waiting[0]), 2)
            .await,
        "q1",
    );
    received_is(dir, &["m1", "q1"]).await;
    let seen = window
        .sees(id, "received", |s| handed(s).is_empty() && s.busy())
        .await;
    assert_eq!(seen.texts(), ["q2"]);
    assert!(seen.hold);
    delivered_stays(dir, &["m1", "q1"]).await;
    // The input's report and the transcript's events come by separate broadcasts.
    window
        .until("its result", |w| !w.results().is_empty())
        .await;
    assert_eq!(closed_interrupted(&events_of(&window)), [true]);
    state.stop_session(id);
}

/// FR-014: refused, and neither the turn, the queue nor the hold changes.
#[tokio::test(flavor = "multi_thread")]
async fn interrupt_and_send_refused_interrupts_nothing() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1"]).await;
    let turn = open_turn_of(&window, id);
    let ended = TurnId(turn.0 + 40);
    let gone = QueueEntryId(99);
    for (req, named, entry, why) in [
        (1, ended, waiting[0], "turn_ended"),
        (2, turn, gone, "gone"),
    ] {
        let answer = window
            .request(interrupt_and_send(req, id, named, entry), req)
            .await;
        assert_refused_as(&answer, why);
    }
    state.script_begins();
    let answer = window
        .request(interrupt_and_send(3, id, ended, gone), 3)
        .await;
    assert_refused_as(&answer, "held");
    let seen = window.last(id).expect("seen");
    assert_eq!(seen.texts(), ["q1"]);
    assert!(!seen.hold && handed(seen).is_empty());
    assert_eq!(busy_with(seen), Some((turn, InterruptAsk::None)));
    assert!(interrupts(dir).is_empty());
    state.stop_session(id);
}

/// Research R4, *Remaining race*: the interrupt reaches the turn the CLI began with the written
/// message. The state settles, the message is in the transcript once, and nothing is lost.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_that_reaches_the_next_turn_leaves_nothing_lost_or_repeated() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &structured::receipting());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    received_is(dir, &["m1"]).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[..1]), 1).await,
        "q1",
    );
    delivered_is(dir, &["m1", "q1"]).await;
    std::fs::write(dir.join("interrupt-late"), "").unwrap();
    let turn = open_turn_of(&window, id);
    assert_ack(
        &window
            .request(interrupt_and_send(2, id, turn, waiting[0]), 2)
            .await,
        "q1",
    );
    // Idle also for a moment between the two turns, with the message still handed over.
    let seen = window
        .sees(id, "settled", |s| !s.busy() && handed(s).is_empty())
        .await;
    assert_eq!((seen.texts(), handed(&seen)), (vec!["q2"], vec![]));
    assert!(seen.hold);
    received_is(dir, &["m1", "q1"]).await;
    delivered_stays(dir, &["m1", "q1"]).await;
    window
        .until("both results", |w| w.results().len() == 2)
        .await;
    let sent = outline(&window).into_iter().filter(|l| l == "q1").count();
    assert_eq!(sent, 1, "in the transcript once");
    state.stop_session(id);
}

/// FR-014: an interrupt that is not answered leaves the message kept, to be sent after the turn.
#[tokio::test(flavor = "multi_thread")]
async fn an_overdue_interrupt_keeps_the_message_to_be_sent() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &ignoring());
    state.set_interrupt_overdue(Duration::from_millis(400));
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1"]).await;
    let turn = open_turn_of(&window, id);
    assert_ack(
        &window
            .request(interrupt_and_send(1, id, turn, waiting[0]), 1)
            .await,
        "q1",
    );
    let seen = window.sees(id, "overdue", overdue).await;
    assert_eq!(handed(&seen).len(), 1, "kept");
    delivered_stays(dir, &["m1"]).await;
    end_turn(dir, 1);
    delivered_is(dir, &["m1", "q1"]).await;
    state.stop_session(id);
}

/// FR-011: the message the open turn was started for is received next anyway, so a request to
/// interrupt and send it succeeds and interrupts and holds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn interrupt_and_send_of_the_message_that_opened_the_turn_interrupts_nothing() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let (state, id) = started(dir, &gated());
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1", "q2"]).await;
    assert_ack(
        &window.request(send_now(1, id, &waiting[1..]), 1).await,
        "q2",
    );
    end_turn(dir, 1);
    delivered_is(dir, &["m1", "q2"]).await;
    let next = |s: &Seen| handed(s) == [("q2", HandOverTime::Next)];
    window.sees(id, "next", next).await;
    let turn = open_turn_of(&window, id);
    assert_ack(
        &window
            .request(interrupt_and_send(2, id, turn, waiting[1]), 2)
            .await,
        "q2",
    );
    let seen = window.last(id).expect("seen");
    assert!(seen.busy() && !seen.hold);
    assert!(interrupts(dir).is_empty());
    end_turn(dir, 2);
    delivered_is(dir, &["m1", "q2", "q1"]).await;
    state.stop_session(id);
}

/// FR-012, spec edge case: a permission request that waits when the user confirms is withdrawn
/// with the turn, and the message is received once.
#[tokio::test(flavor = "multi_thread")]
async fn interrupt_and_send_withdraws_a_waiting_permission_request() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let input = serde_json::json!({"command": "make"});
    let call = prompt_call_file(dir, "p1", "Bash", input, "toolu_p1");
    // The turn is open before its request is made: the stand-in reads `m1` only after `ask`.
    let script = format!(
        "await-file ask\nprompt-async {}\n{}",
        call.display(),
        structured::receipting()
    );
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(dir, vec![session]);
    let bindings = tempfile::tempdir().unwrap();
    mcp::serve_tool_server(&state, bindings.path().to_path_buf()).await;
    stream_script(dir, &script);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    let (mut window, waiting) = waiting_behind_m1(&state, dir, id, &["q1"]).await;
    std::fs::write(dir.join("ask"), "").unwrap();
    received_is(dir, &["m1"]).await;
    window
        .until("the request shown", |w| !w.requested.is_empty())
        .await;
    let request = window.requested[0];
    assert!(window.resolved.is_empty(), "pending until confirmed");

    let turn = open_turn_of(&window, id);
    assert_ack(
        &window
            .request(interrupt_and_send(1, id, turn, waiting[0]), 1)
            .await,
        "q1",
    );
    window
        .until("the request withdrawn", |w| !w.resolved.is_empty())
        .await;
    received_is(dir, &["m1", "q1"]).await;
    delivered_stays(dir, &["m1", "q1"]).await;
    let withdrawn = Resolution::Withdrawn {
        reason: WithdrawReason::TurnEnded,
    };
    assert_eq!(window.resolved, [(request, withdrawn)], "withdrawn once");
    assert_eq!(
        prompt_answers(dir, 1),
        [serde_json::json!({"behavior": "deny", "message": "The turn ended before you answered."})]
    );
    assert_eq!(structured::received_texts(dir), ["m1", "q1"], "once");
    state.stop_session(id);
}

fn events_of(window: &Window) -> Vec<SequencedEvent> {
    window.events.iter().map(|(e, _)| e.clone()).collect()
}
