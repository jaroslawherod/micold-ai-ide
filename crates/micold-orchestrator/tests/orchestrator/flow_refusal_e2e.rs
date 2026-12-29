//! Why a start was refused, on the card of the web client over the real protocol (#3060 US4, T047).

use super::flow_start::{FLOW, LIGHT};
use super::*;

/// US4.1, US4.3, US4.4, FR-022: the card has every mistake in the words of the coordinator's answer, and loses
/// them with the next start that succeeds. `mise run client-e2e-real` runs it and not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_refused_start_shows_its_mistakes_in_the_browser() {
    let (stand, office) = Stand::with_office().await;
    let wrong = "framework = 1\npreset = \"light\"\n[actions.chek]\nskip = \"no\"\n\
                 [actions.hand-off]\nskip = \"no\"\n";
    stand.has_flow(&[(FLOW, wrong)]);
    let task = stand.enqueue(&office, "one").await;
    let (error, _) = stand.refused(&office, &task).await;
    let mistakes: Vec<&str> = error.message.lines().skip(1).collect();
    assert_eq!(mistakes.len(), 2, "{error:?}");
    let shared = tempfile::tempdir().unwrap();
    let seen = shared.path().join("seen");
    let mut browser = stand.browser("flow-refusal");
    browser
        .env("MICOLD_REAL_TASK", &task)
        .env("MICOLD_REAL_MISTAKES", json!(mistakes).to_string())
        .env("MICOLD_REAL_SEEN", &seen);
    let mut browser = browser.spawn().expect("npx runs");
    while !seen.exists() {
        let ended = browser.try_wait().unwrap();
        assert_eq!(ended, None, "it ended before the card had the mistakes");
        tokio::time::sleep(LOOK).await;
    }
    stand.has_flow(&[(FLOW, LIGHT)]);
    stand.begins(&office, &task).await.unwrap();
    let ran = browser.wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}
