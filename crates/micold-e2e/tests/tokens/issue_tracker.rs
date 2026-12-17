//! #2341 M1 T006 (US1, FR-001, FR-006, FR-015) on kind: a project's issue tracker and Jira token are
//! saved over the client API on the real stack. `list_project_registry` reads the tracker back and
//! reports `jira_token_saved` true without the value; another project is unchanged; the token value
//! appears nowhere in the orchestrator's log (`secret_scan`); deleting the project must name the
//! "Jira API token" credential, and then the token file under the orchestrator's data directory is
//! gone (counted in `jira-tokens/`, one file per saved token, through daemon-0: the orchestrator's
//! distroless image has no shell, and the daemons mount the same data volume).
//!
//! #2341 M2 T016 (SC-001, FR-009, FR-010, FR-011): three projects on one daemon, one per tracker, each
//! list reads only its own tracker's fake and the *None* project asks neither fake.
//!
//! #2341 M3 T027 (US3 scenario 3, FR-010): an agent's MCP `create_worktree` with `github_issue` in a
//! *Jira* project is refused, naming the project's tracker setting, and makes no worktree.

use std::time::Duration;

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;
use micold_e2e::secret_scan::SecretScan;
use micold_e2e::ws::Ws;
use serde_json::{json, Value};

use crate::mcp_structured::claude_caller;
use crate::support::{
    claude_sessions_lock, cloned_project, forget_tokens_of, ready, token_id, Api, DAEMONS,
};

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

const JIRA_URL: &str = "https://github.com/olden/repo";
const JIRA_PROJECT: &str = "remote:github.com/olden/repo";
const GITHUB_URL: &str = "https://github.com/octo/repo";
const GITHUB_PROJECT: &str = "remote:github.com/octo/repo";
const NONE_URL: &str = "https://github.com/initech/core";
const NONE_PROJECT: &str = "remote:github.com/initech/core";
/// The owner of the override repository `hooli/issues`; the fake GitHub's issue list serves any
/// repository to a `fake-good*` token, and the orchestrator picks the token declared for the owner.
const HOOLI: &str = "fake-good-hooli-0123456789";
const INITECH: &str = "fake-good-initech-0123456789";
const JIRA_TOKEN: &str = "fake-good-jira-0123456789";

/// How many requests the fake has seen from Jira and from GitHub (GraphQL and REST).
fn tracker_requests(api: &Api) -> (usize, usize) {
    let rows = api.fake_requests().expect("the fake's log");
    let path = |r: &Value| r["path"].as_str().unwrap_or_default().to_owned();
    let jira = rows
        .iter()
        .filter(|r| micold_e2e::fake_jira::is_jira_path(&path(r)))
        .count();
    let github = rows
        .iter()
        .filter(|r| path(r) == "/graphql" || path(r).starts_with("/repos/"))
        .count();
    (jira, github)
}

/// Saves a tracker (and a Jira connection when `jira`) on registry project `identity`.
fn choose(api: &Api, ws: &mut Ws, identity: &str, tracker: Value, jira: bool) {
    let mut patch = json!({ "tracker": tracker });
    if jira {
        patch["jira"] = json!({"connection":{"site":"https://acme.atlassian.net",
            "project_key":"KEY","email":"dev@acme.test"}});
    }
    api.check(
        ws.ask(json!({"type":"update_project","project":identity,"patch":patch}))
            .expect("update_project"),
        "update_project",
    );
}

fn list(ws: &mut Ws, kind: &str, daemon: &str, project: &str) -> Value {
    ws.ask(json!({"type":kind,"daemon":daemon,"project":project}))
        .expect(kind)
}

fn refused(reply: &Value, reason: &str) {
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["reason"], reason, "{reply}");
}

/// Forgets `project` on `daemon` and deletes its registry row, so the next test of the suite finds
/// it as new (a patch cannot unset a tracker).
fn retire(api: &Api, ws: &mut Ws, daemon: &str, project: &str, identity: &str, creds: &[&str]) {
    api.check(
        ws.ask(json!({"type":"forget_project","daemon":daemon,"project":project}))
            .expect("forget_project"),
        "forget_project",
    );
    api.until(
        &format!("{identity} to be deleted"),
        Duration::from_secs(60),
        || {
            let reply = ws
                .ask(json!({"type":"delete_project","project":identity,
                    "remove_credentials":creds}))
                .ok()?;
            (reply["type"] != "error").then_some(())
        },
    );
}

#[test]
fn each_projects_tracker_decides_which_fake_its_issue_and_ticket_lists_read() {
    let Some(cluster) = cluster_or_skip("tokens::issue_tracker") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));

    // A token for the override repository's owner, and one to clone the private *None* project.
    forget_tokens_of(&api, &mut ws, "hooli");
    forget_tokens_of(&api, &mut ws, "initech");
    let mut tokens = Value::Null;
    for (name, value, owner) in [("hooli", HOOLI, "hooli"), ("initech", INITECH, "initech")] {
        tokens = api.check(
            ws.ask(json!({"type":"add_github_token","name":name,"value":value,"owner":owner}))
                .expect("add_github_token"),
            name,
        );
    }
    let jira = cloned_project(&api, &mut ws, daemon, JIRA_URL);
    let github = cloned_project(&api, &mut ws, daemon, GITHUB_URL);
    let none = cloned_project(&api, &mut ws, daemon, NONE_URL);

    choose(
        &api,
        &mut ws,
        JIRA_PROJECT,
        json!({"kind":"jira","github":{},"origin":"user"}),
        true,
    );
    api.check(
        ws.ask(
            json!({"type":"set_project_jira_token","project":JIRA_PROJECT,
            "token":JIRA_TOKEN}),
        )
        .expect("set_project_jira_token"),
        "set_project_jira_token",
    );
    choose(
        &api,
        &mut ws,
        GITHUB_PROJECT,
        json!({"kind":"githubIssues","github":{"repository":"hooli/issues"},"origin":"user"}),
        false,
    );
    choose(
        &api,
        &mut ws,
        NONE_PROJECT,
        json!({"kind":"none","github":{},"origin":"user"}),
        false,
    );

    // Jira: its tickets from the fake Jira, newest first; issues refused, and GitHub is not asked.
    let (jira_before, github_before) = tracker_requests(&api);
    let tickets = api.check(list(&mut ws, "list_tickets", daemon, &jira), "list_tickets");
    assert_eq!(tickets["type"], "tickets", "{tickets}");
    let keys: Vec<&str> = tickets["tickets"]
        .as_array()
        .map(|rows| rows.iter().filter_map(|t| t["key"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(keys, ["KEY-2", "KEY-1"], "{tickets}");
    refused(
        &list(&mut ws, "list_issues", daemon, &jira),
        "tracker_other",
    );
    let (jira_after, github_after) = tracker_requests(&api);
    assert!(jira_after > jira_before, "the orchestrator asked Jira");
    assert_eq!(github_after, github_before, "Jira asked GitHub nothing");

    // GitHub issues: the override repository's issues with its owner's token; tickets refused, and
    // Jira is not asked.
    let graphql_before = api.fake_authorizations("/graphql").len();
    let issues = api.check(list(&mut ws, "list_issues", daemon, &github), "list_issues");
    assert_eq!(issues["type"], "issues", "{issues}");
    let numbers: Vec<i64> = issues["issues"]
        .as_array()
        .map(|rows| rows.iter().filter_map(|i| i["number"].as_i64()).collect())
        .unwrap_or_default();
    assert_eq!(numbers, [12, 7], "{issues}");
    let reads = api
        .fake_authorizations("/graphql")
        .split_off(graphql_before);
    assert!(
        !reads.is_empty() && reads.iter().all(|a| *a == format!("Bearer {HOOLI}")),
        "every read used the override owner's token: {reads:?}"
    );
    let jira_mid = tracker_requests(&api).0;
    refused(
        &list(&mut ws, "list_tickets", daemon, &github),
        "tracker_other",
    );
    assert_eq!(
        tracker_requests(&api).0,
        jira_mid,
        "GitHub asked Jira nothing"
    );

    // None: both refused, and neither fake is asked.
    let before = tracker_requests(&api);
    refused(&list(&mut ws, "list_issues", daemon, &none), "tracker_none");
    refused(
        &list(&mut ws, "list_tickets", daemon, &none),
        "tracker_none",
    );
    assert_eq!(tracker_requests(&api), before, "None asks neither fake");

    // Leave the suite as found.
    retire(&api, &mut ws, daemon, &jira, JIRA_PROJECT, &[CREDENTIAL]);
    retire(&api, &mut ws, daemon, &github, GITHUB_PROJECT, &[]);
    retire(&api, &mut ws, daemon, &none, NONE_PROJECT, &[]);
    for name in ["hooli", "initech"] {
        let _ = ws.ask(
            json!({"type":"remove_github_token","token":token_id(&tokens,name),"confirm":true}),
        );
    }
}

/// The agent's project is a *Jira* one: its work order carries the tracker to the daemon, which
/// holds it with the session's task, so `create_worktree` from an issue is refused by it.
#[test]
fn an_agents_create_worktree_from_an_issue_is_refused_in_a_jira_project() {
    let Some(cluster) = cluster_or_skip("tokens::issue_tracker") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));
    let project = cloned_project(&api, &mut ws, daemon, AGENT_URL);
    choose(
        &api,
        &mut ws,
        AGENT_PROJECT,
        json!({"kind":"jira","github":{},"origin":"user"}),
        true,
    );

    // The caller's session is created after the save, so its order carries the tracker.
    let caller = claude_caller(&cluster, &api);
    let result = caller
        .tools
        .result("create_worktree", json!({"github_issue": 5}));
    assert_eq!(result["isError"], json!(true), "{result}");
    let message = result["structuredContent"]["error"]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(
        message.contains("issue tracker is Jira") && message.contains("Issue tracker settings"),
        "{result}"
    );
    drop(caller);
    retire(&api, &mut ws, daemon, &project, AGENT_PROJECT, &[]);
}

const AGENT_URL: &str = "https://github.com/octo/repo";
const AGENT_PROJECT: &str = "remote:github.com/octo/repo";
