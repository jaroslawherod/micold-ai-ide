//! ci-reads: no test files
//!
//! The client API harness (#1732): an orchestrator serving `/api/ws` on a loopback port, real
//! daemons linked to it, and a `tokio-tungstenite` client that connects with a chosen `Origin` and
//! speaks JSON frames. A feed over a scripted directory stands in where a test needs to make
//! changes at will.
#![allow(dead_code)]

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::future::{BoxFuture, FutureExt};
use futures_util::{SinkExt, StreamExt};
use micold_core::access::auth::Role;
use micold_core::access::enroll::EnrollmentService;
use micold_core::fleet::store::JsonRegistryStore;
use micold_core::platform::client_api::messages::{ContentEntry, Daemon, DaemonStatus, Snapshot};
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_orchestrator::access::authn::{StaticAuthenticator, STATIC_TOKEN};
use micold_orchestrator::fleet::directory::{ApiError, LinkDirectory};
use micold_orchestrator::fleet::provisioning::ProvisioningService;
use micold_orchestrator::platform::runtime::{ApiListener, Clock};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::{self, ApiOptions};
use serde_json::Value;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::WebSocketStream;

use crate::linked_daemon::Daemon as LinkedDaemon;
use crate::support::{within, Orchestrator, TestClock};

/// The web client's local origin, allowed by every harness listener.
pub const ALLOWED: &str = "http://127.0.0.1:8731";

/// Fast timings for tests: the feed lists every 50 ms.
pub fn fast() -> ApiOptions {
    ApiOptions {
        poll: Duration::from_millis(50),
        ..authed(Role::Owner)
    }
}

/// Default timings, with sockets that sign in as `role` by sending [`STATIC_TOKEN`] (#1733).
pub fn authed(role: Role) -> ApiOptions {
    ApiOptions {
        authenticator: Some(StaticAuthenticator::new(role)),
        ..ApiOptions::default()
    }
}

/// `options`, with sockets signing in as the owner with [`STATIC_TOKEN`] unless it says otherwise.
fn signed_in_by_default(options: ApiOptions) -> ApiOptions {
    ApiOptions {
        authenticator: options
            .authenticator
            .clone()
            .or_else(|| authed(Role::Owner).authenticator),
        ..options
    }
}

async fn loopback() -> TcpListener {
    TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port")
}

/// A client API listener on loopback for [`ALLOWED`], and its address.
async fn api_listener(options: ApiOptions) -> (ApiListener, SocketAddr) {
    let listener = loopback().await;
    let addr = listener.local_addr().unwrap();
    let api = ApiListener {
        listener,
        allow: OriginAllowList::new([ALLOWED]).unwrap(),
        options,
    };
    (api, addr)
}

/// The files of an orchestrator's database at this build's schema, made once per process. An
/// orchestrator starts on a copy: when each applies the migrations itself, those that start side by
/// side hold each other up inside SQLite for longer than the harness waits for the socket (#3283,
/// #3430).
fn migrated() -> &'static [(OsString, Vec<u8>)] {
    static FILES: OnceLock<Vec<(OsString, Vec<u8>)>> = OnceLock::new();
    FILES.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        // Closed at once, which writes the write-ahead log into the database.
        drop(StoreHandle::open_sqlite(dir.path()).unwrap());
        std::fs::read_dir(dir.path().join("orchestrator"))
            .unwrap()
            .map(|file| {
                let file = file.unwrap();
                (file.file_name(), std::fs::read(file.path()).unwrap())
            })
            .collect()
    })
}

/// Puts [`migrated`] into `data_dir`, unless it has a database: that of an earlier orchestrator or of
/// a test's own seed stays as it is.
pub fn seed_database(data_dir: &Path) {
    let dir = data_dir.join("orchestrator");
    if dir.join("orchestrator.db").exists() {
        return;
    }
    micold_core::platform::owner_only::ensure_dir(&dir).unwrap();
    // The store blocks: not on the runtime's thread.
    let files = std::thread::scope(|s| s.spawn(migrated).join()).expect("migrated");
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

/// An orchestrator serving `/api/ws` too.
pub struct Api {
    pub orchestrator: Orchestrator,
    pub addr: SocketAddr,
}

impl Api {
    /// Playwright on the case of `spec` for a real orchestrator, which is this one. Needs Node, Chromium and
    /// the export `apps/client/dist-e2e`.
    pub fn browser(&self, spec: &str) -> tokio::process::Command {
        let client = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/client");
        let mut browser = tokio::process::Command::new("npx");
        browser
            .args(["playwright", "test", "-c", "playwright.real.config.ts"])
            .arg(spec)
            .current_dir(client)
            .env("MICOLD_REAL_ORCHESTRATOR", self.addr.to_string())
            .env("MICOLD_REAL_TOKEN", STATIC_TOKEN)
            .kill_on_drop(true);
        browser
    }

    /// An orchestrator allowing [`ALLOWED`], with `options`.
    pub async fn start_with(options: ApiOptions) -> Self {
        let dir = Arc::new(tempfile::tempdir().expect("temp dir"));
        let store = Arc::new(JsonRegistryStore::in_data_dir(dir.path()));
        Self::start_on(options, dir, store).await
    }

    /// [`Self::start_with`], saving to `store` (in `dir`).
    pub async fn start_on(
        options: ApiOptions,
        dir: Arc<tempfile::TempDir>,
        store: Arc<dyn micold_core::fleet::store::RegistryStore>,
    ) -> Self {
        let options = signed_in_by_default(options);
        let socket = dir.path().join("orchestrator.sock");
        let clock = TestClock::new(1_700_000_000);
        let (api, addr) = api_listener(options).await;
        let task = tokio::spawn(micold_orchestrator::platform::runtime::run_with_api(
            socket.clone(),
            Arc::clone(&clock) as Arc<dyn Clock>,
            store,
            api,
        ));
        let orchestrator = Orchestrator::spawned(dir, socket, clock, task).await;
        Self { orchestrator, addr }
    }

    pub async fn start() -> Self {
        Self::start_with(fast()).await
    }

    /// [`Self::start`], with a probe on the daemons' facts (#2452).
    pub async fn start_with_facts() -> (Self, micold_orchestrator::fleet::facts::FactsProbe) {
        let probe = micold_orchestrator::fleet::facts::FactsProbe::default();
        let api = Self::start_with(ApiOptions {
            facts: Some(probe.clone()),
            ..fast()
        })
        .await;
        (api, probe)
    }

    /// A real daemon `id` linked with `catalog`, reporting its facts on `timing` (#2452), with its
    /// state handed back, once it is listed online.
    pub async fn daemon_timed(
        &self,
        id: &str,
        mut catalog: Catalog,
        timing: micold_daemon::fleet::orchestrator_link::facts::FactsTiming,
    ) -> (LinkedDaemon, Arc<DaemonState>) {
        catalog.set_daemon_id(id.parse().unwrap());
        let state = Arc::new(DaemonState::new(catalog));
        let daemon =
            LinkedDaemon::link_timed(&self.orchestrator, id, state.clone(), timing, |_| {});
        daemon.listed_online(&self.orchestrator).await;
        (daemon, state)
    }

    /// An orchestrator on a SQLite store in a fresh data directory, with the GitHub token store
    /// (#2126), serving `/api/ws` as `options` say; `seed` prepares the data directory first.
    pub async fn start_with_tokens(
        options: ApiOptions,
        seed: impl FnOnce(&std::path::Path, Arc<dyn Clock>) + Send,
    ) -> Self {
        Self::start_tokens_in(
            Arc::new(tempfile::tempdir().expect("temp dir")),
            options,
            seed,
        )
        .await
    }

    /// [`Api::start_with_tokens`] on `dir`, which may hold an earlier orchestrator's data: a
    /// restart (#2126 M4).
    pub async fn start_tokens_in(
        dir: Arc<tempfile::TempDir>,
        options: ApiOptions,
        seed: impl FnOnce(&std::path::Path, Arc<dyn Clock>) + Send,
    ) -> Self {
        let options = signed_in_by_default(options);
        let socket = dir.path().join("orchestrator.sock");
        let clock = TestClock::new(1_700_000_000);
        // The store blocks: seed it off the runtime's thread.
        let wall = Arc::clone(&clock) as Arc<dyn Clock>;
        std::thread::scope(|s| s.spawn(|| seed(dir.path(), wall)).join().expect("seeded"));
        seed_database(dir.path());
        let (api, addr) = api_listener(options).await;
        let task = tokio::spawn(
            micold_orchestrator::platform::runtime::run_configured_with_api(
                socket.clone(),
                Arc::clone(&clock) as Arc<dyn Clock>,
                None,
                dir.path().to_path_buf(),
                api,
            ),
        );
        let orchestrator = Orchestrator::spawned(dir, socket, clock, task).await;
        Self { orchestrator, addr }
    }

    /// [`Api::start_tokens_in`] provisioning daemons with the service `make` builds over the open
    /// store, so tokens, provisioning and coordinators' dedicated pods run together (#2460 M2).
    pub async fn start_provisioning_in(
        dir: Arc<tempfile::TempDir>,
        options: ApiOptions,
        make: impl FnOnce(&Arc<StoreHandle>) -> Arc<ProvisioningService> + Send + 'static,
    ) -> Self {
        let clock = TestClock::new(1_700_000_000);
        Self::start_provisioning_on(clock, dir, options, |handle| (make(handle), None)).await
    }

    /// [`Api::start_provisioning_in`] on `clock`, with the enrollment service `make` gives, if any,
    /// checking certificates.
    pub async fn start_provisioning_on(
        clock: Arc<TestClock>,
        dir: Arc<tempfile::TempDir>,
        options: ApiOptions,
        make: impl FnOnce(&Arc<StoreHandle>) -> (Arc<ProvisioningService>, Option<Arc<EnrollmentService>>)
            + Send
            + 'static,
    ) -> Self {
        let options = signed_in_by_default(options);
        let socket = dir.path().join("orchestrator.sock");
        seed_database(dir.path());
        let (api, addr) = api_listener(options).await;
        let task = tokio::spawn(
            micold_orchestrator::platform::runtime::run_configured_with_provisioning(
                socket.clone(),
                Arc::clone(&clock) as Arc<dyn Clock>,
                dir.path().to_path_buf(),
                api,
                make,
            ),
        );
        let orchestrator = Orchestrator::spawned(dir, socket, clock, task).await;
        Self { orchestrator, addr }
    }

    /// Stop the orchestrator and hand back its data directory, for a restart.
    pub async fn stop(self) -> Arc<tempfile::TempDir> {
        self.orchestrator.stop().await
    }

    /// A client from [`ALLOWED`].
    pub async fn client(&self) -> Ws {
        Ws::connect(self.addr, Some(ALLOWED))
            .await
            .expect("the upgrade is accepted")
    }

    /// Daemon `id` linked with `catalog`, stamped with its id, once it is listed online.
    pub async fn daemon(&self, id: &str, catalog: Catalog) -> LinkedDaemon {
        self.daemon_with(id, catalog, |_| {}).await
    }

    /// Daemon `id` linked with `catalog` as a daemon of #2126 M1-M4 links: older (protocol 101), announcing no `work-order/1` (nor #2061's `startup-edit/1`); once it is listed online.
    pub async fn older_daemon(&self, id: &str, catalog: Catalog) -> LinkedDaemon {
        self.older_daemon_with(id, catalog, |_| {}).await
    }

    /// [`Self::older_daemon`], with its state set up by `setup` before it links.
    pub async fn older_daemon_with(
        &self,
        id: &str,
        mut catalog: Catalog,
        setup: impl FnOnce(&DaemonState),
    ) -> LinkedDaemon {
        catalog.set_daemon_id(id.parse().unwrap());
        let state = Arc::new(DaemonState::new(catalog));
        setup(&state);
        let daemon = LinkedDaemon::link_announcing(&self.orchestrator, id, state, |a| {
            // Protocol 101: before #2061's first prompt (102) and #2126 M5b's task tokens (103), and
            // inside the compatible range (97 to now).
            a.protocol_version = 101;
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_WORK_ORDER);
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_TASK_TOKEN);
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_HELD_TOKENS);
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_MCP_RELAY);
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_SEND_NOW);
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_INTERRUPT_AND_SEND);
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_PERMISSION_AUTO);
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_CLAUDE_STATE);
            a.capabilities
                .remove(micold_daemon::platform::startup_edit::CAPABILITY);
            a.capabilities
                .remove(micold_core::fleet::migration::CAP_MIGRATION_1);
            a.capabilities
                .remove(micold_core::fleet::migration::CAP_MIGRATION_2);
            // A daemon of before #2452 does not send its facts.
            a.capabilities
                .remove(micold_core::coordination::work_order::CAP_DAEMON_FACTS);
            a.boot_id = None;
        });
        daemon.listed_online(&self.orchestrator).await;
        daemon
    }

    /// Daemon `id` linked without `capability`: a daemon of an earlier milestone that still takes
    /// work orders (#2175 M16).
    pub async fn daemon_lacking(
        &self,
        id: &str,
        catalog: Catalog,
        capability: &'static str,
    ) -> LinkedDaemon {
        self.daemon_with_lacking(id, catalog, capability, |_| {})
            .await
    }

    /// [`Self::daemon_lacking`], with its state set up by `setup` before it links.
    pub async fn daemon_with_lacking(
        &self,
        id: &str,
        mut catalog: Catalog,
        capability: &'static str,
        setup: impl FnOnce(&DaemonState),
    ) -> LinkedDaemon {
        catalog.set_daemon_id(id.parse().unwrap());
        let state = Arc::new(DaemonState::new(catalog));
        setup(&state);
        let daemon = LinkedDaemon::link_announcing(&self.orchestrator, id, state, |a| {
            a.capabilities.remove(capability);
        });
        daemon.listed_online(&self.orchestrator).await;
        daemon
    }

    /// [`Self::daemon`], with its state set up by `setup` before it links.
    pub async fn daemon_with(
        &self,
        id: &str,
        mut catalog: Catalog,
        setup: impl FnOnce(&DaemonState),
    ) -> LinkedDaemon {
        catalog.set_daemon_id(id.parse().unwrap());
        let state = Arc::new(DaemonState::new(catalog));
        setup(&state);
        let daemon = LinkedDaemon::link_state(&self.orchestrator, id, state);
        daemon.listed_online(&self.orchestrator).await;
        daemon
    }

    /// [`Self::daemon`] with the daemon's state handed back, so a test can read what a request did.
    pub async fn daemon_and_state(
        &self,
        id: &str,
        mut catalog: Catalog,
    ) -> (LinkedDaemon, Arc<DaemonState>) {
        catalog.set_daemon_id(id.parse().unwrap());
        let state = Arc::new(DaemonState::new(catalog));
        let daemon = LinkedDaemon::link_state(&self.orchestrator, id, state.clone());
        daemon.listed_online(&self.orchestrator).await;
        (daemon, state)
    }
}

/// A directory whose list the test sets.
#[derive(Default)]
pub struct Scripted {
    pub snapshot: Mutex<Snapshot>,
}

impl Scripted {
    /// Add daemon `id` at the end of the list.
    pub fn add_daemon(&self, id: &str) {
        self.snapshot.lock().unwrap().daemons.push(Daemon {
            id: id.to_owned(),
            name: id.to_owned(),
            status: DaemonStatus::Online,
        });
    }
}

impl LinkDirectory for Scripted {
    fn list(&self) -> BoxFuture<'_, Snapshot> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        async move { snapshot }.boxed()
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
}

/// `/api/ws` alone over `directory`, allowing [`ALLOWED`]; the task ends with the test.
pub async fn serve(directory: Arc<dyn LinkDirectory>, options: ApiOptions) -> SocketAddr {
    let listener = loopback().await;
    let addr = listener.local_addr().unwrap();
    tokio::spawn(ws::serve(
        listener,
        OriginAllowList::new([ALLOWED]).unwrap(),
        directory,
        options,
    ));
    addr
}

/// A client of `/api/ws`.
pub struct Ws(pub WebSocketStream<TcpStream>);

impl Ws {
    /// Open `path` on `addr` with `origin`; the error is the refused upgrade. On `/api/ws` the
    /// first frame signs in with [`STATIC_TOKEN`] and its `auth_ok` is read (#1733).
    pub async fn connect_path(
        addr: SocketAddr,
        path: &str,
        origin: Option<&str>,
    ) -> Result<Self, tungstenite::Error> {
        let mut ws = Self::connect_unauthenticated(addr, path, origin).await?;
        if path == "/api/ws" {
            ws.send(serde_json::json!({"type": "auth", "token": STATIC_TOKEN}))
                .await;
            let ok = ws.next().await;
            assert_eq!(ok["type"], "auth_ok", "the socket signs in: {ok}");
        }
        Ok(ws)
    }

    /// [`Ws::connect_path`] without the first frame: the socket is not signed in.
    pub async fn connect_unauthenticated(
        addr: SocketAddr,
        path: &str,
        origin: Option<&str>,
    ) -> Result<Self, tungstenite::Error> {
        let mut request = format!("ws://{addr}{path}").into_client_request().unwrap();
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert("origin", origin.parse().unwrap());
        }
        let stream = TcpStream::connect(addr)
            .await
            .expect("the listener accepts");
        let (socket, _) = tokio_tungstenite::client_async(request, stream).await?;
        Ok(Self(socket))
    }

    pub async fn connect(
        addr: SocketAddr,
        origin: Option<&str>,
    ) -> Result<Self, tungstenite::Error> {
        Self::connect_path(addr, "/api/ws", origin).await
    }

    /// [`Ws::connect`], signing in with `token` as the first frame (a real access token).
    pub async fn connect_with_token(
        addr: SocketAddr,
        origin: Option<&str>,
        token: &str,
    ) -> Result<Self, tungstenite::Error> {
        let mut ws = Self::connect_unauthenticated(addr, "/api/ws", origin).await?;
        ws.send(serde_json::json!({"type": "auth", "token": token}))
            .await;
        let ok = ws.next().await;
        assert_eq!(ok["type"], "auth_ok", "the socket signs in: {ok}");
        Ok(ws)
    }

    /// Wait for the server to close this socket: its close code. Panics when a data frame comes
    /// first (a refused socket is sent nothing, #1733 FR-001) or nothing comes within 5 s.
    pub async fn closed_code(&mut self) -> Option<u16> {
        loop {
            match tokio::time::timeout(Duration::from_secs(5), self.0.next())
                .await
                .expect("the server closes the socket")
            {
                Some(Ok(Message::Close(frame))) => return frame.map(|f| u16::from(f.code)),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                None | Some(Err(_)) => return None,
                Some(Ok(other)) => panic!("data reached a socket that must be refused: {other:?}"),
            }
        }
    }

    pub async fn send(&mut self, value: Value) {
        self.send_text(value.to_string()).await;
    }

    pub async fn send_text(&mut self, text: String) {
        self.0.send(Message::text(text)).await.expect("sent");
    }

    pub async fn send_binary(&mut self, bytes: Vec<u8>) {
        self.0.send(Message::binary(bytes)).await.expect("sent");
    }

    /// The next message; panics on a binary frame (FR-006) or a close.
    pub async fn next(&mut self) -> Value {
        self.next_for("a server message arrives").await
    }

    /// [`Self::next`], saying `what` was waited for when nothing comes.
    async fn next_for(&mut self, what: &str) -> Value {
        loop {
            match within(what, self.0.next()).await {
                Some(Ok(Message::Text(text))) => {
                    return serde_json::from_str(text.as_str()).expect("a JSON message")
                }
                Some(Ok(Message::Binary(b))) => panic!("the server sent a binary frame: {b:?}"),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                other => panic!("expected a message, got {other:?}"),
            }
        }
    }

    /// The reply to request `id`, skipping unsolicited messages.
    pub async fn reply(&mut self, id: u64) -> Value {
        self.reply_for(id, &format!("the reply to request {id}"))
            .await
    }

    async fn reply_for(&mut self, id: u64, what: &str) -> Value {
        loop {
            let message = self.next_for(what).await;
            if message["id"] == id {
                return message;
            }
        }
    }

    /// Send `request` and read its reply.
    pub async fn ask(&mut self, request: Value) -> Value {
        let id = request["id"].as_u64().expect("the request has an id");
        let what = format!("the reply to {} (request {id})", request["type"]);
        self.send(request).await;
        self.reply_for(id, &what).await
    }

    /// [`Self::ask`], also returning the first change `want` accepts. A push may beat the reply,
    /// which [`Self::reply`] skips past, so both are awaited together.
    pub async fn ask_seeing(
        &mut self,
        request: Value,
        want: impl Fn(&Value) -> bool,
    ) -> (Value, Value) {
        let id = request["id"].as_u64().expect("the request has an id");
        self.send(request).await;
        let (mut reply, mut change) = (None, None);
        while reply.is_none() || change.is_none() {
            let message = self.next().await;
            if message["id"] == id {
                reply = Some(message);
            } else if message["type"] == "changes" && change.is_none() {
                let changes = message["changes"].as_array().cloned().unwrap_or_default();
                change = changes.into_iter().find(|c| want(c));
            }
        }
        (reply.expect("a reply"), change.expect("a change"))
    }

    /// The next `changes` message's changes.
    pub async fn changes(&mut self) -> Vec<Value> {
        loop {
            let message = self.next().await;
            if message["type"] == "changes" {
                return message["changes"].as_array().cloned().unwrap_or_default();
            }
        }
    }

    /// The close code the server ends the connection with (`None`: no close frame).
    pub async fn closed(&mut self) -> Option<CloseCode> {
        loop {
            match within("the server closes", self.0.next()).await {
                Some(Ok(Message::Close(frame))) => return frame.map(|f| f.code),
                Some(Ok(_)) => {}
                None | Some(Err(_)) => return None,
            }
        }
    }
}

/// The HTTP status of a refused upgrade.
pub fn refused_status(result: Result<Ws, tungstenite::Error>) -> u16 {
    match result {
        Err(tungstenite::Error::Http(response)) => response.status().as_u16(),
        Err(other) => panic!("expected an HTTP refusal, got {other:?}"),
        Ok(_) => panic!("the upgrade was accepted"),
    }
}

/// `POST path` with a JSON `body` to `addr` over plain HTTP/1.1 from `origin`: the status line's
/// code, the raw head and the body.
pub async fn http_post(
    addr: SocketAddr,
    path: &str,
    origin: Option<&str>,
    body: &str,
) -> (u16, String, String) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut stream = TcpStream::connect(addr)
        .await
        .expect("the listener accepts");
    let origin = origin
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: h\r\n{origin}Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    within("the HTTP reply", stream.read_to_string(&mut reply))
        .await
        .unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap_or((&reply, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap();
    (status, head.to_owned(), body.to_owned())
}

/// Redeem a fresh local access link made in `data_dir`'s store at `/auth/local` of `addr`: the
/// access token (#1733).
pub async fn local_sign_in(addr: SocketAddr, data_dir: &std::path::Path, origin: &str) -> String {
    let dir = data_dir.to_path_buf();
    let link = tokio::task::spawn_blocking(move || {
        micold_orchestrator::access::auth_cli::create_link_in(None, &dir)
    })
    .await
    .unwrap()
    .expect("a local link");
    let (status, _, body) = http_post(
        addr,
        "/auth/local",
        Some(origin),
        &serde_json::json!({ "token": link }).to_string(),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let reply: Value = serde_json::from_str(&body).unwrap();
    reply["access_token"].as_str().unwrap().to_owned()
}
