//! **Send now** from the press in the web client to the message in the transcript, against a real
//! orchestrator, daemon and stand-in CLI (#3218 US1, FR-027).
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::time::Duration;

use crate::structured::{receipting, received_texts};
use crate::ws_send_now::{end_command, received_is};
use crate::ws_turn_queue::{delivered, Rig};

/// US1.1, US1.2, FR-027: the browser sends `m1` and, while its command runs, `q1` now. The command goes on;
/// when it returns the agent has `q1` once, and so has the transcript. `mise run client-e2e-real` runs it and
/// not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_message_is_sent_now_in_the_browser() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let shared = tempfile::tempdir().unwrap();
    let seen = shared.path().join("seen");
    let mut browser = rig.api.browser("send-now");
    let mut browser = browser
        .env("MICOLD_REAL_SEEN", &seen)
        .spawn()
        .expect("npx runs");
    while !seen.exists() {
        let ended = browser.try_wait().unwrap();
        assert_eq!(ended, None, "it ended before the message was handed over");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Written to the agent, which has not read it: its command still runs.
    assert_eq!(delivered(dir), ["m1", "q1"]);
    assert_eq!(received_texts(dir), ["m1"]);
    end_command(dir, 1);
    let ran = browser.wait().await.unwrap();
    assert!(ran.success(), "the browser's part failed: {ran}");
    received_is(dir, &["m1", "q1"]).await;
    assert_eq!(delivered(dir), ["m1", "q1"], "once");
}
