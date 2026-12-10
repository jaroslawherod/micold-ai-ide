//! #2309 M1 (US5, FR-013, FR-014, SC-001 to SC-006): a dropped pod comes back intact. On the stack
//! with real daemon sidecars (`ci/tokens.yaml`: postgres, `local-0`, the fake GitHub), the test
//! makes what a developer makes: a project, a Claude Code conversation recorded on the daemon's
//! volume, a project setting, a Claude sign-in file and a task handed to the daemon. Then it
//! deletes the orchestrator pod, restarts the orchestrator container alone and restarts the
//! daemon container alone, and after each asserts all of it is back: the conversation is a
//! structured Auto session (never a terminal one), the setting and the sign-in are there, the task
//! is running or interrupted, and the token's value is in no file of the orchestrator's state.
//! The recovered session shows its earlier messages and a prompt sent to it continues the recorded
//! conversation; a daemon killed mid-turn comes back with the session listed; a task started after
//! the orchestrator was replaced is kept by the replacement. M2 adds a session never prompted, in
//! Plan mode with a chosen effort, made before the first deletion: after each restart it is listed
//! with the same id and settings (FR-007, FR-009, US3, US5 AS4). A second one is made after the
//! daemon was replaced and must survive that daemon's own termination (FR-015: the late write of a
//! terminating daemon loses no record made after its replacement started). The daemon's volume
//! holds session records and no token value (SC-006). The orchestrator's API has no request that
//! sets a model, so the model of a record is tested on the daemon
//! (`session_records_restore.rs`).
//!
//! M3 replaces the token after the orchestrator alone restarted: a terminal made before the
//! restart (never a new session, which would be handed the current token anyway) runs `git fetch`
//! and the fake GitHub must see the replacement, which only reaches the task when the
//! orchestrator remembers its hand-over note across the restart (US4, FR-010). A note made after
//! that restart survives the next one (FR-013, FR-015). The secret scan covers both values and the database, so also the
//! `handover_notes` table.
//!
//! The suite's first run (the `ci/e2e.yaml` release) has no real daemon: the test skips there and
//! `scripts/e2e-kind.sh` runs it again on the tokens release (`MICOLD_E2E_DAEMONS=1`). Before the
//! change, the conversation came back as a terminal session and the task was forgotten.

use std::time::{Duration, Instant};

use base64::Engine as _;

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;
use micold_e2e::secret_scan::SecretScan;
use serde_json::{json, Value};

// The tokens suite's helpers, shared: this test runs on the same release.
#[allow(dead_code)]
#[path = "../tokens/support.rs"]
mod support;

use support::{
    cloned_project, forget_tokens_of, ok, ready, restart_daemon, token_id, Api, DAEMONS,
};

const DAEMON: &str = "daemon-0";
// Private on the fake: git asks the credential helper for a token only when the fake answers 401,
// and the fake counts only requests that carry one (a public repository is served anonymously).
const URL: &str = "https://github.com/octo/recovery";
// The project's identity in the registry (the tokens suite owns `octo/repo`'s).
const IDENTITY: &str = "remote:github.com/octo/recovery";
const TOKEN: &str = "fake-good-octo-pod-recovery-0123456789";
const REPLACED_TOKEN: &str = "fake-good-octo-pod-recovery-replaced-9876543210";
const REPLACED_AGAIN: &str = "fake-good-octo-pod-recovery-again-5555555555";
const PROMPT: &str = "pod recovery default prompt";
const FOLLOW_UP: &str = "pod recovery follow-up prompt";
const BRANCH: &str = "pod-recovery-worktree";
const BRANCH_LATE: &str = "pod-recovery-late";
/// The conversation recorded before the first deletion.
const CONVERSATION: &str = "00000000-0000-4000-8000-0000002309c1";
/// The daemon's data directory: `data_dir` of the seeded daemon.toml (`<daemon dir>/daemon`), where its
/// session records live under `sessions/` (#2309, FR-007). Not the daemon dir itself.
const DAEMON_DATA: &str = "/var/lib/micold-daemons/daemon-0/daemon";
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

/// The project's default prompt as the registry lists it (the subscribe snapshot's rows carry no
/// settings).
fn registry_prompt(api: &Api) -> Option<String> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_project_registry"}))
        .expect("list_project_registry");
    reply["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["identity"] == IDENTITY)
        .and_then(|p| p["default_prompt"].as_str().map(str::to_owned))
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

/// What the daemon's volume and logs hold, for a failure that needs them: the CLI's transcripts,
/// the saved histories, and the daemon's log (this run's and the one before its last restart).
fn volume_dump(cluster: &Cluster) -> String {
    let files = in_daemon(
        cluster,
        &format!(
            "echo HOME=$HOME; echo DATA_DIR={DAEMON_DATA}; ls -la {DAEMON_DATA} 2>&1 | head -40; \
             echo sessions/:; ls -la {DAEMON_DATA}/sessions 2>&1 | head -40; \
             ls -laR {CLAUDE_HOME}/projects 2>&1 | head -60; \
             find $HOME/.local/share /var/lib/micold-daemon* -name '*.events' -o -name '*.history' \
             2>/dev/null | head -40"
        ),
    );
    let tail = |previous| {
        cluster.logs(DAEMON, previous).map_or_else(
            |e| format!("unavailable: {e}"),
            |text| {
                let lines: Vec<&str> = text.lines().collect();
                lines[lines.len().saturating_sub(80)..].join("\n")
            },
        )
    };
    format!(
        "--- daemon volume ---\n{files}\n--- daemon log (tail) ---\n{}\n--- daemon log before its last restart (tail) ---\n{}",
        tail(false),
        tail(true)
    )
}

fn sessions(api: &Api) -> Vec<Value> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_sessions"}))
        .expect("list_sessions");
    reply["rows"].as_array().cloned().unwrap_or_default()
}

/// The earlier messages the session shows: the text of every entry of its transcript.
fn transcript_texts(api: &Api, project: &str, session: &str) -> String {
    let reply = api
        .connect()
        .ask(
            json!({"type":"open_transcript","daemon":DAEMONS[0],"project":project,
        "session":session}),
        )
        .expect("open_transcript");
    reply["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The id of the recorded conversation's session, once listed.
fn recovered_id(api: &Api) -> String {
    api.until(
        "the recorded conversation to be listed",
        Duration::from_secs(120),
        || {
            sessions(api).into_iter().find_map(|s| {
                let id = s["id"].as_str()?;
                id.ends_with(CONVERSATION).then(|| id.to_owned())
            })
        },
    )
}

/// A prompt to the recovered session continues the recorded conversation: the daemon starts the
/// CLI on that conversation (`--resume`), and the transcript keeps the earlier messages beside
/// the new one.
fn assert_continues(api: &Api, project: &str, what: &str) {
    let session = recovered_id(api);
    let sent = api
        .connect()
        .ask(
            json!({"type":"send_prompt","daemon":DAEMONS[0],"session":session,
        "text":FOLLOW_UP}),
        )
        .expect("send_prompt");
    assert_eq!(sent["type"], "ok", "send_prompt after {what}: {sent}");
    api.until(
        &format!("the recovered session to resume the recorded conversation after {what}"),
        Duration::from_secs(120),
        || {
            let texts = transcript_texts(api, project, &session);
            let started = api.scan_processes(0);
            (texts.contains(FOLLOW_UP) && texts.contains("hello") && started.contains(CONVERSATION))
                .then_some(())
        },
    );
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
/// A session never prompted, made with its own settings: its id, permission mode and effort.
type Custom<'a> = (&'a str, &'a str, &'a str);

/// `customs`: the never-prompted sessions made with their own settings (M2), once they exist.
///
/// `terminals`: the terminal sessions the test holds on purpose (US4); any other is a failure.
fn assert_back(
    cluster: &Cluster,
    project: &str,
    tasks: usize,
    customs: &[Custom<'_>],
    terminals: &[&str],
    what: &str,
) {
    ready(cluster);
    let api = Api::open(cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(180));

    // SC-001: the project and its setting.
    let snapshot = api
        .connect()
        .ask(json!({"type":"subscribe"}))
        .expect("subscribe");
    assert!(
        snapshot["snapshot"]["projects"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| p["id"] == json!(project)),
        "the project is gone after {what}: {snapshot}"
    );
    assert_eq!(
        registry_prompt(&api),
        Some(PROMPT.to_owned()),
        "after {what}"
    );

    // SC-005: the recorded conversation is a structured Auto session, never a terminal one. Only
    // rows the daemon answered count: until it has, the orchestrator lists its rows from before the
    // restart, `reachable: false`, with any session ended just before it (FR-014a).
    let is_recovered = |s: &Value| {
        s["id"]
            .as_str()
            .is_some_and(|id| id.ends_with(CONVERSATION))
    };
    let last = std::cell::RefCell::new(Vec::new());
    let all = api.until_explained(
        &format!("the daemon to list the recorded conversation after {what}"),
        Duration::from_secs(120),
        || format!("--- last listed sessions ---\n{}", json!(*last.borrow())),
        || {
            let all = sessions(&api);
            let found = all
                .iter()
                .any(|s| is_recovered(s) && s["reachable"] == true);
            last.replace(all.clone());
            found.then_some(all)
        },
    );
    let recovered = all
        .iter()
        .find(|s| is_recovered(s))
        .expect("the recorded conversation");
    assert_eq!(recovered["kind"], "structured", "after {what}: {recovered}");
    assert_eq!(
        recovered["permission_mode"], "auto",
        "after {what}: {recovered}"
    );
    let prefix = format!("{project}#");
    let mine: Vec<&Value> = all
        .iter()
        .filter(|s| {
            s["location_id"]
                .as_str()
                .is_some_and(|l| l.starts_with(&prefix))
        })
        .collect();
    assert!(
        !mine.is_empty(),
        "no session of {project} after {what}: {all:?}"
    );
    assert!(
        mine.iter().all(|s| s["kind"] != "terminal"
            || s["id"].as_str().is_some_and(|id| terminals.contains(&id))),
        "a terminal session after {what}: {mine:?}"
    );
    // US1 AS1: its earlier messages are shown.
    let session = recovered_id(&api);
    let mut shown = transcript_texts(&api, project, &session);
    // A moment for a daemon that only just listed the session; a transcript that stays empty is
    // reported with what the volume and the daemon hold.
    let settle = Instant::now() + Duration::from_secs(20);
    while !(shown.contains("hello") && shown.contains("hi")) && Instant::now() < settle {
        std::thread::sleep(Duration::from_secs(2));
        shown = transcript_texts(&api, project, &session);
    }
    assert!(
        shown.contains("hello") && shown.contains("hi"),
        "the earlier messages are gone after {what}: {shown:?}\n{}",
        volume_dump(cluster)
    );

    // US3 AS1, AS2, AS6: the session never prompted is back with its id and settings, not reset.
    for (id, mode, effort) in customs {
        let back = api.until(
            &format!("the session with its own settings to be listed after {what}"),
            Duration::from_secs(120),
            || sessions(&api).into_iter().find(|s| s["id"] == json!(id)),
        );
        assert_eq!(back["permission_mode"], *mode, "after {what}: {back}");
        assert_eq!(back["effort"], *effort, "after {what}: {back}");
        assert_eq!(back["kind"], "structured", "after {what}: {back}");
    }

    // SC-001: the worktree is on the daemon's volume.
    let worktrees = in_daemon(
        cluster,
        &format!("git -C {} worktree list", placed_path(&api)),
    );
    assert!(
        worktrees.contains(BRANCH),
        "the worktree is gone after {what}: {worktrees}"
    );

    // The Claude sign-in is on the daemon's volume.
    let signed_in = in_daemon(cluster, &format!("test -s {SIGN_IN_FILE} && echo yes"));
    assert_eq!(signed_in.trim(), "yes", "the sign-in is gone after {what}");

    // SC-004: the task is running or interrupted, never forgotten.
    assert!(
        held(&api) + interrupted(&api) >= tasks,
        "a task was forgotten after {what}\n{}",
        api.diagnostics()
    );

    // SC-006: no token value in the orchestrator's state files (its token store holds the values).
    let scan = SecretScan::new()
        .secret("project token", TOKEN)
        .secret("replaced token", REPLACED_TOKEN)
        .secret("second replaced token", REPLACED_AGAIN);
    let found = in_orchestrator(
        cluster,
        &format!(
            "grep -rla -F -e '{TOKEN}' -e '{REPLACED_TOKEN}' -e '{REPLACED_AGAIN}' {ORCHESTRATOR_DATA} --exclude-dir=github-tokens 2>/dev/null; true"
        ),
    );
    // SC-006: nor in the daemon's volume, its session records included. The scan is only worth
    // something when there are records to scan: the directory exists and holds one per session
    // listed above that is not the recorded conversation.
    let records = in_daemon(
        cluster,
        &format!("ls -1 {DAEMON_DATA}/sessions/*.json 2>/dev/null | wc -l"),
    );
    let records: usize = records.trim().parse().unwrap_or(0);
    assert!(
        records > customs.len(),
        "the daemon's volume holds {records} session records after {what}, expected the sessions it listed\n{}",
        volume_dump(cluster)
    );
    let in_daemon_volume = in_daemon(
        cluster,
        &format!(
            "grep -rla -F -e '{TOKEN}' -e '{REPLACED_TOKEN}' -e '{REPLACED_AGAIN}' /var/lib/micold-daemon* $HOME/.local/share/micold* 2>/dev/null; true"
        ),
    );
    scan.assert_none(&[
        ("the orchestrator's state files", &found),
        ("the daemon's volume", &in_daemon_volume),
    ]);
}

/// A terminal session at `location`, made now: it holds the location's task with the token the
/// project has now. Opened once so its shell runs.
fn hold_terminal(cluster: &Cluster, project: &str, location: &str) -> String {
    let api = Api::open(cluster);
    let mut ws = api.connect();
    let created = ok(
        ws.ask(
            json!({"type":"create_session","daemon":DAEMONS[0],"project":project,
            "location":location,"kind":"terminal"}),
        )
        .expect("create_session"),
        "create_session",
    );
    let terminal = created["session"]
        .as_str()
        .expect("a session id")
        .to_owned();
    ok(
        ws.ask(json!({"type":"open_terminal","daemon":DAEMONS[0],"session":terminal}))
            .expect("open_terminal"),
        "open_terminal",
    );
    terminal
}

/// Replaces the project's token by `value`.
fn replace_token(cluster: &Cluster, value: &str) {
    let api = Api::open(cluster);
    let mut ws = api.connect();
    let list = ws
        .ask(json!({"type":"list_github_tokens"}))
        .expect("list_github_tokens");
    ok(
        ws.ask(
            json!({"type":"replace_github_token","token":token_id(&list, "recovery"),
            "value":value,"owner":"octo"}),
        )
        .expect("replace_github_token"),
        "replace_github_token",
    );
}

/// US4 AS1 (FR-010, FR-013, FR-015): `terminal` was made before the orchestrator last restarted
/// and the token was replaced after, by `replace_token`. It is NOT a new session: a session made
/// now would be handed the current token with a fresh order and prove nothing. The terminal asks
/// its task for a token when it fetches, so the fake GitHub sees `value` only if the orchestrator
/// remembered, from its note on the volume, that the task holds the token and told the daemon of
/// the replacement. Without the note the daemon's task still holds the old value and the fetch
/// presents it.
fn assert_fetch_sees(cluster: &Cluster, terminal: &str, serial: u64, value: &str, what: &str) {
    ready(cluster);
    let api = Api::open(cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(180));
    let mut ws = api.connect();
    ok(
        ws.ask(json!({"type":"open_terminal","daemon":DAEMONS[0],"session":terminal}))
            .expect("open_terminal"),
        "open_terminal",
    );
    let before = api.git_tokens("octo/recovery").len();
    // The shell's own words go to a file in the daemon, so a fetch that never reached the fake says
    // why: whether the line ran at all (the file exists once it starts), and what git and its
    // credential helper said (no token value is ever printed by either).
    let out = format!("/tmp/pod-recovery-fetch-{}-{serial}", &terminal[..8]);
    let line = format!(
        "{{ echo started; git remote -v; git config --show-origin --get-regexp '^(url\\.|credential\\.)'; git fetch origin; echo exit=$?; }} > {out} 2>&1\n"
    );
    ws.tell(json!({
        "type":"terminal_input","session":terminal,"serial":serial,
        "data":base64::engine::general_purpose::STANDARD.encode(line),
    }))
    .expect("terminal_input");
    api.until_explained(
        &format!("the terminal's git fetch to reach the fake ({what})"),
        Duration::from_secs(60),
        || fetch_diagnostics(cluster, &out),
        || (api.git_tokens("octo/recovery").len() > before).then_some(()),
    );
    let seen = api.git_tokens("octo/recovery");
    assert!(
        seen[before..].iter().all(|t| t == value),
        "the task still held the old token after {what}: {:?}\n{}",
        &seen[before..],
        api.diagnostics()
    );
}

/// What explains a fetch that did not reach the fake: the shell's output file (absent when the
/// input never ran), and the task sockets the daemon holds (a shell made before the orchestrator
/// restarted must still find its own).
fn fetch_diagnostics(cluster: &Cluster, out: &str) -> String {
    let said = in_daemon(
        cluster,
        &format!("if [ -e {out} ]; then cat {out}; else echo 'NO OUTPUT FILE: the terminal never ran the line'; fi"),
    );
    let sockets = in_daemon(
        cluster,
        "ls -ld /tmp/micold-tasks-*/* /run/user/*/micold-tasks-*/* 2>&1 | head -20",
    );
    format!(
        "--- the terminal's fetch said ---\n{said}\n--- task sockets in the daemon ---\n{sockets}"
    )
}

/// Ends `terminal`.
fn end_terminal(cluster: &Cluster, terminal: &str) {
    let api = Api::open(cluster);
    ok(
        api.connect()
            .ask(json!({"type":"end_session","daemon":DAEMONS[0],"session":terminal}))
            .expect("end_session"),
        "end_session",
    );
}

/// A session at `location` that is never prompted, with a permission mode and an effort of its own.
fn never_prompted(
    ws: &mut micold_e2e::ws::Ws,
    project: &str,
    location: &str,
    mode: &str,
    effort: &str,
) -> String {
    let created = ok(
        ws.ask(
            json!({"type":"create_session","daemon":DAEMONS[0],"project":project,
            "location":location,"kind":{"provider":"claude_code"}}),
        )
        .expect("create_session"),
        "create_session",
    );
    let id = created["session"]
        .as_str()
        .expect("the new session's id")
        .to_owned();
    ok(
        ws.ask(json!({"type":"set_permission_mode","daemon":DAEMONS[0],"session":id,"mode":mode}))
            .expect("set_permission_mode"),
        "set_permission_mode",
    );
    ok(
        ws.ask(json!({"type":"set_effort","daemon":DAEMONS[0],"session":id,"effort":effort}))
            .expect("set_effort"),
        "set_effort",
    );
    id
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

    // What the developer made. The tokens suite ran before on this stack: its tokens for the
    // owner would make the project's token ambiguous (`github_token_ambiguous`).
    forget_tokens_of(&api, &mut ws, "octo");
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
    // A worktree beside the project's own checkout.
    let made = ok(
        ws.ask(
            json!({"type":"create_worktree","daemon":DAEMONS[0],"project":project,
        "branch":BRANCH,"from":"new"}),
        )
        .expect("create_worktree"),
        "create_worktree",
    );
    let worktree = made["location"]
        .as_str()
        .expect("a worktree location")
        .to_owned();
    // The conversation gets a location of its own: a session never prompted holds the one it is
    // made in, and a conversation recorded for the same location is not a second session there.
    let recorded_in = worktree.rsplit('#').next().expect("the worktree's name");
    record_conversation(
        &cluster,
        &format!("{}/.claude/worktrees/{recorded_in}", placed_path(&api)),
    );
    in_daemon(
        &cluster,
        &format!("mkdir -p {CLAUDE_HOME} && echo '{{\"sentinel\":true}}' > {SIGN_IN_FILE}"),
    );
    // A task handed to the daemon: a Claude session at the project holds its location's token. It
    // is also the session never prompted, with settings only its record holds (US3).
    let custom = never_prompted(&mut ws, &project, &format!("{project}#"), "plan", "high");
    assert!(held(&api) >= 1, "the task is held before any deletion");
    drop((ws, api));

    // 1. The pod is deleted: the orchestrator and every sidecar are replaced.
    cluster
        .delete_orchestrator_pod()
        .expect("delete the orchestrator pod");
    assert_back(
        &cluster,
        &project,
        1,
        &[(&custom, "plan", "high")],
        &[],
        "kubectl delete pod",
    );
    // US4: a terminal at the project's location holds its task, made now that the pod is replaced
    // and before the orchestrator container restarts: only a note can then tell the daemon of a
    // token replaced after the restart.
    let holder = hold_terminal(&cluster, &project, &format!("{project}#"));

    // 2. The orchestrator container alone restarts.
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let _ = cluster.exec(&pod, "orchestrator", &["sh", "-c", "kill -TERM 1"]);
    assert_back(
        &cluster,
        &project,
        2,
        &[(&custom, "plan", "high")],
        &[&holder],
        "a restart of the orchestrator container",
    );
    // US4 AS1: a token replaced now reaches the task the terminal holds, through the note on the
    // volume; the terminal is the one made before the restart, no new session.
    replace_token(&cluster, REPLACED_TOKEN);
    assert_fetch_sees(
        &cluster,
        &holder,
        1,
        REPLACED_TOKEN,
        "the orchestrator container restarted",
    );

    // FR-013, FR-015: a note made after that restart survives the next one. A terminal at the
    // worktree holds a task whose note is written now; the orchestrator stops again.
    let late_holder = hold_terminal(&cluster, &project, &worktree);
    let pod = cluster.orchestrator_pod().expect("the orchestrator pod");
    let _ = cluster.exec(&pod, "orchestrator", &["sh", "-c", "kill -TERM 1"]);
    assert_back(
        &cluster,
        &project,
        3,
        &[(&custom, "plan", "high")],
        &[&holder, &late_holder],
        "a second restart of the orchestrator container",
    );
    replace_token(&cluster, REPLACED_AGAIN);
    assert_fetch_sees(
        &cluster,
        &late_holder,
        1,
        REPLACED_AGAIN,
        "a second restart (the note made after the first)",
    );
    assert_fetch_sees(
        &cluster,
        &holder,
        2,
        REPLACED_AGAIN,
        "a second restart (the note made before the first)",
    );
    end_terminal(&cluster, &late_holder);
    end_terminal(&cluster, &holder);

    // 3. A daemon container alone restarts: its task is interrupted, its conversation comes back.
    // Seen to drop first, so no answer of the daemon from before the kill is taken for its rows.
    restart_daemon(&Api::open(&cluster), DAEMONS[0]);
    assert_back(
        &cluster,
        &project,
        2,
        &[(&custom, "plan", "high")],
        &[],
        "a restart of the daemon container",
    );
    let api = Api::open(&cluster);
    assert_continues(&api, &project, "a restart of the daemon container");

    // FR-015: a record made after the replacement daemon started is kept when that daemon ends in
    // turn: its late write must not take it back.
    let mut ws = api.connect();
    let late_tree = ok(
        ws.ask(
            json!({"type":"create_worktree","daemon":DAEMONS[0],"project":project,
        "branch":BRANCH_LATE,"from":"new"}),
        )
        .expect("create_worktree"),
        "create_worktree",
    );
    let late_tree = late_tree["location"]
        .as_str()
        .expect("a worktree location")
        .to_owned();
    let late = never_prompted(&mut ws, &project, &late_tree, "plan", "low");
    drop(ws);

    // 4. The daemon is killed in the middle of a turn: the session is listed again, structured in
    // Auto, and its next prompt continues the conversation.
    let session = recovered_id(&api);
    let mut ws = api.connect();
    ok(
        ws.ask(
            json!({"type":"send_prompt","daemon":DAEMONS[0],"session":session,
        "text":"a turn the daemon does not finish"}),
        )
        .expect("send_prompt"),
        "send_prompt",
    );
    drop(ws);
    restart_daemon(&api, DAEMONS[0]);
    drop(api);
    assert_back(
        &cluster,
        &project,
        2,
        &[(&custom, "plan", "high"), (&late, "plan", "low")],
        &[],
        "a daemon killed in the middle of a turn",
    );
    let api = Api::open(&cluster);
    assert_continues(&api, &project, "a daemon killed in the middle of a turn");
}
