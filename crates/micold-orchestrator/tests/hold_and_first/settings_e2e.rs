//! #3247 end to end: the approval of one coordinator, over the real sockets and a scripted GitHub.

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
    until("the second task is merged and done", 30, async || {
        rig.item(&merges).await.phase_text() == "done"
    })
    .await;
    assert!(!rig.item(&merges).await.merged_without_approval);

    assert_eq!(rig.item(&waits).await.phase_text(), "review_ship");
    // Only a merge by somebody else moves it now, or the owner's approval.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(rig.item(&waits).await.phase_text(), "review_ship");
}
