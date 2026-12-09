//! #2309 M1 (US2, FR-004, FR-006, SC-004): the orchestrator's task book and the boot ids it saw
//! live on its store, so a replaced orchestrator still lists a running task, and tells a daemon
//! that restarted meanwhile from one that did not.
// unix-only: the fixtures run `git`, task sockets and the POSIX stand-in CLI.
#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use crate::linked_daemon::Daemon;
use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{add_org_token, daemon, stand, ORG_TOKEN};
use crate::ws_stateless_restart::{interrupted, project, served};
use crate::ws_support::{fast, Api};

/// A stack with one running location task on `d1`; the orchestrator is then stopped as a deleted
/// pod stops it, and a new one starts on the same data directory. Returns it, the daemon's state
/// and the project id.
async fn replaced_orchestrator() -> (Api, Arc<micold_daemon::state::DaemonState>, String) {
    fake_stream_cli();
    let s = stand();
    crate::mcp::git(
        s.home.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/max-speed/max-speed.git",
        ],
    );
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project(&mut ws).await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let made = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":"terminal"}),
        )
        .await;
    assert_eq!(made["type"], "session_created", "{made}");
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));
    // The write to the store is queued behind the change; give it a moment.
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(ws);
    d.drop_link();
    let state = Arc::clone(&d.state);
    drop(d);
    let dir = api.stop().await;
    // Keep the stand alive for the second orchestrator's daemon.
    std::mem::forget(s);
    (
        Api::start_tokens_in(dir, fast(), |_, _| {}).await,
        state,
        one,
    )
}

/// US2 AS1: the daemon is back with the boot id it had: the task is still running, not lost.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_orchestrator_lists_the_running_task_while_its_daemon_did_not_restart() {
    let (api, state, one) = replaced_orchestrator().await;
    let mut ws = api.client().await;
    let d = Daemon::link_announcing(&api.orchestrator, "d1", state, |_| {});
    d.listed_online(&api.orchestrator).await;
    assert!(
        interrupted(&mut ws, 20).await.is_empty(),
        "running, not interrupted"
    );
    // It is a task of the book (it is interrupted by the next restart), so it was not forgotten.
    let d = crate::ws_stateless_restart::restart(&api, &d, "boot-after").await;
    let listed = interrupted(&mut ws, 21).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["project"], one);
    drop(d);
}

/// US2 AS1, SC-004: the daemon restarted while the orchestrator was down: the task is interrupted.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_orchestrator_lists_the_task_interrupted_when_its_daemon_restarted_too() {
    let (api, state, _) = replaced_orchestrator().await;
    let mut ws = api.client().await;
    let d = Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
        a.boot_id = Some("another-boot".to_owned());
    });
    d.listed_online(&api.orchestrator).await;
    let listed = interrupted(&mut ws, 20).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["daemon"], "d1");
}

/// US2 AS3: with no saved book a first connecting daemon is listed once: its placements are
/// listed on it, as for a restart.
#[tokio::test(flavor = "multi_thread")]
async fn with_no_saved_book_a_first_connecting_daemon_counts_as_restarted() {
    let book = micold_daemon::orchestrator::task_book::TaskBook::default();
    let (_, _, restarted) = book.observe_restart("d1", Some("boot-1"));
    assert!(restarted);
    let (_, _, again) = book.observe_restart("d1", Some("boot-1"));
    assert!(!again, "listed once");
}
