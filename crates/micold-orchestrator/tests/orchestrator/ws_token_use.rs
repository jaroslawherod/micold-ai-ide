//! #3141 T049: `get_token_use` of a task and a session, and the `token_use` change after a stored
//! batch (contracts/client-api.md §1 and §3).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use micold_core::access::auth::Role;
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::token_use::transcript::reading_usage;
use micold_core::sessions::token_use::{
    Incomplete, Kinds, LaunchNote, Opener, Owner, PartKind, Source, Thing, UseBatch, UseRecord,
};
use micold_core::workspaces::store::JsonFileStore;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::sessions::token_use::collector::{unix_ms, Tap};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::sessions::token_use::TokenUse;
use serde_json::{json, Value};

use micold_core::sessions::session::{AiCli, Session, SessionLabel, SessionLocation};

use crate::coordinator_pods::read;
use crate::support::within;
use crate::ws_support::{authed, fast, Api, Ws};

const T: &str = "default";

fn catalog() -> Catalog {
    let dir = tempfile::tempdir().unwrap().keep();
    Catalog::load(
        Box::new(JsonFileStore::at(dir.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(dir.join("settings.json"))),
    )
}

/// Runs `statements` on the orchestrator's store.
async fn run(dir: &Path, statements: Vec<String>) {
    read(dir, move |db| {
        for sql in statements {
            let sql: &'static str = sql.leak();
            db.block_on(async { sqlx::raw_sql(sql).execute(db.pool()).await })
                .unwrap()
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
    })
    .await;
}

/// A task `id` in `phase`, started when `started`, worked on by a unit of `session` on `daemon`.
async fn task(dir: &Path, id: &str, phase: &str, started: bool, daemon: &str, session: &str) {
    let started = if started { "1" } else { "NULL" };
    run(
        dir,
        vec![
            "INSERT INTO coordinators (tenant_id, id) VALUES ('default','c1') ON CONFLICT DO NOTHING"
                .to_owned(),
            format!(
                "INSERT INTO units (tenant_id, id, project, worktree, coordinator_id, attempt, \
                 state, daemon_id, created_at, session_id) \
                 VALUES ('default','u-{id}','p1','w-{id}','c1',1,'running','{daemon}',1,'{session}')"
            ),
            format!(
                "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
                 position, state, version, unit_id, created_at, updated_at, phase, started_at) \
                 VALUES ('default','{id}','c1','p1','{id}','',1,'started',1,'u-{id}',1,1,\
                 '{phase}',{started})"
            ),
        ],
    )
    .await;
}

fn record(id: &str, input: u64) -> UseRecord {
    let kinds = Kinds {
        input,
        ..Kinds::default()
    };
    let owner = Owner::new(Source::Micold, PartKind::RolePrompt, Thing::Other, "");
    UseRecord {
        id: id.into(),
        at: unix_ms(),
        opener: Opener::User,
        turn_at: unix_ms(),
        starts_turn: true,
        subagent: false,
        model: "m".into(),
        effort: None,
        kinds,
        excess: Kinds::default(),
        context: input,
        sources: vec![(owner, kinds)],
        startup: vec![],
        used: vec![],
        tools: vec![],
        savings: vec![],
    }
}

/// Stores a batch of `session` as `daemon` sends it.
async fn store(dir: &Path, daemon: &str, session: &str, requests: Vec<UseRecord>) {
    store_with(dir, daemon, session, requests, None).await;
}

async fn store_with(
    dir: &Path,
    daemon: &str,
    session: &str,
    requests: Vec<UseRecord>,
    incomplete: Option<Incomplete>,
) {
    let (daemon, session) = (daemon.to_owned(), session.to_owned());
    read(dir, move |db: Arc<StoreHandle>| {
        let batch = UseBatch {
            n: 1,
            sent_at: unix_ms(),
            session,
            terminal: false,
            project: None,
            requests,
            entries: vec![],
            at_least: false,
            incomplete,
        };
        TokenUse::new(db).store(T, &daemon, &batch, unix_ms());
    })
    .await;
}

async fn view(ws: &mut Ws, kind: &str, id: &str) -> Value {
    let asked = json!({"id": 7, "type": "get_token_use",
        "subject": {"kind": kind, "id": id}, "period": "all"});
    ws.ask(asked).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_and_a_session_read_their_tokens_and_a_viewer_reads_them_too() {
    let api = Api::start_with_tokens(authed(Role::Viewer), |_, _| {}).await;
    let dir = api.orchestrator.dir.path();
    task(dir, "t1", "implement", true, "d1", "s1").await;
    store(dir, "d1", "s1", vec![record("a", 40), record("b", 2)]).await;

    let mut ws = api.client().await;
    let said = view(&mut ws, "task", "t1").await;
    assert_eq!(said["type"], "token_use", "{said}");
    assert_eq!(said["view"]["subject"], json!({"kind": "task", "id": "t1"}));
    assert_eq!(said["view"]["name"], "t1");
    assert_eq!(said["view"]["total"]["total"], 42);
    assert_eq!(said["view"]["rows"][0]["id"], "s1");
    let said = view(&mut ws, "session", "s1").await;
    assert_eq!(said["view"]["total"]["total"], 42, "{said}");
    assert_eq!(said["view"]["rows"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_subject_is_not_found() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    for kind in ["task", "session"] {
        let said = view(&mut ws, kind, "nobody").await;
        assert_eq!(said["type"], "error", "{said}");
        assert_eq!(said["code"], "not_found", "{said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_view_without_requests_says_why() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let dir = api.orchestrator.dir.path();
    task(dir, "fresh", "implement", true, "d1", "s-fresh").await;
    task(dir, "old", "done", true, "d1", "s-old").await;
    task(dir, "never", "cancelled", false, "d1", "s-never").await;
    task(dir, "pi", "implement", true, "d1", "s-pi").await;
    store_with(dir, "d1", "s-pi", vec![], Some(Incomplete::OtherCli)).await;
    let mut ws = api.client().await;
    for (id, nothing) in [
        ("fresh", "not_yet"),
        ("old", "before_recording"),
        ("never", "not_yet"),
        ("pi", "other_cli"),
    ] {
        let said = view(&mut ws, "task", id).await;
        assert_eq!(said["view"]["nothing"], nothing, "{id}: {said}");
        assert_eq!(said["view"]["total"]["total"], 0, "{id}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_of_a_release_that_records_none_is_said_so() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let catalog = catalog();
    let _old = api
        .daemon_lacking(
            "d-old",
            catalog,
            micold_core::coordination::work_order::CAP_TOKEN_USE_DRAIN,
        )
        .await;
    let dir = api.orchestrator.dir.path();
    task(dir, "t-old", "implement", true, "d-old", "s-old").await;
    let mut ws = api.client().await;
    let said = view(&mut ws, "task", "t-old").await;
    assert_eq!(said["view"]["nothing"], "old_daemon", "{said}");
}

/// The transcript of one turn of `conversation` in `cwd`, under `config`.
fn transcript(config: &Path, cwd: &Path, conversation: &str) {
    let key: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = config.join("projects").join(key);
    std::fs::create_dir_all(&dir).unwrap();
    // Before the reading, whatever the time of day.
    let time = "2020-01-01T10:00:00.000Z";
    let user = json!({"type": "user", "timestamp": time, "message": {"content": "go"}});
    let answer = json!({"type": "assistant", "timestamp": time, "message": {"id": "msg_ws",
        "model": "m", "content": [], "usage": {"input_tokens": 7, "output_tokens": 3}}});
    std::fs::write(
        dir.join(format!("{conversation}.jsonl")),
        format!("{user}\n{answer}\n"),
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_batch_is_told_as_a_change_and_stands_in_no_snapshot() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let dir = api.orchestrator.dir.path();
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let daemon = api
        .daemon_with("d1", catalog(), move |state| {
            state.start_token_use(&data, Duration::from_millis(100));
        })
        .await;
    task(dir, "t1", "implement", true, "d1", "s1").await;
    let mut ws = api.client().await;
    let subscribed = ws.ask(json!({"id": 1, "type": "subscribe"})).await;
    assert!(
        !subscribed.to_string().contains("token_use"),
        "{subscribed}"
    );

    let (cwd, config) = (root.path().join("repo"), root.path().join("config"));
    std::fs::create_dir_all(&cwd).unwrap();
    let cwd = cwd.canonicalize().unwrap();
    let conversation = "55555555-5555-5555-5555-555555555555";
    transcript(&config, &cwd, conversation);
    let collector = daemon.state.token_use().expect("the collector");
    collector.tap(Tap::Launch {
        session: "s1".into(),
        note: Box::new(LaunchNote {
            at: unix_ms(),
            conversation: conversation.into(),
            ..LaunchNote::default()
        }),
        cwd,
        config_dir: config,
        project: None,
    });
    collector.tap(Tap::Reading {
        session: "s1".into(),
        at: unix_ms(),
        usage: reading_usage(&json!({"m": {"inputTokens": 7, "outputTokens": 3}})),
    });

    let told = within("the change", async {
        loop {
            let changes = ws.changes().await;
            if let Some(change) = changes.iter().find(|c| c["kind"] == "token_use") {
                break change.clone();
            }
        }
    })
    .await;
    assert_eq!(told["session"], "s1", "{told}");
    assert_eq!(told["task"], "t1", "{told}");
    assert_eq!(told["project"], "p1", "{told}");
    let again = ws.ask(json!({"id": 2, "type": "subscribe"})).await;
    assert!(!again.to_string().contains("token_use"), "{again}");
    // The request is stored.
    let said = view(&mut ws, "session", "s1").await;
    assert_eq!(said["view"]["total"]["total"], 10, "{said}");
}

/// A task's session rows are named as the daemons list the sessions.
#[tokio::test(flavor = "multi_thread")]
async fn a_tasks_session_rows_have_the_listed_names() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let project = tempfile::tempdir().unwrap();
    let mut session = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    session.label = SessionLabel::Named("first implementation session".into());
    let id = session.id.0.to_string();
    let _daemon = api
        .daemon("d1", crate::history::catalog(project.path(), vec![session]))
        .await;
    let dir = api.orchestrator.dir.path();
    task(dir, "t1", "implement", true, "d1", &id).await;
    store(dir, "d1", &id, vec![record("a", 1)]).await;
    let mut ws = api.client().await;
    let said = view(&mut ws, "task", "t1").await;
    assert_eq!(
        said["view"]["rows"][0]["name"], "first implementation session",
        "{said}"
    );
}
