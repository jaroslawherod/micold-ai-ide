//! Feature 776, US1: a location holds at most one session, and the daemon is what enforces it.
//!
//! Every test drives the real `SessionCreate` request over a connection, so the refusal is the one
//! a client sees, and reads the catalog back to prove a refused request changed nothing.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, ErrorKind, OperationResult, SessionDefinition,
};
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{FakeProjectStore, JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

#[path = "support/conn.rs"]
mod conn;
#[path = "support/mcp.rs"]
mod mcp;
use conn::{connect, connect_link, Client};
use mcp::{add_worktree, init_repo, sid};

const BOUND: Duration = Duration::from_secs(20);

/// A project at `project` with `sessions`, and a catalog over it. `running` is marked running.
fn state_with(
    project: &Path,
    store_dir: &Path,
    sessions: Vec<Session>,
    running: &[SessionId],
) -> Arc<DaemonState> {
    let mut map = BTreeMap::new();
    map.insert(project.to_path_buf(), sessions);
    let workspace = Workspace {
        projects: vec![Project::new(
            project.to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project.to_path_buf()),
        sessions: map,
        ..Default::default()
    };
    let mut catalog = Catalog::load(
        Box::new(FakeProjectStore::loaded(workspace)),
        Box::new(JsonFileSettingsStore::at(store_dir.join("settings.json"))),
    );
    for id in running {
        catalog.mark_session_running(*id);
    }
    Arc::new(DaemonState::new(catalog))
}

fn shell(id: SessionId, worktree: Option<&str>) -> Session {
    let location = match worktree {
        Some(dir) => SessionLocation::Worktree(dir.to_string()),
        None => SessionLocation::Default,
    };
    Session::restored(
        id,
        location,
        SessionLabel::Named("Shell".into()),
        TerminalMode::Regular,
        AiCli::ClaudeCode,
    )
}

fn create(req: u64, project: &Path, dir: &str) -> ClientMsg {
    create_with(req, project, dir, false)
}

fn create_with(req: u64, project: &Path, dir: &str, allow_additional_session: bool) -> ClientMsg {
    ClientMsg::SessionCreate {
        req,
        project: project.to_path_buf(),
        worktree_dir: dir.to_string(),
        provider: AiCli::ClaudeCode,
        kind: Default::default(),
        permission_mode: Default::default(),
        first_prompt: None,
        allow_additional_session,
        model: Default::default(),
        effort: Default::default(),
    }
}

/// The first `OperationError`/`SessionCreated` answering `req`.
async fn answer(client: &mut Client, req: u64) -> DaemonMsg {
    tokio::time::timeout(BOUND, async {
        loop {
            match client.next().await.expect("stream open").unwrap() {
                Frame::Control(
                    m @ (DaemonMsg::OperationError { req: r, .. }
                    | DaemonMsg::OperationOk { req: r, .. }),
                ) if r == req => return m,
                _ => continue,
            }
        }
    })
    .await
    .expect("the request is answered")
}

fn count(state: &DaemonState, project: &Path) -> usize {
    state.sessions_for(project).len()
}

fn kill_all(state: &DaemonState, project: &Path) {
    for s in state.sessions_for(project) {
        for pty in state.remove_session(s.id) {
            let _ = pty.kill();
        }
    }
}

async fn refused_in_worktree_with(running: bool) {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let running_ids: Vec<_> = running.then(|| sid(1)).into_iter().collect();
    let state = state_with(
        project.path(),
        store.path(),
        vec![shell(sid(1), Some("wt"))],
        &running_ids,
    );
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(create(1, project.path(), "wt")))
        .await
        .unwrap();
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError {
            kind,
            message,
            detail,
            ..
        } => {
            assert_eq!(kind, ErrorKind::Refused);
            assert!(
                message.contains("already has a main session"),
                "names the occupant: {message}"
            );
            assert_eq!(
                detail.as_deref(),
                Some(sid(1).0.to_string().as_str()),
                "carries the existing session's id"
            );
        }
        other => panic!("a second session is refused: {other:?}"),
    }
    assert_eq!(count(&state, project.path()), 1, "the catalog is unchanged");
}

#[tokio::test]
async fn a_second_session_in_a_worktree_is_refused_when_the_first_is_idle() {
    refused_in_worktree_with(false).await;
}

#[tokio::test]
async fn a_second_session_in_a_worktree_is_refused_when_the_first_is_running() {
    refused_in_worktree_with(true).await;
}

#[tokio::test]
async fn a_second_session_in_the_project_root_is_refused() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    let state = state_with(project.path(), store.path(), vec![shell(sid(1), None)], &[]);
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(create(1, project.path(), "")))
        .await
        .unwrap();
    assert!(matches!(
        answer(&mut client, 1).await,
        DaemonMsg::OperationError {
            kind: ErrorKind::Refused,
            ..
        }
    ));
    assert_eq!(count(&state, project.path()), 1);
}

#[tokio::test]
async fn a_worktree_with_only_an_archived_session_accepts_one() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let mut old = shell(sid(1), Some("wt"));
    old.archive();
    let state = state_with(project.path(), store.path(), vec![old], &[]);
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(create(1, project.path(), "wt")))
        .await
        .unwrap();
    assert!(
        matches!(answer(&mut client, 1).await, DaemonMsg::OperationOk { .. }),
        "an archived session does not occupy the worktree"
    );
    assert_eq!(
        count(&state, project.path()),
        1,
        "the new session; archived ones are not listed"
    );
    kill_all(&state, project.path());
}

/// FR-009: requests racing for one empty worktree create exactly one session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_hundred_concurrent_creates_for_an_empty_worktree_make_exactly_one() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(project.path(), store.path(), vec![], &[]);

    let mut tasks = Vec::new();
    for c in 0..10u64 {
        let state = Arc::clone(&state);
        let path = project.path().to_path_buf();
        tasks.push(tokio::spawn(async move {
            let mut client = connect(&state).await;
            for i in 0..10u64 {
                client
                    .send(Frame::Control(create(c * 10 + i, &path, "wt")))
                    .await
                    .unwrap();
            }
            let mut refused = 0;
            let mut other = 0;
            for _ in 0..10 {
                match tokio::time::timeout(BOUND, async {
                    loop {
                        match client.next().await.expect("stream open").unwrap() {
                            Frame::Control(
                                m @ (DaemonMsg::OperationError { .. }
                                | DaemonMsg::OperationOk { .. }),
                            ) => return m,
                            _ => continue,
                        }
                    }
                })
                .await
                {
                    Ok(DaemonMsg::OperationError {
                        kind: ErrorKind::Refused,
                        ..
                    }) => refused += 1,
                    Ok(_) => other += 1,
                    Err(_) => break,
                }
            }
            (refused, other)
        }));
    }
    let (mut refused, mut other) = (0, 0);
    for t in tasks {
        let (r, o) = t.await.unwrap();
        refused += r;
        other += o;
    }
    assert_eq!(refused, 99, "every request but one is refused");
    assert!(other <= 1, "at most one request was accepted: {other}");
    assert_eq!(count(&state, project.path()), 1, "one session exists");
    kill_all(&state, project.path());
}

/// The first session's record as JSON, to prove a request beside it left it byte-identical.
fn record_of(state: &DaemonState, project: &Path, id: SessionId) -> String {
    let session = state
        .sessions_for(project)
        .into_iter()
        .find(|s| s.id == id)
        .expect("the session is listed");
    format!("{session:?}")
}

/// FR-015, scenario 5: the explicit request adds a second session and leaves the first untouched.
async fn soft_limit_adds_beside(dir: &str, worktree: Option<&str>) {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    if let Some(wt) = worktree {
        add_worktree(project.path(), wt);
    }
    let state = state_with(
        project.path(),
        store.path(),
        vec![shell(sid(1), worktree)],
        &[],
    );
    let before = record_of(&state, project.path(), sid(1));
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(create_with(1, project.path(), dir, true)))
        .await
        .unwrap();
    assert!(
        matches!(answer(&mut client, 1).await, DaemonMsg::OperationOk { .. }),
        "the explicit request is honoured"
    );
    assert_eq!(count(&state, project.path()), 2, "a second session exists");
    assert_eq!(
        record_of(&state, project.path(), sid(1)),
        before,
        "the first session's record is byte-identical"
    );
    kill_all(&state, project.path());
}

#[tokio::test]
async fn soft_limit_flag_adds_a_second_session_in_an_occupied_worktree() {
    soft_limit_adds_beside("wt", Some("wt")).await;
}

#[tokio::test]
async fn soft_limit_flag_adds_a_second_session_in_the_project_root() {
    soft_limit_adds_beside("", None).await;
}

#[tokio::test]
async fn soft_limit_flag_on_a_free_worktree_creates_its_first_session() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(create_with(1, project.path(), "wt", true)))
        .await
        .unwrap();
    assert!(matches!(
        answer(&mut client, 1).await,
        DaemonMsg::OperationOk { .. }
    ));
    assert_eq!(count(&state, project.path()), 1);
    kill_all(&state, project.path());
}

#[tokio::test]
async fn soft_limit_without_the_flag_is_still_refused_and_names_the_way_forward() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(
        project.path(),
        store.path(),
        vec![shell(sid(1), Some("wt"))],
        &[],
    );
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(create_with(1, project.path(), "wt", false)))
        .await
        .unwrap();
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError {
            kind: ErrorKind::Refused,
            message,
            ..
        } => assert!(
            message.contains("allow_additional_session: true"),
            "FR-003: {message}"
        ),
        other => panic!("refused without the flag: {other:?}"),
    }
    assert_eq!(count(&state, project.path()), 1);
}

/// Requests that carry the flag each create their own session (FR-005).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn soft_limit_concurrent_flagged_creates_each_make_a_session() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    // One at a time: `answer` drops frames for other requests, so overlapping sends could lose one.
    for i in 0..5u64 {
        client
            .send(Frame::Control(create_with(i, project.path(), "wt", true)))
            .await
            .unwrap();
        assert!(matches!(
            answer(&mut client, i).await,
            DaemonMsg::OperationOk { .. }
        ));
    }
    assert_eq!(count(&state, project.path()), 5);
    kill_all(&state, project.path());
}

// --- US2: `WorktreeCreate` with a definition (FR-006) ---------------------------------------------

/// `PATH` is process-wide: the tests below set it to a directory they control, one at a time.
static PATH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Set `PATH` to `bin` (and the system's) for a test; restored on drop.
struct PathGuard(Option<std::ffi::OsString>);

impl PathGuard {
    fn set(bin: &Path) -> Self {
        let saved = std::env::var_os("PATH");
        let paths = [bin.to_path_buf(), "/usr/bin".into(), "/bin".into()];
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
        Self(saved)
    }
}

impl Drop for PathGuard {
    fn drop(&mut self) {
        match self.0.take() {
            Some(path) => std::env::set_var("PATH", path),
            None => std::env::remove_var("PATH"),
        }
    }
}

/// A `claude` stand-in that reads its input until closed.
#[cfg(unix)]
fn stand_in_claude(bin: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let path = bin.join("claude");
    std::fs::write(&path, "#!/bin/sh\nexec cat > /dev/null\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn worktree_create(
    req: u64,
    project: &Path,
    dir: &str,
    session: Option<SessionDefinition>,
) -> ClientMsg {
    ClientMsg::WorktreeCreate {
        req,
        project: project.to_path_buf(),
        branch: dir.to_string(),
        dir_name: dir.to_string(),
        mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
        session,
    }
}

fn worktree_dirs(project: &Path) -> Vec<String> {
    std::fs::read_dir(project.join(".claude/worktrees"))
        .map(|dir| {
            dir.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// US2 s1/s5 at the wire: a definition makes the worktree and its session together and the reply
/// names the session; none leaves the worktree without one, as before.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn worktree_create_with_a_definition_creates_the_session_with_it() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;

    client
        .send(Frame::Control(worktree_create(
            1,
            project.path(),
            "plain",
            None,
        )))
        .await
        .unwrap();
    match answer(&mut client, 1).await {
        DaemonMsg::OperationOk {
            result: OperationResult::WorktreeCreated { dir_name, session },
            ..
        } => {
            assert_eq!(dir_name, "plain");
            assert_eq!(session, None, "no definition, no session");
        }
        other => panic!("created: {other:?}"),
    }
    assert_eq!(count(&state, project.path()), 0);

    let definition = SessionDefinition::new(AiCli::ClaudeCode, None);
    client
        .send(Frame::Control(worktree_create(
            2,
            project.path(),
            "with-session",
            Some(definition),
        )))
        .await
        .unwrap();
    let id = match answer(&mut client, 2).await {
        DaemonMsg::OperationOk {
            result: OperationResult::WorktreeCreated { session, .. },
            ..
        } => session.expect("the reply names the session"),
        other => panic!("created: {other:?}"),
    };
    let sessions = state.sessions_for(project.path());
    assert_eq!(sessions.len(), 1, "one session");
    assert_eq!(sessions[0].id, id);
    assert_eq!(sessions[0].worktree_dir.as_deref(), Some("with-session"));
    kill_all(&state, project.path());
}

/// #2126 T037 (FR-019): a work order makes the worktree on its branch and the session in it, and
/// is answered as the worktree create it describes. The order names the project and the issue,
/// never a token (the hand-over is M5b).
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_work_order_creates_the_worktree_for_its_issue_and_branch_with_a_session() {
    use micold_core::coordination::work_order::{
        build_work_order, OrderIssue, OrderRequest, TaskId,
    };
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};

    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    github_origin(project.path());
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;

    let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    let built = build_work_order(
        &entry,
        &ProjectTokenChoice::None,
        OrderRequest {
            task_id: TaskId::generate(),
            branch: "42-fix-login".into(),
            mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
            issue: Some(OrderIssue {
                reference: "42".into(),
                title: "Fix login".into(),
            }),
            session: Some(SessionDefinition::new(AiCli::ClaudeCode, None)),
        },
    )
    .unwrap();
    let wire = serde_json::to_string(&built.order).unwrap();
    assert!(!wire.contains("token"), "no token travels: {wire}");
    client
        .send(Frame::Control(ClientMsg::WorkOrder {
            req: 1,
            project: project.path().to_path_buf(),
            order: Box::new(built.order),
        }))
        .await
        .unwrap();
    let id = match answer(&mut client, 1).await {
        DaemonMsg::OperationOk {
            result: OperationResult::WorktreeCreated { dir_name, session },
            ..
        } => {
            assert_eq!(dir_name, "42-fix-login");
            session.expect("the reply names the session")
        }
        other => panic!("created: {other:?}"),
    };
    assert_eq!(worktree_dirs(project.path()), ["42-fix-login"]);
    let head = std::process::Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(project.path().join(".claude/worktrees/42-fix-login"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&head.stdout).trim(), "42-fix-login");
    let sessions = state.sessions_for(project.path());
    assert_eq!(sessions.len(), 1, "one session");
    assert_eq!(sessions[0].id, id);
    assert_eq!(sessions[0].worktree_dir.as_deref(), Some("42-fix-login"));
    // #2225 T015 (FR-002 (8)): a work order's Claude session definition starts structured, in
    // Auto (FR-008, never Bypass).
    assert_eq!(
        sessions[0].kind,
        micold_core::sessions::session::SessionKind::Structured
    );
    assert_eq!(
        sessions[0].permission_mode,
        micold_core::sessions::session::PermissionMode::Auto
    );
    kill_all(&state, project.path());
}

/// The project's origin, so the daemon derives `remote:github.com/acme/app` for it (a work
/// order's project identity is checked against it, #2126 M5b).
#[cfg(unix)]
fn github_origin(dir: &Path) {
    let out = std::process::Command::new("git")
        .args(["remote", "add", "origin", "https://github.com/acme/app.git"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success());
}

/// #2126 M5a: an order whose `dir_name` is not the one its branch names (here a path out of the
/// worktree root) is refused and creates nothing.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_work_order_naming_a_traversal_directory_is_refused_and_creates_nothing() {
    use micold_core::coordination::work_order::{build_work_order, OrderRequest, TaskId};
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};

    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    github_origin(project.path());
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    let mut order = build_work_order(
        &entry,
        &ProjectTokenChoice::None,
        OrderRequest {
            task_id: TaskId::generate(),
            branch: "42-fix-login".into(),
            mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
            issue: None,
            session: None,
        },
    )
    .unwrap()
    .order;
    order.dir_name = "../../escape".into();
    client
        .send(Frame::Control(ClientMsg::WorkOrder {
            req: 1,
            project: project.path().to_path_buf(),
            order: Box::new(order),
        }))
        .await
        .unwrap();
    assert!(
        matches!(
            answer(&mut client, 1).await,
            DaemonMsg::OperationError { .. }
        ),
        "refused"
    );
    assert!(worktree_dirs(project.path()).is_empty());
    assert!(!project.path().join("../escape").exists());
    assert!(state.sessions_for(project.path()).is_empty());
}

/// #2126 M8 (review A F4): a refused order applies none of its Jira settings: neither one for a
/// path the daemon does not list nor one the order's own checks refuse leaves a Jira connection
/// behind in the daemon's settings.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_work_order_applies_no_jira_settings() {
    use micold_core::coordination::work_order::{build_work_order, OrderRequest, TaskId};
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{
        JiraLink, ProjectEntry, ProjectJira, ProjectTokenChoice,
    };

    let project = tempfile::tempdir().unwrap();
    let unlisted = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    github_origin(project.path());
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let mut entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    entry.jira = Some(ProjectJira {
        connection: Some(JiraLink {
            site: "https://acme.atlassian.net".into(),
            project_key: "APP".into(),
            email: "dev@acme.test".into(),
        }),
        base_url: None,
    });
    let order = || {
        build_work_order(
            &entry,
            &ProjectTokenChoice::None,
            OrderRequest {
                task_id: TaskId::generate(),
                branch: "42-fix-login".into(),
                mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
                issue: None,
                session: None,
            },
        )
        .unwrap()
        .order
    };
    let mut escaping = order();
    escaping.dir_name = "../../escape".into();
    for (req, path, order) in [(1, unlisted.path(), order()), (2, project.path(), escaping)] {
        client
            .send(Frame::Control(ClientMsg::WorkOrder {
                req,
                project: path.to_path_buf(),
                order: Box::new(order),
            }))
            .await
            .unwrap();
        assert!(
            matches!(
                answer(&mut client, req).await,
                DaemonMsg::OperationError { .. }
            ),
            "order {req} is refused"
        );
        assert_eq!(
            state.jira_connection(path),
            None,
            "order {req} applied Jira"
        );
    }
}

/// #2126 M8 (round 2, review A2 F1, F2): Jira settings are applied only once the order is held, for
/// a worktree order and for a location order alike. An order refused for a missing location or for
/// a task already running in its directory applies none; one that is held applies them.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_order_applies_jira_only_once_it_is_held() {
    use micold_core::coordination::work_order::{
        build_location_order, build_work_order, OrderRequest, TaskId,
    };
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{
        JiraLink, ProjectEntry, ProjectJira, ProjectTokenChoice,
    };

    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    github_origin(project.path());
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let mut entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    // Without a tracker, but with an author: an order with nothing to hold runs no task (#2816).
    let mut bare = entry.clone();
    bare.git_identity = Some(micold_core::workspaces::project_registry::GitIdentity {
        name: "Ada".into(),
        email: "ada@example.com".into(),
    });
    entry.jira = Some(ProjectJira {
        connection: Some(JiraLink {
            site: "https://acme.atlassian.net".into(),
            project_key: "APP".into(),
            email: "dev@acme.test".into(),
        }),
        base_url: None,
    });
    let location = |entry: &ProjectEntry, dir: &str| {
        build_location_order(entry, &ProjectTokenChoice::None, TaskId::generate(), dir)
            .unwrap()
            .order
    };
    let worktree = |entry: &ProjectEntry| {
        build_work_order(
            entry,
            &ProjectTokenChoice::None,
            OrderRequest {
                task_id: TaskId::generate(),
                branch: "42-fix-login".into(),
                mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
                issue: None,
                session: None,
            },
        )
        .unwrap()
        .order
    };
    let send = |req: u64, order: micold_core::coordination::work_order::WorkOrder| {
        Frame::Control(ClientMsg::WorkOrder {
            req,
            project: project.path().to_path_buf(),
            order: Box::new(order),
        })
    };
    // A location the daemon does not have: refused, nothing applied.
    client
        .send(send(1, location(&entry, "nowhere")))
        .await
        .unwrap();
    assert!(matches!(
        answer(&mut client, 1).await,
        DaemonMsg::OperationError { .. }
    ));
    assert_eq!(state.jira_connection(project.path()), None, "no location");
    // A task already running in the checkout: a second location order is refused, nothing applied.
    client.send(send(2, location(&bare, ""))).await.unwrap();
    assert!(matches!(
        answer(&mut client, 2).await,
        DaemonMsg::OperationOk { .. }
    ));
    client.send(send(3, location(&entry, ""))).await.unwrap();
    assert!(matches!(
        answer(&mut client, 3).await,
        DaemonMsg::OperationError { .. }
    ));
    assert_eq!(state.jira_connection(project.path()), None, "location held");
    // The same for a worktree order whose directory a location order holds.
    std::fs::create_dir_all(project.path().join(".claude/worktrees/42-fix-login")).unwrap();
    client
        .send(send(4, location(&bare, "42-fix-login")))
        .await
        .unwrap();
    assert!(matches!(
        answer(&mut client, 4).await,
        DaemonMsg::OperationOk { .. }
    ));
    let mut held = worktree(&entry);
    held.token = Some(micold_core::coordination::work_order::HandedToken::new(
        "t",
        micold_core::access::scoped_credential::SecretToken::new("v"),
    ));
    client.send(send(5, held)).await.unwrap();
    assert!(matches!(
        answer(&mut client, 5).await,
        DaemonMsg::OperationError { .. }
    ));
    assert_eq!(state.jira_connection(project.path()), None, "worktree held");
    // A location order that is held applies them.
    std::fs::create_dir_all(project.path().join(".claude/worktrees/free")).unwrap();
    client
        .send(send(6, location(&entry, "free")))
        .await
        .unwrap();
    assert!(matches!(
        answer(&mut client, 6).await,
        DaemonMsg::OperationOk { .. }
    ));
    assert!(state.jira_connection(project.path()).is_some(), "applied");
}

/// #2126 M5b (drift-M5a.md, T042): an order for another project than the one at its path is
/// refused `project_mismatch` and creates nothing: a token held for one project is never used in
/// another's directory.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_work_order_for_another_project_than_the_one_at_its_path_is_refused() {
    use micold_core::coordination::work_order::{build_work_order, OrderRequest, TaskId};
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};

    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    github_origin(project.path());
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/other/lib").unwrap());
    let order = build_work_order(
        &entry,
        &ProjectTokenChoice::None,
        OrderRequest {
            task_id: TaskId::generate(),
            branch: "42-fix-login".into(),
            mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
            issue: None,
            session: None,
        },
    )
    .unwrap()
    .order;
    client
        .send(Frame::Control(ClientMsg::WorkOrder {
            req: 1,
            project: project.path().to_path_buf(),
            order: Box::new(order),
        }))
        .await
        .unwrap();
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError { message, .. } => {
            assert!(message.starts_with("project_mismatch"), "{message}");
            assert!(message.contains("remote:github.com/acme/app"), "{message}");
        }
        other => panic!("refused: {other:?}"),
    }
    assert!(worktree_dirs(project.path()).is_empty());
}

/// #2126 M5b T048 (US2, FR-008, FR-009, FR-011, SC-002, SC-004): sessions for two projects of one
/// daemon, started from work orders with two tokens, each get their own task socket, the session
/// environment names it and holds no value, and ending the tasks leaves nothing held.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sessions_for_two_projects_hold_two_tokens_then_release_and_sweep() {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::coordination::work_order::{
        build_work_order, HandedToken, OrderRequest, TaskId,
    };
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};
    use micold_daemon::access::task_tokens::{ask, TASK_ID_ENV, TASK_SOCK_ENV};
    use std::os::unix::fs::PermissionsExt;

    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    let dump = bin.path().join("claude");
    std::fs::write(
        &dump,
        "#!/bin/sh\nenv > \"$PWD/.task-env\"\nexec cat > /dev/null\n",
    )
    .unwrap();
    std::fs::set_permissions(&dump, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _path = PathGuard::set(bin.path());
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let store = tempfile::tempdir().unwrap();
    for (dir, remote) in [(&one, "acme/app"), (&two, "other/lib")] {
        init_repo(dir.path());
        std::process::Command::new("git")
            .args([
                "remote",
                "add",
                "origin",
                &format!("https://github.com/{remote}.git"),
            ])
            .current_dir(dir.path())
            .output()
            .unwrap();
    }
    let state = {
        let mut sessions = BTreeMap::new();
        sessions.insert(one.path().to_path_buf(), Vec::new());
        sessions.insert(two.path().to_path_buf(), Vec::new());
        let workspace = Workspace {
            projects: vec![
                Project::new(one.path().to_path_buf(), true, Availability::Available),
                Project::new(two.path().to_path_buf(), true, Availability::Available),
            ],
            active: Some(one.path().to_path_buf()),
            sessions,
            ..Default::default()
        };
        Arc::new(DaemonState::new(Catalog::load(
            Box::new(FakeProjectStore::loaded(workspace)),
            Box::new(JsonFileSettingsStore::at(
                store.path().join("settings.json"),
            )),
        )))
    };
    let mut client = connect(&state).await;
    let (secret_one, secret_two) = ("ghp_secret_one_8f3a", "ghp_secret_two_c41d");
    let mut tasks = Vec::new();
    for (req, (dir, identity, name, secret)) in [
        (&one, "remote:github.com/acme/app", "one", secret_one),
        (&two, "remote:github.com/other/lib", "two", secret_two),
    ]
    .into_iter()
    .enumerate()
    {
        let task = TaskId::new(format!("task-{name}"));
        let entry = ProjectEntry::new(ProjectIdentity::new(identity).unwrap());
        let order = build_work_order(
            &entry,
            &ProjectTokenChoice::None,
            OrderRequest {
                task_id: task.clone(),
                branch: format!("fix-{name}"),
                mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
                issue: None,
                session: Some(SessionDefinition::new(AiCli::ClaudeCode, None)),
            },
        )
        .unwrap()
        .order
        .with_token(HandedToken::new(name, SecretToken::new(secret)));
        let req = req as u64 + 1;
        client
            .send(Frame::Control(ClientMsg::WorkOrder {
                req,
                project: dir.path().to_path_buf(),
                order: Box::new(order),
            }))
            .await
            .unwrap();
        assert!(
            matches!(
                answer(&mut client, req).await,
                DaemonMsg::OperationOk {
                    result: OperationResult::WorktreeCreated { .. },
                    ..
                }
            ),
            "{name} created"
        );
        tasks.push((task, dir, name, secret));
    }
    let held = state.task_tokens().held();
    assert_eq!(held.len(), 2, "{held:?}");
    assert_ne!(held[0].token_name, held[1].token_name);
    let mut socks = Vec::new();
    for (task, dir, name, secret) in &tasks {
        let dump = dir
            .path()
            .join(format!(".claude/worktrees/fix-{name}/.task-env"));
        let started = std::time::Instant::now();
        // The shell writes the file as it lists the environment: wait for the line, not the file.
        while !std::fs::read_to_string(&dump).is_ok_and(|e| e.contains(TASK_SOCK_ENV))
            && started.elapsed() < Duration::from_secs(20)
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let env = std::fs::read_to_string(&dump).expect("the session's environment");
        let var = |key: &str| {
            env.lines()
                .find_map(|l| l.strip_prefix(&format!("{key}=")))
                .map(str::to_owned)
        };
        assert_eq!(var(TASK_ID_ENV).as_deref(), Some(task.as_str()), "{env}");
        let sock = std::path::PathBuf::from(var(TASK_SOCK_ENV).expect("a socket"));
        assert!(
            !env.contains(secret_one) && !env.contains(secret_two),
            "no value in the session's environment"
        );
        micold_core::access::socket_peers::register(std::process::id(), &sock);
        assert_eq!(ask(&sock).unwrap().expose(), *secret, "{name}'s own token");
        socks.push(sock);
    }
    assert_ne!(socks[0], socks[1]);
    for (n, (task, ..)) in tasks.iter().enumerate() {
        client
            .send(Frame::Control(ClientMsg::EndTask {
                task_id: task.clone(),
            }))
            .await
            .unwrap();
        client
            .send(Frame::Control(ClientMsg::Ping { nonce: 9 }))
            .await
            .unwrap();
        tokio::time::timeout(BOUND, async {
            loop {
                if let Frame::Control(DaemonMsg::Pong { .. }) =
                    client.next().await.expect("stream open").unwrap()
                {
                    break;
                }
            }
        })
        .await
        .expect("the ping is answered");
        assert!(!socks[n].exists(), "the socket of task {n} is gone");
        assert!(ask(&socks[n]).is_err());
    }
    assert!(state.task_tokens().held().is_empty());
    kill_all(&state, one.path());
    kill_all(&state, two.path());
}

/// US2 s4 at the wire: a CLI that is not available leaves no worktree and no session.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn worktree_create_with_a_missing_cli_creates_nothing() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    let _path = PathGuard::set(bin.path());
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let before = worktree_dirs(project.path());

    let definition = SessionDefinition::new(AiCli::Pi, Some("go".into()));
    client
        .send(Frame::Control(worktree_create(
            1,
            project.path(),
            "nothing",
            Some(definition),
        )))
        .await
        .unwrap();
    assert!(
        matches!(
            answer(&mut client, 1).await,
            DaemonMsg::OperationError {
                kind: ErrorKind::Refused,
                ..
            }
        ),
        "a missing CLI is refused"
    );
    assert_eq!(count(&state, project.path()), 0, "no session");
    assert_eq!(worktree_dirs(project.path()), before, "no worktree");
}

/// Turns environment-include on with a script in `dir` that puts `dir`/`added` in front of `PATH`.
#[cfg(unix)]
fn startup_script_adds(state: &DaemonState, dir: &Path, added: &str) {
    let script = dir.join("env-include.sh");
    std::fs::write(
        &script,
        format!("export PATH=\"{}:$PATH\"\n", dir.join(added).display()),
    )
    .unwrap();
    state
        .set_env_include(Some(true), Some(script.display().to_string()), Some(20))
        .unwrap();
}

/// What `create_worktree` with a session is answered, asked by a session in the project root.
#[cfg(unix)]
async fn agent_creates_with_a_session(
    state: &Arc<DaemonState>,
    store: &Path,
    branch: &str,
) -> serde_json::Value {
    let addr = mcp::serve_tool_server(state, store.join("mcp")).await;
    mcp::call_tool_terminal(
        addr,
        &mcp::credential(state, sid(1)),
        "create_worktree",
        serde_json::json!({"branch": branch, "ai_cli": "claude_code"}),
    )
    .await
}

#[cfg(unix)]
fn root_session() -> Session {
    mcp::session(sid(1), None, TerminalMode::AiCli, AiCli::ClaudeCode)
}

/// #2879: a CLI that only the startup script puts on `PATH` is found for a worktree that does not
/// exist yet, both for the dialog (`WorktreeCreate`) and for an agent's `create_worktree`.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cli_only_the_startup_script_adds_lets_a_new_worktree_start_its_session() {
    let _guard = PATH_LOCK.lock().await;
    let daemon_bin = tempfile::tempdir().unwrap();
    let _path = PathGuard::set(daemon_bin.path());
    let script_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(script_dir.path().join("bin")).unwrap();
    stand_in_claude(&script_dir.path().join("bin"));
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    let state = state_with(project.path(), store.path(), vec![root_session()], &[]);
    startup_script_adds(&state, script_dir.path(), "bin");
    let mut client = connect(&state).await;

    let definition = SessionDefinition::new(AiCli::ClaudeCode, None);
    client
        .send(Frame::Control(worktree_create(
            1,
            project.path(),
            "from-dialog",
            Some(definition),
        )))
        .await
        .unwrap();
    match answer(&mut client, 1).await {
        DaemonMsg::OperationOk {
            result: OperationResult::WorktreeCreated { session, .. },
            ..
        } => assert!(session.is_some(), "the reply names the session"),
        other => panic!("the dialog's create: {other:?}"),
    }

    let result = agent_creates_with_a_session(&state, store.path(), "from-agent").await;
    assert_eq!(result["isError"], serde_json::json!(false), "{result}");
    assert_eq!(count(&state, project.path()), 3, "both creates made one");
    kill_all(&state, project.path());
}

/// #2879: with no CLI anywhere the create is still refused, leaves nothing behind, and does not
/// blame a timeout for a script that ran.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_no_cli_anywhere_a_new_worktree_is_refused_for_the_real_reason() {
    let _guard = PATH_LOCK.lock().await;
    let daemon_bin = tempfile::tempdir().unwrap();
    let _path = PathGuard::set(daemon_bin.path());
    let script_dir = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    let state = state_with(project.path(), store.path(), vec![root_session()], &[]);
    startup_script_adds(&state, script_dir.path(), "empty");
    let mut client = connect(&state).await;
    let before = worktree_dirs(project.path());

    let definition = SessionDefinition::new(AiCli::ClaudeCode, None);
    client
        .send(Frame::Control(worktree_create(
            1,
            project.path(),
            "from-dialog",
            Some(definition),
        )))
        .await
        .unwrap();
    let dialog = match answer(&mut client, 1).await {
        DaemonMsg::OperationError {
            kind: ErrorKind::Refused,
            message,
            ..
        } => message,
        other => panic!("refused: {other:?}"),
    };
    let result = agent_creates_with_a_session(&state, store.path(), "from-agent").await;
    assert_eq!(result["isError"], serde_json::json!(true), "{result}");

    for said in [dialog, result.to_string()] {
        assert!(said.contains("was not found on the PATH"), "{said}");
        assert!(!said.contains("timed out"), "{said}");
    }
    assert_eq!(count(&state, project.path()), 1, "no session");
    assert_eq!(worktree_dirs(project.path()), before, "no worktree");
}

/// A session work order for `branch` of the project `acme/app` carrying a token `name`.
#[cfg(unix)]
fn session_order_with_token(
    task: &str,
    branch: &str,
    name: &str,
) -> micold_core::coordination::work_order::WorkOrder {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::coordination::work_order::{
        build_work_order, HandedToken, OrderRequest, TaskId,
    };
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};
    let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    build_work_order(
        &entry,
        &ProjectTokenChoice::None,
        OrderRequest {
            task_id: TaskId::new(task),
            branch: branch.to_owned(),
            mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
            issue: None,
            session: Some(SessionDefinition::new(AiCli::ClaudeCode, None)),
        },
    )
    .unwrap()
    .order
    .with_token(HandedToken::new(
        name,
        SecretToken::new(format!("ghp_{name}_secret")),
    ))
}

#[cfg(unix)]
fn repo_with_origin() -> (tempfile::TempDir, tempfile::TempDir) {
    let (project, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    init_repo(project.path());
    std::process::Command::new("git")
        .args(["remote", "add", "origin", "https://github.com/acme/app.git"])
        .current_dir(project.path())
        .output()
        .unwrap();
    (project, store)
}

#[cfg(unix)]
async fn send_order(
    client: &mut Client,
    req: u64,
    project: &Path,
    order: micold_core::coordination::work_order::WorkOrder,
) -> DaemonMsg {
    client
        .send(Frame::Control(ClientMsg::WorkOrder {
            req,
            project: project.to_path_buf(),
            order: Box::new(order),
        }))
        .await
        .unwrap();
    answer(client, req).await
}

/// F3 (review A): a session order whose CLI is missing is refused, and the token it carried is
/// not left served.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_order_that_is_refused_leaves_no_token_held() {
    use micold_core::coordination::work_order::TaskId;
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    let _path = PathGuard::set(bin.path());
    let (project, store) = repo_with_origin();
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let order = session_order_with_token("t-missing-cli", "fix-a", "one");
    assert!(matches!(
        send_order(&mut client, 1, project.path(), order).await,
        DaemonMsg::OperationError { .. }
    ));
    assert!(!state.task_tokens().holds(&TaskId::new("t-missing-cli")));
}

/// F4 (review A): a second order for a directory a live task is in is refused by name, and it
/// ends only its own holding, never the first task's.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_order_for_a_directory_a_live_task_is_in_cannot_end_that_task() {
    use micold_core::coordination::work_order::TaskId;
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let (project, store) = repo_with_origin();
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let first = session_order_with_token("t-first", "same", "one");
    assert!(matches!(
        send_order(&mut client, 1, project.path(), first).await,
        DaemonMsg::OperationOk { .. }
    ));
    let second = session_order_with_token("t-second", "same", "two");
    let DaemonMsg::OperationError { message, .. } =
        send_order(&mut client, 2, project.path(), second).await
    else {
        panic!("the second order is refused");
    };
    assert!(message.contains("task is already"), "{message}");
    let cwd = project.path().join(".claude/worktrees/same");
    let (first, second) = (TaskId::new("t-first"), TaskId::new("t-second"));
    assert!(
        state.task_tokens().holds(&first),
        "the live task keeps its holding"
    );
    assert!(
        !state.task_tokens().holds(&second),
        "the refused order holds nothing"
    );
    assert_eq!(
        state.task_at(&cwd),
        Some(first.clone()),
        "its environment is intact"
    );
    let env = state.task_tokens().env_of(&first).unwrap();
    micold_core::access::socket_peers::register(std::process::id(), &env.sock);
    assert_eq!(
        micold_daemon::access::task_tokens::ask(&env.sock)
            .unwrap()
            .expose(),
        "ghp_one_secret"
    );
    kill_all(&state, project.path());
}

// --- US7: the main session (FR-020 to FR-022, SC-008) ---------------------------------------------

/// The `main` marker of each of `project`'s sessions, in list order, with their ids.
fn mains(state: &DaemonState, project: &Path) -> Vec<(SessionId, bool)> {
    state
        .sessions_for(project)
        .into_iter()
        .map(|s| (s.id, s.main))
        .collect()
}

/// Wait until `ready` holds: `SessionSetMain` and the catalog update that answers it are
/// asynchronous.
async fn until(state: &DaemonState, project: &Path, ready: impl Fn(&[(SessionId, bool)]) -> bool) {
    tokio::time::timeout(BOUND, async {
        while !ready(&mains(state, project)) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the catalog reaches the expected state");
}

async fn send(client: &mut Client, msg: ClientMsg) {
    client.send(Frame::Control(msg)).await.unwrap();
}

/// Create a session in `wt` and return its id.
async fn create_in_wt(
    state: &DaemonState,
    client: &mut Client,
    project: &Path,
    req: u64,
    flag: bool,
) -> SessionId {
    let before: Vec<SessionId> = mains(state, project).into_iter().map(|(i, _)| i).collect();
    send(client, create_with(req, project, "wt", flag)).await;
    assert!(matches!(
        answer(client, req).await,
        DaemonMsg::OperationOk { .. }
    ));
    mains(state, project)
        .into_iter()
        .map(|(i, _)| i)
        .find(|i| !before.contains(i))
        .expect("a session was added")
}

async fn delete(client: &mut Client, req: u64, session: SessionId) {
    send(client, ClientMsg::SessionDelete { req, session }).await;
    assert!(matches!(
        answer(client, req).await,
        DaemonMsg::OperationOk { .. }
    ));
}

fn named(id: SessionId, name: &str, main: bool) -> Session {
    let mut s = shell(id, Some("wt"));
    s.label = SessionLabel::Named(name.into());
    s.main = main;
    s
}

#[tokio::test]
async fn main_session_the_session_created_on_a_free_worktree_is_main() {
    for flag in [false, true] {
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        init_repo(project.path());
        add_worktree(project.path(), "wt");
        let state = state_with(project.path(), store.path(), vec![], &[]);
        let mut client = connect(&state).await;
        let id = create_in_wt(&state, &mut client, project.path(), 1, flag).await;
        assert_eq!(
            mains(&state, project.path()),
            vec![(id, true)],
            "flag {flag}"
        );
        kill_all(&state, project.path());
    }
}

#[tokio::test]
async fn main_session_a_flagged_create_on_an_occupied_worktree_is_a_helper() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(project.path(), store.path(), vec![], &[]);
    let mut client = connect(&state).await;
    let first = create_in_wt(&state, &mut client, project.path(), 1, false).await;
    let second = create_in_wt(&state, &mut client, project.path(), 2, true).await;
    assert_eq!(
        mains(&state, project.path()),
        vec![(first, true), (second, false)]
    );
    kill_all(&state, project.path());
}

#[tokio::test]
async fn main_session_set_main_moves_the_role_in_one_write_and_noops_otherwise() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(
        project.path(),
        store.path(),
        vec![
            named(sid(1), "one", true),
            named(sid(2), "two", false),
            named(sid(3), "three", false),
        ],
        &[],
    );
    let mut client = connect(&state).await;
    send(&mut client, ClientMsg::SessionSetMain { id: sid(2) }).await;
    until(&state, project.path(), |m| {
        m == [(sid(1), false), (sid(2), true), (sid(3), false)]
    })
    .await;
    // Already main, unknown and archived ids change nothing.
    let settled = mains(&state, project.path());
    send(&mut client, ClientMsg::SessionSetMain { id: sid(2) }).await;
    send(&mut client, ClientMsg::SessionSetMain { id: sid(99) }).await;
    delete(&mut client, 5, sid(3)).await;
    send(&mut client, ClientMsg::SessionSetMain { id: sid(3) }).await;
    // A round trip after the fire-and-forget messages orders them before the check.
    send(
        &mut client,
        ClientMsg::SessionDelete {
            req: 6,
            session: sid(99),
        },
    )
    .await;
    assert!(matches!(
        answer(&mut client, 6).await,
        DaemonMsg::OperationError { .. }
    ));
    assert_eq!(mains(&state, project.path()).len(), 2);
    assert_eq!(
        mains(&state, project.path()),
        settled
            .into_iter()
            .filter(|(i, _)| *i != sid(3))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn main_session_set_main_survives_a_daemon_restart() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let file = store.path().join("projects.json");
    let mut map = BTreeMap::new();
    map.insert(
        project.path().to_path_buf(),
        vec![named(sid(1), "one", true), named(sid(2), "two", false)],
    );
    let workspace = Workspace {
        projects: vec![Project::new(
            project.path().to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project.path().to_path_buf()),
        sessions: map,
        ..Default::default()
    };
    JsonFileStore::at(file.clone()).save(&workspace).unwrap();
    let load = || {
        let catalog = Catalog::load(
            Box::new(JsonFileStore::at(file.clone())),
            Box::new(JsonFileSettingsStore::at(
                store.path().join("settings.json"),
            )),
        );
        Arc::new(DaemonState::new(catalog))
    };
    let state = load();
    let mut client = connect(&state).await;
    send(&mut client, ClientMsg::SessionSetMain { id: sid(2) }).await;
    until(&state, project.path(), |m| {
        m == [(sid(1), false), (sid(2), true)]
    })
    .await;
    drop(client);
    drop(state);
    let restarted = load();
    assert_eq!(
        mains(&restarted, project.path()),
        vec![(sid(1), false), (sid(2), true)]
    );
}

#[tokio::test]
async fn main_session_archiving_the_main_promotes_the_first_remaining() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(
        project.path(),
        store.path(),
        vec![
            named(sid(1), "one", false),
            named(sid(2), "two", true),
            named(sid(3), "three", false),
        ],
        &[],
    );
    let mut client = connect(&state).await;
    // A helper's delete changes nothing else.
    delete(&mut client, 1, sid(3)).await;
    assert_eq!(
        mains(&state, project.path()),
        vec![(sid(1), false), (sid(2), true)]
    );
    // The main's delete promotes the first remaining, in the same write.
    delete(&mut client, 2, sid(2)).await;
    assert_eq!(mains(&state, project.path()), vec![(sid(1), true)]);
    // The only session's delete frees the location; the next create is its main.
    delete(&mut client, 3, sid(1)).await;
    assert!(mains(&state, project.path()).is_empty());
    let id = create_in_wt(&state, &mut client, project.path(), 4, false).await;
    assert_eq!(mains(&state, project.path()), vec![(id, true)]);
    kill_all(&state, project.path());
}

#[tokio::test]
async fn main_session_a_catalog_without_the_marker_derives_its_main_and_rewrites_nothing() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let mut gone = named(sid(1), "archived", false);
    gone.archived = true;
    let state = state_with(
        project.path(),
        store.path(),
        vec![
            gone,
            named(sid(2), "first", false),
            named(sid(3), "second", false),
        ],
        &[],
    );
    // No record gained the marker on load.
    assert_eq!(
        mains(&state, project.path()),
        vec![(sid(2), false), (sid(3), false)]
    );
    // The refusal names the derived main, the first un-archived session.
    let mut client = connect(&state).await;
    send(&mut client, create_with(1, project.path(), "wt", false)).await;
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError { message, .. } => {
            assert!(message.contains("main session: \"first\""), "{message}");
        }
        other => panic!("expected a refusal: {other:?}"),
    }
}

#[tokio::test]
async fn main_session_the_refusal_names_the_marked_main_not_the_first() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(
        project.path(),
        store.path(),
        vec![named(sid(1), "helper", false), named(sid(2), "chief", true)],
        &[],
    );
    let mut client = connect(&state).await;
    send(&mut client, create_with(1, project.path(), "wt", false)).await;
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError { message, .. } => {
            assert!(message.contains("main session: \"chief\""), "{message}");
        }
        other => panic!("expected a refusal: {other:?}"),
    }
}

/// `answer` is a refusal of a second session that names `existing`, the session that holds the
/// location.
fn assert_refused(answer: DaemonMsg, existing: SessionId) {
    match answer {
        DaemonMsg::OperationError {
            kind,
            message,
            detail,
            ..
        } => {
            assert_eq!(kind, ErrorKind::Refused, "{message}");
            assert!(message.contains("already has a main session"), "{message}");
            assert_eq!(
                detail,
                Some(existing.0.to_string()),
                "names the existing session"
            );
        }
        other => panic!("a second session is refused: {other:?}"),
    }
}

/// Wait until `session` has (or has not) a hosting process.
async fn until_live(state: &DaemonState, session: SessionId, live: bool) {
    tokio::time::timeout(BOUND, async {
        while state.live_session(session).is_some() != live {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the process reaches the expected state");
}

/// US3 s1, s2 and FR-008a, FR-009 at the wire: stopping, starting and restarting a worktree's own
/// session keep its id and never add a second one; starting a running one is a no-op.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn start_stop_and_restart_keep_the_one_session() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let own = Session::restored(
        sid(1),
        SessionLocation::Worktree("wt".into()),
        SessionLabel::Named("Own".into()),
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    );
    let state = state_with(project.path(), store.path(), vec![own], &[]);
    let mut client = connect(&state).await;
    let one = |state: &DaemonState| {
        let ids: Vec<_> = state
            .sessions_for(project.path())
            .iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(ids, [sid(1)], "exactly the one session, same id");
    };

    let start = |allow| ClientMsg::SessionStart {
        session: sid(1),
        allow_additional_session: allow,
    };
    send(&mut client, start(false)).await;
    until_live(&state, sid(1), true).await;
    one(&state);

    // A running session: starting it again is a no-op that succeeds.
    send(&mut client, start(false)).await;
    send(&mut client, ClientMsg::SessionStop { session: sid(1) }).await;
    until_live(&state, sid(1), false).await;
    one(&state);

    // Stopped: start brings back the same session.
    send(&mut client, start(false)).await;
    until_live(&state, sid(1), true).await;
    one(&state);

    // Restart of a stopped session brings the same session back in a new process. A restart of a
    // running session is a start, so it is a no-op there (`start_session_gated`): the control is
    // for a stopped one.
    let before = state.live_session(sid(1)).expect("running before the stop");
    send(&mut client, ClientMsg::SessionStop { session: sid(1) }).await;
    until_live(&state, sid(1), false).await;
    send(
        &mut client,
        ClientMsg::SessionRestart {
            session: sid(1),
            allow_additional_session: false,
        },
    )
    .await;
    // The restart took effect: the session runs again, in a new process (a new PTY handle), not
    // the one it ran in before the stop.
    tokio::time::timeout(BOUND, async {
        while !state
            .live_session(sid(1))
            .is_some_and(|now| !Arc::ptr_eq(&now, &before))
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the restart brings the session back in a new process");
    one(&state);
    // Running again, the worktree still refuses a second session.
    send(&mut client, create(9, project.path(), "wt")).await;
    assert_refused(answer(&mut client, 9).await, sid(1));
    kill_all(&state, project.path());
}

// --- Feature 776 (M7): worktrees that hold several sessions stay intact -------------------------

fn ai_session(id: SessionId, wt: &str, name: &str) -> Session {
    Session::restored(
        id,
        SessionLocation::Worktree(wt.into()),
        SessionLabel::Named(name.into()),
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    )
}

/// A project with worktree `wt` holding `Live` (running) and `Sleeper` (stopped), as a catalog
/// written before the rule would.
fn legacy_pair(project: &Path, store: &Path) -> Arc<DaemonState> {
    init_repo(project);
    add_worktree(project, "wt");
    state_with(
        project,
        store,
        vec![
            ai_session(sid(1), "wt", "Live"),
            ai_session(sid(2), "wt", "Sleeper"),
        ],
        &[sid(1)],
    )
}

fn unarchived_in(state: &DaemonState, project: &Path, wt: &str) -> usize {
    state
        .sessions_for(project)
        .iter()
        .filter(|s| s.worktree_dir.as_deref() == Some(wt))
        .count()
}

/// US4 s1, s2 and SC-005: a catalog with two sessions in a worktree opens with both, unchanged,
/// and a new session is still refused.
#[tokio::test]
async fn legacy_pair_opens_untouched_and_refuses_a_third() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let state = legacy_pair(project.path(), store.path());
    let before = [
        record_of(&state, project.path(), sid(1)),
        record_of(&state, project.path(), sid(2)),
    ];
    assert_eq!(count(&state, project.path()), 2, "both sessions are listed");

    let mut client = connect(&state).await;
    send(&mut client, create(1, project.path(), "wt")).await;
    assert!(
        matches!(
            answer(&mut client, 1).await,
            DaemonMsg::OperationError {
                kind: ErrorKind::Refused,
                ..
            }
        ),
        "a third session is refused"
    );
    assert_eq!(count(&state, project.path()), 2);
    assert_eq!(record_of(&state, project.path(), sid(1)), before[0]);
    assert_eq!(record_of(&state, project.path(), sid(2)), before[1]);
}

/// FR-013: starting the stopped session while the other runs is refused naming the running one,
/// and nothing is spawned or rewritten; the explicit request lifts the refusal.
#[test]
fn start_refusal_names_the_live_session_and_the_flag_lifts_it() {
    use micold_core::sessions::occupancy::Additional;
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let state = legacy_pair(project.path(), store.path());
    let sleeper = record_of(&state, project.path(), sid(2));

    let text = state
        .start_refusal(sid(2), Additional::No)
        .expect("a start beside a running session is refused");
    assert!(text.contains("\"Live\""), "names the running one: {text}");
    assert!(text.contains(&sid(1).0.to_string()), "{text}");
    assert!(text.contains("allow_additional_session: true"), "{text}");
    assert_eq!(state.start_refusal(sid(2), Additional::Yes), None);
    assert_eq!(
        state.start_refusal(sid(1), Additional::No),
        None,
        "the running session itself is not blocked by the stopped one"
    );

    let err = state
        .start_session_gated(
            sid(2),
            micold_core::sessions::terminal::LaunchMode::Resume,
            Additional::No,
        )
        .expect_err("the gated start refuses");
    assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
    assert!(state.live_session(sid(2)).is_none(), "nothing was spawned");
    assert_eq!(record_of(&state, project.path(), sid(2)), sleeper);
}

/// FR-013 at the wire: `SessionStart` without the flag is dropped; with it, both run.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wire_start_beside_a_running_session_needs_the_flag() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let state = legacy_pair(project.path(), store.path());
    let mut client = connect(&state).await;
    let start = |allow| ClientMsg::SessionStart {
        session: sid(2),
        allow_additional_session: allow,
    };

    send(&mut client, start(false)).await;
    // The connection handles messages in order: once this create is answered, the start before
    // it has been handled (and refused).
    send(&mut client, create(1, project.path(), "wt")).await;
    assert_refused(answer(&mut client, 1).await, sid(1));
    assert!(state.live_session(sid(2)).is_none(), "refused: not started");

    send(&mut client, start(true)).await;
    until_live(&state, sid(2), true).await;
    assert_eq!(unarchived_in(&state, project.path(), "wt"), 2);
    kill_all(&state, project.path());
}

/// US4 s3 and SC-001: deleting an extra leaves the other; and over create, start, stop, restart,
/// resume and delete from two connections, a worktree never gains a second session unasked.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_sequence_without_the_flag_ever_shows_two_sessions() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "wt");
    let state = state_with(project.path(), store.path(), Vec::new(), &[]);
    let mut a = connect(&state).await;
    let mut b = connect(&state).await;
    let at_most_one = || assert!(unarchived_in(&state, project.path(), "wt") <= 1);

    send(&mut a, create(1, project.path(), "wt")).await;
    assert!(matches!(
        answer(&mut a, 1).await,
        DaemonMsg::OperationOk { .. }
    ));
    at_most_one();
    let own = state.sessions_for(project.path())[0].id;
    send(&mut b, create(2, project.path(), "wt")).await;
    assert_refused(answer(&mut b, 2).await, own);
    at_most_one();
    send(&mut b, ClientMsg::SessionStop { session: own }).await;
    until_live(&state, own, false).await;
    for msg in [
        ClientMsg::SessionStart {
            session: own,
            allow_additional_session: false,
        },
        ClientMsg::SessionRestart {
            session: own,
            allow_additional_session: false,
        },
    ] {
        send(&mut a, msg).await;
        until_live(&state, own, true).await;
        at_most_one();
    }
    send(&mut b, create(3, project.path(), "wt")).await;
    assert_refused(answer(&mut b, 3).await, own);
    at_most_one();
    delete(&mut a, 4, own).await;
    at_most_one();
    send(&mut b, create(5, project.path(), "wt")).await;
    assert!(
        matches!(answer(&mut b, 5).await, DaemonMsg::OperationOk { .. }),
        "deleting the session frees the path"
    );
    at_most_one();
    kill_all(&state, project.path());
}

/// US4: deleting one of two legacy sessions leaves the other, and the worktree accepts no new one.
#[tokio::test]
async fn deleting_an_extra_keeps_the_other_session() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let state = legacy_pair(project.path(), store.path());
    let mut client = connect(&state).await;
    delete(&mut client, 1, sid(2)).await;
    assert_eq!(unarchived_in(&state, project.path(), "wt"), 1);
    let kept = state.sessions_for(project.path());
    // `sessions_for` lists only un-archived sessions, so the list is exactly the survivors.
    assert_eq!(kept.iter().map(|s| s.id).collect::<Vec<_>>(), [sid(1)]);
}

// --- #2460 M1: a coordinator's state area holds one session (FR-018) ----------------------------

fn coordinator_start(req: u64, require_existing_area: bool) -> ClientMsg {
    ClientMsg::CoordinatorSessionStart {
        req,
        coordinator: "c-1".into(),
        name: "Planner".into(),
        provider: AiCli::ClaudeCode,
        first_prompt: "You are Planner.".into(),
        require_existing_area,
        model: Default::default(),
        effort: Default::default(),
    }
}

/// A daemon with a data directory and no project of the area's yet.
fn area_daemon(project: &Path, store: &Path, data: &Path) -> Arc<DaemonState> {
    init_repo(project);
    let state = state_with(project, store, vec![], &[]);
    state.set_pasted_data_dir(data.to_path_buf());
    state
}

fn area_repo(data: &Path) -> std::path::PathBuf {
    micold_core::workspaces::project::canonicalize_best_effort(&data.join("coordinator-areas/c-1"))
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_coordinator_area_holds_one_coordinator_session_bound_to_it() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let (project, store, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let state = area_daemon(project.path(), store.path(), data.path());
    let mut client = connect_link(&state).await;

    send(&mut client, coordinator_start(1, false)).await;
    let session = match answer(&mut client, 1).await {
        DaemonMsg::OperationOk {
            result:
                OperationResult::CoordinatorSessionStarted {
                    session,
                    area_created,
                },
            ..
        } => {
            assert!(area_created);
            session
        }
        other => panic!("started: {other:?}"),
    };
    let repo = area_repo(data.path());
    let sessions = state.sessions_for(&repo);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, session);
    assert_eq!(sessions[0].worktree_dir.as_deref(), Some("state"));
    let standing = state.session_standings(&repo)[&session];
    assert_eq!(
        standing.role(),
        micold_core::workspaces::depth::Role::Coordinator
    );
    assert_eq!(standing.depth(), micold_core::workspaces::depth::Depth(0));
    let tag = state.area_of(&repo).expect("the project is tagged");
    assert_eq!(
        (tag.coordinator.as_str(), tag.name.as_str()),
        ("c-1", "Planner")
    );
    let snapshot = state.catalog_snapshot();
    assert_eq!(
        snapshot.projects.len(),
        2,
        "the user's project and the area's"
    );
    assert_eq!(
        micold_daemon::fleet::orchestrator_link::announced_identities(snapshot).len(),
        1,
        "the area's project is not announced"
    );

    // A second start while the session runs is refused and names it (FR-018).
    send(&mut client, coordinator_start(2, true)).await;
    match answer(&mut client, 2).await {
        DaemonMsg::OperationError { kind, detail, .. } => {
            assert_eq!(kind, ErrorKind::Busy);
            assert_eq!(detail.as_deref(), Some(session.0.to_string().as_str()));
        }
        other => panic!("a second session is refused: {other:?}"),
    }
    assert_eq!(state.sessions_for(&repo).len(), 1, "nothing was added");

    // Once it no longer runs, a restart replaces it (FR-009: a new session only if none runs),
    // so the area still holds one session, the new one.
    state.stop_session(session);
    send(&mut client, coordinator_start(3, true)).await;
    let replaced = match answer(&mut client, 3).await {
        DaemonMsg::OperationOk {
            result:
                OperationResult::CoordinatorSessionStarted {
                    session,
                    area_created,
                },
            ..
        } => {
            assert!(!area_created);
            session
        }
        other => panic!("a restart replaces the ended session: {other:?}"),
    };
    assert_ne!(replaced, session);
    let sessions = state.sessions_for(&repo);
    assert_eq!(sessions.len(), 1, "the ended session was archived");
    assert_eq!(sessions[0].id, replaced);
    kill_all(&state, &repo);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_start_that_requires_the_area_creates_nothing_when_it_is_missing() {
    let (project, store, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let state = area_daemon(project.path(), store.path(), data.path());
    let mut client = connect_link(&state).await;
    send(&mut client, coordinator_start(1, true)).await;
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError { kind, message, .. } => {
            assert_eq!(kind, ErrorKind::NotFound);
            assert_eq!(message, "area_missing");
        }
        other => panic!("refused: {other:?}"),
    }
    assert!(!data.path().join("coordinator-areas").exists());
    assert_eq!(
        state.catalog_snapshot().projects.len(),
        1,
        "no project added"
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_area_project_is_not_the_users_to_add_remove_or_rename_and_goes_with_its_removal() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let (project, store, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let state = area_daemon(project.path(), store.path(), data.path());
    let mut client = connect_link(&state).await;
    send(&mut client, coordinator_start(1, false)).await;
    assert!(matches!(
        answer(&mut client, 1).await,
        DaemonMsg::OperationOk { .. }
    ));
    let repo = area_repo(data.path());

    let user_ops = [
        ClientMsg::ProjectAdd {
            req: 2,
            path: repo.join(".claude/worktrees/state"),
        },
        ClientMsg::ProjectRemove {
            req: 3,
            path: repo.clone(),
        },
        ClientMsg::ProjectRename {
            req: 4,
            path: repo.clone(),
            display_name: "Mine".into(),
        },
        // Its worktree is the area: git's worktree operations are not the user's either.
        ClientMsg::WorktreeDelete {
            req: 5,
            project: repo.clone(),
            dir_name: "state".into(),
            stop_sessions: true,
            delete_branch: true,
        },
        ClientMsg::WorktreeRename {
            req: 6,
            project: repo.clone(),
            dir_name: "state".into(),
            display_name: "Mine".into(),
        },
        ClientMsg::WorktreeCreate {
            req: 7,
            project: repo.clone(),
            branch: "other".into(),
            dir_name: "other".into(),
            mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
            session: None,
        },
        ClientMsg::WorktreeInclude {
            req: 8,
            project: repo.clone(),
            path: repo.join(".claude/worktrees/state"),
        },
        ClientMsg::WorktreeExclude {
            req: 9,
            project: repo.clone(),
            path: repo.join(".claude/worktrees/state"),
        },
    ];
    for (req, op) in (2..).zip(user_ops) {
        send(&mut client, op).await;
        assert!(
            matches!(
                answer(&mut client, req).await,
                DaemonMsg::OperationError {
                    kind: ErrorKind::Refused,
                    ..
                }
            ),
            "request {req} is refused"
        );
    }
    let names: Vec<String> = state
        .catalog_snapshot()
        .projects
        .into_iter()
        .filter(|p| p.area.is_some())
        .map(|p| p.display_name)
        .collect();
    assert_eq!(names, vec!["Planner".to_string()], "unchanged");
    assert!(
        repo.join(".claude/worktrees/state/.git").exists(),
        "the area's worktree is still there"
    );

    send(
        &mut client,
        ClientMsg::CoordinatorLedgerWrite {
            req: 15,
            coordinator: "c-1".into(),
            content: "- u1 running\n".into(),
        },
    )
    .await;
    assert!(matches!(
        answer(&mut client, 15).await,
        DaemonMsg::OperationOk { .. }
    ));
    assert_eq!(
        std::fs::read_to_string(repo.join(".claude/worktrees/state/ledger.md")).unwrap(),
        "- u1 running\n"
    );

    for req in [16, 17] {
        send(
            &mut client,
            ClientMsg::CoordinatorAreaRemove {
                req,
                coordinator: "c-1".into(),
            },
        )
        .await;
        assert!(
            matches!(
                answer(&mut client, req).await,
                DaemonMsg::OperationOk { .. }
            ),
            "removal {req} succeeds, the second on an absent area"
        );
    }
    assert!(!repo.exists(), "the directory is gone");
    assert!(state.area_of(&repo).is_none(), "the project is gone");
    assert!(state.sessions_for(&repo).is_empty(), "its session is gone");
}

/// #2460 M1: the state-area requests are the orchestrator's. A connection that is not the
/// orchestrator link (a local socket, the loopback listener) is refused each and nothing is made.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_state_area_requests_are_refused_off_the_orchestrator_link() {
    let (project, store, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let state = area_daemon(project.path(), store.path(), data.path());
    let mut client = connect(&state).await;
    let requests = [
        coordinator_start(1, false),
        ClientMsg::CoordinatorLedgerWrite {
            req: 2,
            coordinator: "c-1".into(),
            content: "- u1\n".into(),
        },
        ClientMsg::CoordinatorAreaRemove {
            req: 3,
            coordinator: "c-1".into(),
        },
    ];
    for (req, msg) in (1..).zip(requests) {
        send(&mut client, msg).await;
        match answer(&mut client, req).await {
            DaemonMsg::OperationError { kind, .. } => assert_eq!(kind, ErrorKind::Refused),
            other => panic!("request {req} is refused: {other:?}"),
        }
    }
    assert!(
        !data.path().join("coordinator-areas").exists(),
        "no area made"
    );
}

/// #2460 M4 (contracts/link-protocol.md *Milestone 4*): an area backup goes from a daemon to its
/// orchestrator only. A daemon sent one, on its link or on any other connection, refuses it and
/// keeps nothing.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_area_backup_sent_to_a_daemon_is_refused() {
    let (project, store, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let state = area_daemon(project.path(), store.path(), data.path());
    for mut client in [connect(&state).await, connect_link(&state).await] {
        send(
            &mut client,
            ClientMsg::CoordinatorAreaBundle {
                coordinator: "c-1".into(),
                head: "0".repeat(40),
                size: 3,
                offset: 0,
                bundle: Some(vec![1, 2, 3]),
            },
        )
        .await;
        match answer(&mut client, 0).await {
            DaemonMsg::OperationError { kind, .. } => assert_eq!(kind, ErrorKind::Refused),
            other => panic!("the backup is refused: {other:?}"),
        }
    }
    assert!(
        !data.path().join("coordinator-areas").exists(),
        "no area made"
    );
}

// --- #2460 M5: an area restored from the orchestrator's backup (FR-024, US6.2) ------------------

/// The bytes and `state` head of a backup of an area `c-1` with `notes/old.md` committed, made under
/// `data`.
fn area_backup(data: &Path) -> (Vec<u8>, String) {
    use micold_daemon::coordination::state_area::{StateArea, BUNDLE_CAP};
    let area = StateArea::at(data, "c-1").unwrap();
    area.ensure("Planner").unwrap();
    std::fs::write(area.worktree().join("notes/old.md"), "kept").unwrap();
    assert!(area.commit_changes().unwrap());
    let bundle = area.bundle(BUNDLE_CAP).unwrap();
    (bundle.bytes.unwrap(), bundle.head)
}

/// `bytes` as restore parts of at most `part` bytes, `req` counting up from `first`.
fn restore_parts(first: u64, head: &str, bytes: &[u8], part: usize) -> Vec<ClientMsg> {
    bytes
        .chunks(part)
        .enumerate()
        .map(|(i, chunk)| ClientMsg::CoordinatorAreaRestore {
            req: first + i as u64,
            coordinator: "c-1".into(),
            name: "Planner".into(),
            head: head.into(),
            size: bytes.len() as u64,
            offset: (i * part) as u64,
            bundle: chunk.to_vec(),
        })
        .collect()
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_area_restored_in_parts_holds_the_next_coordinator_session() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    stand_in_claude(bin.path());
    let _path = PathGuard::set(bin.path());
    let (project, store, data, old) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let (bytes, head) = area_backup(old.path());
    let state = area_daemon(project.path(), store.path(), data.path());
    let mut client = connect_link(&state).await;

    let parts = restore_parts(1, &head, &bytes, bytes.len() / 3 + 1);
    assert_eq!(parts.len(), 3);
    for part in parts {
        let ClientMsg::CoordinatorAreaRestore { req, .. } = part else {
            unreachable!()
        };
        send(&mut client, part).await;
        match (req, answer(&mut client, req).await) {
            (1 | 2, DaemonMsg::OperationOk { .. }) => {}
            (
                3,
                DaemonMsg::OperationOk {
                    result:
                        OperationResult::CoordinatorAreaRestored {
                            restored,
                            head: made,
                        },
                    ..
                },
            ) => assert_eq!((restored, made.as_str()), (true, head.as_str())),
            (req, other) => panic!("part {req}: {other:?}"),
        }
    }
    let repo = area_repo(data.path());
    assert_eq!(
        std::fs::read_to_string(repo.join(".claude/worktrees/state/notes/old.md")).unwrap(),
        "kept"
    );
    let tag = state
        .area_of(&repo)
        .expect("the restored area's project is tagged");
    assert_eq!(tag.name, "Planner");

    // The session start that follows is bound to the restored area and creates none (FR-018).
    send(&mut client, coordinator_start(4, false)).await;
    let session = match answer(&mut client, 4).await {
        DaemonMsg::OperationOk {
            result:
                OperationResult::CoordinatorSessionStarted {
                    session,
                    area_created,
                },
            ..
        } => {
            assert!(!area_created, "the restored area is used");
            session
        }
        other => panic!("started: {other:?}"),
    };
    let sessions = state.sessions_for(&repo);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, session);
    assert_eq!(sessions[0].worktree_dir.as_deref(), Some("state"));

    // A restore of an area that is there answers at its first part and changes nothing.
    let again = restore_parts(5, &head, &bytes, bytes.len() / 3 + 1);
    send(&mut client, again.into_iter().next().unwrap()).await;
    match answer(&mut client, 5).await {
        DaemonMsg::OperationOk {
            result:
                OperationResult::CoordinatorAreaRestored {
                    restored,
                    head: there,
                },
            ..
        } => assert_eq!((restored, there.as_str()), (false, head.as_str())),
        other => panic!("left as it is: {other:?}"),
    }
    kill_all(&state, &repo);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restore_that_cannot_be_joined_or_verified_is_bundle_invalid_and_makes_nothing() {
    let (project, store, data, old) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let (bytes, head) = area_backup(old.path());
    let state = area_daemon(project.path(), store.path(), data.path());
    let mut client = connect_link(&state).await;
    let invalid = |answer: DaemonMsg| match answer {
        DaemonMsg::OperationError { kind, message, .. } => {
            assert_eq!(
                (kind, message.as_str()),
                (ErrorKind::InvalidInput, "bundle_invalid")
            );
        }
        other => panic!("bundle_invalid: {other:?}"),
    };

    // A part out of place: the second part is skipped.
    let mut parts = restore_parts(1, &head, &bytes, bytes.len() / 2 + 1).into_iter();
    send(&mut client, parts.next().unwrap()).await;
    assert!(matches!(
        answer(&mut client, 1).await,
        DaemonMsg::OperationOk { .. }
    ));
    let mut misplaced = restore_parts(2, &head, &bytes, bytes.len() / 3 + 1);
    send(&mut client, misplaced.remove(2)).await;
    invalid(answer(&mut client, 4).await);

    // A whole bundle whose bytes are not a bundle.
    let mut broken = bytes.clone();
    broken[..8].copy_from_slice(b"notabndl");
    send(
        &mut client,
        restore_parts(10, &head, &broken, broken.len()).remove(0),
    )
    .await;
    invalid(answer(&mut client, 10).await);

    assert!(
        !data.path().join("coordinator-areas/c-1").exists(),
        "no area made"
    );
}

/// #2460 M5: the restore is the orchestrator's, like the other area requests.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restore_off_the_orchestrator_link_is_refused() {
    let (project, store, data, old) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let (bytes, head) = area_backup(old.path());
    let state = area_daemon(project.path(), store.path(), data.path());
    let mut client = connect(&state).await;
    send(
        &mut client,
        restore_parts(1, &head, &bytes, bytes.len()).remove(0),
    )
    .await;
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError { kind, .. } => assert_eq!(kind, ErrorKind::Refused),
        other => panic!("refused: {other:?}"),
    }
    assert!(!data.path().join("coordinator-areas").exists());
}

// --- #2778 M2: the workspace root of a several-repository task ----------------------------------

fn workspace_provision(req: u64, worktrees: Vec<(String, String)>, harness: &str) -> ClientMsg {
    ClientMsg::WorkspaceProvision {
        req,
        unit: "p-feat".into(),
        name: "p / feat".into(),
        provider: AiCli::ClaudeCode,
        first_prompt: "go".into(),
        worktrees,
        harness: harness.into(),
        access: None,
        model: Default::default(),
        effort: Default::default(),
    }
}

/// #2915: only the orchestrator's link may ask what is unsaved, and it is always answered.
#[tokio::test]
async fn the_unsaved_work_is_told_to_the_orchestrator_only() {
    use micold_core::workspaces::unsaved::{UnsavedWork, Why};
    let (project, store, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let state = area_daemon(project.path(), store.path(), data.path());
    let ask = |req, root: &Path| ClientMsg::CheckUnsavedWork {
        req,
        repositories: vec![("api".into(), root.to_string_lossy().into_owned())],
        saved: Vec::new(),
    };
    let mut local = connect(&state).await;
    send(&mut local, ask(1, project.path())).await;
    let refused = answer(&mut local, 1).await;
    assert!(
        matches!(
            refused,
            DaemonMsg::OperationError {
                kind: ErrorKind::Refused,
                ..
            }
        ),
        "{refused:?}"
    );
    let mut link = connect_link(&state).await;
    send(&mut link, ask(2, project.path())).await;
    match answer(&mut link, 2).await {
        DaemonMsg::OperationOk {
            result: OperationResult::UnsavedWork(work),
            ..
        } => assert_ne!(work.why, Some(Why::GitFailed), "{work:?}"),
        other => panic!("answered: {other:?}"),
    }
    send(&mut link, ask(3, data.path())).await;
    match answer(&mut link, 3).await {
        DaemonMsg::OperationOk { result, .. } => assert_eq!(
            result,
            OperationResult::UnsavedWork(UnsavedWork::unknown(Why::GitFailed))
        ),
        other => panic!("answered: {other:?}"),
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_workspace_provision_lays_out_the_root_and_starts_a_worker_there() {
    let _guard = PATH_LOCK.lock().await;
    let bin = tempfile::tempdir().unwrap();
    // Records what it was launched with, then reads its input like the plain stand-in.
    let record = bin.path().join("launch.txt");
    let script = bin.path().join("claude");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n{{ echo \"CLAUDE_MD=$CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD\"; \
             for a in \"$@\"; do echo \"ARG=$a\"; done; }} > '{}'\nexec cat > /dev/null\n",
            record.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let _path = PathGuard::set(bin.path());
    let (project, store, data, api, web) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let state = area_daemon(project.path(), store.path(), data.path());
    std::fs::create_dir_all(api.path().join(".claude")).unwrap();
    std::fs::write(api.path().join("CLAUDE.md"), "harness").unwrap();
    std::fs::write(api.path().join(".claude/settings.json"), "{}").unwrap();
    std::fs::create_dir_all(web.path().join(".claude")).unwrap();
    std::fs::write(
        web.path().join(".claude/settings.json"),
        r#"{"permissions":{"deny":["Read(./secrets/**)"]},"hooks":{"Stop":[]}}"#,
    )
    .unwrap();
    let worktrees = vec![
        ("api".to_owned(), api.path().to_string_lossy().into_owned()),
        ("web".to_owned(), web.path().to_string_lossy().into_owned()),
    ];

    // Only the orchestrator's link may ask.
    let mut local = connect(&state).await;
    send(&mut local, workspace_provision(1, worktrees.clone(), "api")).await;
    assert!(matches!(
        answer(&mut local, 1).await,
        DaemonMsg::OperationError {
            kind: ErrorKind::Refused,
            ..
        }
    ));

    let mut link = connect_link(&state).await;
    send(
        &mut link,
        workspace_provision(2, worktrees.clone(), "missing"),
    )
    .await;
    match answer(&mut link, 2).await {
        DaemonMsg::OperationError { kind, message, .. } => {
            assert_eq!(kind, ErrorKind::Refused);
            assert_eq!(message, "harness_missing");
        }
        other => panic!("refused: {other:?}"),
    }
    assert!(!data.path().join("workspaces").exists(), "nothing was made");

    send(&mut link, workspace_provision(3, worktrees, "api")).await;
    let (session, plan) = match answer(&mut link, 3).await {
        DaemonMsg::OperationOk {
            result: OperationResult::WorkspaceProvisioned { session, plan },
            ..
        } => (session, plan),
        other => panic!("provisioned: {other:?}"),
    };
    assert_eq!(plan.harness.as_deref(), Some("api"));
    assert!(
        plan.deny.contains(&"Read(./web/secrets/**)".to_owned()),
        "{:?}",
        plan.deny
    );
    assert!(
        plan.warnings.iter().any(|w| matches!(
            w,
            micold_core::workspaces::multi_repository::Warning::Ignored { item, .. } if item == "hooks"
        )),
        "{:?}",
        plan.warnings
    );
    let root = data.path().join("workspaces/p-feat");
    assert!(root
        .join("api")
        .symlink_metadata()
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(root
        .join("web")
        .symlink_metadata()
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        std::fs::read_to_string(root.join("CLAUDE.md")).unwrap(),
        "harness"
    );
    assert!(root.join(".claude/settings.json").exists());

    let root = micold_core::workspaces::project::canonicalize_best_effort(&root);
    let sessions = state.sessions_for(&root);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, session);
    let standing = state.session_standings(&root)[&session];
    assert_eq!(
        standing.role(),
        micold_core::workspaces::depth::Role::Worker
    );
    assert_eq!(
        micold_daemon::fleet::orchestrator_link::announced_identities(state.catalog_snapshot())
            .len(),
        1,
        "the root's project is not announced"
    );

    // FR-091: the CLI is given each worktree as an extra directory and told to load its CLAUDE.md.
    let deadline = Instant::now() + Duration::from_secs(10);
    let launched = loop {
        if let Ok(text) = std::fs::read_to_string(&record) {
            if text.contains("ARG=--add-dir") || Instant::now() > deadline {
                break text;
            }
        } else if Instant::now() > deadline {
            break String::new();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(launched.contains("CLAUDE_MD=1"), "{launched}");
    for dir in [api.path(), web.path()] {
        assert!(
            launched.contains(&format!("ARG=--add-dir\nARG={}\n", dir.display())),
            "{launched}"
        );
    }

    // A second provision of the same unit while its session runs is refused and names it.
    send(
        &mut link,
        workspace_provision(4, vec![("api".into(), "/x".into())], "api"),
    )
    .await;
    match answer(&mut link, 4).await {
        DaemonMsg::OperationError { kind, detail, .. } => {
            assert_eq!(kind, ErrorKind::Busy);
            assert_eq!(detail.as_deref(), Some(session.0.to_string().as_str()));
        }
        other => panic!("busy: {other:?}"),
    }
    kill_all(&state, &root);
}
