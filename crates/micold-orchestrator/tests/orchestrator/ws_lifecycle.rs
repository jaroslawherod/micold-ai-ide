//! #1738 M1 (US2, FR-005 to FR-008, SC-003, SC-004): over `/api/ws`, starting, stopping and
//! restarting leave one audit row each naming the signed-in user, and every refusal of the four
//! lifecycle requests leaves one row; no row holds a prompt, and a store that refuses the rows
//! changes no reply. Worktree creation rows that need the detached create are M2's.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::sync::Arc;

use micold_core::access::audit::AuditEntry;
use micold_core::access::auth::Role;
use micold_orchestrator::access::authn::StaticAuthenticator;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::linked_daemon::Daemon;
use crate::structured::fake_stream_cli;
use crate::ws_session_control::project_and_root;
use crate::ws_stateless_restart::interrupted_stack_with;
use crate::ws_support::{fast, Api, Ws};
use crate::ws_upstreams::audit_rows;

const PROMPT: &str = "DISTINCTIVE-PROMPT-TEXT";
const ACTIONS: [&str; 4] = [
    "worktree.create",
    "session.start",
    "session.stop",
    "task.restart",
];

struct Stack {
    auth: Arc<StaticAuthenticator>,
    api: Api,
    ws: Ws,
    project: String,
    root: String,
    _dir: tempfile::TempDir,
    _daemon: Daemon,
}

fn options(auth: &Arc<StaticAuthenticator>) -> ApiOptions {
    ApiOptions {
        authenticator: Some(Arc::clone(auth) as _),
        ..fast()
    }
}

/// An orchestrator whose sockets sign in as `role`, with daemon `d1` linked and one client.
async fn start(role: Role) -> Stack {
    start_seeded(role, |_, _| {}).await
}

async fn start_seeded(
    role: Role,
    seed: impl FnOnce(&std::path::Path, Arc<dyn micold_orchestrator::platform::runtime::Clock>) + Send,
) -> Stack {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let auth = StaticAuthenticator::new(role);
    let api = Api::start_with_tokens(options(&auth), seed).await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    Stack {
        auth,
        api,
        ws,
        project,
        root,
        _dir: dir,
        _daemon: daemon,
    }
}

impl Stack {
    fn create_worktree(&self, id: u64, daemon: &str) -> Value {
        json!({"id":id,"type":"create_worktree","daemon":daemon,"project":self.project,
            "branch":"fix/1_a","from":"new"})
    }

    fn create_session(&self, id: u64, daemon: &str, prompt: Option<&str>) -> Value {
        let mut request = json!({"id":id,"type":"create_session","daemon":daemon,
            "project":self.project,"location":self.root,"kind":{"provider":"claude_code"}});
        if let Some(prompt) = prompt {
            request["prompt"] = json!(prompt);
        }
        request
    }

    fn rows(&self) -> Vec<AuditEntry> {
        rows(&self.api)
    }
}

fn end_session(id: u64, daemon: &str, session: &str) -> Value {
    json!({"id":id,"type":"end_session","daemon":daemon,"session":session})
}

fn restart_task(id: u64, daemon: &str, task: &str) -> Value {
    json!({"id":id,"type":"restart_task","daemon":daemon,"task":task})
}

/// The lifecycle rows of the audit log, oldest first.
fn rows(api: &Api) -> Vec<AuditEntry> {
    let mut rows: Vec<_> = audit_rows(api.orchestrator.dir.path())
        .into_iter()
        .filter(|row| ACTIONS.contains(&row.action.as_str()))
        .collect();
    rows.sort_by_key(|row| row.seq);
    rows
}

fn session_of(reply: &Value) -> String {
    assert_eq!(reply["type"], "session_created", "{reply}");
    reply["session"].as_str().unwrap().to_owned()
}

fn assert_refused_by(row: &AuditEntry, action: &str, by: &str, reason: &str) {
    assert_eq!(row.action, action, "{row:?}");
    assert_eq!(row.actor, "user:test-user", "{row:?}");
    assert_eq!(
        row.detail,
        format!("outcome=refused by={by} reason={reason}"),
        "{row:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_starting_and_stopping_leaves_one_row_each_without_the_prompt() {
    let mut s = start(Role::Operator).await;
    let session = session_of(&s.ws.ask(s.create_session(1, "d1", Some(PROMPT))).await);
    assert_eq!(s.ws.ask(end_session(2, "d1", &session)).await["type"], "ok");

    let rows = s.rows();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].action, "session.start");
    assert_eq!(
        rows[0].target,
        format!(
            "daemon=d1 project={} location={} session={session}",
            s.project, s.root
        )
    );
    assert_eq!(rows[1].action, "session.stop");
    assert_eq!(rows[1].target, format!("daemon=d1 session={session}"));
    for row in &rows {
        assert_eq!(row.actor, "user:test-user", "{row:?}");
        assert_eq!(row.detail, "outcome=ok", "{row:?}");
        for field in [&row.actor, &row.action, &row.target, &row.detail] {
            assert!(!field.contains(PROMPT), "{row:?}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_restarting_a_task_leaves_one_row_and_a_second_click_a_failed_one() {
    let auth = StaticAuthenticator::new(Role::Owner);
    // Adding the org token is the owner's; the restart is the operator's.
    let (api, _d, mut ws, _project, _org, task) = interrupted_stack_with(options(&auth)).await;
    auth.set_role(Role::Operator);
    assert_eq!(ws.ask(restart_task(20, "d1", &task)).await["type"], "ok");
    let again = ws.ask(restart_task(21, "d1", &task)).await;
    assert_eq!(again["type"], "error", "a second click is refused: {again}");

    let restarts: Vec<_> = rows(&api)
        .into_iter()
        .filter(|row| row.action == "task.restart")
        .collect();
    assert_eq!(restarts.len(), 2, "{restarts:?}");
    for row in &restarts {
        assert_eq!(row.actor, "user:test-user", "{row:?}");
        assert_eq!(row.target, format!("daemon=d1 task={task}"), "{row:?}");
    }
    assert_eq!(restarts[0].detail, "outcome=ok");
    assert!(
        restarts[1].detail.starts_with("outcome=failed reason="),
        "{restarts:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewers_four_refused_requests_leave_four_role_rows_and_the_same_replies() {
    let mut s = start(Role::Viewer).await;
    let requests = [
        s.create_worktree(1, "d1"),
        s.create_session(2, "d1", Some(PROMPT)),
        end_session(3, "d1", "s"),
        restart_task(4, "d1", "t"),
    ];
    for request in requests {
        let reply = s.ws.ask(request).await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], "forbidden", "{reply}");
    }
    let rows = s.rows();
    assert_eq!(rows.len(), 4, "{rows:?}");
    for (row, action) in rows.iter().zip(ACTIONS) {
        assert_refused_by(row, action, "role", "forbidden");
        assert!(!format!("{row:?}").contains(PROMPT), "{row:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_the_operator_cannot_see_is_a_visibility_row_and_a_viewers_a_role_row() {
    let mut s = start(Role::Operator).await;
    let reply = s.ws.ask(end_session(1, "d9", "s")).await;
    assert_eq!(reply["reason"], "not_permitted", "{reply}");
    let rows = s.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_refused_by(&rows[0], "session.stop", "visibility", "not_permitted");
    assert_eq!(rows[0].target, "daemon=d9 session=s");

    // The same request from a viewer is the role's refusal, before the daemon is looked at.
    s.auth.set_role(Role::Viewer);
    let reply = s.ws.ask(end_session(2, "d9", "s")).await;
    assert_eq!(reply["code"], "forbidden", "{reply}");
    let rows = s.rows();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_refused_by(&rows[1], "session.stop", "role", "forbidden");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_starting_a_session_leaves_one_ok_row() {
    let mut s = start(Role::Owner).await;
    session_of(&s.ws.ask(s.create_session(1, "d1", None)).await);
    let rows = s.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].detail, "outcome=ok");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_demoted_operators_next_request_leaves_one_role_row() {
    let mut s = start(Role::Operator).await;
    s.auth.set_role(Role::Viewer);
    let reply = s.ws.ask(s.create_session(1, "d1", Some(PROMPT))).await;
    assert_eq!(reply["code"], "forbidden", "{reply}");
    let rows = s.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_refused_by(&rows[0], "session.start", "role", "forbidden");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_the_daemon_fails_leaves_one_failed_row_and_no_ok_row() {
    let mut s = start(Role::Operator).await;
    let mut request = s.create_session(1, "d1", Some(PROMPT));
    request["location"] = json!("elsewhere#");
    let reply = s.ws.ask(request).await;
    assert_eq!(reply["type"], "error", "{reply}");
    let reason = reply["reason"]
        .as_str()
        .or(reply["code"].as_str())
        .unwrap()
        .to_owned();
    let rows = s.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].detail, format!("outcome=failed reason={reason}"));
    assert_eq!(
        rows[0].target,
        format!("daemon=d1 project={} location=elsewhere#", s.project),
        "no session id on a failed start"
    );
    assert!(!format!("{rows:?}").contains(PROMPT), "{rows:?}");
}

/// Installs a trigger that refuses every audit row, in the store the orchestrator will open.
fn audit_down(
    data: &std::path::Path,
    _clock: Arc<dyn micold_orchestrator::platform::runtime::Clock>,
) {
    let handle = StoreHandle::open_sqlite(data).unwrap();
    handle
        .block_on(async {
            sqlx::query(
                "CREATE TRIGGER audit_down BEFORE INSERT ON audit_log \
                 BEGIN SELECT RAISE(FAIL, 'audit down'); END",
            )
            .execute(handle.pool())
            .await
        })
        .unwrap()
        .unwrap_or_else(|e| panic!("trigger: {e}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_store_that_refuses_the_rows_changes_no_reply_or_effect() {
    let mut s = start_seeded(Role::Operator, audit_down).await;
    let session = session_of(&s.ws.ask(s.create_session(1, "d1", None)).await);
    assert_eq!(s.ws.ask(end_session(2, "d1", &session)).await["type"], "ok");
    let missing = s.ws.ask(restart_task(3, "d1", "nobody")).await;
    assert_eq!(missing["code"], "not_found", "{missing}");
    assert!(s.rows().is_empty(), "the trigger refused every row");

    // Lift the trigger through a second handle: the connection is still served and rows resume.
    let data = s.api.orchestrator.dir.path().to_path_buf();
    std::thread::spawn(move || {
        let handle = StoreHandle::open_sqlite(&data).unwrap();
        handle
            .block_on(async {
                sqlx::query("DROP TRIGGER audit_down")
                    .execute(handle.pool())
                    .await
            })
            .unwrap()
            .unwrap();
    })
    .join()
    .unwrap();
    session_of(&s.ws.ask(s.create_session(4, "d1", None)).await);
    let rows = s.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].action, "session.start");
}
