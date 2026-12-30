//! #3141 T049: `get_token_use` of a task and a session, and the `token_use` change after a stored
//! batch (contracts/client-api.md §1 and §3).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use micold_core::access::auth::Role;
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::token_use::transcript::reading_usage;
use micold_core::sessions::token_use::{
    Incomplete, Kinds, LaunchNote, Opener, Owner, PartKind, Source, Thing, ToolUse, UseBatch,
    UseRecord,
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

/// A unit `u-{id}` of coordinator `c1` on `project`, worked on by `session` on `daemon`.
fn unit(id: &str, project: &str, daemon: &str, session: &str) -> Vec<String> {
    vec![
        "INSERT INTO coordinators (tenant_id, id) VALUES ('default','c1') ON CONFLICT DO NOTHING"
            .to_owned(),
        format!(
            "INSERT INTO units (tenant_id, id, project, worktree, coordinator_id, attempt, \
             state, daemon_id, created_at, session_id) \
             VALUES ('default','u-{id}','{project}','w-{id}','c1',1,'running','{daemon}',1,\
             '{session}')"
        ),
    ]
}

/// A task `id` of `project` in `phase`, started when `started`, worked on by a unit of `session`.
async fn task_in(
    dir: &Path,
    project: &str,
    id: &str,
    phase: &str,
    started: bool,
    daemon: &str,
    session: &str,
) {
    let started = if started { "1" } else { "NULL" };
    let mut sql = unit(id, project, daemon, session);
    sql.push(format!(
        "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
         position, state, version, unit_id, created_at, updated_at, phase, started_at) \
         VALUES ('default','{id}','c1','{project}','{id}','',1,'started',1,'u-{id}',1,1,\
         '{phase}',{started})"
    ));
    run(dir, sql).await;
}

/// [`task_in`] project `p1`.
async fn task(dir: &Path, id: &str, phase: &str, started: bool, daemon: &str, session: &str) {
    task_in(dir, "p1", id, phase, started, daemon, session).await;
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
    view_over(ws, kind, id, "all").await
}

async fn view_over(ws: &mut Ws, kind: &str, id: &str, period: &str) -> Value {
    let asked = json!({"id": 7, "type": "get_token_use",
        "subject": {"kind": kind, "id": id}, "period": period});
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
    for kind in ["task", "session", "project", "coordinator"] {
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

const APP: &str = "remote:github.com/acme/app";
const OTHER_PROJECT: &str = "remote:github.com/acme/other";
const DAY_MS: i64 = 86_400_000;

/// Project `identity` in the registry, called `name`.
async fn registered(dir: &Path, identity: &str, name: &str) {
    run(
        dir,
        vec![format!(
            "INSERT INTO project_registry (tenant_id, identity, name, owner_user_id) \
             VALUES ('default','{identity}','{name}','u')"
        )],
    )
    .await;
}

/// Coordinator `id`, called `name`, whose running session is `session`.
async fn coordinating(dir: &Path, id: &str, name: &str, session: &str) {
    run(
        dir,
        vec![
            format!(
                "INSERT INTO coordinators (tenant_id, id, name) VALUES ('default','{id}','{name}') \
                 ON CONFLICT (tenant_id, id) DO UPDATE SET name = '{name}'"
            ),
            format!(
                "INSERT INTO coordinator_runtime (tenant_id, coordinator_id, placement, state, \
                 series_started_at, session_id, updated_at) \
                 VALUES ('default','{id}','pod','running',1,'{session}',1) \
                 ON CONFLICT (tenant_id, coordinator_id) DO UPDATE SET session_id = '{session}'"
            ),
        ],
    )
    .await;
}

/// Coordinator `c1` with two sessions, a task of [`APP`] it handed out, a session of [`APP`]
/// without a task and one of another project.
async fn an_office(dir: &Path) {
    registered(dir, APP, "Acme app").await;
    registered(dir, OTHER_PROJECT, "Other").await;
    coordinating(dir, "c1", "release", "c-first").await;
    store(dir, "d-c", "c-first", vec![record("c1", 100)]).await;
    coordinating(dir, "c1", "release", "c-second").await;
    store(dir, "d-c", "c-second", vec![record("c2", 20)]).await;
    task_in(dir, APP, "t1", "implement", true, "d1", "s1").await;
    store(dir, "d1", "s1", vec![record("a", 40)]).await;
    run(dir, unit("loose", APP, "d2", "s2")).await;
    let mut old = record("old", 3);
    old.at -= 40 * DAY_MS;
    old.turn_at = old.at;
    store(dir, "d2", "s2", vec![record("b", 2), old]).await;
    run(dir, unit("o", OTHER_PROJECT, "d3", "s3")).await;
    store(dir, "d3", "s3", vec![record("o", 1_000)]).await;
}

/// The `(kind, id, total)` of each row, sorted.
fn rows_of(said: &Value) -> Vec<(String, String, u64)> {
    let rows = said["view"]["rows"].as_array();
    let mut rows: Vec<_> = rows
        .unwrap_or_else(|| panic!("{said}"))
        .iter()
        .map(|r| {
            let text = |key: &str| r[key].as_str().unwrap().to_owned();
            let total = r["figures"]["total"].as_u64().unwrap();
            (text("kind"), text("id"), total)
        })
        .collect();
    rows.sort();
    rows
}

fn row_of(kind: &str, id: &str, total: u64) -> (String, String, u64) {
    (kind.to_owned(), id.to_owned(), total)
}

/// US5.1 to US5.4: a project's tasks and sessions without one, in the period, with its
/// coordinators beside them; a viewer may read it.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_its_tasks_and_its_sessions_without_one() {
    let api = Api::start_with_tokens(authed(Role::Viewer), |_, _| {}).await;
    an_office(api.orchestrator.dir.path()).await;
    let mut ws = api.client().await;
    let said = view(&mut ws, "project", APP).await;
    assert_eq!(said["type"], "token_use", "{said}");
    let got = &said["view"];
    assert_eq!(got["name"], "Acme app", "{said}");
    assert_eq!(got["removed"], false);
    assert_eq!(got["total"]["total"], 45);
    assert_eq!(
        rows_of(&said),
        [row_of("session", "s2", 5), row_of("task", "t1", 40)]
    );
    assert_eq!(got["rows"].as_array().unwrap().len(), 2);
    assert!(got["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["name"] == "t1"));
    assert_eq!(got["beside"]["total"], 120, "{said}");
    assert_eq!(
        got["coordinators"],
        json!([{"id": "c1", "name": "release"}])
    );

    let month = view_over(&mut ws, "project", APP, "d30").await;
    assert_eq!(month["view"]["total"]["total"], 42, "{month}");
    let task = view(&mut ws, "task", "t1").await;
    assert_eq!(
        task["view"]["coordinators"],
        json!([{"id": "c1", "name": "release"}]),
        "{task}"
    );
}

/// US4.1 and US4.7: a coordinator is all its sessions, the tasks it handed out beside them.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_is_its_sessions_with_its_tasks_beside_them() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    an_office(api.orchestrator.dir.path()).await;
    let mut ws = api.client().await;
    let said = view(&mut ws, "coordinator", "c1").await;
    let got = &said["view"];
    assert_eq!(got["name"], "release", "{said}");
    assert_eq!(got["total"]["total"], 120);
    // Its workers without a task are not among the tasks it handed out: the rows add up to it.
    assert_eq!(got["beside"]["total"], 40, "{said}");
    assert_eq!(
        rows_of(&said),
        [
            row_of("session", "c-first", 100),
            row_of("session", "c-second", 20),
            row_of("task", "t1", 40),
        ]
    );
}

/// What was removed is read at its address as before; a project added again has its history.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_project_and_coordinator_keep_their_figures() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let dir = api.orchestrator.dir.path();
    an_office(dir).await;
    run(
        dir,
        vec![
            format!("DELETE FROM project_registry WHERE identity = '{APP}'"),
            "UPDATE coordinator_runtime SET state = 'removed', session_id = NULL".to_owned(),
        ],
    )
    .await;
    let mut ws = api.client().await;
    let project = view(&mut ws, "project", APP).await;
    assert_eq!(project["view"]["removed"], true, "{project}");
    assert_eq!(project["view"]["name"], "app");
    assert_eq!(project["view"]["total"]["total"], 45);
    assert_eq!(
        project["view"]["coordinators"],
        json!([{"id": "c1", "name": null}])
    );
    let coordinator = view(&mut ws, "coordinator", "c1").await;
    assert_eq!(coordinator["view"]["removed"], true, "{coordinator}");
    assert_eq!(coordinator["view"]["name"], Value::Null);
    assert_eq!(coordinator["view"]["total"]["total"], 120);

    registered(dir, APP, "Acme again").await;
    let again = view(&mut ws, "project", APP).await;
    assert_eq!(again["view"]["removed"], false, "{again}");
    assert_eq!(again["view"]["name"], "Acme again");
    assert_eq!(again["view"]["total"]["total"], 45);
}

/// US6, US4.5: the measurements come with the view, also of a coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn a_view_has_its_measurements() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let dir = api.orchestrator.dir.path();
    coordinating(dir, "c1", "release", "c-first").await;
    let mut request = record("m1", 100);
    let tool = Owner::new(Source::Micold, PartKind::Tool, Thing::Tool, "report_pr");
    request.startup = vec![(tool, 70)];
    request.tools = vec![(
        "Bash".to_owned(),
        ToolUse {
            calls: 2,
            failed: 1,
            failed_tokens: 9,
            ..ToolUse::default()
        },
    )];
    store(dir, "d-c", "c-first", vec![request]).await;
    let mut ws = api.client().await;
    let said = view(&mut ws, "coordinator", "c1").await;
    let measures = &said["view"]["measures"];
    assert_eq!(measures["startup"][0]["name"], "report_pr", "{said}");
    assert_eq!(measures["startup"][0]["not_used"], true);
    assert_eq!(measures["peak"]["tokens"], 100);
    assert_eq!(
        measures["failed"],
        json!([{"tool": "Bash", "failed": 1, "tokens": 9}])
    );
    assert_eq!(measures["ci_rounds"], json!([]));
}

async fn mark(ws: &mut Ws, kind: &str, id: &str, rule: &str, state: Value) -> Value {
    let asked = json!({"id": 9, "type": "mark_suggestion",
        "subject": {"kind": kind, "id": id}, "rule": rule, "key": "Read", "state": state});
    ws.ask(asked).await
}

/// The keys of the `done` and `not_useful` lists of `said`.
fn marked(said: &Value) -> (Vec<Value>, Vec<Value>) {
    let keys = |list: &str| {
        let rows = said["view"][list].as_array();
        let rows = rows.unwrap_or_else(|| panic!("{said}"));
        rows.iter().map(|r| r["key"].clone()).collect()
    };
    (keys("done"), keys("not_useful"))
}

/// Today in days since 1970-01-01 UTC.
fn today() -> i64 {
    unix_ms().div_euclid(DAY_MS)
}

/// US7.4 and US7.5: an owner and an operator mark, a viewer is refused and sees the marks.
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_is_made_by_an_owner_or_operator_and_refused_to_a_viewer() {
    for role in [Role::Owner, Role::Operator] {
        let api = Api::start_with_tokens(authed(role), |_, _| {}).await;
        an_office(api.orchestrator.dir.path()).await;
        let mut ws = api.client().await;
        for (kind, id) in [("project", APP), ("coordinator", "c1")] {
            let said = mark(&mut ws, kind, id, "oversized_output", json!("not_useful")).await;
            assert_eq!(said["type"], "suggestion_marked", "{role:?}: {said}");
            let view = view(&mut ws, kind, id).await;
            assert_eq!(marked(&view), (vec![], vec![json!("Read")]), "{view}");
        }
    }
    let api = Api::start_with_tokens(authed(Role::Viewer), |_, _| {}).await;
    an_office(api.orchestrator.dir.path()).await;
    let mut ws = api.client().await;
    let said = mark(
        &mut ws,
        "project",
        APP,
        "oversized_output",
        json!("not_useful"),
    )
    .await;
    assert_eq!(said["code"], "forbidden", "{said}");
    let view = view(&mut ws, "project", APP).await;
    assert_eq!(marked(&view), (vec![], vec![]), "{view}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mark_of_a_later_day_an_unknown_rule_or_a_task_is_invalid() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    an_office(api.orchestrator.dir.path()).await;
    let mut ws = api.client().await;
    let done = |day: i64| json!({ "done": day });
    for (kind, id, rule, state) in [
        ("project", APP, "oversized_output", done(today() + 1)),
        ("project", APP, "no_such_rule", done(today())),
        ("task", "t1", "oversized_output", done(today())),
        ("session", "s1", "oversized_output", json!("not_useful")),
    ] {
        let said = mark(&mut ws, kind, id, rule, state).await;
        assert_eq!(
            (&said["code"], &said["reason"]),
            (&json!("refused"), &json!("invalid")),
            "{kind} {rule}: {said}"
        );
    }
    let said = mark(&mut ws, "project", APP, "oversized_output", done(today())).await;
    assert_eq!(said["type"], "suggestion_marked", "{said}");
}

/// What a view answers `not_found` for is not marked; a removed one with history still is.
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_of_an_unknown_project_or_coordinator_is_not_found() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let dir = api.orchestrator.dir.path();
    an_office(dir).await;
    let mut ws = api.client().await;
    for kind in ["project", "coordinator"] {
        let said = mark(
            &mut ws,
            kind,
            "nobody",
            "oversized_output",
            json!("not_useful"),
        )
        .await;
        assert_eq!(said["code"], "not_found", "{said}");
    }
    run(
        dir,
        vec![
            "DELETE FROM project_registry".into(),
            "UPDATE coordinator_runtime SET state = 'removed', session_id = NULL".into(),
        ],
    )
    .await;
    for (kind, id) in [("project", APP), ("coordinator", "c1")] {
        let said = mark(&mut ws, kind, id, "oversized_output", json!("not_useful")).await;
        assert_eq!(said["type"], "suggestion_marked", "{kind}: {said}");
    }
}

/// The last write counts; open takes a mark back.
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_is_replaced_by_the_next_and_taken_back() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    an_office(api.orchestrator.dir.path()).await;
    let (mut first, mut second) = (api.client().await, api.client().await);
    let rule = "oversized_output";
    mark(&mut first, "project", APP, rule, json!("not_useful")).await;
    let done = json!({ "done": today() - 3 });
    mark(&mut second, "project", APP, rule, done).await;
    let view_of = view(&mut first, "project", APP).await;
    assert_eq!(marked(&view_of), (vec![json!("Read")], vec![]), "{view_of}");
    assert_eq!(view_of["view"]["done"][0]["done_on"], today() - 3);
    // A mark of the project is not the coordinator's.
    let coordinator = view(&mut first, "coordinator", "c1").await;
    assert_eq!(marked(&coordinator), (vec![], vec![]), "{coordinator}");

    let said = mark(&mut first, "project", APP, rule, json!("open")).await;
    assert_eq!(said["type"], "suggestion_marked", "{said}");
    let view = view(&mut second, "project", APP).await;
    assert_eq!(marked(&view), (vec![], vec![]), "{view}");
}

/// contracts/client-api.md §3: a mark is told to the other clients; it is kept over a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_is_told_to_other_clients_and_kept_over_a_restart() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    an_office(api.orchestrator.dir.path()).await;
    let mut other = api.client().await;
    other.ask(json!({"id": 1, "type": "subscribe"})).await;
    let mut ws = api.client().await;
    let done = json!({ "done": today() });
    mark(&mut ws, "project", APP, "oversized_output", done).await;
    mark(
        &mut ws,
        "coordinator",
        "c1",
        "read_again",
        json!("not_useful"),
    )
    .await;

    let mut told = (false, false);
    within("both marks", async {
        while told != (true, true) {
            for change in other.changes().await {
                if change["kind"] == "token_use" {
                    told.0 |= change["project"] == APP;
                    told.1 |= change["coordinator"] == "c1";
                }
            }
        }
    })
    .await;

    let api = Api::start_tokens_in(api.stop().await, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let project = view(&mut ws, "project", APP).await;
    assert_eq!(marked(&project), (vec![json!("Read")], vec![]), "{project}");
    let coordinator = view(&mut ws, "coordinator", "c1").await;
    assert_eq!(
        marked(&coordinator),
        (vec![], vec![json!("Read")]),
        "{coordinator}"
    );
}
