//! Shared support for the tool-server tests (feature 034): a `DaemonState` over a real git
//! repository with named worktrees and sessions, a bound tool server, and a raw-TCP `POST /mcp`.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::FakeProjectStore;
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::mcp::server::{self, ToolServer};
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use uuid::Uuid;

/// A session started in `dir` of `project` beside the one it already has (`""` is the project
/// root), the way a catalog written before feature 776 holds two: the daemon's own creation path
/// with the explicit request, which no agent tool can make any more (spec 2415, FR-001, FR-008).
pub async fn add_session_beside(
    state: &Arc<DaemonState>,
    project: &Path,
    dir: &str,
    cli: AiCli,
) -> SessionId {
    let cwd = if dir.is_empty() {
        project.to_path_buf()
    } else {
        project.join(".claude/worktrees").join(dir)
    };
    let (session, _) = micold_daemon::workspaces::ops::create_session_with_prompt(
        state,
        micold_daemon::workspaces::ops::NewSession {
            project,
            worktree_dir: dir,
            cwd: &cwd,
            cli,
            // A terminal session: the tests read its screen.
            structured: Some(false),
            additional: micold_core::sessions::occupancy::Additional::Yes,
            parameters: None,
            standing: micold_core::workspaces::depth::Standing::worker(
                micold_core::workspaces::depth::Depth(1),
            ),
        },
        None,
    )
    .await
    .expect("the daemon's own creation accepts the explicit request");
    session
}

/// Start `session` the way the sidebar does, beside another live session of its worktree (a
/// catalog written before feature 776 holds such pairs): the daemon's own start with the explicit
/// request, which no agent tool can make (spec 2415, FR-001, FR-008).
pub async fn start_beside(state: &Arc<DaemonState>, session: SessionId) {
    // As the sidebar's start and the tool announce it: every window sees `Starting` first.
    state.begin_start(session);
    state.broadcast_catalog();
    let started = micold_daemon::workspaces::ops::start_session(
        state,
        session,
        micold_core::sessions::terminal::LaunchMode::Resume,
        micold_core::sessions::occupancy::Additional::Yes,
    )
    .await
    .expect("the daemon's own start accepts the explicit request");
    assert!(started, "the session started");
}

/// Run `git -C repo args…`, asserting success.
pub fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A git repository with one empty commit.
pub fn init_repo(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", "t@t.test"]);
    git(dir, &["config", "user.name", "T"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", "root"]);
}

/// Add a worktree `.claude/worktrees/<name>` on a new branch `<name>`.
pub fn add_worktree(repo: &Path, name: &str) -> PathBuf {
    let path = repo.join(".claude/worktrees").join(name);
    git(
        repo,
        &["worktree", "add", "-q", "-b", name, path.to_str().unwrap()],
    );
    path
}

/// A session id that is easy to read in a failure message.
pub fn sid(n: u128) -> SessionId {
    SessionId::from_uuid(Uuid::from_u128(n))
}

/// An idle session record.
pub fn session(id: SessionId, worktree: Option<&str>, mode: TerminalMode, cli: AiCli) -> Session {
    let location = match worktree {
        Some(dir) => SessionLocation::Worktree(dir.to_string()),
        None => SessionLocation::Default,
    };
    Session::restored(id, location, SessionLabel::Pending, mode, cli)
}

/// A daemon state holding `projects`, each with its sessions, over an in-memory project store and
/// a settings file in `store_dir`.
pub fn state_over(
    projects: Vec<(PathBuf, bool, Vec<Session>)>,
    store_dir: &Path,
) -> Arc<DaemonState> {
    let store = FakeProjectStore::loaded(workspace_over(projects));
    state_over_store(Box::new(store), store_dir)
}

/// The catalog [`state_over`] serves.
pub fn workspace_over(projects: Vec<(PathBuf, bool, Vec<Session>)>) -> Workspace {
    let mut sessions = BTreeMap::new();
    let mut list = Vec::new();
    for (path, is_git, project_sessions) in projects {
        list.push(Project::new(path.clone(), is_git, Availability::Available));
        sessions.insert(path, project_sessions);
    }
    Workspace {
        active: list.first().map(|p| p.path.clone()),
        projects: list,
        sessions,
        ..Default::default()
    }
}

/// A daemon state over `store`, with a settings file in `store_dir`.
pub fn state_over_store(
    store: Box<dyn micold_core::workspaces::store::ProjectStore + Send + Sync>,
    store_dir: &Path,
) -> Arc<DaemonState> {
    let catalog = Catalog::load(
        store,
        Box::new(JsonFileSettingsStore::at(store_dir.join("settings.json"))),
    );
    Arc::new(DaemonState::new(catalog))
}

/// Bind a tool server writing its binding files under `binding_dir`, record it on `state`, and
/// serve it; returns its address.
///
/// A state with no configuration gets the start gate pinned open ([`open_gate_config`]): the
/// gate defaults to `warn` until M5 of #2286 makes it `block` (spec 2449, owner decision D7), and
/// no test but `mcp_start_gate` may meet a cap, memory or load refusal on a busy runner; the pin
/// keeps them open when the default flips.
pub async fn serve_tool_server(state: &Arc<DaemonState>, binding_dir: PathBuf) -> SocketAddr {
    if state.config_current().is_none() {
        state.set_config(open_gate_config(""));
    }
    serve_tool_server_as_is(state, binding_dir).await
}

/// [`serve_tool_server`] that leaves the configuration alone, for a test that sets its own later
/// (a configuration is set once).
pub async fn serve_tool_server_as_is(state: &Arc<DaemonState>, binding_dir: PathBuf) -> SocketAddr {
    let (tool_server, listener) = ToolServer::bind(binding_dir).await.expect("bind");
    let addr = tool_server.addr();
    state.set_tool_server(tool_server);
    tokio::spawn(server::serve(listener, Arc::clone(state)));
    addr
}

/// A host configuration whose start gate only warns (never refuses), followed by `session_tables`
/// (which may add `[session]` keys, or set its own `[session.start_gate]`).
pub fn open_gate_config(
    session_tables: &str,
) -> Arc<micold_daemon::platform::config_watch::ConfigRuntime> {
    let gate = if session_tables.contains("[session.start_gate]") {
        ""
    } else {
        "[session.start_gate]\nmode = \"warn\"\n"
    };
    host_config(&format!("{session_tables}\n{gate}"))
}

/// A host configuration whose only tables are `session_tables`, with every default untouched.
pub fn host_config(
    session_tables: &str,
) -> Arc<micold_daemon::platform::config_watch::ConfigRuntime> {
    let text =
        format!("schema = 1\n[daemon]\nname = \"d\"\nkind = \"kubernetes\"\n\n{session_tables}");
    let config =
        micold_core::platform::daemon_config::parse(&text, "test.toml").expect("a valid config");
    Arc::new(micold_daemon::platform::config_watch::ConfigRuntime::new(
        micold_daemon::platform::config_load::LoadedFile {
            path: PathBuf::from("test.toml"),
            config,
            hash: "x".to_string(),
            warnings: Vec::new(),
        },
    ))
}

/// The credential the tool server holds for `session` (issuing one if needed).
pub fn credential(state: &DaemonState, session: SessionId) -> String {
    state
        .tool_server()
        .expect("tool server bound")
        .credential_for(session)
}

/// [`credential`] for a session that sees every worktree and session of its project, as one in
/// `default` does (spec 1857, FR-015): the caller's worktree becomes a child of `default` and the
/// parent of all the others. For tests of a tool's behaviour that are not about what a caller may
/// see.
pub fn full_view_credential(state: &DaemonState, session: SessionId) -> String {
    use micold_core::workspaces::worktree_parent::ParentChoice;
    let project = state
        .catalog_snapshot()
        .projects
        .into_iter()
        .find(|p| p.sessions.iter().any(|s| s.id == session))
        .expect("the session is in a project");
    if let Some(own) = project
        .sessions
        .iter()
        .find(|s| s.id == session)
        .and_then(|s| s.worktree_dir.clone())
    {
        state.refresh_worktrees(&project.path);
        let mut dirs: Vec<String> = state
            .catalog_snapshot()
            .projects
            .into_iter()
            .filter(|p| p.path == project.path)
            .flat_map(|p| p.worktrees)
            .map(|wt| wt.dir_name)
            .collect();
        // The caller first: recording a worktree gives it a fresh id, which unlinks its children.
        dirs.sort_by_key(|dir| *dir != own);
        for dir in dirs {
            let parent = if dir == own {
                ParentChoice::Default
            } else {
                ParentChoice::Worktree(own.clone())
            };
            let placed = state.place_worktree(&project.path, Some(parent)).unwrap();
            state.record_worktree_parent(&project.path, &dir, placed.as_ref());
        }
    }
    credential(state, session)
}

/// A window connected to `state`: it receives every broadcast from now on.
pub fn fake_window(
    state: &DaemonState,
) -> tokio::sync::mpsc::UnboundedReceiver<
    micold_core::platform::protocol::codec::Frame<
        micold_core::platform::protocol::messages::DaemonMsg,
    >,
> {
    let (_id, rx) = state.register();
    rx
}

/// Wait up to `within` for a `CatalogChanged` the window received whose snapshot satisfies `pred`.
pub async fn window_sees(
    window: &mut tokio::sync::mpsc::UnboundedReceiver<
        micold_core::platform::protocol::codec::Frame<
            micold_core::platform::protocol::messages::DaemonMsg,
        >,
    >,
    within: std::time::Duration,
    pred: impl Fn(&micold_core::platform::protocol::messages::CatalogSnapshot) -> bool,
) -> bool {
    use micold_core::platform::protocol::codec::Frame;
    use micold_core::platform::protocol::messages::DaemonMsg;
    let wait = async {
        while let Some(frame) = window.recv().await {
            if let Frame::Control(DaemonMsg::CatalogChanged { catalog }) = frame {
                if pred(&catalog) {
                    return true;
                }
            }
        }
        false
    };
    tokio::time::timeout(within, wait).await.unwrap_or(false)
}

/// Send raw request bytes and read the whole response: its status and body.
pub async fn raw_request(addr: SocketAddr, request: &[u8]) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream.write_all(request).await.expect("write");
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response).await;
    let text = String::from_utf8_lossy(&response).into_owned();
    let status = text
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

/// `POST /mcp` with `json` and, if given, `Authorization: Bearer <bearer>`.
pub async fn post_mcp(addr: SocketAddr, bearer: Option<&str>, json: &str) -> (u16, String) {
    post_to(addr, "/mcp", bearer, json).await
}

/// [`post_mcp`] on `path`.
pub async fn post_to(
    addr: SocketAddr,
    path: &str,
    bearer: Option<&str>,
    json: &str,
) -> (u16, String) {
    let auth = bearer
        .map(|b| format!("Authorization: Bearer {b}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{auth}Content-Length: {}\r\n\r\n{json}",
        json.len()
    );
    raw_request(addr, request.as_bytes()).await
}

/// Call `tool` with `arguments` as `bearer`, returning the `CallToolResult`.
pub async fn call_tool(addr: SocketAddr, bearer: &str, tool: &str, arguments: Value) -> Value {
    call_tool_at(addr, "/mcp", bearer, tool, arguments).await
}

/// [`call_tool`] on `path`: `/mcp`, or `/command` as the `micold` command does (#3180).
pub async fn call_tool_at(
    addr: SocketAddr,
    path: &str,
    bearer: &str,
    tool: &str,
    arguments: Value,
) -> Value {
    let request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": tool, "arguments": arguments}
    });
    let (status, body) = post_to(addr, path, Some(bearer), &request.to_string()).await;
    assert_eq!(status, 200, "tools/call {tool}: {body}");
    let response: Value = serde_json::from_str(&body).expect("JSON response");
    response["result"].clone()
}

/// Call a tool that must succeed, returning its structured output.
pub async fn call_ok(addr: SocketAddr, bearer: &str, tool: &str, arguments: Value) -> Value {
    let result = call_tool(addr, bearer, tool, arguments).await;
    assert_eq!(result["isError"], json!(false), "{tool} failed: {result}");
    result["structuredContent"].clone()
}

/// Call a tool that must fail, returning its `{category, message}`.
pub async fn call_err(addr: SocketAddr, bearer: &str, tool: &str, arguments: Value) -> Value {
    let result = call_tool(addr, bearer, tool, arguments).await;
    assert_eq!(result["isError"], json!(true), "{tool} succeeded: {result}");
    result["structuredContent"]["error"].clone()
}

#[derive(Clone)]
struct BufWriter(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for BufWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for BufWriter {
    type Writer = BufWriter;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// Everything this test binary logs, at every level, from the first call on.
pub fn log() -> Arc<Mutex<Vec<u8>>> {
    static LOG: OnceLock<Arc<Mutex<Vec<u8>>>> = OnceLock::new();
    LOG.get_or_init(|| {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(BufWriter(buf.clone()))
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("one global subscriber");
        buf
    })
    .clone()
}

/// The logged lines that mention `session`.
pub fn log_lines_for(session: SessionId) -> Vec<String> {
    let id = session.0.to_string();
    String::from_utf8_lossy(&log().lock().unwrap())
        .lines()
        .filter(|line| line.contains(&id))
        .map(str::to_string)
        .collect()
}

/// Poll `cond` every 50 ms until it holds or `within` passes; whether it held. For an absence
/// check, `assert!(!wait_until(..))` returns at once if the unwanted thing happens.
pub async fn wait_until(within: std::time::Duration, mut cond: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + within;
    loop {
        if cond() {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// A local stand-in for GitHub (#2081): a bare repository `<dir>/<owner>/<repo>.git` with one
/// commit. Returns the `file://` base URL a daemon clones `<owner>/<repo>` from.
pub fn github_bare(dir: &Path, owner: &str, repo: &str) -> String {
    let work = dir.join(format!("{owner}-{repo}-work"));
    std::fs::create_dir_all(&work).expect("work dir");
    init_repo(&work);
    let bare = dir.join(owner).join(format!("{repo}.git"));
    std::fs::create_dir_all(bare.parent().unwrap()).expect("owner dir");
    let out = Command::new("git")
        .args(["clone", "-q", "--bare"])
        .arg(&work)
        .arg(&bare)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "bare clone failed");
    format!("file://{}", dir.display())
}

/// `args` with `structured: false` added to a `create_session`, or a `create_worktree` that starts
/// a session (`ai_cli` or `prompt`), that does not name it: these tests drive a terminal session's
/// CLI, and an omitted flag is a structured Claude Code session since #2225.
pub fn as_terminal(tool: &str, mut args: Value) -> Value {
    let starts = match tool {
        "create_session" => true,
        "create_worktree" => args.get("ai_cli").is_some() || args.get("prompt").is_some(),
        _ => false,
    };
    if let (true, Some(fields)) = (starts, args.as_object_mut()) {
        fields.entry("structured").or_insert(json!(false));
    }
    args
}

/// [`call_tool`] with a terminal session ([`as_terminal`]).
pub async fn call_tool_terminal(addr: SocketAddr, bearer: &str, tool: &str, args: Value) -> Value {
    call_tool(addr, bearer, tool, as_terminal(tool, args)).await
}

/// [`call_ok`] with a terminal session ([`as_terminal`]).
pub async fn call_ok_terminal(addr: SocketAddr, bearer: &str, tool: &str, args: Value) -> Value {
    call_ok(addr, bearer, tool, as_terminal(tool, args)).await
}

/// [`call_err`] with a terminal session ([`as_terminal`]).
pub async fn call_err_terminal(addr: SocketAddr, bearer: &str, tool: &str, args: Value) -> Value {
    call_err(addr, bearer, tool, as_terminal(tool, args)).await
}
