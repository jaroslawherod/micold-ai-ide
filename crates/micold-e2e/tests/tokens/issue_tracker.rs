//! #2341 M1 T006 (US1, FR-001, FR-006, FR-015) on kind: a project's issue tracker and Jira token are
//! saved over the client API on the real stack. `list_project_registry` reads the tracker back and
//! reports `jira_token_saved` true without the value; another project is unchanged; the token value
//! appears nowhere in the orchestrator's log (`secret_scan`); deleting the project must name the
//! "Jira API token" credential, and then the token file under the orchestrator's data directory is
//! gone (counted in `jira-tokens/`, one file per saved token, through daemon-0: the orchestrator's
//! distroless image has no shell, and the daemons mount the same data volume).

use std::time::Duration;

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;
use micold_e2e::secret_scan::SecretScan;
use micold_e2e::ws::Ws;
use serde_json::{json, Value};

use crate::support::{ready, Api, DAEMONS};

const WITH_TOKEN: &str = "remote:github.com/olden/tracker-jira";
const OTHER: &str = "remote:github.com/olden/tracker-other";
const TOKEN_VALUE: &str = "jira-e2e-token-4f9a1c7d2b";
/// The credential name a delete must echo (`jira_tokens::CREDENTIAL_NAME`).
const CREDENTIAL: &str = "Jira API token";
/// The orchestrator's data directory as the daemon containers see it: the persistent data volume
/// (`ci/tokens.yaml`) is mounted at `/var/lib/micold` in the orchestrator, which has no shell to
/// list it, and at `/var/lib/micold-daemons` in each daemon (`micold.daemonMount`).
const ORCHESTRATOR_DATA: &str = "/var/lib/micold-daemons";

fn row_of(reply: &Value, identity: &str) -> Value {
    reply["projects"]
        .as_array()
        .and_then(|rows| rows.iter().find(|p| p["identity"] == identity).cloned())
        .unwrap_or_else(|| panic!("no {identity}: {reply}"))
}

fn registry_row(api: &Api, ws: &mut Ws, identity: &str) -> Value {
    let reply = api.check(
        ws.ask(json!({"type":"list_project_registry"}))
            .expect("list_project_registry"),
        "list_project_registry",
    );
    row_of(&reply, identity)
}

/// How many token files `jira_tokens::JiraTokenStore` keeps (`jira-tokens/<hex sha256 of identity>`).
/// Counted rather than named: the suite does not hash the identity itself.
fn token_files(cluster: &Cluster) -> usize {
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let script = format!("ls -A '{ORCHESTRATOR_DATA}/jira-tokens' 2>/dev/null | wc -l");
    let out = cluster
        .exec(&pod, "daemon-0", &["sh", "-c", &script])
        .expect("exec in daemon-0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout.trim().parse().unwrap_or_else(|e| {
        panic!(
            "a file count ({e}): stdout {stdout:?}, stderr {:?}",
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

#[test]
fn a_projects_tracker_and_jira_token_are_saved_read_back_hidden_and_removed_with_it() {
    let Some(cluster) = cluster_or_skip("tokens::issue_tracker") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    api.wait_online(DAEMONS[0], Duration::from_secs(120));

    // Two registry projects; only the first is given a tracker and a token.
    api.check(
        ws.ask(json!({"type":"update_project","project":OTHER,"patch":{}}))
            .expect("update_project other"),
        "update_project other",
    );
    let before = registry_row(&api, &mut ws, OTHER);
    let files = token_files(&cluster);
    let saved = api.check(
        ws.ask(
            json!({"type":"update_project","project":WITH_TOKEN,"patch":{
            "tracker":{"kind":"jira","github":{},"origin":"user"},
            "jira":{"connection":{"site":"https://acme.atlassian.net","project_key":"APP",
                "email":"dev@acme.test"}}}}),
        )
        .expect("update_project"),
        "update_project",
    );
    assert_eq!(row_of(&saved, WITH_TOKEN)["jira_token_saved"], false);
    let token = api.check(
        ws.ask(json!({"type":"set_project_jira_token","project":WITH_TOKEN,"token":TOKEN_VALUE}))
            .expect("set_project_jira_token"),
        "set_project_jira_token",
    );
    assert_eq!(token["type"], "jira_token", "{token}");
    assert_eq!(token["saved"], true, "{token}");

    // Read back: the tracker and `jira_token_saved`, never the value; the other project is unchanged.
    let listed = api.check(
        ws.ask(json!({"type":"list_project_registry"}))
            .expect("list_project_registry"),
        "list_project_registry",
    );
    let row = row_of(&listed, WITH_TOKEN);
    assert_eq!(row["tracker"]["kind"], "jira", "{row}");
    assert_eq!(row["tracker"]["origin"], "user", "{row}");
    assert_eq!(row["jira_token_saved"], true, "{row}");
    assert!(
        !listed.to_string().contains(TOKEN_VALUE),
        "the value is never listed"
    );
    assert_eq!(
        row_of(&listed, OTHER),
        before,
        "the other project is unchanged"
    );
    assert_eq!(
        token_files(&cluster),
        files + 1,
        "the token is one file in the orchestrator's data directory"
    );

    // The value is in no orchestrator log line.
    let log = cluster.logs("orchestrator", false).expect("the log");
    SecretScan::new()
        .secret("project Jira token", TOKEN_VALUE)
        .assert_none(&[
            ("orchestrator log", &log),
            ("registry reply", &listed.to_string()),
        ]);

    // Delete: refused until the confirmation names the credential, then the token file is gone.
    let refused = ws
        .ask(json!({"type":"delete_project","project":WITH_TOKEN}))
        .expect("delete_project");
    assert_eq!(refused["type"], "error", "{refused}");
    assert_eq!(refused["reason"], "credentials_changed", "{refused}");
    assert!(refused.to_string().contains(CREDENTIAL), "{refused}");
    assert_eq!(
        token_files(&cluster),
        files + 1,
        "a refused delete keeps the token"
    );
    let deleted = api.check(
        ws.ask(json!({"type":"delete_project","project":WITH_TOKEN,
            "remove_credentials":[CREDENTIAL]}))
            .expect("delete_project"),
        "delete_project",
    );
    assert!(
        deleted["projects"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(|p| p["identity"] != WITH_TOKEN)),
        "{deleted}"
    );
    assert_eq!(
        token_files(&cluster),
        files,
        "the token file is gone with the project"
    );
    let _ = ws.ask(json!({"type":"delete_project","project":OTHER,"remove_credentials":[]}));
}
