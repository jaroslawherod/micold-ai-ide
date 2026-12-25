//! #2630 E1 (US2, FR-007, SC-002) on kind: an upstream mapped while a session runs reaches that
//! session after `restart_session` ("Restart and refresh configuration"). The session is a real
//! Claude Code session (no model call) started with nothing mapped; the test seeds the conversation
//! the CLI would have recorded for an earlier message, maps an upstream as the Tokens settings do,
//! restarts the session through the client API and proves the session keeps its id and its history
//! and that its binding file now names `micold-<name>` with the relay's address and a token, and no
//! secret.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::json;

use crate::relay::{
    binding_files, default_location, in_daemon, server_entry, start_session, Ending,
};
use crate::resume::{seed_script, DATA, NEWEST_RECORD};
use crate::support::{claude_sessions_lock, cloned_project, ok, ready, Api, DAEMONS};

const URL: &str = "https://github.com/olden/refresh";
const IDENTITY: &str = "remote:github.com/olden/refresh";
const NAME: &str = "refresh-docs";
const MARKER: &str = "restart-refresh-marker-7a1d4c9e02";
/// The `case` pattern of this project's root: where the session's CLI runs.
const ROOT: &str = "*/refresh";

#[test]
fn an_upstream_mapped_while_a_session_runs_reaches_it_after_restart_and_refresh() {
    let Some(cluster) = cluster_or_skip("tokens::restart_refresh") else {
        return;
    };
    let _alone = claude_sessions_lock();
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));
    let project = cloned_project(&api, &mut ws, daemon, URL);
    let location = default_location(&api, &project);
    // A run that failed half-way left it stored: start clean (refused when absent, which is fine).
    let _ = ws.ask(json!({"type":"remove_upstream_credential","name":NAME}));

    // Step 1: a session with nothing mapped, and its earlier message in the CLI's conversation store.
    let session = start_session(&mut ws, daemon, &project, &location);
    let _ending = Ending {
        api: &api,
        daemon,
        sessions: vec![session.clone()],
    };
    api.until("the session's AI CLI", Duration::from_secs(60), || {
        (!binding_files(&cluster).is_empty()).then_some(())
    });
    api.until(
        "the daemon to record the session",
        Duration::from_secs(60),
        || {
            let found = in_daemon(&cluster, &format!("ls {}/sessions/*.json", *DATA));
            (!found.trim().is_empty()).then_some(())
        },
    );
    let seeded = in_daemon(&cluster, &seed_script(ROOT, NEWEST_RECORD));
    let conversation = seeded.trim().to_owned();
    assert!(conversation.ends_with(".jsonl"), "seeded: {seeded:?}");
    assert!(
        binding_files(&cluster)
            .iter()
            .all(|file| !in_daemon(&cluster, &format!("cat {file}"))
                .contains(&format!("micold-{NAME}"))),
        "nothing is mapped yet"
    );

    // Step 2: map an upstream while the session runs (the Tokens settings' add, then the mapping).
    let url = format!(
        "http://fake-github.{}.svc:8080/mcp/{NAME}",
        cluster.namespace
    );
    ok(
        ws.ask(
            json!({"type":"add_upstream_credential","name":NAME,"url":url,
            "auth":{"header":"Authorization","scheme":"Bearer"},"value":MARKER}),
        )
        .expect("add_upstream_credential"),
        "add_upstream_credential",
    );
    ok(
        ws.ask(json!({"type":"map_project_upstreams","project":IDENTITY,"names":[NAME]}))
            .expect("map_project_upstreams"),
        "map_project_upstreams",
    );

    // Step 3: Restart and refresh configuration.
    ok(
        ws.ask(json!({"type":"restart_session","daemon":daemon,"session":session}))
            .expect("restart_session"),
        "restart_session",
    );

    // The restarted session's binding file names the upstream, with the relay's address and a token.
    let binding = api.until(
        "the restarted session's binding file names the mapped server",
        Duration::from_secs(90),
        || {
            binding_files(&cluster).iter().find_map(|file| {
                let text = in_daemon(&cluster, &format!("cat {file}"));
                text.contains(&format!("micold-{NAME}")).then_some(text)
            })
        },
    );
    let entry = server_entry(&binding, &format!("micold-{NAME}"));
    assert_eq!(entry.path, format!("/u/{NAME}"), "{binding}");
    assert!(!entry.token.is_empty(), "{binding}");
    assert!(!binding.contains(MARKER), "a secret in the binding file");

    // The session is the same one, and its earlier message is still in its history.
    let listed = ok(
        ws.ask(json!({"type":"list_sessions"})).expect("list"),
        "list_sessions",
    );
    assert!(
        listed["rows"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|s| s["id"] == json!(session))),
        "the session is not listed after the restart: {listed}"
    );
    let history = in_daemon(&cluster, &format!("cat {conversation}"));
    assert!(
        history.contains("hello"),
        "the history is gone: {history:?}"
    );

    let _ = ws.ask(json!({"type":"remove_upstream_credential","name":NAME}));
}
