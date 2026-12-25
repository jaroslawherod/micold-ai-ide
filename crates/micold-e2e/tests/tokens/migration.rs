//! Migration of a daemon's per-daemon token and projects to the orchestrator (#2126 M7, T059,
//! FR-012, FR-024, SC-010): two daemons that hold the same repository, an interrupted migration
//! that is retried, and a session in flight on the daemon that is not restarted. A daemon's
//! `<data_dir>/github` directory is seeded by `exec`, then its process is stopped (`kill -TERM 1`,
//! the container restarts and the emptyDir survives); the orchestrator migrates each daemon once
//! per online period.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, forget_tokens_of, ready, Api, DAEMONS};
use micold_e2e::fleet::daemons::{data_dir, volume_dir};

const URL: &str = "https://github.com/initech/core";
const IDENTITY: &str = "remote:github.com/initech/core";
const OWN: &str = "fake-good-initech-0123456789";
const DAEMON_TOKENS: [&str; 2] = ["fake-good-daemon-zero-111", "fake-good-daemon-one-222"];

/// The daemon's GitHub token directory: the chart keeps each daemon's data under its own directory.
fn dir(index: usize) -> String {
    format!("{}/github", data_dir(DAEMONS[index]))
}

fn file_exists(api: &Api, index: usize, name: &str) -> bool {
    api.exec_daemon(
        index,
        &[
            "sh",
            "-c",
            &format!("test -e {}/{name} && echo yes", dir(index)),
        ],
    )
    .trim()
        == "yes"
}

/// Puts the daemon's own token and a fresh (or given) marker where an upgraded daemon finds them.
fn seed(api: &Api, index: usize, value: &str, marker: Option<&str>) {
    let dir = dir(index);
    let marker = marker.map_or_else(
        || format!("rm -f {dir}/migration.pending"),
        |id| format!("printf %s {id} > {dir}/migration.pending"),
    );
    api.exec_daemon(
        index,
        &[
            "sh",
            "-c",
            &format!(
                "mkdir -p {dir} && rm -f {dir}/migration-1.confirmed && {marker} && printf %s {value} > {dir}/token && chmod 600 {dir}/token"
            ),
        ],
    );
}

/// Gives the daemon the `projects.json` an upgraded daemon would hold for its clone of the
/// repository. A daemon confirmed by an earlier test is stateless (#2126 M9) and kept the project
/// added through the API in memory only: the restart that follows would otherwise upload nothing.
fn keep_project(api: &Api, index: usize) {
    let data = volume_dir(DAEMONS[index]);
    let catalog = json!({"schema_version":1,"projects":[{
        "path":format!("{data}/repos/initech/core"),"display_name":"core","is_git_repo":true}]});
    api.exec_daemon(
        index,
        &[
            "sh",
            "-c",
            &format!("printf %s '{catalog}' > {data}/daemon/projects.json"),
        ],
    );
}

fn restart(api: &Api, index: usize) {
    micold_e2e::fleet::daemons::terminate(&api.cluster, DAEMONS[index]);
}

/// Restarts the daemon and waits until it has migrated: its token file is gone.
fn migrated(api: &Api, index: usize) {
    restart(api, index);
    api.until(
        &format!("daemon-{index} to finish its migration"),
        Duration::from_secs(180),
        || {
            (!file_exists(api, index, "token") && file_exists(api, index, "migration-1.confirmed"))
                .then_some(())
        },
    );
}

fn token_names(api: &Api) -> Vec<String> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_github_tokens"}))
        .expect("list_github_tokens");
    assert_eq!(reply["type"], "github_token_list", "{reply}");
    assert!(
        DAEMON_TOKENS
            .iter()
            .chain([&OWN])
            .all(|v| !reply.to_string().contains(v)),
        "a token value was listed: {reply}"
    );
    let mut names: Vec<String> = reply["tokens"]
        .as_array()
        .expect("tokens")
        .iter()
        .map(|t| t["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    names.sort();
    names
}

/// The two daemons' ids in the order [`registry`] lists them.
fn sorted_daemons() -> Vec<String> {
    let mut ids = DAEMONS.map(str::to_owned).to_vec();
    ids.sort();
    ids
}

/// The registry's rows for the repository: how many, and the daemons placed.
fn registry(api: &Api) -> (usize, Vec<String>) {
    let reply = api
        .connect()
        .ask(json!({"type":"list_project_registry"}))
        .expect("list_project_registry");
    assert_eq!(reply["type"], "project_registry", "{reply}");
    let rows: Vec<&Value> = reply["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .filter(|p| p["identity"] == IDENTITY)
        .collect();
    let mut daemons: Vec<String> = rows
        .iter()
        .flat_map(|p| p["placements"].as_array().cloned().unwrap_or_default())
        .map(|pl| pl["daemon"].as_str().unwrap_or_default().to_owned())
        .collect();
    daemons.sort();
    (rows.len(), daemons)
}

#[test]
fn two_daemons_on_one_repository_migrate_once_and_a_retry_changes_nothing() {
    let Some(cluster) = cluster_or_skip("tokens::migration") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    for id in *DAEMONS {
        api.wait_online(id, Duration::from_secs(120));
    }

    // The same private repository on both daemons, through the API. A token an earlier test of the
    // suite left for the owner would make the project's token ambiguous.
    forget_tokens_of(&api, &mut ws, "initech");
    api.check(
        ws.ask(
            json!({"type":"add_github_token","name":"initech-token","value":OWN,"owner":"initech"}),
        )
        .expect("add_github_token"),
        "add initech-token",
    );
    cloned_project(&api, &mut ws, DAEMONS[0], URL);
    let on_one = cloned_project(&api, &mut ws, DAEMONS[1], URL);
    let before = token_names(&api);

    // A session in flight on the daemon that is not restarted first.
    let session = api.check(
        ws.ask(json!({"type":"create_session","daemon":DAEMONS[1],"project":on_one,"location":format!("{on_one}#"),"kind":"terminal"}))
            .expect("create_session"),
        "create_session",
    );
    let session = session["session"]
        .as_str()
        .expect("a session id")
        .to_owned();

    // Daemon 0 upgrades: its own token and projects go to the orchestrator, once.
    keep_project(&api, 0);
    seed(&api, 0, DAEMON_TOKENS[0], None);
    migrated(&api, 0);
    let names = token_names(&api);
    assert_eq!(
        names.len(),
        before.len() + 1,
        "the daemon's token joined the list: {before:?} -> {names:?}\n{}",
        api.diagnostics()
    );
    assert!(
        names.contains(&format!("daemon-{}", DAEMONS[0])),
        "{names:?}"
    );
    let (rows, daemons) = registry(&api);
    assert_eq!(
        rows,
        1,
        "one registry row for {IDENTITY}\n{}",
        api.diagnostics()
    );
    // Both clones were added through the API, so the registry already places the repository on
    // both daemons (#2277 FR-001); the migration adds no second row and no other placement.
    assert_eq!(
        daemons,
        sorted_daemons(),
        "placed on both daemons, once each: {daemons:?}"
    );

    // Interrupted: the daemon lost its confirmation (the record of the last step) and has its
    // token and the same marker again, as after a cut link. Restarted, it asks again with the
    // same id and the orchestrator answers from its record: nothing is duplicated (SC-010).
    let id = api.exec_daemon(0, &["cat", &format!("{}/migration-1.confirmed", dir(0))]);
    let id = id.trim();
    assert!(
        !id.is_empty() && id.len() < 80 && !id.contains(char::is_whitespace),
        "the confirmed migration id: {id:?}\n{}",
        api.diagnostics()
    );
    seed(&api, 0, DAEMON_TOKENS[0], Some(id));
    migrated(&api, 0);
    assert_eq!(
        token_names(&api),
        names,
        "a retry imported nothing\n{}",
        api.diagnostics()
    );
    assert_eq!(
        registry(&api),
        (rows, daemons.clone()),
        "{}",
        api.diagnostics()
    );

    // The session on daemon 1 ran through all of that.
    let snapshot = api
        .connect()
        .ask(json!({"type":"subscribe"}))
        .expect("subscribe");
    assert!(
        snapshot.to_string().contains(&session),
        "the session in flight on daemon 1 is gone\n{}",
        api.diagnostics()
    );
    api.check(
        ws.ask(json!({"type":"end_session","daemon":DAEMONS[1],"session":session}))
            .expect("end_session"),
        "end_session",
    );

    // Daemon 1 too: the second token, and still one row. (Its own sessions end with its
    // process: drift-M7.md.)
    keep_project(&api, 1);
    seed(&api, 1, DAEMON_TOKENS[1], None);
    migrated(&api, 1);
    let names = token_names(&api);
    assert!(
        names.contains(&format!("daemon-{}", DAEMONS[1])),
        "{names:?}"
    );
    assert_eq!(registry(&api), (1, sorted_daemons()));
    for reply in ws.replies() {
        assert!(
            !DAEMON_TOKENS.iter().any(|v| reply.contains(v)),
            "a client reply held a daemon's token: {reply}"
        );
    }
}
