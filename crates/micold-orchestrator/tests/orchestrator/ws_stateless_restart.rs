//! #2126 M9 T068 (US7, FR-023): the orchestrator knows what a restart of a stateless daemon took
//! with it. A daemon that links again announcing another `boot_id` holds nothing of its earlier
//! tasks: an order cut mid-way is sent again with a fresh token (it is idempotent), a task that
//! was running is listed as interrupted and its token is not sent again until the user restarts
//! it, which hands a fresh token to the daemon.
// unix-only: the fixtures run `git`, task sockets and the POSIX stand-in CLI.
#![cfg(unix)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::coordination::work_order::TaskId;
use micold_daemon::access::task_tokens::Answer;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::linked_daemon::Daemon;
use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{add_org_token, daemon, stand, ORG_TOKEN};
use crate::ws_support::{fast, Api, Ws};

const REPLACED_ORG_TOKEN: &str = "fake-good-replacement-for-the-org";
const SECOND_REPLACEMENT: &str = "fake-good-second-replacement-for-the-org";

/// The id of `d1`'s project: the registry learns it from the daemon's catalog a moment after the
/// link lists online, so wait for the row, not read once.
pub(crate) async fn project(ws: &mut Ws) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let reply = ws.ask(json!({"id":1,"type":"subscribe"})).await;
        let found = reply["snapshot"]["projects"]
            .as_array()
            .expect("projects")
            .iter()
            .find(|p| p["daemon_id"] == "d1")
            .and_then(|p| p["id"].as_str())
            .map(str::to_owned);
        if let Some(id) = found {
            return id;
        }
        assert!(Instant::now() < deadline, "no project: {reply}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Daemon `d1` restarted: its link dropped as a crash does and dialled again with `boot`.
pub(crate) async fn restart(api: &Api, d: &Daemon, boot: &'static str) -> Daemon {
    d.drop_link();
    let again = Daemon::link_announcing(&api.orchestrator, "d1", Arc::clone(&d.state), |a| {
        a.boot_id = Some(boot.to_owned());
    });
    again.listed_online(&api.orchestrator).await;
    again
}

pub(crate) fn served(d: &Daemon, project: &str) -> Option<String> {
    match d.state.task_tokens().answer_at(
        &TaskId::for_location(&format!("{project}#")),
        Instant::now(),
    ) {
        Answer::Token(value) => Some(value.expose().to_owned()),
        Answer::Denied(_) => None,
    }
}

/// Waits for the daemon to serve `want` for the project: the orchestrator answers a token change
/// before the daemon has taken the update, so a fixed sleep raced it on a loaded runner (#2620).
pub(crate) async fn served_eventually(d: &Daemon, project: &str, want: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while served(d, project).as_deref() != Some(want) {
        assert!(
            Instant::now() < deadline,
            "the daemon still serves {:?}, not {want:?}",
            served(d, project)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

pub(crate) async fn interrupted(ws: &mut Ws, id: u64) -> Vec<Value> {
    let reply = ws
        .ask(json!({"id":id,"type":"list_interrupted_tasks"}))
        .await;
    assert_eq!(reply["type"], "interrupted_tasks", "{reply}");
    reply["tasks"].as_array().expect("tasks").clone()
}

/// The interrupted list once the restart is noticed: the link registers (and lists online) a
/// moment before the orchestrator reads the new `boot_id`, so wait for the row, not read once.
pub(crate) async fn interrupted_after_restart(ws: &mut Ws, id: u64) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let listed = interrupted(ws, id).await;
        if !listed.is_empty() {
            return listed;
        }
        assert!(Instant::now() < deadline, "the restart was never noticed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A running location task is listed interrupted after the daemon restarts; the token is not
/// sent to the restarted daemon again; Restart hands it a fresh one.
#[tokio::test(flavor = "multi_thread")]
async fn a_running_task_is_interrupted_by_a_restart_and_restarted_with_a_fresh_token() {
    let _quiet = crate::support::children_quiet().await;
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
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let made = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":"terminal"}),
        )
        .await;
    assert_eq!(made["type"], "session_created", "{made}");
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));
    assert!(interrupted(&mut ws, 5).await.is_empty(), "nothing yet");

    let d = restart(&api, &d, "boot-2").await;
    let listed = interrupted_after_restart(&mut ws, 6).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["daemon"], "d1");
    assert_eq!(listed[0]["project"], one);
    let task = listed[0]["task"].as_str().expect("task").to_owned();

    // The interrupted task keeps its note (#2309, FR-010), so the daemon is told of the change
    // (a real restarted daemon ignores it: it holds nothing for the task). This stand's daemon
    // process kept its state, so it takes the update.
    let replaced = ws
        .ask(json!({"id":7,"type":"replace_github_token","token":org,
            "value":REPLACED_ORG_TOKEN,"owner":"max-speed"}))
        .await;
    assert_eq!(replaced["type"], "github_token_list", "{replaced}");
    served_eventually(&d, &one, REPLACED_ORG_TOKEN).await;

    let restarted = ws
        .ask(json!({"id":8,"type":"restart_task","daemon":"d1","task":task}))
        .await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    assert_eq!(served(&d, &one).as_deref(), Some(REPLACED_ORG_TOKEN));
    // #2309 FR-003: the session Restart opened is a structured Auto one, not a terminal.
    let opened: Vec<_> = d
        .state
        .catalog_snapshot()
        .projects
        .iter()
        .flat_map(|p| p.sessions.clone())
        .filter(|s| s.kind == micold_core::sessions::session::SessionKind::Structured)
        .collect();
    assert_eq!(opened.len(), 1, "one structured session: {opened:?}");
    assert_eq!(
        opened[0].permission_mode,
        micold_core::sessions::session::PermissionMode::Auto
    );
    // The restart's own conversation is closed by now: a location with no session ends its task,
    // so the token stays held only because a session was started there.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(served(&d, &one).as_deref(), Some(REPLACED_ORG_TOKEN));
    assert!(interrupted(&mut ws, 9).await.is_empty(), "restarted once");
    // FR-010: the location task's hand-over note outlives the Restart, so a later replacement of
    // the token still reaches the restarted session.
    let replaced = ws
        .ask(json!({"id":11,"type":"replace_github_token","token":org,
            "value":SECOND_REPLACEMENT,"owner":"max-speed"}))
        .await;
    assert_eq!(replaced["type"], "github_token_list", "{replaced}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while served(&d, &one).as_deref() != Some(SECOND_REPLACEMENT) {
        assert!(
            Instant::now() < deadline,
            "the restarted session never heard of the replaced token"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let again = ws
        .ask(json!({"id":10,"type":"restart_task","daemon":"d1","task":task}))
        .await;
    assert_eq!(again["type"], "error", "a second click is refused: {again}");
}

/// #2309 FR-003: a Restart that fails (the daemon is not there) puts the interrupted row back, so
/// the user can try again; it is not lost and no pending row is left.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_restart_puts_the_interrupted_task_back() {
    let _quiet = crate::support::children_quiet().await;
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
    let d = restart(&api, &d, "boot-2").await;
    let task = interrupted_after_restart(&mut ws, 6).await[0]["task"]
        .as_str()
        .expect("task")
        .to_owned();
    d.drop_link();
    let failed = ws
        .ask(json!({"id":8,"type":"restart_task","daemon":"d1","task":task}))
        .await;
    assert_eq!(failed["type"], "error", "{failed}");
    let listed = interrupted(&mut ws, 9).await;
    assert_eq!(listed.len(), 1, "the row is back: {listed:?}");
    assert_eq!(listed[0]["task"], task.as_str());
}

/// A stack whose daemon restarted under one running location task: the task is listed
/// interrupted. Returns the stack, the daemon, a client, the project id, the org token id and the
/// task id.
async fn interrupted_stack() -> (Api, Daemon, Ws, String, String, String) {
    interrupted_stack_with(fast()).await
}

/// [`interrupted_stack`] on an orchestrator started with `options`.
pub(crate) async fn interrupted_stack_with(
    options: ApiOptions,
) -> (Api, Daemon, Ws, String, String, String) {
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
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project(&mut ws).await;
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let made = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":"terminal"}),
        )
        .await;
    assert_eq!(made["type"], "session_created", "{made}");
    let d = restart(&api, &d, "boot-2").await;
    let task = interrupted_after_restart(&mut ws, 6).await[0]["task"]
        .as_str()
        .expect("task")
        .to_owned();
    std::mem::forget(s);
    (api, d, ws, one, org, task)
}

fn sessions_of(d: &Daemon) -> Vec<micold_core::platform::protocol::messages::SessionSummary> {
    d.state
        .catalog_snapshot()
        .projects
        .iter()
        .flat_map(|p| p.sessions.clone())
        .collect()
}

/// #2309 FR-003: a location whose token was removed since holds nothing on Restart
/// (`hold_location` sends no order): the interrupted row is gone all the same, and the session
/// starts.
#[tokio::test(flavor = "multi_thread")]
async fn restarting_a_task_whose_token_was_removed_leaves_no_row() {
    let _quiet = crate::support::children_quiet().await;
    let (_api, d, mut ws, _one, org, task) = interrupted_stack().await;
    let removed = ws
        .ask(json!({"id":7,"type":"remove_github_token","token":org,"confirm":true}))
        .await;
    assert!(removed["tokens"].is_array(), "{removed}");
    let restarted = ws
        .ask(json!({"id":8,"type":"restart_task","daemon":"d1","task":task}))
        .await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    assert!(interrupted(&mut ws, 9).await.is_empty(), "the row is gone");
    let structured = sessions_of(&d)
        .into_iter()
        .filter(|s| s.kind == micold_core::sessions::session::SessionKind::Structured)
        .count();
    assert_eq!(structured, 1, "the session started");
}

/// #2309 FR-003: Restart opens the daemon's own default provider, which an older daemon may report
/// as another than Claude Code (#2999); a terminal-only provider stays a terminal session, never a
/// structured one.
#[tokio::test(flavor = "multi_thread")]
async fn restart_keeps_a_terminal_provider_terminal() {
    let _quiet = crate::support::children_quiet().await;
    let (api, d, mut ws, _one, _org, task) = interrupted_stack().await;
    d.drop_link();
    let d = Daemon::link_reporting(
        &api.orchestrator,
        "d1",
        Arc::clone(&d.state),
        json!({"default_ai_cli": "Copilot"}),
        |a| a.boot_id = Some("boot-2".to_owned()),
    );
    d.listed_online(&api.orchestrator).await;
    let restarted = ws
        .ask(json!({"id":8,"type":"restart_task","daemon":"d1","task":task}))
        .await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    let opened: Vec<_> = sessions_of(&d)
        .into_iter()
        .filter(|s| s.provider == micold_core::sessions::session::AiCli::Copilot)
        .collect();
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert_eq!(
        opened[0].kind,
        micold_core::sessions::session::SessionKind::Terminal
    );
}

/// A worktree order whose link is cut before the daemon answers is sent again, with a fresh
/// token, once the daemon is back with another `boot_id`.
#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_order_cut_by_a_restart_is_sent_again() {
    let _quiet = crate::support::children_quiet().await;
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project(&mut ws).await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;

    // The daemon is busy with the order, then dies: the first `git worktree add` stalls in a hook
    // and fails, as a process killed mid-way leaves nothing made; the second one goes through.
    let hook = s.home.path().join(".git/hooks/reference-transaction");
    let marker = s.root.path().join("first-try");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nif [ \"$1\" = prepared ] && [ ! -e '{m}' ]; then touch '{m}'; sleep 2; exit 1; fi\n",
            m = marker.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let asking = tokio::spawn(async move {
        ws.ask(
            json!({"id":2,"type":"create_worktree","daemon":"d1","project":one,
            "branch":"fix-1","from":"new"}),
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(marker.exists(), "the order reached the daemon");
    d.drop_link();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let again = Daemon::link_announcing(&api.orchestrator, "d1", Arc::clone(&d.state), |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;
    let made = asking.await.unwrap();
    assert_eq!(made["type"], "worktree_created", "{made}");
    assert!(s.home.path().join(".claude/worktrees/fix-1/.git").exists());
}

/// A stateless daemon restarted with an empty catalog is given the projects the registry places
/// on it, so it lists them again without the user adding them; no session comes back with them.
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_daemon_with_an_empty_catalog_lists_its_placed_projects_again() {
    let _quiet = crate::support::children_quiet().await;
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project(&mut ws).await;
    let placed = ws
        .ask(
            json!({"id":2,"type":"update_project","project":"remote:github.com/max-speed/max-speed",
            "patch":{"placements":[{"daemon":"d1","path":s.home.path().to_str().unwrap()}]}}),
        )
        .await;
    assert_eq!(placed["type"], "project_registry", "{placed}");

    d.drop_link();
    let state = Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    let again = Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;

    // The daemon's own list, not the orchestrator's cached view of the daemon before it died.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let snapshot = again.state.catalog_snapshot();
        if snapshot.projects.iter().any(|p| p.path == s.home.path()) {
            assert_eq!(snapshot.projects.len(), 1);
            assert!(
                snapshot.projects[0].sessions.is_empty(),
                "no session is resumed"
            );
            break;
        }
        assert!(Instant::now() < deadline, "never listed again");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let reply = ws.ask(json!({"id":3,"type":"subscribe"})).await;
    let listed = reply["snapshot"]["projects"].as_array().expect("projects");
    assert!(listed.iter().any(|p| p["id"] == one), "{reply}");
}

/// One scratch Claude config dir for this binary's tests that need a recorded conversation (the
/// provider reads it from the environment).
fn claude_home() -> &'static std::path::Path {
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().unwrap();
        std::env::set_var("CLAUDE_CONFIG_DIR", home.path());
        home
    })
    .path()
}

/// The conversation `id` of a session at `project`, as the provider keeps it.
pub(crate) fn leave_conversation(project: &std::path::Path, id: uuid::Uuid) {
    let key: String = project
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let conversations = claude_home().join("projects").join(key);
    std::fs::create_dir_all(&conversations).unwrap();
    std::fs::write(
        conversations.join(format!("{id}.jsonl")),
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hello\"}}\n",
    )
    .unwrap();
}

/// What a stateless daemon that stopped with a structured session running at `project` leaves on
/// its volume: the session's record, and its conversation in the provider's store. The CLI it is
/// resumed with asks its task's socket, which answers only what descends from the session.
pub(crate) fn leave_running_session(
    data: &std::path::Path,
    project: &std::path::Path,
    id: uuid::Uuid,
) {
    let ask = concat!(
        "run '",
        env!("CARGO_BIN_EXE_micold-daemon"),
        "' gh-token --cwd \"$PWD\"\n"
    );
    crate::structured::stream_script(project, ask);
    leave_conversation(project, id);
    let location = micold_core::sessions::session::SessionLocation::Default;
    leave_record(data, project, location, id);
}

/// The record of the structured session `id`, running at `location` of `project`, on the volume of a
/// stateless daemon.
pub(crate) fn leave_record(
    data: &std::path::Path,
    project: &std::path::Path,
    location: micold_core::sessions::session::SessionLocation,
    id: uuid::Uuid,
) {
    use micold_core::sessions::session::{
        AiCli, Session, SessionId, SessionKind, SessionLabel, TerminalMode,
    };
    let mut session = Session::restored_of_kind(
        SessionId::from_uuid(id),
        location,
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
        SessionKind::Structured,
    );
    session.was_running = true;
    let records = data.join(micold_daemon::sessions::session_records::DIR);
    std::fs::create_dir_all(&records).unwrap();
    let record = json!({"schema_version":1,"project":project,
        "session":micold_core::workspaces::store::StoredSession::from_session(&session)});
    std::fs::write(
        records.join(format!("{id}.json")),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
}

/// The session the restarted daemon resumed by itself recorded its environment (the stand-in
/// CLI): it names a task whose socket serves the project's token, never the value itself.
async fn resumed_session_serves_the_token(home: &std::path::Path) {
    use micold_daemon::access::task_tokens::TASK_ID_ENV;
    let env_record = home.join("env-record");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !std::fs::read_to_string(&env_record).is_ok_and(|e| e.ends_with('\n')) {
        assert!(Instant::now() < deadline, "the session was never resumed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let env = std::fs::read_to_string(&env_record).unwrap();
    let var = |key: &str| {
        env.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")))
            .map(str::to_owned)
    };
    assert!(
        var(TASK_ID_ENV).is_some(),
        "no task in its environment: {env}"
    );
    let answered = home.join("run-record");
    while !answered.exists() {
        assert!(Instant::now() < deadline, "its socket never answered");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let answered = std::fs::read_to_string(&answered).unwrap();
    assert_eq!(answered.lines().next(), Some(ORG_TOKEN), "{answered}");
    assert!(!env.contains(ORG_TOKEN), "no value in the environment");
}

/// #2614: a session the restarted daemon resumes on its own, once its project is listed again,
/// starts with its project's token: the orchestrator hands the location's token before the project
/// is listed, so the session's environment names the task socket, which serves the token.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_resumed_after_a_restart_gets_its_projects_token() {
    let _quiet = crate::support::children_quiet().await;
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
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    // A second token of the owner: the mapping says which one the project uses.
    let other = add_org_token(&mut ws, "other", "fake-good-other-token-for-the-org").await;
    let placed = ws
        .ask(
            json!({"id":2,"type":"update_project","project":"remote:github.com/max-speed/max-speed",
            "patch":{"token":org,"placements":[{"daemon":"d1","path":s.home.path().to_str().unwrap()}]}}),
        )
        .await;
    assert_eq!(placed["type"], "project_registry", "{placed}");
    let made = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":"terminal"}),
        )
        .await;
    assert_eq!(made["type"], "session_created", "{made}");
    // The first run's own session leaves nothing of the second one's start behind.
    let records = ["env-record", "starts-record", "pid-record"].map(|f| s.home.path().join(f));
    tokio::time::sleep(Duration::from_millis(500)).await;
    for file in &records {
        let _ = std::fs::remove_file(file);
    }

    d.drop_link();
    let data = tempfile::tempdir().unwrap();
    leave_running_session(data.path(), s.home.path(), uuid::Uuid::from_u128(0x2614));
    let state = Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    state.go_stateless(data.path());
    let again = Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;

    resumed_session_serves_the_token(s.home.path()).await;
    // The restart's listing is unchanged: the task still waits for the user's Restart.
    assert_eq!(interrupted(&mut ws, 7).await.len(), 1);

    // The row is still interrupted, yet the resumed session is running work: a token mapped to
    // the project later reaches it (review A F1).
    let changed = ws
        .ask(
            json!({"id":8,"type":"update_project","project":"remote:github.com/max-speed/max-speed",
            "patch":{"token":other}}),
        )
        .await;
    assert_eq!(changed["type"], "project_registry", "{changed}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while served(&again, &one).as_deref() != Some("fake-good-other-token-for-the-org") {
        assert!(
            Instant::now() < deadline,
            "the resumed session never got the new token: {:?}",
            served(&again, &one)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// BUG-2657 (T036): a session carried over from the sidecar stack was never ordered through this
/// orchestrator, so its task book has no row for the location; the daemon still resumes it from
/// its record once the project is listed. It starts with the project's token like a restored one:
/// the orchestrator hands the token of each location the registry places on the restarted daemon.
#[tokio::test(flavor = "multi_thread")]
async fn a_carried_session_with_no_task_row_gets_its_projects_token_when_resumed() {
    let _quiet = crate::support::children_quiet().await;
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
    project(&mut ws).await;
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let placed = ws
        .ask(
            json!({"id":2,"type":"update_project","project":"remote:github.com/max-speed/max-speed",
            "patch":{"token":org,"placements":[{"daemon":"d1","path":s.home.path().to_str().unwrap()}]}}),
        )
        .await;
    assert_eq!(placed["type"], "project_registry", "{placed}");

    d.drop_link();
    let data = tempfile::tempdir().unwrap();
    leave_running_session(data.path(), s.home.path(), uuid::Uuid::from_u128(0x2657));
    let state = Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    state.go_stateless(data.path());
    let again = Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;

    resumed_session_serves_the_token(s.home.path()).await;
    // The session is the restarted daemon's own again (#2309 FR-008), not only a process: the e2e
    // probe (`scripts/local-stack/local-stack-session-probe.sh`) opens its transcript after a restart.
    assert!(
        sessions_of(&again)
            .iter()
            .any(|s| s.id.0 == uuid::Uuid::from_u128(0x2657)),
        "the carried session is not in the restarted daemon's catalog"
    );
    // No session was ordered through the orchestrator, so no task row was ever booked.
    assert!(interrupted(&mut ws, 7).await.is_empty());
}

/// BUG-2829: the coordinator's own session was started on the restarted daemon before the relist, so
/// the daemon already lists the coordinator's state area. That is no project of the daemon's own:
/// the workers' placed projects are listed and their sessions restored all the same, with the
/// project's token.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_lists_only_a_state_area_gets_its_placed_projects_and_sessions_back() {
    let _quiet = crate::support::children_quiet().await;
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
    project(&mut ws).await;
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let placed = ws
        .ask(
            json!({"id":2,"type":"update_project","project":"remote:github.com/max-speed/max-speed",
            "patch":{"token":org,"placements":[{"daemon":"d1","path":s.home.path().to_str().unwrap()}]}}),
        )
        .await;
    assert_eq!(placed["type"], "project_registry", "{placed}");

    d.drop_link();
    let data = tempfile::tempdir().unwrap();
    let area = tempfile::tempdir().unwrap();
    crate::mcp::init_repo(area.path());
    let worker = uuid::Uuid::from_u128(0x2829);
    leave_running_session(data.path(), s.home.path(), worker);
    let mut catalog = micold_daemon::platform::catalog::Catalog::ephemeral();
    catalog
        .register_area_project(
            area.path(),
            micold_core::workspaces::project::CoordinatorAreaTag {
                coordinator: "c1".to_owned(),
                name: "release".to_owned(),
            },
            &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
        )
        .unwrap();
    let state = Arc::new(micold_daemon::platform::state::DaemonState::new(catalog));
    state.go_stateless(data.path());
    let listed = state.catalog_snapshot().projects;
    assert!(
        listed.len() == 1 && listed[0].area.is_some(),
        "the area alone is listed"
    );
    let again = Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;

    let deadline = Instant::now() + Duration::from_secs(20);
    while !sessions_of(&again).iter().any(|s| s.id.0 == worker) {
        assert!(
            Instant::now() < deadline,
            "the worker's session was not restored"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    resumed_session_serves_the_token(s.home.path()).await;
}

/// BUG-2657 (T036) review A F1: with a carried placement among the orders, a restarted daemon that
/// lists a project of its own (one no order named) is still left as it is: the registry's other
/// placement is not added to it.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_listing_a_project_of_its_own_is_left_alone_beside_a_carried_placement() {
    let _quiet = crate::support::children_quiet().await;
    fake_stream_cli();
    let s = stand();
    let other = tempfile::tempdir().unwrap();
    crate::mcp::init_repo(other.path());
    let own = tempfile::tempdir().unwrap();
    crate::mcp::init_repo(own.path());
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
    project(&mut ws).await;
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let placed = ws
        .ask(
            json!({"id":2,"type":"update_project","project":"remote:github.com/max-speed/max-speed",
            "patch":{"token":org,"placements":[
                {"daemon":"d1","path":s.home.path().to_str().unwrap()},
                {"daemon":"d1","path":other.path().to_str().unwrap()}]}}),
        )
        .await;
    assert_eq!(placed["type"], "project_registry", "{placed}");

    d.drop_link();
    let data = tempfile::tempdir().unwrap();
    leave_running_session(data.path(), s.home.path(), uuid::Uuid::from_u128(0x2658));
    let state = Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    state.go_stateless(data.path());
    state.add_project(own.path()).unwrap();
    let again = Daemon::link_announcing(&api.orchestrator, "d1", Arc::clone(&state), |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;

    tokio::time::sleep(Duration::from_secs(3)).await;
    let snapshot = state.catalog_snapshot();
    assert!(
        snapshot.projects.iter().all(|p| p.path != other.path()),
        "the other placement was listed: {:?}",
        snapshot
            .projects
            .iter()
            .map(|p| &p.path)
            .collect::<Vec<_>>()
    );
}
