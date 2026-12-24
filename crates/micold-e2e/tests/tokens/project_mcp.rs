//! #2277 M4 T039 (US5, FR-019 to FR-022, SC-007) on kind: an MCP server added to a project, as the
//! project card adds it (an upstream credential, then the project's mapping), reaches the project's
//! next session through the credential relay only. A planted marker value is the token: it is in no
//! list answer, no client reply, no orchestrator or daemon log, no audit row, no binding file and no
//! session's environment or command line; replaced and then removed, neither value comes back.

use std::time::Duration;

use micold_e2e::fleet::cluster::http_get;
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::json;

use crate::relay::{
    binding_files, default_location, every_process, in_daemon, server_entry, session_environments,
    start_session,
};
use crate::support::{claude_sessions_lock, cloned_project, ok, ready, Api, DAEMONS};

const URL: &str = "https://github.com/olden/repo";
const IDENTITY: &str = "remote:github.com/olden/repo";
const NAME: &str = "project-mcp";
const MARKER: &str = "project-mcp-marker-3c8e1f0a7b";
const REPLACED: &str = "project-mcp-marker-replaced-6d2b9e";
/// The orchestrator's test-control hook (`MICOLD_AUTH_TEST_CONTROL` in `deploy/environments/e2e/tokens.yaml`).
const CONTROL_PORT: u16 = 9199;

fn assert_no_marker(text: &str, what: &str) {
    for value in [MARKER, REPLACED] {
        assert!(!text.contains(value), "{what} holds the token's value");
    }
}

#[test]
fn a_project_mcp_server_token_reaches_sessions_only_through_the_relay() {
    let Some(cluster) = cluster_or_skip("tokens::project_mcp") else {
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

    // The project card's add: the credential, then the project's mapping.
    let url = format!(
        "http://fake-github.{}.svc:8080/mcp/{NAME}",
        cluster.namespace
    );
    let added = ok(
        ws.ask(
            json!({"type":"add_upstream_credential","name":NAME,"url":url,
            "auth":{"header":"Authorization","scheme":"Bearer"},"value":MARKER}),
        )
        .expect("add_upstream_credential"),
        "add_upstream_credential",
    );
    assert_no_marker(&added.to_string(), "the add's answer");
    let mapped = ok(
        ws.ask(json!({"type":"map_project_upstreams","project":IDENTITY,"names":[NAME]}))
            .expect("map_project_upstreams"),
        "map_project_upstreams",
    );
    let row = mapped["upstreams"]
        .as_array()
        .and_then(|rows| rows.iter().find(|u| u["name"] == NAME).cloned())
        .unwrap_or_else(|| panic!("no {NAME}: {mapped}"));
    assert_eq!(row["saved"], true, "{row}");
    assert_eq!(row["mapped_projects"], json!([IDENTITY]), "{row}");
    for request in ["list_upstream_credentials", "list_project_registry"] {
        let reply = ok(ws.ask(json!({"type":request})).expect(request), request);
        assert_no_marker(&reply.to_string(), request);
    }

    // The next session gets the server through the relay, never the value.
    let session = start_session(&mut ws, daemon, &project, &location);
    let binding = api.until(
        "the session's binding file names the project's server",
        Duration::from_secs(60),
        || {
            binding_files(&cluster).iter().find_map(|file| {
                let text = in_daemon(&cluster, &format!("cat {file}"));
                text.contains(&format!("micold-{NAME}")).then_some(text)
            })
        },
    );
    assert_no_marker(&binding, "the binding file");
    let entry = server_entry(&binding, &format!("micold-{NAME}"));
    assert_eq!(entry.path, format!("/u/{NAME}"), "{binding}");
    assert_no_marker(&session_environments(&cluster), "a session's environment");
    assert_no_marker(&every_process(&cluster), "a process");

    // Replaced, then removed: the old value is gone and neither is shown.
    let replaced = ok(
        ws.ask(json!({"type":"replace_upstream_credential","name":NAME,"value":REPLACED}))
            .expect("replace_upstream_credential"),
        "replace_upstream_credential",
    );
    assert_no_marker(&replaced.to_string(), "the replace's answer");
    let removed = ok(
        ws.ask(json!({"type":"remove_upstream_credential","name":NAME}))
            .expect("remove_upstream_credential"),
        "remove_upstream_credential",
    );
    assert!(
        removed["upstreams"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(|u| u["name"] != NAME)),
        "{removed}"
    );
    ok(
        ws.ask(json!({"type":"end_session","daemon":daemon,"session":session}))
            .expect("end_session"),
        "end_session",
    );

    // SC-007: no log, audit row or client reply holds either value; the audit names the server.
    for (what, log) in [
        ("orchestrator", cluster.logs("orchestrator", false)),
        (
            "daemon",
            micold_e2e::fleet::daemons::logs(&cluster, daemon, false),
        ),
    ] {
        assert_no_marker(&log.expect("log"), &format!("the {what} log"));
    }
    let (_forward, control) = api.pod_port(CONTROL_PORT);
    let (status, audit) = http_get(control, "/audit").expect("the audit hook answers");
    assert_eq!(status, 200, "{audit}");
    assert_no_marker(&audit, "the audit");
    assert!(audit.contains(NAME), "the audit names the server: {audit}");
    for reply in ws.replies() {
        assert_no_marker(reply, "a client reply");
    }
}
