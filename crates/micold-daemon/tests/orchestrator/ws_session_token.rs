//! #2126 M6 (US2, FR-008, FR-009, FR-011; drift-M5b.md "left for M6"): sessions created over
//! `/api/ws` in two projects of one daemon, each project served by its own token. The orchestrator
//! hands each location's token to the daemon with a `location` work order before the session
//! starts; the daemon holds one task per location (a second session there joins it), each task's
//! socket answers its own project's token and never the other's, and the task ends when the last
//! session of a location leaves the daemon's catalog, by `end_session` or any other route.
// unix-only: the fixtures run `git`, task sockets and the POSIX stand-in CLI.
#![cfg(unix)]

use std::path::Path;
use std::time::Instant;

use micold_core::work_order::TaskId;
use micold_daemon::task_tokens::Answer;
use serde_json::{json, Value};

use crate::mcp::{git, init_repo};
use crate::structured::{fake_stream_cli, stdin_lines, stream_script, structured_session};
use crate::ws_clone_token::{add_org_token, daemon, daemon_holding, stand, ORG_TOKEN};
use crate::ws_support::{fast, Api, Ws};

const ACME_TOKEN: &str = "fake-good-token-for-acme";
const REPLACED_ORG_TOKEN: &str = "fake-good-replacement-for-the-org";

/// The id of the project whose identity contains `repo`.
async fn project_of(ws: &mut Ws, repo: &str) -> String {
    for _ in 0..100 {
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

fn end(id: u64, session: &str) -> Value {
    json!({"id":id,"type":"end_session","daemon":"d1","session":session})
}

async fn session(ws: &mut Ws, id: u64, project: &str) -> String {
    let created = ws.ask(create(id, project)).await;
    assert_eq!(created["type"], "session_created", "{created}");
    created["session"].as_str().unwrap().to_owned()
}

fn served(d: &crate::linked_daemon::Daemon, project: &str) -> Option<String> {
    match d.state.task_tokens().answer_at(
        &TaskId::for_location(&format!("{project}#")),
        Instant::now(),
    ) {
        Answer::Token(value) => Some(value.expose().to_owned()),
        Answer::Denied(_) => None,
    }
}

/// Waits until `done` holds: `EndTask` is sent after the reply to `end_session`.
async fn eventually(what: &str, done: impl Fn() -> bool) {
    crate::support::within(what, async {
        while !done() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
}

fn with_origin(repo: &Path, url: &str) {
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
    let structured = structured_session(micold_core::session::SessionLocation::Default);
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
fn catalog_path(d: &crate::linked_daemon::Daemon, dir: &Path) -> std::path::PathBuf {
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

    let id = micold_core::session::SessionId(uuid::Uuid::parse_str(&first).unwrap());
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
/// no token mapped gets no location order (its git keeps the user's own credentials); a plain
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
    assert!(!holds(&d, &nobody), "no token: no location order");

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
            micold_core::work_order::CAP_MCP_RELAY,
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
