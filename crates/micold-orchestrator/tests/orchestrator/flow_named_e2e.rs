//! A task of the Spec Kit preset on the board of the web client, over the real protocol (#3062 US1, T016).

use super::flow_epic::{a_plan_is_written, plan, TWO};
use super::flow_feature::a_feature_is_built;
use super::flow_named::Task;
use super::flow_worker::{commits, Launched};
use super::*;

/// US1.1, FR-014: a labelled bug from its start to merged, with the flow on its card and in the dialog Steps, and no
/// step of another flow there. `mise run client-e2e-real` runs it and not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_labelled_bug_shows_its_flow_from_start_to_merge_in_the_browser() {
    const ISSUE: u64 = 3111;
    const PULL: u64 = 3211;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let check = "[actions.check]\nafter = [{ run = \"echo checked\" }]\n";
    let task = Task::with_flow(&stand, &office, ISSUE, &["flow:bug"], check).await;
    let shared = tempfile::tempdir().unwrap();
    let seen = shared.path().join("seen");
    let mut browser = stand.browser("named-flow");
    browser
        .env("MICOLD_REAL_TASK", task.row.task.as_ref().unwrap())
        .env("MICOLD_REAL_SEEN", &seen);
    let mut browser = browser.spawn().expect("npx runs");
    // The window has seen `count` states, one after the other.
    let mut saw = async |count: u64| {
        while std::fs::metadata(&seen).map_or(0, |seen| seen.len()) < count {
            let ended = browser.try_wait().unwrap();
            assert_eq!(ended, None, "it ended before state {count}");
            tokio::time::sleep(LOOK).await;
        }
    };

    saw(1).await;
    task.launched.asks(&["next"]);
    task.chooses(&stand, "bug", "label", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(&stand).await;
    let at = stand.worktree(&task.row);
    commits(&at, "blue.txt", "blue\n");
    task.launched.walks(&["at", "implement"]);
    // US7.1: the check fails, the task comes back and goes by the step `triage-red`, which finds the code at fault.
    let red = json!({"checks": [{"name": "test", "conclusion": "FAILURE"}]});
    stand.reports(&task.row, PULL, red).await;
    stand.returned(&task.row).await;
    task.launched.asks(&["returned", "red"]);
    commits(&at, "blue.txt", "bluer\n");
    let did = task.launched.walks(&["next"]);
    assert!(did.iter().any(|(name, _)| name == "triage-red"), "{did:?}");
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    stand.reports(&task.row, PULL, green).await;
    saw(2).await;
    stand.is_merged(&office, &task.row, PULL).await;
    stand.is_asked(&task.row, 1).await;
    Launched::last_in(&at).walks(&["at", "done"]);
    // The task is Done once its hand-off is reported (#3159).
    let report = json!({"prs_merged": true, "issue": "closed", "body": "each line holds"});
    stand
        .worker_says(&task.row, "report_hand_off", report)
        .await
        .unwrap();
    let ran = browser.wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}

/// US2, FR-014: a feature is a design task and two milestone tasks; the dialog Steps of each card names its own
/// flow and has no step of another one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_feature_shows_the_flow_of_each_of_its_tasks_in_the_browser() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let tasks = a_feature_is_built(&stand, &office, 3145, 3261).await;
    let ids: Vec<&str> = tasks
        .iter()
        .map(|task| task.row.task.as_deref().unwrap())
        .collect();
    let mut browser = stand.browser("named-flow");
    browser.env("MICOLD_REAL_FEATURE", ids.join(","));
    let ran = browser.spawn().expect("npx runs").wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}

/// US8, FR-014, FR-015: the card of a `plan` task names its flow, its dialog Steps has the steps of an epic alone,
/// and the settings of the project say which steps are for the flow `plan`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_plan_task_shows_its_flow_on_the_card_and_in_the_settings_in_the_browser() {
    const EPIC: u64 = 3166;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (task, did) = a_plan_is_written(&stand, &office, EPIC, &plan(EPIC, &TWO)).await;
    let mut listed = task.listed("plan");
    assert_eq!(listed.pop().as_deref(), Some("open-flow-pr"));
    assert_eq!(did, listed);
    let mut browser = stand.browser("named-flow");
    browser
        .env("MICOLD_REAL_PLAN", task.row.task.as_ref().unwrap())
        .env("MICOLD_REAL_PROJECT", A);
    let ran = browser.spawn().expect("npx runs").wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}
