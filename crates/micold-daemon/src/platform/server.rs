//! Daemon startup + accept loop + per-connection routing (protocol.md §2/§4, plan W2, T020/T022).
//!
//! Resolves the endpoint and runs the single-instance sequence — the only way a listener is ever
//! bound, since feature 028 removed socket activation (lifecycle contract §1.3) — then serves
//! each accepted connection through the shared [`DaemonState`]: strict handshake, then attach/detach,
//! viewed-session, keepalive, and settings routing, with catalog/settings changes pushed to every
//! connected client. Grid streaming and the mutating RPCs layer on in Phase 3 / T053.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use futures_util::stream::StreamExt;
use futures_util::SinkExt;
use micold_core::platform::protocol::codec::{DaemonCodec, Frame};
use micold_core::platform::protocol::handshake;
use micold_core::platform::protocol::messages::{
    BranchContainment, ClientIdentity, ClientMsg, DaemonMsg, ErrorKind, HeldToken, LogSink,
    MergedBranchQuery, OperationResult, RefusedRequest, SessionProcess, StructuredReadRefusal,
    TerminalLogCursor, TerminalRef, WindowView,
};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::workspaces::git::{containment, same_path, Git, GitCli};
use micold_core::workspaces::naming::DerivedNames;
use micold_core::workspaces::project::validate_rename;
use micold_core::workspaces::setup::SetupStart;
use micold_core::workspaces::worktree::{
    branch_candidates, explain_directory_taken, explain_reserved_name, parse_worktrees, preflight,
    CreateError, CreateProgressEvent,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::codec::Framed;

use crate::platform::catalog::Catalog;
use crate::platform::idle::{self, StopReason};
use crate::platform::logging;
use crate::platform::progress::ProgressThrottle;
use crate::platform::singleton::{self, Acquisition};
use crate::platform::state::DaemonState;
use crate::sessions::hooks;
use crate::workspaces::ops;
use micold_core::fleet::endpoint;

/// A human-facing build string named in diagnostics and the handshake.
pub fn daemon_build() -> String {
    format!(
        "micold-daemon {}",
        micold_core::platform::protocol::version::PACKAGE_VERSION
    )
}

/// The environment variable naming the address a containerised daemon listens on (feature 027).
///
/// Set by the image, not by the client: the *container* is what knows it is a container. A daemon
/// started on the host never sees it and takes the socket path it always did.
pub const LISTEN_ADDR_ENV: &str = "MICOLD_LISTEN_ADDR";

/// The address to listen on, when this daemon is containerised.
fn tcp_listen_addr() -> Option<String> {
    listen_tcp_of(&crate::platform::settings::current())
}

/// `settings`' TCP address, but not for a pod's daemon: the client reaches a pod through the
/// bridge its SSH server starts, which relays to the daemon's socket, so the loopback address
/// its `daemon.toml` carries (contract §3.4) is not served.
pub fn listen_tcp_of(settings: &crate::platform::settings::DaemonSettings) -> Option<String> {
    if settings.kind == Some(micold_core::platform::daemon_config::Kind::Kubernetes) {
        return None;
    }
    settings.listen_tcp.clone()
}

/// What `run` claimed before it read any state: the sandbox's TCP listener, or the endpoint.
enum Claim {
    Tcp(String, tokio::net::TcpListener),
    Socket(endpoint::Endpoint, Box<singleton::BoundListener>),
}

/// Record our pid in the lock file so a version-mismatched client can stop us for its "restart
/// service" action (FR-022): a mismatched client can't handshake, so a control message can't reach
/// us, and a recorded pid is the version-agnostic stop handle. Written at claim time, while the
/// socket is already bound. Writing through a separate fd does not disturb the held `flock`
/// (advisory, per-OFD). On Windows the record is the only stop handle there is (feature 030, R4).
fn record_pid(endpoint: &endpoint::Endpoint) {
    if let Err(e) = std::fs::write(&endpoint.lock_path, format!("{}\n", std::process::id())) {
        tracing::error!(error = %e, path = %endpoint.lock_path.display(), "could not record daemon pid");
    }
}

async fn bind_tcp(addr: &str) -> io::Result<tokio::net::TcpListener> {
    tokio::net::TcpListener::bind(addr).await.inspect_err(|e| {
        tracing::error!(addr = %addr, error = %e, "failed to bind the sandbox listener");
    })
}

/// Serve over loopback TCP (feature 027).
///
/// Binds `0.0.0.0` **inside the container**, which sounds alarming and is not: the container's
/// network is a user-defined bridge, and the only way in from outside is the port the runtime
/// publishes to `127.0.0.1` on the host. Binding the container's loopback instead would make the
/// published port unreachable, because the runtime forwards to the container's bridge address.
///
/// What actually guards this listener is the shared secret — see `protocol::auth`. That is not a
/// second line of defence; on this transport it is the only one.
async fn serve_tcp(
    state: Arc<DaemonState>,
    addr: &str,
    listener: tokio::net::TcpListener,
) -> io::Result<()> {
    tracing::info!(addr = %addr, "listening (sandboxed)");
    serve_configured_projects(&state);
    // Not awaited: serving clients never waits for the orchestrator (#1725, FR-001).
    drop(crate::fleet::orchestrator_link::spawn_for(&state));

    // The same rule as the host process, over a different transport (FR-018). A container whose
    // daemon has nobody connected is a container burning a machine's memory for nobody; because the
    // daemon is PID 1 there, returning from here is what makes the container exit.
    let idle = idle_watch(Arc::clone(&state));
    tokio::pin!(idle);
    let stop = crate::platform::os::stop_requested();
    tokio::pin!(stop);

    let reason = loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (conn, _peer) = accepted?;
                // Terminal traffic is small and latency-sensitive; Nagle would coalesce a keystroke
                // with whatever came next and show up to the user as input lag.
                let _ = conn.set_nodelay(true);
                let state = Arc::clone(&state);
                tokio::spawn(async move {
                    if let Err(e) = serve_connection(state, conn).await {
                        tracing::warn!(error = %e, "connection ended with an error");
                    }
                });
            }
            _ = &mut idle => break StopReason::Idle,
            _ = &mut stop => break StopReason::Requested,
        }
    };

    // Stop accepting first (we are out of the loop), then unwind (G5 steps 1, 3, 4). The listener
    // drops as this function returns.
    unwind(&state, reason).await;
    Ok(())
}

/// Reload the configuration file while the daemon runs (#1524, research D5) and push each change
/// to every client, so Settings shows a rejected file without a refresh.
fn start_config_reload(state: &Arc<DaemonState>) {
    let Some(loaded) = crate::platform::config_watch::take_startup_file() else {
        return;
    };
    tracing::info!(path = %loaded.path.display(), kind = loaded.config.daemon.kind.as_str(), "configuration loaded");
    for warning in &loaded.warnings {
        tracing::warn!(%warning, "configuration warning");
    }
    let runtime = Arc::new(crate::platform::config_watch::ConfigRuntime::new(loaded));
    let pushing = Arc::clone(state);
    runtime.on_change(Box::new(move |status| {
        pushing.broadcast(DaemonMsg::ConfigChanged {
            status: Some(status.clone()),
        });
    }));
    state.set_config(Arc::clone(&runtime));
    // The task lives as long as the runtime does.
    drop(runtime.spawn(crate::platform::config_watch::WatchMode::Full));
}

/// Adopt the authentication token, if this daemon was started with one (feature 027, research R1).
///
/// The path comes from the configuration file (`auth.client_token_file`) because the container is
/// what supplies it: the runtime bind-mounts the host's `0600` token file there, and the delivered
/// file names it. A daemon started without it is the host-process placement, which authenticates by the
/// `0700` directory guarding its socket and needs no token.
///
/// A token path that is set but unreadable is **fatal**. Falling back to accepting everyone would
/// turn a misconfigured mount into an open port, silently, inside the feature whose purpose is
/// containment.
fn adopt_auth_token(state: &DaemonState) -> io::Result<()> {
    let Some(path) = crate::platform::settings::current().token_file.clone() else {
        return Ok(());
    };
    state.set_auth_token(&path).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!(
                "the authentication token file {} (`auth.client_token_file`) could not be read: {e}",
                path.display(),
            ),
        )
    })?;
    tracing::info!("handshake authentication is enabled");
    Ok(())
}

/// Serves the `[[projects]]` of the configuration (#1534, FR-014). In the background, since a
/// clone can take long and the accept loop must not wait for it; each project reaches the clients
/// as soon as it is served.
fn serve_configured_projects(state: &Arc<DaemonState>) {
    let settings = crate::platform::settings::current();
    if settings.projects.is_empty() {
        return;
    }
    let state = Arc::clone(state);
    tokio::spawn(async move {
        for project in settings.projects.clone() {
            let (serving, root) = (Arc::clone(&state), settings.clone_root.clone());
            let target = project.clone();
            let done = tokio::task::spawn_blocking(move || {
                serving.serve_configured_project(&target, root.as_deref())
            })
            .await;
            match done {
                Ok(Ok(())) => refresh_worktrees_and_broadcast(&state, project.path).await,
                Ok(Err(e)) => tracing::warn!(error = %e, "a configured project was not served"),
                Err(e) => tracing::warn!(error = %e, "serving a configured project failed"),
            }
        }
    });
}

/// Run the daemon: resolve the endpoint, acquire it as the single instance, then accept.
///
/// One bind path, deliberately. Feature 028 removed the socket-activation branch that used to come
/// first (lifecycle contract §1.3): the application is the only thing that starts a service, so a
/// listener handed to us on fd 3 by a service manager has no defined behaviour and no way in.
pub async fn run() -> io::Result<()> {
    // Diagnostics first, so even a failed bind is recorded (FR-045).
    let logging = logging::init()?;
    tracing::info!(
        build = %daemon_build(),
        sink = ?logging.sink,
        log_path = ?logging.path,
        "micold-daemon starting"
    );
    crate::platform::settings::log_retired_warnings();
    // A token handed for work a former process ran is gone with that process: only its socket
    // directories can be left (#2126 M5b, FR-009).
    let swept =
        crate::access::task_tokens::sweep(&crate::access::task_tokens::TaskTokens::base_dir());
    if swept > 0 {
        tracing::info!(swept, "removed task token sockets left by the last run");
    }

    // #2126 M9: a daemon outside local mode whose migration step 2 is confirmed keeps no catalog
    // on disk; one upgraded from M8 deletes the files it kept, here, before it reads them.
    let orchestrated = crate::platform::config_watch::peek_startup_file(
        crate::fleet::orchestrator_link::orchestrated,
    )
    .unwrap_or(false);
    // The single-instance claim comes before the data lock: a second daemon of the same endpoint
    // must exit at once, not wait on the lock its twin holds for life (#2309 M2). Clients that dial
    // meanwhile wait on a handshake that times out (`connect::HANDSHAKE_TIMEOUT`) and poll again.
    // Feature 027: inside a container there is no socket to bind and no host to share one with, so
    // the client reaches us over loopback TCP (research R1). Checked first, before the endpoint,
    // because in this placement neither exists: `endpoint::resolve()` would try to create a
    // directory under a home the container has no business having, and fail with a permission
    // error that says nothing about the real cause.
    let claim = match tcp_listen_addr() {
        Some(addr) => {
            let listener = bind_tcp(&addr).await?;
            Claim::Tcp(addr, listener)
        }
        None => {
            let endpoint = endpoint::resolve().inspect_err(|e| {
                tracing::error!(error = %e, "could not resolve the endpoint to bind");
            })?;
            match singleton::acquire(&endpoint).await.inspect_err(|e| {
                // Endpoint bind failure, logged with its reason before it propagates (FR-045).
                tracing::error!(endpoint = %endpoint.socket_path.display(), error = %e, "failed to bind the endpoint");
            })? {
                Acquisition::AlreadyRunning => {
                    tracing::info!(
                        endpoint = %endpoint.socket_path.display(),
                        "another daemon already owns the endpoint; exiting"
                    );
                    return Ok(());
                }
                Acquisition::Bound(bound) => {
                    record_pid(&endpoint);
                    Claim::Socket(endpoint, bound)
                }
            }
        }
    };
    // #2309 (FR-015): a replaced daemon may still be writing for a moment, so an orchestrated
    // daemon reads no state until the old one has let go of its data lock. Held for the process's
    // life.
    let _daemon_lock = match micold_core::platform::paths::data_dir().filter(|_| orchestrated) {
        Some(data) => {
            let path = data.join("daemon.lock");
            Some(
                tokio::task::spawn_blocking(move || {
                    crate::platform::data_lock::DataLock::acquire(&path)
                })
                .await
                .map_err(io::Error::other)??,
            )
        }
        None => None,
    };
    let data_dir = micold_core::platform::paths::data_dir();
    let stateless = data_dir.as_deref().is_some_and(|data| {
        micold_core::trackers::github_tokens::dir().is_some_and(|tokens| {
            crate::fleet::stateless::retire_if_due(data, &tokens, orchestrated)
        })
    });
    let mut catalog = if stateless {
        Catalog::ephemeral()
    } else {
        Catalog::load_default()
    };
    if let (true, Some(data)) = (stateless, &data_dir) {
        catalog.enable_session_records(data);
    }
    // A recovered (corrupt) catalog is surfaced, not swallowed (data-model C4). At `warn`, because
    // that is the floor of the diagnostics ring a client's "recent issues" request reads: at `info`
    // the only record of a reset project list was a line nobody is shown (002 BUG-007). A launch
    // normally meets the damaged file first and tells the user itself; this is the daemon starting
    // without one in front of it — a restart while the app stays open, or a kept-running sandbox
    // coming back after a reboot.
    if catalog.load_status() == micold_core::workspaces::store::LoadStatus::Recovered {
        match catalog.recovered_backup() {
            Some(kept) => tracing::warn!(
                kept_as = %kept.display(),
                "the saved project list could not be read; starting with an empty one"
            ),
            None => tracing::warn!(
                "the saved project list could not be read and could not be moved aside; \
                 starting with an empty one"
            ),
        }
    } else {
        tracing::info!(load_status = ?catalog.load_status(), "catalog adopted");
    }
    let state = Arc::new(DaemonState::new(catalog));
    state.enable_respawn_backoff();
    // #2081 (FR-005, FR-013): clones a stopped daemon left are settled before anyone connects.
    state.recover_clones(
        micold_core::platform::paths::data_subdir(crate::workspaces::project_clone::LEDGER_FILE),
        crate::workspaces::repo_clone::configured_root().as_deref(),
    );
    start_config_reload(&state);
    // Hand the diagnostics handle to the shared state so the `LogLocation`/`RecentErrors`/
    // `SetLogLevel` RPCs can serve it (FR-043–046).
    state.set_diagnostics(logging);

    // Feature 041: where terminal histories are saved. In a container the directory is the
    // launcher's to make, so a sandbox created before this feature saves nothing rather than
    // writing into the state mount (R15).
    if let Some(dir) = micold_core::sessions::terminal_history::history_dir() {
        let in_container = !crate::platform::state::image_reference().is_empty();
        state.set_history_store(micold_core::sessions::terminal_history::HistoryStore::new(
            dir,
            !in_container,
        ));
        // Whatever belongs to no session that can still be shown is removed before any session
        // starts (FR-024).
        let sweeping = Arc::clone(&state);
        let _ = tokio::task::spawn_blocking(move || sweeping.sweep_saved_histories()).await;
    }

    // Feature 487: images pasted into sessions are removed with their session. Whatever a crash
    // left behind goes now, before any session starts (FR-014).
    if let Some(dir) = micold_core::platform::paths::data_dir() {
        state.init_env_notice(&dir);
        state.set_pasted_data_dir(dir);
        // #2460 FR-019: each coordinator state area commits its changes again after a restart.
        let watching = Arc::clone(&state);
        let _ = tokio::task::spawn_blocking(move || watching.watch_existing_areas()).await;
    }
    let sweeping = Arc::clone(&state);
    let _ = tokio::task::spawn_blocking(move || sweeping.sweep_pasted_images()).await;

    // Feature 027: a sandboxed daemon requires the token its runtime mounted. Fatal if named and
    // unreadable — see `adopt_auth_token`.
    adopt_auth_token(&state)?;

    // FR-006a/b: sessions that were running when the service last stopped come back as
    // `InterruptedResumable`. The resume sweep (`resume_after_restart`, #2383) relaunches the ones
    // that were running unless `daemon.auto_resume_on_restart` is off; this presents them. Blocking (stats the provider
    // store), so it runs off the async runtime; it completes before the accept loop starts.
    {
        let startup = Arc::clone(&state);
        let marked =
            tokio::task::spawn_blocking(move || startup.present_interrupted_resumable_at_startup())
                .await
                .unwrap_or(0);
        if marked > 0 {
            tracing::info!(
                count = marked,
                "presented interrupted-resumable sessions after restart"
            );
        }
    }

    // FR-008a (BUG-1852): a Named/Derived session whose conversation is confirmed gone is removed,
    // persistently, before any client can list it. Blocking (stats the store).
    {
        let startup = Arc::clone(&state);
        let removed =
            tokio::task::spawn_blocking(move || startup.remove_gone_sessions_at_startup())
                .await
                .unwrap_or(0);
        if removed > 0 {
            tracing::info!(
                count = removed,
                "removed sessions whose conversation is gone"
            );
        }
    }

    // Restart supervision runs on its own timer, independent of any client connection: a session
    // that crashes with no window open is restarted anyway (US4, FR-005).
    // #2763: what an earlier run or a delete outside the app left behind, before anything resumes.
    {
        let startup = Arc::clone(&state);
        let _ = tokio::task::spawn_blocking(move || startup.sweep_removed_worktrees()).await;
    }
    spawn_worktree_sweeper(Arc::clone(&state));
    spawn_supervisor(Arc::clone(&state));
    // #2915: only a pod's daemon is asked for unsaved work before its pod is deleted, so nothing is
    // written to the repositories of a user's own machine.
    if state.in_pod() {
        // #2996: before the link tells its first facts.
        let starts = crate::platform::memory::count_start(&std::env::temp_dir());
        state.memory().started_in_pod(starts);
        let settings = crate::platform::settings::current();
        let config = settings.config_path.as_deref();
        if config.is_some_and(|config| crate::sessions::resume_hold::holds(config, starts)) {
            tracing::info!("another start in this pod: the orchestrator says when to resume");
            state.hold_resume();
        }
        tokio::spawn(crate::workspaces::unsaved_work::keep(Arc::clone(&state)));
    }
    spawn_history_saver(Arc::clone(&state));
    // #2383 (FR-010, FR-011): the sessions that were running resume on their own. Before the
    // sampler, which rewrites `memory-last.json` the sweep compares the `oom_kill` counter against.
    resume_after_restart(Arc::clone(&state)).await;
    spawn_memory_sampler(Arc::clone(&state));
    spawn_plan_usage_feed(Arc::clone(&state));
    tokio::spawn(crate::sessions::claude_state::run(Arc::clone(&state)));
    spawn_mode_reports(Arc::clone(&state));
    spawn_model_answers(Arc::clone(&state));
    spawn_effort_answers(Arc::clone(&state));
    spawn_conversation_reports(Arc::clone(&state));
    spawn_model_reports(Arc::clone(&state));
    spawn_input_driver(Arc::clone(&state));

    // The loopback activity-hook receiver (US2, T045/T046): bind an ephemeral 127.0.0.1 port and
    // record it on the shared state so AI-CLI spawns point `claude`'s lifecycle hooks at it. A bind
    // failure is non-fatal — activity degrades to `Unknown` (H1), never to a wrong signal.
    match hooks::HookReceiver::bind(hooks::default_settings_dir()).await {
        Ok((receiver, listener)) => {
            let tokens = receiver.tokens();
            state.set_hooks(receiver);
            tokio::spawn(hooks::serve(listener, tokens, Arc::clone(&state)));
            tracing::info!("activity-hook receiver listening on loopback");
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not bind the activity-hook receiver; activity will be Unknown");
        }
    }

    // The tool server (feature 034): a loopback MCP endpoint every bound AI session reaches with its
    // own credential. A bind failure is non-fatal — sessions start unbound, each logging why (FR-005).
    match crate::platform::mcp::server::ToolServer::bind(
        crate::platform::mcp::server::default_binding_dir(),
    )
    .await
    {
        Ok((tool_server, listener)) => {
            state.set_tool_server(tool_server);
            tokio::spawn(crate::platform::mcp::server::serve(
                listener,
                Arc::clone(&state),
            ));
            tracing::info!("tool server listening on loopback");
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not bind the tool server; sessions start unbound");
        }
    }

    // The credential relay (#2175 M16): a loopback listener that adds the real credential to each
    // call a session makes to an upstream. A bind failure is non-fatal: sessions start without
    // the relay entries, each logging why.
    match crate::access::mcp_relay::Relay::bind(Arc::clone(state.task_tokens().upstreams())).await {
        Ok((relay, listener)) => {
            let relay = Arc::new(relay);
            state.set_relay(Arc::clone(&relay));
            tokio::spawn(crate::access::mcp_relay::serve(listener, relay));
            tracing::info!("credential relay listening on loopback");
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not bind the credential relay; upstreams are not relayed");
        }
    }

    // #2816: the coordinators' sessions, with their tools (bound above) and before the link, so the
    // orchestrator finds a coordinator's session running rather than starting another.
    let restoring = Arc::clone(&state);
    let areas = tokio::task::spawn_blocking(move || restoring.restore_existing_areas()).await;
    if areas.is_ok_and(|sessions| sessions > 0) {
        // Only a coordinator's daemon has an area, and only a worker's waits here (#2996).
        resume_restored(Arc::clone(&state)).await;
    }

    // The claim (above) is served now that state is restored.
    match claim {
        Claim::Tcp(addr, listener) => serve_tcp(state, &addr, listener).await,
        Claim::Socket(endpoint, bound) => {
            tracing::info!(endpoint = %bound.socket_path().display(), "listening");
            serve_configured_projects(&state);
            // Not awaited: serving clients never waits for the orchestrator (#1725, FR-001).
            let link = crate::fleet::orchestrator_link::spawn_for(&state);
            // `status.json` carries the link's status (FR-012).
            crate::fleet::runtime_status::spawn(
                Arc::clone(&state),
                endpoint.clone(),
                link.as_ref()
                    .map(crate::fleet::orchestrator_link::LinkHandle::watch),
            );
            drop(link);
            serve_interprocess(state, *bound).await
        }
    }
}

/// How often the restart supervisor polls live sessions for exits. Fast enough that a crash-restart
/// feels immediate, cheap enough to be negligible at idle with a handful of sessions (US4).
const SUPERVISION_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

/// Minimum gap between two live-output lines forwarded for the *same* create stage (BUG-009, T123).
/// A submodule fetch emits thousands of lines; the user needs to see it moving, not to read them.
/// Fast enough to read as motion, slow enough that the wire cost is nil.
const PROGRESS_DETAIL_MIN_GAP: std::time::Duration = std::time::Duration::from_millis(400);

/// Spawn the loop that saves the history of running terminals (feature 041, FR-003): every
/// [`SAVER_TICK`], those with new output and a last save 30 s ago. The saving blocks on the disk
/// and on session gates, so it runs on the blocking pool, and the next tick waits for it.
fn spawn_history_saver(state: Arc<DaemonState>) {
    tokio::spawn(async move {
        let mut ticker =
            tokio::time::interval(micold_core::sessions::terminal_history::schedule::SAVER_TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let worker = Arc::clone(&state);
            let _ = tokio::task::spawn_blocking(move || {
                worker.save_due_at(std::time::Instant::now());
            })
            .await;
        }
    });
}

/// The memory source of this host: the daemon's cgroup on Linux, nothing elsewhere.
fn memory_source() -> Box<dyn micold_core::platform::memory::MemorySource> {
    if cfg!(target_os = "linux") {
        Box::new(micold_core::platform::memory::CgroupSource::host())
    } else {
        Box::new(micold_core::platform::memory::NoSource)
    }
}

/// The startup resume sweep (#2383, FR-010): resume what was running, and keep planning for the
/// sessions queued behind the memory gate until none waits.
async fn resume_after_restart(state: Arc<DaemonState>) {
    let held = state.turns_held();
    let config =
        crate::sessions::resume::ResumeConfig::from_settings(&crate::platform::settings::current());
    let source = memory_source();
    let launch = crate::sessions::resume::launch_resume(&state);
    let data_dir = micold_core::platform::paths::data_dir();
    // At once also when the pass has to wait for the orchestrator (#2996): the sampler rewrites what
    // it reads.
    let begun =
        crate::sessions::resume::begin(&state, config, source.as_ref(), data_dir.as_deref());
    let Some(oom_lost) = begun else {
        return;
    };
    let resuming = async move {
        use crate::sessions::resume::first_pass;
        let waiting = first_pass(&state, config, source.as_ref(), oom_lost, &launch).await;
        keep_waiting(state, config, source, waiting);
    };
    if held {
        // Not awaited: the link that brings the answer comes up after it.
        tokio::spawn(resuming);
    } else {
        resuming.await;
    }
}

/// Plan again for the `waiting` sessions that are queued behind the memory gate, if any.
fn keep_waiting(
    state: Arc<DaemonState>,
    config: crate::sessions::resume::ResumeConfig,
    source: Box<dyn micold_core::platform::memory::MemorySource>,
    waiting: usize,
) {
    if waiting > 0 {
        tracing::info!(waiting, "sessions wait for memory before they resume");
        tokio::spawn(crate::sessions::resume::run_waiting(
            state,
            config,
            source,
            micold_core::platform::memory::sample_interval(None),
        ));
    }
}

/// A workspace's worktrees as the link carries them, by path.
fn located(worktrees: Vec<(String, String)>) -> Vec<(String, std::path::PathBuf)> {
    let path = |(label, at): (String, String)| (label, at.into());
    worktrees.into_iter().map(path).collect()
}

/// The resume sweep for sessions restored after the startup one (#2479); those it queues behind the
/// memory gate are left to a loop of its own.
async fn resume_restored(state: Arc<DaemonState>) {
    let config =
        crate::sessions::resume::ResumeConfig::from_settings(&crate::platform::settings::current());
    let source = memory_source();
    let launch = crate::sessions::resume::launch_resume(&state);
    let waiting =
        crate::sessions::resume::after_restore(&state, config, source.as_ref(), &launch).await;
    keep_waiting(state, config, source, waiting);
}

/// Spawn the memory sampler (#2383, FR-012): the daemon's cgroup on Linux, nothing elsewhere,
/// which it reports once as unavailable (FR-014).
fn spawn_memory_sampler(state: Arc<DaemonState>) {
    let sampler = crate::platform::memory::Sampler::new(
        memory_source(),
        state,
        micold_core::platform::paths::data_dir(),
    );
    crate::platform::memory::spawn(
        sampler,
        micold_core::platform::memory::sample_interval(None),
    );
}

/// Spawn the task that hands structured sessions' plan-limit readings to the service (feature
/// 944, research R4). Once per service: a second call finds the feed taken and does nothing.
pub fn spawn_plan_usage_feed(state: Arc<DaemonState>) {
    if let Some(feed) = state.plan_usage_feed().take_receiver() {
        tokio::spawn(crate::sessions::plan_usage::drain(state, feed));
    }
}

/// The answer to a `SessionSwitchKind` (#943 contracts/wire.md): each refusal with its own kind.
fn switch_answer(
    req: u64,
    outcome: Result<(), crate::platform::state::SwitchRefusal>,
) -> DaemonMsg {
    match outcome {
        Ok(()) => ack_or_refused(req, Ok(())),
        Err(refusal) => DaemonMsg::OperationError {
            req,
            kind: refusal.error_kind(),
            message: refusal.to_string(),
            detail: None,
        },
    }
}

/// The answer to a user message `submit_user_message` took or refused (feature 938, FR-008): a
/// refusal names itself in `detail` (BUG-2216); a delivery is written off the connection loop, as the
/// write to the CLI's stdin may block on a full pipe, and answered once written. The text and
/// pictures are never logged.
fn answer_submitted(
    state: &Arc<DaemonState>,
    client: crate::platform::state::ClientId,
    req: u64,
    submitted: Result<
        Option<crate::platform::state::Delivery>,
        micold_core::sessions::structured::UserMessageRefusal,
    >,
) {
    match submitted {
        Err(why) => state.send(client, refused_message(req, &why)),
        Ok(None) => state.send(client, ack_or_refused(req, Ok(()))),
        Ok(Some(delivery)) => {
            let state = Arc::clone(state);
            tokio::task::spawn_blocking(move || {
                let answer = match state.deliver(delivery) {
                    Ok(()) => ack_or_refused(req, Ok(())),
                    Err(err) => DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::IoFailed,
                        message: crate::sessions::structured::UserMessageUndelivered::WriteFailed(
                            err,
                        )
                        .to_string(),
                        detail: None,
                    },
                };
                state.send(client, answer);
            });
        }
    }
}

/// A refused user message: `Refused`, with the refusal's name in `detail` (BUG-2216).
fn refused_message(
    req: u64,
    why: &micold_core::sessions::structured::UserMessageRefusal,
) -> DaemonMsg {
    DaemonMsg::OperationError {
        req,
        kind: ErrorKind::Refused,
        message: why.to_string(),
        detail: Some(why.code().to_owned()),
    }
}

/// Resume `session` (BUG-2216: nothing hosts it, as after a restart of the daemon), then submit
/// `message` to it. The place in the session's gate is taken here, on the connection loop, and the
/// submit runs holding it, so two messages sent back to back keep their order and the second finds
/// the session the first resumed. A start the location's occupancy blocks is refused
/// `start_blocked`, one that fails `not_started`, each with the start's own reason; the session's
/// catalog row shows the failure too, as any failed start's.
fn resume_then_submit(
    state: &Arc<DaemonState>,
    client: crate::platform::state::ClientId,
    req: u64,
    session: micold_core::sessions::session::SessionId,
    message: micold_core::sessions::structured::input::Message,
) {
    let gate = ops::queue_for_gate(state, session);
    state.resume_wait_begins(session);
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let _serialized = gate.await;
        resume_and_submit(&state, client, req, session, message).await;
        state.resume_wait_ends(session);
    });
}

/// [`resume_then_submit`]'s work, holding the session's gate.
async fn resume_and_submit(
    state: &Arc<DaemonState>,
    client: crate::platform::state::ClientId,
    req: u64,
    session: micold_core::sessions::session::SessionId,
    message: micold_core::sessions::structured::input::Message,
) {
    if !state.is_hosted(session) {
        state.begin_start(session);
        state.broadcast_catalog();
        let additional = micold_core::sessions::occupancy::Additional::No;
        if let Err(err) =
            ops::start_holding_gate(state, session, LaunchMode::Resume, additional).await
        {
            let detail = if err.kind() == io::ErrorKind::WouldBlock {
                "start_blocked"
            } else {
                "not_started"
            };
            state.send(client, start_refused(req, detail, err.to_string()));
            return;
        }
    }
    let submitted = state.submit_user_message(client, session, message);
    answer_submitted(state, client, req, submitted);
}

/// A user message refused because its session could not be resumed: `detail` names why.
fn start_refused(req: u64, detail: &str, why: String) -> DaemonMsg {
    DaemonMsg::OperationError {
        req,
        kind: ErrorKind::Refused,
        message: format!("The session did not start, so the message was not sent: {why}"),
        detail: Some(detail.to_owned()),
    }
}

/// `OperationOk` for `req`, or `OperationError` with the refusal's sentence.
fn ack_or_refused(req: u64, outcome: Result<(), String>) -> DaemonMsg {
    match outcome {
        Ok(()) => DaemonMsg::OperationOk {
            req,
            result: OperationResult::Ack,
        },
        Err(message) => DaemonMsg::OperationError {
            req,
            kind: ErrorKind::Refused,
            message,
            detail: None,
        },
    }
}

/// The answer to a `SetSessionEffort` (#1554 contracts/wire.md): `OperationOk`, or an
/// `OperationError` of the refusal's kind.
fn effort_answer(
    req: u64,
    outcome: Result<(), crate::platform::state::EffortRefused>,
) -> DaemonMsg {
    match outcome {
        Ok(()) => ack_or_refused(req, Ok(())),
        Err((kind, message)) => DaemonMsg::OperationError {
            req,
            kind,
            message,
            detail: None,
        },
    }
}

/// Spawn the task that applies the permission modes structured sessions' CLIs report (#942
/// FR-016). Once per service: a second call finds the feed taken and does nothing.
pub fn spawn_mode_reports(state: Arc<DaemonState>) {
    if let Some(mut reports) = state.mode_reports().take_receiver() {
        tokio::spawn(async move {
            while let Some((session, mode, from_init)) = reports.recv().await {
                state.follow_reported_mode(session, mode, from_init);
            }
        });
    }
}

/// Spawn the task that follows the CLIs' answers to deferred model changes (#943 FR-016). Once per
/// service: a second call finds the feed taken and does nothing.
pub fn spawn_model_answers(state: Arc<DaemonState>) {
    if let Some(mut answers) = state.model_answers().take_receiver() {
        tokio::spawn(async move {
            while let Some((session, answer)) = answers.recv().await {
                state.follow_model_answer(session, answer);
            }
        });
    }
}

/// Spawn the task that follows the CLIs' answers to deferred effort changes (#1554 FR-005). Once
/// per service: a second call finds the feed taken and does nothing.
pub fn spawn_effort_answers(state: Arc<DaemonState>) {
    if let Some(mut answers) = state.effort_answers().take_receiver() {
        tokio::spawn(async move {
            while let Some((session, answer)) = answers.recv().await {
                state.follow_effort_answer(session, answer);
            }
        });
    }
}

/// Spawn the task that keeps the conversations structured sessions' CLIs report (#943 FR-005a).
/// Once per service: a second call finds the feed taken and does nothing.
pub fn spawn_conversation_reports(state: Arc<DaemonState>) {
    if let Some(mut reports) = state.conversation_reports().take_receiver() {
        tokio::spawn(async move {
            while let Some((session, handle)) = reports.recv().await {
                let _ = state.follow_reported_conversation(session, handle);
            }
        });
    }
}

/// Spawn the task that keeps the models structured sessions' CLIs report (#2811). Once per service:
/// a second call finds the feed taken and does nothing.
pub fn spawn_model_reports(state: Arc<DaemonState>) {
    if let Some(mut reports) = state.model_reports().take_receiver() {
        tokio::spawn(async move {
            while let Some((session, model)) = reports.recv().await {
                state.follow_reported_model(session, model);
            }
        });
    }
}

/// Spawn the input driver (#941 research R2): the task that, after a structured session's turn
/// ends, delivers the next queued message and tells every window. Once per service: a second call
/// finds the feed taken and does nothing.
pub fn spawn_input_driver(state: Arc<DaemonState>) {
    if let Some(feed) = state.input_feed().take_receiver() {
        tokio::spawn(crate::sessions::input_driver::drive(state, feed));
    }
}

/// Look again, while the daemon runs, for worktrees removed behind its back (#2763).
fn spawn_worktree_sweeper(state: Arc<DaemonState>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(WORKTREE_SWEEP_EVERY);
        tick.tick().await;
        loop {
            tick.tick().await;
            let sweeping = Arc::clone(&state);
            let _ = tokio::task::spawn_blocking(move || sweeping.sweep_removed_worktrees()).await;
        }
    });
}

/// How often the daemon looks for worktrees removed outside it.
const WORKTREE_SWEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Spawn the restart-supervision loop (US4, FR-005). Ticks on `SUPERVISION_INTERVAL`, drives the
/// crash-loop policy for any session whose child exited, and broadcasts `CatalogChanged` when a
/// lifecycle moved. The supervision itself is blocking (PTY spawn / process teardown), so it runs on
/// a blocking thread, never on the async runtime (module invariant).
pub fn spawn_supervisor(state: Arc<DaemonState>) {
    let writer = Arc::clone(&state);
    tokio::spawn(async move {
        // What must not wait for the tick (BUG-2995). A failed write is the tick's to retry.
        let wanted = writer.write_wanted();
        loop {
            wanted.notified().await;
            let writer = Arc::clone(&writer);
            let _ = tokio::task::spawn_blocking(move || writer.persist_attention()).await;
        }
    });
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(SUPERVISION_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            supervisor_tick(&state).await;
        }
    });
}

/// One tick of the supervisor (US4, FR-005): supervise exited sessions, drain terminal signals,
/// broadcast what changed, and write what the tick owes the disk. Public so a test can run one
/// tick and observe what it wrote (feature 039, BUG-567).
pub async fn supervisor_tick(state: &Arc<DaemonState>) {
    let worker = Arc::clone(state);
    // Same blocking hop: the names of running sessions that gave a reason to look again
    // (feature 029, FR-011). The flag bounds it — an idle tick reads nothing.
    let (changed, named) = tokio::task::spawn_blocking(move || {
        // A `location` order's wait past its deadline ends a vacant location's task (#2126 M6,
        // review A round 2 F2): nothing else may remove a session there to run the check.
        worker.expire_location_waits_at(std::time::Instant::now());
        (
            worker.supervise_exited_sessions(),
            worker.recover_live_session_names(),
        )
    })
    .await
    .unwrap_or_default();
    // Drain out-of-band terminal signals (title + spinner-derived activity, US2 T046/T047)
    // on the same cadence. It is lock-only (no blocking I/O), so it runs on the async task.
    let crate::platform::state::DrainedSignals {
        changed: signals_changed,
        names,
        clipboard,
    } = state.drain_signals();
    for (session, content) in clipboard {
        state.broadcast(DaemonMsg::ClipboardStore { session, content });
    }
    if !changed.is_empty() || named > 0 || signals_changed {
        state.broadcast_catalog();
    }
    // The screen first, the record second — then persist the names that changed (feature
    // 029, FR-003). Writing one means rewriting a project's state file, which is blocking
    // I/O and belongs on a blocking thread, not on this 250 ms tick (contract C11); the
    // drain's own debounce is what keeps this to once per re-title rather than once per
    // tick, so the hop is rare. Awaited rather than detached so a slow disk cannot stack
    // up writes behind a tick that keeps firing.
    if !names.is_empty() {
        let writer = Arc::clone(state);
        let _ = tokio::task::spawn_blocking(move || writer.record_observed_names(&names)).await;
    }
    // Attention events counted under the lock (feature 039, FR-008a) are written here for
    // the same reason: blocking I/O, off the async runtime.
    write_unsaved_attention(state).await;
}

/// The supervisor tick's write of attention events counted since the last write (feature 039,
/// FR-008a): one blocking hop, and none when nothing is unsaved.
pub async fn write_unsaved_attention(state: &Arc<DaemonState>) {
    if state.has_unsaved_attention() {
        let writer = Arc::clone(state);
        let _ = tokio::task::spawn_blocking(move || writer.persist_attention()).await;
    }
}

/// Accept loop over the single-instance interprocess listener, ending when the idle window expires.
///
/// `bound` is taken **by value** so that dropping it is the last thing that happens here: it owns
/// the socket file and the `flock`, and that lock is the liveness beacon `singleton::acquire` tests
/// (data-model G5 step 5). Releasing it before the sessions are down would let a client that starts
/// during the unwind bind the endpoint while this daemon still holds process trees — two daemons,
/// one endpoint, which is the failure the singleton exists to prevent.
async fn serve_interprocess(
    state: Arc<DaemonState>,
    bound: singleton::BoundListener,
) -> io::Result<()> {
    use interprocess::local_socket::traits::tokio::Listener as _;
    let idle = idle_watch(Arc::clone(&state));
    tokio::pin!(idle);
    // Created once, outside the loop: a signal that lands between two turns of it is not lost.
    let stop = crate::platform::os::stop_requested();
    tokio::pin!(stop);
    let reason = loop {
        tokio::select! {
            accepted = bound.listener.accept() => {
                let conn = accepted?;
                let state = Arc::clone(&state);
                tokio::spawn(async move {
                    if let Err(e) = serve_connection(state, conn).await {
                        tracing::warn!(error = %e, "connection ended with an error");
                    }
                });
            }
            _ = &mut idle => break StopReason::Idle,
            _ = &mut stop => break StopReason::Requested,
        }
    };

    // Out of the loop: nothing is being accepted any more (G5 step 2). Steps 1, 3 and 4 follow;
    // step 5 is `bound` dropping as this returns, and step 6 is the return itself.
    unwind(&state, reason).await;
    Ok(())
}

/// How often the idle rule is evaluated, at most.
///
/// A ticker rather than one 30-minute sleep, and this is the reason: a timer armed for half an hour
/// across a laptop suspend fires whenever the runtime decides it should, and the rule is written
/// against a suspend-inclusive clock precisely so that suspended time counts (research R3). Waking
/// every 30 s and asking the question again makes the answer prompt after a resume and bounds the
/// overshoot at one tick, which is what SC-004 measures.
///
/// The cap is a maximum, not the interval: a shortened window (tests, [`idle::IDLE_STOP_ENV`]) ticks
/// on a fraction of itself instead, so a 300 ms window is still evaluated several times.
const IDLE_TICK_CAP: std::time::Duration = std::time::Duration::from_secs(30);

/// The idle watch: a future that completes once the window has expired, and never otherwise.
///
/// A future the accept loop `select!`s on rather than a task that signals one, because what has to
/// be atomic is *stopping accepting*: the loop leaves at the moment the rule fires, with no instant
/// in which a client could attach to a daemon that has already decided to go. Nothing is spawned and
/// nothing is signalled, so there is no channel to leak and no "the watcher died" case to reason
/// about — the rule is evaluated by the same task that would otherwise be accepting.
///
/// A `None` window (`MICOLD_IDLE_STOP=off`, the survive-logout sandbox) parks forever on
/// [`std::future::pending`], which is precisely "this daemon has no idle rule": the `select!` arm
/// exists and can never be taken.
fn idle_watch(state: Arc<DaemonState>) -> impl std::future::Future<Output = ()> + Send {
    let configured = idle::configured_window();
    async move {
        let Some(window) = configured else {
            tracing::info!("the idle stop is disabled; this daemon runs until it is asked to stop");
            return std::future::pending().await;
        };
        tracing::info!(window = ?window.window(), "idle stop armed");
        // A quarter of the window, capped at [`IDLE_TICK_CAP`]: 30 s for the real rule (which is
        // what bounds the overshoot at one tick), and a fraction of a shortened one so tests still
        // get several evaluations. The floor only ever applies to a window small enough that a
        // quarter of it would round to nothing.
        let interval = (window.window() / 4)
            .min(IDLE_TICK_CAP)
            .max(IDLE_TICK_FLOOR);
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            if window.expired(&state.presence(), micold_core::platform::clock::now()) {
                return;
            }
        }
    }
}

/// The shortest window the ticker will divide down from, so a misconfigured value cannot produce a
/// zero-length interval (which `tokio::time::interval` panics on).
const IDLE_TICK_FLOOR: std::time::Duration = std::time::Duration::from_millis(40);

/// The ordered unwind (data-model G5 steps 1, 3 and 4; lifecycle contract §3.11).
///
/// The order is the contract, and the reason is what an *interrupted* stop leaves behind. Marking
/// the sessions first means a daemon killed halfway through this leaves records that are true of a
/// daemon that is gone; killing first would leave the daemon briefly describing sessions as
/// `Running` with nothing behind them.
///
/// Dropping the session table is the teardown — `PtySession::Drop` terminates each process tree —
/// so it is blocking, and runs on a blocking thread rather than on the runtime.
pub async fn unwind(state: &Arc<DaemonState>, reason: StopReason) {
    // Step 1: say why, before doing anything. This line is the only record of *which* way out this
    // was; absent it, an idle stop and a crash look identical in the log (data-model G4).
    //
    // The reason is spelled out in words as well as carried in the field, because of who reads it:
    // someone who left work running, came back to a machine where the service is gone, and opened
    // the log to find out what happened (FR-024, contract §6.19). `reason=Idle` answers that only
    // for a reader who knows this enum.
    let why = match reason {
        StopReason::Idle => "stopping: nothing has been connected for the whole idle window",
        StopReason::Requested => "stopping: something asked this service to stop",
    };
    tracing::info!(reason = ?reason, "{why}");

    // 002 BUG-007: the last chance to put a list that only this process still holds back on disk
    // — a launch moved a damaged `projects.json` aside and never connected.
    state.restore_missing_catalog_file();

    // Feature 041, FR-002: every covered running terminal is saved first, while its `Term` is still
    // there and before the endpoint is released, so a service started after this one loads
    // whole files. Bounded, so a stuck disk cannot keep the service from stopping.
    crate::sessions::history::save_all_live(state, crate::sessions::history::STOP_SAVE_BOUND).await;

    let worker = Arc::clone(state);
    let (marked, dropped) = tokio::task::spawn_blocking(move || {
        // Feature 1289 (FR-019): a setup run in progress is recorded interrupted, and its process
        // tree ended, before the catalog is flushed.
        crate::workspaces::setup::interrupt_all(&worker);
        // Feature 039, FR-008a: an `unread` set or cleared since the last supervisor tick is written
        // before the stop, so a session read just before it is not unread again after a restart.
        worker.persist_attention();
        let marked = worker.mark_live_sessions_interrupted(); // step 3
        let dropped = worker.take_live_sessions(); // step 4
        (marked, dropped)
    })
    .await
    .unwrap_or((0, 0));

    // #2309 (FR-007): the session records queued for the writer thread reach the disk before the
    // process ends, off the async threads.
    let flusher = Arc::clone(state);
    let _ = tokio::task::spawn_blocking(move || flusher.flush_session_records()).await;

    tracing::info!(
        sessions_marked = marked,
        sessions_stopped = dropped,
        "sessions handed off as interrupted-resumable"
    );
}

/// Where a connection comes from: the orchestrator-only requests are served only on the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A local socket, the loopback TCP listener or a test.
    Local,
    /// One conn of the orchestrator link. The orchestrator refuses a client's orchestrator-only
    /// request before relaying it, so what arrives here is its own (#2460 M1).
    Link,
}

/// Serve one connection: handshake, register, then route messages until the client hangs up.
///
/// Generic over the stream so the interprocess path, the loopback TCP path and tests share one
/// implementation.
pub async fn serve_connection<S>(state: Arc<DaemonState>, stream: S) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_connection_from(state, stream, Origin::Local).await
}

/// [`serve_connection`] for a connection from `origin`.
pub async fn serve_connection_from<S>(
    state: Arc<DaemonState>,
    stream: S,
    origin: Origin,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut framed = Framed::new(stream, DaemonCodec::new());

    // A launch that met a damaged `projects.json` moved it aside before dialling; the list this
    // daemon still holds goes back on disk (002 BUG-007). Before the handshake, not at `Welcome`:
    // a client of another build is refused below and then replaces this daemon, and one that dies
    // before its `Hello` never gets that far — either way this memory is the list's only copy.
    state.restore_missing_catalog_file();

    // --- Handshake: the first frame must be a Hello, and it must match exactly. ---
    let intro = match framed.next().await {
        Some(Ok(Frame::Control(ClientMsg::Hello {
            protocol_version,
            schema_hash,
            client_build,
            client_instance,
            client_package_version,
            auth_token,
            client_fingerprint,
            require_fingerprint_match,
        }))) => handshake::Introduction {
            protocol_version,
            schema_hash,
            package_version: client_package_version,
            build: client_build,
            instance: client_instance,
            auth_token,
            fingerprint: client_fingerprint,
            require_fingerprint_match,
        },
        Some(Ok(_)) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected Hello as the first frame",
            ))
        }
        Some(Err(e)) => return Err(io::Error::other(e)),
        None => return Ok(()), // hung up before saying hello
    };
    let client_build = intro.build.clone();
    let client_identity = ClientIdentity::new(intro.build.clone(), intro.instance.clone());
    let client_version = intro.protocol_version;
    let client_package_version = intro.package_version.clone();

    if let Err(reason) = handshake::evaluate_introduction(&intro, &state.expectation()) {
        // Identity + versions only — never any session content (FR-047).
        tracing::warn!(
            client_build = %client_build,
            client_version,
            client_package_version = %client_package_version,
            daemon_version = micold_core::platform::protocol::version::PROTOCOL_VERSION,
            daemon_package_version = micold_core::platform::protocol::version::PACKAGE_VERSION,
            "refusing client: contract or build mismatch"
        );
        framed
            .send(Frame::Control(DaemonMsg::Refused { reason }))
            .await
            .map_err(io::Error::other)?;
        return Ok(()); // refused; close without registering.
    }

    // --- Welcome (sent synchronously, so it is unambiguously the first frame the client sees). ---
    let (catalog, settings) = state.welcome_payload();
    let plan_usage = state.welcome_plan_usage();
    framed
        .send(Frame::Control(DaemonMsg::Welcome {
            daemon_build: daemon_build(),
            catalog,
            settings,
            plan_usage,
        }))
        .await
        .map_err(io::Error::other)?;

    // --- Register, split, and run the reader/writer split. ---
    // `client_window` is what makes two windows of one build distinguishable in the log — and the
    // reason it is here rather than only on the wire: the reconnect that BUG-022 is about is
    // invisible in a log that records only the build, because both connections print the same one.
    tracing::info!(
        client_build = %client_build,
        client_window = client_identity.instance.pid,
        "client attached to daemon"
    );
    let (id, mut rx) = state.register(client_identity);
    // The one-time notice of the explicit session environment, until a client acknowledges it
    // (#2175, FR-046).
    if let Some(notice) = state.env_notice_pending() {
        state.send(id, notice);
    }
    // The memory state, once the sampler has taken one (#2383, FR-012).
    if let Some(memory) = state.memory().message() {
        state.send(id, memory);
    }
    // The Claude sign-in state, once a check has ended; before that nothing is sent, so a client
    // that never asks sees no unsolicited message (#1952, FR-005).
    if state.claude_state().current().is_some() {
        state.send(id, state.claude_state().message());
    }
    let (mut sink, mut incoming) = framed.split();

    // Writer task: drain this client's push channel to the wire. The channel already carries fully
    // formed frames — control messages (broadcasts, attach replies, pongs) and pushed grid frames —
    // in one ordered stream, so a grid delta never races ahead of the control it followed.
    // A failed push is the earliest proof the peer is gone, so it is also where the client's
    // attachments are released (FR-025a, BUG-009 T121). The ordinary release is `deregister` when
    // `route` exits below; this one does not wait for whatever `route` is doing on this client's
    // behalf to finish, which is what let a departed client keep refusing its own reconnect.
    let writer_state = Arc::clone(&state);
    let writer = tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if sink.send(frame).await.is_err() {
                writer_state.release_attachments(id);
                break;
            }
        }
    });

    let result = route(&state, id, origin, &mut incoming).await;

    // Cleanup: releasing the client drops its sender, which ends the writer task.
    //
    // Unconditional, and that is what makes the presence count honest (feature 028, T033, lifecycle
    // contract §2.6). `route` has exactly three ways out — `Goodbye`, EOF, and a codec error — and
    // the last two are what a crashed or `SIGKILL`ed client looks like from here. Because this runs
    // after all three rather than on the clean one, a client that vanishes is counted gone as soon
    // as its socket closes, with no keepalive to wait for (research R6).
    tracing::info!(client = id, "client disconnected");
    state.deregister(id);
    let _ = writer.await;
    result
}

/// The per-connection message loop. Every push back to the client goes through the shared state's
/// per-client channel so other connections can reach this one too.
async fn route<St>(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    origin: Origin,
    incoming: &mut St,
) -> io::Result<()>
where
    St: futures_util::Stream<
            Item = Result<Frame<ClientMsg>, micold_core::platform::protocol::codec::CodecError>,
        > + Unpin,
{
    // The grid stream for the session this client is currently viewing (FR-016). At most one runs
    // at a time; changing the viewed session aborts the old stream and starts the new one, and the
    // loop exit below stops it. The task pushes `Frame::Grid` into this client's ordered channel.
    let mut view_stream: Option<tokio::task::JoinHandle<()>> = None;
    // Which session this client asked to view, whether or not it is live yet (BUG-009, T125).
    // `view_stream` alone cannot answer that: a client may ask to view a session whose start is
    // still running, and the stream can only be built once the session exists.
    let mut viewing: Option<micold_core::sessions::session::SessionId> = None;
    // Every finished session start, whoever asked for it (this window, another, or an agent's
    // `create_session`). The loop owns `view_stream` and is the only thing that may touch it, so a
    // start that finishes elsewhere reports here rather than reaching in (BUG-009, T125).
    let mut started_rx = state.subscribe_session_started();
    // Feature 484: the terminals this client asked for with `SetViewedTerminals`, and the running
    // stream of each live one. Independent of `view_stream`, which serves `SetViewedSession`.
    let mut viewed_terminals: Vec<TerminalRef> = Vec::new();
    let mut terminal_streams: TerminalStreams = HashMap::new();
    // #2061: the output log and structured follow streams this connection opened, one per session.
    let mut log_streams: HashMap<
        micold_core::sessions::session::SessionId,
        tokio::task::JoinHandle<()>,
    > = HashMap::new();
    // #2460 M5: the area restore whose parts this conversation is sending, joined until whole.
    let mut restore_joining = crate::fleet::orchestrator_link::area_parts::Joining::default();

    loop {
        let msg = tokio::select! {
            // Both arms are cancel-safe: `Framed`'s decoder keeps its read buffer across polls, and
            // an unbounded receiver drops nothing on a cancelled `recv`.
            frame = incoming.next() => match frame {
                Some(Ok(Frame::Control(msg))) => msg,
                Some(Ok(Frame::Grid(_))) => continue, // clients never send grid frames
                // A routed envelope belongs to the orchestrator link, not to a plain connection:
                // close it rather than deliver or misread it (#1723 FR-006).
                Some(Ok(Frame::Routed(_))) => {
                    return Err(io::Error::other("routed frame on a plain connection"))
                }
                Some(Err(e)) => return Err(io::Error::other(e)),
                None => break, // EOF
            },
            started = started_rx.recv() => {
                // A session start has concluded. If the client is waiting to view that session,
                // this is the moment its stream can exist. Missed announcements (the receiver
                // lagged) may include it, so a viewed session is rechecked then.
                let concerns_view = match started {
                    Ok(session) => viewing == Some(session),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => viewing.is_some(),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => false,
                };
                if concerns_view {
                    show_single_view(
                        state,
                        id,
                        &mut view_stream,
                        &mut terminal_streams,
                        &mut viewed_terminals,
                        viewing,
                    );
                } else if viewed_terminals.iter().any(|t| matches!(started, Ok(s) if s == t.session) || started.is_err()) {
                    sync_terminal_streams(state, id, &mut terminal_streams, &viewed_terminals);
                }
                continue;
            }
        };
        // #2126 M5a/M5b (FR-008, FR-019): a work order is checked, then run as the worktree create
        // it describes, or as the add-by-URL it asks for; its token is held only for that work.
        // The guard ends the order's task on every way out of this iteration, the spawned create
        // included, unless a session keeps it (review A F3).
        let (msg, mut task_end) = match msg {
            ClientMsg::WorkOrder {
                req,
                project,
                order,
            } => match crate::coordination::work_orders::accept(
                state,
                id,
                req,
                &project,
                *order,
                // Read now: a token change read after it wins over its token (#2780).
                state.task_tokens().stamp(),
            )
            .await
            {
                Some(accepted) => accepted,
                None => continue,
            },
            other => (other, crate::coordination::work_orders::TaskEnd::default()),
        };

        match msg {
            ClientMsg::Ping { nonce } => state.send(id, DaemonMsg::Pong { nonce }),
            // #2126 M5b (FR-009, FR-010): the orchestrator replaces, revokes or ends a holding.
            ClientMsg::TokenUpdate {
                token_name,
                value,
                task_ids,
            } => state.update_token(&token_name, &value, &task_ids),
            ClientMsg::TokenRevoke {
                token_name,
                task_ids,
            } => state.task_tokens().revoke(&token_name, &task_ids),
            // #2175 M16: the orchestrator replaces or revokes an upstream credential.
            ClientMsg::UpstreamUpdate {
                upstream_name,
                value,
                task_ids,
            } => state
                .task_tokens()
                .upstreams()
                .update(&upstream_name, &value, &task_ids),
            ClientMsg::UpstreamRevoke {
                upstream_name,
                task_ids,
            } => state
                .task_tokens()
                .upstreams()
                .revoke(&upstream_name, &task_ids),
            ClientMsg::EndTask { task_id } => state.end_task_asked(&task_id),
            ClientMsg::EnvNoticeAck => state.acknowledge_env_notice(),
            // The answer carries `None` before the first sample, as "unavailable" (#2383).
            ClientMsg::MemoryRequest => state.send(
                id,
                state
                    .memory()
                    .message()
                    .unwrap_or(DaemonMsg::Memory { snapshot: None }),
            ),
            // Runs the check now, joining one in flight; its report goes to every client, the
            // asker included (#1952, FR-011).
            ClientMsg::ClaudeStateRefresh => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    state.check_claude_state().await;
                });
            }
            // The first answer to an agent's destructive request decides (feature 034, FR-014).
            ClientMsg::ConfirmationAnswer { id: prompt, allow } => {
                state.answer_confirmation(prompt, allow)
            }
            // The first decision on a structured session's permission request wins (#942 FR-010);
            // any other is refused with the reason (FR-012). Its message, note and answers are
            // never logged.
            ClientMsg::PermissionDecision {
                req,
                session,
                id: prompt,
                choice,
            } => {
                match state.decide_prompt(session, prompt, &choice) {
                    // An approved plan sets the mode first, which waits on the CLI (R7): off the
                    // connection loop.
                    Ok(decided) if decided.plan.is_some() => {
                        let state = Arc::clone(state);
                        tokio::spawn(async move {
                            let set = state.finish_plan_approval(session, decided).await;
                            state.send(id, ack_or_refused(req, set));
                        });
                    }
                    Ok(_) => state.send(id, ack_or_refused(req, Ok(()))),
                    Err(refusal) => state.send(id, ack_or_refused(req, Err(refusal.to_string()))),
                }
            }
            // A running session's CLI is asked and may take up to 10 s to answer (FR-017): off
            // the connection loop.
            ClientMsg::SetPermissionMode { req, session, mode } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let set = state.set_permission_mode(session, mode).await;
                    state.send(id, ack_or_refused(req, set));
                });
            }
            // An idle running session's CLI is asked here, so picks reach it in the order sent; its
            // answer (up to 10 s) is waited for off the connection loop (#943 FR-015).
            ClientMsg::SetSessionModel {
                req,
                session,
                model,
            } => match state.pick_model(session, model) {
                crate::platform::state::ModelPick::Answered(result) => {
                    state.send(id, ack_or_refused(req, result))
                }
                crate::platform::state::ModelPick::Asked(asked) => {
                    let state = Arc::clone(state);
                    tokio::spawn(async move {
                        let picked = state.finish_model_pick(asked).await;
                        state.send(id, ack_or_refused(req, picked));
                    });
                }
            },
            // #1554 R5: as `SetSessionModel`; a stopped session's note reads a saved history, off
            // the connection loop.
            ClientMsg::SetSessionEffort {
                req,
                session,
                effort,
            } => match state.pick_effort(session, effort) {
                crate::platform::state::EffortPick::Answered(result) => {
                    state.send(id, effort_answer(req, result))
                }
                crate::platform::state::EffortPick::Stored => {
                    let state = Arc::clone(state);
                    tokio::spawn(async move {
                        let noted = Arc::clone(&state);
                        let _ =
                            tokio::task::spawn_blocking(move || noted.note_effort_changed(session))
                                .await;
                        state.send(id, effort_answer(req, Ok(())));
                    });
                }
                crate::platform::state::EffortPick::Asked(asked) => {
                    let state = Arc::clone(state);
                    tokio::spawn(async move {
                        let picked = state.finish_effort_pick(asked).await;
                        state.send(id, effort_answer(req, picked));
                    });
                }
            },
            // #943 R8: begun here, in the order of this window's requests, so a message it sends
            // next is queued on hold; ending and starting the processes runs off this loop.
            ClientMsg::SessionSwitchKind {
                req,
                session,
                to,
                command,
                confirmed,
            } => match state.begin_switch(session, to, command, confirmed) {
                crate::platform::state::KindSwitch::Answered(answered) => {
                    state.send(id, switch_answer(req, answered))
                }
                crate::platform::state::KindSwitch::Begun(begun) => {
                    let state = Arc::clone(state);
                    tokio::spawn(async move {
                        ops::switch_kind(&state, begun).await;
                        state.send(id, switch_answer(req, Ok(())));
                    });
                }
            },
            ClientMsg::PermissionInput {
                req,
                session,
                id: prompt,
            } => {
                let answer = match state.prompt_input(session, prompt) {
                    Ok(text) => DaemonMsg::PermissionInputText { req, text },
                    Err(refusal) => DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::Refused,
                        message: refusal.to_string(),
                        detail: None,
                    },
                };
                state.send(id, answer)
            }
            // #1727: the orchestrator asks this daemon to serve a call of another daemon's agent.
            // Served off the connection loop; the answer goes back on this conversation.
            ClientMsg::PeerServe {
                req,
                caller_daemon,
                identity,
                call,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let result = crate::platform::mcp::peer_serve::serve(
                        Arc::clone(&state),
                        caller_daemon,
                        identity,
                        call,
                    )
                    .await;
                    state.send(id, DaemonMsg::PeerServed { req, result });
                });
            }
            ClientMsg::Goodbye => break,
            // Every session reads it when a program asks for its colours (`006` FR-003a, BUG-007).
            ClientMsg::TerminalColorScheme { scheme } => state.terminal_colors().set(scheme),
            // Not an operation: no `req`, no reply, and no attachment is needed (feature 039,
            // W1.5, W1.6).
            ClientMsg::WindowView { focused, in_view } => {
                state.set_window_view(id, WindowView { focused, in_view })
            }
            // Not an operation either; it needs no attachment (W1.4–W1.6).
            ClientMsg::AttentionClaim { session, seq } => state.claim_attention(id, session, seq),
            // Forwarded to one window, unchecked; no reply and no attachment needed (W3).
            ClientMsg::SessionReveal {
                project,
                session,
                activation,
            } => state.reveal_session(id, project, session, activation),
            // #1732 R9: a one-shot read of a structured session's history. It needs no
            // attachment and takes none, so a window holding the project is never displaced; the
            // saved history is read off the connection loop.
            ClientMsg::ReadStructuredEvents {
                project,
                session,
                follow: true,
            } => {
                if let Some(old) = log_streams.remove(&session) {
                    old.abort();
                }
                if let Some(handle) = follow_events(state, id, project, session) {
                    log_streams.insert(session, handle);
                }
            }
            ClientMsg::ReadStructuredEvents {
                project,
                session,
                follow: false,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let read = {
                        let state = Arc::clone(&state);
                        tokio::task::spawn_blocking(move || {
                            state.structured_read(&project, session)
                        })
                        .await
                    };
                    match read {
                        Ok(Ok(stream)) => {
                            let (omitted, history) = stream.map_or((0, Vec::new()), |s| {
                                let (omitted, history, _live) = s.subscribe();
                                (omitted, history)
                            });
                            for (i, events) in
                                crate::sessions::structured::history_messages(session, history)
                                    .into_iter()
                                    .enumerate()
                            {
                                state.send(
                                    id,
                                    DaemonMsg::StructuredEvents {
                                        session,
                                        omitted: if i == 0 { omitted } else { 0 },
                                        events,
                                        live: false,
                                    },
                                );
                            }
                        }
                        Ok(Err(reason)) => {
                            state.send(id, DaemonMsg::StructuredEventsRefused { session, reason })
                        }
                        Err(e) => {
                            // Answer anyway, so the client is not left waiting on a read that died.
                            tracing::warn!(error = %e, "a structured read task failed");
                            state.send(
                                id,
                                DaemonMsg::StructuredEventsRefused {
                                    session,
                                    reason: StructuredReadRefusal::NotFound,
                                },
                            );
                        }
                    }
                });
            }
            ClientMsg::Attach { project, force } => {
                match state.attach(id, project.clone(), force) {
                    Ok(_sessions) => {
                        tracing::info!(client = id, project = %project.display(), force, "project attached");
                        // Prune this project's empty sessions now that it has an attached observer
                        // (FR-007a, T056) — before building the `Attached` list so a just-pruned
                        // phantom never flashes in the sidebar.
                        prune_empty_off_runtime(state, &project).await;
                        state.send(
                            id,
                            DaemonMsg::Attached {
                                project: project.clone(),
                                sessions: state.sessions_for(&project),
                            },
                        );
                        // Feature 1289 (FR-018): each location's last setup run, right after
                        // `Attached`, so a window that was away sees where setup got to.
                        for msg in state.setup_on_attach(&project) {
                            state.send(id, msg);
                        }
                        // Feature 483: the project's run groups, once, right after `Attached`.
                        // The first read of the file may clean up after an interrupted create (git, disk),
                        // so it runs off the connection loop.
                        let groups = {
                            let (state, project) = (Arc::clone(state), project.clone());
                            tokio::task::spawn_blocking(move || {
                                state.run_groups_on_attach(&project)
                            })
                            .await
                        };
                        match groups {
                            Ok(groups) => state.send(id, groups),
                            Err(err) => {
                                tracing::warn!(%err, "the run groups were not read on attach");
                            }
                        }
                        // Feature 482: the project's stored comments, one push per entry.
                        for msg in state.review_pushes_on_attach(&project) {
                            state.send(id, msg);
                        }
                        // Discover this project's worktrees from git now that a client is looking at
                        // it, then the sessions its CLIs recorded there that we have no record of
                        // (feature 026, FR-014 — research R15), and send the refreshed catalog to
                        // *this* client only (FR-018, T053). Attach is per-client and exclusive, so
                        // a broadcast would be both wrong (others aren't in this project) and
                        // disruptive to their message stream.
                        //
                        // The order is load-bearing: discovery reads the worktree cache the refresh
                        // just filled, and both must land before the snapshot is built or a
                        // discovered session appears only on the *next* open.
                        refresh_worktrees_and_send(state, id, project).await;
                    }
                    Err(reason) => {
                        tracing::info!(client = id, project = %project.display(), "attach refused: project busy");
                        state.send(id, DaemonMsg::Refused { reason })
                    }
                }
            }
            ClientMsg::Detach { project } => {
                tracing::info!(client = id, project = %project.display(), "project detached");
                state.detach(id, &project);
            }
            // --- AI CLIs (feature 027, FR-023c; feature 029 BUG-001, FR-003b) ---
            //
            // Answered *here*, in the service, because here is where sessions run. Under sandboxed
            // placement this process is inside the container and reads the image's environment —
            // the question FR-023c asks and the one the client cannot ask for itself. Under host
            // placement it reads the host's, and the same code path gives the right answer for the
            // same reason.
            //
            // *Which* environment: the one a session in `cwd` would be spawned with (FR-003b), not
            // this process's own. A service started from a graphical login has the login `PATH`, which
            // lacks a version manager's directories; its sessions get them from the
            // environment-include script. `None` (Settings) is answered for the home directory.
            //
            // Recomputed per request rather than cached at boot: the client only asks when a choice
            // is offered, and research R11's rule is that this answer is never stored. What *is*
            // cached is the resolved environment, in the per-directory cache spawns already use.
            // The answer carries that environment's state too (037, contract A2), read from the
            // same cache entry, so the reason for a missing CLI costs no run of the script.
            //
            // Resolving it can run the script for up to its timeout, so it runs on the blocking
            // pool and the whole answer is *spawned*, never awaited here: this loop is where the
            // client's `Ping` is answered (BUG-009, above), and a slow script must not silence it.
            ClientMsg::AiCliAvailabilityRequest { req, cwd } => {
                let task_state = Arc::clone(state);
                tokio::spawn(async move {
                    let resolver = Arc::clone(&task_state);
                    let (available, env) = tokio::task::spawn_blocking(move || {
                        let home =
                            || directories::UserDirs::new().map(|d| d.home_dir().to_path_buf());
                        resolver.availability_for(cwd.or_else(home).as_deref())
                    })
                    .await
                    .unwrap_or_else(|_| task_state.availability_for(None));
                    // `info`: the capture scenes wait for this line, and the log filter can no longer be
                    // set through the environment (#1537).
                    tracing::info!(
                        client = id,
                        ?available,
                        ?env,
                        "AI CLI availability reported"
                    );
                    task_state.send(
                        id,
                        DaemonMsg::AiCliAvailability {
                            req,
                            available,
                            env,
                        },
                    );
                });
            }

            // --- Diagnostics (US6/Phase 10, FR-043–046) ---
            ClientMsg::LogLocationRequest { req } => {
                let (path, sink) = state
                    .diagnostics()
                    .map(|d| (d.path.clone(), d.sink))
                    .unwrap_or((None, LogSink::Stderr));
                state.send(id, DaemonMsg::LogLocation { req, path, sink });
            }
            ClientMsg::ConfigRequest { req } => {
                state.send(
                    id,
                    DaemonMsg::Config {
                        req,
                        status: state.config_status(),
                    },
                );
            }
            ClientMsg::RecentErrorsRequest { req, limit } => {
                let entries = state
                    .diagnostics()
                    .map(|d| d.recent_errors(limit as usize))
                    .unwrap_or_default();
                state.send(id, DaemonMsg::RecentErrors { req, entries });
            }
            ClientMsg::SetLogLevel { req, directives } => match state.diagnostics() {
                Some(d) => match d.set_directives(&directives) {
                    Ok(()) => {
                        // The directives are operator-supplied config, never terminal content (FR-047).
                        tracing::info!(%directives, "log level changed");
                        send_ack(state, id, req);
                    }
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::InvalidInput,
                            message: "invalid log directives".into(),
                            detail: Some(e),
                        },
                    ),
                },
                None => state.send(
                    id,
                    DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::Internal,
                        message: "diagnostics are not available".into(),
                        detail: None,
                    },
                ),
            },
            ClientMsg::SessionInput {
                session,
                serial,
                bytes,
                process,
            } => {
                if !refuse_terminal_request(state, id, session, process, RefusedRequest::Input) {
                    state.session_input_to(session, serial, &bytes, process);
                }
            }
            ClientMsg::SessionStart {
                session,
                allow_additional_session,
            } => {
                // Bringing an existing durable session back is a resume.
                //
                // Spawned, not run here (BUG-009 T125, FR-026a): `start_session` resolves the
                // user's environment-include script, which is a subprocess with a timeout the user
                // can set to 60 s, and it used to run *directly on this loop* — so a version
                // manager waiting on the network silenced the connection well past the client's 9 s
                // liveness deadline. `begin_start` holds any input typed meanwhile so nothing is
                // lost to the gap it opens (protocol.md §7).
                let additional = allow_additional_session.into();
                if !refuse_blocked_start(state, session, additional) {
                    state.begin_start(session);
                    spawn_session_start(state, session, LaunchMode::Resume, additional, None, None);
                }
            }
            ClientMsg::SessionSetMain { id } => {
                // Fire-and-forget (FR-021): the catalog update is the answer. A no-op for an
                // unknown, archived or already-main id.
                state.set_main(id);
            }
            ClientMsg::SessionDismissLostToOom { session } => {
                // Fire-and-forget: the catalog update is the answer (#2383, FR-011).
                state.dismiss_lost_to_oom(session);
            }
            ClientMsg::SessionRestart {
                session,
                allow_additional_session,
            } => {
                // The user's manual restart of the AI CLI (011 FR-007(b), BUG-442): exactly the
                // start above, after dropping the session's directory from the environment-include
                // cache so the relaunch re-sources the script. A plain `SessionStart` stays cached.
                let additional = allow_additional_session.into();
                if !refuse_blocked_start(state, session, additional) {
                    state.forget_session_env(session);
                    state.begin_start(session);
                    spawn_session_start(state, session, LaunchMode::Resume, additional, None, None);
                }
            }
            // Feature 938 (FR-008), 941 (R2): the message is delivered or queued here, in arrival
            // order, so of two messages the first is delivered and the second queued (FR-032);
            // the write to the CLI's stdin may block on a full pipe, so it runs off the connection
            // loop. The text and pictures are never logged.
            ClientMsg::SessionUserMessage {
                req,
                session,
                text,
                images,
            } => {
                if let Err(why) =
                    micold_core::sessions::structured::attachment::check_images(&images)
                {
                    state.send(id, ack_or_refused(req, Err(why.to_string())));
                } else {
                    let message =
                        micold_core::sessions::structured::input::Message { text, images };
                    // Behind a message still waiting for its session's resume, never ahead of it.
                    if state.resume_waiting(session) {
                        resume_then_submit(state, id, req, session, message);
                    } else {
                        match state.submit_user_message(id, session, message.clone()) {
                            // BUG-2216: a session no process hosts, as every one after a restart
                            // of the daemon, is resumed by the message, which then goes to it.
                            Err(
                                micold_core::sessions::structured::UserMessageRefusal::NotRunning,
                            ) if state.resumes_on_message(session) => {
                                resume_then_submit(state, id, req, session, message);
                            }
                            submitted => answer_submitted(state, id, req, submitted),
                        }
                    }
                }
            }
            // Feature 941 (FR-020, FR-022): queue edits name their entry; each is answered, and
            // every window is told the queue.
            ClientMsg::QueueEdit {
                req,
                session,
                entry,
                text,
                keep,
            } => {
                let changed = state.edit_queue(session, entry, text, &keep);
                answer_queue_change(
                    state,
                    id,
                    req,
                    changed.map(|((), d)| (OperationResult::Ack, d)),
                );
            }
            ClientMsg::QueueRemove {
                req,
                session,
                entry,
            } => {
                let changed = state.change_queue(session, |input| input.remove(entry));
                answer_queue_change(
                    state,
                    id,
                    req,
                    changed.map(|((), d)| (OperationResult::Ack, d)),
                );
            }
            ClientMsg::QueueTake {
                req,
                session,
                entry,
            } => {
                let changed = state.change_queue(session, |input| input.take(entry));
                let changed = changed.map(|(taken, d)| {
                    let result = OperationResult::Taken {
                        text: taken.text,
                        images: taken.images,
                    };
                    (result, d)
                });
                answer_queue_change(state, id, req, changed);
            }
            ClientMsg::QueueRelease { req, session } => {
                let delivery = state.release_queue(session);
                answer_queue_change(state, id, req, Ok((OperationResult::Ack, delivery)));
            }
            ClientMsg::TurnInterrupt { session, turn } => {
                // Asked in arrival order; written and timed off this connection's task.
                if let Some(pending) = state.ask_interrupt(session, turn) {
                    tokio::spawn(crate::sessions::input_driver::interrupt(
                        Arc::clone(state),
                        pending,
                    ));
                }
            }
            ClientMsg::ScrollbackRequest {
                session,
                req,
                ranges,
            } => {
                // Advisory, never an error (protocol.md §6): serve whatever the session's shared
                // framer can from its retained history, resolved against a per-response palette.
                // A structured session's AI process has no terminal: refused (feature 938).
                if !refuse_terminal_request(state, id, session, None, RefusedRequest::Scrollback) {
                    if let (Some(pty), Some(framer)) =
                        (state.live_session(session), state.session_framer(session))
                    {
                        let responses: Vec<DaemonMsg> = {
                            let fr = framer.lock().expect("framer poisoned");
                            let oldest_available = fr.oldest_available();
                            let newest = fr.newest(pty.term());
                            ranges
                                .into_iter()
                                .map(|range| {
                                    // saturating_sub: never let an adversarial reversed/extreme range
                                    // (e.g. start = i64::MIN) overflow the subtraction and panic.
                                    let count =
                                        range.end.0.saturating_sub(range.start.0).max(0) as usize;
                                    let (lines, styles, hyperlinks, more) =
                                        fr.scrollback_range(pty.term(), range.start, count);
                                    DaemonMsg::ScrollbackResponse {
                                        session,
                                        req,
                                        oldest_available,
                                        newest,
                                        lines,
                                        styles,
                                        hyperlinks,
                                        more,
                                    }
                                })
                                .collect()
                        };
                        for resp in responses {
                            state.send(id, resp);
                        }
                    }
                }
            }
            ClientMsg::SessionCreate {
                req,
                project,
                worktree_dir,
                provider,
                allow_additional_session,
                kind,
                permission_mode,
                first_prompt,
                model,
                effort,
            } => {
                let location =
                    crate::coordination::work_orders::location_cwd(&project, &worktree_dir);
                if refuse_not_ready(state, id, req, &project) {
                    // A create turned away settles its `location` order's wait too (review A
                    // round 2 F2): the task must not outlive the orchestrator's `EndTask`.
                    state.location_create_settled(id, &location);
                    continue;
                }
                // The catalog write stays on the loop: it is a small atomic file write, and it is
                // what mints the id every later message refers to. Only the spawn — the slow half
                // — is deferred (BUG-009, T125).
                match state.create_session_in_mode(
                    &project,
                    &worktree_dir,
                    provider,
                    kind,
                    permission_mode,
                    allow_additional_session.into(),
                    state.location_standing(&project, &worktree_dir),
                ) {
                    Ok(session) => {
                        // #1737 M2, #2811: before the launch, so the first prompt runs on them.
                        state.keep_picks(session, &model, &effort);
                        // A brand-new session starts fresh (`claude --session-id`), never `--resume`
                        // against a conversation that does not exist yet.
                        //
                        // The reply rides with the start rather than preceding it, so the client
                        // still learns of the session exactly when it is usable — the ordering it
                        // had when this ran inline. `begin_start` is belt and braces here (the
                        // client cannot type into an id it has not been told yet), kept for one
                        // rule rather than two.
                        state.begin_start(session);
                        spawn_session_start(
                            state,
                            session,
                            LaunchMode::Fresh,
                            // The creation's own check has passed or was waived (FR-002).
                            micold_core::sessions::occupancy::Additional::Yes,
                            Some((id, req, OperationResult::SessionCreated { session })),
                            first_prompt.filter(|p| !p.trim().is_empty()),
                        );
                    }
                    // Feature 776: a location that has a session answers with that session's
                    // name and id, and the catalog is unchanged.
                    Err(crate::platform::catalog::CreateSessionError::Occupied(
                        existing,
                        location,
                    )) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::Refused,
                            message: micold_core::sessions::occupancy::refusal_text(
                                &existing, &location,
                            ),
                            detail: Some(existing.id.0.to_string()),
                        },
                    ),
                    // Feature 938, FR-003: a kind the CLI cannot run is refused, nothing written;
                    // #942, FR-018: so is a terminal session with a permission mode.
                    Err(
                        refusal @ (crate::platform::catalog::CreateSessionError::Kind(_)
                        | crate::platform::catalog::CreateSessionError::Mode(_)),
                    ) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::Refused,
                            message: refusal.to_string(),
                            detail: None,
                        },
                    ),
                    Err(crate::platform::catalog::CreateSessionError::Io(e)) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::IoFailed,
                            message: "failed to create the session".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
                // #2126 M6 (review A F2): a `location` order this client sent for the create waits
                // no more; a location left with no session ends its task.
                state.location_create_settled(id, &location);
            }
            ClientMsg::SetViewedSession { project, session } => {
                state.set_viewed(id, project, session);
                viewing = session;
                // The single view replaces a pane set (feature 484). Not live *yet* is the ordinary
                // case: the client sends `SessionStart` and `SetViewedSession` back to back, and the
                // start no longer completes before this arrives (BUG-009, T125). `viewing` records
                // the intent, and the session-started arm builds the stream when the session exists.
                show_single_view(
                    state,
                    id,
                    &mut view_stream,
                    &mut terminal_streams,
                    &mut viewed_terminals,
                    session,
                );
            }
            // --- Feature 011: shell instances + which process is attached ---
            ClientMsg::SessionAttachProcess { session, process } => {
                let terminal = state.attach_process(session, process);
                // `None` is also a structured primary's answer, which has no terminal to give.
                let events = state.attached_process(session) == Some(process)
                    && state.refuses_terminal_request(session, Some(process));
                if terminal.is_none() && !events {
                    // The client asked to display a process the daemon does not have, so the two
                    // now disagree about what is attached — the client will show its new mode while
                    // the pane keeps streaming whatever it streamed before (FR-007). Silently
                    // ignoring this is what let a Regular Terminal toggle do nothing at all with no
                    // trace anywhere (BUG-001, feature 010-regular-terminal-mode).
                    //
                    // A session not hosted yet is no disagreement: a window that shows a session
                    // names its process right after the start, before the start has spawned
                    // anything (#1934), and the process the start brings up is the attached one.
                    if state.session_has_process(session) {
                        tracing::warn!(
                            session = %session.0,
                            ?process,
                            "attach requested for a process the session does not have"
                        );
                    }
                } else if viewing == Some(session) {
                    // A structured primary has no terminal: its events stream instead (BUG-1256).
                    show_single_view(
                        state,
                        id,
                        &mut view_stream,
                        &mut terminal_streams,
                        &mut viewed_terminals,
                        Some(session),
                    );
                } else if let Some((pty, framer)) = terminal {
                    restart_view(state, id, &mut view_stream, process, pty, framer);
                }
            }
            ClientMsg::SessionOpenShell { session, instance } => {
                match state.open_shell(session, instance) {
                    // The request is fire-and-forget, and the client has already switched to the
                    // instance and asked to attach it. Without this reply the refusal reached only
                    // the log and the Terminal toggle did nothing on screen (FR-006c, BUG-592).
                    Err(err) => {
                        tracing::warn!(session = %session.0, instance = instance.0, %err, "open shell failed");
                        state.send(
                            id,
                            DaemonMsg::ShellOpenFailed {
                                session,
                                instance,
                                reason: crate::sessions::supervisor::shell_open_failure(&err),
                            },
                        );
                    }
                    Ok(()) => {
                        tracing::info!(session = %session.0, instance = instance.0, "shell instance opened");
                        // The set of live shell instances just changed, so say so (`012` FR-008,
                        // BUG-003). Publishing `live_shells` in the snapshot is not enough on its
                        // own: nothing else broadcasts on this path, so without this the client
                        // holds the instance at `Starting` until some unrelated change happens to
                        // push a snapshot — which is exactly what the visual pass found.
                        state.broadcast_catalog();
                    }
                }
            }
            ClientMsg::SessionCloseShell { session, instance } => {
                let was_attached =
                    state.attached_process(session) == Some(SessionProcess::Shell(instance));
                let reattached = state.close_shell(session, instance);
                if was_attached && viewing == Some(session) {
                    // Back on the primary, which for a structured session is its events (BUG-1256).
                    show_single_view(
                        state,
                        id,
                        &mut view_stream,
                        &mut terminal_streams,
                        &mut viewed_terminals,
                        Some(session),
                    );
                } else if let Some((pty, framer)) = reattached {
                    restart_view(
                        state,
                        id,
                        &mut view_stream,
                        SessionProcess::Primary,
                        pty,
                        framer,
                    );
                }
                // Closed or not (the id may name nothing), the live set may have changed.
                state.broadcast_catalog();
            }
            ClientMsg::SessionRestartShell { session, instance } => {
                // A manual restart re-sources the session's directory (011 FR-007(b), BUG-442);
                // `SessionOpenShell` stays cached.
                state.forget_session_env(session);
                // Asked before `close_shell`, whose answer is `None` for a structured session's
                // primary even when it reattached to it (BUG-1256).
                let was_attached =
                    state.attached_process(session) == Some(SessionProcess::Shell(instance));
                let reattached_primary = state.close_shell(session, instance);
                match state.open_shell(session, instance) {
                    Ok(()) if was_attached => {
                        // It was attached: re-attach the fresh instance so view + input follow it.
                        let terminal =
                            state.attach_process(session, SessionProcess::Shell(instance));
                        if viewing == Some(session) {
                            show_single_view(
                                state,
                                id,
                                &mut view_stream,
                                &mut terminal_streams,
                                &mut viewed_terminals,
                                Some(session),
                            );
                        } else if let Some((pty, framer)) = terminal {
                            restart_view(
                                state,
                                id,
                                &mut view_stream,
                                SessionProcess::Shell(instance),
                                pty,
                                framer,
                            );
                        }
                    }
                    Ok(()) => {}
                    Err(err) => {
                        tracing::warn!(session = %session.0, instance = instance.0, %err, "restart shell failed");
                        // Tell the client, which still holds the instance (BUG-592).
                        state.send(
                            id,
                            DaemonMsg::ShellOpenFailed {
                                session,
                                instance,
                                reason: crate::sessions::supervisor::shell_open_failure(&err),
                            },
                        );
                        // Respawn failed: fall back to the primary `close_shell` reattached to, so
                        // the view stream and input routing agree (both on Primary) instead of the
                        // view showing the dead shell while input goes to Primary.
                        if was_attached && viewing == Some(session) {
                            show_single_view(
                                state,
                                id,
                                &mut view_stream,
                                &mut terminal_streams,
                                &mut viewed_terminals,
                                Some(session),
                            );
                        } else if let Some((pty, framer)) = reattached_primary {
                            restart_view(
                                state,
                                id,
                                &mut view_stream,
                                SessionProcess::Primary,
                                pty,
                                framer,
                            );
                        }
                    }
                }
                // A restart is a death and a birth; both change the live set (`012` BUG-003).
                state.broadcast_catalog();
            }
            ClientMsg::SessionResize {
                session,
                cols,
                rows,
                process,
            } => {
                // `None` resizes every process (`resize_terminal`), the session's shell instances
                // included, so it is not addressed to the AI process: only a `Some` is refused.
                if process.is_none()
                    || !refuse_terminal_request(state, id, session, process, RefusedRequest::Resize)
                {
                    state.resize_terminal(session, process, cols, rows);
                }
            }
            // Feature 484: exactly the named terminals stream to this client, replacing the last
            // set. The first is the project's foreground session; it is also the attached process
            // of its session, so an input without a `process` keeps landing where it always did.
            ClientMsg::SetViewedTerminals { project, terminals } => {
                let wanted: Vec<TerminalRef> = terminals.into_iter().take(MAX_VIEWED).collect();
                state.set_viewed(id, project, wanted.first().map(|t| t.session));
                if let Some(first) = wanted.first() {
                    let _ = state.attach_process(first.session, first.process);
                }
                // A set replaces the single view of `SetViewedSession`.
                if let Some(prev) = view_stream.take() {
                    prev.abort();
                }
                viewing = None;
                viewed_terminals = wanted;
                sync_terminal_streams(state, id, &mut terminal_streams, &viewed_terminals);
            }
            // Feature 484 (FR-013): the daemon is the store's single writer.
            ClientMsg::SetPaneLayout { project, layout } => {
                state.set_pane_layout(&project, layout.as_deref());
            }
            // Feature 034 (FR-009): the stop an agent's `stop_session` performs, so the two agree:
            // processes end, the record is `Idle`, and every window is told.
            //
            // The stop runs on a task of its own, under the session's gate, which it queues for
            // here, in order with the window's next message (a start that follows waits for it).
            // Not on this loop: ending the processes and carrying the history can wait up to
            // `TEARDOWN_WAIT` for a process that holds its terminal open (041, R4), and this loop
            // answers the window's `Ping`.
            ClientMsg::SessionStop { session } => {
                drop(ops::stop_session(state, session));
            }
            ClientMsg::SessionKill { session } => {
                // Stop the session's processes and drop it from the live registry (kill happens
                // outside the state lock inside remove_session). TODO(T053): archive the durable
                // record so reconciliation can't resurrect it, and broadcast the catalog.
                for pty in state.remove_session(session) {
                    let _ = pty.kill();
                }
            }
            ClientMsg::SessionInterrupt { session } => {
                // Ctrl-C to the attached process — 0x03 to the PTY, never a real signal (§7).
                if !refuse_terminal_request(state, id, session, None, RefusedRequest::Interrupt) {
                    if let Some(pty) = state.live_session(session) {
                        if let Err(err) = pty.write_input(&[0x03]) {
                            tracing::warn!(session = %session.0, %err, "interrupt write failed");
                        }
                    }
                }
            }
            ClientMsg::SettingsSet {
                req,
                scrollback_lines,
                env_include_enabled,
                env_include_script_path,
                env_include_timeout_secs,
                default_ai_cli,
                default_prompt_template,
                pi_activity_component,
                save_terminal_history,
                tool_server_enabled,
                cross_session_access,
                pr_status_enabled,
                worktree_guard_enabled,
                jira_enabled,
                jira_connection,
                github_issues_enabled,
                jira_base_url,
                desktop_notifications,
                notification_kinds,
                long_task_threshold_secs,
                diff_layout,
                plan_usage_enabled,
                plan_usage_warn_percent,
            } => {
                let result = match scrollback_lines {
                    Some(lines) => state.set_scrollback(lines),
                    None => Ok(()),
                }
                .and_then(|()| {
                    if env_include_enabled.is_none()
                        && env_include_script_path.is_none()
                        && env_include_timeout_secs.is_none()
                    {
                        Ok(())
                    } else {
                        state.set_env_include(
                            env_include_enabled,
                            env_include_script_path,
                            env_include_timeout_secs,
                        )
                    }
                })
                .and_then(|()| match default_ai_cli {
                    Some(which) => state.set_default_ai_cli(which),
                    None => Ok(()),
                })
                .and_then(|()| match default_prompt_template {
                    Some(text) => state.set_default_prompt_template(text),
                    None => Ok(()),
                })
                .and_then(|()| match pi_activity_component {
                    Some(on) => state.set_pi_activity_component(on),
                    None => Ok(()),
                })
                .and_then(|()| match save_terminal_history {
                    Some(on) => state.set_save_terminal_history(on),
                    None => Ok(()),
                })
                .and_then(|()| match tool_server_enabled {
                    Some(on) => state.set_tool_server_enabled(on),
                    None => Ok(()),
                })
                .and_then(|()| match cross_session_access {
                    Some(access) => state.set_cross_session_access(access),
                    None => Ok(()),
                })
                .and_then(|()| match pr_status_enabled {
                    Some(on) => state.set_pr_status_enabled(on),
                    None => Ok(()),
                })
                .and_then(|()| match worktree_guard_enabled {
                    Some(on) => state.set_worktree_guard_enabled(on),
                    None => Ok(()),
                })
                .and_then(|()| match jira_enabled {
                    Some(on) => state.set_jira_enabled(on),
                    None => Ok(()),
                })
                .and_then(|()| match &jira_connection {
                    Some(change) => state.set_jira_connection(change),
                    None => Ok(()),
                })
                .and_then(|()| match github_issues_enabled {
                    Some(on) => state.set_github_issues_enabled(on),
                    None => Ok(()),
                })
                .and_then(|()| match &jira_base_url {
                    Some(change) => state.set_jira_base_url(change),
                    None => Ok(()),
                })
                .and_then(|()| match desktop_notifications {
                    Some(on) => state.set_desktop_notifications(on),
                    None => Ok(()),
                })
                .and_then(|()| match notification_kinds {
                    Some(kinds) => state.set_notification_kinds(kinds),
                    None => Ok(()),
                })
                .and_then(|()| match long_task_threshold_secs {
                    Some(secs) => state.set_long_task_threshold_secs(secs),
                    None => Ok(()),
                })
                .and_then(|()| match diff_layout {
                    Some(layout) => state.set_diff_layout(layout),
                    None => Ok(()),
                })
                .and_then(|()| match plan_usage_enabled {
                    Some(on) => state.set_plan_usage_enabled(on),
                    None => Ok(()),
                })
                .and_then(|()| match plan_usage_warn_percent {
                    Some(percent) => state.set_plan_usage_warn_percent(percent),
                    None => Ok(()),
                });
                match result {
                    Ok(()) => state.send(
                        id,
                        DaemonMsg::OperationOk {
                            req,
                            result: micold_core::platform::protocol::messages::OperationResult::Ack,
                        },
                    ),
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: micold_core::platform::protocol::messages::ErrorKind::IoFailed,
                            message: "failed to persist settings".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            // Feature 482: comments are edited and stored under the state lock, pushed to every
            // window, then answered (W5: on disk before `OperationOk`).
            ClientMsg::ReviewEdit {
                req,
                project,
                worktree_dir,
                edit,
            } => match state.review_edit(&project, &worktree_dir, edit) {
                Ok(()) => state.send(
                    id,
                    DaemonMsg::OperationOk {
                        req,
                        result: micold_core::platform::protocol::messages::OperationResult::Ack,
                    },
                ),
                Err(refusal) => state.send(
                    id,
                    DaemonMsg::OperationError {
                        req,
                        kind: refusal.kind,
                        message: refusal.message,
                        detail: None,
                    },
                ),
            },
            // #2061 M5e: a client that has not attached reads an entry's comments and marks.
            ClientMsg::ReviewRead {
                req,
                project,
                worktree_dir,
            } => match state.review_read(&project, &worktree_dir) {
                Ok(result) => state.send(id, DaemonMsg::OperationOk { req, result }),
                Err(refusal) => state.send(
                    id,
                    DaemonMsg::OperationError {
                        req,
                        kind: refusal.kind,
                        message: refusal.message,
                        detail: None,
                    },
                ),
            },
            // Feature 482 (W6–W9): the send waits on a terminal, so it runs off the connection
            // loop and answers when the prompt was typed or refused.
            ClientMsg::ReviewSend {
                req,
                project,
                worktree_dir,
                outdated,
                pr,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer = match state
                        .review_send(&project, &worktree_dir, &outdated, pr.as_ref())
                        .await
                    {
                        Ok(result) => DaemonMsg::OperationOk { req, result },
                        Err(refusal) => DaemonMsg::OperationError {
                            req,
                            kind: refusal.kind,
                            message: refusal.message,
                            detail: None,
                        },
                    };
                    state.send(id, answer);
                });
            }
            // Feature 483 (W1): checked and recorded off the connection loop (the base branch's
            // tip is read from git), answered, pushed, and only then are the runs started.
            ClientMsg::RunGroupCreate {
                req,
                project,
                naming,
                prompt,
                base_branch,
                providers,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let request = crate::coordination::runs::CreateRequest {
                        project: project.clone(),
                        naming,
                        prompt,
                        base_branch,
                        providers,
                    };
                    match crate::coordination::runs::create(&state, request).await {
                        Ok(group) => {
                            state.send(
                                id,
                                DaemonMsg::OperationOk {
                                    req,
                                    result: OperationResult::RunGroupCreated { group: group.id },
                                },
                            );
                            state.broadcast_run_groups(&project);
                            crate::coordination::runs::spawn_runs(&state, &project, &group);
                        }
                        Err(refusal) => state.send(
                            id,
                            DaemonMsg::OperationError {
                                req,
                                kind: refusal.kind,
                                message: refusal.message,
                                detail: None,
                            },
                        ),
                    }
                });
            }
            // Feature 483 (W4): the grouping goes; worktrees, branches and sessions stay.
            ClientMsg::RunGroupDismiss {
                req,
                project,
                group,
            } => match state.dismiss_run_group(&project, group) {
                Ok(()) => {
                    state.send(
                        id,
                        DaemonMsg::OperationOk {
                            req,
                            result: OperationResult::Ack,
                        },
                    );
                    state.broadcast_run_groups(&project);
                }
                Err(refusal) => state.send(
                    id,
                    DaemonMsg::OperationError {
                        req,
                        kind: refusal.kind,
                        message: refusal.message,
                        detail: None,
                    },
                ),
            },
            // Feature 483 (W3): integrate the run's branch into the base branch.
            ClientMsg::RunGroupPick {
                req,
                project,
                group,
                run,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    match crate::workspaces::ops::pick_run(&state, project.clone(), group, run)
                        .await
                    {
                        Ok(integration) => {
                            state.send(
                                id,
                                DaemonMsg::OperationOk {
                                    req,
                                    result: OperationResult::RunPicked {
                                        group,
                                        run,
                                        integration,
                                    },
                                },
                            );
                            state.broadcast_run_groups(&project);
                        }
                        Err(refusal) => state.send(
                            id,
                            DaemonMsg::OperationError {
                                req,
                                kind: refusal.kind,
                                message: refusal.message,
                                detail: None,
                            },
                        ),
                    }
                });
            }
            // #2460 FR-018: the state area's worktree is the runtime's, not the user's.
            ClientMsg::WorktreeCreate { req, project, .. }
            | ClientMsg::WorktreeDelete { req, project, .. }
            | ClientMsg::WorktreeRename { req, project, .. }
            | ClientMsg::WorktreeInclude { req, project, .. }
            | ClientMsg::WorktreeExclude { req, project, .. }
                if refuse_area_project(state, id, req, &project) => {}
            // --- US3: worktree management through the daemon (T053) ---
            ClientMsg::WorktreeCreate {
                req,
                project,
                branch,
                dir_name,
                mode,
                session,
            } => {
                if refuse_not_ready(state, id, req, &project) {
                    continue;
                }
                if !matches!(state.project_repo(&project), Some((_, true))) {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let names = DerivedNames {
                    dir_name: dir_name.clone(),
                    branch,
                };
                // Feature 016 FR-024: stream the stage as the create advances, so the form can
                // name the step being performed. The client owns the wording; only the stage
                // travels. Pushed through the client's own ordered frame channel — a clone of the
                // sender moves into the blocking task, so the git work never touches the state lock
                // and never blocks the runtime. A departed client simply drops the sends. A stage
                // transition always gets a frame; within a stage the live output is forwarded at a
                // fixed rate (BUG-009, T123 — the rule lives in `ProgressThrottle`).
                let progress_tx = state.frame_sender(id);
                let mut throttle = ProgressThrottle::new(PROGRESS_DETAIL_MIN_GAP);
                let progress: ops::ProgressSink = Box::new(move |event: CreateProgressEvent| {
                    let stage = event.stage;
                    let Some(detail) = throttle.admit(event, std::time::Instant::now()) else {
                        return;
                    };
                    if let Some(tx) = &progress_tx {
                        let _ = tx.send(Frame::Control(DaemonMsg::OperationProgress {
                            req,
                            stage,
                            detail,
                        }));
                    }
                });
                // BUG-009 (T120, FR-026a): the whole operation is *spawned*, not awaited here.
                // `spawn_blocking` frees the runtime; it does not free this loop, and this loop is
                // the only place this client's `Ping` is answered. Awaiting inline made a working
                // daemon silent for the length of a submodule fetch, and the client's 9 s liveness
                // deadline reaped it — see `bugs/BUG-009.md`. Every reply below goes through the
                // client's ordered frame channel, which a departed client drops harmlessly.
                let task_state = Arc::clone(state);
                tokio::spawn(async move {
                    let state = &task_state;
                    // Feature 776: a definition makes the worktree and its one session one
                    // operation, so the reply names both, or neither for a missing CLI.
                    let asked = tokio::time::Instant::now();
                    let created = match &session {
                        None => ops::create_unparented_worktree(
                            state,
                            project,
                            names,
                            mode,
                            Some(progress),
                        )
                        .await
                        .map(|_setup| None)
                        .map_err(ops::WorktreeStartFailure::Create),
                        Some(definition) => ops::create_worktree_with_session(
                            state,
                            project,
                            names,
                            mode,
                            Some(progress),
                            ops::StartDefinition {
                                cli: definition.ai_cli,
                                prompt: definition.prompt.as_deref().map(|text| ops::FirstPrompt {
                                    text,
                                    asked,
                                    require_bracketed: false,
                                }),
                                parent: None,
                                parameters: None,
                            },
                        )
                        .await
                        .map(|(session, _prompt, _setup)| Some(session)),
                    };
                    // A session now runs in the worktree: the task lives until `EndTask`.
                    if matches!(created, Ok(Some(_))) {
                        task_end.keep();
                    }
                    drop(task_end);
                    let reply = match created {
                        Ok(session) => DaemonMsg::OperationOk {
                            req,
                            result: OperationResult::WorktreeCreated { dir_name, session },
                        },
                        Err(ops::WorktreeStartFailure::CliUnavailable(why)) => {
                            DaemonMsg::OperationError {
                                req,
                                kind: ErrorKind::Refused,
                                message: why,
                                detail: None,
                            }
                        }
                        Err(ops::WorktreeStartFailure::Link { dir_name, error }) => {
                            link_failed(req, dir_name, &error)
                        }
                        Err(ops::WorktreeStartFailure::TooDeep { dir_name, refusal }) => {
                            DaemonMsg::OperationError {
                                req,
                                kind: ErrorKind::Refused,
                                message: refusal.message(),
                                detail: Some(dir_name),
                            }
                        }
                        Err(ops::WorktreeStartFailure::Session { dir_name, error }) => {
                            DaemonMsg::OperationError {
                                req,
                                kind: ErrorKind::IoFailed,
                                message: format!(
                                    "the worktree was created but its session was not: {error}"
                                ),
                                detail: Some(dir_name),
                            }
                        }
                        Err(ops::WorktreeStartFailure::Create(failure)) => match failure {
                            ops::CreateFailure::Create(e) => {
                                let (kind, message, detail) = describe_create_error(e);
                                DaemonMsg::OperationError {
                                    req,
                                    kind,
                                    message,
                                    detail,
                                }
                            }
                            ops::CreateFailure::NotARepository => DaemonMsg::OperationError {
                                req,
                                kind: ErrorKind::NotFound,
                                message: UNKNOWN_PROJECT.into(),
                                detail: None,
                            },
                            ops::CreateFailure::Task(join) => {
                                task_failed(req, "worktree create", &join)
                            }
                        },
                    };
                    state.send(id, reply);
                });
            }
            // --- feature 016: read-only branch queries for the create form ---
            //
            // Both run on the blocking pool: they shell out to git (`worktree list --porcelain`,
            // `for-each-ref`) and must not stall the async runtime. Neither mutates anything, and
            // neither contacts a remote (FR-020).
            ClientMsg::BranchPreflight {
                req,
                project,
                branch,
                dir_name,
            } => {
                let Some((repo, true)) = state.project_repo(&project) else {
                    reject_non_repo(state, id, req, &project);
                    continue;
                };
                let included = state.included_worktrees(&project);
                let situation = tokio::task::spawn_blocking(move || {
                    let target = repo.join(".claude/worktrees").join(&dir_name);
                    let target_exists = target.exists()
                        && std::fs::read_dir(&target)
                            .map(|mut d| d.next().is_some())
                            .unwrap_or(false);
                    preflight(
                        &GitCli::new(),
                        &repo,
                        &target,
                        &branch,
                        target_exists,
                        &included,
                    )
                })
                .await;
                match situation {
                    Ok(Ok(situation)) => state.send(
                        id,
                        DaemonMsg::OperationOk {
                            req,
                            result: OperationResult::BranchPreflight { situation },
                        },
                    ),
                    Ok(Err(e)) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::GitFailed,
                            message: "could not check the branch".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::Internal,
                            message: "could not check the branch".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            // Feature 027 (research R2 part 2): the open-project gate, answered here because on
            // Windows — and for any remote daemon — the client's filesystem is not this one. It is
            // deliberately the *same* question `GitCli::is_repo_root` answers, on the same binary,
            // rather than a cheaper `.git` stat: a client that asks this and a client that answers
            // it locally must not disagree about what counts as a repository.
            ClientMsg::RepoRootQuery { req, path } => {
                let probed = path.clone();
                // `git rev-parse` on a cold or network-mounted directory is not instant, and this
                // task drives every other client's frames.
                let is_repo_root =
                    tokio::task::spawn_blocking(move || GitCli::new().is_repo_root(&probed)).await;
                match is_repo_root {
                    Ok(is_repo_root) => state.send(
                        id,
                        DaemonMsg::OperationOk {
                            req,
                            result: OperationResult::RepoRoot { path, is_repo_root },
                        },
                    ),
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::Internal,
                            message: "could not check whether that folder is a repository".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            ClientMsg::IssueList {
                req,
                project,
                search,
            } => {
                if !matches!(state.project_repo(&project), Some((_, true))) {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer =
                        crate::trackers::github_reads::issue_list(&state, project, search).await;
                    send_refusable_answer(&state, id, req, answer.map_err(|r| (r.code, r.message)));
                });
            }
            ClientMsg::TicketList {
                req,
                project,
                search,
            } => {
                if state.project_repo(&project).is_none() {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer = crate::trackers::jira_reads::ticket_list(&state, project, search)
                        .await
                        .map_err(|r| (r.code, r.message));
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::JiraTokenState { req, project } => {
                if state.project_repo(&project).is_none() {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let saved = state.jira_token_saved(&project);
                    let answer = Ok(OperationResult::JiraToken { saved });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::JiraTokenSet {
                req,
                project,
                token,
            } => {
                if state.project_repo(&project).is_none() {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state
                        .set_jira_token(&project, token.as_ref().map(|t| t.expose()))
                        .map(|saved| OperationResult::JiraToken { saved });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::HeldTokensList { req } => {
                let tokens = state
                    .task_tokens()
                    .held()
                    .into_iter()
                    .map(|row| HeldToken {
                        name: row.token_name,
                        project: row.project,
                        task: row.task_id.to_string(),
                    })
                    .collect();
                send_refusable_answer(state, id, req, Ok(OperationResult::HeldTokens { tokens }));
            }
            ClientMsg::MigrationStart { req, format } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state.migration_dir().and_then(|dir| {
                        let (catalog, settings) = state.welcome_payload();
                        // #2126 M8: format 2 is step 2, the projects' Jira settings.
                        crate::fleet::migration_files::start_step(
                            &dir,
                            format,
                            &catalog.projects,
                            &settings,
                        )
                    });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::MigrationAck { req, ack } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state
                        .migration_dir()
                        .and_then(|dir| crate::fleet::migration_files::adopt(&dir, &ack));
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::MigrationConfirmed { req, migration_id } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state.migration_dir().and_then(|dir| {
                        crate::fleet::migration_files::confirm(&dir, &migration_id)
                    });
                    if answer.is_ok() {
                        // #2126 M9: the confirmation may be the one that makes this daemon stateless.
                        let orchestrated = state
                            .config_current()
                            .is_some_and(|c| crate::fleet::orchestrator_link::orchestrated(&c));
                        if let (Ok(dir), Some(data)) = (
                            state.migration_dir(),
                            micold_core::platform::paths::data_dir(),
                        ) {
                            if crate::fleet::stateless::due(&dir, orchestrated) {
                                state.go_stateless(&data);
                            }
                        }
                    }
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::MigrationFailed {
                req,
                migration_id,
                code,
            } => {
                // The files and the marker stay: the next link retries with the same id.
                tracing::warn!(%migration_id, %code, "migration refused by the orchestrator");
                send_refusable_answer(state, id, req, Ok(OperationResult::Ack));
            }
            ClientMsg::GithubTokensState { req } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let (enabled, saved) = state.github_tokens_state();
                    let answer = Ok(OperationResult::GithubTokens { enabled, saved });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::GithubTokensEnable { req, enabled } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state
                        .set_github_tokens_enabled(enabled)
                        .map(|(enabled, saved)| OperationResult::GithubTokens { enabled, saved });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::GithubTokenSet { req, token } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state
                        .set_github_token(token.as_ref().map(|t| t.expose()))
                        .map(|(enabled, saved)| OperationResult::GithubTokens { enabled, saved });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::StartupScriptGet { req } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let (editable, script) = state.startup_script();
                    let answer = Ok(OperationResult::StartupScript { editable, script });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::StartupScriptSet { req, script } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state.set_startup_script(script).map(|(editable, script)| {
                        OperationResult::StartupScript { editable, script }
                    });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::EnvAllowlistGet { req } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let (editable, names) = state.env_allowlist();
                    let answer = Ok(OperationResult::EnvAllowlist { editable, names });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::EnvAllowlistSet { req, names } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state
                        .set_env_allowlist(&names)
                        .map(|(editable, names)| OperationResult::EnvAllowlist { editable, names });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::LabelMappingGet { req } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let entries = state.label_mapping();
                    let answer = Ok(OperationResult::LabelMapping { entries });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::LabelMappingSet { req, entries } => {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let answer = state
                        .set_label_mapping(entries)
                        .map(|entries| OperationResult::LabelMapping { entries });
                    send_refusable_answer(&state, id, req, answer);
                });
            }
            ClientMsg::ReviewStatus { req, project } => {
                if !matches!(state.project_repo(&project), Some((_, true))) {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer =
                        crate::trackers::github_reads::review_status(&state, project).await;
                    send_refusable_answer(&state, id, req, answer.map_err(|r| (r.code, r.message)));
                });
            }
            ClientMsg::PrChanges {
                req,
                project,
                number,
            } => {
                if !matches!(state.project_repo(&project), Some((_, true))) {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer =
                        crate::trackers::github_reads::pr_changes(&state, project, number).await;
                    send_refusable_answer(&state, id, req, answer.map_err(|r| (r.code, r.message)));
                });
            }
            ClientMsg::PrHead {
                req,
                project,
                worktree,
                number,
            } => {
                if !matches!(state.project_repo(&project), Some((_, true))) {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer =
                        crate::trackers::github_reads::pr_head(&state, project, worktree, number)
                            .await;
                    send_refusable_answer(&state, id, req, answer.map_err(|r| (r.code, r.message)));
                });
            }
            ClientMsg::PrFileDiff {
                req,
                project,
                worktree,
                number,
                path,
                force_large,
            } => {
                if !matches!(state.project_repo(&project), Some((_, true))) {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer = crate::trackers::github_reads::pr_file_diff(
                        &state,
                        project,
                        worktree,
                        number,
                        path,
                        force_large,
                    )
                    .await;
                    send_refusable_answer(&state, id, req, answer.map_err(|r| (r.code, r.message)));
                });
            }
            ClientMsg::ChangeList {
                req,
                project,
                worktree,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer =
                        crate::review::change_reads::list_changes(&state, project, worktree).await;
                    send_change_answer(&state, id, req, answer);
                });
            }
            ClientMsg::ChangeIds {
                req,
                project,
                worktree,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer =
                        crate::review::change_reads::change_ids(&state, project, worktree).await;
                    send_change_answer(&state, id, req, answer);
                });
            }
            ClientMsg::ChangeDiff {
                req,
                project,
                worktree,
                path,
                from,
                force_large,
            } => {
                let state = Arc::clone(state);
                tokio::spawn(async move {
                    let answer = crate::review::change_reads::file_diff(
                        &state,
                        project,
                        worktree,
                        path,
                        from,
                        force_large,
                    )
                    .await;
                    send_change_answer(&state, id, req, answer);
                });
            }
            ClientMsg::BranchList { req, project } => {
                let Some((repo, true)) = state.project_repo(&project) else {
                    reject_non_repo(state, id, req, &project);
                    continue;
                };
                let included = state.included_worktrees(&project);
                let listed = tokio::task::spawn_blocking(move || {
                    branch_candidates(&GitCli::new(), &repo, &included)
                })
                .await;
                match listed {
                    Ok(Ok(candidates)) => state.send(
                        id,
                        DaemonMsg::OperationOk {
                            req,
                            result: OperationResult::BranchList { candidates },
                        },
                    ),
                    Ok(Err(e)) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::GitFailed,
                            message: "could not list branches".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::Internal,
                            message: "could not list branches".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            // Feature 686 (FR-007): the pod's clone of the project's remote. Spawned, like
            // `WorktreeCreate`, so a long clone never silences this loop's `Ping` answers.
            ClientMsg::RepoClone { url, dest } => {
                let task_state = Arc::clone(state);
                tokio::spawn(async move {
                    let root = crate::workspaces::repo_clone::configured_root();
                    let asked = dest.clone();
                    let done = tokio::task::spawn_blocking(move || {
                        crate::workspaces::repo_clone::ensure_clone(root.as_deref(), &url, &dest)
                    })
                    .await;
                    let reply = match done {
                        Ok(Ok(())) => DaemonMsg::RepoCloned { dest: asked },
                        Ok(Err(failure)) => DaemonMsg::RepoCloneFailed {
                            dest: asked,
                            failure,
                        },
                        Err(e) => DaemonMsg::RepoCloneFailed {
                            dest: asked,
                            failure:
                                micold_core::platform::protocol::messages::CloneFailureWire::Other(
                                    format!("the clone task failed: {e}"),
                                ),
                        },
                    };
                    task_state.send(id, reply);
                });
            }
            // #1475: the SSH aliases of github.com the user's machine resolved.
            ClientMsg::SshHostAliases { github_hosts } => {
                state.remember_ssh_github_aliases(github_hosts);
            }
            ClientMsg::RemoteList { req, project } => {
                // Read-only and local: `git config`, never a network call (034 FR-002). The URLs
                // are as configured: the client resolves an SSH alias itself, with its own
                // `~/.ssh/config` (#1475).
                let Some((repo, true)) = state.project_repo(&project) else {
                    reject_non_repo(state, id, req, &project);
                    continue;
                };
                let listed = tokio::task::spawn_blocking(move || {
                    GitCli::new()
                        .remote_list(&repo)
                        .map(|raw| micold_core::workspaces::git::parse_remote_list(&raw))
                })
                .await;
                let reply = match listed {
                    Ok(Ok(remotes)) => DaemonMsg::OperationOk {
                        req,
                        result: OperationResult::RemoteList { remotes },
                    },
                    Ok(Err(e)) => DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::GitFailed,
                        message: "could not list remotes".into(),
                        detail: Some(e.to_string()),
                    },
                    Err(e) => DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::Internal,
                        message: "could not list remotes".into(),
                        detail: Some(e.to_string()),
                    },
                };
                state.send(id, reply);
            }
            ClientMsg::MergedBranchCheck {
                req,
                project,
                checks,
            } => {
                // Read-only and local: refs and the object store, never a fetch, and nothing is
                // written (040 FR-016, FR-018a).
                if checks.len() > MERGED_BRANCH_CHECK_LIMIT {
                    state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::InvalidInput,
                            message: format!(
                                "at most {MERGED_BRANCH_CHECK_LIMIT} branches can be checked at once"
                            ),
                            detail: Some(format!("{} were asked for", checks.len())),
                        },
                    );
                    continue;
                }
                let Some((repo, true)) = state.project_repo(&project) else {
                    reject_non_repo(state, id, req, &project);
                    continue;
                };
                // Spawned, not awaited (BUG-009): up to 100 git calls must not keep this loop from
                // answering the client's `Ping`.
                let task_state = Arc::clone(state);
                tokio::spawn(async move {
                    let answered = tokio::task::spawn_blocking(move || {
                        let git = GitCli::new();
                        checks
                            .iter()
                            .map(|check| merged_branch_answer(&git, &repo, check))
                            .collect::<Vec<_>>()
                    })
                    .await;
                    let reply = match answered {
                        Ok(answers) => DaemonMsg::OperationOk {
                            req,
                            result: OperationResult::MergedBranchCheck { answers },
                        },
                        Err(e) => task_failed(req, "merged branch check", &e),
                    };
                    task_state.send(id, reply);
                });
            }
            ClientMsg::WorktreeDelete {
                req,
                project,
                dir_name,
                stop_sessions,
                delete_branch,
            } => {
                if !matches!(state.project_repo(&project), Some((_, true))) {
                    reject_non_repo(state, id, req, &project);
                    continue;
                }
                // Spawned rather than awaited here, for the same reason as `WorktreeCreate` above
                // (BUG-009, T120/T124, FR-026a): `remove_dir_all` over a populated worktree is
                // unbounded work, and on a network filesystem it is slow enough to cross the
                // client's liveness deadline on its own.
                let task_state = Arc::clone(state);
                tokio::spawn(async move {
                    let state = &task_state;
                    let reply = match ops::delete_worktree(
                        state,
                        project,
                        dir_name,
                        stop_sessions,
                        delete_branch,
                    )
                    .await
                    {
                        Ok(deleted) => DaemonMsg::OperationOk {
                            req,
                            result: OperationResult::WorktreeDeleted {
                                branch_delete_failed: deleted.branch_delete_failed,
                                leftovers: deleted.leftovers,
                            },
                        },
                        Err(ops::DeleteFailure::LiveSessions(_)) => DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::Busy,
                            message: "worktree has a live session — stop it first or retry with \
                                      stop_sessions"
                                .into(),
                            detail: None,
                        },
                        // Failed delete: git's stderr rides along.
                        Err(ops::DeleteFailure::Git(e)) => DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::GitFailed,
                            message: "failed to remove the worktree".into(),
                            detail: Some(e.to_string()),
                        },
                        Err(ops::DeleteFailure::NotARepository) => DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::NotFound,
                            message: UNKNOWN_PROJECT.into(),
                            detail: None,
                        },
                        Err(ops::DeleteFailure::Task(join)) => {
                            task_failed(req, "worktree delete", &join)
                        }
                    };
                    state.send(id, reply);
                });
            }
            ClientMsg::WorktreeRename {
                req,
                project,
                dir_name,
                display_name,
            } => {
                // A display-name override is durable catalog state — no git involved. Validation
                // (InvalidInput) and persistence (IoFailed) are separate, individually-mappable steps.
                match ops::rename_worktree(state, &project, &dir_name, &display_name) {
                    Ok(()) => send_ack(state, id, req),
                    Err(ops::RenameFailure::Io(e)) => {
                        send_io_error(state, id, req, "failed to persist the rename", &e)
                    }
                    Err(ops::RenameFailure::Invalid(e)) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::InvalidInput,
                            message: rename_error_message(e).into(),
                            detail: None,
                        },
                    ),
                }
            }
            // --- 582: what the project offers to attach, and attaching it ---
            ClientMsg::AttachDiscover { req, project } => {
                // Blocking git and filesystem reads, so off the runtime and off the lock, in the
                // style of `refresh_worktrees_off_runtime`.
                let st = Arc::clone(state);
                let report =
                    tokio::task::spawn_blocking(move || st.attach_discover(&project)).await;
                match report {
                    Ok(report) => state.send(id, DaemonMsg::AttachReport { req, report }),
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::IoFailed,
                            message: "could not read the project's worktrees".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            ClientMsg::AttachApply {
                req,
                project,
                targets,
            } => {
                // Validate against a live read, not whatever the cache held when the dialog
                // opened, so a stale list cannot attach a path that is no longer a worktree. A
                // session target reads the provider stores, so the whole apply is off the runtime.
                let st = Arc::clone(state);
                let applied = tokio::task::spawn_blocking(move || {
                    st.refresh_worktrees(&project);
                    st.attach_apply(&project, &targets)
                })
                .await;
                match applied {
                    Ok(Ok(results)) => {
                        // One broadcast for the whole batch, and only when something changed.
                        if results.iter().any(|r| {
                            r.outcome == micold_core::workspaces::attach::AttachOutcome::Attached
                        }) {
                            state.broadcast_catalog();
                        }
                        state.send(
                            id,
                            DaemonMsg::OperationOk {
                                req,
                                result: OperationResult::AttachApplied { results },
                            },
                        );
                    }
                    Ok(Err(e)) => send_io_error(state, id, req, "failed to persist the attach", &e),
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::IoFailed,
                            message: "failed to persist the attach".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            // --- 016 BUG-002: showing a worktree the app does not manage (FR-027/FR-030) ---
            ClientMsg::WorktreeInclude { req, project, path } => {
                let Some((repo, true)) = state.project_repo(&project) else {
                    reject_non_repo(state, id, req, &project);
                    continue;
                };
                // The repository has to actually know this worktree. Recording a location git does
                // not report would persist a wish that can never resolve into a row — and the whole
                // point of including one is that it already exists (contract `branch-rpc.md` §3a).
                // Matched by location, and recorded as git spells it: a path through a symlink is
                // the same worktree, and `reconcile()` compares the stored path with git's exactly
                // (BUG-004).
                let probe = path.clone();
                let known = tokio::task::spawn_blocking(move || {
                    let porcelain = GitCli::new()
                        .worktree_list_porcelain(&repo)
                        .unwrap_or_default();
                    parse_worktrees(&porcelain)
                        .into_iter()
                        .find(|rec| same_path(&rec.path, &probe))
                        .map(|rec| rec.path)
                })
                .await;
                let path = match known {
                    Ok(Some(recorded)) => recorded,
                    Ok(None) => {
                        state.send(
                            id,
                            DaemonMsg::OperationError {
                                req,
                                kind: ErrorKind::NotFound,
                                message: "that is not one of this repository's worktrees".into(),
                                detail: Some(path.display().to_string()),
                            },
                        );
                        continue;
                    }
                    Err(e) => {
                        state.send(
                            id,
                            DaemonMsg::OperationError {
                                req,
                                kind: ErrorKind::Internal,
                                message: "could not check the repository's worktrees".into(),
                                detail: Some(e.to_string()),
                            },
                        );
                        continue;
                    }
                };
                // Settings only — no git command runs, and nothing on disk moves (FR-028).
                match state.include_worktree(&project, &path) {
                    Ok(()) => {
                        refresh_worktrees_and_broadcast(state, project.clone()).await;
                        match state.worktree_snapshot_at(&project, &path) {
                            Some(worktree) => state.send(
                                id,
                                DaemonMsg::OperationOk {
                                    req,
                                    result: OperationResult::WorktreeIncluded { worktree },
                                },
                            ),
                            // Discovery ran and did not produce it — the worktree went away between
                            // the check above and the refresh. Say so rather than acknowledging a
                            // row the client would then wait for.
                            None => state.send(
                                id,
                                DaemonMsg::OperationError {
                                    req,
                                    kind: ErrorKind::NotFound,
                                    message: "the worktree is no longer there".into(),
                                    detail: Some(path.display().to_string()),
                                },
                            ),
                        }
                    }
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::IoFailed,
                            message: "failed to persist the included worktree".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            ClientMsg::WorktreeExclude { req, project, path } => {
                // The stored entry naming the same location, whatever the spelling (BUG-004).
                // Resolving links touches the filesystem, so it happens off the state lock.
                let stored = state.included_worktrees(&project);
                let probe = path.clone();
                let matched = tokio::task::spawn_blocking(move || {
                    stored
                        .into_iter()
                        .filter(|p| same_path(p, &probe))
                        .collect::<Vec<_>>()
                })
                .await;
                let matched = match matched {
                    Ok(matched) => matched,
                    Err(e) => {
                        state.send(
                            id,
                            DaemonMsg::OperationError {
                                req,
                                kind: ErrorKind::Internal,
                                message: "could not check the included worktrees".into(),
                                detail: Some(e.to_string()),
                            },
                        );
                        continue;
                    }
                };
                match matched
                    .iter()
                    .try_for_each(|p| state.exclude_worktree(&project, p))
                {
                    Ok(()) => {
                        refresh_worktrees_and_broadcast(state, project).await;
                        state.send(
                            id,
                            DaemonMsg::OperationOk {
                                req,
                                result: OperationResult::WorktreeExcluded { path },
                            },
                        );
                    }
                    Err(e) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::IoFailed,
                            message: "failed to stop showing the worktree".into(),
                            detail: Some(e.to_string()),
                        },
                    ),
                }
            }
            // The user asking for the re-read directly (feature 029, FR-003). Deliberately the
            // whole arm: the same helper every other trigger reaches for, then the ack. Nothing is
            // mutated and nothing is added — a second discovery path is exactly what FR-004 exists
            // to prevent, and the listing rides out on the broadcast above rather than in the
            // reply. The order matters: a client that has the ack has, by then, the listing.
            ClientMsg::WorktreeRefresh { req, project } => {
                refresh_worktrees_and_broadcast(state, project).await;
                send_ack(state, id, req);
            }
            // --- #2460 M1: a coordinator's state area (contracts/link-protocol.md) ---
            // The orchestrator's requests: refused on any connection but its link.
            ClientMsg::CheckUnsavedWork { req, .. }
            | ClientMsg::WorkerResume { req, .. }
            | ClientMsg::WorkerHold { req }
            | ClientMsg::WorkspaceProvision { req, .. }
            | ClientMsg::WorkspaceHold { req, .. }
            | ClientMsg::CoordinatorSessionStart { req, .. }
            | ClientMsg::CoordinatorLedgerWrite { req, .. }
            | ClientMsg::CoordinatorAreaRemove { req, .. }
            | ClientMsg::CoordinatorAreaRestore { req, .. }
                if origin != Origin::Link =>
            {
                state.send(
                    id,
                    DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::Refused,
                        message: "only the orchestrator manages a coordinator's state area".into(),
                        detail: None,
                    },
                );
            }
            // #2915: what a worker's pod holds that is saved nowhere else.
            ClientMsg::CheckUnsavedWork {
                req,
                repositories,
                saved,
            } => {
                let repositories = repositories
                    .into_iter()
                    .map(|(label, root)| (label, std::path::PathBuf::from(root)))
                    .collect();
                let work = crate::workspaces::unsaved_work::check(repositories, saved).await;
                state.send(
                    id,
                    DaemonMsg::OperationOk {
                        req,
                        result: OperationResult::UnsavedWork(work),
                    },
                );
            }
            // #2996: whether this worker's sessions may work in this pod.
            ClientMsg::WorkerResume { req, go } => {
                if go {
                    crate::sessions::resume_hold::release(state).await;
                }
                send_ack(state, id, req);
            }
            ClientMsg::WorkerHold { req } => {
                let result = OperationResult::WorkerHold(state.hold_turns());
                state.send(id, DaemonMsg::OperationOk { req, result });
            }
            // #2816: the access of a workspace session, again: held before the session resumes.
            ClientMsg::WorkspaceHold {
                req,
                unit,
                session,
                worktrees,
                harness,
                access,
            } => {
                let holding = Arc::clone(state);
                let held = tokio::task::spawn_blocking(move || {
                    let worktrees = located(worktrees);
                    holding.hold_workspace(&unit, session, &worktrees, &harness, &access)
                })
                .await
                .unwrap_or_else(|e| Err(io::Error::other(e)));
                match held {
                    Ok(restored) => {
                        if restored {
                            state.broadcast_catalog();
                            tokio::spawn(resume_restored(Arc::clone(state)));
                        }
                        send_ack(state, id, req);
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::NotFound,
                            message: e.to_string(),
                            detail: None,
                        },
                    ),
                    Err(e) => send_io_error(state, id, req, "failed to hold the access", &e),
                }
            }
            // #2778 M2: the workspace root of a several-repository task and its session.
            ClientMsg::WorkspaceProvision {
                req,
                unit,
                name,
                provider,
                first_prompt,
                worktrees,
                harness,
                access,
                model,
                effort,
            } => {
                let preparing = Arc::clone(state);
                let started = tokio::task::spawn_blocking(move || {
                    let worktrees = located(worktrees);
                    let access = access.as_ref();
                    preparing.start_workspace_session(
                        &unit, &name, provider, &worktrees, &harness, access,
                    )
                })
                .await;
                match started {
                    Ok(Ok((session, plan))) => {
                        state.keep_picks(session, &model, &effort);
                        state.broadcast_catalog();
                        state.begin_start(session);
                        spawn_session_start(
                            state,
                            session,
                            LaunchMode::Fresh,
                            micold_core::sessions::occupancy::Additional::Yes,
                            Some((
                                id,
                                req,
                                OperationResult::WorkspaceProvisioned { session, plan },
                            )),
                            Some(first_prompt).filter(|p| !p.trim().is_empty()),
                        );
                    }
                    Ok(Err(refusal)) => {
                        state.send(id, workspace_start_refusal(req, refusal));
                    }
                    Err(e) => send_io_error(
                        state,
                        id,
                        req,
                        "failed to start the workspace session",
                        &io::Error::other(e),
                    ),
                }
            }
            ClientMsg::CoordinatorSessionStart {
                req,
                coordinator,
                name,
                provider,
                first_prompt,
                require_existing_area,
                model,
                effort,
            } => {
                let preparing = Arc::clone(state);
                let started = tokio::task::spawn_blocking(move || {
                    preparing.start_coordinator_session(
                        &coordinator,
                        &name,
                        provider,
                        require_existing_area,
                    )
                })
                .await;
                match started {
                    Ok(Ok(crate::coordination::state_area::Started {
                        session,
                        area_created,
                    })) => {
                        state.keep_picks(session, &model, &effort);
                        state.broadcast_catalog();
                        state.begin_start(session);
                        spawn_session_start(
                            state,
                            session,
                            LaunchMode::Fresh,
                            micold_core::sessions::occupancy::Additional::Yes,
                            Some((
                                id,
                                req,
                                OperationResult::CoordinatorSessionStarted {
                                    session,
                                    area_created,
                                },
                            )),
                            Some(first_prompt).filter(|p| !p.trim().is_empty()),
                        );
                    }
                    Ok(Err(refusal)) => {
                        state.send(id, coordinator_start_refusal(req, refusal));
                    }
                    Err(e) => send_io_error(
                        state,
                        id,
                        req,
                        "failed to start the coordinator session",
                        &io::Error::other(e),
                    ),
                }
            }
            ClientMsg::CoordinatorLedgerWrite {
                req,
                coordinator,
                content,
            } => {
                let writing = Arc::clone(state);
                let written = tokio::task::spawn_blocking(move || {
                    writing.write_coordinator_ledger(&coordinator, &content)
                })
                .await
                .unwrap_or_else(|e| Err(io::Error::other(e)));
                match written {
                    Ok(()) => send_ack(state, id, req),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::NotFound,
                            message: AREA_MISSING.into(),
                            detail: None,
                        },
                    ),
                    Err(e) => send_io_error(state, id, req, "failed to write the ledger", &e),
                }
            }
            // #2460 M5: the area restored from the orchestrator's backup, its parts joined on this
            // conversation (contracts/link-protocol.md *Milestone 5*).
            ClientMsg::CoordinatorAreaRestore {
                req,
                coordinator,
                name,
                head,
                size,
                offset,
                bundle,
            } => {
                let part = crate::fleet::orchestrator_link::area_parts::Part {
                    coordinator: coordinator.clone(),
                    head,
                    size,
                    offset,
                    bundle: Some(bundle),
                };
                let whole = if offset == 0 && state.has_coordinator_area(&coordinator) {
                    // An area that is there answers at once, with its head; no bytes are needed.
                    restore_joining = Default::default();
                    Some(Vec::new())
                } else {
                    match restore_joining.part("", part, 0) {
                        Some(joined) => Some(joined.bundle.unwrap_or_default()),
                        None if restore_joining.is_joining() => {
                            send_ack(state, id, req);
                            continue;
                        }
                        None => None,
                    }
                };
                restore_area(state, id, req, coordinator, name, whole).await;
            }
            ClientMsg::CoordinatorAreaRemove { req, coordinator } => {
                let removing = Arc::clone(state);
                let removed = tokio::task::spawn_blocking(move || {
                    removing.remove_coordinator_area(&coordinator)
                })
                .await
                .unwrap_or_else(|e| Err(io::Error::other(e)));
                match removed {
                    Ok(ptys) => {
                        for pty in ptys {
                            let _ = pty.kill();
                        }
                        state.broadcast_catalog();
                        send_ack(state, id, req);
                    }
                    Err(e) => send_io_error(state, id, req, "failed to remove the state area", &e),
                }
            }
            // --- US3: project management + session delete through the daemon (T053) ---
            ClientMsg::ProjectAdd { req, path } => {
                if refuse_area_project(state, id, req, &path) {
                    continue;
                }
                match state.add_project(&path) {
                    Ok(()) => {
                        refresh_worktrees_and_broadcast(state, path).await;
                        send_ack(state, id, req);
                    }
                    Err(e) => send_io_error(state, id, req, "failed to add the project", &e),
                }
            }
            ClientMsg::ProjectAddUrl { req, url } => {
                add_project_url(state, id, req, url, None).await
            }
            // No broadcast: a client never takes its active project from the snapshot's
            // `last_active` — each keeps its own — so nothing any client renders has changed. What
            // changed is what the next launch restores (002 BUG-003).
            ClientMsg::ProjectActivate { req, path } => match state.activate_project(&path) {
                Ok(true) => send_ack(state, id, req),
                Ok(false) => state.send(
                    id,
                    DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::NotFound,
                        message: "that project is not known or its folder is unavailable".into(),
                        detail: Some(path.display().to_string()),
                    },
                ),
                Err(e) => send_io_error(state, id, req, "failed to record the active project", &e),
            },
            ClientMsg::ProjectRemove { req, path } => {
                if refuse_area_project(state, id, req, &path) {
                    continue;
                }
                crate::workspaces::project_clone::forget(state, &path);
                // It waits for the processes to end, which must not stall this connection's thread.
                let removing = Arc::clone(state);
                let removed = tokio::task::spawn_blocking(move || removing.forget_project(&path));
                match removed.await.unwrap_or_else(|e| Err(io::Error::other(e))) {
                    Ok(_) => {
                        state.broadcast_catalog();
                        send_ack(state, id, req);
                    }
                    Err(e) => send_io_error(state, id, req, "failed to remove the project", &e),
                }
            }
            ClientMsg::ProjectRename { req, path, .. }
                if refuse_area_project(state, id, req, &path) => {}
            ClientMsg::ProjectRename {
                req,
                path,
                display_name,
            } => match validate_rename(&display_name) {
                Ok(name) => match state.rename_project(&path, &name) {
                    Ok(()) => {
                        state.broadcast_catalog();
                        send_ack(state, id, req);
                    }
                    Err(e) => send_io_error(state, id, req, "failed to persist the rename", &e),
                },
                Err(e) => state.send(
                    id,
                    DaemonMsg::OperationError {
                        req,
                        kind: ErrorKind::InvalidInput,
                        message: rename_error_message(e).into(),
                        detail: None,
                    },
                ),
            },
            ClientMsg::SessionDelete { req, session } => {
                // As above.
                let deleting = Arc::clone(state);
                let deleted = tokio::task::spawn_blocking(move || deleting.delete_session(session));
                match deleted.await.unwrap_or_else(|e| Err(io::Error::other(e))) {
                    Ok((Some(_), _)) => {
                        state.broadcast_catalog();
                        send_ack(state, id, req);
                    }
                    Ok((None, _)) => state.send(
                        id,
                        DaemonMsg::OperationError {
                            req,
                            kind: ErrorKind::NotFound,
                            message: "unknown session".into(),
                            detail: None,
                        },
                    ),
                    Err(e) => send_io_error(state, id, req, "failed to delete the session", &e),
                }
            }
            // --- 1289: the project's setup command and its runs (contract C1) ---
            ClientMsg::ProjectSetupSet {
                req,
                project,
                command,
            } => {
                state.set_setup_command(&project, command);
                send_ack(state, id, req);
            }
            ClientMsg::SetupRun {
                req,
                project,
                location,
            } => {
                let reply = match crate::workspaces::setup::start(state, &project, location.clone())
                {
                    Some(SetupStart::Started(_)) => {
                        send_ack(state, id, req);
                        continue;
                    }
                    Some(SetupStart::NotConfigured) => (
                        ErrorKind::InvalidInput,
                        "This project has no setup command.".to_string(),
                    ),
                    Some(SetupStart::Busy) => (
                        ErrorKind::Busy,
                        format!(
                            "Setup is already running in {}.",
                            crate::workspaces::setup::place(&location)
                        ),
                    ),
                    None => (
                        ErrorKind::NotFound,
                        format!(
                            "There is no {} here.",
                            crate::workspaces::setup::place(&location)
                        ),
                    ),
                };
                send_setup_error(state, id, req, reply);
            }
            ClientMsg::SetupStop {
                req,
                project,
                location,
            } => {
                if state.setup(|runs, _| runs.stop(&project, &location)) {
                    send_ack(state, id, req);
                } else {
                    send_setup_error(
                        state,
                        id,
                        req,
                        (
                            ErrorKind::NotFound,
                            format!(
                                "Setup is not running in {}.",
                                crate::workspaces::setup::place(&location)
                            ),
                        ),
                    );
                }
            }
            ClientMsg::SetupOutputWatch {
                project,
                location,
                from_line,
            } => state.setup(|runs, out| runs.watch(id, &project, &location, from_line, out)),
            ClientMsg::SetupOutputUnwatch { project, location } => {
                state.setup(|runs, _| runs.unwatch(id, &project, &location));
            }
            // The orchestrator's heartbeat answer (#1724): a daemon that hosts sessions has no use
            // for it.
            ClientMsg::LinkPong { .. } => {}
            // An area backup goes from a daemon to its orchestrator, never to a daemon (#2460 M4,
            // contracts/link-protocol.md): it carries no correlation id, so the refusal names 0.
            ClientMsg::CoordinatorAreaBundle { .. } => state.send(
                id,
                DaemonMsg::OperationError {
                    req: 0,
                    kind: ErrorKind::Refused,
                    message: "a daemon keeps no area backup".into(),
                    detail: None,
                },
            ),
            ClientMsg::TerminalLogOpen {
                session,
                process,
                from,
            } => {
                if let Some(old) = log_streams.remove(&session) {
                    old.abort();
                }
                if let Some(handle) = open_output_log(state, id, session, process, from) {
                    log_streams.insert(session, handle);
                }
            }
            ClientMsg::TerminalLogClose { session } => {
                if let Some(old) = log_streams.remove(&session) {
                    old.abort();
                }
            }
            // Any remaining unhandled control message is ignored.
            _ => {}
        }
    }
    viewed_terminals.clear();
    sync_terminal_streams(state, id, &mut terminal_streams, &viewed_terminals);
    if let Some(stream) = view_stream.take() {
        stream.abort();
    }
    log_streams.into_values().for_each(|handle| handle.abort());
    Ok(())
}

/// Follow one structured session's events for one client (#2061, contracts/structured-ws.md): its
/// history, then each later event, by [`stream_events`]. Takes no attachment, lock or view, like
/// the one-shot read. A refusal, and the end of the session's stream, are answered
/// `StructuredEventsRefused`; the stream also ends with the connection or a second follow.
fn follow_events(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    project: std::path::PathBuf,
    session: micold_core::sessions::session::SessionId,
) -> Option<tokio::task::JoinHandle<()>> {
    let tx = state.frame_sender(id)?;
    let state = Arc::clone(state);
    Some(tokio::spawn(async move {
        let read = {
            let state = Arc::clone(&state);
            // A session that never ran has no stream yet: make the one its start will use, so a
            // follow opened before the start still sees its events.
            tokio::task::spawn_blocking(move || {
                state
                    .structured_read(&project, session)
                    .map(|stream| stream.or_else(|| state.event_stream_loading(session, true)))
            })
            .await
        };
        match read {
            Ok(Ok(Some(events))) => stream_events(session, events, tx.clone()).await,
            Ok(Ok(None)) => {}
            Ok(Err(reason)) => {
                let _ = tx.send(Frame::Control(DaemonMsg::StructuredEventsRefused {
                    session,
                    reason,
                }));
                return;
            }
            Err(e) => tracing::warn!(error = %e, "a structured follow task failed"),
        }
        // The follow ended (the session's stream went, or the task failed): say so, so the
        // follower is not left waiting on a stream that will push nothing more.
        let _ = tx.send(Frame::Control(DaemonMsg::StructuredEventsRefused {
            session,
            reason: StructuredReadRefusal::NotFound,
        }));
    }))
}

/// Serve one process's output log to one client (#2061, research R1/R5): `TerminalLogOpened`, a
/// `TerminalLogReset` or `TerminalLogGap` when the reader's position calls for one, the retained
/// bytes, then each later chunk. Refused with `SessionRequestRefused` when the process has no
/// running PTY. The task ends when the PTY's log goes, or the client's channel closes.
fn open_output_log(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    session: micold_core::sessions::session::SessionId,
    process: SessionProcess,
    from: Option<TerminalLogCursor>,
) -> Option<tokio::task::JoinHandle<()>> {
    let Some((pty, _)) = state.terminal(TerminalRef { session, process }) else {
        state.send(
            id,
            DaemonMsg::SessionRequestRefused {
                session,
                request: RefusedRequest::TerminalLog,
                reason: "the session has no running terminal process with output to stream".into(),
            },
        );
        return None;
    };
    let tx = state.frame_sender(id)?;
    let mut log = std::sync::Arc::downgrade(pty.output_log());
    let mut process_of_log = std::sync::Arc::downgrade(&pty);
    let state = Arc::clone(state);
    let (opening, live) = pty.output_log().open(from);
    drop(pty);
    let send = move |msg| tx.send(Frame::Control(msg)).is_ok();
    let first = DaemonMsg::TerminalLogOpened {
        session,
        epoch: opening.epoch,
        start: opening.start,
        pos: opening.replay.from,
    };
    Some(tokio::spawn(async move {
        if !send(first) {
            return;
        }
        let (mut opening, mut live) = (opening, live);
        loop {
            let epoch = opening.epoch;
            let Some(mut next) = replay_messages(session, &opening, &send) else {
                return;
            };
            if opening.closed {
                let exit_status = reaped_exit_code(&process_of_log).await;
                // A supervised primary that crashed comes back as a new process: follow it on its
                // new epoch, which the reader sees as a `TerminalLogReset` (T042a/T061).
                if let Some(pty) = respawned(&state, session, process, &process_of_log).await {
                    (log, process_of_log, (opening, live)) = follow(&pty, epoch, next);
                    continue;
                }
                send(DaemonMsg::TerminalLogEnded {
                    session,
                    epoch,
                    pos: next,
                    exit_status,
                });
                return;
            }
            while let Some((pos, bytes)) = live.recv().await {
                next = pos + bytes.len() as u64;
                let msg = DaemonMsg::TerminalLogBytes {
                    session,
                    epoch,
                    pos,
                    bytes: bytes.to_vec(),
                };
                if !send(msg) {
                    return;
                }
            }
            // Closed, or this reader fell behind: reopen from where it is, which sends a gap
            // for what the ring evicted meanwhile. A closed log answers the rest, then ends.
            if let Some(current) = log.upgrade() {
                (opening, live) = current.open(Some(TerminalLogCursor { epoch, pos: next }));
                continue;
            }
            // The log went with its process before this reader saw it close (supervision
            // already swapped in a respawn): follow the respawn, or say the process ended.
            if let Some(pty) = respawned(&state, session, process, &process_of_log).await {
                (log, process_of_log, (opening, live)) = follow(&pty, epoch, next);
                continue;
            }
            send(DaemonMsg::TerminalLogEnded {
                session,
                epoch,
                pos: next,
                exit_status: None,
            });
            return;
        }
    }))
}

/// The weak references a log reader keeps of `pty` and its log, and the reader's opening of that
/// log from the cursor it held in the process it replaced (a `TerminalLogReset` there).
#[allow(clippy::type_complexity)]
fn follow(
    pty: &Arc<crate::sessions::supervisor::PtySession>,
    epoch: u64,
    pos: u64,
) -> (
    std::sync::Weak<crate::sessions::output_log::OutputLog>,
    std::sync::Weak<crate::sessions::supervisor::PtySession>,
    (
        crate::sessions::output_log::Opening,
        tokio::sync::mpsc::Receiver<crate::sessions::output_log::LogChunk>,
    ),
) {
    (
        Arc::downgrade(pty.output_log()),
        Arc::downgrade(pty),
        pty.output_log()
            .open(Some(TerminalLogCursor { epoch, pos })),
    )
}

/// How long a primary that ended is given for supervision to decide on it: a few supervision
/// ticks. While the session is `Restarting`, it is given up to [`RESTARTING_WAIT`].
const RESPAWN_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
/// How long a `Restarting` session's respawn is waited for (a slow AI-CLI or sandbox start).
const RESTARTING_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The process that replaced the session's ended primary `dead` (a supervised restart), or `None`
/// when `process` is not the primary, the session has no primary any more, or none replaced it in
/// time ([`RESPAWN_WAIT`], or [`RESTARTING_WAIT`] while the session is `Restarting`).
async fn respawned(
    state: &Arc<DaemonState>,
    session: micold_core::sessions::session::SessionId,
    process: SessionProcess,
    dead: &std::sync::Weak<crate::sessions::supervisor::PtySession>,
) -> Option<Arc<crate::sessions::supervisor::PtySession>> {
    if process != SessionProcess::Primary {
        return None;
    }
    let primary = TerminalRef { session, process };
    poll(|waited| {
        let Some((pty, _)) = state.terminal(primary) else {
            return Some(None);
        };
        if !std::ptr::eq(Arc::as_ptr(&pty), dead.as_ptr()) {
            return Some(Some(pty));
        }
        let limit = if state.is_restarting(session) {
            RESTARTING_WAIT
        } else {
            RESPAWN_WAIT
        };
        (waited >= limit).then_some(None)
    })
    .await
}

/// Ask `probe` every 20 ms, with the time waited so far, until it answers.
async fn poll<T>(mut probe: impl FnMut(std::time::Duration) -> Option<T>) -> T {
    let start = tokio::time::Instant::now();
    loop {
        if let Some(answer) = probe(start.elapsed()) {
            return answer;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// How long a closed log's process is given to be reaped, so its end carries an exit code.
const REAP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The exit code of the process whose output log closed, once it is reaped (within
/// [`REAP_WAIT`]); `None` when it is gone, ended by a signal, or not reaped in time.
async fn reaped_exit_code(
    process: &std::sync::Weak<crate::sessions::supervisor::PtySession>,
) -> Option<i32> {
    poll(|waited| {
        let Some(process) = process.upgrade() else {
            return Some(None);
        };
        match process.exit_outcome() {
            Some(outcome) => Some(outcome.code()),
            None => (waited >= REAP_WAIT).then_some(None),
        }
    })
    .await
}

/// Sends an opening's reset, gap and replayed bytes; the position after them, or `None` when the
/// client is gone.
fn replay_messages(
    session: micold_core::sessions::session::SessionId,
    opening: &crate::sessions::output_log::Opening,
    send: &impl Fn(DaemonMsg) -> bool,
) -> Option<u64> {
    let (epoch, replay) = (opening.epoch, &opening.replay);
    if opening.reset
        && !send(DaemonMsg::TerminalLogReset {
            session,
            epoch,
            pos: replay.from,
        })
    {
        return None;
    }
    if let Some(gap) = &replay.gap {
        if !send(DaemonMsg::TerminalLogGap {
            session,
            epoch,
            from: gap.start,
            to: gap.end,
        }) {
            return None;
        }
    }
    let mut pos = replay.from;
    for chunk in replay.bytes.chunks(LOG_CHUNK_BYTES) {
        if !send(DaemonMsg::TerminalLogBytes {
            session,
            epoch,
            pos,
            bytes: chunk.to_vec(),
        }) {
            return None;
        }
        pos += chunk.len() as u64;
    }
    Some(pos)
}

/// The most bytes one `TerminalLogBytes` of a replay carries (the client API's 64 KiB, contracts).
const LOG_CHUNK_BYTES: usize = 64 * 1024;

/// Re-discover a project's worktrees from git (off the async runtime, never under the state lock) and
/// push the refreshed catalog to every client, so a worktree mutation propagates to all windows
/// without further user action (FR-011, T053).
pub(crate) async fn refresh_worktrees_and_broadcast(
    state: &Arc<DaemonState>,
    project: std::path::PathBuf,
) {
    refresh_worktrees_off_runtime(state, &project).await;
    state.broadcast_catalog();
}

/// Re-discover a project's worktrees and send the refreshed catalog to a single client — the
/// per-client attach case, where a broadcast would reach clients not in this project.
async fn refresh_worktrees_and_send(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    project: std::path::PathBuf,
) {
    refresh_worktrees_off_runtime(state, &project).await;
    state.send(
        id,
        DaemonMsg::CatalogChanged {
            catalog: state.catalog_snapshot(),
        },
    );
}

/// Run the (blocking) git worktree discovery off the async runtime, updating the cache — and, in
/// the same hop, the FR-014 pass that finds sessions started outside this application.
///
/// One `spawn_blocking` rather than two: the second step reads the worktree cache the first just
/// filled, so they are one unit of blocking work and splitting them would add a runtime round trip
/// for nothing (research R15).
async fn refresh_worktrees_off_runtime(state: &Arc<DaemonState>, project: &std::path::Path) {
    let st = Arc::clone(state);
    let proj = project.to_path_buf();
    let discovered = tokio::task::spawn_blocking(move || {
        st.refresh_worktrees(&proj);
        let adopted = st.discover_external_sessions(&proj);
        // Same hop (feature 551, R3): what each provider reports about who started the sessions
        // now in the catalog, adopted a moment ago or earlier.
        let origins = st.discover_origins(&proj);
        // Third step, same hop and same worktree cache (feature 029, FR-006, contract C14): the
        // sessions this application already knows but has no name for. After discovery, not
        // before — a session adopted a moment ago already carries whatever name its records hold,
        // so it is `Named` and costs this pass nothing.
        let recovered = st.recover_session_names(&proj);
        (adopted, recovered, origins)
    })
    .await;
    if let Ok((adopted, recovered, origins)) = discovered {
        if adopted > 0 {
            tracing::info!(
                project = %project.display(),
                count = adopted,
                "adopted sessions started outside this application"
            );
            // #2479: a stateless daemon restores its sessions here, after the startup sweep.
            tokio::spawn(resume_restored(Arc::clone(state)));
        }
        if origins > 0 {
            tracing::info!(
                project = %project.display(),
                count = origins,
                "recorded the origin a provider reported for sessions"
            );
        }
        if recovered > 0 {
            tracing::info!(
                project = %project.display(),
                count = recovered,
                "recovered session names from the AI CLI's own records"
            );
        }
    }
}

/// Run empty-session pruning (which stats the provider's conversation store) off the async runtime.
async fn prune_empty_off_runtime(state: &Arc<DaemonState>, project: &std::path::Path) {
    let st = Arc::clone(state);
    let proj = project.to_path_buf();
    match tokio::task::spawn_blocking(move || st.prune_empty_sessions(&proj)).await {
        Ok(Ok(pruned)) if !pruned.is_empty() => {
            tracing::info!(project = %project.display(), count = pruned.len(), "pruned empty sessions")
        }
        Ok(Err(e)) => tracing::warn!(%e, "empty-session prune failed"),
        _ => {}
    }
}

/// The most branches one `MergedBranchCheck` may ask about. A reading sends one query per merged
/// pull request it shows, which stays far below this; a longer list is refused, so that one
/// request cannot hold a blocking thread for an unbounded run of git calls.
const MERGED_BRANCH_CHECK_LIMIT: usize = 50;

/// One answer of `MergedBranchCheck`: whether `check.branch`, as the repository holds it now, has
/// commits beyond `check.head` (feature 040, contracts/reading-and-wire.md §3). Asks git for the
/// branch's tip and, unless the tip is the head itself, whether the tip is an ancestor of it.
fn merged_branch_answer(
    git: &impl Git,
    repo: &std::path::Path,
    check: &MergedBranchQuery,
) -> BranchContainment {
    // The head arrives from outside: only a full commit id is ever handed to git.
    let is_commit_id = matches!(check.head.len(), 40 | 64)
        && check.head.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !is_commit_id {
        return BranchContainment::Unknown;
    }
    let tip = git.branch_tip(repo, &check.branch);
    let ancestor = match tip.as_deref() {
        Some(tip) if tip != check.head => git.is_ancestor(repo, tip, &check.head),
        _ => None,
    };
    containment(tip.as_deref(), &check.head, ancestor)
}

/// Why a project-scoped request names nothing: each daemon keeps its own catalog, so a project the
/// client never added here (bug 1423) is unknown to this daemon whatever other daemons hold.
const UNKNOWN_PROJECT: &str =
    "unknown project: this daemon's catalog does not hold it (it was never added here)";

/// Answer a GitHub or Jira read or a settings write (#2061 M4c1, M4c3, M5c2): its result, or a
/// refusal `(code, message)` whose `detail` is the code.
fn send_refusable_answer(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    answer: Result<OperationResult, (&'static str, String)>,
) {
    let msg = match answer {
        Ok(result) => DaemonMsg::OperationOk { req, result },
        Err((code, message)) => DaemonMsg::OperationError {
            req,
            kind: ErrorKind::Refused,
            message,
            detail: Some(code.to_owned()),
        },
    };
    state.send(id, msg);
}

/// Answer a changes read (#2098): its result, or its refusal with the reason code as `detail`.
fn send_change_answer(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    answer: Result<OperationResult, crate::review::change_reads::ChangeRefusal>,
) {
    let msg = match answer {
        Ok(result) => DaemonMsg::OperationOk { req, result },
        Err(refusal) => DaemonMsg::OperationError {
            req,
            kind: refusal.kind,
            message: refusal.message,
            detail: (!refusal.code.is_empty()).then(|| refusal.code.to_owned()),
        },
    };
    state.send(id, msg);
}

/// Reply to a worktree RPC for a path that is not a known git-repo project. A missing project is
/// `NotFound`; a known non-git project is `Refused` (worktrees need a repo).
fn reject_non_repo(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    project: &std::path::Path,
) {
    let (kind, message) = match state.project_repo(project) {
        Some((_, false)) => (ErrorKind::Refused, "project is not a git repository"),
        _ => (ErrorKind::NotFound, UNKNOWN_PROJECT),
    };
    state.send(
        id,
        DaemonMsg::OperationError {
            req,
            kind,
            message: message.into(),
            detail: None,
        },
    );
}

/// Map a [`CreateError`] to its wire error. A duplicate branch/dir is the specific, actionable
/// `AlreadyExists` (caught pre-flight, before any git mutation); a git-level failure is `GitFailed`
/// carrying git's stderr verbatim (T050, FR-034).
fn describe_create_error(err: CreateError) -> (ErrorKind, String, Option<String>) {
    match err {
        // Feature 016 (FR-021): name the holder rather than reporting a bare failure. The sentence
        // comes from core, so a block caught here at create time reads exactly as the same block
        // caught by the client's pre-flight — two hand-written wordings is how BUG-001's holder
        // taxonomy came to be wrong in one place and right in neither.
        CreateError::BranchInUse { branch, reason } => {
            (ErrorKind::Busy, reason.explain(&branch), None)
        }
        // Feature 016 (FR-009): the branch changed between the user's answer and the act.
        CreateError::SituationChanged => (
            ErrorKind::Refused,
            "the branch changed while you were deciding, so nothing was done".into(),
            None,
        ),
        // Feature 016 (FR-022), BUG-003 item 3: the arm left behind when `BranchInUse` was fixed
        // after BUG-001, and the same defect. The sentence comes from core, so this reads exactly
        // as the form's own pre-flight refusal — including the half that says what to do about it,
        // which the hand-written wording here did not have.
        CreateError::DuplicateDir { dir } => (
            ErrorKind::AlreadyExists,
            explain_directory_taken(&dir).to_string(),
            None,
        ),
        CreateError::ReservedName { dir } => {
            (ErrorKind::InvalidInput, explain_reserved_name(&dir), None)
        }
        CreateError::RolledBack(stderr) => (
            ErrorKind::GitFailed,
            "git failed to create the worktree".into(),
            Some(stderr),
        ),
    }
}

/// A refused setup request's answer (contract C1).
fn send_setup_error(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    (kind, message): (ErrorKind, String),
) {
    state.send(
        id,
        DaemonMsg::OperationError {
            req,
            kind,
            message,
            detail: None,
        },
    );
}

/// Reply to a correlated RPC with a bare success (`OperationOk { Ack }`).
/// The reason a `CoordinatorSessionStart` or `CoordinatorLedgerWrite` names when the coordinator's
/// state area is not on this daemon (contracts/link-protocol.md, research R9).
pub const AREA_MISSING: &str = "area_missing";

/// The answer to a refused `WorkspaceProvision` (contracts/link-protocol.md).
fn workspace_start_refusal(
    req: u64,
    refusal: crate::workspaces::workspace_root::WorkspaceRefusal,
) -> DaemonMsg {
    use crate::platform::catalog::CreateSessionError;
    use crate::workspaces::workspace_root::WorkspaceRefusal;
    let (kind, message, detail) = match refusal {
        WorkspaceRefusal::InvalidUnit => (
            ErrorKind::InvalidInput,
            "the unit id cannot name a directory".to_string(),
            None,
        ),
        WorkspaceRefusal::HarnessMissing => {
            (ErrorKind::Refused, "harness_missing".to_string(), None)
        }
        WorkspaceRefusal::NoDataDir => (
            ErrorKind::IoFailed,
            "this daemon has no data directory for a workspace root".to_string(),
            None,
        ),
        WorkspaceRefusal::Io(e) => (
            ErrorKind::Refused,
            "provision_failed".to_string(),
            Some(e.to_string()),
        ),
        WorkspaceRefusal::Create(CreateSessionError::Occupied(existing, location)) => (
            ErrorKind::Busy,
            micold_core::sessions::occupancy::refusal_text(&existing, &location),
            Some(existing.id.0.to_string()),
        ),
        WorkspaceRefusal::Create(other) => (ErrorKind::Refused, other.to_string(), None),
    };
    DaemonMsg::OperationError {
        req,
        kind,
        message,
        detail,
    }
}

/// The answer to a refused `CoordinatorSessionStart` (contracts/link-protocol.md).
fn coordinator_start_refusal(
    req: u64,
    refusal: crate::coordination::state_area::StartRefusal,
) -> DaemonMsg {
    use crate::coordination::state_area::StartRefusal;
    use crate::platform::catalog::CreateSessionError;
    let (kind, message, detail) = match refusal {
        StartRefusal::AreaMissing => (ErrorKind::NotFound, AREA_MISSING.to_string(), None),
        StartRefusal::InvalidId(e) => (ErrorKind::InvalidInput, e.to_string(), None),
        StartRefusal::NoDataDir => (
            ErrorKind::IoFailed,
            "this daemon has no data directory for a state area".to_string(),
            None,
        ),
        StartRefusal::Io(e) => (
            ErrorKind::IoFailed,
            "failed to prepare the state area".to_string(),
            Some(e.to_string()),
        ),
        // M2's binding (FR-018): the area holds one session; the answer names it.
        StartRefusal::Create(CreateSessionError::Occupied(existing, location)) => (
            ErrorKind::Busy,
            micold_core::sessions::occupancy::refusal_text(&existing, &location),
            Some(existing.id.0.to_string()),
        ),
        StartRefusal::Create(CreateSessionError::Io(e)) => (
            ErrorKind::IoFailed,
            "failed to create the session".to_string(),
            Some(e.to_string()),
        ),
        StartRefusal::Create(other) => (ErrorKind::Refused, other.to_string(), None),
    };
    DaemonMsg::OperationError {
        req,
        kind,
        message,
        detail,
    }
}

/// #2460 FR-018: a coordinator's state area belongs to no project, so the user's project add,
/// remove and rename refuse it. Answers the refusal and returns `true` when `path` is one.
fn refuse_area_project(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    path: &std::path::Path,
) -> bool {
    use micold_core::workspaces::project::canonicalize_best_effort as normal;
    let under_areas = state.data_dir().is_some_and(|data| {
        normal(path).starts_with(normal(
            &data.join(crate::coordination::state_area::AREAS_DIR),
        ))
    });
    if !under_areas && state.area_of(path).is_none() {
        return false;
    }
    state.send(
        id,
        DaemonMsg::OperationError {
            req,
            kind: ErrorKind::Refused,
            message: "that folder is a coordinator's state area, not a project".into(),
            detail: Some(path.display().to_string()),
        },
    );
    true
}

/// The reason a restore whose bundle cannot be joined or verified names (#2460 M5).
const BUNDLE_INVALID: &str = "bundle_invalid";

/// Restore `coordinator`'s area from `bundle`, the whole backup (`None`: its parts did not fit),
/// and answer `req` (#2460 M5, contracts/link-protocol.md *Milestone 5*).
async fn restore_area(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    coordinator: String,
    name: String,
    bundle: Option<Vec<u8>>,
) {
    let invalid = |message: &str| DaemonMsg::OperationError {
        req,
        kind: ErrorKind::InvalidInput,
        message: message.into(),
        detail: None,
    };
    let Some(bundle) = bundle else {
        state.send(id, invalid(BUNDLE_INVALID));
        return;
    };
    let restoring = Arc::clone(state);
    let restored = tokio::task::spawn_blocking(move || {
        restoring.restore_coordinator_area(&coordinator, &name, &bundle)
    })
    .await
    .unwrap_or_else(|e| Err(io::Error::other(e)));
    let (restored, head) = match restored {
        Ok(crate::coordination::state_area::Restore::Restored { head }) => (true, head),
        Ok(crate::coordination::state_area::Restore::Existing { head }) => (false, head),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            tracing::warn!(error = %e, "a coordinator area's backup did not restore");
            state.send(id, invalid(BUNDLE_INVALID));
            return;
        }
        Err(e) => return send_io_error(state, id, req, "failed to restore the state area", &e),
    };
    if restored {
        state.broadcast_catalog();
    }
    state.send(
        id,
        DaemonMsg::OperationOk {
            req,
            result: OperationResult::CoordinatorAreaRestored { restored, head },
        },
    );
}

fn send_ack(state: &Arc<DaemonState>, id: crate::platform::state::ClientId, req: u64) {
    state.send(
        id,
        DaemonMsg::OperationOk {
            req,
            result: OperationResult::Ack,
        },
    );
}

/// `ProjectAddUrl` (#2081): register the project, answer with its identity, then clone in the
/// background and broadcast the catalog when the clone ends.
pub(crate) async fn add_project_url(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    url: String,
    task: Option<micold_core::coordination::work_order::TaskId>,
) {
    // A clone ordered with a task holds that task's token only while it runs (FR-009).
    let ended = |state: &Arc<DaemonState>| {
        if let Some(task) = &task {
            state.end_task(task);
        }
    };
    let registering = Arc::clone(state);
    let registered = tokio::task::spawn_blocking(move || {
        crate::workspaces::project_clone::register(&registering, &url)
    })
    .await
    .unwrap_or_else(|e| {
        Err(crate::workspaces::project_clone::Refusal::Io(
            io::Error::other(e),
        ))
    });
    let job = match registered {
        Ok(crate::workspaces::project_clone::Registered::Present(identity)) => {
            ended(state);
            send_project_added(state, id, req, identity);
            return;
        }
        Ok(crate::workspaces::project_clone::Registered::Started(job)) => {
            match task_env_of(state, &task) {
                Some((env, helper)) => job.for_task(env, helper),
                None => job,
            }
        }
        Err(refusal) => {
            ended(state);
            let (kind, message) = refusal.wire();
            state.send(
                id,
                DaemonMsg::OperationError {
                    req,
                    kind,
                    message,
                    detail: None,
                },
            );
            return;
        }
    };
    state.broadcast_catalog();
    send_project_added(state, id, req, job.identity());
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let dest = job.dest().to_path_buf();
        let running = Arc::clone(&state);
        let _ = tokio::task::spawn_blocking(move || {
            crate::workspaces::project_clone::run(&running, &job)
        })
        .await;
        if let Some(task) = &task {
            state.end_task(task);
        }
        refresh_worktrees_and_broadcast(&state, dest).await;
    });
}

/// The task environment and helper binary of the holding a clone order made, when it has one.
fn task_env_of(
    state: &Arc<DaemonState>,
    task: &Option<micold_core::coordination::work_order::TaskId>,
) -> Option<(crate::access::task_tokens::TaskEnv, std::path::PathBuf)> {
    let env = state.task_tokens().env_of(task.as_ref()?)?;
    Some((env, crate::workspaces::project_clone::Job::helper_of(state)))
}

/// Refuse `NotReady` a request in a project whose clone is not ready (#2081, FR-006). Whether it
/// was refused.
fn refuse_not_ready(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    project: &std::path::Path,
) -> bool {
    if !crate::workspaces::project_clone::not_ready(state, project) {
        return false;
    }
    state.send(
        id,
        DaemonMsg::OperationError {
            req,
            kind: ErrorKind::NotReady,
            message: "the project's clone is not ready".into(),
            detail: None,
        },
    );
    true
}

fn send_project_added(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    identity: micold_core::workspaces::project_identity::ProjectIdentity,
) {
    let daemon = state.with_clones(|_, catalog| catalog.daemon_id().clone());
    state.send(
        id,
        DaemonMsg::OperationOk {
            req,
            result: OperationResult::ProjectAdded { daemon, identity },
        },
    );
}

/// Reply to a correlated RPC with an `IoFailed` error carrying the underlying error as detail.
fn send_io_error(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    req: u64,
    message: &str,
    e: &io::Error,
) {
    state.send(
        id,
        DaemonMsg::OperationError {
            req,
            kind: ErrorKind::IoFailed,
            message: message.into(),
            detail: Some(e.to_string()),
        },
    );
}

/// A plain-language message for a rejected display name (`RenameError` has no `Display`).
fn rename_error_message(err: micold_core::workspaces::project::RenameError) -> &'static str {
    use micold_core::workspaces::project::RenameError;
    match err {
        RenameError::Empty => "the name cannot be empty",
        RenameError::Whitespace => "the name cannot be only whitespace",
    }
}

/// Start a session off the connection loop (BUG-009 T125, FR-026a).
///
/// `start_session` is blocking twice over — it sources the user's environment-include script
/// (a subprocess, timeout configurable to 60 s) and forks a PTY — and it used to run on the loop
/// that answers this client's `Ping`. Here it runs on the blocking pool inside a spawned task, so
/// the loop keeps serving the connection for the whole start.
///
/// Three obligations the inline version met for free, met explicitly now:
/// - **Serialization**: the per-session gate, so two rapid starts cannot both see "not live" and
///   fork a process each.
/// - **Input ordering**: `finish_start` replays whatever was typed while the start ran, in arrival
///   order, and it runs on *every* outcome — a failed start must not strand held keystrokes
///   (protocol.md §7).
/// - **Reply ordering**: `reply` (Some for `SessionCreate`, None for `SessionStart`) is sent after
///   the start concludes, exactly where it was sent before.
///
/// A *failure*, by contrast, is announced regardless of `reply` (T087). The absent reply is
/// deliberate for the success case — a resume has no `SessionCreated` to send — but the reason a
/// start failed belongs to every client whatever asked for it, and the catalog is where it lives.
fn spawn_session_start(
    state: &Arc<DaemonState>,
    session: micold_core::sessions::session::SessionId,
    launch: LaunchMode,
    additional: micold_core::sessions::occupancy::Additional,
    reply: Option<(crate::platform::state::ClientId, u64, OperationResult)>,
    first_prompt: Option<String>,
) {
    let asked = tokio::time::Instant::now();
    let started = ops::start_session(state, session, launch, additional);
    let task_state = Arc::clone(state);
    tokio::spawn(async move {
        // `ops::start_session` announces the finished start to every connection loop.
        let running = started.await.unwrap_or(false);
        if let Some(text) = first_prompt.filter(|_| running) {
            // The answer does not wait for the CLI to be ready: the prompt is typed on a task of
            // its own (#2061 M6c3).
            let state = Arc::clone(&task_state);
            tokio::spawn(async move { ops::type_after_start(&state, session, &text, asked).await });
        }
        if let Some((client, req, result)) = reply {
            task_state.send(client, DaemonMsg::OperationOk { req, result });
            task_state.broadcast_catalog();
        }
    });
}

/// Answer a queue edit (#941 contracts/wire.md *Queue edits*) to `client` alone, and write the
/// delivery its lock section made, if any, off the connection loop.
fn answer_queue_change(
    state: &Arc<DaemonState>,
    client: crate::platform::state::ClientId,
    req: u64,
    changed: Result<
        (OperationResult, Option<crate::platform::state::Delivery>),
        micold_core::sessions::structured::input::QueueRefusal,
    >,
) {
    match changed {
        Ok((result, delivery)) => {
            state.send(client, DaemonMsg::OperationOk { req, result });
            if let Some(delivery) = delivery {
                let state = Arc::clone(state);
                tokio::task::spawn_blocking(move || {
                    let _ = state.deliver(delivery);
                });
            }
        }
        Err(why) => state.send(client, ack_or_refused(req, Err(why.to_string()))),
    }
}

/// Whether a terminal-only `request` to `process` of `session` is refused because it addresses a
/// structured session's AI process, which has no terminal (feature 938, FR-019). When it is, the
/// connection `client` is told why and nothing else is.
fn refuse_terminal_request(
    state: &DaemonState,
    client: u64,
    session: micold_core::sessions::session::SessionId,
    process: Option<SessionProcess>,
    request: RefusedRequest,
) -> bool {
    let refused = state.refuses_terminal_request(session, process);
    if refused {
        state.send(
            client,
            DaemonMsg::SessionRequestRefused {
                session,
                request,
                reason: "a structured session has no terminal: this request applies to terminal \
                         sessions and shell instances only"
                    .into(),
            },
        );
    }
    refused
}

/// Whether a `SessionStart`/`SessionRestart` is dropped because another session of the location
/// is live and the request is not explicit (feature 776, FR-013). Nothing is spawned or written;
/// the client learns the rule from the catalog and asks again with the flag (FR-016).
fn refuse_blocked_start(
    state: &DaemonState,
    session: micold_core::sessions::session::SessionId,
    additional: micold_core::sessions::occupancy::Additional,
) -> bool {
    let Some(refusal) = state.start_refusal(session, additional) else {
        return false;
    };
    tracing::warn!(session = %session.0, %refusal, "start refused");
    true
}

/// The error reply for a worktree created whose parent link could not be recorded (spec 1945):
/// `detail` names the worktree, which stays without a session.
fn link_failed(req: u64, dir_name: String, error: &str) -> DaemonMsg {
    DaemonMsg::OperationError {
        req,
        kind: ErrorKind::IoFailed,
        message: format!("the worktree's parent was not recorded: {error}"),
        detail: Some(dir_name),
    }
}

/// The error reply for a `spawn_blocking` task that itself failed (panicked / was cancelled) — an
/// internal fault, distinct from a git failure the task reported normally.
fn task_failed(req: u64, what: &str, join: &dyn std::fmt::Display) -> DaemonMsg {
    DaemonMsg::OperationError {
        req,
        kind: ErrorKind::Internal,
        message: format!("{what} task failed"),
        detail: Some(join.to_string()),
    }
}

/// How often the view stream wakes to check for new output. Between ticks, output is coalesced into
/// a single delta (the VT dirty flag collapses many wakeups into one), so a briefly-slow reader
/// never falls behind unbounded (spec SC — screen state is lossy and convergent, unlike input).
const FRAME_INTERVAL: std::time::Duration = std::time::Duration::from_millis(16);

/// Abort the current view stream (if any) and start streaming `(pty, framer)` to client `id`. Used
/// whenever the attached process changes — a new viewed session, a process attach, or a close/restart
/// that reattaches to the primary.
fn restart_view(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    current: &mut Option<tokio::task::JoinHandle<()>>,
    process: SessionProcess,
    pty: std::sync::Arc<crate::sessions::supervisor::PtySession>,
    framer: std::sync::Arc<std::sync::Mutex<crate::sessions::framer::Framer>>,
) {
    if let Some(prev) = current.take() {
        prev.abort();
    }
    if let Some(tx) = state.frame_sender(id) {
        *current = Some(tokio::spawn(stream_view(process, pty, framer, tx)));
    }
}

/// Point a client's single view (`SetViewedSession`) at `session`'s attached process. A structured
/// session's primary has no screen, only events (feature 938, R6): those stream the way a pane
/// streams them, as a one-member terminal set, so a single-pane window shows its transcript too
/// (BUG-1256). Any other process streams its screen through `view_stream`; the other is stopped,
/// and both are for no session.
fn show_single_view(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    view_stream: &mut Option<tokio::task::JoinHandle<()>>,
    terminal_streams: &mut TerminalStreams,
    viewed_terminals: &mut Vec<TerminalRef>,
    session: Option<micold_core::sessions::session::SessionId>,
) {
    // The rule that refuses a terminal request to it (FR-019): the attached process is the AI one.
    let structured = session.filter(|s| state.refuses_terminal_request(*s, None));
    *viewed_terminals = structured
        .map(|session| {
            vec![TerminalRef {
                session,
                process: SessionProcess::Primary,
            }]
        })
        .unwrap_or_default();
    sync_terminal_streams(state, id, terminal_streams, viewed_terminals);
    let screen = session.filter(|_| structured.is_none()).and_then(|s| {
        let process = state.attached_process(s)?;
        Some((process, state.live_session(s)?, state.session_framer(s)?))
    });
    match screen {
        Some((process, pty, framer)) => restart_view(state, id, view_stream, process, pty, framer),
        None => {
            if let Some(prev) = view_stream.take() {
                prev.abort();
            }
        }
    }
}

/// The most terminals one client may view at once (feature 484: the 6-pane cap).
const MAX_VIEWED: usize = 6;

/// A client's running terminal streams, each with the PTY it streams (to notice a restart), or
/// `None` for a structured session's event stream, which a restart continues (feature 938).
type TerminalStreams = HashMap<
    TerminalRef,
    (
        Option<std::sync::Arc<crate::sessions::supervisor::PtySession>>,
        tokio::task::JoinHandle<()>,
    ),
>;

/// Make `streams` exactly the live members of `wanted` (feature 484): stop the others, keep the
/// running ones (no new snapshot, so a pane does not flicker), start the missing ones. A terminal
/// that is not live yet is started when its session announces itself (see the `started_rx` arm).
fn sync_terminal_streams(
    state: &Arc<DaemonState>,
    id: crate::platform::state::ClientId,
    streams: &mut TerminalStreams,
    wanted: &[TerminalRef],
) {
    streams.retain(|t, (pty, handle)| {
        // A restart replaces the terminal's PTY: the stream of the old one would stay silent.
        let current = pty.as_ref().is_none_or(|pty| {
            state
                .terminal(*t)
                .is_some_and(|(live, _)| std::sync::Arc::ptr_eq(&live, pty))
        });
        let keep = wanted.contains(t) && !handle.is_finished() && current;
        if !keep {
            handle.abort();
        }
        keep
    });
    let Some(tx) = state.frame_sender(id) else {
        return;
    };
    for t in wanted {
        if streams.contains_key(t) {
            continue;
        }
        // A structured session's primary is its events, not a screen (feature 938, R6).
        if let Some(events) = state
            .event_stream(t.session)
            .filter(|_| t.process == SessionProcess::Primary)
        {
            let handle = tokio::spawn(stream_events(t.session, events, tx.clone()));
            streams.insert(*t, (None, handle));
            continue;
        }
        // One with no stream in this run yet but a saved event history is restored from it first,
        // off the runtime's threads (research R14). One that never ran has nothing to show.
        if t.process == SessionProcess::Primary
            && state.session_kind(t.session)
                == Some(micold_core::sessions::session::SessionKind::Structured)
            && state.has_saved_events(t.session)
        {
            let (state, session, tx) = (Arc::clone(state), t.session, tx.clone());
            let handle = tokio::spawn(async move {
                let loading = Arc::clone(&state);
                let events = tokio::task::spawn_blocking(move || {
                    loading.event_stream_loading(session, false)
                })
                .await
                .ok()
                .flatten();
                if let Some(events) = events {
                    stream_events(session, events, tx).await;
                }
            });
            streams.insert(*t, (None, handle));
            continue;
        }
        if let Some((pty, framer)) = state.terminal(*t) {
            let handle = tokio::spawn(stream_view(
                t.process,
                std::sync::Arc::clone(&pty),
                framer,
                tx.clone(),
            ));
            streams.insert(*t, (Some(pty), handle));
        }
    }
}

/// Stream one structured session's events to one client (feature 938, R6): the history as
/// `live: false` messages under the size limit, the first carrying `omitted`, then each later event
/// as its own `live: true` message. The snapshot and the subscription are taken together, so no
/// event is sent twice or missed; an event already in the snapshot is skipped all the same. A
/// viewer that falls behind is sent a fresh snapshot, from which it starts its log again, never a
/// gap. Ends when the client's channel closes or the task is aborted.
async fn stream_events(
    session: micold_core::sessions::session::SessionId,
    events: std::sync::Arc<crate::sessions::structured::EventStream>,
    tx: tokio::sync::mpsc::UnboundedSender<Frame<DaemonMsg>>,
) {
    let send = |omitted, events, live| {
        tx.send(Frame::Control(DaemonMsg::StructuredEvents {
            session,
            omitted,
            events,
            live,
        }))
        .is_ok()
    };
    loop {
        let (omitted, history, mut live) = events.subscribe();
        let mut last = history.last().map(|e| e.seq);
        let messages = crate::sessions::structured::history_messages(session, history);
        for (i, events) in messages.into_iter().enumerate() {
            if !send(if i == 0 { omitted } else { 0 }, events, false) {
                return;
            }
        }
        loop {
            let event = match live.recv().await {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(missed)) => {
                    tracing::debug!(session = %session.0, missed, "a structured viewer lagged; resending its snapshot");
                    break;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            };
            if last.is_some_and(|seq| event.seq <= seq) {
                continue;
            }
            last = Some(event.seq);
            if !send(
                0,
                vec![crate::sessions::structured::on_wire(session, event)],
                true,
            ) {
                return;
            }
        }
    }
}

/// Stream grid frames for one viewed session to one client. Sends a full snapshot first (attach /
/// reattach semantics, FR-014/FR-017 — the client gets the current screen, not a replay), then
/// coalesced deltas whenever the VT reports new output. Ends when the client's channel closes
/// (disconnect) or the task is aborted (view changed / connection ended).
async fn stream_view(
    process: SessionProcess,
    pty: std::sync::Arc<crate::sessions::supervisor::PtySession>,
    framer: std::sync::Arc<std::sync::Mutex<crate::sessions::framer::Framer>>,
    tx: tokio::sync::mpsc::UnboundedSender<Frame<DaemonMsg>>,
) {
    // Full snapshot on first view — the whole current screen, however long the client was away.
    // Read the change count first: a change during the snapshot only costs one extra delta.
    let mut seen = pty.signals().changes();
    let mut viewer = crate::sessions::framer::Viewer::default();
    let mut snapshot =
        framer
            .lock()
            .expect("framer poisoned")
            .frame_for(&mut viewer, pty.term(), true, None);
    snapshot.process = process;
    if tx.send(Frame::Grid(snapshot)).is_err() {
        return; // client already gone
    }

    let mut ticker = tokio::time::interval(FRAME_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        // Only frame when there is new output; a clean tick sends nothing. The count is per
        // stream: another client viewing this terminal must still see the change.
        let now = pty.signals().changes();
        if now != seen {
            seen = now;
            let mut delta = framer.lock().expect("framer poisoned").frame_for(
                &mut viewer,
                pty.term(),
                false,
                None,
            );
            delta.process = process;
            if tx.send(Frame::Grid(delta)).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod create_error_tests {
    //! BUG-003 item 3 — the drift gate.
    //!
    //! Both surfaces that report a directory clash build their text from `explain_directory_taken`,
    //! and this is what says so of *this* one. The form's half is structural — it renders the two
    //! fields — but nothing stopped an edit here from writing a sentence again, which is exactly
    //! what had happened: `BranchInUse` was moved into core after BUG-001 and the arm one lower was
    //! left saying "a worktree with that name already exists", naming neither the folder nor the
    //! remedy.

    use super::*;

    #[test]
    fn a_directory_clash_is_reported_in_cores_own_words() {
        let dir = std::path::PathBuf::from("/repo/.claude/worktrees/feat-login");
        let (kind, message, detail) =
            describe_create_error(CreateError::DuplicateDir { dir: dir.clone() });

        assert_eq!(kind, ErrorKind::AlreadyExists);
        assert_eq!(message, explain_directory_taken(&dir).to_string());
        assert_eq!(detail, None);
    }

    /// …which means it names the folder and says what to do — the two things the hand-written
    /// version did not. Asserted against the *content* as well as against the source, because an
    /// equality with core would still pass if core's sentence lost either half.
    #[test]
    fn a_directory_clash_names_the_folder_and_offers_a_remedy() {
        let (_, message, _) = describe_create_error(CreateError::DuplicateDir {
            dir: std::path::PathBuf::from("/repo/.claude/worktrees/feat-login"),
        });
        assert!(message.contains("feat-login"), "{message}");
        assert!(message.contains("Choose a different name"), "{message}");
    }

    /// Spec 1945 D2: a reserved name is the caller's mistake, said in core's words.
    #[test]
    fn the_reserved_name_is_an_invalid_input_in_cores_own_words() {
        let (kind, message, detail) = describe_create_error(CreateError::ReservedName {
            dir: "default".into(),
        });
        assert_eq!(kind, ErrorKind::InvalidInput);
        assert_eq!(message, explain_reserved_name("default"));
        assert_eq!(detail, None);
    }
}

#[cfg(test)]
mod link_failure_tests {
    use super::*;

    /// The app path never names a parent today, so the daemon cannot reach this reply through a
    /// real create; it is pinned here as the reply for the failure the op reports.
    #[test]
    fn a_failed_link_write_is_an_io_failure_naming_the_worktree() {
        let reply = link_failed(7, "feat-x".into(), "disk full");
        let DaemonMsg::OperationError {
            req,
            kind,
            message,
            detail,
        } = reply
        else {
            panic!("expected an operation error");
        };
        assert_eq!((req, kind), (7, ErrorKind::IoFailed));
        assert_eq!(detail.as_deref(), Some("feat-x"));
        assert!(message.contains("disk full"), "{message}");
    }
}
