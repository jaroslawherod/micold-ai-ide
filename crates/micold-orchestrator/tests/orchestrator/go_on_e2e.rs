//! #2903, User Story 1, SC-001, SC-002: a worker that waits for a place in IMPLEMENT is told its position
//! wherever it or a window looks, and goes on by itself when the place is free. A real orchestrator, real
//! daemons over sockets and a real process for every session.
// unix-only: the fixtures run `git` and a fake CLI.
#![cfg(unix)]

use std::path::Path;
use std::time::{Duration, Instant};

use micold_core::sessions::session::SessionId;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::structured;
use crate::support::children_quiet;
use crate::worker_news::{until, Crew, PROJECT};
use crate::worker_pods::flow_start::row_when;

/// The file in a worker's folder that ends its first turn.
const ENDS: &str = "turn-1";

/// The task that `whoami` names to the worker in `session`.
async fn own_task(crew: &Crew, session: SessionId) -> Value {
    let (state, name) = (crew.d2.state.clone(), "whoami".to_owned());
    let hangup = CancellationToken::new();
    let asked = micold_daemon::platform::mcp::tools::call(state, session, name, json!({}), hangup);
    asked.await.0.unwrap()["task"].clone()
}

/// How many lines that point to the inbox were typed into the session in `folder`.
fn told_to_read(folder: &Path) -> usize {
    let lines = structured::stdin_lines(folder);
    let told = lines.iter().filter(|l| l.contains("call `read_inbox`"));
    told.count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_waits_for_implement_sees_its_position_and_goes_on_when_the_place_is_free() {
    let _quiet = children_quiet().await;
    // The first turn ends when the test says so; the next one does not end.
    let text = structured::fixture("text-turn.jsonl");
    let turn = format!("on-message-gated {}\n", text.display());
    let crew = Crew::start_with(&turn).await;
    let mut window = crew.api.client().await;
    let one_place = json!({"kanban": {"limits": {"plan": 3, "implement": 1}}});
    let saved = window
        .ask(json!({"id": 1, "type": "update_project", "project": PROJECT, "patch": one_place}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    window.ask(json!({"id": 2, "type": "subscribe"})).await;
    let mut other_window = crew.api.client().await;
    let subscribe = json!({"id": 1, "type": "subscribe"});
    other_window.ask(subscribe).await;

    let (_, first_session, _) = crew.at_work("has the place").await;
    let (next, session, folder) = crew.at_work("waits").await;
    let (last, last_session, _) = crew.at_work("waits behind it").await;
    let plan = json!({"plan": "do it"});
    let answer = crew
        .worker_calls(first_session, "record_plan", plan.clone())
        .await
        .unwrap();
    assert_eq!(answer["phase"], "implement", "{answer}");

    let answer = crew
        .worker_calls(session, "record_plan", plan.clone())
        .await
        .unwrap();
    let at = |position| json!({"cause": "phase", "phase": "implement", "position": position});
    let waits = at(1);
    assert_eq!(
        (&answer["phase"], &answer["waiting"]),
        (&json!("plan"), &waits),
        "{answer}"
    );
    let of_it = json!({"id": next, "phase": "plan", "waiting": waits});
    assert_eq!(own_task(&crew, session).await, of_it);
    let row = row_when(&mut window, &next, |row| row["waiting"] == waits).await;
    assert_eq!(row["phase"], "plan", "{row}");
    let answer = crew
        .worker_calls(last_session, "record_plan", plan)
        .await
        .unwrap();
    assert_eq!(answer["waiting"], at(2), "{answer}");
    row_when(&mut other_window, &last, |row| row["waiting"] == at(2)).await;
    // It does as it was told: it ends its turn.
    std::fs::write(folder.join(ENDS), "").unwrap();
    until("it is in no turn", async || {
        crew.worker(&next).await["state"] == "idle"
    })
    .await;
    assert_eq!(told_to_read(&folder), 0);

    // The place is free.
    let unit = json!({"session": first_session.to_string()});
    let freed = Instant::now();
    crew.call("close_unit", unit).await.unwrap();
    let both = async {
        tokio::join!(
            row_when(&mut window, &next, |row| row["phase"] == "implement"),
            row_when(&mut other_window, &last, |row| row["waiting"] == at(1)),
        )
    };
    let (row, _) = tokio::time::timeout(Duration::from_secs(5), both)
        .await
        .expect("the windows have the move and the new position within 5 s");
    assert_eq!(row["waiting"], Value::Null, "{row}");
    until("it is told to go on", async || told_to_read(&folder) == 1).await;
    until("it is in a turn", async || {
        crew.worker(&next).await["state"] == "working"
    })
    .await;
    let took = freed.elapsed();
    assert!(took <= Duration::from_secs(60), "SC-001: {took:?}");
    let of_it = json!({"id": next, "phase": "implement", "waiting": null});
    assert_eq!(own_task(&crew, session).await, of_it);
    let inbox = crew
        .worker_calls(session, "read_inbox", json!({}))
        .await
        .unwrap();
    assert_eq!(inbox["events"][0]["type"], "phase_open", "{inbox}");
    crew.d2.state.stop_session(session);
    crew.d2.state.stop_session(last_session);
}
