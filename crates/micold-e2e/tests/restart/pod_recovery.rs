//! #2309 M1 (US5, FR-013, FR-014, SC-001 to SC-006): a dropped pod comes back intact. On the stack
//! with real daemon sidecars (`ci/tokens.yaml`: postgres, `local-0`, the fake GitHub), the test
//! makes what a developer makes: a project, a Claude Code conversation recorded on the daemon's
//! volume, a project setting, a Claude sign-in file and a task handed to the daemon. Then it
//! deletes the orchestrator pod, restarts the orchestrator container alone and restarts the
//! daemon container alone, and after each asserts all of it is back: the conversation is a
//! structured Auto session (never a terminal one), the setting and the sign-in are there, the task
//! is running or interrupted, and the token's value is in no file of the orchestrator's state.
//!
//! The suite's first run (the `ci/e2e.yaml` release) has no real daemon: the test skips there and
//! `scripts/e2e-kind.sh` runs it again on the tokens release (`MICOLD_E2E_DAEMONS=1`). Before the
//! change, the conversation came back as a terminal session and the task was forgotten.

use std::time::Duration;

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;
use micold_e2e::secret_scan::SecretScan;
use serde_json::{json, Value};

// The tokens suite's helpers, shared: this test runs on the same release.
#[allow(dead_code)]
#[path = "../tokens/support.rs"]
mod support;

use support::{cloned_project, ok, ready, Api, DAEMONS, IDENTITY};

const DAEMON: &str = "daemon-0";
const URL: &str = "https://github.com/octo/repo";
const TOKEN: &str = "fake-good-octo-pod-recovery-0123456789";
const PROMPT: &str = "pod recovery default prompt";
/// The conversation recorded before the first deletion.
const CONVERSATION: &str = "00000000-0000-4000-8000-0000002309c1";
const CLAUDE_HOME: &str = "$HOME/.claude";
const SIGN_IN_FILE: &str = "$HOME/.claude/.credentials.json";
const ORCHESTRATOR_DATA: &str = "/var/lib/micold";

fn in_daemon(cluster: &Cluster, script: &str) -> String {
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let out = cluster
        .exec(&pod, DAEMON, &["sh", "-c", script])
        .expect("kubectl exec into the daemon");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn in_orchestrator(cluster: &Cluster, script: &str) -> String {
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let out = cluster
        .exec(&pod, "orchestrator", &["sh", "-c", script])
        .expect("kubectl exec into the orchestrator");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The path the project is placed at on the daemon.
fn placed_path(api: &Api) -> String {
    let reply = api
        .connect()
        .ask(json!({"type":"list_project_registry"}))
        .expect("list_project_registry");
    reply["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["identity"] == IDENTITY)
        .flat_map(|p| p["placements"].as_array().cloned().unwrap_or_default())
        .find(|pl| pl["daemon"] == DAEMONS[0])
        .and_then(|pl: Value| pl["path"].as_str().map(str::to_owned))
        .unwrap_or_else(|| panic!("no placement of {IDENTITY} on {}", DAEMONS[0]))
}

/// A Claude Code conversation recorded on the daemon's volume, as the CLI writes it, with two
/// earlier messages.
fn record_conversation(cluster: &Cluster, project_path: &str) {
    let script = format!(
        "dir={CLAUDE_HOME}/projects/$(printf %s '{project_path}' | sed 's/[^A-Za-z0-9]/-/g'); \
         mkdir -p \"$dir\" && printf '%s\\n%s\\n%s\\n' \
         '{{\"type\":\"ai-title\",\"aiTitle\":\"Pod recovery\"}}' \
         '{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"hello\"}}}}' \
         '{{\"type\":\"assistant\",\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"hi\"}}]}}}}' \
         > \"$dir/{CONVERSATION}.jsonl\""
    );
    in_daemon(cluster, &script);
}

fn sessions(api: &Api) -> Vec<Value> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_sessions"}))
        .expect("list_sessions");
    reply["rows"].as_array().cloned().unwrap_or_default()
}

fn held(api: &Api) -> usize {
    let reply = api
        .connect()
        .ask(json!({"type":"get_held_tokens","daemon":DAEMONS[0]}))
        .expect("get_held_tokens");
    reply["tokens"].as_array().map_or(0, Vec::len)
}

fn interrupted(api: &Api) -> usize {
    let reply = api
        .connect()
        .ask(json!({"type":"list_interrupted_tasks"}))
        .expect("list_interrupted_tasks");
    reply["tasks"].as_array().map_or(0, Vec::len)
}

/// Everything the developer made is there, after `what`.
fn assert_back(cluster: &Cluster, project: &str, what: &str) {
    ready(cluster);
    let api = Api::open(cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(180));

    // SC-001: the project and its setting.
    let snapshot = api
        .connect()
        .ask(json!({"type":"subscribe"}))
        .expect("subscribe");
    let row = snapshot["snapshot"]["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["id"] == json!(project))
        .unwrap_or_else(|| panic!("the project is gone after {what}: {snapshot}"));
    assert_eq!(row["default_prompt"], PROMPT, "after {what}: {row}");

    // SC-005: the recorded conversation is a structured Auto session, never a terminal one.
    let recovered = api.until(
        &format!("the recorded conversation to be listed after {what}"),
        Duration::from_secs(120),
        || {
            sessions(&api).into_iter().find(|s| {
                s["id"]
                    .as_str()
                    .is_some_and(|id| id.ends_with(CONVERSATION))
            })
        },
    );
    assert_eq!(recovered["kind"], "structured", "after {what}: {recovered}");
    assert_eq!(
        recovered["permission_mode"], "auto",
        "after {what}: {recovered}"
    );
    assert!(
        sessions(&api).iter().all(|s| s["kind"] != "terminal"),
        "a terminal session after {what}: {:?}",
        sessions(&api)
    );

    // The Claude sign-in is on the daemon's volume.
    let signed_in = in_daemon(cluster, &format!("test -s {SIGN_IN_FILE} && echo yes"));
    assert_eq!(signed_in.trim(), "yes", "the sign-in is gone after {what}");

    // SC-004: the task is running or interrupted, never forgotten.
    assert!(
        held(&api) + interrupted(&api) >= 1,
        "the task was forgotten after {what}\n{}",
        api.diagnostics()
    );

    // SC-006: no token value in the orchestrator's state files (its token store holds the values).
    let scan = SecretScan::new().secret("project token", TOKEN);
    let found = in_orchestrator(
        cluster,
        &format!(
            "grep -rIl -F -- '{TOKEN}' {ORCHESTRATOR_DATA} --exclude-dir=github-tokens 2>/dev/null; true"
        ),
    );
    scan.assert_none(&[("the orchestrator's state files", &found)]);
}

#[test]
fn a_deleted_pod_a_restarted_orchestrator_and_a_restarted_daemon_lose_nothing() {
    let Some(cluster) = cluster_or_skip("restart::pod_recovery") else {
        return;
    };
    if std::env::var("MICOLD_E2E_DAEMONS").as_deref() != Ok("1") {
        eprintln!("restart::pod_recovery: skipped, it needs the release with real daemons (ci/tokens.yaml)");
        return;
    }
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    api.wait_online(DAEMONS[0], Duration::from_secs(180));

    // What the developer made.
    ok(
        ws.ask(json!({"type":"add_github_token","name":"recovery","value":TOKEN,"owner":"octo"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let project = cloned_project(&api, &mut ws, DAEMONS[0], URL);
    ok(
        ws.ask(
            json!({"type":"update_project","project":IDENTITY,"patch":{"default_prompt":PROMPT}}),
        )
        .expect("update_project"),
        "update_project",
    );
    record_conversation(&cluster, &placed_path(&api));
    in_daemon(
        &cluster,
        &format!("mkdir -p {CLAUDE_HOME} && echo '{{\"sentinel\":true}}' > {SIGN_IN_FILE}"),
    );
    // A task handed to the daemon: a Claude session at the project holds its location's token.
    ok(
        ws.ask(
            json!({"type":"create_session","daemon":DAEMONS[0],"project":project,
            "location":format!("{project}#"),"kind":{"provider":"claude_code"}}),
        )
        .expect("create_session"),
        "create_session",
    );
    assert!(held(&api) >= 1, "the task is held before any deletion");
    drop((ws, api));

    // 1. The pod is deleted: the orchestrator and every sidecar are replaced.
    cluster
        .delete_orchestrator_pod()
        .expect("delete the orchestrator pod");
    assert_back(&cluster, &project, "kubectl delete pod");

    // 2. The orchestrator container alone restarts.
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let _ = cluster.exec(&pod, "orchestrator", &["sh", "-c", "kill -TERM 1"]);
    assert_back(
        &cluster,
        &project,
        "a restart of the orchestrator container",
    );

    // 3. A daemon container alone restarts: its task is interrupted, its conversation comes back.
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let _ = cluster.exec(&pod, DAEMON, &["sh", "-c", "kill -TERM 1"]);
    assert_back(&cluster, &project, "a restart of the daemon container");
}
