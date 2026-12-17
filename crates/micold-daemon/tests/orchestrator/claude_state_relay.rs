//! #1952 (FR-005, FR-011, SC-003): a daemon's Claude state reaches the owner through the
//! orchestrator as the daemon holds it, and a refresh runs the daemon's check again. An older
//! daemon reports nothing: absent, which a client shows as unknown, never signed in.
// unix-only: the stand-in `claude` is a `#!/bin/sh` script, made executable with `PermissionsExt`.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use micold_daemon::claude_state::Probe;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::ws_support::Api;

const SIGNED_IN: &str = r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","email":"someone@example.com"}"#;

/// A stand-in `claude` that prints `stdout`.
fn stand_in(dir: &Path, stdout: &str) -> Probe {
    let path = dir.join("claude");
    std::fs::write(&path, format!("#!/bin/sh\nprintf '%s' '{stdout}'\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Probe {
        program: path.into_os_string(),
        env: Vec::new(),
        timeout: Duration::from_secs(5),
        configured: None,
    }
}

async fn detail_of(ws: &mut crate::ws_support::Ws, id: u64, daemon: &str) -> Value {
    let reply = ws.ask(json!({"id":id,"type":"list_daemon_details"})).await;
    reply["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == daemon).cloned())
        .unwrap_or_else(|| panic!("no row for {daemon}: {reply}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_state_direct_and_orchestrated_reports_are_equal() {
    let home = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let (_daemon, state) = api
        .daemon_and_state("d1", catalog(home.path(), vec![]))
        .await;
    let mut ws = api.client().await;

    // A signed-in daemon: the refresh runs its check and answers with what it now holds.
    state
        .check_claude_state_with(stand_in(bin.path(), SIGNED_IN))
        .await;
    let held = state.claude_state().current().expect("a report");
    let direct = serde_json::to_value(&held).unwrap();
    assert_eq!(direct["state"], "signed_in");
    assert_eq!(direct["method"], "own_sign_in");
    let relayed = ws
        .ask(json!({"id":1,"type":"refresh_claude_state","daemon":"d1"}))
        .await;
    assert_eq!(relayed["type"], "claude_state", "{relayed}");
    let after = serde_json::to_value(state.claude_state().current().unwrap()).unwrap();
    assert_eq!(
        relayed["report"], after,
        "the answer is the daemon's report"
    );
    let row = detail_of(&mut ws, 2, "d1").await;
    assert_eq!(row["claude_state"], after, "{row}");
    assert!(
        !row.to_string().contains("someone@example.com"),
        "no account field: {row}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_state_an_older_daemon_yields_absent_not_signed_in() {
    let home = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.older_daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;

    let refused = ws
        .ask(json!({"id":1,"type":"refresh_claude_state","daemon":"d1"}))
        .await;
    assert_eq!(refused["type"], "error", "{refused}");
    let row = detail_of(&mut ws, 2, "d1").await;
    assert!(row.get("claude_state").is_none(), "{row}");
}
