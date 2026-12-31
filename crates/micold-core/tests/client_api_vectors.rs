//! The shared sidebar-order vectors (#1732, FR-012, research R10): the orchestrator sends rows in a
//! computed order and the web client's reducer (`packages/protocol/src/order.ts`) keeps it. This test
//! builds each case's changes with the orchestrator's own [`diff`], checks that [`apply`] reaches the
//! target snapshot, and compares the cases with the checked-in
//! `packages/protocol/tests/vectors/sidebar-order.json`, which `order-vectors.test.ts` replays in
//! jest. `MICOLD_WRITE_VECTORS=1` rewrites the file (`scripts/dev/api-types.sh` does that); without it a
//! stale file fails.

use micold_core::platform::client_api::diff::{apply, diff};
use micold_core::platform::client_api::messages::{
    Change, Daemon, DaemonStatus, Location, Project, Session, SessionKind, SessionState, Snapshot,
};
use serde_json::{json, Value};

const VECTORS: &str = "../../packages/protocol/tests/vectors/sidebar-order.json";

fn daemon(id: &str, status: DaemonStatus) -> Daemon {
    Daemon {
        id: id.into(),
        name: format!("{id} host"),
        status,
    }
}

fn project(id: &str, daemon_id: &str) -> Project {
    Project {
        id: id.into(),
        daemon_id: daemon_id.into(),
        name: format!("{id} repo"),
        clone: None,
        identity: String::new(),
        coordinator: None,
    }
}

fn location(id: &str, project_id: &str, is_default: bool) -> Location {
    Location {
        id: id.into(),
        project_id: project_id.into(),
        name: id.into(),
        branch: if is_default {
            "main".into()
        } else {
            format!("feature-{id}")
        },
        is_default,
        status: Default::default(),
        parent_id: None,
    }
}

fn session(id: &str, location_id: &str, state: SessionState) -> Session {
    Session {
        id: id.into(),
        location_id: location_id.into(),
        name: format!("{id} chat"),
        kind: SessionKind::Structured,
        state,
        display_name: None,
        exit_status: None,
        effort: None,
        model: None,
        provider: None,
        permission_mode: None,
        auto_unavailable: false,
        lost_to_oom: false,
        waiting_for_memory: false,
        reachable: true,
        attention: false,
        agents: Vec::new(),
        env_received: Vec::new(),
        binding_notice: None,
        reported_model: None,
        start_failure: None,
        interrupted_at: None,
        paused_on_user: false,
        process: Default::default(),
    }
}

/// Two daemons, each with projects, a root and worktrees, and sessions under each location.
fn base() -> Snapshot {
    use SessionState::*;
    Snapshot {
        epoch: 7,
        seq: 0,
        daemons: vec![
            daemon("d1", DaemonStatus::Online),
            daemon("d2", DaemonStatus::Online),
        ],
        projects: vec![
            project("d1:p1", "d1"),
            project("d1:p2", "d1"),
            project("d2:p1", "d2"),
        ],
        locations: vec![
            location("d1:p1#", "d1:p1", true),
            location("d1:p1#wt-a", "d1:p1", false),
            location("d1:p2#", "d1:p2", true),
            location("d2:p1#", "d2:p1", true),
            location("d2:p1#wt-b", "d2:p1", false),
        ],
        sessions: vec![
            session("s1", "d1:p1#", Working),
            session("s2", "d1:p1#", Idle),
            session("s3", "d1:p1#wt-a", Waiting),
            session("s4", "d1:p2#", Stopped),
            session("s5", "d2:p1#", Working),
            session("s6", "d2:p1#wt-b", Error),
        ],
        ..Snapshot::default()
    }
}

/// The row keys in display order, the rule of `order.ts` `rowKeys`: daemons, each daemon's projects,
/// each project's locations followed by their sessions, every level in list order.
fn row_keys(s: &Snapshot) -> Vec<String> {
    let mut keys = Vec::new();
    for d in &s.daemons {
        for p in s.projects.iter().filter(|p| p.daemon_id == d.id) {
            for l in s.locations.iter().filter(|l| l.project_id == p.id) {
                let at = format!("{}/{}/{}", d.id, p.id, l.id);
                keys.push(at.clone());
                for x in s.sessions.iter().filter(|x| x.location_id == l.id) {
                    keys.push(format!("{at}/{}", x.id));
                }
            }
        }
    }
    keys
}

/// One vector: `start`, then the changes the orchestrator sends for each later snapshot in turn.
fn case(name: &str, start: Snapshot, steps: &[Snapshot]) -> Value {
    let mut changes = Vec::new();
    let mut at = start.clone();
    for next in steps {
        let batch = diff(&at, next);
        let reached = apply(&at, &batch);
        assert_eq!(&reached.daemons, &next.daemons, "{name}: daemons");
        assert_eq!(&reached.projects, &next.projects, "{name}: projects");
        assert_eq!(&reached.locations, &next.locations, "{name}: locations");
        assert_eq!(&reached.sessions, &next.sessions, "{name}: sessions");
        changes.extend(batch);
        at = next.clone();
    }
    let changes: Vec<Change> = changes
        .into_iter()
        .enumerate()
        .map(|(i, kind)| Change {
            seq: start.seq + 1 + i as u64,
            kind,
        })
        .collect();
    let sessions: serde_json::Map<String, Value> = at
        .sessions
        .iter()
        .map(|s| {
            (
                s.id.clone(),
                json!({ "state": s.state, "reachable": s.reachable }),
            )
        })
        .collect();
    let daemons: serde_json::Map<String, Value> = at
        .daemons
        .iter()
        .map(|d| (d.id.clone(), json!(d.status)))
        .collect();
    json!({
        "name": name,
        "snapshot": start,
        "changes": changes,
        "expected_keys": row_keys(&at),
        "expected_sessions": sessions,
        "expected_daemons": daemons,
    })
}

fn vectors() -> Value {
    let start = base();

    // New rows land after their `after_key`: a worktree between two locations, a session at the top
    // of a location, a project, and a session state change in place.
    let mut grown = start.clone();
    grown
        .locations
        .insert(1, location("d1:p1#wt-c", "d1:p1", false));
    grown
        .sessions
        .insert(2, session("s7", "d1:p1#wt-c", SessionState::Working));
    grown
        .sessions
        .insert(5, session("s8", "d1:p2#", SessionState::Waiting));
    grown.projects.insert(1, project("d1:p3", "d1"));
    grown.locations.insert(3, location("d1:p3#", "d1:p3", true));
    grown.sessions[0].state = SessionState::Waiting;

    // A daemon goes offline: its rows keep their place and its sessions turn unreachable.
    let mut offline = start.clone();
    offline.daemons[0].status = DaemonStatus::Offline;
    for s in offline
        .sessions
        .iter_mut()
        .filter(|s| s.location_id.starts_with("d1:"))
    {
        s.reachable = false;
    }
    let mut back = offline.clone();
    back.daemons[0].status = DaemonStatus::Online;
    back.sessions.iter_mut().for_each(|s| s.reachable = true);

    // One key removed, then upserted again: it returns to its `after_key` place.
    let mut removed = start.clone();
    removed.sessions.remove(1);
    let restored = start.clone();

    let cases = vec![
        case(
            "grouping and nesting with new rows",
            start.clone(),
            &[grown],
        ),
        case("a daemon goes offline", start.clone(), &[offline.clone()]),
        case(
            "a daemon goes offline and comes back",
            start.clone(),
            &[offline, back],
        ),
        case("remove then upsert one key", start, &[removed, restored]),
    ];
    json!({
        "description": "FR-012 sidebar-order vectors, written by crates/micold-core/tests/client_api_vectors.rs (MICOLD_WRITE_VECTORS=1 or scripts/dev/api-types.sh). Apply `changes` to `snapshot` in order; the row keys must equal `expected_keys` and each session's state and reachability `expected_sessions`.",
        "cases": cases,
    })
}

#[test]
fn the_checked_in_vectors_equal_the_generated_ones() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(VECTORS);
    let mut text = serde_json::to_string_pretty(&vectors()).expect("serializes");
    text.push('\n');
    if std::env::var_os("MICOLD_WRITE_VECTORS").is_some() {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("vectors dir");
        std::fs::write(&path, &text).expect("write vectors");
        return;
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run scripts/dev/api-types.sh", path.display()));
    assert!(
        committed == text,
        "{} is stale; run scripts/dev/api-types.sh",
        path.display()
    );
}

#[test]
fn the_grouping_case_expects_the_hand_written_order() {
    let all = vectors();
    let grouping = all["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|c| c["name"] == "grouping and nesting with new rows")
        .expect("grouping case");
    let expected = json!([
        "d1/d1:p1/d1:p1#",
        "d1/d1:p1/d1:p1#/s1",
        "d1/d1:p1/d1:p1#/s2",
        "d1/d1:p1/d1:p1#wt-c",
        "d1/d1:p1/d1:p1#wt-c/s7",
        "d1/d1:p1/d1:p1#wt-a",
        "d1/d1:p1/d1:p1#wt-a/s3",
        "d1/d1:p3/d1:p3#",
        "d1/d1:p2/d1:p2#",
        "d1/d1:p2/d1:p2#/s4",
        "d1/d1:p2/d1:p2#/s8",
        "d2/d2:p1/d2:p1#",
        "d2/d2:p1/d2:p1#/s5",
        "d2/d2:p1/d2:p1#wt-b",
        "d2/d2:p1/d2:p1#wt-b/s6",
    ]);
    assert_eq!(grouping["expected_keys"], expected);
}

#[test]
fn an_upsert_after_a_gone_row_lands_last() {
    use micold_core::platform::client_api::messages::{ChangeKind, Entity};
    let start = base();
    let new = session("s9", "d1:p1#", SessionState::Idle);
    let after = apply(
        &start,
        &[ChangeKind::Upsert {
            entity: Box::new(Entity::Session(new.clone())),
            after_key: Some("gone".into()),
        }],
    );
    assert_eq!(after.sessions.last(), Some(&new));
    assert_eq!(after.sessions.len(), start.sessions.len() + 1);
}

/// The board's contract scenarios (#2814 FR-062): every frame is written as its Rust type prints it.
/// `ws_board_contract.rs` plays them against the orchestrator, `mockBoardContract.test.ts` against
/// the client's fake backend.
mod board_scenarios {
    use micold_core::platform::client_api::messages::{ClientRequest, ServerMessage};
    use serde::{de::DeserializeOwned, Serialize};
    use serde_json::{json, Value};

    const SCENARIOS: &str = "../../packages/protocol/tests/vectors/board-scenarios.json";

    fn scenarios() -> Vec<Value> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/");
        let text = std::fs::read_to_string(format!("{path}{SCENARIOS}")).expect("the scenarios");
        serde_json::from_str(&text).expect("the scenarios are a JSON list")
    }

    /// Parses `frame` as `T` and checks that it prints back unchanged. A field the type does not
    /// know, or a default it leaves out, makes the two differ.
    fn round_trips<T: DeserializeOwned + Serialize>(at: &str, frame: &Value) {
        let parsed: T = serde_json::from_value(frame.clone())
            .unwrap_or_else(|error| panic!("{at}: {error}: {frame}"));
        assert_eq!(&serde_json::to_value(&parsed).unwrap(), frame, "{at}");
    }

    /// `value` with a number for each `"$…_at"`, a time the backend makes up.
    fn timed(value: &Value) -> Value {
        match value {
            Value::String(s) if s.starts_with('$') && s.ends_with("_at") => json!(9),
            Value::Array(items) => items.iter().map(timed).collect(),
            Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), timed(v))).collect(),
            other => other.clone(),
        }
    }

    /// `body` with `id`, as it goes over the socket.
    fn framed(body: &Value) -> Value {
        let mut frame = timed(body);
        frame["id"] = json!(1);
        frame
    }

    /// The `changes` message that carries `changes`, each with a `seq`.
    fn changes_frame(changes: &Value) -> Value {
        let mut changes = timed(changes);
        for (change, seq) in changes
            .as_array_mut()
            .expect("a list")
            .iter_mut()
            .zip(1u64..)
        {
            change["seq"] = json!(seq);
        }
        json!({"type": "changes", "epoch": 1, "changes": changes})
    }

    #[test]
    fn every_frame_of_the_board_scenarios_prints_back_as_written() {
        let scenarios = scenarios();
        assert!(!scenarios.is_empty());
        for scenario in &scenarios {
            let name = scenario["name"].as_str().expect("a name");
            for task in scenario["seed"]["tasks"].as_array().expect("tasks") {
                round_trips::<micold_core::platform::client_api::messages::TaskRow>(name, task);
            }
            for step in scenario["steps"].as_array().expect("steps") {
                if let Some(push) = step.get("push") {
                    round_trips::<ServerMessage>(name, &changes_frame(push));
                    continue;
                }
                round_trips::<ClientRequest>(name, &framed(&step["send"]));
                round_trips::<ServerMessage>(name, &framed(&step["answer"]));
                round_trips::<ServerMessage>(name, &changes_frame(&step["changes"]));
            }
        }
    }

    /// Every phase, ending, cause of a block and cause of a wait is in a scenario, so the orchestrator
    /// and the fake backend are both held to each. The matches fail to compile for a new one.
    #[test]
    fn the_board_scenarios_hold_every_phase_and_cause() {
        use micold_core::coordination::board::{BlockCause, WaitCause};
        use micold_core::platform::client_api::messages::{TaskPhase, TaskRow};
        use std::collections::BTreeSet;

        let (mut phases, mut blocks, mut waits) =
            (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let scenarios = scenarios();
        let pushed = scenarios
            .iter()
            .flat_map(|s| s["steps"].as_array().expect("steps"))
            .flat_map(|step| step["push"].as_array().into_iter().flatten())
            .filter(|change| change["entity"]["type"] == "task")
            .map(|change| &change["entity"]["value"]);
        for row in pushed {
            let row: TaskRow = serde_json::from_value(row.clone()).expect("a task row");
            phases.insert(match row.phase {
                TaskPhase::Todo => 0,
                TaskPhase::Plan => 1,
                TaskPhase::Implement => 2,
                TaskPhase::Ci => 3,
                TaskPhase::ReviewShip => 4,
                TaskPhase::Done => 5,
                TaskPhase::Failed => 6,
                TaskPhase::Cancelled => 7,
                TaskPhase::Rejected => 8,
                TaskPhase::Handoff => 9,
            });
            blocks.extend(row.blocks.iter().map(|b| match b.cause {
                BlockCause::Question => 0,
                BlockCause::Dependency => 1,
                BlockCause::ProjectUnselected => 2,
                BlockCause::ProjectRemoved => 3,
                BlockCause::BounceLimit => 4,
                BlockCause::WorkerFailed => 5,
                BlockCause::WorkerStopped => 6,
                BlockCause::WorkspaceLost => 7,
                BlockCause::PrClosed => 8,
                BlockCause::Unreachable => 9,
                BlockCause::WaitingForRoom => 10,
                BlockCause::GoAhead => 11,
            }));
            waits.extend(row.waiting.map(|w| match w {
                WaitCause::Phase { .. } => 0,
                WaitCause::Checks => 1,
                WaitCause::NoChecks => 2,
                WaitCause::ChecksFailed => 3,
                WaitCause::GithubUnreadable { .. } => 4,
                WaitCause::Dependency => 5,
                WaitCause::Machine => 6,
                WaitCause::Decision => 7,
                WaitCause::GithubReview => 8,
                WaitCause::GithubRule => 9,
                WaitCause::MergeRefused => 10,
                WaitCause::Draft => 11,
                WaitCause::OnHoldDependency => 12,
            }));
        }
        assert_eq!(phases, (0..=9).collect(), "phases");
        assert_eq!(blocks, (0..=11).collect(), "causes of a block");
        assert_eq!(waits, (0..=12).collect(), "causes of a wait");
    }
}

/// #2992 (T004): the frames of the default models print back as written. `ws_default_models.rs`
/// plays them against the orchestrator, `defaultModels.test.ts` through the real client and
/// `mockContract.test.ts` against the mock.
#[test]
fn default_models_frames_print_back_as_written() {
    use micold_core::platform::client_api::messages::{ClientRequest, ServerMessage};
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/protocol/tests/vectors/default-models-frames.json"
    );
    let text = std::fs::read_to_string(path).expect("the frames");
    let frames: Value = serde_json::from_str(&text).expect("the frames are JSON");
    let prints_back = |frame: Value, printed: Value| assert_eq!(printed, frame);
    for step in frames["steps"].as_array().expect("steps") {
        let mut send = step["send"].clone();
        send["id"] = json!(1);
        let parsed: ClientRequest = serde_json::from_value(send.clone()).expect("a request");
        prints_back(send, serde_json::to_value(parsed).unwrap());
        let mut answer = step["answer"].clone();
        answer["id"] = json!(1);
        let parsed: ServerMessage = serde_json::from_value(answer.clone()).expect("an answer");
        prints_back(answer, serde_json::to_value(parsed).unwrap());
        let mut changes = step["changes"].clone();
        for change in changes.as_array_mut().expect("changes") {
            change["seq"] = json!(1);
        }
        let pushed = json!({"type": "changes", "epoch": 1, "changes": changes});
        let parsed: ServerMessage = serde_json::from_value(pushed.clone()).expect("the changes");
        prints_back(pushed, serde_json::to_value(parsed).unwrap());
    }
    let mut snapshot = serde_json::to_value(Snapshot::default()).unwrap();
    assert!(
        snapshot.get("default_models").is_none(),
        "absent until read"
    );
    snapshot["default_models"] = frames["last"].clone();
    let parsed: Snapshot = serde_json::from_value(snapshot.clone()).expect("a snapshot");
    prints_back(snapshot, serde_json::to_value(parsed).unwrap());
}

/// #3141 T049: `get_token_use`, its answer and the `token_use` change print back as written.
#[test]
fn the_token_use_frames_print_back_as_written() {
    use micold_core::platform::client_api::messages::{ClientRequest, ServerMessage};
    let request = json!({"id": 1, "type": "get_token_use",
        "subject": {"kind": "task", "id": "t1"}, "period": "all"});
    let parsed: ClientRequest = serde_json::from_value(request.clone()).expect("a request");
    assert_eq!(serde_json::to_value(parsed).unwrap(), request);

    for state in [json!({"done": 20000}), json!("not_useful"), json!("open")] {
        let request = json!({"id": 2, "type": "mark_suggestion",
            "subject": {"kind": "project", "id": "p1"}, "rule": "read_again", "key": "a.rs",
            "state": state});
        let parsed: ClientRequest = serde_json::from_value(request.clone()).expect("a mark");
        assert_eq!(serde_json::to_value(parsed).unwrap(), request);
    }
    let marked = json!({"id": 2, "type": "suggestion_marked"});
    let parsed: ServerMessage = serde_json::from_value(marked.clone()).expect("an answer");
    assert_eq!(serde_json::to_value(parsed).unwrap(), marked);

    let figures = json!({"input": 1, "written": 2, "read": 3, "output": 4, "total": 10,
        "weighted": 25, "split_estimated": 0});
    let view = json!({"subject": {"kind": "session", "id": "s1"}, "name": null, "removed": false,
        "nothing": null, "incomplete": [], "at_least": false, "total": figures,
        "subagents": figures, "parts": [], "sources": [], "micold_tool_outputs": 0, "tools": [],
        "outputs": [], "reads": [], "more_outputs": false, "more_reads": false,
        "measures": {"startup": [], "peak": null, "rebuilds": [], "rebuild_causes": [],
            "compactions": [], "agents": [], "failed": [], "ci_rounds": [],
            "more_rebuilds": false, "more_compactions": false, "more_agents": false,
            "causes_at_least": false},
        "rows": [], "rows_left": 0, "beside": null, "coordinators": [],
        "suggestions": [{"rule": "read_again", "key": "a.rs", "owner": "project", "cases": 1,
            "tasks": 1, "sessions": 1, "tokens": 5, "weighted": 6,
            "evidence": {"session": "s1", "task": null, "label": "a.rs", "at": 7}}],
        "done": [{"rule": "ci_fixes", "key": "ci_fixes", "done_on": 20000, "still_occurs": false,
            "compare": {"before": {"n": 3, "saving": 1, "total": 2, "weighted": 3},
                "after": null, "missing_before": 0, "missing_after": 1, "left_out": 0},
            "suggestion": null}],
        "not_useful": []});
    let answer = json!({"id": 1, "type": "token_use", "view": view});
    let parsed: ServerMessage = serde_json::from_value(answer.clone()).expect("an answer");
    assert_eq!(serde_json::to_value(parsed).unwrap(), answer);

    let changes = json!({"type": "changes", "epoch": 1, "changes": [
        {"seq": 1, "kind": "token_use", "session": "s1", "task": "t1", "project": "p1"}]});
    let parsed: ServerMessage = serde_json::from_value(changes.clone()).expect("the changes");
    assert_eq!(serde_json::to_value(parsed).unwrap(), changes);
}

/// #3074 T005: an older client reads a row as before, and one without `lost` is not lost.
#[test]
fn a_provisioned_row_leaves_lost_out_when_it_is_not() {
    use micold_core::platform::client_api::messages::ProvisionedSummary;
    let sent = json!({
        "id": "prov-a", "name": "a", "kind": "kubernetes", "desired": "running", "state": "running",
    });
    let mut row: ProvisionedSummary = serde_json::from_value(sent.clone()).unwrap();
    assert_eq!(serde_json::to_value(&row).unwrap(), sent);
    row.lost = true;
    assert_eq!(serde_json::to_value(&row).unwrap()["lost"], true);
}

/// #3150: a row listed twice panicked the diff (`insertion index (is 68) should be <= len (is 67)`)
/// and froze the feed. The first row of an id counts.
#[test]
fn a_row_listed_twice_is_diffed_as_its_first_row() {
    let old = base();
    let first = old.sessions[0].clone();
    // Twice in the new list, twice in the old one, and a new row listed twice.
    let added = session("s-new", &first.location_id, SessionState::Idle);
    let mut twice = old.clone();
    twice.sessions.push(first.clone());
    twice.sessions.push(added.clone());
    twice.sessions.push(added.clone());
    let mut once = old.clone();
    once.sessions.push(added);

    for (from, to) in [(&old, &twice), (&twice, &once), (&twice, &twice)] {
        let changes: Vec<_> = diff(from, to);
        let reached = apply(from, &changes);
        for row in &to.sessions {
            assert!(reached.sessions.iter().any(|s| s.id == row.id));
        }
        assert!(reached
            .sessions
            .iter()
            .all(|s| to.sessions.iter().any(|t| t.id == s.id)));
    }
}
