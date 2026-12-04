//! Tokens, mapping and reads, in one story because each step needs the one before.

use std::time::Duration;

use micold_e2e::env::cluster_or_skip;
use micold_e2e::ws::Ws;
use serde_json::{json, Value};

use crate::support::Api;

const WORK: &str = "fake-good-work-0123456789";
const OTHER: &str = "fake-good-other-9876543210";
/// A value the fake answers 401 to.
const REVOKED: &str = "fake-401";

fn ok(reply: Value, what: &str) -> Value {
    assert_ne!(reply["type"], "error", "{what} was refused: {reply}");
    reply
}

fn token_id(list: &Value, name: &str) -> String {
    list["tokens"]
        .as_array()
        .unwrap_or_else(|| panic!("a token list: {list}"))
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("token {name} is not listed: {list}"))["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

/// The identity of the project cloned from `https://github.com/octo/repo` (the snapshot's rows
/// carry none: the daemon names it `remote:github.com/<owner>/<repo>`).
const IDENTITY: &str = "remote:github.com/octo/repo";

/// The id of a project cloned from `https://github.com/octo/repo`, once its clone is done.
fn cloned_project(api: &Api, ws: &mut Ws, daemon: &str) -> String {
    let added = ok(
        ws.ask(json!({"type":"add_project","daemon":daemon,"url":"https://github.com/octo/repo"}))
            .expect("add_project"),
        "add_project",
    );
    assert_eq!(added["type"], "project_added", "{added}");
    let project = added["project"].as_str().expect("a project id").to_owned();
    api.until("the clone to finish", Duration::from_secs(120), || {
        // One subscribe per connection: a fresh one each time.
        let mut sub = api.connect();
        let reply = sub.ask(json!({"type":"subscribe"})).ok()?;
        let row = reply["snapshot"]["projects"]
            .as_array()?
            .iter()
            .find(|p| p["id"] == json!(project))?
            .clone();
        assert_ne!(row["clone"]["state"], "failed", "the clone failed: {row}");
        row["clone"].is_null().then_some(())
    });
    project
}

fn list_issues(ws: &mut Ws, daemon: &str, project: &str) -> Value {
    ws.ask(json!({"type":"list_issues","daemon":daemon,"project":project}))
        .expect("list_issues")
}

#[test]
fn tokens_mapping_and_reads_through_the_orchestrator() {
    let Some(cluster) = cluster_or_skip("tokens::flow") else {
        return;
    };
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    let api = Api::open(&cluster);
    let mut ws = api.connect();

    let daemon = api.until("an online daemon", Duration::from_secs(120), || {
        let reply = ws.ask(json!({"type":"list_daemons"})).ok()?;
        reply["rows"]
            .as_array()?
            .iter()
            .find(|d| d["status"] == "online")
            .map(|d| d["id"].as_str().unwrap_or_default().to_owned())
    });
    ok(
        ws.ask(json!({"type":"update_settings","daemon":daemon,"pull_requests":true,"github_issues":true}))
            .expect("update_settings"),
        "update_settings",
    );
    let project = cloned_project(&api, &mut ws, &daemon);

    // No token yet: the read is refused, and says so (US6, FR-018).
    let refused = list_issues(&mut ws, &daemon, &project);
    assert_eq!(refused["reason"], "no_github_token", "{refused}");

    // Tokens are added by name and never listed with a value (US1, FR-001).
    ok(
        ws.ask(json!({"type":"add_github_token","name":"work","value":WORK,"owner":"octo"}))
            .expect("add"),
        "add work",
    );
    let list = ok(
        ws.ask(json!({"type":"add_github_token","name":"other","value":OTHER,"owner":"elsewhere"}))
            .expect("add"),
        "add other",
    );
    for value in [WORK, OTHER] {
        assert!(
            !list.to_string().contains(value),
            "a token value was listed: {list}"
        );
    }
    let other = token_id(&list, "other");
    let duplicate = ws
        .ask(json!({"type":"add_github_token","name":"work","value":"x","owner":"octo"}))
        .expect("add");
    assert_eq!(duplicate["code"], "duplicate_name", "{duplicate}");

    // The token declared for the repository's owner reads it (FR-006); SC-008: the five reads.
    let issues = ok(list_issues(&mut ws, &daemon, &project), "list_issues");
    assert_eq!(issues["type"], "issues", "{issues}");
    assert_eq!(issues["total_open"], 2, "{issues}");
    let review = ok(
        ws.ask(json!({"type":"review_status","daemon":daemon,"project":project}))
            .expect("review_status"),
        "review_status",
    );
    assert_eq!(review["type"], "review_status", "{review}");
    let changes = ok(
        ws.ask(json!({"type":"list_pr_changes","daemon":daemon,"project":project,"pr":30}))
            .expect("list_pr_changes"),
        "list_pr_changes",
    );
    assert_eq!(changes["files"][0]["path"], "src/z.rs", "{changes}");
    let graphql = api.fake_authorizations("/graphql");
    assert!(!graphql.is_empty(), "the orchestrator asked GitHub");
    assert!(
        graphql.iter().all(|a| *a == format!("Bearer {WORK}")),
        "every read used the token declared for octo: {graphql:?}"
    );
    assert_eq!(
        api.fake_authorizations("/repos/octo/repo/pulls/30"),
        [format!("Bearer {WORK}")],
        "the diff read used it too"
    );

    // A mapping beats the owner (FR-005): mapped to `other`, the next read carries its value.
    let mapped = ok(
        ws.ask(json!({"type":"map_project_token","project":IDENTITY,"token":other}))
            .expect("map"),
        "map_project_token",
    );
    assert_eq!(mapped["type"], "github_token_list", "{mapped}");
    let seen = api.fake_authorizations("/graphql").len();
    ok(
        list_issues(&mut ws, &daemon, &project),
        "list_issues mapped",
    );
    let graphql = api.fake_authorizations("/graphql");
    assert!(
        graphql[seen..]
            .iter()
            .all(|a| *a == format!("Bearer {OTHER}"))
            && graphql.len() > seen,
        "a mapped project reads with its token: {:?}",
        &graphql[seen..]
    );

    // A value GitHub refuses is named by the token, never by the value (FR-016).
    ok(
        ws.ask(json!({"type":"replace_github_token","token":other,"value":REVOKED,"owner":"elsewhere"}))
            .expect("replace"),
        "replace other",
    );
    let refused = list_issues(&mut ws, &daemon, &project);
    assert_eq!(refused["reason"], "token_refused", "{refused}");
    let message = refused["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("\"other\""),
        "the refusal names the token: {refused}"
    );
    assert!(!message.contains(REVOKED), "never its value: {refused}");

    // Clearing the mapping falls back to the owner's token.
    ok(
        ws.ask(json!({"type":"map_project_token","project":IDENTITY,"token":null}))
            .expect("unmap"),
        "clear the mapping",
    );
    ok(
        list_issues(&mut ws, &daemon, &project),
        "list_issues unmapped",
    );

    // No reply to the client held a token value (FR-001, FR-016).
    for reply in ws.replies() {
        for value in [WORK, OTHER, REVOKED] {
            assert!(
                !reply.contains(value),
                "a client reply held a token value: {reply}"
            );
        }
    }

    // SC-003: no value in any log, nor in the argv and environment of the daemon's processes.
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let mut haystacks = vec![
        (
            "orchestrator log",
            cluster.logs("orchestrator", false).expect("log"),
        ),
        ("daemon log", cluster.logs("daemon-0", false).expect("log")),
    ];
    let scan = cluster
        .exec(
            &pod,
            "daemon-0",
            &[
                "sh",
                "-c",
                "for p in /proc/[0-9]*; do cat $p/cmdline $p/environ 2>/dev/null | tr '\\0' '\\n'; done",
            ],
        )
        .expect("scan the daemon's processes");
    haystacks.push((
        "daemon argv and environment",
        String::from_utf8_lossy(&scan.stdout).into_owned(),
    ));
    for (what, text) in &haystacks {
        // The orchestrator logs nothing to stdout at the default level on this path, so only the
        // daemon's haystacks must be non-empty to prove the scan reached something.
        assert!(
            *what == "orchestrator log" || !text.is_empty(),
            "the {what} is empty: the scan proves nothing"
        );
        for value in [WORK, OTHER, REVOKED] {
            assert!(!text.contains(value), "{what} holds a token value");
        }
    }
    // SC-008: the daemon never shelled out to a `gh` it does not have.
    let daemon_log = &haystacks[1].1;
    assert!(
        !daemon_log.contains("command not found"),
        "the daemon log reports a missing command"
    );
}
