//! The flow of a project in the settings of the web client, over the real protocol (#3061 US3, T032).

use super::flow_start::FLOW;
use super::*;

/// Steps of the project's own, and an action left out.
const OWN: &str = "framework = 1\npreset = \"light\"\n\
    [actions.check]\nreplace = { run = \"make test\" }\n\
    [actions.review]\nskip = \"Reviews happen on GitHub.\"\n";

/// US3.1, US3.3, US3.6, FR-026: the settings have the project's own steps with the commit they were read
/// from, and every mistake once one is merged and the flow is read again. `mise run client-e2e-real` runs
/// it and not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn the_settings_show_a_projects_flow_and_its_mistake_in_the_browser() {
    let (stand, office) = Stand::with_office().await;
    let wrong = "framework = 1\npreset = \"light\"\n[actions.chek]\nskip = \"no\"\n\
                 [actions.hand-off]\nskip = \"no\"\n";
    // The words of the mistakes are those of a refused start.
    stand.has_flow(&[(FLOW, wrong)]);
    let task = stand.enqueue(&office, "one").await;
    let (error, _) = stand.refused(&office, &task).await;
    let mistakes: Vec<&str> = error.message.lines().skip(1).collect();
    assert_eq!(mistakes.len(), 2, "{error:?}");
    let commit = stand.has_flow(&[(FLOW, OWN)]);

    let shared = tempfile::tempdir().unwrap();
    let seen = shared.path().join("seen");
    let mut browser = stand.browser("project-flow");
    browser
        .env("MICOLD_REAL_PROJECT", A)
        .env("MICOLD_REAL_COMMIT", &commit)
        .env("MICOLD_REAL_MISTAKES", json!(mistakes).to_string())
        .env("MICOLD_REAL_SEEN", &seen);
    let mut browser = browser.spawn().expect("npx runs");
    while !seen.exists() {
        let ended = browser.try_wait().unwrap();
        assert_eq!(ended, None, "it ended before the settings had the flow");
        tokio::time::sleep(LOOK).await;
    }
    stand.has_flow(&[(FLOW, wrong)]);
    std::fs::remove_file(&seen).unwrap();
    let ran = browser.wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
}
