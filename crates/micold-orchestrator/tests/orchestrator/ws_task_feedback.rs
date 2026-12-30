//! #3178: `send_task_feedback` over `/api/ws`, to the worker of a started task: the note, the draft
//! comments of its worktree, and each refusal, after which nothing is marked sent.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::ws_default_models::starts::{Rig, PROJECT};

/// The location of the worker of `task` and its project, once the session is listed.
async fn location_of(rig: &mut Rig, task: &Value) -> (Value, Value) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let reply = rig.ask(json!({"type":"subscribe"})).await;
        let snapshot = &reply["snapshot"];
        let list = |key: &str| snapshot[key].as_array().cloned().unwrap_or_default();
        let session = list("tasks")
            .into_iter()
            .find(|t| t["id"] == *task)
            .map(|t| t["session"].clone());
        let location = list("sessions")
            .into_iter()
            .find(|s| Some(&s["id"]) == session.as_ref())
            .map(|s| s["location_id"].clone());
        let found = list("locations")
            .into_iter()
            .find(|l| Some(&l["id"]) == location.as_ref());
        if let Some(found) = found {
            return (found["project_id"].clone(), found["id"].clone());
        }
        assert!(Instant::now() < deadline, "no session: {snapshot}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn feedback(task: &Value, more: Value) -> Value {
    let mut request = json!({"type":"send_task_feedback","task":task});
    for (key, value) in more.as_object().into_iter().flatten() {
        request[key] = value.clone();
    }
    request
}

#[tokio::test(flavor = "multi_thread")]
async fn feedback_reaches_the_worker_of_a_started_task_or_is_refused_with_its_reason() {
    let mut rig = Rig::start().await;
    let c = rig.coordinator("api", Value::Null).await;
    let new = |title: &str| json!({"project":PROJECT,"title":title,"brief":"go"});
    let task = rig.call(&c, "enqueue_task", new("Paging")).await["id"].clone();
    let queued = rig.call(&c, "enqueue_task", new("Search")).await["id"].clone();
    rig.call(&c, "start_task", json!({"task":task})).await;
    let (project, location) = location_of(&mut rig, &task).await;

    let note = json!({"note":"Rename it."});
    let large = "x".repeat(16 * 1024 + 1);
    for (request, reason) in [
        (feedback(&json!("nobody"), note.clone()), "not_found"),
        (feedback(&queued, note.clone()), "no_worker"),
        (feedback(&task, json!({"note":"  "})), "note_required"),
        (feedback(&task, json!({"note":large})), "too_large"),
        (
            feedback(&task, json!({"note":"n","request_changes":true})),
            "not_in_review",
        ),
    ] {
        let refused = rig.try_ask(request).await;
        assert_eq!(refused["reason"], reason, "{refused}");
    }

    let sent = rig.ask(feedback(&task, note.clone())).await;
    assert_eq!(sent["type"], "task", "{sent}");
    assert_eq!(sent["task"]["phase"], "plan", "{sent}");

    let at = |kind: &str| json!({"type":kind,"daemon":"d1","project":project,"location":location});
    let mut add = at("edit_review");
    add["edit"] = json!({"kind":"add","path":"a.txt","side":"new","start":1,"end":1,
        "quote":["one"],"text":"Here."});
    rig.ask(add).await;

    // A pull request that cannot be read sends nothing, and leaves the comment a draft.
    let unread = json!({"note":"n","with_comments":true,"pr":7});
    let refused = rig.try_ask(feedback(&task, unread)).await;
    assert_eq!(refused["reason"], "offline", "{refused}");
    let held = rig.ask(at("get_review")).await;
    assert_eq!(held["comments"][0]["status"], "draft", "{held}");

    rig.ask(feedback(&task, json!({"with_comments":true})))
        .await;
    let held = rig.ask(at("get_review")).await;
    assert_eq!(held["comments"][0]["status"], "sent", "{held}");

    rig.ask(json!({"type":"hold_task","task":task})).await;
    let refused = rig.try_ask(feedback(&task, note)).await;
    assert_eq!(refused["reason"], "on_hold", "{refused}");
}
