//! A session that runs by the flow of its task (#3060, FR-015): what the daemon answers the orchestrator
//! that hands the flow and starts the session, and that it starts none without the flow it names. The
//! launch itself is tested beside the code, and a whole worker in the orchestrator's `flow_worker.rs`.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::coordination::task_flow::digest;
use micold_core::coordination::work_order::{TaskId, WorkspaceAccess};
use micold_core::fleet::worker_file::WorkerFile;
use micold_core::platform::memory::NoSource;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, OperationResult, TaskFlowRef,
};
use micold_core::sessions::additions::Additions;
use micold_core::sessions::session::{AiCli, PermissionMode, SessionId, SessionKind};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_daemon::coordination::task_flows::StoredFlows;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::hooks::HookReceiver;
use micold_daemon::sessions::resume::{launch_resume, startup, ResumeConfig};
use serde_json::{json, Value};

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/mcp.rs"]
mod mcp;
#[path = "support/structured.rs"]
mod structured;
use conn::{answer, connect_link, Client};
use history::service;
use structured::{fake_stream_cli, record, starts, stream_script};

/// A text of the example that the flow framework keeps for later releases.
fn example(name: &str) -> String {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests/bundles");
    std::fs::read_to_string(examples.join(name)).unwrap()
}

async fn asks(
    client: &mut Client,
    request: ClientMsg,
    req: u64,
) -> Result<OperationResult, String> {
    client.send(Frame::Control(request)).await.expect("sent");
    match answer(client, req).await {
        DaemonMsg::OperationOk { result, .. } => Ok(result),
        DaemonMsg::OperationError { message, .. } => Err(message),
        other => unreachable!("{other:?}"),
    }
}

fn create(req: u64, project: &Path, flow: Option<TaskFlowRef>) -> ClientMsg {
    ClientMsg::SessionCreate {
        req,
        project: project.to_path_buf(),
        worktree_dir: String::new(),
        provider: AiCli::ClaudeCode,
        allow_additional_session: true,
        kind: SessionKind::Structured,
        permission_mode: PermissionMode::default(),
        first_prompt: None,
        model: Default::default(),
        effort: Default::default(),
        flow,
    }
}

fn put(req: u64, flow: &TaskFlowRef, bundle: &str, context: &str) -> ClientMsg {
    ClientMsg::PutTaskFlow {
        req,
        task: flow.task.clone(),
        digest: flow.digest.clone(),
        bundle: bundle.to_owned(),
        context: context.to_owned(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_starts_on_the_flow_it_names_or_not_at_all() {
    fake_stream_cli();
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dir = project.path();
    stream_script(dir, "");
    let state = service(dir, vec![]);
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let flow = TaskFlowRef {
        task: TaskId::new("t-1"),
        digest: digest(&bundle, &context),
    };
    let (hooks, _listener) = HookReceiver::bind(data.path().join("hooks")).await.unwrap();
    state.set_hooks(hooks);
    let mut client = connect_link(&state).await;
    let refused = asks(&mut client, put(1, &flow, &bundle, &context), 1).await;
    assert_eq!(refused.unwrap_err(), "this daemon keeps no flows of tasks");

    state.set_task_flows(Arc::new(StoredFlows::installed(data.path())));
    let refused = asks(&mut client, create(2, dir, Some(flow.clone())), 2).await;
    let missing = "this daemon does not have the flow of the session's task";
    assert_eq!(refused.unwrap_err(), missing);
    let provision = ClientMsg::WorkspaceProvision {
        req: 3,
        unit: "u-1".to_owned(),
        name: "one".to_owned(),
        provider: AiCli::ClaudeCode,
        first_prompt: String::new(),
        worktrees: vec![("shop".to_owned(), dir.to_string_lossy().into_owned())],
        harness: "shop".to_owned(),
        access: None,
        model: Default::default(),
        effort: Default::default(),
        flow: Some(flow.clone()),
        allow_additional_session: false,
    };
    let refused = asks(&mut client, provision, 3).await;
    assert_eq!(refused.unwrap_err(), missing);
    let changed = context.replace("t-1", "t-2");
    let refused = asks(&mut client, put(4, &flow, &bundle, &changed), 4).await;
    assert_eq!(
        refused.unwrap_err(),
        "the flow is not the one its digest names"
    );
    let refused = asks(&mut client, create(5, dir, Some(flow.clone())), 5).await;
    assert_eq!(refused.unwrap_err(), missing);
    assert!(state.sessions_for(dir).is_empty() && starts(dir) == 0);

    let stored = asks(&mut client, put(6, &flow, &bundle, &context), 6).await;
    let TaskFlowRef { task, digest } = flow.clone();
    assert_eq!(stored, Ok(OperationResult::TaskFlowStored { task, digest }));
    let made = asks(&mut client, create(7, dir, Some(flow.clone())), 7).await;
    let Ok(OperationResult::SessionCreated { session }) = made else {
        panic!("not created: {made:?}")
    };
    let argv = record(dir, "argv-record");
    assert!(argv.contains(&flow.digest), "{argv}");
    // The settings of the branch cannot name another flow: this file wins over them.
    let mut args = argv.lines();
    args.find(|arg| *arg == "--settings");
    let settings = std::fs::read_to_string(args.next().unwrap()).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&settings).unwrap();
    let env = record(dir, "env-record");
    let of_flow = env.lines().filter_map(|line| line.split_once('='));
    let of_flow: Vec<_> = of_flow
        .filter(|(name, _)| name.starts_with("MICOLD_FLOW_"))
        .collect();
    assert_eq!(of_flow.len(), 6, "{env}");
    for (name, value) in of_flow {
        assert_eq!(settings["env"][name], value, "{name}");
    }
    let limit = settings["env"]["BASH_MAX_TIMEOUT_MS"].as_str().unwrap();
    assert!(limit.parse::<u64>().unwrap() >= 600_000, "{limit}");
    let listed = |id: SessionId| {
        let all = state.catalog_snapshot().projects.into_iter();
        let mut all = all.flat_map(|p| p.sessions);
        all.find(|s| s.id == id).unwrap()
    };
    assert_eq!(listed(session).flow_missing, None);

    // Another daemon on the same record, without the flow: it says so, and starts nothing.
    let elsewhere = tempfile::tempdir().unwrap();
    state.stop_session(session);
    state.set_task_flows(Arc::new(StoredFlows::installed(elsewhere.path())));
    assert_eq!(listed(session).flow_missing, Some(Box::new(flow.clone())));
    let ran = starts(dir);
    let start = ClientMsg::SessionStart {
        session,
        allow_additional_session: true,
    };
    client.send(Frame::Control(start)).await.expect("sent");
    let failed = async {
        while !format!("{:?}", listed(session).lifecycle).contains("does not have the flow") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let failed = tokio::time::timeout(Duration::from_secs(10), failed).await;
    failed.expect("the start is refused");
    let stored = asks(&mut client, put(8, &flow, &bundle, &context), 8).await;
    assert!(stored.is_ok(), "{stored:?}");
    assert_eq!((starts(dir), listed(session).flow_missing), (ran, None));
}

/// #3061: the orchestrator asks which steps of a flow ran, and is told of each change unasked, but only when
/// its verdict takes them.
#[tokio::test(flavor = "multi_thread")]
async fn the_steps_of_a_session_reach_the_orchestrator() {
    use micold_core::coordination::task_steps::StepsReport;
    use micold_core::platform::protocol::codec::{ClientCodec, DaemonCodec};
    use micold_daemon::fleet::orchestrator_link::dial::{steady_peer, Conns, Pushes};
    use tokio_util::codec::Framed;

    fake_stream_cli();
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dir = project.path();
    stream_script(dir, "");
    let state = service(dir, vec![]);
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let flow = TaskFlowRef {
        task: TaskId::new("t-1"),
        digest: digest(&bundle, &context),
    };
    let (hooks, _listener) = HookReceiver::bind(data.path().join("hooks")).await.unwrap();
    state.set_hooks(hooks);
    state.set_task_flows(Arc::new(StoredFlows::installed(data.path())));
    let mut client = connect_link(&state).await;
    asks(&mut client, put(1, &flow, &bundle, &context), 1)
        .await
        .unwrap();
    asks(&mut client, create(2, dir, Some(flow.clone())), 2)
        .await
        .unwrap();

    let TaskFlowRef { task, digest } = flow;
    let journal = data.path().join("task-flows/t-1");
    let journal = journal.join(format!("{digest}.journal.json"));
    std::fs::write(&journal, example("../steps/passed.json")).unwrap();
    let ask = ClientMsg::ReadTaskSteps {
        req: 3,
        task: task.clone(),
        digest: digest.clone(),
    };
    let said = asks(&mut client, ask, 3).await.unwrap();
    let OperationResult::TaskSteps {
        steps: Some(asked), ..
    } = said
    else {
        panic!("{said:?}")
    };
    assert!(!StepsReport::read(&asked).unwrap().results.is_empty());

    for takes in [false, true] {
        let (ours, theirs) = tokio::io::duplex(1 << 20);
        let state = Arc::clone(&state);
        let link = tokio::spawn(async move {
            let pushes = Pushes {
                task_steps: takes,
                ..Pushes::default()
            };
            let framed = Framed::new(ours, ClientCodec::new());
            let (mut conns, bound) = (Conns::new(), Default::default());
            steady_peer(framed, Some(state), &mut conns, bound, None, None, pushes).await
        });
        let mut theirs = Framed::new(theirs, DaemonCodec::new());
        let within = Duration::from_secs(if takes { 10 } else { 2 });
        let told = tokio::time::timeout(within, theirs.next()).await;
        if takes {
            let Ok(Some(Ok(Frame::Control(told)))) = told else {
                panic!("{told:?}")
            };
            let pushed = ClientMsg::TaskSteps {
                task: task.clone(),
                digest: digest.clone(),
                steps: asked.clone(),
            };
            assert_eq!(told, pushed);
        } else {
            assert!(told.is_err(), "{told:?}");
        }
        link.abort();
    }
}

/// A daemon that keeps its list of projects and sessions in `data`.
fn daemon_on(data: &Path) -> Arc<DaemonState> {
    let store = JsonFileStore::at(data.join("projects.json"));
    let state = mcp::state_over_store(Box::new(store), data);
    state.set_pasted_data_dir(data.to_owned());
    state.set_task_flows(Arc::new(StoredFlows::installed(data)));
    state
}

/// A daemon whose project has the worktrees `one`, `two` and `three`.
struct Shop {
    data: tempfile::TempDir,
    project: tempfile::TempDir,
    state: Arc<DaemonState>,
    client: Client,
    req: u64,
}

impl Shop {
    async fn open() -> Self {
        fake_stream_cli();
        conversations();
        let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let dir = project.path().canonicalize().unwrap();
        mcp::init_repo(&dir);
        for name in ["one", "two", "three"] {
            stream_script(&mcp::add_worktree(&dir, name), "");
        }
        let store = JsonFileStore::at(data.path().join("projects.json"));
        store
            .save(&mcp::workspace_over(vec![(dir, true, vec![])]))
            .unwrap();
        let state = daemon_on(data.path());
        let client = connect_link(&state).await;
        Self {
            data,
            project,
            state,
            client,
            req: 0,
        }
    }

    async fn with_hooks() -> Self {
        let shop = Self::open().await;
        let hooks = HookReceiver::bind(shop.data.path().join("hooks")).await;
        shop.state.set_hooks(hooks.unwrap().0);
        shop
    }

    /// Its daemon ends as one that is killed, and another starts on what it left on the disk.
    async fn restarts(&mut self) {
        self.state.flush_session_records();
        self.state = daemon_on(self.data.path());
        let hooks = HookReceiver::bind(self.data.path().join("hooks")).await;
        self.state.set_hooks(hooks.unwrap().0);
        self.state.present_interrupted_resumable_at_startup();
        let launch = launch_resume(&self.state);
        startup(
            &self.state,
            ResumeConfig::default(),
            &NoSource,
            None,
            &launch,
        )
        .await;
        self.client = connect_link(&self.state).await;
    }

    /// The orchestrator hands the access of the session over `two` and `three` again.
    async fn hold(&mut self, session: SessionId) {
        let worktrees = self.two_and_three();
        self.asks(|req| ClientMsg::WorkspaceHold {
            req,
            unit: "u-2".to_owned(),
            session,
            worktrees,
            harness: "shop".to_owned(),
            access: WorkspaceAccess {
                rules: None,
                task_id: TaskId::new("workspace-u-2"),
                git_identity: None,
                grants: Vec::new(),
                auto_fix: None,
            },
        })
        .await;
    }

    fn two_and_three(&self) -> Vec<(String, String)> {
        let at = |name: &str| self.at(name).to_string_lossy().into_owned();
        vec![
            ("shop".to_owned(), at("two")),
            ("docs".to_owned(), at("three")),
        ]
    }

    fn dir(&self) -> PathBuf {
        self.project.path().canonicalize().unwrap()
    }

    fn at(&self, worktree: &str) -> PathBuf {
        self.dir().join(".claude/worktrees").join(worktree)
    }

    async fn asks(&mut self, request: impl FnOnce(u64) -> ClientMsg) -> OperationResult {
        self.req += 1;
        let answered = asks(&mut self.client, request(self.req), self.req).await;
        answered.unwrap()
    }

    /// The daemon has the flow of `task`, which works in the repositories `labels`.
    async fn has_flow(&mut self, task: &str, labels: &[&str], own: &str) -> TaskFlowRef {
        let changed = |name: &str, change: &dyn Fn(&mut Value)| {
            let mut json: Value = serde_json::from_str(&example(name)).unwrap();
            change(&mut json);
            json.to_string()
        };
        let context = changed("1/context.json", &|facts| {
            let named = |(at, label): (usize, &&str)| json!({"label": label, "base": "main", "harness": at == 0});
            facts["task"] = json!(task);
            facts["repositories"] = labels.iter().enumerate().map(named).collect();
        });
        let bundle = changed("1/bundle.json", &|flow| {
            flow["worker_prompt"] = json!({"form": "addition", "text": own});
        });
        let flow = TaskFlowRef {
            task: TaskId::new(task),
            digest: digest(&bundle, &context),
        };
        self.asks(|req| put(req, &flow, &bundle, &context)).await;
        flow
    }

    /// A session of its own in `worktree`, whether its CLI runs or not.
    async fn session_in(&mut self, worktree: &str, flow: &TaskFlowRef) -> SessionId {
        let project = self.dir();
        let made = self.asks(|req| match create(req, &project, Some(flow.clone())) {
            ClientMsg::SessionCreate {
                req,
                project,
                provider,
                allow_additional_session,
                kind,
                permission_mode,
                first_prompt,
                model,
                effort,
                flow,
                ..
            } => ClientMsg::SessionCreate {
                req,
                project,
                worktree_dir: worktree.to_owned(),
                provider,
                allow_additional_session,
                kind,
                permission_mode,
                first_prompt,
                model,
                effort,
                flow,
            },
            _ => unreachable!(),
        });
        match made.await {
            OperationResult::SessionCreated { session } => session,
            other => panic!("not created: {other:?}"),
        }
    }

    /// A session over the worktrees `two` and `three`, and its folder.
    async fn session_over_two(&mut self, flow: &TaskFlowRef) -> (SessionId, PathBuf) {
        let worktrees = self.two_and_three();
        let made = self.asks(|req| ClientMsg::WorkspaceProvision {
            req,
            unit: "u-2".to_owned(),
            name: "two".to_owned(),
            provider: AiCli::ClaudeCode,
            first_prompt: String::new(),
            worktrees,
            harness: "shop".to_owned(),
            access: None,
            model: Default::default(),
            effort: Default::default(),
            flow: Some(flow.clone()),
            allow_additional_session: true,
        });
        let OperationResult::WorkspaceProvisioned { session, .. } = made.await else {
            panic!("not provisioned")
        };
        let root = self.data.path().join("workspaces/u-2");
        (session, root.canonicalize().unwrap())
    }

    async fn delete(&mut self, worktree: &str) {
        let project = self.dir();
        self.asks(|req| ClientMsg::WorktreeDelete {
            req,
            project,
            dir_name: worktree.to_owned(),
            stop_sessions: true,
            delete_branch: true,
        })
        .await;
    }

    /// Why `session` does not run.
    fn failure(&self, session: SessionId) -> String {
        let all = self.state.catalog_snapshot().projects.into_iter();
        let mut all = all.flat_map(|p| p.sessions);
        format!("{:?}", all.find(|s| s.id == session).unwrap().lifecycle)
    }
}

/// The CLI wrote down a conversation of `session` in `cwd`, which a restart goes on with.
fn has_talked(cwd: &Path, session: SessionId) {
    let folder: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = conversations().join("projects").join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let said = r#"{"type":"user","message":{"role":"user","content":"go on"}}"#;
    std::fs::write(
        dir.join(format!("{}.jsonl", session.0)),
        format!("{said}\n"),
    )
    .unwrap();
}

/// Where the CLI keeps its conversations, for the whole process.
fn conversations() -> &'static Path {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().unwrap();
        std::env::set_var("CLAUDE_CONFIG_DIR", home.path());
        home
    })
    .path()
}

/// The CLI was started `times` times in `dir`: the daemon answers before it has written that down.
async fn has_run(dir: &Path, times: usize) {
    let ran = async {
        while starts(dir) != times {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let ran = tokio::time::timeout(Duration::from_secs(10), ran).await;
    assert!(ran.is_ok(), "{} of {times} starts", starts(dir));
}

/// Contracts/runtime.md: the files of a flow go with the worktree its worker ran in. A worker over several
/// repositories runs on when one of its worktrees is deleted, and keeps its flow and its place in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_worktree_takes_the_flow_of_its_worker_and_of_no_other() {
    let mut shop = Shop::with_hooks().await;
    let alone = shop.has_flow("t-1", &["shop"], "").await;
    shop.session_in("one", &alone).await;
    let over = shop.has_flow("t-2", &["shop", "docs"], "").await;
    let (session, root) = shop.session_over_two(&over).await;
    has_run(&shop.at("one"), 1).await;
    has_run(&root, 1).await;
    let folder = shop.data.path().join("task-flows");
    let journal = folder.join(format!("t-2/{}.journal.json", over.digest));
    std::fs::write(&journal, "{}").unwrap();

    shop.delete("one").await;
    assert!(!folder.join("t-1").exists());
    assert!(shop.state.flow_refusal(Some(&alone)).is_some());

    shop.delete("two").await;
    assert_eq!(shop.state.flow_refusal(Some(&over)), None);
    assert!(journal.is_file(), "it knows its place in the flow");

    shop.state.stop_session(session);
    shop.state.delete_session(session).unwrap();
    shop.delete("three").await;
    assert!(!folder.join("t-2").exists());
}

/// A session that replaces one over several repositories is laid out as the first was: it knows where
/// each repository is from its first launch on. One that is only created in the folder does not start.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_session_of_a_workspace_knows_its_repositories_too() {
    let mut shop = Shop::with_hooks().await;
    let flow = shop.has_flow("t-2", &["shop", "docs"], "").await;
    let (first, root) = shop.session_over_two(&flow).await;
    let repositories = |root: &Path| {
        let env = record(root, "env-record");
        let mut lines = env.lines();
        let known = lines.find_map(|line| line.strip_prefix("MICOLD_FLOW_REPOS="));
        known.unwrap().to_owned()
    };
    let known = repositories(&root);
    assert!(known.contains("shop") && known.contains("docs"), "{known}");
    has_run(&root, 1).await;
    shop.state.stop_session(first);

    let ran = starts(&root);
    let bare = shop.asks(|req| create(req, &root, Some(flow.clone())));
    let OperationResult::SessionCreated { session: bare } = bare.await else {
        panic!("not created")
    };
    let why = shop.failure(bare);
    assert!(why.contains("several repositories"), "{why}");
    assert_eq!(starts(&root), ran);
    shop.state.delete_session(bare).unwrap();

    let (second, _) = shop.session_over_two(&flow).await;
    assert_ne!(first, second);
    has_run(&root, ran + 1).await;
    assert_eq!(repositories(&root), known);
}

/// A daemon that keeps its list over a restart knows the session at once, and the repositories only from
/// the orchestrator: the session waits for them, spends no try on it, and then resumes by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_over_several_repositories_resumes_after_a_restart_once_they_are_known() {
    let mut shop = Shop::with_hooks().await;
    let flow = shop.has_flow("t-2", &["shop", "docs"], "").await;
    let (session, root) = shop.session_over_two(&flow).await;
    has_run(&root, 1).await;
    let alone = shop.has_flow("t-1", &["shop"], "").await;
    let other = shop.session_in("one", &alone).await;
    has_run(&shop.at("one"), 1).await;
    for (cwd, id) in [(&root, session), (&shop.at("one"), other)] {
        has_talked(cwd, id);
    }

    // More restarts than tries, each before the orchestrator is back.
    let tries = usize::from(ResumeConfig::default().max_attempts) + 1;
    for _ in 0..tries {
        shop.restarts().await;
        assert!(shop.state.awaits_repositories(session));
        assert!(!shop.state.awaits_repositories(other));
        assert!(!shop.state.resume_attempts_spent(session));
        let why = shop.state.resume_skips(&root);
        assert!(why[&session].contains("repositories"), "{why:?}");
        shop.state.reset_resume_attempts(other);
    }
    has_run(&shop.at("one"), 1 + tries).await;
    assert_eq!(starts(&root), 1);
    // Started by hand meanwhile, it does not run without them either.
    let start = shop.state.start_session(session, LaunchMode::Resume);
    let why = start.unwrap_err().to_string();
    assert!(why.contains("several repositories"), "{why}");

    shop.hold(session).await;
    has_run(&root, 2).await;
    let env = record(&root, "env-record");
    let known = env
        .lines()
        .rfind(|line| line.starts_with("MICOLD_FLOW_REPOS="));
    let known = known.unwrap();
    assert!(known.contains("shop") && known.contains("docs"), "{known}");
    let runs = || shop.failure(session).contains("Running");
    assert!(mcp::wait_until(Duration::from_secs(10), runs).await);
    assert!(shop.state.resume_skips(&root).is_empty());

    // What it is told again starts nothing.
    shop.hold(session).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(starts(&root), 2);

    // One that was stopped stays so.
    shop.state.stop_session(session);
    shop.restarts().await;
    shop.hold(session).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(starts(&root), 2);
}

/// Contracts/runtime.md: the flow's instructions and those that the project added to its workers are one
/// argument. What is too long for it starts nothing, and both are named.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_whose_instructions_do_not_fit_in_one_argument_does_not_start() {
    let mut shop = Shop::with_hooks().await;
    let own = "ż".repeat(45 * 1024);
    let flow = shop.has_flow("t-1", &["shop"], &own).await;
    let adds = |shop: &Shop, bytes: usize| {
        let additions = Additions {
            instructions: Some("y".repeat(bytes)),
            ..Additions::default()
        };
        shop.state.worker_start().given(&WorkerFile {
            additions,
            ..WorkerFile::default()
        });
    };
    adds(&shop, 64 * 1024);
    let long = shop.session_in("one", &flow).await;
    let why = shop.failure(long);
    for part in ["too long", "flow have ", "workers 65536", "131071"] {
        assert!(why.contains(part), "{part}: {why}");
    }
    assert_eq!(starts(&shop.at("one")), 0);

    adds(&shop, 24 * 1024);
    shop.session_in("two", &flow).await;
    let argv = record(&shop.at("two"), "argv-record");
    assert!(argv.contains(&own) && argv.contains(&"y".repeat(24 * 1024)));
}

/// Without the settings file the branch's own could name another flow, so nothing starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_does_not_start_without_its_settings_file() {
    let mut shop = Shop::open().await;
    let flow = shop.has_flow("t-1", &["shop"], "").await;
    let session = shop.session_in("one", &flow).await;
    let why = shop.failure(session);
    assert!(why.contains("settings file"), "{why}");
    assert_eq!(starts(&shop.at("one")), 0);
}
