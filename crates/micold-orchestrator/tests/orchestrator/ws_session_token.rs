//! #2126 M6 (US2, FR-008, FR-009, FR-011; drift-M5b.md "left for M6"): sessions created over
//! `/api/ws` in two projects of one daemon, each project served by its own token. The orchestrator
//! hands each location's token to the daemon with a `location` work order before the session
//! starts; the daemon holds one task per location (a second session there joins it), each task's
//! socket answers its own project's token and never the other's, and the task ends when the last
//! session of a location leaves the daemon's catalog, by `end_session` or any other route.
// unix-only: the fixtures run `git`, task sockets and the POSIX stand-in CLI.
#![cfg(unix)]

use micold_core::workspaces::depth::{Depth, Standing};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use micold_core::coordination::work_order::TaskId;
use micold_core::fleet::record::TenantId;
use micold_core::platform::protocol::messages::TaskFlowRef;
use micold_daemon::access::task_tokens::Answer;
use micold_daemon::platform::task_flows::{FlowLaunch, LaunchParts, TaskFlows};
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use crate::mcp::{git, init_repo};
use crate::structured::{fake_stream_cli, stdin_lines, stream_script, structured_session};
use crate::ws_clone_token::{
    add_org_token, daemon, daemon_holding, daemon_set_up, stand, ORG_TOKEN,
};
use crate::ws_support::{fast, Api, Ws};

const ACME_TOKEN: &str = "fake-good-token-for-acme";
const REPLACED_ORG_TOKEN: &str = "fake-good-replacement-for-the-org";

/// The id of the project whose identity contains `repo`.
pub(crate) async fn project_of(ws: &mut Ws, repo: &str) -> String {
    for _ in 0..600 {
        let reply = ws.ask(json!({"id":91,"type":"subscribe"})).await;
        let found = reply["snapshot"]["projects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["id"].as_str())
            .find(|id| id.contains(repo))
            .map(str::to_owned);
        if let Some(found) = found {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("no project for {repo}");
}

fn create(id: u64, project: &str) -> Value {
    json!({"id":id,"type":"create_session","daemon":"d1","project":project,
        "location":format!("{project}#"),"kind":"terminal"})
}

pub(crate) fn end(id: u64, session: &str) -> Value {
    json!({"id":id,"type":"end_session","daemon":"d1","session":session})
}

pub(crate) async fn session(ws: &mut Ws, id: u64, project: &str) -> String {
    let created = ws.ask(create(id, project)).await;
    assert_eq!(created["type"], "session_created", "{created}");
    created["session"].as_str().unwrap().to_owned()
}

pub(crate) fn served(d: &crate::linked_daemon::Daemon, project: &str) -> Option<String> {
    match d.state.task_tokens().answer_at(
        &TaskId::for_location(&format!("{project}#")),
        Instant::now(),
    ) {
        Answer::Token(value) => Some(value.expose().to_owned()),
        Answer::Denied(_) => None,
    }
}

/// Waits until `done` holds: `EndTask` is sent after the reply to `end_session`.
pub(crate) async fn eventually(what: &str, done: impl Fn() -> bool) {
    crate::support::within(what, async {
        while !done() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
}

pub(crate) fn with_origin(repo: &Path, url: &str) {
    git(repo, &["remote", "add", "origin", url]);
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_in_two_projects_hold_their_own_tokens_until_the_last_one_ends() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let other = tempfile::tempdir().unwrap();
    init_repo(other.path());
    with_origin(other.path(), "https://github.com/acme/app.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1",
            "path":other.path().to_str().unwrap()}))
        .await;
    assert_eq!(added["type"], "ok", "{added}");
    let (one, two) = (
        project_of(&mut ws, "max-speed/max-speed").await,
        project_of(&mut ws, "acme/app").await,
    );
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let acme = ws
        .ask(
            json!({"id":3,"type":"add_github_token","name":"acme","value":ACME_TOKEN,
            "owner":"acme"}),
        )
        .await;
    assert_eq!(acme["type"], "github_token_list", "{acme}");

    let first = session(&mut ws, 4, &one).await;
    let beside = session(&mut ws, 5, &one).await;
    let theirs = session(&mut ws, 6, &two).await;
    let held: Vec<(String, String)> = d
        .state
        .task_tokens()
        .held()
        .into_iter()
        .map(|r| (r.token_name, r.task_id.to_string()))
        .collect();
    assert_eq!(
        held,
        vec![
            ("acme".to_owned(), format!("location:{two}#")),
            ("org".to_owned(), format!("location:{one}#")),
        ],
        "one task per location, each with its own project's token"
    );
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));
    assert_eq!(served(&d, &two).as_deref(), Some(ACME_TOKEN));

    // A session ends while another is still in the location: the task stays, and a change of
    // its token still reaches it (FR-010).
    assert_eq!(ws.ask(end(7, &first)).await["type"], "ok");
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));
    let replaced = ws
        .ask(json!({"id":30,"type":"replace_github_token","token":org,
            "value":REPLACED_ORG_TOKEN,"owner":"max-speed"}))
        .await;
    assert!(replaced["tokens"].is_array(), "{replaced}");
    eventually("the replaced token reaches the location's task", || {
        served(&d, &one).as_deref() == Some(REPLACED_ORG_TOKEN)
    })
    .await;
    // The last one there ends: the orchestrator ends the task.
    assert_eq!(ws.ask(end(8, &beside)).await["type"], "ok");
    eventually("the location's task ends", || served(&d, &one).is_none()).await;
    assert_eq!(served(&d, &two).as_deref(), Some(ACME_TOKEN));
    assert_eq!(ws.ask(end(9, &theirs)).await["type"], "ok");
    eventually("every task ends", || {
        d.state.task_tokens().held().is_empty()
    })
    .await;
    let left = std::fs::read_dir(d.state.task_tokens().dir()).map_or(0, Iterator::count);
    assert_eq!(left, 0, "no task socket directory is left");
}

/// BUG-2222: a daemon that restarted holds no task token (they live in memory only), and a prompt
/// resumes its structured session (BUG-2216). The orchestrator hands the location's token over
/// again before that prompt, so the resumed session's `gh` and git still get the project's token
/// ("gh is no longer authenticated in this session").
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_that_resumes_a_session_hands_its_location_the_token_again() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let structured = structured_session(micold_core::sessions::session::SessionLocation::Default);
    let id = structured.id.to_string();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    // Never started here, and no task held: as every session is after the daemon restarted.
    let d = daemon_holding(&api, &s, false, vec![structured]).await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    assert_eq!(served(&d, &one), None, "nothing is held before the prompt");

    let sent = ws
        .ask(json!({"id":4,"type":"send_prompt","daemon":"d1","session":id,"text":"after the restart"}))
        .await;
    assert_eq!(sent["type"], "ok", "{sent}");
    assert_eq!(
        served(&d, &one).as_deref(),
        Some(ORG_TOKEN),
        "the resumed session's location holds the project's token"
    );
    crate::support::within("the resumed CLI gets the prompt", async {
        while !stdin_lines(s.home.path())
            .iter()
            .any(|l| l.contains("after the restart"))
        {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await;
    // A prompt to the running session hands nothing over again: the task is the same one.
    let again = ws
        .ask(json!({"id":5,"type":"send_prompt","daemon":"d1","session":id,"text":"once more"}))
        .await;
    assert_eq!(again["type"], "ok", "{again}");
    assert_eq!(
        d.state.task_tokens().held().len(),
        1,
        "one task for the location"
    );
}

/// Keeps no flow, and notes at each one it is handed whether its location had the project's token then.
/// It refuses that of task `t-0`.
#[derive(Default)]
struct HeldFirst {
    state: Mutex<Option<Arc<micold_daemon::platform::state::DaemonState>>>,
    held: Mutex<Vec<bool>>,
    handed: Mutex<Vec<String>>,
}

/// The orchestrator of `api` has the flow `d1` of `task` stored.
async fn store_flow(api: &Api, task: &'static str) {
    let dir = api.orchestrator.dir.path().to_owned();
    let stored = tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&dir).unwrap();
        db.block_on(async {
            sqlx::query(
                "INSERT INTO task_flows (tenant_id, task_id, start_no, harness, commit_sha, \
                 framework, release, digest, bundle, context, created_at) \
                 VALUES ($1, $2, 1, 'app', 'c0', 1, '0.0.0', 'd1', '{}', '{}', 1)",
            )
            .bind(TenantId::default().as_str().to_owned())
            .bind(task)
            .execute(db.pool())
            .await
        })
    });
    stored.await.unwrap().unwrap().unwrap();
}

fn runs_by(task: &str) -> micold_core::sessions::session::Session {
    let mut one = structured_session(micold_core::sessions::session::SessionLocation::Default);
    one.flow = Some(TaskFlowRef {
        task: TaskId::new(task),
        digest: "d1".to_owned(),
    });
    one
}

/// #3060: a flow that the daemon refuses when it links keeps no other session from its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_flow_keeps_no_other_session_waiting() {
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    for task in ["t-0", "t-1"] {
        store_flow(&api, task).await;
    }
    let flows = Arc::new(HeldFirst::default());
    let keeper = Arc::clone(&flows) as Arc<dyn TaskFlows>;
    let sessions = vec![runs_by("t-0"), runs_by("t-1")];
    let _d = daemon_set_up(&api, &s, false, sessions, |state| {
        state.set_task_flows(keeper)
    })
    .await;
    let handed = || flows.handed.lock().unwrap().clone();
    eventually("both flows are handed", || handed() == ["t-0", "t-1"]).await;
}

impl TaskFlows for HeldFirst {
    fn put(&self, flow: &TaskFlowRef, _: &str, _: &str) -> Result<(), String> {
        let task = flow.task.as_str().to_owned();
        self.handed.lock().unwrap().push(task.clone());
        if let Some(state) = self.state.lock().unwrap().clone() {
            let held = !state.task_tokens().held().is_empty();
            self.held.lock().unwrap().push(held);
        }
        (task != "t-0")
            .then_some(())
            .ok_or_else(|| "it cannot be read".to_owned())
    }

    fn has(&self, _: &TaskFlowRef) -> bool {
        false
    }

    fn launch(&self, _: &TaskFlowRef, _: &FlowLaunch<'_>) -> Result<LaunchParts, String> {
        Err("it keeps none".to_owned())
    }

    fn steps(&self, _: &TaskFlowRef) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn steps_stamp(&self, _: &TaskFlowRef) -> Option<(std::time::SystemTime, u64)> {
        None
    }

    fn remove(&self, _: &Path, _: &[TaskFlowRef]) {}
}

/// #3060: a daemon resumes a session that waited for its flow as soon as it has it, so the orchestrator
/// hands the location its token first, before a prompt and before a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_without_its_flow_has_its_token_before_it_gets_the_flow() {
    for ask in [
        json!({"id":4,"type":"send_prompt","daemon":"d1","text":"go on"}),
        json!({"id":4,"type":"restart_session","daemon":"d1"}),
    ] {
        fake_stream_cli();
        let s = stand();
        with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
        let one = runs_by("t-1");
        let id = one.id.to_string();
        let api = Api::start_with_tokens(fast(), |_, _| {}).await;
        let d = daemon_holding(&api, &s, false, vec![one]).await;
        let flows = Arc::new(HeldFirst {
            state: Mutex::new(Some(Arc::clone(&d.state))),
            ..HeldFirst::default()
        });
        d.state
            .set_task_flows(Arc::clone(&flows) as Arc<dyn TaskFlows>);
        let mut ws = api.client().await;
        project_of(&mut ws, "max-speed/max-speed").await;
        add_org_token(&mut ws, "org", ORG_TOKEN).await;
        store_flow(&api, "t-1").await;
        let mut asked = ask.clone();
        asked["session"] = json!(id);
        // It does not start: this daemon keeps no flow.
        ws.ask(asked).await;
        let held = flows.held.lock().unwrap().clone();
        assert_eq!(held.last(), Some(&true), "{ask}: {held:?}");
        flows.state.lock().unwrap().take();
    }
}

/// A daemon that does not take task tokens gets no location order: its sessions start as before
/// and it holds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemons_session_gets_no_token() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, true).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let created = session(&mut ws, 4, &one).await;
    assert!(d.state.task_tokens().held().is_empty());
    assert_eq!(ws.ask(end(5, &created)).await["type"], "ok");
}

/// #2126 M6 (FR-017, SC-007, US5): the daemon's held tokens, as the client reads them: name,
/// project and task of each token held now, never a value; an empty list once the work ends; an
/// older daemon cannot report them.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemons_held_tokens_match_its_holdings_and_carry_no_value() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    let ask = json!({"id":10,"type":"get_held_tokens","daemon":"d1"});
    let none = ws.ask(ask.clone()).await;
    assert_eq!(
        none,
        json!({"id":10,"type":"held_tokens","tokens":[]}),
        "{none}"
    );
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let created = session(&mut ws, 4, &one).await;

    let held = ws.ask(ask.clone()).await;
    let identity = one.split_once(':').map(|(_, i)| i).unwrap();
    assert_eq!(
        held["tokens"],
        json!([{"name":"org","project":identity,"task":format!("location:{one}#")}]),
        "{held}"
    );
    assert!(!held.to_string().contains(ORG_TOKEN), "{held}");
    let rows: Vec<String> = d
        .state
        .task_tokens()
        .held()
        .into_iter()
        .map(|r| r.token_name)
        .collect();
    assert_eq!(rows, ["org"], "the report matches the holdings");

    assert_eq!(ws.ask(end(5, &created)).await["type"], "ok");
    eventually("the task ends", || d.state.task_tokens().held().is_empty()).await;
    let after = ws.ask(ask).await;
    assert_eq!(after["tokens"], json!([]), "{after}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_cannot_report_held_tokens() {
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d = daemon(&api, &s, true).await;
    let mut ws = api.client().await;
    let refused = ws
        .ask(json!({"id":10,"type":"get_held_tokens","daemon":"d1"}))
        .await;
    assert_eq!(refused["reason"], "unsupported", "{refused}");
}

/// Whether the daemon holds a task for `project`'s default location.
fn holds(d: &crate::linked_daemon::Daemon, project: &str) -> bool {
    d.state
        .task_tokens()
        .env_of(&TaskId::for_location(&format!("{project}#")))
        .is_some()
}

/// The catalog path of the daemon's project whose folder is `dir`.
pub(crate) fn catalog_path(d: &crate::linked_daemon::Daemon, dir: &Path) -> std::path::PathBuf {
    let want = std::fs::canonicalize(dir).unwrap();
    let (catalog, _) = d.state.welcome_payload();
    catalog
        .projects
        .into_iter()
        .map(|p| p.path)
        .find(|p| std::fs::canonicalize(p).is_ok_and(|p| p == want))
        .unwrap_or_else(|| panic!("no project at {}", dir.display()))
}

/// Review A F2: the daemon ends a location's task when the last session there leaves its catalog
/// by any route, not only by the orchestrator's `end_session`: deleted on the daemon itself (as
/// another client does), or with its project forgotten.
#[tokio::test(flavor = "multi_thread")]
async fn a_locations_task_ends_when_its_last_session_leaves_the_daemon_by_any_route() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let other = tempfile::tempdir().unwrap();
    init_repo(other.path());
    with_origin(other.path(), "https://github.com/acme/app.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1",
            "path":other.path().to_str().unwrap()}))
        .await;
    assert_eq!(added["type"], "ok", "{added}");
    let (one, two) = (
        project_of(&mut ws, "max-speed/max-speed").await,
        project_of(&mut ws, "acme/app").await,
    );
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let acme = ws
        .ask(
            json!({"id":3,"type":"add_github_token","name":"acme","value":ACME_TOKEN,
            "owner":"acme"}),
        )
        .await;
    assert_eq!(acme["type"], "github_token_list", "{acme}");
    let first = session(&mut ws, 4, &one).await;
    let _theirs = session(&mut ws, 5, &two).await;
    assert!(holds(&d, &one) && holds(&d, &two));

    let id = micold_core::sessions::session::SessionId(uuid::Uuid::parse_str(&first).unwrap());
    let (_, ptys) = d.state.delete_session(id).unwrap();
    for pty in ptys {
        let _ = pty.kill();
    }
    eventually("a session deleted on the daemon ends its task", || {
        !holds(&d, &one)
    })
    .await;
    assert!(holds(&d, &two), "the other location keeps its task");

    for pty in d
        .state
        .forget_project(&catalog_path(&d, other.path()))
        .unwrap()
    {
        let _ = pty.kill();
    }
    eventually("a forgotten project ends its tasks", || !holds(&d, &two)).await;
}

/// Review A F1, F3, F4: a create refused before any session exists holds no task; a project with
/// no token mapped holds no task either (its git keeps the user's own credentials); a plain
/// folder that is no git repository starts its session with no task.
#[tokio::test(flavor = "multi_thread")]
async fn no_task_is_held_for_a_refused_create_an_unmapped_project_or_a_plain_folder() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let unmapped = tempfile::tempdir().unwrap();
    init_repo(unmapped.path());
    with_origin(unmapped.path(), "https://github.com/nobody/x.git");
    let plain = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1",
            "path":unmapped.path().to_str().unwrap()}))
        .await;
    assert_eq!(added["type"], "ok", "{added}");
    // The client API adds only repositories; a plain folder is opened on the daemon itself.
    d.state.add_project(plain.path()).unwrap();
    d.state.broadcast_catalog();
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    let nobody = project_of(&mut ws, "nobody/x").await;
    let folder_name = plain.path().file_name().unwrap().to_str().unwrap();
    let folder = project_of(&mut ws, folder_name).await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;

    let refused = ws
        .ask(
            json!({"id":20,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":{"provider":"no-such-cli"}}),
        )
        .await;
    assert_eq!(refused["reason"], "unknown_provider", "{refused}");
    assert!(!holds(&d, &one), "a refused create holds no task");

    let _unmapped = session(&mut ws, 21, &nobody).await;
    assert!(!holds(&d, &nobody), "no token: no location task");

    let _plain = session(&mut ws, 22, &folder).await;
    assert!(!holds(&d, &folder), "a plain folder holds no task");
}

/// #2175 M17 (FR-039, FR-040): a session created from the client holds the project's upstream
/// credentials with its location's task, with no GitHub token mapped, so its AI CLI gets relay
/// entries; the credential's value is never in a reply.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_holds_its_projects_upstream_credentials_with_its_location_task() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    let added = ws
        .ask(
            json!({"id":3,"type":"add_upstream_credential","name":"metrics",
            "url":"https://mcp.example.com/mcp",
            "auth":{"header":"Authorization","scheme":"Bearer"},"value":"upstream-secret-ONE111"}),
        )
        .await;
    assert_eq!(added["type"], "upstream_credential_list", "{added}");
    let mapped = ws
        .ask(json!({"id":4,"type":"map_project_upstreams",
            "project":"remote:github.com/max-speed/max-speed","names":["metrics"]}))
        .await;
    assert_eq!(mapped["type"], "upstream_credential_list", "{mapped}");

    let created = session(&mut ws, 5, &one).await;
    let task = TaskId::for_location(&format!("{one}#"));
    let names: Vec<String> = d
        .state
        .task_tokens()
        .upstreams()
        .entries_of(&task)
        .iter()
        .map(|e| e.name.as_str().to_owned())
        .collect();
    assert_eq!(
        names,
        ["metrics"],
        "the location's task holds the credential"
    );
    assert!(
        d.state.task_tokens().held().is_empty(),
        "and no GitHub token"
    );
    assert_eq!(ws.ask(end(6, &created)).await["type"], "ok");
}

/// The upstream key the fake upstream of [`fake_upstream`] wants in `X-Api-Key`.
pub(crate) const UPSTREAM_KEY: &str = "upstream-secret-KEY333";

/// A loopback MCP upstream that answers `200` with the request head it saw when the request
/// carries `X-Api-Key: <key>`, else `401`; returns its port and the heads it saw.
pub(crate) fn fake_upstream(key: &'static str) -> (u16, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => buf.extend_from_slice(&chunk[..k]),
                }
            }
            let head = String::from_utf8_lossy(&buf).into_owned();
            log.lock().unwrap().push(head.clone());
            let wanted = format!("x-api-key: {}", key.to_ascii_lowercase());
            let (status, body) = if head.to_ascii_lowercase().contains(&wanted) {
                ("200 OK", head)
            } else {
                ("401 Unauthorized", "no key".to_owned())
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, seen)
}

/// Binds a tool server (binding files under the returned directory) and a credential relay over
/// the daemon's own upstream holdings, as `micold-daemon` does at startup: a session started
/// afterwards gets a binding file with its relay entries.
pub(crate) async fn serve_tools_and_relay(d: &crate::linked_daemon::Daemon) -> tempfile::TempDir {
    let bindings = tempfile::tempdir().unwrap();
    crate::mcp::serve_tool_server_as_is(&d.state, bindings.path().to_path_buf()).await;
    let holdings = Arc::clone(d.state.task_tokens().upstreams());
    let (relay, listener) = micold_daemon::access::mcp_relay::Relay::bind(holdings)
        .await
        .unwrap();
    let relay = Arc::new(relay);
    tokio::spawn(micold_daemon::access::mcp_relay::serve(
        listener,
        Arc::clone(&relay),
    ));
    d.state.set_relay(relay);
    bindings
}

/// Adds the upstream credential `name` at the fake upstream on `port` (header `X-Api-Key`) and
/// maps it to the stand's project.
pub(crate) async fn map_fake_upstream(ws: &mut Ws, name: &str, port: u16) {
    let added = ws
        .ask(json!({"id":81,"type":"add_upstream_credential","name":name,
            "url":format!("http://127.0.0.1:{port}/mcp"),
            "auth":{"header":"X-Api-Key"},"value":UPSTREAM_KEY}))
        .await;
    assert_eq!(added["type"], "upstream_credential_list", "{added}");
    let mapped = ws
        .ask(json!({"id":82,"type":"map_project_upstreams",
            "project":"remote:github.com/max-speed/max-speed","names":[name]}))
        .await;
    assert_eq!(mapped["type"], "upstream_credential_list", "{mapped}");
}

/// The binding file the tool server wrote for `session`, parsed, waiting for the start to write it.
pub(crate) async fn binding_of(d: &crate::linked_daemon::Daemon, session: &str) -> (String, Value) {
    let id = micold_core::sessions::session::SessionId(uuid::Uuid::parse_str(session).unwrap());
    let path = d.state.tool_server().expect("tool server").binding_file(id);
    eventually("the session's binding file is written", || path.exists()).await;
    let text = std::fs::read_to_string(&path).unwrap();
    let parsed = serde_json::from_str(&text).unwrap();
    (text, parsed)
}

/// `GET <url>/echo` through the relay with `token`: the status and the body.
pub(crate) async fn relay_get(url: &str, token: &str) -> (u16, String) {
    let rest = url.trim_start_matches("http://");
    let (host, path) = rest.split_once('/').unwrap();
    let request = format!(
        "GET /{path}/echo HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n\
         Connection: close\r\n\r\n"
    );
    crate::mcp::raw_request(host.parse().unwrap(), request.as_bytes()).await
}

/// #2630 T001 (US1 AS1-2, FR-001, FR-002, FR-004, SC-001, SC-003; research R1): a session created
/// from the client in a project with a mapped upstream gets a `micold-<name>` entry addressed to
/// the relay with its location task's token and no secret; a call through it reaches the upstream
/// with the credential's own header; the hand-over is audited by `orchestrator`, with no value.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_created_session_binds_and_calls_its_projects_mapped_upstream() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, seen) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;

    let created = session(&mut ws, 5, &one).await;
    let (text, binding) = binding_of(&d, &created).await;
    let entry = &binding["mcpServers"]["micold-metrics"];
    let url = d.state.relay().unwrap().url_for(
        &micold_core::access::upstream_credentials::UpstreamName::parse("metrics").unwrap(),
    );
    assert_eq!(entry["url"], url.as_str(), "{text}");
    let token = d
        .state
        .task_tokens()
        .upstreams()
        .entries_of(&TaskId::for_location(&format!("{one}#")))[0]
        .token
        .clone();
    assert_eq!(
        entry["headers"]["Authorization"],
        format!("Bearer {token}"),
        "{text}"
    );
    assert!(!text.contains(UPSTREAM_KEY), "a secret in the binding file");

    let (status, body) = relay_get(&url, &token).await;
    assert_eq!(status, 200, "{body}");
    let head = seen.lock().unwrap().last().unwrap().to_ascii_lowercase();
    assert!(head.contains(&format!("x-api-key: {}", UPSTREAM_KEY.to_ascii_lowercase())));

    let audit = crate::ws_upstreams::audit_rows(api.orchestrator.dir.path());
    let handed: Vec<_> = audit
        .iter()
        .filter(|r| r.action == "upstream.handed")
        .collect();
    // Once ahead of any start (#2679), once with the location's order.
    assert_eq!(handed.len(), 2, "{handed:?}");
    assert_eq!(
        (handed[0].actor.as_str(), handed[0].target.as_str()),
        ("orchestrator", "metrics")
    );
    assert_eq!(handed[0].detail, "remote:github.com/max-speed/max-speed");
    for row in &audit {
        let text = format!("{} {} {} {}", row.actor, row.action, row.target, row.detail);
        assert!(!text.contains(UPSTREAM_KEY), "{text}");
    }
    assert_eq!(ws.ask(end(6, &created)).await["type"], "ok");
}

/// #2630 T004 (FR-014, SC-006; research R6): with the orchestrator link cut, an app-started
/// session's relay call fails once its location task's lease runs out, naming the lapse and never
/// the value; hearing from the orchestrator again (the renewal any frame of a returned link makes)
/// lets the next call through, without restarting the session. The lease is 60 s and has no seam,
/// so the test re-holds the location task's grant with a short one (same token kept, as a
/// `Hold::Change` does).
#[tokio::test(flavor = "multi_thread")]
async fn a_location_tasks_relay_call_fails_naming_the_lapse_and_recovers_with_the_link() {
    const SHORT_LEASE: std::time::Duration = std::time::Duration::from_millis(200);
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, seen) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let created = session(&mut ws, 5, &one).await;
    let (_, binding) = binding_of(&d, &created).await;
    let entry = &binding["mcpServers"]["micold-metrics"];
    let url = entry["url"].as_str().unwrap().to_owned();
    let token = entry["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .trim_start_matches("Bearer ")
        .to_owned();
    assert_eq!(
        relay_get(&url, &token).await.0,
        200,
        "linked: the call works"
    );

    d.drop_link();
    let task = TaskId::for_location(&format!("{one}#"));
    let held = d.state.task_tokens().upstreams().hold(
        &task,
        "remote:github.com/max-speed/max-speed",
        &[metrics_grant(port)],
        SHORT_LEASE,
    );
    assert_eq!(held[0].token, token, "the session's token is kept");
    tokio::time::sleep(SHORT_LEASE * 2).await;
    let reached = seen.lock().unwrap().len();
    let (status, body) = relay_get(&url, &token).await;
    assert!(status == 502 && body.contains("lease"), "{status} {body}");
    assert!(!body.contains(UPSTREAM_KEY), "the value in a reply: {body}");
    assert_eq!(
        seen.lock().unwrap().len(),
        reached,
        "the upstream is not reached"
    );

    d.state.task_tokens().renew();
    let (status, body) = relay_get(&url, &token).await;
    assert_eq!(status, 200, "the link is back: {body}");
}

/// Review A F5 (#2175 M17): a daemon without `mcp-relay/1` refuses a session of a project with
/// credentials mapped before the project's GitHub token is handed over: no hand-over is audited
/// and nothing is held there.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_session_hands_over_no_token_first() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = api
        .daemon_lacking(
            "d1",
            crate::history::catalog(s.home.path(), vec![]),
            micold_core::coordination::work_order::CAP_MCP_RELAY,
        )
        .await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let added = ws
        .ask(
            json!({"id":3,"type":"add_upstream_credential","name":"metrics",
            "url":"https://mcp.example.com/mcp",
            "auth":{"header":"Authorization","scheme":"Bearer"},"value":"upstream-secret-ONE111"}),
        )
        .await;
    assert_eq!(added["type"], "upstream_credential_list", "{added}");
    let mapped = ws
        .ask(json!({"id":4,"type":"map_project_upstreams",
            "project":"remote:github.com/max-speed/max-speed","names":["metrics"]}))
        .await;
    assert_eq!(mapped["type"], "upstream_credential_list", "{mapped}");

    let refused = ws.ask(create(5, &one)).await;
    assert_eq!(refused["reason"], "upstream_unsupported", "{refused}");
    assert!(d.state.task_tokens().held().is_empty());
    let handed: Vec<_> = crate::ws_upstreams::audit_rows(api.orchestrator.dir.path())
        .into_iter()
        .filter(|r| r.action == "token.handed")
        .collect();
    assert!(handed.is_empty(), "the token was handed first: {handed:?}");
}

/// The `metrics` upstream as an order grants it, at the fake upstream on `port`.
fn metrics_grant(port: u16) -> micold_core::access::upstream_credentials::UpstreamGrant {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::access::upstream_credentials::{
        UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
    };
    UpstreamGrant {
        credential: UpstreamCredential {
            name: UpstreamName::parse("metrics").unwrap(),
            url: UpstreamUrl::parse(&format!("http://127.0.0.1:{port}/mcp")).unwrap(),
            auth: UpstreamAuth::header("X-Api-Key", None).unwrap(),
        },
        value: SecretToken::new(UPSTREAM_KEY),
    }
}

/// The relay entries the daemon holds for the location task at `project`'s root.
fn upstreams_of(
    d: &crate::linked_daemon::Daemon,
    project: &str,
) -> Vec<micold_daemon::access::mcp_relay::RelayEntry> {
    d.state
        .task_tokens()
        .upstreams()
        .entries_of(&TaskId::for_location(&format!("{project}#")))
}

/// `{"type":"restart_session"}` for `session` on `d1`.
fn restart(id: u64, session: &str) -> Value {
    json!({"id":id,"type":"restart_session","daemon":"d1","session":session})
}

/// #2630 A7 (FR-001, FR-007, FR-008; research R3, R7): a session at a location no task holds (a
/// daemon restart, a run group) has no upstream entry; `restart_session` begins the location's task
/// and the restarted session's binding file lists `micold-<name>`.
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_begins_the_task_of_an_untasked_location_and_binds_its_upstream() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let structured = structured_session(micold_core::sessions::session::SessionLocation::Default);
    let id = structured.id.to_string();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon_holding(&api, &s, false, vec![structured]).await;
    let _bindings = serve_tools_and_relay(&d).await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    assert!(
        upstreams_of(&d, &one).is_empty(),
        "no task at the location before the restart"
    );

    let restarted = ws.ask(restart(5, &id)).await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    assert_eq!(
        upstreams_of(&d, &one).len(),
        1,
        "the restart began the location's task"
    );
    let (text, binding) = binding_of(&d, &id).await;
    assert!(
        binding["mcpServers"]["micold-metrics"].is_object(),
        "{text}"
    );
    eventually("the CLI starts", || {
        crate::structured::starts(s.home.path()) == 1
    })
    .await;
    assert!(
        started_with(s.home.path(), "mcp__micold-metrics"),
        "the start allows the upstream's tools"
    );
    assert!(binding["mcpServers"]["micold"].is_object(), "{text}");
    assert!(!text.contains(UPSTREAM_KEY), "a secret in the binding file");
}

/// A structured Claude Code session created from the client at `project`'s root, once its CLI has
/// started once.
async fn structured_created(ws: &mut Ws, id: u64, project: &str, home: &Path) -> String {
    let created = ws
        .ask(
            json!({"id":id,"type":"create_session","daemon":"d1","project":project,
            "location":format!("{project}#"),"kind":{"provider":"claude_code"}}),
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    eventually("the CLI starts", || crate::structured::starts(home) == 1).await;
    created["session"].as_str().unwrap().to_owned()
}

/// Whether a CLI start of the stand was given `arg` (one argument per line of the record).
fn started_with(home: &Path, arg: &str) -> bool {
    crate::structured::record(home, "argv-record")
        .lines()
        .any(|a| a == arg)
}

/// #2630 A8 (US2 AS1, SC-002): a running session whose project maps an upstream after it started
/// is restarted by `restart_session`: the CLI starts again resuming its conversation, and its
/// binding file now lists `micold-<name>`.
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_resumes_a_live_session_with_the_newly_mapped_upstream() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    // The token books the location's task at create: the restart re-orders it (`Hold::Change`).
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let created = structured_created(&mut ws, 5, &one, s.home.path()).await;
    let (text, binding) = binding_of(&d, &created).await;
    assert!(binding["mcpServers"]["micold-metrics"].is_null(), "{text}");
    map_fake_upstream(&mut ws, "metrics", port).await;

    let restarted = ws.ask(restart(6, &created)).await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    eventually("the CLI starts again", || {
        crate::structured::starts(s.home.path()) == 2
    })
    .await;
    let argv = crate::structured::record(s.home.path(), "argv-record");
    assert!(
        argv.lines().any(|a| a == "--resume"),
        "the restart resumes the conversation: {argv}"
    );
    let (text, binding) = binding_of(&d, &created).await;
    assert!(
        binding["mcpServers"]["micold-metrics"].is_object(),
        "{text}"
    );
    assert!(
        started_with(s.home.path(), "mcp__micold-metrics"),
        "the restart allows the upstream's tools"
    );
    assert_eq!(
        served(&d, &one).as_deref(),
        Some(ORG_TOKEN),
        "the token is kept"
    );
}

/// #2630 A8 (US2 AS1, FR-007): a restart works when the location's folder holds another session
/// too: the restart is the one the user asked for, not a second session it must be refused as.
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_succeeds_when_the_folder_holds_another_session() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let created = structured_created(&mut ws, 5, &one, s.home.path()).await;
    let other = session(&mut ws, 6, &one).await;
    map_fake_upstream(&mut ws, "metrics", port).await;

    let restarted = ws.ask(restart(7, &created)).await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    eventually("the CLI starts again", || {
        crate::structured::starts(s.home.path()) == 2
    })
    .await;
    let path = binding_path(&d, &created);
    eventually("the binding file gains the entry", || {
        std::fs::read_to_string(&path).is_ok_and(|t| t.contains("micold-metrics"))
    })
    .await;
    assert!(
        d.state
            .session_has_process(micold_core::sessions::session::SessionId(
                uuid::Uuid::parse_str(&other).unwrap()
            )),
        "the other session is untouched"
    );
}

/// #2630 A9 (US2 AS2, FR-007, FR-009) and #2680: an upstream unmapped while the daemon's link is
/// cut is owed to the booked location and sent when the link returns. A daemon that still holds the
/// entry after that (the owed mark lives in memory, so an orchestrator restart during the outage
/// loses it) drops it at `restart_session`: the restart re-holds the booked location and sends the
/// now empty order (a first hold of an empty order sends nothing and would leave it).
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_reholds_a_booked_location_after_an_unmapping_the_link_missed() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let created = structured_created(&mut ws, 5, &one, s.home.path()).await;
    let (text, binding) = binding_of(&d, &created).await;
    assert!(
        binding["mcpServers"]["micold-metrics"].is_object(),
        "{text}"
    );

    d.drop_link();
    let unmapped = ws
        .ask(json!({"id":83,"type":"map_project_upstreams",
            "project":"remote:github.com/max-speed/max-speed","names":[]}))
        .await;
    assert_eq!(unmapped["type"], "upstream_credential_list", "{unmapped}");
    let relinked = crate::linked_daemon::Daemon::link_state(
        &api.orchestrator,
        "d1",
        std::sync::Arc::clone(&d.state),
    );
    relinked.listed_online(&api.orchestrator).await;
    // Sent by a task of its own once the link is back, so not there yet when the link is.
    eventually("the unmapping reaches the daemon on relink", || {
        upstreams_of(&d, &one).is_empty()
    })
    .await;

    // The entry a lost unmapping would have left.
    d.state.task_tokens().upstreams().hold(
        &TaskId::for_location(&format!("{one}#")),
        "remote:github.com/max-speed/max-speed",
        &[metrics_grant(port)],
        std::time::Duration::from_secs(60),
    );
    assert_eq!(upstreams_of(&d, &one).len(), 1, "the stale entry is held");

    let restarted = ws.ask(restart(6, &created)).await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    eventually("the CLI starts again", || {
        crate::structured::starts(s.home.path()) == 2
    })
    .await;
    let path = binding_path(&d, &created);
    eventually("the binding file loses the entry", || {
        std::fs::read_to_string(&path).is_ok_and(|t| !t.contains("micold-metrics"))
    })
    .await;
    assert!(upstreams_of(&d, &one).is_empty(), "the restart re-held it");
}

/// #2630 A9 (US2 AS2, FR-009): an upstream unmapped while a session runs leaves its binding file
/// at the next `restart_session`, and the token the session held for it is refused.
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_after_an_unmapping_drops_the_entry_and_its_token_is_refused() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let created = structured_created(&mut ws, 5, &one, s.home.path()).await;
    let (_, binding) = binding_of(&d, &created).await;
    let entry = &binding["mcpServers"]["micold-metrics"];
    let url = entry["url"].as_str().unwrap().to_owned();
    let token = entry["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .trim_start_matches("Bearer ")
        .to_owned();
    assert_eq!(
        relay_get(&url, &token).await.0,
        200,
        "mapped: the call works"
    );
    let unmapped = ws
        .ask(json!({"id":83,"type":"map_project_upstreams",
            "project":"remote:github.com/max-speed/max-speed","names":[]}))
        .await;
    assert_eq!(unmapped["type"], "upstream_credential_list", "{unmapped}");

    let restarted = ws.ask(restart(6, &created)).await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    eventually("the CLI starts again", || {
        crate::structured::starts(s.home.path()) == 2
    })
    .await;
    let id = micold_core::sessions::session::SessionId(uuid::Uuid::parse_str(&created).unwrap());
    let path = d.state.tool_server().unwrap().binding_file(id);
    eventually("the binding file loses the entry", || {
        std::fs::read_to_string(&path).is_ok_and(|t| !t.contains("micold-metrics"))
    })
    .await;
    let (status, body) = relay_get(&url, &token).await;
    assert_eq!(status, 403, "the old token is refused: {body}");
    assert!(!body.contains(UPSTREAM_KEY), "the value in a reply: {body}");
}

/// #2630 A10 (FR-005; research R3): `restart_session` of a session in a folder a work order's task
/// holds leaves the location alone (that order carries the upstreams): no location task begins and
/// the restarted session's binding file still has one entry per upstream, the order's.
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_in_a_work_orders_folder_keeps_one_entry_per_upstream() {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::access::upstream_credentials::{
        UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
    };
    const MAX_SPEED: &str = "remote:github.com/max-speed/max-speed";
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let order = TaskId::new("work-order-1");
    let (row_order, home) = (order.clone(), s.home.path().to_path_buf());
    // The orchestrator's book lists the work order (it was sent by the orchestrator before).
    let api = Api::start_with_tokens(fast(), move |dir, _| {
        let book = micold_orchestrator::coordination::task_book_store::SqlTaskBookStore::new(
            micold_orchestrator::platform::store::StoreHandle::open_sqlite(dir).unwrap(),
            micold_core::fleet::record::TenantId::default(),
        );
        book.put(&micold_orchestrator::coordination::task_book::TaskRow {
            daemon: "d1".into(),
            task: row_order,
            project: "d1:max-speed".into(),
            identity: micold_core::workspaces::project_identity::ProjectIdentity::new(MAX_SPEED)
                .unwrap(),
            path: home,
            dir: String::new(),
            state: micold_orchestrator::coordination::task_book::TaskState::Running,
            restarted: false,
        })
        .unwrap();
    })
    .await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let grant = UpstreamGrant {
        credential: UpstreamCredential {
            name: UpstreamName::parse("metrics").unwrap(),
            url: UpstreamUrl::parse(&format!("http://127.0.0.1:{port}/mcp")).unwrap(),
            auth: UpstreamAuth::header("X-Api-Key", None).unwrap(),
        },
        value: SecretToken::new(UPSTREAM_KEY),
    };
    d.state
        .begin_session_task(&order, MAX_SPEED, None, &[], &[grant], None, s.home.path())
        .unwrap();
    let path = catalog_path(&d, s.home.path());
    let id = d
        .state
        .create_session(
            &path,
            "",
            micold_core::sessions::session::AiCli::ClaudeCode,
            Some(false),
            micold_core::sessions::occupancy::Additional::Yes,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    d.state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh)
        .unwrap();
    let created = id.0.to_string();
    binding_of(&d, &created).await;
    eventually("the CLI starts", || {
        crate::structured::starts(s.home.path()) == 1
    })
    .await;

    let restarted = ws.ask(restart(5, &created)).await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    eventually("the CLI starts again", || {
        crate::structured::starts(s.home.path()) == 2
    })
    .await;
    let (text, binding) = binding_of(&d, &created).await;
    let servers: Vec<&String> = binding["mcpServers"].as_object().unwrap().keys().collect();
    assert_eq!(servers, ["micold", "micold-metrics"], "{text}");
    assert_eq!(text.matches("/u/metrics").count(), 1, "{text}");
    assert!(
        upstreams_of(&d, &one).is_empty(),
        "no location task began beside the work order"
    );
}

/// #2630 A11 (contracts/client-api.md): `restart_session` names an unknown session `not_found`;
/// an unknown daemon is refused by the access check first, as `end_session` is (`not_permitted`:
/// no grant names it).
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_of_an_unknown_daemon_or_session_is_not_found() {
    fake_stream_cli();
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let nowhere = ws
        .ask(json!({"id":5,"type":"restart_session","daemon":"d9",
            "session":uuid::Uuid::new_v4().to_string()}))
        .await;
    assert_eq!(nowhere["reason"], "not_permitted", "{nowhere}");
    let unknown = ws.ask(restart(6, &uuid::Uuid::new_v4().to_string())).await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}

/// #2630 A11, A14 (FR-007, contracts/client-api.md): a refused location hold fails
/// `restart_session` with that refusal and the session is neither stopped nor restarted: here a
/// daemon without `mcp-relay/1` and a project that maps an upstream since the session started is
/// `upstream_unsupported`.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_hold_fails_restart_session_and_leaves_the_session_running() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = api
        .daemon_lacking(
            "d1",
            crate::history::catalog(s.home.path(), vec![]),
            micold_core::coordination::work_order::CAP_MCP_RELAY,
        )
        .await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    let created = structured_created(&mut ws, 5, &one, s.home.path()).await;
    let id = micold_core::sessions::session::SessionId(uuid::Uuid::parse_str(&created).unwrap());
    eventually("the session runs", || d.state.is_hosted(id)).await;
    map_fake_upstream(&mut ws, "metrics", 9).await;

    let refused = ws.ask(restart(6, &created)).await;
    assert_eq!(refused["reason"], "upstream_unsupported", "{refused}");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(d.state.is_hosted(id), "the session is not stopped");
    assert_eq!(
        crate::structured::starts(s.home.path()),
        1,
        "nor started again"
    );
}

/// #2630 A12 (US2 AS3, FR-008): a session started while the tool server was off is unbound; once it
/// is on, `restart_session` binds it: `micold` and `micold-<name>`.
#[tokio::test(flavor = "multi_thread")]
async fn restart_session_binds_a_session_started_with_the_tool_server_off() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    stream_script(s.home.path(), "await-stdin\n");
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let created = structured_created(&mut ws, 5, &one, s.home.path()).await;
    let id = micold_core::sessions::session::SessionId(uuid::Uuid::parse_str(&created).unwrap());
    let _bindings = serve_tools_and_relay(&d).await;
    let file = d.state.tool_server().unwrap().binding_file(id);
    assert!(!file.exists(), "started unbound");

    let restarted = ws.ask(restart(6, &created)).await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    let (text, binding) = binding_of(&d, &created).await;
    let servers: Vec<&String> = binding["mcpServers"].as_object().unwrap().keys().collect();
    assert_eq!(servers, ["micold", "micold-metrics"], "{text}");
    eventually("the CLI starts again", || {
        crate::structured::starts(s.home.path()) == 2
    })
    .await;
    assert!(
        started_with(s.home.path(), "mcp__micold-metrics"),
        "the restart allows the upstream's tools"
    );
}

/// #2630 A13 (US2 AS4, FR-008, ledger D7): a crash respawn keeps the binding state the session
/// started with: a session started unbound (tool server off) stays unbound when it crashes after
/// the tool server is turned on, its project's upstream mapped or not.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_respawn_keeps_a_session_started_unbound_unbound() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let created = ws
        .ask(
            json!({"id":5,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":{"provider":"claude_code"},"structured":false}),
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let id = micold_core::sessions::session::SessionId(
        uuid::Uuid::parse_str(created["session"].as_str().unwrap()).unwrap(),
    );
    eventually("the CLI starts", || {
        crate::structured::starts(s.home.path()) == 1
    })
    .await;
    let _bindings = serve_tools_and_relay(&d).await;

    let pty = d.state.primary_pty(id).expect("a PTY session");
    pty.kill().unwrap();
    eventually("the CLI exits", || !pty.is_alive()).await;
    d.state.supervise_exited_sessions();
    eventually("the CLI is respawned", || {
        crate::structured::starts(s.home.path()) == 2
    })
    .await;
    let file = d.state.tool_server().unwrap().binding_file(id);
    assert!(
        !file.exists(),
        "a session started unbound stays unbound across a crash"
    );
    let argv = crate::structured::record(s.home.path(), "argv-record");
    assert!(!argv.contains("--mcp-config"), "{argv}");
}

/// A session the daemon starts on its own at the project's root, as a review send or an agent's
/// `create_session` does: no location order goes with it.
fn daemon_side_start(d: &crate::linked_daemon::Daemon, repo: &Path) -> String {
    let id = d
        .state
        .create_session(
            &catalog_path(d, repo),
            "",
            micold_core::sessions::session::AiCli::ClaudeCode,
            Some(false),
            micold_core::sessions::occupancy::Additional::Yes,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    d.state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh)
        .unwrap();
    id.0.to_string()
}

/// Waits until the daemon keeps a set for the project at `repo`: a mapping answered before the
/// registry had placed the project is sent once it has.
async fn sent_ahead(d: &crate::linked_daemon::Daemon, repo: &Path) {
    let path = catalog_path(d, repo);
    eventually("the daemon is handed the project's upstreams", || {
        !d.state
            .task_tokens()
            .upstreams()
            .names_ahead(&path)
            .is_empty()
    })
    .await;
}

fn servers_of(binding: &Value) -> Vec<&str> {
    let servers = binding["mcpServers"].as_object().unwrap();
    servers.keys().map(String::as_str).collect()
}

/// #2679 (#2630 FR-013, SC-003): a session the daemon starts on its own in a location no task
/// holds gets the project's mapped upstreams at this first start, from what the orchestrator sent
/// ahead: nothing is asked, audited or given a git token at the start, and no file carries the
/// value. An unmapping refuses its token.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_side_start_binds_the_mapped_upstream_with_no_location_order() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    sent_ahead(&d, s.home.path()).await;
    let audited = crate::ws_upstreams::audit_rows(api.orchestrator.dir.path()).len();

    let id = daemon_side_start(&d, s.home.path());
    let (text, binding) = binding_of(&d, &id).await;
    assert_eq!(servers_of(&binding), ["micold", "micold-metrics"], "{text}");
    let entry = &binding["mcpServers"]["micold-metrics"];
    let url = entry["url"].as_str().unwrap();
    let token = entry["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .trim_start_matches("Bearer ");
    assert_eq!(relay_get(url, token).await.0, 200);
    assert!(d.state.task_tokens().held().is_empty(), "no git token");
    assert_eq!(
        crate::ws_upstreams::audit_rows(api.orchestrator.dir.path()).len(),
        audited,
        "the start asked the orchestrator nothing"
    );
    for entry in std::fs::read_dir(bindings.path()).unwrap().flatten() {
        let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
        assert!(!text.contains(UPSTREAM_KEY), "{}", entry.path().display());
    }

    let unmapped = ws
        .ask(json!({"id":83,"type":"map_project_upstreams",
            "project":"remote:github.com/max-speed/max-speed","names":[]}))
        .await;
    assert_eq!(unmapped["type"], "upstream_credential_list", "{unmapped}");
    assert_eq!(relay_get(url, token).await.0, 403, "unmapped");
}

/// #2679 (SC-005): the holding the daemon opened ends with the location's last session.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_session_of_a_location_with_no_order_ends_its_relay_token() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    sent_ahead(&d, s.home.path()).await;
    let id = daemon_side_start(&d, s.home.path());
    binding_of(&d, &id).await;
    assert_eq!(upstreams_of(&d, &one).len(), 1);

    assert_eq!(ws.ask(end(6, &id)).await["type"], "ok");
    eventually("the holding ends", || upstreams_of(&d, &one).is_empty()).await;
}

/// #2679: a daemon that connects after the mapping is handed it when it connects.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_connects_after_the_mapping_has_the_upstreams() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    project_of(&mut ws, "max-speed/max-speed").await;
    sent_ahead(&d, s.home.path()).await;

    let id = daemon_side_start(&d, s.home.path());
    let (text, binding) = binding_of(&d, &id).await;
    assert_eq!(servers_of(&binding), ["micold", "micold-metrics"], "{text}");
}

/// #2679: a daemon without `project-upstreams/1` is sent no set, and its own starts stay as
/// before: `micold` only.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_the_capability_is_sent_no_upstreams_ahead() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = api
        .daemon_lacking(
            "d1",
            crate::history::catalog(s.home.path(), vec![]),
            micold_core::coordination::work_order::CAP_PROJECT_UPSTREAMS,
        )
        .await;
    let _bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;

    let id = daemon_side_start(&d, s.home.path());
    let (text, binding) = binding_of(&d, &id).await;
    assert_eq!(servers_of(&binding), ["micold"], "{text}");
}

/// The binding file of `session` under the daemon's tool server.
fn binding_path(d: &crate::linked_daemon::Daemon, session: &str) -> std::path::PathBuf {
    let id = micold_core::sessions::session::SessionId(uuid::Uuid::parse_str(session).unwrap());
    d.state.tool_server().expect("tool server").binding_file(id)
}

/// #2630 T022 (US4 AS1-2, FR-012, SC-005): two sessions share their location's relay token; ending
/// one removes its binding file and leaves the other's call working; ending the last removes its
/// file and the token is refused.
#[tokio::test(flavor = "multi_thread")]
async fn ending_sessions_removes_their_binding_and_the_last_one_ends_the_relay_token() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    map_fake_upstream(&mut ws, "metrics", port).await;
    let first = session(&mut ws, 5, &one).await;
    let second = session(&mut ws, 6, &one).await;
    let (_, binding) = binding_of(&d, &first).await;
    binding_of(&d, &second).await;
    let entry = &binding["mcpServers"]["micold-metrics"];
    let url = entry["url"].as_str().unwrap().to_owned();
    let token = entry["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .trim_start_matches("Bearer ")
        .to_owned();
    assert_eq!(relay_get(&url, &token).await.0, 200, "both bound: it works");

    assert_eq!(ws.ask(end(7, &first)).await["type"], "ok");
    assert!(!binding_path(&d, &first).exists(), "the ended one's file");
    assert!(binding_path(&d, &second).exists(), "the other's file stays");
    let (status, body) = relay_get(&url, &token).await;
    assert_eq!(status, 200, "the other keeps the shared token: {body}");

    assert_eq!(ws.ask(end(8, &second)).await["type"], "ok");
    assert!(!binding_path(&d, &second).exists(), "the last one's file");
    eventually("the last session's end ends the token", || {
        upstreams_of(&d, &one).is_empty()
    })
    .await;
    let (status, body) = relay_get(&url, &token).await;
    assert_eq!(status, 403, "the token is refused: {body}");
    assert!(!body.contains(UPSTREAM_KEY), "the value in a reply: {body}");
}

/// #2630 T022 (US4 AS3): the last session in a work order's folder deleted removes its binding
/// file and leaves no location task. The delete does not end the order's own task (that is the
/// orchestrator's, as today): its token keeps working until the orchestrator ends it, and is
/// refused from then on.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_the_last_session_of_a_work_orders_folder_removes_its_binding_and_leaves_the_orders_task(
) {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::access::upstream_credentials::{
        UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
    };
    const MAX_SPEED: &str = "remote:github.com/max-speed/max-speed";
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let (port, _) = fake_upstream(UPSTREAM_KEY);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let _bindings = serve_tools_and_relay(&d).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    let order = TaskId::new("work-order-1");
    let grant = UpstreamGrant {
        credential: UpstreamCredential {
            name: UpstreamName::parse("metrics").unwrap(),
            url: UpstreamUrl::parse(&format!("http://127.0.0.1:{port}/mcp")).unwrap(),
            auth: UpstreamAuth::header("X-Api-Key", None).unwrap(),
        },
        value: SecretToken::new(UPSTREAM_KEY),
    };
    d.state
        .begin_session_task(&order, MAX_SPEED, None, &[], &[grant], None, s.home.path())
        .unwrap();
    let path = catalog_path(&d, s.home.path());
    let id = d
        .state
        .create_session(
            &path,
            "",
            micold_core::sessions::session::AiCli::ClaudeCode,
            Some(false),
            micold_core::sessions::occupancy::Additional::Yes,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    d.state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh)
        .unwrap();
    let created = id.0.to_string();
    let (_, binding) = binding_of(&d, &created).await;
    let entry = &binding["mcpServers"]["micold-metrics"];
    let url = entry["url"].as_str().unwrap().to_owned();
    let token = entry["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .trim_start_matches("Bearer ")
        .to_owned();
    assert_eq!(
        relay_get(&url, &token).await.0,
        200,
        "the order's call works"
    );

    assert_eq!(ws.ask(end(5, &created)).await["type"], "ok");
    assert!(!binding_path(&d, &created).exists(), "the file is gone");
    assert!(upstreams_of(&d, &one).is_empty(), "no location task began");
    let (status, body) = relay_get(&url, &token).await;
    assert_eq!(status, 200, "the delete leaves the order's task: {body}");
    d.state.end_task_asked(&order);
    let (status, body) = relay_get(&url, &token).await;
    assert_eq!(status, 403, "the ended order's token is refused: {body}");
}
