//! #1742 M4 (T038, US3, FR-007, FR-008, SC-003, SC-004): a stop signal makes `/readyz` fail, stops
//! the listeners, tells each client to reconnect (`going_away`, then close 1012), lets a request in
//! hand finish, and exits within the deadline whatever a peer or a write does. The signal is a test
//! trigger and the deadline a few hundred milliseconds; every duration asserted is measured.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::platform::client_api::messages::{ContentEntry, Snapshot};
use micold_core::platform::metrics::{Metrics, RefusalKind};
use micold_daemon::fleet::carrier::ws_stream::CLOSE_GOING_AWAY;
use micold_orchestrator::fleet::directory::{ApiError, LinkDirectory};
use micold_orchestrator::platform::ops::{serve_ops, Readiness};
use micold_orchestrator::platform::shutdown::Shutdown;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::support::{announcement, within, FakeDaemon};
use crate::ws_support::{fast, serve, Api, Ws, ALLOWED};

/// A directory whose `list_providers` waits for the test: a request that is in hand while the
/// signal arrives.
#[derive(Default)]
struct Gated {
    /// Notified when a request reached the directory.
    entered: Notify,
    /// The test lets the waiting request go.
    release: Notify,
    /// Never let it go.
    stuck: AtomicBool,
}

impl LinkDirectory for Gated {
    fn list(&self) -> BoxFuture<'_, Snapshot> {
        async { Snapshot::default() }.boxed()
    }

    fn read_session<'a>(
        &'a self,
        _daemon: &'a str,
        _project: &'a str,
        _session: &'a str,
        _raw: bool,
    ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
        async { Ok(Vec::new()) }.boxed()
    }

    fn changed(&self) -> BoxFuture<'_, ()> {
        std::future::pending().boxed()
    }

    fn list_providers<'a>(
        &'a self,
        _daemon: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, ApiError>> {
        async move {
            self.entered.notify_one();
            if self.stuck.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            self.release.notified().await;
            Ok(vec!["claude".to_owned()])
        }
        .boxed()
    }
}

/// A shutdown with a short deadline that records when the watchdog forced the exit.
fn short(deadline: Duration) -> (Shutdown, Arc<Mutex<Option<Instant>>>) {
    let forced = Arc::new(Mutex::new(None));
    let record = Arc::clone(&forced);
    let shutdown = Shutdown::with_deadline(deadline, move || {
        *record.lock().unwrap() = Some(Instant::now());
    });
    (shutdown, forced)
}

fn options(shutdown: &Shutdown, metrics: &Arc<Metrics>) -> ApiOptions {
    ApiOptions {
        shutdown: shutdown.clone(),
        metrics: Arc::clone(metrics),
        ..fast()
    }
}

async fn get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: h\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    within("the HTTP reply", stream.read_to_string(&mut reply))
        .await
        .unwrap();
    reply
}

/// Wait until connecting to `addr` is refused: the listener is gone.
async fn until_refused(addr: SocketAddr) {
    let started = Instant::now();
    while TcpStream::connect(addr).await.is_ok() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{addr} still accepts after the stop signal"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// US3.1: `/readyz` answers 503 from the signal on, `/healthz` and `/metrics` keep answering, and
/// the gauge reads 1.
#[tokio::test]
async fn readyz_fails_and_metrics_reports_shutting_down() {
    let (shutdown, _forced) = short(Duration::from_secs(60));
    let metrics = Arc::new(Metrics::default());
    let readiness = Arc::new(Readiness::default());
    readiness.set_registry_loaded();
    readiness.set_link_bound();
    shutdown.report_to(Arc::clone(&readiness), Arc::clone(&metrics));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve_ops(listener, readiness, Arc::clone(&metrics)));

    assert!(get(addr, "/readyz").await.starts_with("HTTP/1.1 200 "));
    assert!(get(addr, "/metrics")
        .await
        .contains("micold_orchestrator_shutting_down 0\n"));
    shutdown.trigger();
    assert!(get(addr, "/readyz").await.starts_with("HTTP/1.1 503 "));
    assert!(get(addr, "/healthz").await.starts_with("HTTP/1.1 200 "));
    let scraped = get(addr, "/metrics").await;
    assert!(scraped.starts_with("HTTP/1.1 200 "), "{scraped}");
    assert!(
        scraped.contains("micold_orchestrator_shutting_down 1\n"),
        "{scraped}"
    );
    shutdown.finished();
}

/// US3.1, US3.2, SC-004: a connected client is told to reconnect (`going_away`, no `id`) and the
/// socket closes 1012; the listener then accepts nobody.
#[tokio::test]
async fn a_client_gets_going_away_then_1012_and_no_new_connection_is_accepted() {
    let (shutdown, _forced) = short(Duration::from_secs(60));
    let metrics = Arc::new(Metrics::default());
    let addr = serve(Arc::new(Gated::default()), options(&shutdown, &metrics)).await;
    let mut ws = Ws::connect(addr, Some(ALLOWED)).await.unwrap();

    shutdown.trigger();
    let notice = ws.next().await;
    assert_eq!(notice, json!({"type": "going_away"}));
    assert_eq!(ws.closed_code().await, Some(CLOSE_GOING_AWAY));
    until_refused(addr).await;
    within("the drain finishes", shutdown.wait_for_tasks()).await;
    shutdown.finished();
}

/// US3.1 (FR-009): a socket accepted before the signal that upgrades after it is refused with the
/// notice and 1012, and counted `shutting_down`.
#[tokio::test]
async fn a_connection_racing_the_stop_is_refused_and_counted() {
    let (shutdown, _forced) = short(Duration::from_secs(60));
    let metrics = Arc::new(Metrics::default());
    let addr = serve(Arc::new(Gated::default()), options(&shutdown, &metrics)).await;
    // Accepted, its handshake not yet sent.
    let stream = TcpStream::connect(addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    shutdown.trigger();
    let mut request = format!("ws://{addr}/api/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("origin", ALLOWED.parse().unwrap());
    let (socket, _) = tokio_tungstenite::client_async(request, stream)
        .await
        .expect("the upgrade completes: the refusal is a WebSocket close");
    let mut ws = Ws(socket);
    assert_eq!(ws.next().await, json!({"type": "going_away"}));
    assert_eq!(ws.closed_code().await, Some(CLOSE_GOING_AWAY));
    assert_eq!(metrics.refusals(RefusalKind::ShuttingDown), 1);
    shutdown.finished();
}

/// US3.3: a request in hand when the signal arrives completes and its answer is delivered; only
/// then does the client get the notice, and the drain waits for it.
#[tokio::test]
async fn a_request_in_hand_completes_and_its_answer_is_delivered_before_the_drain_ends() {
    let (shutdown, _forced) = short(Duration::from_secs(60));
    let directory = Arc::new(Gated::default());
    let metrics = Arc::new(Metrics::default());
    let addr = serve(
        Arc::clone(&directory) as Arc<dyn LinkDirectory>,
        options(&shutdown, &metrics),
    )
    .await;
    let mut ws = Ws::connect(addr, Some(ALLOWED)).await.unwrap();
    ws.send(json!({"id": 7, "type": "list_providers", "daemon": "d"}))
        .await;
    within(
        "the request reaches the directory",
        directory.entered.notified(),
    )
    .await;

    shutdown.trigger();
    let drained = tokio::spawn({
        let shutdown = shutdown.clone();
        async move { shutdown.wait_for_tasks().await }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !drained.is_finished(),
        "the drain ended with a request in hand"
    );

    directory.release.notify_one();
    let answer = ws.next().await;
    assert_eq!(answer["id"], 7, "{answer}");
    assert_eq!(answer["type"], "providers", "{answer}");
    assert_eq!(ws.next().await, json!({"type": "going_away"}));
    assert_eq!(ws.closed_code().await, Some(CLOSE_GOING_AWAY));
    within("the drain finishes", drained).await.unwrap();
    shutdown.finished();
}

/// US3.4, SC-003, FR-008: a request that never finishes does not keep the process past the
/// deadline: the watchdog forces the exit, measured from the first signal; a second signal
/// midway changes nothing.
#[tokio::test]
async fn a_stuck_request_is_cut_off_at_the_deadline_from_the_first_signal() {
    const DEADLINE: Duration = Duration::from_secs(2);
    let (shutdown, forced) = short(DEADLINE);
    let directory = Arc::new(Gated::default());
    directory.stuck.store(true, Ordering::SeqCst);
    let metrics = Arc::new(Metrics::default());
    let addr = serve(
        Arc::clone(&directory) as Arc<dyn LinkDirectory>,
        options(&shutdown, &metrics),
    )
    .await;
    let mut ws = Ws::connect(addr, Some(ALLOWED)).await.unwrap();
    ws.send(json!({"id": 1, "type": "list_providers", "daemon": "d"}))
        .await;
    within(
        "the request reaches the directory",
        directory.entered.notified(),
    )
    .await;

    let signalled = Instant::now();
    assert!(shutdown.trigger());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!shutdown.trigger(), "a second signal is ignored");
    let started = Instant::now();
    let forced_at = loop {
        if let Some(at) = *forced.lock().unwrap() {
            break at;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "never forced");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let elapsed = forced_at.duration_since(signalled);
    assert!(
        elapsed >= DEADLINE,
        "forced after {elapsed:?}, before the deadline"
    );
    // From the first signal, not the second (which came 1.5 s in, so a deadline measured from it
    // would pass 3.5 s): a full second of margin for a slow runner.
    assert!(
        elapsed < Duration::from_secs(3),
        "forced after {elapsed:?}: the deadline moved with the second signal"
    );
    let drain = tokio::time::timeout(Duration::from_millis(100), shutdown.wait_for_tasks()).await;
    assert!(
        drain.is_err(),
        "the stuck request was waited for, not dropped"
    );
}

/// The whole orchestrator: a client and a linked daemon are told to go, the unix link closes, and
/// `run` returns `Ok` with the drain finished and the watchdog stood down.
#[tokio::test]
async fn the_orchestrator_drains_clients_and_links_and_returns() {
    let (shutdown, forced) = short(Duration::from_secs(30));
    let metrics = Arc::new(Metrics::default());
    let api = Api::start_with(options(&shutdown, &metrics)).await;
    let mut daemon = FakeDaemon::link(&api.orchestrator, &announcement("d1")).await;
    let mut ws = api.client().await;

    let signalled = Instant::now();
    shutdown.trigger();
    assert_eq!(ws.next().await, json!({"type": "going_away"}));
    assert_eq!(ws.closed_code().await, Some(CLOSE_GOING_AWAY));
    daemon.expect_closed().await;
    api.orchestrator
        .exited()
        .await
        .expect("a drained orchestrator returns Ok");
    assert!(
        signalled.elapsed() < Duration::from_secs(20),
        "the drain took {:?}",
        signalled.elapsed()
    );
    assert!(
        forced.lock().unwrap().is_none(),
        "the watchdog fired on a clean drain"
    );
}

/// A registry store whose `save` blocks until the test lets it go: a write stuck on a slow disk
/// or a database that does not answer.
struct Stalling {
    inner: micold_core::fleet::store::JsonRegistryStore,
    stall: AtomicBool,
    /// Set when a `save` is blocked.
    entered: AtomicBool,
}

impl micold_core::fleet::store::RegistryStore for Stalling {
    fn load(
        &self,
    ) -> Result<Vec<micold_core::fleet::record::DaemonRecord>, micold_core::fleet::store::StoreError>
    {
        self.inner.load()
    }

    fn save(
        &self,
        records: &[micold_core::fleet::record::DaemonRecord],
    ) -> Result<(), micold_core::fleet::store::StoreError> {
        if self.stall.load(Ordering::SeqCst) {
            self.entered.store(true, Ordering::SeqCst);
            while self.stall.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self.inner.save(records)
    }
}

/// Lets a stalled write go when the test ends, passing or not: a failed assert must not leave the
/// saving thread blocked for the runtime to wait on.
struct Release(Arc<Stalling>);

impl Drop for Release {
    fn drop(&mut self) {
        self.0.stall.store(false, Ordering::SeqCst);
    }
}

/// US3.4, SC-003, FR-008 (review A F1): the watchdog covers the whole exit, not only the wait for
/// the connection tasks. Every client and link is gone, yet the saving thread is stuck in a write
/// that is joined as the orchestrator ends: the watchdog still forces the exit at the deadline.
/// (It stood down before this step, so a stuck write hung the process until SIGKILL.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_stuck_after_the_connections_drained_is_cut_off_at_the_deadline() {
    const DEADLINE: Duration = Duration::from_secs(2);
    let (shutdown, forced) = short(DEADLINE);
    let metrics = Arc::new(Metrics::default());
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let store = Arc::new(Stalling {
        inner: micold_core::fleet::store::JsonRegistryStore::in_data_dir(dir.path()),
        stall: AtomicBool::new(false),
        entered: AtomicBool::new(false),
    });
    let api = Api::start_on(
        options(&shutdown, &metrics),
        dir,
        Arc::clone(&store) as Arc<dyn micold_core::fleet::store::RegistryStore>,
    )
    .await;
    let _release = Release(Arc::clone(&store));
    store.stall.store(true, Ordering::SeqCst);
    // Linking changes the registry: the write that blocks.
    let mut daemon = FakeDaemon::link(&api.orchestrator, &announcement("d1")).await;
    let started = Instant::now();
    while !store.entered.load(Ordering::SeqCst) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "no write reached the store"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let signalled = Instant::now();
    shutdown.trigger();
    daemon.expect_closed().await;
    let forced_at = loop {
        if let Some(at) = *forced.lock().unwrap() {
            break at;
        }
        assert!(
            signalled.elapsed() < Duration::from_secs(10),
            "the watchdog never forced the exit: it stood down before the write ended"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let elapsed = forced_at.duration_since(signalled);
    assert!(
        elapsed >= DEADLINE,
        "forced after {elapsed:?}, before the deadline"
    );
    assert!(elapsed < Duration::from_secs(5), "forced after {elapsed:?}");
    // Let the write go so the orchestrator ends and the test does not leak the thread.
    store.stall.store(false, Ordering::SeqCst);
    api.orchestrator
        .exited()
        .await
        .expect("it returns once the write ends");
}

/// A unix-socket relay between a real daemon and the orchestrator that can hold what the daemon
/// sends: the daemon has done its work, but its answer has not reached the orchestrator yet.
#[cfg(unix)]
struct Relay {
    socket: std::path::PathBuf,
    held: Arc<AtomicBool>,
}

#[cfg(unix)]
impl Relay {
    fn start(dir: &std::path::Path, orchestrator: &Arc<crate::support::Orchestrator>) -> Self {
        let socket = dir.join("relay.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let held = Arc::new(AtomicBool::new(false));
        let gate = Arc::clone(&held);
        let orchestrator = Arc::clone(orchestrator);
        tokio::spawn(async move {
            loop {
                let Ok((daemon, _)) = listener.accept().await else {
                    return;
                };
                let upstream = orchestrator.dial().await;
                let (mut from_daemon, mut to_daemon) = tokio::io::split(daemon);
                let (mut from_orchestrator, mut to_orchestrator) = tokio::io::split(upstream);
                tokio::spawn(async move {
                    let _ = tokio::io::copy(&mut from_orchestrator, &mut to_daemon).await;
                });
                let gate = Arc::clone(&gate);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16 * 1024];
                    loop {
                        let Ok(n) = from_daemon.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        while gate.load(Ordering::SeqCst) {
                            tokio::time::sleep(Duration::from_millis(10)).await;
                        }
                        if to_orchestrator.write_all(&buf[..n]).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Self { socket, held }
    }
}

/// US3.3, FR-008 (review A F2): a client's request already forwarded to a daemon is answered, over
/// the daemon's link, after the stop signal: the links are drained after the clients, not with
/// them. The daemon's answer is held back past the signal; the client still gets it, then the
/// notice, and only then does the link close.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_forwarded_to_a_daemon_is_answered_over_its_link_after_the_signal() {
    let (shutdown, forced) = short(Duration::from_secs(60));
    let metrics = Arc::new(Metrics::default());
    let api = Api::start_with(options(&shutdown, &metrics)).await;
    let dir = tempfile::tempdir().unwrap();
    let orchestrator = Arc::new(api.orchestrator);
    let relay = Relay::start(dir.path(), &orchestrator);
    let config = crate::linked_daemon::config("d1", &relay.socket);
    let state = Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    let announced = micold_daemon::fleet::orchestrator_link::announcement(&config);
    let link = micold_daemon::fleet::orchestrator_link::spawn_with(
        &config,
        announced,
        Some(Arc::clone(&state)),
    )
    .expect("the link is enabled");
    let daemon = crate::linked_daemon::Daemon {
        id: "d1".to_owned(),
        state,
        link,
    };
    daemon.listed_online(&orchestrator).await;
    let mut ws = Ws::connect(api.addr, Some(ALLOWED)).await.unwrap();

    relay.held.store(true, Ordering::SeqCst);
    ws.send(json!({"id": 9, "type": "list_providers", "daemon": "d1"}))
        .await;
    // Forwarded, the answer held at the relay.
    tokio::time::sleep(Duration::from_millis(400)).await;
    shutdown.trigger();
    let drained = tokio::spawn({
        let shutdown = shutdown.clone();
        async move { shutdown.wait_for_tasks().await }
    });
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(
        !drained.is_finished(),
        "the drain ended with a request in hand"
    );
    relay.held.store(false, Ordering::SeqCst);

    let answer = ws.next().await;
    assert_eq!(answer["id"], 9, "{answer}");
    assert_eq!(
        answer["type"], "providers",
        "the daemon did the work, so its answer must arrive: {answer}"
    );
    assert_eq!(ws.next().await, json!({"type": "going_away"}));
    assert_eq!(ws.closed_code().await, Some(CLOSE_GOING_AWAY));
    within("the links drain after the clients", drained)
        .await
        .unwrap();
    orchestrator
        .exited()
        .await
        .expect("a drained orchestrator returns Ok");
    assert!(forced.lock().unwrap().is_none());
    drop(daemon);
}

/// The two phases of the drain (review A F2) at the `Shutdown` itself: a link is not told to go
/// while a client task is in hand, and is once the clients are done.
#[tokio::test]
async fn the_links_are_told_to_go_only_after_the_clients_are_done() {
    let (shutdown, _forced) = short(Duration::from_secs(60));
    let client = shutdown.tracker().token();
    let link = shutdown.links_tracker().token();
    shutdown.trigger();
    assert!(shutdown.token().is_cancelled());
    let waiting = tokio::spawn({
        let shutdown = shutdown.clone();
        async move { shutdown.wait_for_tasks().await }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !shutdown.links_token().is_cancelled(),
        "the links were told to go with a client still in hand"
    );
    drop(client);
    within(
        "the links are told to go",
        shutdown.links_token().cancelled(),
    )
    .await;
    assert!(!waiting.is_finished(), "a link is still in hand");
    drop(link);
    within("the drain ends", waiting).await.unwrap();
    shutdown.finished();
}
