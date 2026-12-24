//! The remote helper: `micold-daemon remote bridge | status | stop | prune | prepare-link | hold-link` (feature 489, contracts/ssh-transport.md; `prepare-link`: #1725, contracts/dial.md; `hold-link`: #1726).
//!
//! The client runs these over `ssh` on the host this daemon lives on. `bridge` is the whole
//! transport: it connects the `ssh` child's stdin and stdout to the daemon's own local endpoint,
//! starting the daemon first when none is listening. It never speaks the protocol and never writes
//! anything to stdout but relayed bytes. Like `status-line`, it runs before the runtime, the log and
//! the singleton of a daemon.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use micold_core::fleet::connect::{dial, SPAWN_TIMEOUT};
use micold_core::fleet::endpoint::Endpoint;
use micold_core::fleet::ssh::status::{RemoteStatus, EXIT_SESSIONS_RUNNING, EXIT_UNKNOWN};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

/// How long a spawned daemon is given before another is spawned, as `connect_or_spawn`.
const RESPAWN_AFTER: Duration = Duration::from_secs(1);

/// Entry point for `remote <subcommand> ...`: the process exit code.
pub fn main(args: &[OsString]) -> i32 {
    let sub = args.first().and_then(|a| a.to_str()).unwrap_or("");
    match sub {
        "bridge" => match run_bridge() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("micold-daemon remote bridge: {e}");
                1
            }
        },
        "prune" => {
            let keep = args
                .get(1)
                .filter(|a| a.to_str() == Some("--keep"))
                .and_then(|_| args.get(2))
                .and_then(|n| n.to_str())
                .and_then(|n| n.parse::<usize>().ok());
            let Some(keep) = keep else {
                eprintln!("usage: micold-daemon remote prune --keep <n>");
                return 2;
            };
            match prune_self(keep) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("micold-daemon remote prune: {e}");
                    1
                }
            }
        }
        "status" => run_status(),
        "stop" => run_stop(),
        "prepare-link" if args.len() == 1 => run_prepare_link(),
        "hold-link" if args.len() == 1 => hold_link(io::stdin().lock(), &mut io::stdout()),
        _ => {
            eprintln!(
                "usage: micold-daemon remote bridge | status | stop | prune --keep <n> | prepare-link | hold-link"
            );
            2
        }
    }
}

/// How long `stop` waits for the endpoint to stop accepting.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);
/// `stop` exit code: the daemon was told to end but still accepts.
const EXIT_STOP_TIMEOUT: i32 = 5;

/// What `stop` does for a daemon whose status reads `status`.
#[derive(Debug, PartialEq, Eq)]
pub enum StopDecision {
    /// No session runs: end the process with this pid.
    End(u32),
    /// `running` sessions run: end nothing.
    Sessions(u32),
    /// Nothing proves there are none: end nothing.
    Unknown,
}

/// The one rule that ends a daemon: its status proves zero running sessions.
pub fn decide_stop(status: Option<&RemoteStatus>) -> StopDecision {
    match status {
        Some(s) if s.running_sessions == 0 => StopDecision::End(s.pid),
        Some(s) => StopDecision::Sessions(s.running_sessions),
        None => StopDecision::Unknown,
    }
}

/// What `remote status` prints for the daemon on `endpoint`: its one JSON line (stdout, which the
/// client parses, `link` object included) and, when it has an orchestrator link, the link's state
/// and refusal reason in words (stderr, #1725 FR-012). `None` when nothing proves a daemon runs
/// there.
pub fn status_lines(endpoint: &Endpoint) -> Option<(String, Option<String>)> {
    let status = crate::fleet::runtime_status::read(endpoint)?;
    let words = status.link.as_ref().map(|link| match link.detail.as_str() {
        "" => format!("orchestrator link: {}", link.state),
        detail => format!("orchestrator link: {}: {detail}", link.state),
    });
    Some((status.to_json(), words))
}

fn run_status() -> i32 {
    let Ok(endpoint) = micold_core::fleet::endpoint::resolve_pinned() else {
        return EXIT_UNKNOWN;
    };
    match status_lines(&endpoint) {
        Some((json, words)) => {
            println!("{json}");
            if let Some(words) = words {
                eprintln!("{words}");
            }
            0
        }
        None => EXIT_UNKNOWN,
    }
}

fn run_stop() -> i32 {
    let Ok(endpoint) = micold_core::fleet::endpoint::resolve_pinned() else {
        return EXIT_UNKNOWN;
    };
    let status = crate::fleet::runtime_status::read(&endpoint);
    match decide_stop(status.as_ref()) {
        StopDecision::Sessions(running) => {
            eprintln!("micold-daemon remote stop: {running} session(s) are running; not stopped");
            EXIT_SESSIONS_RUNNING
        }
        StopDecision::Unknown => {
            eprintln!(
                "micold-daemon remote stop: the daemon's sessions are not known; not stopped"
            );
            EXIT_UNKNOWN
        }
        StopDecision::End(_) => match micold_core::fleet::spawn::stop_running_daemon(&endpoint) {
            Ok(_) => {
                let deadline = Instant::now() + STOP_TIMEOUT;
                while micold_core::fleet::spawn::running_daemon_pid(&endpoint).is_some() {
                    if Instant::now() >= deadline {
                        return EXIT_STOP_TIMEOUT;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                0
            }
            Err(e) => {
                eprintln!("micold-daemon remote stop: {e}");
                1
            }
        },
    }
}

/// `prepare-link`: the remote end of the orchestrator link's forward, made ready in the pinned
/// runtime directory, printed as the one line on stdout.
fn run_prepare_link() -> i32 {
    #[cfg(unix)]
    {
        prepare_link_command(
            || micold_core::fleet::endpoint::resolve_pinned().map(|e| e.socket_path),
            &mut io::stdout(),
            &mut io::stderr(),
        )
    }
    #[cfg(not(unix))]
    {
        eprintln!("micold-daemon remote prepare-link: Unix remotes only");
        1
    }
}

/// The command with its pinned socket path resolver injected: the runtime directory is the
/// socket path's parent; a resolver that fails is reported like any other refusal.
#[cfg(unix)]
pub fn prepare_link_command<E: std::fmt::Display>(
    resolve: impl FnOnce() -> Result<std::path::PathBuf, E>,
    out: &mut impl io::Write,
    err: &mut impl io::Write,
) -> i32 {
    match resolve() {
        Ok(socket) => {
            let dir = socket.parent().map(Path::to_path_buf).unwrap_or_default();
            prepare_link_report(&dir, out, err)
        }
        Err(e) => {
            let _ = writeln!(err, "micold-daemon remote prepare-link: {e}");
            1
        }
    }
}

/// Runs `prepare_link_at` and reports it the way the command does: the path as one line on `out`
/// and exit 0, or the cause on `err` and exit 1.
#[cfg(unix)]
pub fn prepare_link_report(dir: &Path, out: &mut impl io::Write, err: &mut impl io::Write) -> i32 {
    match prepare_link_at(dir) {
        Ok(path) => {
            let _ = writeln!(out, "{}", path.display());
            0
        }
        Err(e) => {
            let _ = writeln!(err, "micold-daemon remote prepare-link: {e}");
            1
        }
    }
}

/// The remote end of the link's forward in the runtime directory `dir` (#1725, research R3):
/// creates it `0700` or verifies an existing one (owner and mode, never repaired), removes
/// `orchestrator.sock` whenever it exists, and returns its path. A listener there is the user's
/// own earlier forward (the directory is owner-only); the new forward replaces it.
#[cfg(unix)]
pub fn prepare_link_at(dir: &Path) -> io::Result<std::path::PathBuf> {
    micold_core::fleet::endpoint::guard_runtime_dir(dir)?;
    let path = dir.join("orchestrator.sock");
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(path),
        Err(e) => Err(e),
    }
}

/// `hold-link` (#1726, FR-007): the remote command of the link holder. `ready` means the session is
/// up; ssh may start this before the server confirms the link's `-R`, and a refused forward then
/// ends the session (`ExitOnForwardFailure=yes`), which the client sees as the holder ending. It
/// opens no daemon connection: it holds the ssh session, and so the forward, until stdin ends.
pub fn hold_link(mut stdin: impl io::Read, out: &mut impl io::Write) -> i32 {
    if writeln!(out, "ready").and_then(|()| out.flush()).is_err() {
        return 1;
    }
    let _ = io::copy(&mut stdin, &mut io::sink());
    0
}

fn run_bridge() -> io::Result<()> {
    // The daemon this starts must bind the pinned endpoint the bridge resolved, which ignores
    // `XDG_RUNTIME_DIR`; removing it here, while single-threaded, makes the daemon's own `resolve`
    // pick the same one (research R2).
    std::env::remove_var("XDG_RUNTIME_DIR");
    let endpoint = micold_core::fleet::endpoint::resolve_pinned()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    // A start the script refused leaves its result in the data directory: the bridge relays the
    // failure block on stderr (the SSH client shows it) instead of waiting out the timeout.
    let since_secs = micold_core::fleet::startup_result::now_secs();
    let data_dir = daemon_data_dir();
    let result = runtime.block_on(bridge(
        &endpoint,
        tokio::io::stdin(),
        tokio::io::stdout(),
        || micold_core::fleet::spawn::spawn_detached_daemon().map(|_| ()),
        || {
            data_dir
                .as_deref()
                .and_then(|dir| micold_core::fleet::startup_result::fresh_refusal(dir, since_secs))
        },
        SPAWN_TIMEOUT,
    ));
    // `tokio::io::stdin` reads on the blocking pool; a normal drop would wait for that read, so a
    // daemon-initiated close would not end this process until the client closed its side.
    runtime.shutdown_background();
    result
}

/// The data directory the daemon this bridge starts will use: the one its configuration file names
/// (a container's `daemon.toml` points at the image's state directory, which an SSH session's
/// environment does not carry), else the process's own.
fn daemon_data_dir() -> Option<std::path::PathBuf> {
    let own = micold_core::platform::paths::data_dir();
    let defaults = crate::platform::config_load::DefaultLocations::system(own.clone());
    crate::platform::config_load::load_startup(
        &crate::platform::config_load::StartupArgs::default(),
        &crate::platform::settings::process_env,
        &defaults,
    )
    .ok()
    .and_then(|startup| startup.settings.data_dir)
    .or(own)
}

/// Relay `input` to the daemon at `endpoint` and its answers to `output`, byte for byte, until
/// either side closes. `start` spawns a detached daemon; it is called when nothing accepts, again
/// after [`RESPAWN_AFTER`], until `timeout`. `refused` returns the failure block of a start the
/// start script refused, which ends the wait with that text as the error (#1533, US4.1).
pub async fn bridge<I, O>(
    endpoint: &Endpoint,
    mut input: I,
    mut output: O,
    mut start: impl FnMut() -> io::Result<()>,
    refused: impl Fn() -> Option<String>,
    timeout: Duration,
) -> io::Result<()>
where
    I: AsyncRead + Unpin,
    O: AsyncWrite + Unpin,
{
    let deadline = Instant::now() + timeout;
    let mut backoff = Duration::from_millis(10);
    let mut started: Option<Instant> = None;
    let stream = loop {
        if let Some(stream) = dial(endpoint).await? {
            break stream;
        }
        if started.is_none_or(|at| at.elapsed() >= RESPAWN_AFTER) {
            start()?;
            started = Some(Instant::now());
        }
        if let Some(block) = refused() {
            return Err(io::Error::other(block));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the daemon did not start accepting on {} within {timeout:?}",
                    endpoint.socket_path.display()
                ),
            ));
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_millis(250));
    };
    let (mut from_daemon, mut to_daemon) = tokio::io::split(stream);
    tokio::select! {
        _ = tokio::io::copy(&mut input, &mut to_daemon) => {}
        _ = tokio::io::copy(&mut from_daemon, &mut output) => {}
    }
    output.flush().await?;
    Ok(())
}

fn prune_self(keep: usize) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("the helper has no directory"))?;
    let root = dir
        .parent()
        .ok_or_else(|| io::Error::other("the helper's directory has no parent"))?;
    prune(root, dir.file_name().unwrap_or_default(), keep)
}

/// Remove the build directories of `root` except `current` and the `keep - 1` most recently
/// modified others. A directory that cannot be removed is left, not an error: pruning is housekeeping.
pub fn prune(root: &Path, current: &std::ffi::OsStr, keep: usize) -> io::Result<()> {
    let mut others: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_name() == current || !entry.file_type()?.is_dir() {
            continue;
        }
        let modified = entry
            .metadata()?
            .modified()
            .unwrap_or(std::time::UNIX_EPOCH);
        others.push((modified, entry.path()));
    }
    others.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, path) in others.into_iter().skip(keep.saturating_sub(1)) {
        let _ = std::fs::remove_dir_all(path);
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixListener;

    fn endpoint(dir: &Path) -> Endpoint {
        Endpoint {
            socket_path: dir.join("d.sock"),
            lock_path: dir.join("d.lock"),
        }
    }

    /// An echo "daemon": answers whatever it reads with the same bytes.
    fn echo_daemon(listener: UnixListener) {
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 64];
                    while let Ok(n) = s.read(&mut buf).await {
                        if n == 0 || s.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
    }

    async fn relay_once(ep: &Endpoint, mut start: impl FnMut() -> io::Result<()>) -> Vec<u8> {
        let (mut client, near) = tokio::io::duplex(64);
        let (out_w, mut out_r) = tokio::io::duplex(64);
        let relay = bridge(ep, near, out_w, &mut start, || None, Duration::from_secs(5));
        let user = async move {
            client.write_all(b"hello").await.unwrap();
            let mut got = [0u8; 5];
            out_r.read_exact(&mut got).await.unwrap();
            drop(client);
            got.to_vec()
        };
        let (done, got) = tokio::join!(relay, user);
        done.unwrap();
        got
    }

    #[tokio::test]
    async fn bytes_reach_a_running_daemon_and_come_back_without_starting_another() {
        let dir = tempfile::tempdir().unwrap();
        let ep = endpoint(dir.path());
        echo_daemon(UnixListener::bind(&ep.socket_path).unwrap());
        let starts = AtomicUsize::new(0);
        let got = relay_once(&ep, || {
            starts.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .await;
        assert_eq!(got, b"hello");
        assert_eq!(
            starts.load(Ordering::SeqCst),
            0,
            "a running daemon is reused"
        );
    }

    #[tokio::test]
    async fn a_daemon_is_started_when_none_listens() {
        let dir = tempfile::tempdir().unwrap();
        let ep = endpoint(dir.path());
        let starts = AtomicUsize::new(0);
        let path = ep.socket_path.clone();
        let got = relay_once(&ep, || {
            starts.fetch_add(1, Ordering::SeqCst);
            // Stand in for the spawned daemon: it binds the endpoint.
            echo_daemon(UnixListener::bind(&path)?);
            Ok(())
        })
        .await;
        assert_eq!(got, b"hello");
        assert_eq!(starts.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn no_daemon_ever_accepting_times_out_naming_the_endpoint() {
        let dir = tempfile::tempdir().unwrap();
        let ep = endpoint(dir.path());
        let (_keep, input) = tokio::io::duplex(8);
        let (output, _out) = tokio::io::duplex(8);
        let err = bridge(
            &ep,
            input,
            output,
            || Ok(()),
            || None,
            Duration::from_millis(100),
        )
        .await
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert!(err.to_string().contains("d.sock"));
    }

    /// US4.1 (SSH): a start the script refused ends the wait with the failure block, long before
    /// the timeout.
    #[tokio::test]
    async fn a_refused_start_is_relayed_as_the_failure_block_not_a_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let ep = endpoint(dir.path());
        let (_keep, input) = tokio::io::duplex(8);
        let (output, _out) = tokio::io::duplex(8);
        let err = bridge(
            &ep,
            input,
            output,
            || Ok(()),
            || Some("start script failed: exit status 1\noops".to_string()),
            Duration::from_secs(30),
        )
        .await
        .unwrap_err();
        assert!(err
            .to_string()
            .starts_with("start script failed: exit status 1"));
    }

    fn status(running: u32) -> RemoteStatus {
        crate::fleet::runtime_status::snapshot(
            &Endpoint {
                socket_path: "s".into(),
                lock_path: "l".into(),
            },
            running,
            None,
        )
    }

    #[test]
    fn only_a_status_proving_no_sessions_ends_the_daemon() {
        let idle = status(0);
        assert_eq!(decide_stop(Some(&idle)), StopDecision::End(idle.pid));
        assert_eq!(decide_stop(Some(&status(3))), StopDecision::Sessions(3));
        assert_eq!(decide_stop(None), StopDecision::Unknown);
    }

    #[test]
    fn prune_keeps_the_current_build_and_the_newest_others() {
        let dir = tempfile::tempdir().unwrap();
        let now = std::time::SystemTime::now();
        for (name, age) in [("cur", 0u64), ("a", 10), ("b", 20), ("c", 30)] {
            let p = dir.path().join(name);
            std::fs::create_dir(&p).unwrap();
            let f = std::fs::File::open(&p).unwrap();
            f.set_modified(now - Duration::from_secs(age * 1000))
                .unwrap();
        }
        prune(dir.path(), std::ffi::OsStr::new("cur"), 2).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["a", "cur"], "current plus the newest other");
    }
}
