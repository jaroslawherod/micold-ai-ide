//! A real `micold-daemon` process linked to a test orchestrator, on a catalog the test wrote, for the
//! suites of the `micold` command (#3180): `command_e2e` and `command_real_cli`.
#![allow(dead_code)]

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::SinkExt;
use micold_core::fleet::connect::{connect, Connected};
use micold_core::platform::mcp::command::BINDING_VAR;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::ClientMsg;
use micold_core::sessions::session::{AiCli, Session, SessionId, TerminalMode};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use serde_json::{json, Value};

use crate::daemon_process::{start_program, Daemon, DAEMON_BIN};
use crate::mcp;
use crate::support::{record_when, WITHIN};
use crate::ws_support::Api;

/// The worker's session, in the project root: it sees every worktree of its project.
pub const WORKER: u128 = 1;
pub const COORDINATOR: u128 = 2;
/// A session of a CLI that Micold does not connect.
pub const PI: u128 = 3;
pub const COPILOT: u128 = 4;

pub struct Rig {
    pub api: Api,
    pub dir: tempfile::TempDir,
    _daemon: Daemon,
}

/// Every session the tests start, and `more` idle ones.
pub fn sessions(more: u128) -> Vec<Session> {
    let ai = |n, dir, cli| mcp::session(mcp::sid(n), dir, TerminalMode::AiCli, cli);
    let mut coordinator = ai(COORDINATOR, Some("coordinator"), AiCli::ClaudeCode);
    let standing = serde_json::from_value(json!({"role": "coordinator", "depth": 0}));
    coordinator.standing = Some(standing.unwrap());
    let mut all = vec![
        ai(WORKER, None, AiCli::ClaudeCode),
        coordinator,
        ai(PI, Some("pi"), AiCli::Pi),
        ai(COPILOT, Some("copilot"), AiCli::Copilot),
    ];
    all.extend((0..more).map(|n| ai(1000 + n, Some("many"), AiCli::ClaudeCode)));
    all
}

impl Rig {
    /// The daemon with `sessions` in one project, `programs` (name and script) first on its `PATH`,
    /// and `config` after the link in its configuration.
    pub async fn start(sessions: Vec<Session>, programs: &[(&str, String)], config: &str) -> Self {
        Self::start_program(DAEMON_BIN.as_ref(), sessions, programs, config).await
    }

    /// [`Self::start`], with `daemon` as the daemon's program.
    pub async fn start_program(
        daemon: &Path,
        sessions: Vec<Session>,
        programs: &[(&str, String)],
        config: &str,
    ) -> Self {
        let api = Api::start().await;
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("p");
        std::fs::create_dir(&repo).unwrap();
        mcp::init_repo(&repo);
        for worktree in ["coordinator", "pi", "copilot", "many", "x", "y"] {
            mcp::add_worktree(&repo, worktree);
        }
        let data = dir.path().join("data");
        std::fs::create_dir(&data).unwrap();
        JsonFileStore::at(data.join("projects.json"))
            .save(&mcp::workspace_over(vec![(repo, true, sessions)]))
            .unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        for (name, script) in programs {
            let file = bin.join(name);
            std::fs::write(&file, script).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let own = std::env::var_os("PATH").unwrap_or_default();
        let path = [bin].into_iter().chain(std::env::split_paths(&own));
        let path: OsString = std::env::join_paths(path).unwrap();
        let body = format!(
            "[orchestrator_link]\nenabled = true\nsocket = '{}'\n{config}",
            api.orchestrator.socket.display()
        );
        let env = [
            ("PATH", path.as_os_str()),
            ("MICOLD_LOG", "debug".as_ref()),
            // As if the daemon was started from inside a session: it is no session's binding here.
            (BINDING_VAR, "/another/sessions/binding.json".as_ref()),
        ];
        let (daemon, endpoint) = start_program(daemon, dir.path(), &body, &env);
        record_when(&api.orchestrator, "proc", |r| r["health"] == "online").await;
        let started = Instant::now();
        while !matches!(
            connect(&endpoint, "command").await,
            Ok(Some(Connected::Ready(..)))
        ) {
            assert!(started.elapsed() < WITHIN, "the daemon never served");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Self {
            api,
            dir,
            _daemon: daemon,
        }
    }

    /// Start session `n` and leave it running.
    pub async fn start_session(&self, n: u128) {
        let run = self.dir.path().join("run").join("micold");
        let endpoint = micold_core::fleet::endpoint::Endpoint {
            socket_path: run.join("daemon.sock"),
            lock_path: run.join("daemon.lock"),
        };
        let Ok(Some(Connected::Ready(mut client, _))) = connect(&endpoint, "command").await else {
            panic!("the daemon refused a client");
        };
        let start = ClientMsg::SessionStart {
            session: mcp::sid(n),
            allow_additional_session: true,
        };
        client.send(Frame::Control(start)).await.unwrap();
        // Read on, so that the daemon does not take the client for gone before it started it.
        tokio::spawn(
            async move { while futures_util::StreamExt::next(&mut client).await.is_some() {} },
        );
    }

    pub fn binding_file(&self, session: SessionId) -> PathBuf {
        self.dir
            .path()
            .join("data/mcp")
            .join(format!("{}.json", session.0))
    }

    /// Where session `n` reaches the tool server over MCP, and its credential.
    pub fn binding(&self, n: u128) -> (std::net::SocketAddr, String) {
        let text = std::fs::read(self.binding_file(mcp::sid(n))).expect("a bound session");
        let server: Value = serde_json::from_slice(&text).unwrap();
        let server = &server["mcpServers"]["micold"];
        let url = server["url"].as_str().unwrap();
        let addr = url.trim_start_matches("http://").trim_end_matches("/mcp");
        let bearer = server["headers"]["Authorization"].as_str().unwrap();
        (
            addr.parse().unwrap(),
            bearer.trim_start_matches("Bearer ").to_owned(),
        )
    }

    /// The daemon's log, which has to be there.
    pub fn log(&self) -> String {
        let found = find(self.dir.path(), "micold-daemon.log");
        std::fs::read_to_string(found.expect("the daemon's log")).unwrap()
    }

    pub fn has_worktree(&self, name: &str) -> bool {
        self.dir
            .path()
            .join("p/.claude/worktrees")
            .join(name)
            .is_dir()
    }
}

/// The file named `name` under `dir`.
fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).unwrap().flatten().find_map(|entry| {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            find(&path, name)
        } else {
            (entry.file_name() == name).then_some(path)
        }
    })
}

/// Wait for `file` and read it.
pub async fn read_when_there(file: &Path, within: Duration) -> String {
    let started = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            return text;
        }
        assert!(
            started.elapsed() < within,
            "never written: {}",
            file.display()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
