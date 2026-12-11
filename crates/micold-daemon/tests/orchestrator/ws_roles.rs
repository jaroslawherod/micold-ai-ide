//! #1734 M1 (T006, US1, FR-001 to FR-003, FR-012, SC-001, SC-003): the role of the signed-in user
//! decides every request before it is routed. A literal matrix of every request kind against the
//! three roles; a viewer's change is refused with no daemon reached; the transcript and view kinds
//! are reads.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::client_api::classify::{sample_json, KINDS};
use micold_core::client_api::messages::{
    ContentEntry, Daemon, DaemonStatus, NewSessionKind, Snapshot,
};
use micold_core::orchestrator::Role;
use micold_daemon::orchestrator::directory::{ApiError, CreateOptions, LinkDirectory};
use serde_json::{json, Value};

use crate::ws_support::{authed, serve, Ws, ALLOWED};

/// Kinds that only read.
const READ: &[&str] = &[
    "ping",
    "list_daemons",
    "list_daemon_details",
    "list_sessions",
    "read_session",
    "subscribe",
    "list_providers",
    "list_branches",
    "list_issues",
    "review_status",
    "list_changes",
    "list_pr_changes",
    "file_diff",
    "pr_file_diff",
    "get_review",
    "list_tickets",
    "get_project_setup",
    "get_settings",
    "get_plan_usage",
    "render_prompt_template",
    "get_startup",
    "get_jira_token",
    "get_label_mapping",
    "get_daemon_env_allowlist",
    "get_github_tokens",
    "get_held_tokens",
    "list_github_tokens",
    "list_upstream_credentials",
    "list_project_registry",
    "list_interrupted_tasks",
    "open_transcript",
    "close_transcript",
    "report_view",
];

/// Kinds that change something an operator may change.
const WRITE: &[&str] = &[
    "forget_daemon",
    "reconnect_daemon",
    "create_session",
    "end_session",
    "rename_session",
    "open_terminal",
    "close_terminal",
    "terminal_input",
    "terminal_resize",
    "send_prompt",
    "answer_permission",
    "answer_confirmation",
    "set_effort",
    "set_permission_mode",
    "add_project",
    "forget_project",
    "create_worktree",
    "set_project_setup",
    "run_setup",
    "stop_setup",
    "open_setup",
    "close_setup",
    "edit_review",
    "set_reviewed",
    "send_review",
    "get_startup_script",
    "set_startup_script",
    "dismiss_env_notice",
    "update_settings",
    "set_jira_token",
    "set_label_mapping",
    "set_github_tokens",
    "set_github_token",
    "restart_task",
];

/// Kinds only the owner may issue.
const OWNER: &[&str] = &[
    "set_daemon_env_allowlist",
    "add_github_token",
    "replace_github_token",
    "remove_github_token",
    "map_project_token",
    "add_upstream_credential",
    "replace_upstream_credential",
    "remove_upstream_credential",
    "map_project_upstreams",
    "update_project",
    "delete_project",
    "create_enrollment_token",
    "list_enrollment_tokens",
    "revoke_enrollment_token",
    "revoke_daemon",
    "invite_create",
    "user_set_role",
    "user_remove",
    "identity_unlink",
];

/// What the role check does with a request.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Outcome {
    Served,
    RefusedNotPermitted,
    Forbidden,
}

/// The matrix: the outcome of `kind` for `role`; `None` for a kind with no row.
fn expected(kind: &str, role: Role) -> Option<Outcome> {
    let class = if READ.contains(&kind) {
        0
    } else if WRITE.contains(&kind) {
        1
    } else if OWNER.contains(&kind) {
        2
    } else {
        return None;
    };
    Some(match (role, class) {
        (_, 0) | (Role::Owner, _) | (Role::Operator, 1) => Outcome::Served,
        (_, 1) => Outcome::RefusedNotPermitted,
        _ => Outcome::Forbidden,
    })
}

/// A directory that sees daemon `d` and counts every call that would reach a daemon.
#[derive(Default)]
struct Recorder {
    reached: AtomicUsize,
}

impl Recorder {
    fn reach<T: Send + 'static>(&self) -> BoxFuture<'_, Result<T, ApiError>> {
        self.reached.fetch_add(1, Ordering::SeqCst);
        async { Err(ApiError::refused("unsupported", "not served here")) }.boxed()
    }
}

impl LinkDirectory for Recorder {
    fn list(&self) -> BoxFuture<'_, Snapshot> {
        let snapshot = Snapshot {
            daemons: vec![Daemon {
                id: "d".to_owned(),
                name: "d".to_owned(),
                status: DaemonStatus::Online,
            }],
            ..Snapshot::default()
        };
        async move { snapshot }.boxed()
    }

    fn read_session<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: bool,
    ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
        async { Ok(Vec::new()) }.boxed()
    }

    fn changed(&self) -> BoxFuture<'_, ()> {
        std::future::pending().boxed()
    }

    fn create_session<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: &'a NewSessionKind,
        _: CreateOptions<'a>,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        self.reach()
    }

    fn end_session<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        self.reach()
    }

    fn rename_session<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.reach()
    }

    fn add_project<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        self.reach()
    }

    fn forget_daemon<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        self.reach()
    }
}

async fn client(role: Role, directory: &Arc<Recorder>) -> Ws {
    let addr = serve(Arc::clone(directory) as _, authed(role)).await;
    Ws::connect(addr, Some(ALLOWED)).await.expect("upgrade")
}

/// The request of `kind`, with id 7.
fn request(kind: &str) -> Value {
    let mut value: Value = serde_json::from_str(&sample_json(kind)).expect("a JSON request");
    value["id"] = json!(7);
    value
}

fn outcome(reply: &Value) -> Outcome {
    match (reply["code"].as_str(), reply["reason"].as_str()) {
        (Some("refused"), Some("not_permitted")) => Outcome::RefusedNotPermitted,
        (Some("forbidden"), _) => Outcome::Forbidden,
        _ => Outcome::Served,
    }
}

#[test]
fn every_kind_has_a_row_in_the_matrix() {
    let rows: Vec<&str> = [READ, WRITE, OWNER].concat();
    let unique: BTreeSet<&str> = rows.iter().copied().collect();
    assert_eq!(unique.len(), rows.len(), "a kind has two rows");
    let kinds: BTreeSet<&str> = KINDS.iter().copied().collect();
    assert_eq!(unique, kinds, "a kind has no row, or a row names no kind");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_kind_is_decided_by_role_as_the_matrix_says() {
    for role in [Role::Viewer, Role::Operator, Role::Owner] {
        for kind in KINDS {
            let directory = Arc::new(Recorder::default());
            let mut ws = client(role, &directory).await;
            let reply = ws.ask(request(kind)).await;
            assert_eq!(
                Some(outcome(&reply)),
                expected(kind, role),
                "{kind} as {role:?}: {reply}"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewers_change_reaches_no_daemon_and_names_a_reason_only() {
    let directory = Arc::new(Recorder::default());
    let mut ws = client(Role::Viewer, &directory).await;
    for kind in WRITE.iter().chain(OWNER) {
        let reply = ws.ask(request(kind)).await;
        assert_eq!(reply["type"], "error", "{kind}: {reply}");
        let text = reply.to_string();
        assert!(!text.contains("\"d\""), "{kind} discloses a name: {text}");
    }
    assert_eq!(directory.reached.load(Ordering::SeqCst), 0);
    let refused = ws.ask(request("create_session")).await;
    assert_eq!(refused["code"], "refused", "{refused}");
    assert_eq!(refused["reason"], "not_permitted", "{refused}");
    let forbidden = ws.ask(request("invite_create")).await;
    assert_eq!(forbidden["code"], "forbidden", "{forbidden}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_drives_a_visible_daemon_and_an_owner_everything() {
    for role in [Role::Operator, Role::Owner] {
        let directory = Arc::new(Recorder::default());
        let mut ws = client(role, &directory).await;
        let reply = ws.ask(request("end_session")).await;
        assert_eq!(outcome(&reply), Outcome::Served, "{role:?}: {reply}");
        assert_eq!(directory.reached.load(Ordering::SeqCst), 1, "{role:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_follows_a_transcript_and_reports_its_view() {
    let directory = Arc::new(Recorder::default());
    let mut ws = client(Role::Viewer, &directory).await;
    for kind in ["open_transcript", "close_transcript", "report_view"] {
        let reply = ws.ask(request(kind)).await;
        assert_eq!(outcome(&reply), Outcome::Served, "{kind}: {reply}");
    }
    for kind in ["open_terminal", "terminal_input", "terminal_resize"] {
        let reply = ws.ask(request(kind)).await;
        assert_eq!(outcome(&reply), Outcome::RefusedNotPermitted, "{kind}");
    }
}
