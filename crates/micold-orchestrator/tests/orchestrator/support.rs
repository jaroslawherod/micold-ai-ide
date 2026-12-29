//! The harness: an orchestrator on a real local socket in a temp dir, a controllable clock, a fake
//! daemon that speaks the link and a listing client.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use interprocess::local_socket::tokio::{prelude::*, Stream};
use interprocess::local_socket::{GenericFilePath, ToFsName};
use micold_core::fleet::announce::{LinkAnnouncement, LinkVerdict};
use micold_core::fleet::store::JsonRegistryStore;
use micold_core::platform::daemon_config::Kind;
use micold_core::platform::protocol::codec::{ClientCodec, Frame};
use micold_core::platform::protocol::messages::{ClientInstance, ClientMsg, DaemonMsg};
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_core::platform::protocol::version::{
    BUILD_FINGERPRINT, PACKAGE_VERSION, PROTOCOL_VERSION, SCHEMA_HASH,
};
use micold_orchestrator::platform::runtime::Clock;
use tokio::task::JoinHandle;
use tokio_util::codec::{Framed, LengthDelimitedCodec};

/// Long enough for a loaded machine, short enough that a hang fails the test.
pub const WITHIN: Duration = Duration::from_secs(20);

/// Await `fut`, panicking with `what` when it has not finished after [`WITHIN`] of real time.
/// Not `tokio::time::timeout`: on a paused clock that timer is virtual, so auto-advance jumps to
/// it whenever the runtime is idle, even while a read is still waiting on real I/O.
pub async fn within<F: std::future::Future>(what: &str, fut: F) -> F::Output {
    let (done, finished) = std::sync::mpsc::channel::<()>();
    let (late_tx, late_rx) = tokio::sync::oneshot::channel::<()>();
    std::thread::spawn(move || {
        if finished.recv_timeout(WITHIN) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            let _ = late_tx.send(());
        }
    });
    tokio::select! {
        out = fut => {
            drop(done);
            out
        }
        Ok(()) = late_rx => panic!("{what}: nothing within {WITHIN:?}"),
    }
}

/// [`start_task::claim`] with a flow that a test has no interest in.
///
/// [`start_task::claim`]: micold_orchestrator::coordination::operations::start_task::claim
pub fn claim(
    env: &micold_orchestrator::coordination::queue::QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
    fast_path: bool,
) -> Result<
    micold_orchestrator::coordination::queue_store::StoredTask,
    micold_core::platform::protocol::messages::CoordinatorCallError,
> {
    let flow = micold_orchestrator::coordination::task_flows_store::FixedFlow::of_a_test();
    micold_orchestrator::coordination::operations::start_task::claim(
        env,
        coordinator,
        selection,
        task,
        fast_path,
        flow,
    )
}

/// A clock the test moves by hand.
pub struct TestClock {
    base: Instant,
    offset_ms: AtomicU64,
    wall: AtomicU64,
    /// Its wall is the system's time plus `wall`.
    running: bool,
}

impl TestClock {
    pub fn new(wall: u64) -> Arc<Self> {
        Self::of(wall, false)
    }

    /// A clock whose wall goes with the system's, plus what [`Self::advance`] added: for a stand
    /// whose records also carry the system's time.
    pub fn running() -> Arc<Self> {
        Self::of(0, true)
    }

    fn of(wall: u64, running: bool) -> Arc<Self> {
        Arc::new(Self {
            base: Instant::now(),
            offset_ms: AtomicU64::new(0),
            wall: AtomicU64::new(wall),
            running,
        })
    }

    /// The wall clock, in unix seconds.
    pub fn wall(&self) -> u64 {
        let set = self.wall.load(Ordering::SeqCst);
        if !self.running {
            return set;
        }
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        set + since.map_or(0, |since| since.as_secs())
    }

    /// Move both clocks on.
    pub fn advance(&self, by: Duration) {
        self.offset_ms
            .fetch_add(by.as_millis() as u64, Ordering::SeqCst);
        self.wall.fetch_add(by.as_secs(), Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now(&self) -> Instant {
        self.base + Duration::from_millis(self.offset_ms.load(Ordering::SeqCst))
    }
    fn wall_secs(&self) -> u64 {
        self.wall()
    }
}

/// A running orchestrator on a socket in its own temp dir, which is also its data directory: the
/// registry is `<dir>/orchestrator/registry.json`.
pub struct Orchestrator {
    pub dir: Arc<tempfile::TempDir>,
    pub socket: PathBuf,
    pub clock: Arc<TestClock>,
    task: Mutex<Option<JoinHandle<std::io::Result<()>>>>,
}

impl Orchestrator {
    pub async fn start() -> Self {
        Self::start_in(Arc::new(tempfile::tempdir().expect("temp dir"))).await
    }

    /// An orchestrator in this process on `dir`, saving its registry there.
    pub async fn start_in(dir: Arc<tempfile::TempDir>) -> Self {
        let store = Arc::new(JsonRegistryStore::in_data_dir(dir.path()));
        Self::start_with(dir, store).await
    }

    /// An orchestrator in this process on `dir`, on `store`.
    pub async fn start_with(
        dir: Arc<tempfile::TempDir>,
        store: Arc<dyn micold_core::fleet::store::RegistryStore>,
    ) -> Self {
        let socket = dir.path().join("orchestrator.sock");
        let clock = TestClock::new(1_700_000_000);
        let task = tokio::spawn(micold_orchestrator::platform::runtime::run_with(
            socket.clone(),
            Arc::clone(&clock) as Arc<dyn Clock>,
            store,
        ));
        Self::listening(dir, socket, clock, Some(task)).await
    }

    /// An orchestrator in this process with `dir` as its only configuration: no `[database]`, so
    /// the SQLite file under `dir` (SC-005).
    pub async fn start_configured(dir: Arc<tempfile::TempDir>) -> Self {
        let socket = dir.path().join("orchestrator.sock");
        let clock = TestClock::new(1_700_000_000);
        let task = tokio::spawn(micold_orchestrator::platform::runtime::run_configured(
            socket.clone(),
            Arc::clone(&clock) as Arc<dyn Clock>,
            None,
            dir.path().to_path_buf(),
        ));
        Self::listening(dir, socket, clock, Some(task)).await
    }

    /// An orchestrator `task` runs on `socket` in `dir` with `clock`, once it listens.
    pub async fn spawned(
        dir: Arc<tempfile::TempDir>,
        socket: PathBuf,
        clock: Arc<TestClock>,
        task: JoinHandle<std::io::Result<()>>,
    ) -> Self {
        Self::listening(dir, socket, clock, Some(task)).await
    }

    /// An orchestrator another process runs on `socket`, once it listens.
    pub async fn external(dir: Arc<tempfile::TempDir>, socket: PathBuf) -> Self {
        Self::listening(dir, socket, TestClock::new(0), None).await
    }

    async fn listening(
        dir: Arc<tempfile::TempDir>,
        socket: PathBuf,
        clock: Arc<TestClock>,
        task: Option<JoinHandle<std::io::Result<()>>>,
    ) -> Self {
        let started = Instant::now();
        loop {
            if connect(&socket).await.is_some() {
                break;
            }
            if let Some(task) = task.as_ref().filter(|task| task.is_finished()) {
                panic!("the orchestrator ended before it listened: {task:?}");
            }
            assert!(
                started.elapsed() < WITHIN,
                "the orchestrator never listened"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Self {
            dir,
            socket,
            clock,
            task: Mutex::new(task),
        }
    }

    /// Stop it, every link task with it, as a process exit would; the directory stays.
    pub async fn stop(self) -> Arc<tempfile::TempDir> {
        let task = self.task.lock().unwrap().take();
        if let Some(task) = task {
            task.abort();
            let _ = task.await;
        }
        Arc::clone(&self.dir)
    }

    /// Wait until the orchestrator's task ends by itself (a drained shutdown) and return what it
    /// returned; panics after [`WITHIN`].
    pub async fn exited(&self) -> std::io::Result<()> {
        let task = self.task.lock().unwrap().take().expect("it was running");
        within("the orchestrator exits", task)
            .await
            .expect("the orchestrator task does not panic")
    }

    /// Stop it and start a new one on the same directory.
    pub async fn restart(self) -> Self {
        let dir = self.stop().await;
        Self::start_in(dir).await
    }

    /// The registry file.
    pub fn registry_file(&self) -> PathBuf {
        JsonRegistryStore::in_data_dir(self.dir.path()).path()
    }

    /// Dial the orchestrator.
    pub async fn dial(&self) -> Stream {
        connect(&self.socket)
            .await
            .expect("the orchestrator accepts")
    }

    /// The listing, as the JSON frame the orchestrator answers a `list` query with.
    pub async fn list(&self) -> serde_json::Value {
        let mut framed = Framed::new(self.dial().await, preamble_codec());
        framed
            .send(Bytes::from_static(br#"{"query":"list"}"#))
            .await
            .expect("the query is sent");
        let frame = within("the listing arrives", framed.next())
            .await
            .expect("the connection answers")
            .expect("a frame");
        serde_json::from_slice(&frame).expect("the listing is JSON")
    }

    /// The `daemons` array of the listing.
    pub async fn daemons(&self) -> Vec<serde_json::Value> {
        self.list().await["daemons"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
}

impl Drop for Orchestrator {
    fn drop(&mut self) {
        if let Some(task) = self.task.lock().unwrap().take() {
            task.abort();
        }
    }
}

async fn connect(socket: &std::path::Path) -> Option<Stream> {
    let name = socket.as_os_str().to_fs_name::<GenericFilePath>().ok()?;
    Stream::connect(name).await.ok()
}

/// `u32` little-endian length then body, at most 64 KiB: the preamble's framing.
pub fn preamble_codec() -> LengthDelimitedCodec {
    LengthDelimitedCodec::builder()
        .length_field_type::<u32>()
        .little_endian()
        .max_frame_length(64 * 1024)
        .new_codec()
}

/// The announcement of a current-version pod (kubernetes) daemon named `id`.
pub fn announcement(id: &str) -> LinkAnnouncement {
    LinkAnnouncement {
        format: 1,
        id: WireDaemonId::new(id).expect("a valid id"),
        kind: Kind::Kubernetes.into(),
        name: format!("Daemon {id}"),
        protocol_version: PROTOCOL_VERSION,
        capabilities: BTreeSet::from(["sessions".to_owned(), "git".to_owned()]),
        tenant: None,
        streams: Vec::new(),
        boot_id: None,
        project_identities: Vec::new(),
    }
}

/// A daemon dialling the orchestrator.
pub struct FakeDaemon {
    framed: Framed<Stream, LengthDelimitedCodec>,
}

/// A daemon after `Accepted`: now speaking `WireCodec` frames.
pub struct LinkedDaemon {
    pub framed: Framed<Stream, ClientCodec>,
}

impl FakeDaemon {
    pub async fn dial(orchestrator: &Orchestrator) -> Self {
        Self {
            framed: Framed::new(orchestrator.dial().await, preamble_codec()),
        }
    }

    /// Send the announcement and read the verdict.
    pub async fn announce(&mut self, announcement: &LinkAnnouncement) -> LinkVerdict {
        let body = serde_json::to_vec(announcement).expect("encodes");
        self.announce_raw(body).await
    }

    /// Send `body` as the preamble and read the verdict.
    pub async fn announce_raw(&mut self, body: Vec<u8>) -> LinkVerdict {
        self.framed.send(Bytes::from(body)).await.expect("sent");
        let frame = within("a verdict arrives", self.framed.next())
            .await
            .expect("the connection answers")
            .expect("a frame");
        serde_json::from_slice(&frame).expect("a verdict")
    }

    /// Read until the orchestrator closes the connection with no verdict; panics if it stays open
    /// for [`WITHIN`] of real time.
    pub async fn expect_closed_without_verdict(&mut self) {
        match within("the orchestrator closes the connection", self.framed.next()).await {
            None | Some(Err(_)) => {}
            Some(Ok(frame)) => panic!("a verdict nobody asked for: {frame:?}"),
        }
    }

    /// Announce, expect `Accepted`, and switch to the wire codec.
    pub async fn accepted(mut self, announcement: &LinkAnnouncement) -> LinkedDaemon {
        let verdict = self.announce(announcement).await;
        assert!(
            matches!(verdict, LinkVerdict::Accepted { .. }),
            "not accepted: {verdict:?}"
        );
        self.accepted_after_verdict()
    }

    /// Switch to the wire codec after an `Accepted` verdict read with [`Self::announce`].
    pub fn accepted_after_verdict(self) -> LinkedDaemon {
        LinkedDaemon {
            framed: self.framed.map_codec(|_| ClientCodec::new()),
        }
    }

    /// The full link: announce, `Hello`, `Welcome`.
    pub async fn link(
        orchestrator: &Orchestrator,
        announcement: &LinkAnnouncement,
    ) -> LinkedDaemon {
        let mut linked = Self::dial(orchestrator).await.accepted(announcement).await;
        linked.hello().await;
        linked.expect_welcome().await;
        linked
    }
}

impl LinkedDaemon {
    pub async fn hello(&mut self) {
        self.hello_with(SCHEMA_HASH, PACKAGE_VERSION).await;
    }

    /// A `Hello` on the current protocol number with another schema hash or package version.
    pub async fn hello_with(&mut self, schema_hash: [u8; 32], package_version: &str) {
        self.hello_at(PROTOCOL_VERSION, schema_hash, package_version)
            .await;
    }

    /// A `Hello` naming `protocol_version`, whatever the announcement said.
    pub async fn hello_at(
        &mut self,
        protocol_version: u32,
        schema_hash: [u8; 32],
        package_version: &str,
    ) {
        self.send(ClientMsg::Hello {
            protocol_version,
            schema_hash,
            client_build: "fake-daemon".into(),
            client_instance: ClientInstance::current(),
            client_package_version: package_version.into(),
            auth_token: None,
            client_fingerprint: BUILD_FINGERPRINT.into(),
            require_fingerprint_match: false,
        })
        .await;
    }

    pub async fn send(&mut self, msg: ClientMsg) {
        self.framed.send(Frame::Control(msg)).await.expect("sent");
    }

    pub async fn next(&mut self) -> DaemonMsg {
        let frame = within("a frame arrives", self.framed.next())
            .await
            .expect("the connection stays open")
            .expect("a decodable frame");
        match frame {
            Frame::Control(msg) => msg,
            other => panic!("expected a control frame, got {other:?}"),
        }
    }

    /// Read until the orchestrator closes the connection, skipping pings; panics if it stays open.
    pub async fn expect_closed(&mut self) {
        loop {
            match within("the orchestrator closes the connection", self.framed.next()).await {
                None | Some(Err(_)) => return,
                Some(Ok(_)) => {}
            }
        }
    }

    pub async fn expect_welcome(&mut self) {
        match self.next().await {
            DaemonMsg::Welcome { catalog, .. } => {
                assert!(
                    catalog.projects.is_empty(),
                    "the orchestrator hosts nothing"
                )
            }
            other => panic!("expected Welcome, got {other:?}"),
        }
    }
}

/// Daemon `id`, whose link was just dropped, listed offline: the clock passes the liveness
/// deadline until it is. One advance is not enough for a real link: a frame it sent before the drop
/// can be read after the advance and count as heard from at the new time (#2783).
pub async fn offline_after_drop(orchestrator: &Orchestrator, id: &str) {
    let started = Instant::now();
    loop {
        orchestrator
            .clock
            .advance(micold_core::platform::protocol::keepalive::LIVENESS_DEADLINE);
        tokio::time::sleep(Duration::from_millis(50)).await;
        let daemons = orchestrator.daemons().await;
        let record = daemons.iter().find(|d| d["id"] == id);
        if record.is_some_and(|r| r["health"] == "offline") {
            return;
        }
        assert!(
            started.elapsed() < WITHIN,
            "{id} was never listed offline: {record:?}"
        );
    }
}

/// The listed record of `id`, once it is listed and `ready` holds for it; panics after [`WITHIN`].
pub async fn record_when(
    orchestrator: &Orchestrator,
    id: &str,
    ready: impl Fn(&serde_json::Value) -> bool,
) -> serde_json::Value {
    let started = Instant::now();
    loop {
        let daemons = orchestrator.daemons().await;
        let record = daemons.iter().find(|d| d["id"] == id);
        if let Some(record) = record.filter(|r| ready(r)) {
            return record.clone();
        }
        assert!(
            started.elapsed() < WITHIN,
            "{id} never became ready: {record:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Held by every test that spawns a child process and by every test that counts children:
/// [`child_count`] sees the whole test process, so a count taken while another test's
/// `micold-daemon orchestrator` runs would see that child.
static CHILDREN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Take [`CHILDREN`] in an async test, for the whole test.
pub async fn children_quiet() -> tokio::sync::MutexGuard<'static, ()> {
    CHILDREN.lock().await
}

/// Take [`CHILDREN`] in a test without a runtime, for the whole test.
pub fn children_quiet_blocking() -> tokio::sync::MutexGuard<'static, ()> {
    CHILDREN.blocking_lock()
}

/// Children of every thread of this process: the orchestrator runs on tokio worker threads, and
/// `/proc/<pid>/task/<pid>/children` lists only those of the main thread.
#[cfg(target_os = "linux")]
pub fn child_count() -> usize {
    let me = std::process::id();
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{me}/task")) else {
        return 0;
    };
    tasks
        .flatten()
        .filter_map(|task| std::fs::read_to_string(task.path().join("children")).ok())
        .map(|children| children.split_whitespace().count())
        .sum()
}

#[cfg(not(target_os = "linux"))]
pub fn child_count() -> usize {
    0
}

/// `state`, a daemon that runs in the test's process, can start a worker by the flow of its task: it keeps
/// the flows in `data`, and writes the settings files without which such a worker does not start.
pub(crate) fn keeps_flows(
    state: &micold_daemon::platform::state::DaemonState,
    data: &std::path::Path,
) {
    use futures_util::FutureExt as _;
    use micold_daemon::{coordination::task_flows::StoredFlows, sessions::hooks::HookReceiver};
    state.set_task_flows(Arc::new(StoredFlows::installed(data)));
    // An address to bind to is known at once, so nothing is waited for.
    let hooks = HookReceiver::bind(data.join("hooks")).now_or_never();
    state.set_hooks(hooks.expect("bound at once").unwrap().0);
}
