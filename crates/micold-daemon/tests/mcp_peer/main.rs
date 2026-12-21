//! #1727: the MCP tools across the daemons of one project. A real orchestrator, two real daemons
//! linked to it that serve one project identity, and each daemon's tool server. One module per
//! behaviour; the support module below builds the rig.

#[path = "../support/linked_daemon.rs"]
mod linked_daemon;
#[path = "../support/mcp.rs"]
mod mcp;
#[path = "../orchestrator/support.rs"]
mod support;

mod gateway;
mod hidden;
mod input;
mod lifecycle;
mod reads;
mod relay;
mod serve;
mod worktrees;

pub use linked_daemon::{config, Daemon};

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use micold_core::session::{AiCli, SessionId, TerminalMode};
use micold_daemon::state::DaemonState;

use support::{within, Orchestrator};

/// The project both daemons of the rig serve: one path, so one identity.
pub const PROJECT: &str = "/tmp/mcp-peer-shared-project";

/// A daemon of the rig: linked, with a tool server and one session `n` in the shared project.
pub struct Peer {
    pub daemon: Daemon,
    pub addr: SocketAddr,
    pub session: SessionId,
    pub _store: tempfile::TempDir,
}

impl Peer {
    /// Start daemon `id` serving `project` with the session numbered `n`; it is listed online and
    /// holds its gateway when `gateway` is true.
    pub async fn start(orchestrator: &Orchestrator, id: &str, project: &str, n: u128) -> Self {
        Self::start_with(orchestrator, id, project, n, |_, _| {}).await
    }

    /// [`Self::start`], with `prepare` given the state and its store directory before the daemon
    /// links (a configuration, #1727 M2).
    pub async fn start_with(
        orchestrator: &Orchestrator,
        id: &str,
        project: &str,
        n: u128,
        prepare: impl FnOnce(&Arc<DaemonState>, &std::path::Path),
    ) -> Self {
        let store = tempfile::tempdir().unwrap();
        let session = mcp::sid(n);
        let state = mcp::state_over(
            vec![(
                project.into(),
                false,
                vec![mcp::session(
                    session,
                    None,
                    TerminalMode::Regular,
                    AiCli::ClaudeCode,
                )],
            )],
            store.path(),
        );
        // Before the tool server: it installs a default configuration when none is set, and a
        // configuration is set once.
        prepare(&state, store.path());
        let addr = mcp::serve_tool_server(&state, store.path().join("bind")).await;
        let daemon = Daemon::link_state(orchestrator, id, Arc::clone(&state));
        daemon.listed_online(orchestrator).await;
        within("the gateway is installed", async {
            while state.peer_gateway().is_none() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        Self {
            daemon,
            addr,
            session,
            _store: store,
        }
    }

    pub fn state(&self) -> &Arc<DaemonState> {
        &self.daemon.state
    }

    /// Call `tool` as this daemon's session.
    pub async fn call(&self, tool: &str, arguments: serde_json::Value) -> serde_json::Value {
        let bearer = mcp::full_view_credential(self.state(), self.session);
        mcp::call_ok(self.addr, &bearer, tool, arguments).await
    }

    /// As [`Self::call`], expecting a tool error.
    pub async fn call_err(&self, tool: &str, arguments: serde_json::Value) -> serde_json::Value {
        let bearer = mcp::full_view_credential(self.state(), self.session);
        mcp::call_err(self.addr, &bearer, tool, arguments).await
    }
}

/// T002: both daemons link, serving one project identity.
#[tokio::test(flavor = "multi_thread")]
async fn two_daemons_of_one_project_link() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let b = Peer::start(&orchestrator, "beta", PROJECT, 2).await;
    assert!(a.state().peer_gateway().is_some() && b.state().peer_gateway().is_some());
}
