//! The steps of a task on the card of the web client, over the real protocol (#3061 US2, T025).

use super::flow_steps::{missing, pending, CHECK};
use super::flow_worker::commits;
use super::*;

/// US2.2, US2.7, FR-016, FR-017: two windows follow a run of the flow program with the list open, and show a
/// refused report until the review passed. `mise run client-e2e-real` runs it and not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn two_windows_follow_the_steps_of_a_task_in_the_browser() {
    const PULL: u64 = 3061;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, launched) = stand.at_its_steps(&office, CHECK).await;
    let at = stand.worktree(&row);
    let shared = tempfile::tempdir().unwrap();
    let seen = shared.path().join("seen");
    let mut browser = stand.browser("task-steps");
    browser
        .env("MICOLD_REAL_TASK", row.task.as_ref().unwrap())
        .env("MICOLD_REAL_SEEN", &seen);
    let mut browser = browser.spawn().expect("npx runs");
    // The windows have seen `count` states, one after the other.
    let mut saw = async |count: u64| {
        while std::fs::metadata(&seen).map_or(0, |seen| seen.len()) < count {
            let ended = browser.try_wait().unwrap();
            assert_eq!(ended, None, "it ended before state {count}");
            tokio::time::sleep(LOOK).await;
        }
    };

    saw(1).await;
    let (build, _) = launched.step();
    saw(2).await;
    commits(&at, "blue.txt", "blue\n");
    launched.asks(&["done", &build]);
    launched.asks(&["run", &launched.step().0]);
    saw(3).await;
    missing(stand.tries(&row, PULL, pending()).await.0);
    saw(4).await;
    let (review, _) = launched.step();
    launched.asks(&["begin", &review]);
    launched.asks(&["verdict", &review, "clean"]);
    stand.tries(&row, PULL, pending()).await.0.unwrap();
    let ran = browser.wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}
