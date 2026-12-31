//! #3247 end to end: the settings of one coordinator, over the real sockets and a scripted GitHub.

use super::*;

/// The session of the second coordinator.
const LOOSE: &str = "7b1f3a52-0000-4000-8000-000000000002";

/// US1, FR-003, FR-009: two coordinators work in one project that requires approval. The one set to
/// "not required" has its green pull request merged; the other's waits for the owner.
#[tokio::test(flavor = "multi_thread")]
async fn one_coordinator_merges_without_approval_and_the_other_waits() {
    let rig = Rig::start().await;
    let loose = rig.coordinator("loose", LOOSE).await;
    let set = json!({"id": 6, "type": "set_coordinator_setting", "coordinator": loose,
        "setting": "approval", "value": "not_required",
        "confirm": {"projects": [PROJECT], "tasks": []}});
    let set = rig.api.client().await.ask(set).await;
    assert_eq!(set["type"], "coordinator", "{set}");

    // The one that waits is green first, so the gate has seen it by the time the other merged.
    let waits = rig.enqueue("Fix the login").await;
    let dir = rig.start_worker(&waits).await;
    at_work(&dir).await;
    rig.to_ci(&waits, rig.pull).await;
    rig.checks(rig.pull, "h1", Some("SUCCESS"), Value::Null)
        .await;
    until("the first task waits for review", 30, async || {
        rig.item(&waits).await.phase_text() == "review_ship"
    })
    .await;

    // A number no other rig of this process has.
    let other = rig.pull + 1000;
    let merges = rig.enqueue_as(LOOSE, "Fix the logout").await;
    let dir = rig.start_worker_as(LOOSE, &merges).await;
    at_work(&dir).await;
    rig.to_ci(&merges, other).await;
    rig.checks(other, "h1", Some("SUCCESS"), Value::Null).await;
    until("the second task is merged", 30, async || {
        rig.item(&merges).await.phase_text() == "handoff"
    })
    .await;
    assert!(!rig.item(&merges).await.merged_without_approval);

    assert_eq!(rig.item(&waits).await.phase_text(), "review_ship");
    // Only a merge by somebody else moves it now, or the owner's approval.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(rig.item(&waits).await.phase_text(), "review_ship");
}

/// US5 1: two coordinators work in one project; only the one with auto-start on has its task started
/// by itself, although the other's task is first in the queue.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_coordinator_with_auto_start_has_its_task_started() {
    let rig = Rig::start().await;
    let eager = rig.coordinator("eager", LOOSE).await;
    let waits = rig.enqueue("Fix the login").await;
    let set = json!({"id": 6, "type": "set_coordinator_setting", "coordinator": eager,
        "setting": "auto_start", "value": "on"});
    let set = rig.api.client().await.ask(set).await;
    assert_eq!(set["type"], "coordinator", "{set}");

    let starts = rig.enqueue_as(LOOSE, "Fix the logout").await;
    until("the second task starts by itself", 30, async || {
        rig.item(&starts).await.unit.is_some()
    })
    .await;
    at_work(&rig.folder(&starts).await).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(rig.item(&waits).await.unit.is_none());
}

/// Sets the approval of `task` as the owner, with the confirmation that the server asks for.
async fn set_task_approval(rig: &Rig, task: &str, value: &str) {
    let mut set = json!({"id": 7, "type": "set_task_setting", "task": task,
        "setting": "approval", "value": value});
    let mut ws = rig.api.client().await;
    let mut answer = ws.ask(set.clone()).await;
    if answer["type"] == "confirmation_outdated" {
        let shown = &answer["preview"];
        set["confirm"] = json!({"projects": shown["projects"], "tasks": shown["tasks"]});
        answer = ws.ask(set).await;
    }
    assert_eq!(answer["type"], "task", "{answer}");
}

/// Enqueues `title` for the issue number `issue`.
async fn enqueue_for(rig: &Rig, title: &str, issue: u64) -> String {
    let args = json!({"project": PROJECT, "title": title, "brief": "go",
        "issue": {"number": issue}});
    let made = rig.call("enqueue_task", args).await.unwrap();
    made["id"].as_str().unwrap().to_owned()
}

/// US2, FR-039: "required" set on a task outlives its cancellation. A later task of the same issue
/// still waits for the owner, under a coordinator that merges without approval.
#[tokio::test(flavor = "multi_thread")]
async fn required_on_a_cancelled_task_binds_a_later_task_of_its_issue() {
    let rig = Rig::start().await;
    let loose = rig.coordinator("loose", LOOSE).await;
    let set = json!({"id": 6, "type": "set_coordinator_setting", "coordinator": loose,
        "setting": "approval", "value": "not_required",
        "confirm": {"projects": [PROJECT], "tasks": []}});
    let set = rig.api.client().await.ask(set).await;
    assert_eq!(set["type"], "coordinator", "{set}");

    let first = enqueue_for(&rig, "Fix the login", 8).await;
    set_task_approval(&rig, &first, "required").await;
    rig.call("cancel_task", json!({"task": first}))
        .await
        .unwrap();

    let args = json!({"project": PROJECT, "title": "Fix the login again", "brief": "go",
        "issue": {"number": 8}});
    let made = rig.call_as(LOOSE, "enqueue_task", args).await.unwrap();
    let later = made["id"].as_str().unwrap().to_owned();
    let dir = rig.start_worker_as(LOOSE, &later).await;
    at_work(&dir).await;
    rig.to_ci(&later, rig.pull).await;
    rig.checks(rig.pull, "h1", Some("SUCCESS"), Value::Null)
        .await;
    until("the later task waits for review", 30, async || {
        rig.item(&later).await.phase_text() == "review_ship"
    })
    .await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(rig.item(&later).await.phase_text(), "review_ship");
}

/// US2, FR-018: in a project that requires approval, a task set to "not required" is merged.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_set_not_required_is_merged_in_a_project_that_requires_approval() {
    let rig = Rig::start().await;
    let task = rig.enqueue("Fix the login").await;
    set_task_approval(&rig, &task, "not_required").await;
    let dir = rig.start_worker(&task).await;
    at_work(&dir).await;
    rig.to_ci(&task, rig.pull).await;
    rig.checks(rig.pull, "h1", Some("SUCCESS"), Value::Null)
        .await;
    until("the task is merged", 30, async || {
        rig.item(&task).await.phase_text() == "handoff"
    })
    .await;
    assert!(!rig.item(&task).await.merged_without_approval);
}
