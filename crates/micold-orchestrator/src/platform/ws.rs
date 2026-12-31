//! `/api/ws` (#1732, `specs/1732-client-ws-api/contracts/ws-protocol.md`): the browser-facing
//! client API. `tokio-tungstenite` with an upgrade callback (research R1): any other path is a
//! 404 and a foreign `Origin` a 403, logged, before any frame (FR-004). Then JSON text frames:
//! each request answered with its `id` (FR-001), a typed error for anything unknown or malformed
//! with the connection kept (FR-008), never a binary frame (FR-006), an application-level `pong`
//! (FR-005), and the change feed with exact resume (FR-003). A client silent for
//! [`IDLE`] is released; five malformed frames in a row close with 1008, an internal failure with
//! 1011. Every request is classified (FR-011) before it is served. A review, tracker or
//! workspace request is handed to its domain ([`runtime::Operations`]); the others go through the
//! [`LinkDirectory`] (FR-007).

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use micold_core::platform::area_files::{AreaFilesAnswer, AreaFilesAsk};
use micold_core::platform::client_api::classify::{classify, Access, KINDS};
use micold_core::platform::client_api::log::Since;
use micold_core::platform::client_api::messages::{
    Change, ClientRequest, ErrorCode, ProposalAnswer, RequestBody, ServerBody, ServerMessage,
    SignedInUser, StateFileWrite,
};
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_core::platform::client_api::session_input::QueueChange;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

use super::feed::{Feed, Subscribed, Subscription, BACKLOG, POLL};
use crate::access::authz;
use crate::access::enroll_api;
use crate::access::user_ops::wire_role;
use crate::fleet::directory::{ApiError, CreateOptions, LinkDirectory};
use crate::fleet::provisioned_store::{MadeFor, ProvisionedRow};
use crate::platform::approval_consent::ApprovalConsent;
use crate::platform::runtime::Services;
use crate::platform::runtime::{self, Coordinating};
use crate::sessions::lifecycle::{
    self, record, LifecycleAudit, LifecycleCommand, Outcome, Refusal,
};
use crate::sessions::terminal::{Control, Sent, TerminalHandle};
use crate::sessions::transcript::TranscriptHandle;
use crate::sessions::view::ViewHandle;
use crate::trackers::tokens::TokenFailure;
use crate::workspaces::setup::SetupHandle;
use micold_core::access::auth::{Role, UserId};
use micold_core::platform::client_api::attach::prompt_images;
use micold_core::platform::client_api::messages::{
    CoordinatorRow, CoordinatorSettingChange, TaskSettingChange,
};
use micold_core::platform::client_api::messages::{
    GithubTokenRow, RegistryProject, UpstreamCredentialRow,
};
use micold_core::platform::limits::{KeyedLimiter, Limit, TokenBucket};
use micold_core::platform::metrics::{Channel, Direction, Gauge, Metrics, RefusalKind};
use micold_core::platform::ratelimit::{Limited, RateLimiter};
use micold_core::platform::setting_wire::{ApprovalPreview, CoordinatorSetting, TaskSetting};
use micold_core::sessions::session::SessionId;

use crate::access::auth_http::{self, AuthHttp};
use crate::access::authn::{
    AuthEvent, Authenticator, DenyAll, Principal, CLOSE_AUTH_TIMEOUT, CLOSE_UNAUTHENTICATED,
};

/// The only path served.
pub const PATH: &str = "/api/ws";
/// A client with no message for this long is released (two 20 s heartbeat intervals, FR-005).
pub const IDLE: Duration = Duration::from_secs(40);
/// Malformed frames in a row that close the connection with 1008.
pub const MALFORMED_LIMIT: u32 = 5;
/// How long a connection may take to finish its upgrade before it is dropped.
pub const HANDSHAKE: Duration = Duration::from_secs(10);
/// How often the orchestrator looks after the daemons (#3074).
const UPKEEP: Duration = Duration::from_secs(5);
/// How long a socket may take to send its first frame (FR-002).
pub const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// Sockets served at once, upgrading or open; a connection beyond them is dropped at accept.
pub const MAX_SOCKETS: usize = 256;

/// The listener's timings; tests shorten them.
#[derive(Debug, Clone)]
pub struct ApiOptions {
    /// How long a silent client is kept.
    pub idle: Duration,
    /// How often the feed lists while subscribed.
    pub poll: Duration,
    /// How long an upgrade may take.
    pub handshake: Duration,
    /// Sockets served at once.
    pub max_sockets: usize,
    /// Batches a subscriber may fall behind before it reads the feed's log instead.
    pub backlog: usize,
    /// Who may open a socket (#1733, FR-001): checks the access token of the first frame. None
    /// means the production authenticator, which the orchestrator builds from its store when it
    /// starts; a listener served without one refuses every socket.
    pub authenticator: Option<Arc<dyn Authenticator>>,
    /// The `/auth/*` service on this listener (#1733); without one every `/auth/*` path is 404.
    pub auth_http: Option<Arc<AuthHttp>>,
    /// The owner's user operations (#1733 M4); without them the four requests are refused
    /// `unsupported`.
    pub users: Option<Arc<crate::access::user_ops::UserOps>>,
    /// How long a socket may take to send its first frame (FR-002), then it is closed 4408.
    pub auth_timeout: Duration,
    /// Where the orchestrator reads GitHub for the web client (#2126, FR-018):
    /// `MICOLD_GITHUB_API_URL`, else `https://api.github.com`; tests serve a loopback fake.
    pub github_api: String,
    /// Where the orchestrator reads a project's Jira tickets with its token (#2341): Jira Cloud;
    /// tests a fake.
    pub jira: crate::trackers::jira_api::JiraReader,
    /// Where the connected clients and their frame bytes are counted (#1742, FR-002); the
    /// orchestrator shares one with its ops listener and its links.
    pub metrics: Arc<Metrics>,
    /// Each connection's request budget (#1742, FR-003).
    pub limits: super::config::LimitSettings,
    /// The proxies whose `X-Forwarded-For` names the client behind them: the upgrade limit counts
    /// that address, as sign-in does (#1742, FR-003a).
    pub trusted_proxies: Vec<std::net::IpAddr>,
    /// The drain: on the first stop signal the listener stops accepting and each connection
    /// finishes the frame in hand, sends `going_away` and closes 1012 (#1742, FR-007, FR-008).
    pub shutdown: super::shutdown::Shutdown,
    /// Attached to the orchestrator when it starts, so a test or M18 reads the daemons' facts
    /// in process (#2452); none leaves them unread.
    pub facts: Option<crate::fleet::facts::FactsProbe>,
    /// How often a starting coordinator's dedicated pod is looked at (#2460 M2); tests shorten it.
    pub pod_poll: Duration,
    /// How often the orchestrator looks after the daemons by itself (#3074); tests shorten it.
    pub upkeep_poll: Duration,
    /// How long a daemon has to say what is unsaved on it (#2915 research R9); tests that hold the read back
    /// lengthen it.
    pub unsaved_wait: Option<Duration>,
    /// The review, tracker and workspace operations; the orchestrator sets them when it starts.
    /// Without them their requests are refused `unsupported`.
    pub operations: Option<runtime::Operations>,
}

impl Default for ApiOptions {
    fn default() -> Self {
        Self {
            idle: IDLE,
            poll: POLL,
            handshake: HANDSHAKE,
            max_sockets: MAX_SOCKETS,
            backlog: BACKLOG,
            authenticator: None,
            auth_http: None,
            users: None,
            auth_timeout: AUTH_TIMEOUT,
            github_api: micold_daemon::trackers::github_http::base_url(),
            jira: crate::trackers::jira_api::JiraReader::default(),
            metrics: Arc::default(),
            limits: super::config::LimitSettings::default(),
            trusted_proxies: Vec::new(),
            shutdown: super::shutdown::Shutdown::default(),
            facts: None,
            pod_poll: crate::coordination::coordinator_hooks::POLL,
            upkeep_poll: UPKEEP,
            unsaved_wait: None,
            operations: None,
        }
    }
}

/// Serve `/api/ws` on `listener` for the origins `allow` names, from `directory`, until the
/// returned future is dropped.
pub async fn serve(
    listener: TcpListener,
    allow: OriginAllowList,
    directory: Arc<dyn LinkDirectory>,
    options: ApiOptions,
) -> io::Result<()> {
    let allow = Arc::new(allow);
    let authenticator: Arc<dyn Authenticator> = options
        .authenticator
        .clone()
        .unwrap_or_else(|| Arc::new(DenyAll::default()));
    let feed = Feed::new(Arc::clone(&directory), options.poll, options.backlog);
    let slots = Arc::new(tokio::sync::Semaphore::new(options.max_sockets));
    let upgrades = UpgradeLimit::new(options.limits, options.trusted_proxies.clone());
    let shutdown = options.shutdown.clone();
    let mut sockets = tokio::task::JoinSet::new();
    loop {
        while sockets.try_join_next().is_some() {}
        let (stream, peer) = tokio::select! {
            () = shutdown.token().cancelled() => break,
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(e) => {
                    tracing::warn!(error = %e, "client API accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
        };
        let Ok(slot) = Arc::clone(&slots).try_acquire_owned() else {
            tracing::warn!(peer = %peer, "client API at its socket limit; connection dropped");
            continue;
        };
        let connection = Connection {
            directory: Arc::clone(&directory),
            operations: options.operations.clone(),
            feed: Arc::clone(&feed),
            idle: options.idle,
            role: std::sync::Mutex::new(Role::Viewer),
            authenticator: Arc::clone(&authenticator),
            auth_timeout: options.auth_timeout,
            users: options.users.clone(),
            user: std::sync::Mutex::new(None),
            user_name: std::sync::Mutex::default(),
            metrics: Arc::clone(&options.metrics),
            limits: options.limits,
            shutdown: shutdown.clone(),
        };
        let allow = Arc::clone(&allow);
        let handshake = options.handshake;
        let auth_http = options.auth_http.clone();
        let upgrades = upgrades.clone();
        // Tracked, so the drain waits for it; still owned by `sockets`, so an abort ends it.
        sockets.spawn(shutdown.tracker().track_future(async move {
            let _slot = slot;
            let target = tokio::time::timeout(handshake, peek_path(&stream)).await;
            if let Ok(Some(path)) = &target {
                if auth_http::is_auth_path(path) {
                    match auth_http {
                        Some(http) => http.serve(stream).await,
                        None => {
                            let mut stream = stream;
                            let _ = super::http_min::write_reply(
                                &mut stream,
                                &super::http_min::Reply::error(404, "not_found"),
                            )
                            .await;
                        }
                    }
                    return;
                }
            }
            match tokio::time::timeout(handshake, upgrade(stream, peer, &allow)).await {
                Ok(Some((socket, forwarded))) => {
                    if let Some(limited) = upgrades.hit(peer, forwarded.as_deref()) {
                        connection.metrics.refused(RefusalKind::UpgradeRate);
                        tracing::debug!(peer = %peer, ?limited, "client API upgrade over its limit");
                        // Closed before any authentication frame is read (FR-003a).
                        let mut socket = socket;
                        let frame = CloseFrame {
                            code: CloseCode::Library(CLOSE_RATE_LIMITED),
                            reason: "rate_limited".into(),
                        };
                        let _ = socket.close(Some(frame)).await;
                        return;
                    }
                    connection.run(socket).await;
                }
                Ok(None) => {}
                Err(_) => tracing::debug!(peer = %peer, "client API upgrade timed out"),
            }
        }));
    }
    // Stopped accepting: the port is released now, the open connections drain.
    drop(listener);
    while sockets.join_next().await.is_some() {}
    Ok(())
}

/// The close code of an upgrade over its per-address limit (#1742, FR-003a): the web client shows
/// the rate-limit copy and retries after its normal backoff.
pub const CLOSE_RATE_LIMITED: u16 = 4429;

/// The per-address limit on `/api/ws` upgrades, shared by every connection of the listener.
#[derive(Clone)]
struct UpgradeLimit {
    limiter: Option<Arc<std::sync::Mutex<Box<dyn KeyedLimiter<std::net::IpAddr> + Send>>>>,
    trusted_proxies: Arc<Vec<std::net::IpAddr>>,
    since: std::time::Instant,
}

impl UpgradeLimit {
    fn new(limits: super::config::LimitSettings, trusted_proxies: Vec<std::net::IpAddr>) -> Self {
        let limiter = match limits.upgrades_per_minute {
            Limit::Off => None,
            Limit::On(n) => {
                let limiter: Box<dyn KeyedLimiter<std::net::IpAddr> + Send> =
                    Box::new(RateLimiter::new(n.get() as usize, Duration::from_secs(60)));
                Some(Arc::new(std::sync::Mutex::new(limiter)))
            }
        };
        Self {
            limiter,
            trusted_proxies: Arc::new(trusted_proxies),
            since: std::time::Instant::now(),
        }
    }

    /// Count an upgrade from `peer` (`forwarded`: the last `X-Forwarded-For` line); the refusal
    /// when its address is over the limit.
    fn hit(&self, peer: SocketAddr, forwarded: Option<&str>) -> Option<Limited> {
        let limiter = self.limiter.as_ref()?;
        let address = crate::access::auth_http::forwarded_address(
            &self.trusted_proxies,
            peer.ip(),
            forwarded,
        );
        // An IPv6 client owns a whole /64: it is one source, however it varies the rest.
        let address = match address {
            std::net::IpAddr::V6(v6) => std::net::IpAddr::V6(std::net::Ipv6Addr::from(
                u128::from(v6) & !u128::from(u64::MAX),
            )),
            v4 => v4,
        };
        let now_ms = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX);
        limiter
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .hit(&address, now_ms)
            .err()
    }
}

/// The request target of the request waiting on `stream`, read without consuming a byte: the
/// listener routes `/auth/*` to HTTP and everything else to the upgrade.
async fn peek_path(stream: &TcpStream) -> Option<String> {
    let mut buffer = [0_u8; 1024];
    loop {
        let read = stream.peek(&mut buffer).await.ok()?;
        if read == 0 {
            return None;
        }
        if let Some(end) = buffer[..read].windows(2).position(|w| w == b"\r\n") {
            let line = String::from_utf8_lossy(&buffer[..end]).into_owned();
            let target = line.split(' ').nth(1)?;
            return Some(target.split('?').next().unwrap_or(target).to_owned());
        }
        if read == buffer.len() {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The plain HTTP answer `status`, refusing the upgrade.
fn refusal(status: StatusCode, body: &str) -> ErrorResponse {
    let mut response = ErrorResponse::new(Some(body.to_owned()));
    *response.status_mut() = status;
    response
}

/// The upgrade, when the path is [`PATH`] and the origin allowed (FR-004).
async fn upgrade(
    stream: TcpStream,
    peer: SocketAddr,
    allow: &OriginAllowList,
) -> Option<(WebSocketStream<TcpStream>, Option<String>)> {
    let mut forwarded = None;
    // The signature is tungstenite's: its `ErrorResponse` is the plain HTTP refusal.
    #[allow(clippy::result_large_err)]
    let check = |request: &Request, response: Response| {
        if request.uri().path() != PATH {
            return Err(refusal(StatusCode::NOT_FOUND, "not found"));
        }
        let origin = request
            .headers()
            .get("origin")
            .map(|v| v.to_str().unwrap_or("<not text>"));
        if !allow.allows(origin, peer.ip().is_loopback()) {
            let shown = origin.unwrap_or("<none>");
            tracing::warn!(peer = %peer, "refused origin {shown}");
            return Err(refusal(StatusCode::FORBIDDEN, "origin not allowed"));
        }
        forwarded = request
            .headers()
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        Ok(response)
    };
    match tokio_tungstenite::accept_hdr_async(stream, check).await {
        Ok(socket) => Some((socket, forwarded)),
        Err(e) => {
            tracing::debug!(peer = %peer, error = %e, "client API upgrade not completed");
            None
        }
    }
}

/// What one socket needs.
struct Connection {
    directory: Arc<dyn LinkDirectory>,
    /// The review, tracker and workspace operations.
    operations: Option<runtime::Operations>,
    feed: Arc<Feed>,
    idle: Duration,
    /// The role of the user now, refreshed before every request (#1733, FR-003).
    role: std::sync::Mutex<Role>,
    authenticator: Arc<dyn Authenticator>,
    auth_timeout: Duration,
    users: Option<Arc<crate::access::user_ops::UserOps>>,
    /// Who this socket is, set once its first frame was accepted.
    user: std::sync::Mutex<Option<UserId>>,
    /// The name of that user: a decision about an item names it (#2814 FR-041).
    user_name: std::sync::Mutex<String>,
    /// Counts this socket while it is authenticated, and its frame bytes (#1742).
    metrics: Arc<Metrics>,
    /// This socket's request budget (#1742, FR-003).
    limits: super::config::LimitSettings,
    /// The drain this socket follows.
    shutdown: super::shutdown::Shutdown,
}

/// One connection's request budget (#1742, FR-003): its own bucket, so one tab over its limit
/// never throttles another.
struct Budget {
    bucket: TokenBucket,
    /// The bucket's clock starts here.
    since: Instant,
    /// The refusal's message, naming the limit.
    refusal: String,
}

impl Budget {
    /// A full budget from now; none when the limit is off (never an infinite rate).
    fn new(limits: super::config::LimitSettings) -> Option<Self> {
        let Limit::On(rate) = limits.session_requests_per_second else {
            return None;
        };
        let burst = limits.session_request_burst;
        Some(Self {
            bucket: TokenBucket::new(rate, burst, 0),
            since: Instant::now(),
            refusal: format!("session request limit: {rate}/s, burst {burst}"),
        })
    }

    /// Take a token for request `id`, or the `rate_limited` refusal answering it.
    fn take(&mut self, id: u64) -> Result<(), Box<ServerMessage>> {
        let now_ms = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.bucket.try_take(now_ms).map_err(|_| {
            Box::new(ServerMessage::rate_limited(
                id,
                RefusalKind::SessionRate.label(),
                self.refusal.clone(),
            ))
        })
    }
}

/// How long the notice and the close of a draining connection may take to write.
const GOING_AWAY_TIMEOUT: Duration = Duration::from_secs(5);

/// Why a connection ends.
enum End {
    /// The client went or was released: no close frame of ours.
    Gone,
    /// Close with this code and reason.
    Close(CloseCode, &'static str),
    /// The orchestrator is shutting down: `going_away`, then close 1012 (#1742, FR-007).
    GoingAway,
}

/// How many unsolicited terminal messages wait for a socket before each relay holds its own.
const TERMINAL_QUEUE: usize = 64;

/// One socket's open terminals (#2061): the requests that name no daemon are served only for
/// these, each opened by an `open_terminal` that passed [`authz::may_drive`].
struct Terminals {
    /// Keyed by the parsed session id, so two spellings of one id name one terminal.
    open: HashMap<SessionId, TerminalHandle>,
    /// The daemon each open terminal's session lives on: its input waits on that daemon's link
    /// bandwidth (#1742, FR-005), never on a `busy` answer.
    daemons: HashMap<SessionId, String>,
    /// The structured transcripts this socket follows (#2061 M3a), each opened by an
    /// `open_transcript` that passed [`authz::may_drive`].
    transcripts: HashMap<String, TranscriptHandle>,
    /// The setup runs this socket follows (#2061 M6a2), by location id.
    setups: HashMap<String, SetupHandle>,
    /// The `create_worktree` requests in flight (#2061 M4a), aborted when the socket ends.
    creates: tokio::task::JoinSet<()>,
    /// The `get_project_flow` requests in flight (#3061), aborted when the socket ends.
    reads: tokio::task::JoinSet<()>,
    /// What this socket's window reports in view (#2061 M5g1); ends with the socket.
    view: Option<ViewHandle>,
    sink: mpsc::Sender<ServerMessage>,
}

/// How many `create_worktree` requests one socket may have in flight.
const CREATES_IN_FLIGHT: usize = 2;
/// The most flows of projects that one socket may wait for; their readings take turns.
const READS_IN_FLIGHT: usize = 64;

/// One socket's subscription: the feed's batches and the last seq it was sent.
struct Feeding {
    subscription: Subscription,
    cursor: u64,
}

impl Connection {
    async fn run(self, mut socket: WebSocketStream<TcpStream>) {
        // A socket that raced the stop: no authentication, the notice and the close.
        let end = if self.shutdown.is_draining() {
            self.metrics.refused(RefusalKind::ShuttingDown);
            End::GoingAway
        } else {
            self.serve(&mut socket).await
        };
        match end {
            End::Close(code, reason) => {
                let frame = CloseFrame {
                    code,
                    reason: reason.into(),
                };
                let _ = socket.close(Some(frame)).await;
            }
            End::GoingAway => self.going_away(&mut socket).await,
            End::Gone => {}
        }
    }

    /// Tell the client to reconnect and close 1012, bounded: a peer that stops reading must not
    /// hold the drain (the watchdog forces the exit at the deadline anyway).
    async fn going_away(&self, socket: &mut WebSocketStream<TcpStream>) {
        let notice = ServerMessage {
            id: None,
            body: ServerBody::GoingAway,
        };
        let frame = CloseFrame {
            code: CloseCode::Library(micold_daemon::fleet::carrier::ws_stream::CLOSE_GOING_AWAY),
            reason: "going_away".into(),
        };
        let _ = tokio::time::timeout(GOING_AWAY_TIMEOUT, async {
            if self.send(socket, &notice).await.is_ok() {
                let _ = socket.close(Some(frame)).await;
            }
        })
        .await;
    }

    /// Send `message` as a text frame, counting its bytes.
    async fn send(
        &self,
        socket: &mut WebSocketStream<TcpStream>,
        message: &ServerMessage,
    ) -> Result<(), tokio_tungstenite::tungstenite::Error> {
        let text = serde_json::to_string(message).expect("a server message serializes");
        self.send_text(socket, text).await
    }

    /// Send `text` as a text frame, counting its bytes as client out once sent (#1742).
    async fn send_text(
        &self,
        socket: &mut WebSocketStream<TcpStream>,
        text: String,
    ) -> Result<(), tokio_tungstenite::tungstenite::Error> {
        let n = text.len() as u64;
        socket.send(Message::text(text)).await?;
        self.metrics.add_bytes(Channel::Client, Direction::Out, n);
        Ok(())
    }

    /// The role of the connection's user as of the last check.
    fn role(&self) -> Role {
        *self
            .role
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The first frame (FR-002): `{"type":"auth","token":...}` within the timeout, else the socket
    /// closes (4401, or 4408 on silence) and nothing is sent.
    async fn authenticate(
        &self,
        socket: &mut WebSocketStream<TcpStream>,
    ) -> Result<Principal, End> {
        let unauthenticated =
            End::Close(CloseCode::Library(CLOSE_UNAUTHENTICATED), "unauthenticated");
        let first = tokio::time::timeout(self.auth_timeout, async {
            loop {
                match socket.next().await {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    other => break other,
                }
            }
        })
        .await;
        let frame = match first {
            Err(_) => {
                return Err(End::Close(
                    CloseCode::Library(CLOSE_AUTH_TIMEOUT),
                    "authentication timed out",
                ))
            }
            Ok(Some(Ok(frame))) => frame,
            Ok(_) => return Err(End::Gone),
        };
        let Message::Text(text) = frame else {
            return Err(unauthenticated);
        };
        #[derive(serde::Deserialize)]
        struct AuthFrame {
            #[serde(rename = "type")]
            kind: String,
            token: String,
        }
        let Ok(AuthFrame { kind, token }) = serde_json::from_str(text.as_str()) else {
            return Err(unauthenticated);
        };
        if kind != "auth" {
            return Err(unauthenticated);
        }
        match self.authenticator.authenticate(&token).await {
            Some(principal) => Ok(principal),
            None => Err(unauthenticated),
        }
    }

    /// Whether `principal` may still use the socket, and its role now (FR-003, SC-006): the
    /// role when it differs from the one held for the connection, which it replaces (#1736 R2).
    async fn revalidate(&self, principal: &Principal) -> Result<Option<Role>, End> {
        if self.authenticator.now() >= principal.token_exp {
            return Err(End::Close(
                CloseCode::Library(CLOSE_UNAUTHENTICATED),
                "token expired",
            ));
        }
        match self.authenticator.current(&principal.user).await {
            Some(snapshot) => {
                let mut role = self
                    .role
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let changed = *role != snapshot.role;
                *role = snapshot.role;
                Ok(changed.then_some(snapshot.role))
            }
            None => Err(End::Close(
                CloseCode::Library(CLOSE_UNAUTHENTICATED),
                "unauthenticated",
            )),
        }
    }

    /// [`Self::revalidate`], then `role_changed` to `socket` when the role moved, so the client
    /// learns it within the tick (#1736 FR-001, SC-004): once per change, before anything else
    /// is sent under the new role. `Err` ends the connection.
    async fn refresh(
        &self,
        principal: &Principal,
        socket: &mut WebSocketStream<TcpStream>,
    ) -> Result<(), End> {
        let Some(role) = self.revalidate(principal).await? else {
            return Ok(());
        };
        let pushed = ServerMessage {
            id: None,
            body: ServerBody::RoleChanged {
                role: wire_role(role),
            },
        };
        self.send(socket, &pushed).await.map_err(|_| End::Gone)
    }

    /// A renewal `{"type":"auth","token":...}` sent on a signed-in socket (the client refreshed its
    /// access token): the same user's new token moves the expiry the socket closes at, so a
    /// healthy session is not cut every 15 minutes. Anything else is not a renewal.
    async fn renew(&self, text: &str, principal: &mut Principal) -> Option<Result<(), End>> {
        #[derive(serde::Deserialize)]
        struct Renewal {
            #[serde(rename = "type")]
            kind: String,
            token: String,
        }
        let renewal: Renewal = serde_json::from_str(text).ok()?;
        if renewal.kind != "auth" {
            return None;
        }
        Some(
            match self.authenticator.authenticate(&renewal.token).await {
                Some(renewed) if renewed.user == principal.user => {
                    principal.token_exp = renewed.token_exp;
                    Ok(())
                }
                _ => Err(End::Close(
                    CloseCode::Library(CLOSE_UNAUTHENTICATED),
                    "unauthenticated",
                )),
            },
        )
    }

    async fn serve(&self, socket: &mut WebSocketStream<TcpStream>) -> End {
        let mut principal = tokio::select! {
            () = self.shutdown.token().cancelled() => return End::GoingAway,
            authenticated = self.authenticate(socket) => match authenticated {
                Ok(principal) => principal,
                Err(end) => return end,
            },
        };
        // Counted from authentication until the socket ends, however it ends.
        let _connected = self.metrics.connected(Gauge::ConnectedClients);
        *self
            .role
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = principal.role;
        *self
            .user
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(principal.user.clone());
        self.user_name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone_from(&principal.name);
        let hello = ServerMessage {
            id: None,
            body: ServerBody::AuthOk {
                user: SignedInUser {
                    id: principal.user.as_str().to_owned(),
                    name: principal.name.clone(),
                    role: wire_role(principal.role),
                },
            },
        };
        if self.send(socket, &hello).await.is_err() {
            return End::Gone;
        }
        let mut events = Some(self.authenticator.subscribe());
        let mut ticker = tokio::time::interval(Duration::from_secs(1));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut deadline = Instant::now() + self.idle;
        let mut malformed = 0u32;
        let mut feeding: Option<Feeding> = None;
        let mut budget = Budget::new(self.limits);
        // The confirmations last sent, by daemon and id (#2284).
        let mut confirming: Vec<(String, u64)> = Vec::new();
        let (sink, mut unsolicited) = mpsc::channel(TERMINAL_QUEUE);
        let mut terminals = Terminals {
            open: HashMap::new(),
            daemons: HashMap::new(),
            transcripts: HashMap::new(),
            setups: HashMap::new(),
            creates: tokio::task::JoinSet::new(),
            reads: tokio::task::JoinSet::new(),
            view: None,
            sink,
        };
        loop {
            // A request in hand ran to its reply above; the next frame is not read (FR-008).
            if self.shutdown.is_draining() {
                return End::GoingAway;
            }
            let batch = async {
                match feeding.as_mut() {
                    Some(f) => f.subscription.batches.recv().await,
                    None => std::future::pending().await,
                }
            };
            let event = async {
                match events.as_mut() {
                    Some(events) => events.recv().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = self.shutdown.token().cancelled() => return End::GoingAway,
                _ = ticker.tick() => {
                    if let Err(end) = self.refresh(&principal, socket).await {
                        return end;
                    }
                    // Agents' confirmations reach the user here: the watches hold them, and the
                    // list goes out whenever the set changes (#2284).
                    let items = self.directory.confirmations();
                    let keys: Vec<(String, u64)> =
                        items.iter().map(|c| (c.daemon.clone(), c.id)).collect();
                    if keys != confirming {
                        confirming = keys;
                        let message = ServerMessage {
                            id: None,
                            body: ServerBody::Confirmations { items },
                        };
                        if self.send(socket, &message).await.is_err() {
                            return End::Gone;
                        }
                    }
                }
                event = event => match event {
                    Ok(AuthEvent::Removed(user)) if user == principal.user => {
                        return End::Close(CloseCode::Library(CLOSE_UNAUTHENTICATED), "unauthenticated");
                    }
                    Ok(AuthEvent::Changed(user)) if user == principal.user => {
                        if let Err(end) = self.refresh(&principal, socket).await {
                            return end;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        if let Err(end) = self.refresh(&principal, socket).await {
                            return end;
                        }
                    }
                    Err(RecvError::Closed) => events = None,
                    Ok(_) => {}
                },
                frame = socket.next() => {
                    let Some(Ok(frame)) = frame else { return End::Gone };
                    deadline = Instant::now() + self.idle;
                    if let Message::Text(_) | Message::Binary(_) = &frame {
                        let n = frame.len() as u64;
                        self.metrics.add_bytes(Channel::Client, Direction::In, n);
                    }
                    if let Message::Text(text) = &frame {
                        match self.renew(text.as_str(), &mut principal).await {
                            Some(Ok(())) => continue,
                            Some(Err(end)) => return end,
                            None => {}
                        }
                    }
                    if matches!(frame, Message::Text(_) | Message::Binary(_)) {
                        // The next message is authorized under the role of this moment (SC-006).
                        if let Err(end) = self.refresh(&principal, socket).await {
                            return end;
                        }
                    }
                    let reply = match frame {
                        Message::Text(text) => {
                            self.request(text.as_str(), &mut feeding, &mut terminals, budget.as_mut())
                                .await
                        }
                        Message::Binary(_) => Err(Box::new(ServerMessage::error(
                            None,
                            ErrorCode::Malformed,
                            "binary frames are not part of this API",
                        ))),
                        Message::Close(_) => return End::Gone,
                        _ => continue,
                    };
                    let replies = match reply {
                        Ok(Ok(replies)) => {
                            malformed = 0;
                            replies
                        }
                        Ok(Err(())) => return End::Close(CloseCode::Error, "internal failure"),
                        Err(error) => {
                            let is_malformed = matches!(
                                error.body,
                                ServerBody::Error { code: ErrorCode::Malformed, .. }
                            );
                            malformed = if is_malformed { malformed + 1 } else { 0 };
                            vec![*error]
                        }
                    };
                    for reply in replies {
                        if self.send(socket, &reply).await.is_err() {
                            return End::Gone;
                        }
                    }
                    if malformed >= MALFORMED_LIMIT {
                        return End::Close(CloseCode::Policy, "too many malformed messages");
                    }
                }
                batch = batch => {
                    let Some(f) = feeding.as_mut() else { continue };
                    let changes = match batch {
                        Ok(changes) => changes,
                        Err(RecvError::Lagged(_)) => match self.feed.since(f.cursor) {
                            Since::Changes(changes) => changes,
                            Since::ResyncNeeded(reason) => {
                                let message = ServerMessage {
                                    id: None,
                                    body: ServerBody::ResyncNeeded {
                                        epoch: self.feed.epoch(),
                                        seq: self.feed.last_seq(),
                                        reason,
                                    },
                                };
                                feeding = None;
                                if self.send(socket, &message).await.is_err() {
                                    return End::Gone;
                                }
                                continue;
                            }
                        },
                        Err(RecvError::Closed) => return End::Close(CloseCode::Error, "internal failure"),
                    };
                    if let Some(message) = self.changes(f, changes) {
                        if self.send(socket, &message).await.is_err() {
                            return End::Gone;
                        }
                    }
                }
                Some(message) = unsolicited.recv() => {
                    if self.send(socket, &message).await.is_err() {
                        return End::Gone;
                    }
                }
                () = tokio::time::sleep_until(deadline) => {
                    tracing::debug!("client API connection silent too long; released");
                    return End::Gone;
                }
            }
        }
    }

    /// The `changes` message for those of `changes` after the cursor, which moves past them.
    fn changes(&self, feeding: &mut Feeding, changes: Vec<Change>) -> Option<ServerMessage> {
        let changes: Vec<Change> = changes
            .into_iter()
            .filter(|c| c.seq > feeding.cursor)
            .collect();
        feeding.cursor = changes.last()?.seq;
        Some(ServerMessage {
            id: None,
            body: ServerBody::Changes {
                epoch: self.feed.epoch(),
                changes,
            },
        })
    }

    /// The replies to one text frame: `Err` is a typed error to send; `Ok(Err(()))` an internal
    /// failure that ends the connection.
    async fn request(
        &self,
        text: &str,
        feeding: &mut Option<Feeding>,
        terminals: &mut Terminals,
        budget: Option<&mut Budget>,
    ) -> Result<Result<Vec<ServerMessage>, ()>, Box<ServerMessage>> {
        let request = parse(text)?;
        let id = request.id;
        // Terminal keystrokes and resizes take no token (research R2): typing is never refused.
        let exempt = matches!(
            request.body,
            RequestBody::TerminalInput { .. } | RequestBody::TerminalResize { .. }
        );
        if let (Some(budget), false) = (budget, exempt) {
            if let Err(refusal) = budget.take(id) {
                self.metrics.refused(RefusalKind::SessionRate);
                return Err(refusal);
            }
        }
        // A frame bound for a daemon whose link is over its cap waits for it (FR-005): slowed,
        // never refused, and its route stays open.
        let bound = match &request.body {
            RequestBody::TerminalInput { session, .. }
            | RequestBody::TerminalResize { session, .. } => {
                session_key(session).and_then(|key| terminals.daemons.get(&key).map(String::as_str))
            }
            body => body.daemon(),
        };
        if let Some(at) = bound.and_then(|daemon| self.directory.outbound_ready_at(daemon)) {
            tokio::time::sleep_until(at.into()).await;
        }
        // One audit row per lifecycle request (#1738): the command and where its row goes, if the
        // orchestrator keeps an audit trail.
        let lifecycle = LifecycleCommand::of(&request.body)
            .and_then(|cmd| Some((cmd, self.lifecycle_audit()?)));
        match classify(&request) {
            Access::Read => {}
            // The role `revalidate` refreshed for this very request (FR-008), checked before the
            // daemon is looked up, so nothing of a viewer's change runs (#1736 FR-006, R1).
            Access::Write if !authz::may_change(self.role()) => {
                record(&lifecycle, None, Outcome::Refused { by: Refusal::Role }).await;
                return Err(Box::new(ServerMessage::error(
                    Some(id),
                    ErrorCode::Forbidden,
                    "a viewer may not change sessions",
                )));
            }
            Access::Write | Access::Follow => {
                let refusal = self.refuse_drive(id, &request.body).await;
                match &refusal {
                    Err(_) => {
                        let reason = "internal".to_owned();
                        record(&lifecycle, None, Outcome::Failed { reason }).await;
                    }
                    Ok(Some(_)) => {
                        let by = Refusal::Visibility;
                        record(&lifecycle, None, Outcome::Refused { by }).await;
                    }
                    Ok(None) => {}
                }
                if let Some(refusal) = refusal? {
                    return Err(Box::new(refusal));
                }
            }
            Access::SettingsWrite => {
                if !authz::may_write_settings(self.role()) {
                    return Err(Box::new(ServerMessage::error(
                        Some(id),
                        ErrorCode::Forbidden,
                        "only the orchestrator's owner may change its settings",
                    )));
                }
            }
        }
        if let Some(coordinating) = Arc::clone(&self.directory).coordinating() {
            coordinating
                .admit(&request.body)
                .await
                .map_err(|e| Box::new(e.to_message(id)))?;
        }
        let body = match request.body {
            RequestBody::Ping => ServerBody::Pong,
            RequestBody::ListDaemons => {
                let Ok(snapshot) = self.list().await else {
                    return Ok(Err(()));
                };
                ServerBody::Daemons {
                    rows: snapshot.daemons,
                }
            }
            RequestBody::ListDaemonDetails => {
                let rows = self
                    .directory
                    .list_daemon_details()
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::DaemonDetails { rows }
            }
            RequestBody::ForgetDaemon { daemon } => {
                self.directory
                    .forget_daemon(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::DismissEnvNotice { daemon } => {
                self.directory
                    .dismiss_env_notice(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::GetDaemonEnvAllowlist { daemon } => {
                let (editable, names) = self
                    .directory
                    .daemon_env_allowlist(&daemon, None)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::DaemonEnvAllowlist { editable, names }
            }
            RequestBody::SetDaemonEnvAllowlist { daemon, names } => {
                let (editable, names) = self
                    .directory
                    .daemon_env_allowlist(&daemon, Some(&names))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::DaemonEnvAllowlist { editable, names }
            }
            RequestBody::ReconnectDaemon { daemon } => {
                self.directory
                    .reconnect_daemon(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::CreateEnrollmentToken {
                ttl_seconds,
                label,
                bound_daemon_id,
            } => {
                let service = self.enrollment(id)?;
                let created = enroll_api::create(
                    service,
                    &self.actor(),
                    enroll_api::NewToken {
                        ttl_seconds,
                        label,
                        bound_daemon_id,
                    },
                    self.directory.enrollment_now(),
                )
                .await
                .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::EnrollmentTokenCreated(created)
            }
            RequestBody::ListEnrollmentTokens => {
                let service = self.enrollment(id)?;
                let tokens = enroll_api::list(service, self.directory.enrollment_now())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::EnrollmentTokens { tokens }
            }
            RequestBody::RevokeEnrollmentToken { token_id } => {
                let service = self.enrollment(id)?;
                enroll_api::revoke_token(
                    service,
                    &self.actor(),
                    token_id,
                    self.directory.enrollment_now(),
                )
                .await
                .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::ListUsers => {
                let (users, asker) = self.user_ops(id)?;
                users
                    .list(&asker)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?
            }
            RequestBody::InviteCreate {
                role,
                email,
                ttl_seconds,
            } => {
                let (users, actor) = self.user_ops(id)?;
                users
                    .invite(&actor, role, email, ttl_seconds)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?
            }
            RequestBody::UserSetRole { user, role } => {
                let (users, actor) = self.user_ops(id)?;
                users
                    .set_role(&actor, &user, role)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::UserRemove { user } => {
                let (users, actor) = self.user_ops(id)?;
                users
                    .remove(&actor, &user)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::IdentityUnlink { provider, subject } => {
                let (users, actor) = self.user_ops(id)?;
                users
                    .unlink(&actor, &provider, &subject)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            body @ (RequestBody::ListProvisioners
            | RequestBody::ListProvisionedDaemons
            | RequestBody::AddProvisionedDaemon { .. }
            | RequestBody::EditProvisionedDaemon { .. }
            | RequestBody::StartProvisionedDaemon { .. }
            | RequestBody::StopProvisionedDaemon { .. }
            | RequestBody::RemoveProvisionedDaemon { .. }
            | RequestBody::GetStartAttempt { .. }
            | RequestBody::ReplaceProvisionedDaemon { .. }) => {
                let service = self.directory.provisioning();
                // Read before it is removed: a worker's that belongs to no worker (#2915).
                let removes = match (&body, &service) {
                    (RequestBody::RemoveProvisionedDaemon { daemon, .. }, Some(service)) => {
                        let row = service.row(daemon).await.ok().flatten();
                        let worker =
                            |r: &ProvisionedRow| matches!(r.made_for, MadeFor::Worker { .. });
                        row.filter(worker).map(|row| row.id)
                    }
                    _ => None,
                };
                let removing = match &body {
                    RequestBody::RemoveProvisionedDaemon { daemon, .. } => Some(daemon.clone()),
                    _ => None,
                };
                let answer = crate::fleet::provisioning::service::handle(
                    service.as_deref(),
                    self.role(),
                    &self.actor(),
                    body,
                )
                .await
                .map_err(|e| Box::new(e.to_message(id)))?;
                if let (Some(daemon), ServerBody::Removed { .. }) = (removing, &answer) {
                    self.directory.unplace(&daemon).await;
                }
                match removes {
                    Some(daemon) => match Arc::clone(&self.directory).coordinating() {
                        Some(coordinating) => coordinating.removed(&daemon, answer).await,
                        None => answer,
                    },
                    None => answer,
                }
            }
            RequestBody::RevokeDaemon { daemon_id, reason } => {
                let service = self.enrollment(id)?;
                enroll_api::revoke_daemon(
                    service,
                    &self.actor(),
                    &daemon_id,
                    reason,
                    self.directory.enrollment_now(),
                )
                .await
                .map_err(|e| Box::new(e.to_message(id)))?;
                self.directory.unplace(&daemon_id).await;
                ServerBody::Ok
            }
            RequestBody::ListSessions => {
                let Ok(snapshot) = self.list().await else {
                    return Ok(Err(()));
                };
                ServerBody::Sessions {
                    rows: snapshot.sessions,
                }
            }
            RequestBody::ReadSession {
                daemon,
                project,
                session,
                raw,
            } => {
                let directory = Arc::clone(&self.directory);
                let read = tokio::spawn(async move {
                    directory
                        .read_session(&daemon, &project, &session, raw)
                        .await
                        .map(|entries| (session, entries))
                });
                match read.await {
                    Err(_) => return Ok(Err(())),
                    Ok(Err(error)) => {
                        return Err(Box::new(ServerMessage::error(
                            Some(id),
                            error.code,
                            error.message,
                        )))
                    }
                    Ok(Ok((session, entries))) => ServerBody::SessionContent { session, entries },
                }
            }
            RequestBody::Subscribe { since } => {
                *feeding = None;
                return Ok(Ok(self.subscribe(id, since, feeding).await));
            }
            RequestBody::ListProviders { daemon } => {
                let rows = self
                    .directory
                    .list_providers(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Providers { rows }
            }
            RequestBody::CreateSession {
                daemon,
                project,
                location,
                kind,
                structured,
                prompt,
                permission_mode,
                model,
            } => {
                let created = self
                    .directory
                    .create_session(
                        &daemon,
                        &project,
                        &location,
                        &kind,
                        CreateOptions {
                            structured,
                            prompt: prompt.as_deref(),
                            permission_mode,
                            model: model.as_deref(),
                            picks: None,
                            flow: None,
                        },
                    )
                    .await;
                record(&lifecycle, created.as_deref().ok(), Outcome::of(&created)).await;
                let session = created.map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::SessionCreated { session }
            }
            RequestBody::EndSession { daemon, session } => {
                if let Some(key) = session_key(&session) {
                    terminals.open.remove(&key);
                }
                terminals.transcripts.remove(&session);
                let ended = self.directory.end_session(&daemon, &session).await;
                record(&lifecycle, None, Outcome::of(&ended)).await;
                self.person_ended(session, &ended).await;
                ended.map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::OpenTerminal {
                daemon,
                session,
                from,
            } => {
                let key = session_key(&session);
                if let Some(key) = key {
                    terminals.open.remove(&key);
                }
                let (opened, handle) = self
                    .directory
                    .open_terminal(&daemon, &session, from, terminals.sink.clone())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                // The daemon's answer named this session, so its id parsed.
                if let Some(key) = key {
                    terminals.daemons.insert(key, daemon.clone());
                    terminals.open.insert(key, handle);
                }
                opened
            }
            RequestBody::CloseTerminal { session } => {
                if let Some(key) = session_key(&session) {
                    terminals.daemons.remove(&key);
                }
                return match session_key(&session).and_then(|key| terminals.open.remove(&key)) {
                    Some(_) => Ok(Ok(Vec::new())),
                    None => Err(Box::new(not_open(id))),
                };
            }
            RequestBody::TerminalInput { session, data, .. } => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .map_err(|e| {
                        Box::new(ServerMessage::error(
                            Some(id),
                            ErrorCode::Malformed,
                            format!("data is not base64: {e}"),
                        ))
                    })?;
                let sent = drive(id, terminals, &session, Control::Input(bytes));
                let capped = terminals
                    .daemon_of(&session)
                    .is_some_and(|daemon| self.directory.outbound_capped(daemon));
                if let (true, Ok(_), Some(terminal)) = (capped, &sent, terminals.get(&session)) {
                    terminal.drained().await;
                }
                return sent;
            }
            RequestBody::TerminalResize {
                session,
                cols,
                rows,
            } => {
                return drive(id, terminals, &session, Control::Resize { cols, rows });
            }
            RequestBody::OpenTranscript {
                daemon,
                project,
                session,
                raw,
            } => {
                // The one it replaces keeps running until the new one opened.
                let (opened, handle) = self
                    .directory
                    .open_transcript(&daemon, &project, &session, raw, terminals.sink.clone())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                terminals.transcripts.insert(session, handle);
                opened
            }
            RequestBody::CloseTranscript { session } => {
                return match terminals.transcripts.remove(&session) {
                    Some(_) => Ok(Ok(Vec::new())),
                    None => Err(Box::new(ServerMessage::error(
                        Some(id),
                        ErrorCode::NotFound,
                        "no transcript of this session is open on this socket",
                    ))),
                };
            }
            RequestBody::SendPrompt {
                daemon,
                session,
                text,
                images,
            } => {
                let images = prompt_images(&images).map_err(|why| {
                    Box::new(ApiError::refused("attachment_refused", why).to_message(id))
                })?;
                self.directory
                    .send_prompt(&daemon, &session, &text, images)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                if let Ok(store) = self.services(id) {
                    // A coordinator may say that a user asked for something (#2996 FR-014).
                    let _ = tokio::task::spawn_blocking(move || {
                        store.coordination.user_wrote(&session)
                    })
                    .await;
                }
                ServerBody::Ok
            }
            RequestBody::StopTurn {
                daemon,
                session,
                turn,
            } => {
                self.directory
                    .stop_turn(&daemon, &session, turn)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::StopSession { daemon, session } => {
                let halted = self.directory.halt_session(&daemon, &session).await;
                record(&lifecycle, None, Outcome::of(&halted)).await;
                self.person_ended(session, &halted).await;
                halted.map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::EditQueued {
                daemon,
                session,
                entry,
                text,
                keep,
                pictures,
            } => {
                self.directory
                    .change_queue(
                        &daemon,
                        &session,
                        QueueChange::Edit {
                            entry,
                            text,
                            keep,
                            pictures,
                        },
                    )
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::RemoveQueued {
                daemon,
                session,
                entry,
            } => {
                self.directory
                    .change_queue(&daemon, &session, QueueChange::Remove(entry))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::ReleaseQueue { daemon, session } => {
                self.directory
                    .change_queue(&daemon, &session, QueueChange::Release)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::SendNow {
                daemon,
                session,
                entries,
            } => {
                self.directory
                    .change_queue(&daemon, &session, QueueChange::SendNow(entries))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::InterruptAndSend {
                daemon,
                session,
                turn,
                entry,
            } => {
                let change = QueueChange::InterruptAndSend { turn, entry };
                self.directory
                    .change_queue(&daemon, &session, change)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::TakeQueued {
                daemon,
                session,
                entry,
            } => {
                let taken = self
                    .directory
                    .change_queue(&daemon, &session, QueueChange::Take(entry))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                match taken {
                    Some(taken) => ServerBody::QueuedTaken(taken),
                    None => {
                        let why = "the daemon took no message";
                        return Err(Box::new(
                            ApiError::new(ErrorCode::Internal, why).to_message(id),
                        ));
                    }
                }
            }
            RequestBody::ReadPermissionInput {
                daemon,
                session,
                prompt,
            } => {
                let input = self
                    .directory
                    .permission_input(&daemon, &session, prompt)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::PermissionInput(input)
            }
            RequestBody::AnswerPermission {
                daemon,
                session,
                prompt,
                choice,
            } => {
                self.directory
                    .answer_permission(&daemon, &session, prompt, choice)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::AnswerConfirmation {
                daemon,
                prompt,
                allow,
            } => {
                self.directory
                    .answer_confirmation(&daemon, prompt, allow)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::SetPermissionMode {
                daemon,
                session,
                mode,
            } => {
                self.directory
                    .set_permission_mode(&daemon, &session, mode)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::SetEffort {
                daemon,
                session,
                effort,
            } => {
                self.directory
                    .set_effort(&daemon, &session, effort.as_deref())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::SetModel {
                daemon,
                session,
                model,
            } => {
                self.directory
                    .set_model(&daemon, &session, model.as_deref())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::ReportView { daemon, session } => {
                // Replaced first: a refused or empty report leaves nothing in view.
                terminals.view = None;
                match (daemon, session) {
                    (Some(daemon), Some(session)) => {
                        let handle = self
                            .directory
                            .report_view(&daemon, &session)
                            .map_err(|e| Box::new(e.to_message(id)))?;
                        terminals.view = Some(handle);
                    }
                    (None, None) => {}
                    _ => {
                        return Err(Box::new(ServerMessage::error(
                            Some(id),
                            ErrorCode::Malformed,
                            "report_view names a daemon and a session, or neither",
                        )))
                    }
                }
                ServerBody::Ok
            }
            RequestBody::RenameSession {
                daemon,
                session,
                name,
            } => {
                self.directory
                    .rename_session(&daemon, &session, name.as_deref())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::RestartSession { daemon, session } => {
                self.directory
                    .restart_session(&daemon, &session)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::DismissLostToOom { daemon, session } => {
                self.directory
                    .dismiss_lost_to_oom(&daemon, &session)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            body @ (RequestBody::ReviewStatus { .. }
            | RequestBody::ListChanges { .. }
            | RequestBody::ListPrChanges { .. }
            | RequestBody::FileDiff { .. }
            | RequestBody::PrFileDiff { .. }
            | RequestBody::GetReview { .. }
            | RequestBody::EditReview { .. }
            | RequestBody::SetReviewed { .. }
            | RequestBody::SendReview { .. }) => {
                let answer = self.operations(id)?.review(body).await;
                answer.map_err(|e| Box::new(e.to_message(id)))?
            }
            body @ (RequestBody::ListIssues { .. }
            | RequestBody::ListTickets { .. }
            | RequestBody::GetLabelMapping { .. }
            | RequestBody::SetLabelMapping { .. }
            | RequestBody::GetJiraToken { .. }
            | RequestBody::SetJiraToken { .. }
            | RequestBody::GetGithubTokens { .. }
            | RequestBody::SetGithubTokens { .. }
            | RequestBody::SetGithubToken { .. }
            | RequestBody::GetHeldTokens { .. }) => {
                let answer = self.operations(id)?.tracker(body).await;
                answer.map_err(|e| Box::new(e.to_message(id)))?
            }
            body @ (RequestBody::AddProject { .. }
            | RequestBody::ForgetProject { .. }
            | RequestBody::ListBranches { .. }
            | RequestBody::GetProjectSetup { .. }
            | RequestBody::SetProjectSetup { .. }
            | RequestBody::RunSetup { .. }
            | RequestBody::StopSetup { .. }) => {
                let answer = self.operations(id)?.workspace(body).await;
                answer.map_err(|e| Box::new(e.to_message(id)))?
            }
            RequestBody::ListInterruptedTasks => ServerBody::InterruptedTasks {
                tasks: self
                    .directory
                    .interrupted_tasks()
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::RestartTask { daemon, task } => {
                let restarted = self.directory.restart_task(&daemon, &task).await;
                record(&lifecycle, None, Outcome::of(&restarted)).await;
                restarted.map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::ListGithubTokens => self.tokens(id, |s| s.tokens.list()).await?,
            RequestBody::AddGithubToken { name, value, owner } => {
                let actor = self.actor();
                self.tokens(id, move |s| {
                    s.tokens.add(&actor, &name, &value, owner.as_deref())
                })
                .await?
            }
            RequestBody::ReplaceGithubToken {
                token,
                value,
                owner,
            } => {
                let store = self.stored(id)?;
                let rows = store
                    .replace_token(&self.actor(), token, value, owner)
                    .await;
                stored_answer(
                    id,
                    rows.map(|tokens| ServerBody::GithubTokenList { tokens }),
                )?
            }
            RequestBody::RemoveGithubToken { token, confirm } => {
                let store = self.stored(id)?;
                let rows = store.remove_token(&self.actor(), &token, confirm).await;
                stored_answer(
                    id,
                    rows.map(|tokens| ServerBody::GithubTokenList { tokens }),
                )?
            }
            RequestBody::MapProjectToken { project, token } => {
                let store = self.stored(id)?;
                let rows = store
                    .map_project_token(&self.actor(), &project, token)
                    .await;
                stored_answer(
                    id,
                    rows.map(|tokens| ServerBody::GithubTokenList { tokens }),
                )?
            }
            RequestBody::ListUpstreamCredentials => {
                self.upstreams(id, |s| s.upstreams.list()).await?
            }
            RequestBody::AddUpstreamCredential {
                name,
                url,
                auth,
                value,
            } => {
                let actor = self.actor();
                self.upstreams(id, move |s| {
                    s.upstreams.add(&actor, &name, &url, &auth, &value)
                })
                .await?
            }
            RequestBody::ReplaceUpstreamCredential {
                name,
                value,
                url,
                auth,
            } => {
                let actor = self.actor();
                let moved = url.is_some() || auth.is_some();
                let (changed, new_value) = (
                    name.clone(),
                    value.as_ref().map(|v| {
                        micold_core::access::scoped_credential::SecretToken::new(v.expose().trim())
                    }),
                );
                let body = self
                    .upstreams(id, move |s| {
                        s.upstreams.replace(
                            &actor,
                            &name,
                            value.as_ref(),
                            url.as_deref(),
                            auth.as_ref(),
                        )
                    })
                    .await?;
                // Work in hand holds the old value: it gets the new one before its next call
                // (#2175 M16, FR-042).
                // A new URL or auth is not pushed to work in hand: its next call fails naming the
                // credential rather than send the new value to the old host.
                if moved {
                    self.directory.upstream_changed(&changed, None).await;
                } else if let Some(new_value) = new_value {
                    self.directory
                        .upstream_changed(&changed, Some(new_value))
                        .await;
                }
                body
            }
            RequestBody::RemoveUpstreamCredential { name } => {
                let actor = self.actor();
                let changed = name.clone();
                let body = self
                    .upstreams(id, move |s| s.upstreams.remove(&actor, &name))
                    .await?;
                // Work in hand loses it: its next call fails naming the credential.
                self.directory.upstream_changed(&changed, None).await;
                body
            }
            RequestBody::MapProjectUpstreams { project, names } => {
                let actor = self.actor();
                let identity = project.trim().to_owned();
                let changed = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let seen = Arc::clone(&changed);
                let body = self
                    .upstreams(id, move |s| {
                        let (rows, changed) = s.upstreams.map(&actor, &project, &names)?;
                        seen.store(changed, std::sync::atomic::Ordering::Relaxed);
                        Ok(rows)
                    })
                    .await?;
                // A changed set re-orders the project's running locations (#2630, FR-006,
                // FR-009, research R2): a new upstream is held, an unmapped one's token dropped.
                if changed.load(std::sync::atomic::Ordering::Relaxed) {
                    self.directory.project_upstreams_changed(&identity).await;
                }
                body
            }
            RequestBody::ListProjectRegistry => {
                self.registry(id, |s| s.projects.registry()).await?
            }
            RequestBody::ListCoordinators => {
                self.token_store(id, |s| {
                    s.coordination
                        .coordinator_views()
                        .map(|coordinators| ServerBody::Coordinators { coordinators })
                })
                .await?
            }
            RequestBody::AddProjectRepository {
                project,
                url,
                default_branch,
            } => {
                let actor = self.actor();
                let change = crate::workspaces::projects::RepositoryRequest::Add {
                    url,
                    default_branch,
                };
                self.registry(id, move |s| s.change_repository(&actor, &project, change))
                    .await?
            }
            RequestBody::RemoveProjectRepository {
                project,
                repository,
            } => {
                let actor = self.actor();
                let change = crate::workspaces::projects::RepositoryRequest::Remove { repository };
                self.registry(id, move |s| s.change_repository(&actor, &project, change))
                    .await?
            }
            RequestBody::SetProjectHarness {
                project,
                repository,
            } => {
                let actor = self.actor();
                let change = crate::workspaces::projects::RepositoryRequest::Harness { repository };
                self.registry(id, move |s| s.change_repository(&actor, &project, change))
                    .await?
            }
            // #2778 FR-095: warnings are recorded from M2's workspaces; until then a known project
            // has none.
            RequestBody::ListProjectWarnings { project } => {
                self.token_store(id, move |s| {
                    let known = s
                        .projects
                        .registry()?
                        .iter()
                        .any(|p| p.identity == project.trim());
                    if !known {
                        return Err(TokenFailure::ProjectRefused {
                            reason: "unknown_project",
                            names: Vec::new(),
                        });
                    }
                    Ok(ServerBody::ProjectWarnings {
                        warnings: Vec::new(),
                    })
                })
                .await?
            }
            RequestBody::ListQuestions {
                coordinator,
                status,
            } => {
                self.messages(id, move |s| {
                    s.coordination
                        .question_views(coordinator.as_deref(), status)
                        .map(|questions| ServerBody::Questions { questions })
                })
                .await?
            }
            RequestBody::ListChildren {
                coordinator,
                cursor,
            } => {
                // FR-025: a child whose session shows a permission prompt waits on the user; the
                // directory's snapshot already joined the sessions' live state.
                let prompting: std::collections::HashSet<String> = self
                    .list()
                    .await
                    .map(|snapshot| {
                        snapshot
                            .children
                            .into_iter()
                            .filter(|c| {
                                c.state
                                    == micold_core::platform::client_api::messages::ChildState::WaitingOnUser
                            })
                            .filter_map(|c| c.session)
                            .collect()
                    })
                    .unwrap_or_default();
                self.messages(id, move |s| {
                    s.children(&coordinator, &prompting, cursor.as_deref())
                })
                .await?
            }
            RequestBody::ListQueue { coordinator } => {
                self.messages(id, move |s| {
                    s.coordination
                        .task_views(Some(&coordinator))
                        .map(|tasks| ServerBody::Queue { tasks })
                })
                .await?
            }
            RequestBody::ListPrs { coordinator } => {
                self.messages(id, move |s| {
                    s.coordination
                        .pr_views(Some(&coordinator))
                        .map(|prs| ServerBody::Prs { prs })
                })
                .await?
            }
            RequestBody::GetTaskPlan { task } => {
                self.messages(id, move |s| {
                    s.coordination.task_plan(&task).map(|(body, recorded_at)| {
                        ServerBody::TaskPlan {
                            task,
                            body,
                            recorded_at,
                        }
                    })
                })
                .await?
            }
            RequestBody::GetTaskSteps { task } => {
                self.messages(id, move |s| {
                    s.coordination
                        .task_steps(&task)
                        .map(|(version, steps)| ServerBody::TaskSteps { version, steps })
                })
                .await?
            }
            RequestBody::ReorderQueueTask { task, position } => {
                self.messages(id, move |s| {
                    s.coordination
                        .reorder_as_user(&task, position)
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::CancelQueueTask { task } => {
                self.messages(id, move |c| {
                    c.told(|s| s.cancel_as_user(&task))
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::HoldTask { task } => {
                let by = self.decider();
                self.messages(id, move |c| {
                    c.told(|s| s.hold_as_user(by, &task))
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::SetTaskAutoFix { task, value } => {
                let (actor, _) = self.decider();
                let changed = crate::platform::fix_rule::FixRuleChange::Task(task.clone());
                let body = self
                    .messages(id, move |c| {
                        c.told(|s| s.set_task_auto_fix(&actor, &task, value))
                            .map(|task| ServerBody::Task { task })
                    })
                    .await?;
                self.hand_out_fix_rule(changed);
                body
            }
            RequestBody::RunTaskFirst { task, hold } => {
                let by = self.decider();
                self.messages(id, move |c| {
                    c.told(|s| s.run_first_as_user(by, &task, &hold))
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::ClearTaskFirst { task } => {
                let by = self.decider();
                self.messages(id, move |c| {
                    c.told(|s| s.clear_first_as_user(by, &task))
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::GetFirstRoom { task } => {
                self.messages(id, move |s| {
                    s.coordination
                        .first_room_view(&task)
                        .map(|room| ServerBody::FirstRoom { room })
                })
                .await?
            }
            RequestBody::ResumeTask { task } => {
                let by = self.decider();
                self.messages(id, move |c| {
                    c.told(|s| s.resume_as_user(by, &task))
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::RemoveTaskDependency { task } => {
                self.messages(id, move |c| {
                    c.told(|s| s.remove_dependency_as_user(&task))
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::DecideTask {
                task,
                decision,
                heads,
                note,
            } => {
                if decision == micold_core::platform::client_api::messages::TaskDecision::Approve {
                    self.may_approve(id, "only the owner approves an item")?;
                }
                let by = self.decider();
                let body = self
                    .messages(id, move |c| {
                        c.told(|s| s.decide_as_user(by, &task, decision, heads, note))
                            .map(|task| ServerBody::Task { task })
                    })
                    .await?;
                self.run_merge_gate(id);
                body
            }
            body @ RequestBody::SendTaskFeedback { .. } => {
                let (coordinating, by) = (self.coordinating(id)?, self.named_user());
                let answer = self
                    .operations(id)?
                    .task_feedback(coordinating, by, body)
                    .await;
                let body = answer.map_err(|e| Box::new(e.to_message(id)))?;
                self.run_merge_gate(id);
                body
            }
            RequestBody::WithdrawApproval { task } => {
                self.may_approve(id, "only the owner withdraws an approval")?;
                let (user, _) = self.decider();
                self.messages(id, move |c| {
                    c.told(|s| s.withdraw_as_user(&user, &task))
                        .map(|task| ServerBody::Task { task })
                })
                .await?
            }
            RequestBody::RetryMerge { task } => {
                let body = self
                    .messages(id, move |c| {
                        c.told(|s| s.retry_as_user(&task))
                            .map(|task| ServerBody::Task { task })
                    })
                    .await?;
                self.run_merge_gate(id);
                body
            }
            RequestBody::AnswerQuestion {
                request_id,
                text,
                option,
            } => {
                let user = self.named_user();
                let now = unix_now();
                self.messages(id, move |c| {
                    c.told(|s| {
                        s.answer_as_user(
                            (&user.0, &user.1),
                            &request_id,
                            text.as_deref(),
                            option.as_deref(),
                            now,
                        )
                    })
                    .map(|question| ServerBody::Question { question })
                })
                .await?
            }
            RequestBody::AnswerWorkerProposal {
                proposal,
                answer,
                note,
            } => {
                let user = self.named_user();
                let confirmed = match answer {
                    ProposalAnswer::Decline => None,
                    ProposalAnswer::Confirm => {
                        let services = self.services(id)?;
                        let (coordination, id) =
                            (Arc::clone(&services.coordination), proposal.clone());
                        Some(
                            runtime::confirm_proposal(
                                coordination,
                                user.clone(),
                                id,
                                note.as_deref(),
                            )
                            .await,
                        )
                    }
                };
                self.messages(id, move |s| {
                    let answered = s.told(|s| {
                        let answered = match confirmed {
                            Some(came) => s.answered(&proposal, came?),
                            None => s.decline_proposal(&user, &proposal, note.as_deref()),
                        };
                        answered.map(|(outcome, question, pointer)| ((outcome, question), pointer))
                    });
                    answered.map(|(outcome, question)| ServerBody::WorkerProposalAnswered {
                        outcome,
                        question,
                    })
                })
                .await?
            }
            RequestBody::WorkerSettings { project, before } => {
                let coordination = Arc::clone(&self.services(id)?.coordination);
                let shown = runtime::worker_settings(&coordination, project, before).await;
                let body = shown.map(|settings| ServerBody::WorkerSettings {
                    settings: Box::new(settings),
                });
                body.map_err(|error| refused_call(id, error))?
            }
            RequestBody::RevertWorkerChange { change } => {
                let coordination = Arc::clone(&self.services(id)?.coordination);
                let came =
                    runtime::revert_worker_change(coordination, self.named_user(), change).await;
                let body = came.map(|outcome| ServerBody::WorkerChangeReverted { outcome });
                body.map_err(|error| refused_call(id, error))?
            }
            RequestBody::DismissQuestion { request_id } => {
                let now = unix_now();
                self.messages(id, move |s| {
                    s.coordination
                        .dismiss_question(&request_id, now)
                        .map(|question| ServerBody::Question { question })
                })
                .await?
            }
            RequestBody::UpdateProject { project, patch } => {
                if patch.require_approval.is_some() {
                    let why = "only the owner changes whether a merge needs an approval";
                    self.may_approve(id, why)?;
                }
                // The switch of the approval is recorded with the user (#2814 FR-048).
                let actor = match patch.require_approval {
                    Some(_) => self.decider().0,
                    None => self.actor(),
                };
                let store = self.stored(id)?;
                let projects = store.update_project(&actor, &project, *patch).await;
                let registry = |projects| ServerBody::ProjectRegistry { projects };
                self.with_lagging(stored_answer(id, projects.map(registry))?)
            }
            RequestBody::DeleteProject {
                project,
                remove_credentials,
            } => {
                let actor = self.actor();
                self.registry(id, move |s| {
                    s.delete_project(&actor, &project, &remove_credentials)
                })
                .await?
            }
            RequestBody::SetProjectJiraToken { project, token } => {
                let actor = self.actor();
                self.token_store(id, move |s| {
                    s.projects
                        .set_project_jira_token(&actor, &project, token.as_ref())
                        .map(|saved| ServerBody::JiraToken { saved })
                })
                .await?
            }
            // User-only coordinator requests (#2451): the role check is `classify`'s above; the
            // registry check and the audit entry are the service's.
            RequestBody::CreateCoordinator {
                name,
                projects,
                choices,
                ..
            } => {
                let actor = self.actor();
                self.token_store(id, move |s| {
                    s.coordination
                        .create_coordinator(&actor, &name, projects, &choices.unwrap_or_default())
                        .map(|coordinator| ServerBody::Coordinator { coordinator })
                })
                .await?
            }
            RequestBody::SetCoordinatorSetting {
                coordinator,
                change,
                confirm,
            } => {
                if matches!(change, CoordinatorSettingChange::Approval(_)) {
                    self.owners_approval(id)?;
                }
                let name = change.name();
                match change.value() {
                    Err(choices) => invalid_setting(name, choices),
                    Ok(value) => {
                        let actor = self.decider().0;
                        if let CoordinatorSettingChange::Approval(_) = change {
                            let value = value.and_then(|value| match value {
                                CoordinatorSetting::Approval(value) => Some(value),
                                _ => None,
                            });
                            self.token_store(id, move |s| {
                                s.coordination
                                    .set_coordinator_setting(
                                        &actor,
                                        &coordinator,
                                        value,
                                        confirm.as_ref(),
                                    )
                                    .map(coordinator_or_outdated)
                            })
                            .await?
                        } else {
                            let reply = self
                                .token_store(id, move |s| {
                                    s.coordination
                                        .set_coordinator_value(&actor, &coordinator, name, value)
                                        .map(|coordinator| ServerBody::Coordinator { coordinator })
                                })
                                .await?;
                            self.capacity_changed(id).await?;
                            reply
                        }
                    }
                }
            }
            RequestBody::SetTaskSetting {
                task,
                change,
                confirm,
            } => {
                if matches!(change, TaskSettingChange::Approval(_)) {
                    self.owners_approval(id)?;
                }
                match change.value() {
                    Err(choices) => invalid_setting(change.name(), choices),
                    Ok(value) => {
                        let actor = self.decider().0;
                        if let TaskSettingChange::Approval(_) = change {
                            let value = value.and_then(|value| match value {
                                TaskSetting::Approval(value) => Some(value),
                                TaskSetting::MaxCiBounces(_) => None,
                            });
                            self.messages(id, move |c| {
                                c.told(|s| {
                                    s.set_task_setting(&actor, &task, value, confirm.as_ref())
                                        .map(task_or_outdated)
                                })
                            })
                            .await?
                        } else {
                            let value = value.and_then(|value| match value {
                                TaskSetting::MaxCiBounces(limit) => Some(limit),
                                TaskSetting::Approval(_) => None,
                            });
                            let reply = self
                                .messages(id, move |c| {
                                    c.told(|s| {
                                        s.set_task_max_ci_bounces(&actor, &task, value)
                                            .map(|(task, told)| (ServerBody::Task { task }, told))
                                    })
                                })
                                .await?;
                            self.capacity_changed(id).await?;
                            reply
                        }
                    }
                }
            }
            RequestBody::PreviewApproval { change } => {
                self.token_store(id, move |s| {
                    s.coordination
                        .preview_approval(&change)
                        .map(|preview| ServerBody::ApprovalPreview { preview })
                })
                .await?
            }
            RequestBody::SetCoordinatorProjects {
                coordinator,
                projects,
                confirm,
            } => {
                let actor = self.actor();
                let owner = authz::may_approve(self.role());
                let consent = ApprovalConsent { owner, confirm };
                self.token_store(id, move |s| {
                    s.coordination
                        .set_coordinator_projects(&actor, &coordinator, projects, consent)
                        .map(coordinator_or_outdated)
                })
                .await?
            }
            RequestBody::SetCoordinatorChoices {
                coordinator,
                choices,
            } => {
                let actor = self.actor();
                self.token_store(id, move |s| {
                    s.coordination
                        .set_coordinator_choices(&actor, &coordinator, &choices)
                        .map(|coordinator| ServerBody::Coordinator { coordinator })
                })
                .await?
            }
            RequestBody::SetCoordinatorAutoFix { coordinator, on } => {
                let (actor, _) = self.decider();
                let changed =
                    crate::platform::fix_rule::FixRuleChange::Coordinator(coordinator.clone());
                let body = self
                    .token_store(id, move |s| {
                        s.coordination
                            .set_coordinator_auto_fix(&actor, &coordinator, on)
                            .map(|coordinator| ServerBody::Coordinator { coordinator })
                    })
                    .await?;
                self.hand_out_fix_rule(changed);
                body
            }
            RequestBody::SetDefaultModel { role, model } => {
                let actor = self.actor();
                self.token_store(id, move |s| {
                    s.coordination
                        .set_default_model(&actor, role, &model)
                        .map(|default_models| ServerBody::DefaultModels { default_models })
                })
                .await?
            }
            // The coordinator runtime (#2460 M1): user-only as `classify` says; the start's daemon
            // passed `refuse_drive`.
            RequestBody::StartCoordinatorSession {
                coordinator,
                daemon,
            } => {
                let started = self.coordinating(id)?;
                let started = started.start_session(self.actor(), coordinator, daemon);
                runtime_answer(id, started.await)?
            }
            RequestBody::StartCoordinator { coordinator } => {
                let restarted = self.coordinating(id)?.restart(self.actor(), coordinator);
                runtime_answer(id, restarted.await)?
            }
            RequestBody::RemoveCoordinator {
                coordinator,
                accept_loss,
            } => self
                .coordinating(id)?
                .remove(self.actor(), coordinator, accept_loss)
                .await
                .map_err(|e| Box::new(e.to_message(id)))?,
            RequestBody::DiscardWorkerPod { unit, seen } => self
                .coordinating(id)?
                .discard(self.actor(), unit, seen)
                .await
                .map_err(|e| Box::new(e.to_message(id)))?,
            RequestBody::ContinueAtLastSize { unit } => self
                .coordinating(id)?
                .continue_at_last_size(self.actor(), unit)
                .await
                .map_err(|e| Box::new(e.to_message(id)))?,
            RequestBody::GetProposalRoom { proposal } => self
                .coordinating(id)?
                .proposal_room(proposal)
                .await
                .map_err(|e| Box::new(e.to_message(id)))?,
            RequestBody::StartWorkerSession { unit } => self
                .coordinating(id)?
                .start_worker(unit)
                .await
                .map_err(|e| Box::new(e.to_message(id)))?,
            RequestBody::GetCoordinatorRuntime { coordinator } => {
                runtime_answer(id, self.coordinating(id)?.runtime(coordinator).await)?
            }
            // A coordinator's state area (#3160): who may as `classify` says.
            RequestBody::ListStateFiles { coordinator } => {
                self.state_files(id, coordinator, AreaFilesAsk::List)
                    .await?
            }
            RequestBody::ReadStateFile { coordinator, path } => {
                let ask = AreaFilesAsk::Read { path };
                self.state_files(id, coordinator, ask).await?
            }
            RequestBody::WriteStateFile {
                coordinator,
                path,
                content,
                base,
            } => {
                let ask = AreaFilesAsk::Write {
                    path,
                    content,
                    base,
                };
                self.state_files(id, coordinator, ask).await?
            }
            RequestBody::GetImplementationRules { project } => {
                self.token_store(id, move |s| {
                    s.coordination
                        .implementation_rules(&project)
                        .map(|rules| ServerBody::ImplementationRules { rules })
                })
                .await?
            }
            RequestBody::SetImplementationRules {
                project,
                text,
                base,
            } => {
                let (_, user) = self.named_user();
                let changed = project.clone();
                let body = self
                    .token_store(id, move |s| {
                        s.coordination
                            .set_implementation_rules(&user, &project, &text, &base)
                            .map(|(saved, rules)| ServerBody::ImplementationRulesSaved {
                                saved,
                                rules,
                            })
                    })
                    .await?;
                if matches!(
                    body,
                    ServerBody::ImplementationRulesSaved { saved: true, .. }
                ) {
                    let coordinating = self.coordinating(id)?;
                    let project = changed.clone();
                    tokio::task::spawn_blocking(move || coordinating.tell_rules(&project));
                    self.hand_out_fix_rule(crate::platform::fix_rule::FixRuleChange::Project(
                        changed,
                    ));
                }
                body
            }
            RequestBody::DismissTrackerNotice { project } => {
                self.token_store(id, move |s| {
                    s.projects
                        .dismiss_tracker_notice(&project)
                        .map(|()| ServerBody::Ok)
                })
                .await?
            }
            RequestBody::GetStartupScript { daemon } => {
                let (editable, script) = self
                    .directory
                    .startup_script(&daemon, None)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::StartupScript { editable, script }
            }
            RequestBody::SetStartupScript { daemon, script } => {
                let (editable, script) = self
                    .directory
                    .startup_script(&daemon, Some(script.as_ref()))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::StartupScript { editable, script }
            }
            RequestBody::GetSettings { daemon } => ServerBody::Settings {
                settings: self
                    .directory
                    .get_settings(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::RefreshClaudeState { daemon } => ServerBody::ClaudeState {
                report: self
                    .directory
                    .refresh_claude_state(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::GetTokenUse { subject, period } => ServerBody::TokenUse {
                view: Box::new(
                    self.directory
                        .get_token_use(&subject, period)
                        .await
                        .map_err(|e| Box::new(e.to_message(id)))?,
                ),
            },
            RequestBody::MarkSuggestion {
                subject,
                rule,
                key,
                state,
            } => {
                let (by, _) = self.decider();
                self.directory
                    .mark_suggestion(&subject, &rule, &key, state, &by)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::SuggestionMarked
            }
            RequestBody::GetPlanUsage { daemon } => ServerBody::PlanUsage {
                usage: self
                    .directory
                    .get_plan_usage(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::RenderPromptTemplate {
                daemon,
                project,
                location,
                issue_title,
                issue_body,
            } => ServerBody::RenderedPrompt {
                text: self
                    .directory
                    .render_prompt_template(
                        &daemon,
                        &project,
                        &location,
                        issue_title.as_deref(),
                        issue_body.as_deref(),
                    )
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::GetStartup { daemon } => ServerBody::Startup {
                startup: self
                    .directory
                    .get_startup(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::UpdateSettings { daemon, change } => ServerBody::Settings {
                settings: self
                    .directory
                    .update_settings(&daemon, &change)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::OpenSetup {
                daemon,
                project,
                location,
            } => {
                let (opened, handle) = self
                    .operations(id)?
                    .follow_setup(&daemon, &project, &location, terminals.sink.clone())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                terminals.setups.insert(location, handle);
                opened
            }
            RequestBody::CloseSetup { location } => {
                return match terminals.setups.remove(&location) {
                    Some(_) => Ok(Ok(Vec::new())),
                    None => Err(Box::new(ServerMessage::error(
                        Some(id),
                        ErrorCode::NotFound,
                        "no setup run of this location is open on this socket",
                    ))),
                };
            }
            RequestBody::GetProjectFlow { project } => {
                // The files are read from GitHub, which takes seconds: answered from a task of its
                // own, so this socket keeps reading and serving the other settings meanwhile.
                while terminals.reads.try_join_next().is_some() {}
                if terminals.reads.len() >= READS_IN_FLIGHT {
                    return Err(Box::new(ServerMessage::refused(
                        id,
                        "busy",
                        "this connection already reads many flows; wait for them to finish",
                    )));
                }
                let coordination = Arc::clone(&self.services(id)?.coordination);
                let sink = terminals.sink.clone();
                terminals.reads.spawn(async move {
                    let read = coordination.project_flow(project).await;
                    let reply = match read {
                        Ok(flow) => ServerMessage::reply(id, ServerBody::ProjectFlow { flow }),
                        Err(error) => *refused_call(id, error),
                    };
                    if sink.send(reply).await.is_err() {
                        tracing::debug!(id, "get_project_flow answered after its socket closed");
                    }
                });
                return Ok(Ok(Vec::new()));
            }
            body @ RequestBody::CreateWorktree { .. } => {
                // A worktree's setup can run for minutes: answer from a task of its own, so this
                // socket keeps reading, answering pings and relaying output meanwhile.
                while terminals.creates.try_join_next().is_some() {}
                if terminals.creates.len() >= CREATES_IN_FLIGHT {
                    return Err(Box::new(ServerMessage::refused(
                        id,
                        "busy",
                        "this connection already creates worktrees; wait for one to finish",
                    )));
                }
                let operations = self.operations(id)?.clone();
                let sink = terminals.sink.clone();
                terminals.creates.spawn(async move {
                    let reply = match operations.workspace(body).await {
                        Ok(created) => ServerMessage::reply(id, created),
                        Err(e) => e.to_message(id),
                    };
                    if sink.send(reply).await.is_err() {
                        tracing::debug!(id, "create_worktree answered after its socket closed");
                    }
                });
                return Ok(Ok(Vec::new()));
            }
        };
        Ok(Ok(vec![ServerMessage::reply(id, body)]))
    }

    /// The refusal of a write or follow request whose daemon this connection may not drive
    /// (#2061, D1, [`authz::may_drive`]); `None` when it may. It is not the role guard: a
    /// viewer's write is refused by [`authz::may_change`] before this runs (#1736). A request
    /// that names no daemon (`terminal_input`, `terminal_resize`, `close_terminal`,
    /// `close_transcript`, `close_setup`) addresses a stream this socket opened, and is served
    /// only for a session in its [`Terminals`], each checked here when opened.
    async fn refuse_drive(
        &self,
        id: u64,
        body: &RequestBody,
    ) -> Result<Option<ServerMessage>, Box<ServerMessage>> {
        let Some(daemon) = body.daemon() else {
            return Ok(None);
        };
        let Ok(snapshot) = self.list().await else {
            return Err(Box::new(ServerMessage::error(
                Some(id),
                ErrorCode::Internal,
                "the daemon list failed",
            )));
        };
        Ok((!authz::may_drive(&snapshot.daemons, daemon)).then(|| {
            ServerMessage::refused(
                id,
                authz::NOT_PERMITTED,
                "this daemon's sessions may not be driven from here",
            )
        }))
    }

    /// The enrollment service for request `id`, when this connection's role may manage
    /// enrollment and this orchestrator has a CA (#1729, FR-019).
    fn enrollment(
        &self,
        id: u64,
    ) -> Result<Arc<micold_core::access::enroll::EnrollmentService>, Box<ServerMessage>> {
        if !authz::may_manage_enrollment(self.role()) {
            return Err(Box::new(ServerMessage::error(
                Some(id),
                ErrorCode::Forbidden,
                "only the orchestrator's owner manages enrollment",
            )));
        }
        self.directory.enrollment_service().ok_or_else(|| {
            Box::new(ServerMessage::refused(
                id,
                "unsupported",
                "this orchestrator has no enrollment CA: start it with --enroll-listen",
            ))
        })
    }

    /// The user operations and who is asking, for request `id`: owner only (#1733, FR-012).
    fn user_ops(
        &self,
        id: u64,
    ) -> Result<(Arc<crate::access::user_ops::UserOps>, UserId), Box<ServerMessage>> {
        if !authz::may_manage_users(self.role()) {
            return Err(Box::new(ServerMessage::error(
                Some(id),
                ErrorCode::Forbidden,
                "only the orchestrator's owner manages users",
            )));
        }
        match (self.users.clone(), self.current_user()) {
            (Some(users), Some(actor)) => Ok((users, actor)),
            _ => Err(Box::new(ServerMessage::refused(
                id,
                "unsupported",
                "this orchestrator has no user store",
            ))),
        }
    }

    /// Refuses `forbidden`, saying `why`, whoever may not approve an item (#2814 FR-040).
    fn may_approve(&self, id: u64, why: &str) -> Result<(), Box<ServerMessage>> {
        if authz::may_approve(self.role()) {
            return Ok(());
        }
        Err(Box::new(ServerMessage::error(
            Some(id),
            ErrorCode::Forbidden,
            why,
        )))
    }

    /// One request about a coordinator's state area (#3160), answered as the client reads it.
    async fn state_files(
        &self,
        id: u64,
        coordinator: String,
        ask: AreaFilesAsk,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        let answered = self.coordinating(id)?.state_files(coordinator, ask).await;
        let answer = answered.map_err(|e| Box::new(e.to_message(id)))?;
        Ok(match answer {
            AreaFilesAnswer::Listed(files) => ServerBody::StateFiles { files },
            AreaFilesAnswer::File {
                content,
                version,
                editable,
            } => ServerBody::StateFile {
                content,
                version,
                editable,
            },
            AreaFilesAnswer::Written { version } => ServerBody::StateFileWritten {
                outcome: StateFileWrite::Written { version },
            },
            AreaFilesAnswer::Conflict { content, version } => ServerBody::StateFileWritten {
                outcome: StateFileWrite::Conflict { content, version },
            },
        })
    }

    /// Hand the workers that `change` concerns their new rule; the answer does not wait for it.
    fn hand_out_fix_rule(&self, change: crate::platform::fix_rule::FixRuleChange) {
        let directory = Arc::clone(&self.directory);
        tokio::spawn(async move { directory.fix_rule_changed(change).await });
    }

    /// The id and name of this connection's user, for a decision about an item.
    fn decider(&self) -> (String, String) {
        let user = self
            .user
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map_or_else(|| self.actor(), |user| user.as_str().to_owned());
        let name = self
            .user_name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        (user, name)
    }

    /// [`Self::decider`], whose name is that of the role where the user has none.
    fn named_user(&self) -> (String, String) {
        let mut user = self.decider();
        if user.1.trim().is_empty() {
            self.role().as_str().clone_into(&mut user.1);
        }
        user
    }

    /// Carries a decision out now rather than at the next tick; the answer does not wait for GitHub.
    fn run_merge_gate(&self, id: u64) {
        if let Ok(coordinating) = self.coordinating(id) {
            coordinating.run_merge_gate();
        }
    }

    /// Refuses request `id`, a change of an approval, to all but an owner (#3247, FR-011).
    fn owners_approval(&self, id: u64) -> Result<(), Box<ServerMessage>> {
        if authz::may_approve(self.role()) {
            return Ok(());
        }
        let why = "only the owner changes whether a merge needs an approval";
        Err(Box::new(ServerMessage::refused(id, "owner_only", why)))
    }

    /// Who the audit trail names for this connection's changes: its role, until sign-in names a
    /// user (#2126, FR-016).
    fn actor(&self) -> String {
        format!("client:{}", self.role().as_str())
    }

    /// Who a lifecycle row names: the signed-in user, else the role (#1738, FR-008).
    fn lifecycle_actor(&self) -> String {
        lifecycle::actor(self.current_user().as_ref(), self.role())
    }

    /// The signed-in user of this connection, when one is known.
    fn current_user(&self) -> Option<UserId> {
        self.user
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The writer of this connection's lifecycle rows; `None` where the orchestrator has no audit
    /// trail, which is logged and writes nothing.
    fn lifecycle_audit(&self) -> Option<LifecycleAudit> {
        let Some(services) = self.directory.services() else {
            tracing::debug!("no audit trail: lifecycle requests are not recorded");
            return None;
        };
        Some(LifecycleAudit {
            log: Arc::clone(&services.log),
            actor: self.lifecycle_actor(),
        })
    }

    /// Run `call` on the GitHub token store on a blocking thread (#2126): the token list, or the
    /// typed error; `confirm_required` is a reply, not an error.
    async fn tokens(
        &self,
        id: u64,
        call: impl FnOnce(&Services) -> Result<Vec<GithubTokenRow>, TokenFailure> + Send + 'static,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        self.token_store(id, move |s| {
            call(s).map(|tokens| ServerBody::GithubTokenList { tokens })
        })
        .await
    }

    /// An upstream credential request (#2175 M16) on the store, answered
    /// `upstream_credential_list`.
    async fn upstreams(
        &self,
        id: u64,
        call: impl FnOnce(&Services) -> Result<Vec<UpstreamCredentialRow>, TokenFailure>
            + Send
            + 'static,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        self.token_store(id, move |s| {
            call(s).map(|upstreams| ServerBody::UpstreamCredentialList { upstreams })
        })
        .await
    }

    /// A registry request (#2126 M4) on the token store, answered `project_registry`.
    async fn registry(
        &self,
        id: u64,
        call: impl FnOnce(&Services) -> Result<Vec<RegistryProject>, TokenFailure> + Send + 'static,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        let body = self
            .token_store(id, move |s| {
                call(s).map(|projects| ServerBody::ProjectRegistry { projects })
            })
            .await?;
        Ok(self.with_lagging(body))
    }

    /// #2341: in a `project_registry` answer, a project with a tracker lists the daemons placing it
    /// that cannot follow it.
    fn with_lagging(&self, mut body: ServerBody) -> ServerBody {
        if let (ServerBody::ProjectRegistry { projects }, Some(operations)) =
            (&mut body, &self.operations)
        {
            operations.mark_lagging(projects);
        }
        body
    }

    /// The review, tracker and workspace operations, or the refusal where there are none.
    fn operations(&self, id: u64) -> Result<&runtime::Operations, Box<ServerMessage>> {
        self.operations.as_ref().ok_or_else(|| {
            let why = "this request is not served here";
            Box::new(ServerMessage::refused(id, "unsupported", why))
        })
    }

    /// Those that change the token store, or the refusal where there is none.
    fn stored(&self, id: u64) -> Result<runtime::Stored, Box<ServerMessage>> {
        let stored = self.operations.as_ref().and_then(|o| o.stored());
        stored.ok_or_else(|| Box::new(no_token_store(id)))
    }

    /// The store the coordinator runtime lives on (#2460), or the refusal where there is none.
    fn services(&self, id: u64) -> Result<Arc<Services>, Box<ServerMessage>> {
        self.directory.services().ok_or_else(|| no_coordinators(id))
    }

    /// `call` on the token store off the runtime's thread; a refusal is its typed error.
    async fn token_store(
        &self,
        id: u64,
        call: impl FnOnce(&Services) -> Result<ServerBody, TokenFailure> + Send + 'static,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        let Some(store) = self.directory.services() else {
            return Err(Box::new(no_token_store(id)));
        };
        let done = tokio::task::spawn_blocking(move || call(&store))
            .await
            .map_err(|_| {
                Box::new(ServerMessage::error(
                    Some(id),
                    ErrorCode::Internal,
                    "the token store failed",
                ))
            })?;
        stored_answer(id, done)
    }

    /// The user stopped or deleted `session`, which may be one they started in a finished worker. They are
    /// done with it too when its daemon does not answer, so that its pod is not kept for them.
    async fn person_ended(&self, session: String, ended: &Result<(), ApiError>) {
        let is_done = match ended {
            Ok(()) => true,
            Err(e) => matches!(e.code, ErrorCode::DaemonUnreachable | ErrorCode::Timeout),
        };
        if !is_done {
            return;
        }
        if let Some(coordinating) = Arc::clone(&self.directory).coordinating() {
            coordinating.ended(session).await;
        }
    }

    /// Offers and starts what a changed value of a setting makes room for.
    async fn capacity_changed(&self, id: u64) -> Result<(), Box<ServerMessage>> {
        let told = self.messages(id, |c| {
            c.capacity_changed();
            Ok(ServerBody::Ok)
        });
        told.await.map(drop)
    }

    /// The coordinators' operations, or the refusal where there are none.
    fn coordinating(&self, id: u64) -> Result<Coordinating, Box<ServerMessage>> {
        let coordinating = Arc::clone(&self.directory).coordinating();
        coordinating.ok_or_else(|| no_coordinators(id))
    }

    /// A request about the coordinators or their work, off the runtime's thread. A refusal answers
    /// its code.
    async fn messages(
        &self,
        id: u64,
        call: impl FnOnce(
                &Coordinating,
            ) -> Result<
                ServerBody,
                micold_core::platform::protocol::messages::CoordinatorCallError,
            > + Send
            + 'static,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        let coordinating = self.coordinating(id)?;
        let done = tokio::task::spawn_blocking(move || call(&coordinating));
        let done = done.await.map_err(|_| {
            Box::new(ServerMessage::error(
                Some(id),
                ErrorCode::Internal,
                "the message store failed",
            ))
        })?;
        done.map_err(|error| refused_call(id, error))
    }

    /// The directory's list, on its own task so a panic there is an internal failure.
    async fn list(&self) -> Result<micold_core::platform::client_api::messages::Snapshot, ()> {
        let directory = Arc::clone(&self.directory);
        tokio::spawn(async move { directory.list().await })
            .await
            .map_err(|_| ())
    }

    async fn subscribe(
        &self,
        id: u64,
        since: Option<micold_core::platform::client_api::messages::Position>,
        feeding: &mut Option<Feeding>,
    ) -> Vec<ServerMessage> {
        let subscribed = self.feed.subscribe(since).await;
        // After the subscribe: its pass may have started a new epoch.
        let epoch = self.feed.epoch();
        match subscribed {
            Subscribed::ResyncNeeded { seq, reason } => vec![ServerMessage::reply(
                id,
                ServerBody::ResyncNeeded { epoch, seq, reason },
            )],
            Subscribed::Snapshot(subscription, snapshot) => {
                *feeding = Some(Feeding {
                    subscription,
                    cursor: snapshot.seq,
                });
                vec![ServerMessage::reply(
                    id,
                    ServerBody::Subscribed {
                        epoch,
                        seq: snapshot.seq,
                        snapshot: Some(*snapshot),
                    },
                )]
            }
            Subscribed::Resumed(subscription, changes) => {
                let seq = since.map_or(0, |p| p.seq);
                let mut f = Feeding {
                    subscription,
                    cursor: seq,
                };
                let mut out = vec![ServerMessage::reply(
                    id,
                    ServerBody::Subscribed {
                        epoch,
                        seq,
                        snapshot: None,
                    },
                )];
                out.extend(self.changes(&mut f, changes));
                *feeding = Some(f);
                out
            }
        }
    }
}

/// The answer to a change of a coordinator that an approval's preview can turn down (#3247).
fn coordinator_or_outdated(changed: Result<CoordinatorRow, ApprovalPreview>) -> ServerBody {
    match changed {
        Ok(coordinator) => ServerBody::Coordinator { coordinator },
        Err(preview) => ServerBody::ConfirmationOutdated { preview },
    }
}

/// The answer to a choice that a setting does not have (#3247, FR-005).
fn invalid_setting(setting: &str, choices: Vec<&str>) -> ServerBody {
    ServerBody::InvalidSetting {
        setting: setting.to_owned(),
        choices: choices.into_iter().map(str::to_owned).collect(),
    }
}

/// The answer to a `set_task_setting`, and what is to be told of the change.
fn task_or_outdated<P>(
    made: Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<P>,
        ),
        ApprovalPreview,
    >,
) -> (ServerBody, Option<P>) {
    match made {
        Ok((task, pointer)) => (ServerBody::Task { task }, pointer),
        Err(preview) => (ServerBody::ConfirmationOutdated { preview }, None),
    }
}

/// The answer to request `id` that `error` refuses.
fn refused_call(
    id: u64,
    error: micold_core::platform::protocol::messages::CoordinatorCallError,
) -> Box<ServerMessage> {
    Box::new(if error.code == "internal" {
        ServerMessage::error(Some(id), ErrorCode::Internal, error.message)
    } else {
        ServerMessage::refused(id, error.code, error.message)
    })
}

/// The terminal key of a session named on the wire; `None` for a string that is no session id.
/// The refusal of an orchestrator that keeps no coordinators.
fn no_coordinators(id: u64) -> Box<ServerMessage> {
    Box::new(ServerMessage::refused(
        id,
        "unsupported",
        "this orchestrator keeps no coordinators",
    ))
}

/// A coordinator runtime answer to request `id`, or its typed error (#2460).
fn runtime_answer(
    id: u64,
    result: Result<micold_core::platform::client_api::messages::CoordinatorRuntimeView, ApiError>,
) -> Result<ServerBody, Box<ServerMessage>> {
    result
        .map(|runtime| ServerBody::CoordinatorRuntime { runtime })
        .map_err(|error| Box::new(error.to_message(id)))
}

fn session_key(session: &str) -> Option<SessionId> {
    session.parse().ok().map(SessionId)
}

impl Terminals {
    /// The daemon `session`'s open terminal lives on.
    fn daemon_of(&self, session: &str) -> Option<&str> {
        self.daemons.get(&session_key(session)?).map(String::as_str)
    }

    /// The open terminal of the session named `session`.
    fn get(&self, session: &str) -> Option<&TerminalHandle> {
        self.open.get(&session_key(session)?)
    }
}

/// `refused {reason: "terminal_not_open"}`: the socket has no open terminal for the session.
fn not_open(id: u64) -> ServerMessage {
    ServerMessage::refused(
        id,
        "terminal_not_open",
        "no terminal of this session is open on this connection",
    )
}

/// Hand `control` to `terminal`: no reply when it is taken (fire-and-forget), a refusal when the
/// terminal is not open or its session ended (FR-007).
fn drive(
    id: u64,
    terminals: &mut Terminals,
    session: &str,
    control: Control,
) -> Result<Result<Vec<ServerMessage>, ()>, Box<ServerMessage>> {
    let Some(terminal) = terminals.get(session) else {
        return Err(Box::new(not_open(id)));
    };
    if terminal.is_ended() {
        return Err(Box::new(ended(id)));
    }
    match terminal.send(control) {
        Sent::Taken => Ok(Ok(Vec::new())),
        // Dropping this one input while later ones go through would splice the stream the
        // process reads: the terminal is closed instead, so nothing after it is taken either; the
        // client opens it again from where it was.
        Sent::Full => {
            if let Some(key) = session_key(session) {
                terminals.open.remove(&key);
            }
            Err(Box::new(ServerMessage::refused(
                id,
                "busy",
                "the session is not taking input; its terminal was closed, open it again",
            )))
        }
        Sent::Gone => Err(Box::new(ended(id))),
    }
}

/// `refused {reason: "session_ended"}` (FR-007).
fn ended(id: u64) -> ServerMessage {
    ServerMessage::refused(id, "session_ended", "the session's process has ended")
}

/// `text` as a request, or the typed error naming what is wrong with it (FR-008).
fn parse(text: &str) -> Result<ClientRequest, Box<ServerMessage>> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| {
        Box::new(ServerMessage::error(
            None,
            ErrorCode::Malformed,
            format!("not JSON: {e}"),
        ))
    })?;
    let Some(object) = value.as_object() else {
        return Err(Box::new(ServerMessage::error(
            None,
            ErrorCode::Malformed,
            "not a JSON object",
        )));
    };
    let id = object.get("id").and_then(serde_json::Value::as_u64);
    let Some(kind) = object
        .get("type")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
    else {
        return Err(Box::new(ServerMessage::error(
            id,
            ErrorCode::Malformed,
            "no request type",
        )));
    };
    if !KINDS.contains(&kind.as_str()) {
        return Err(Box::new(ServerMessage::error(
            id,
            ErrorCode::UnknownType,
            format!("no request type '{kind}'"),
        )));
    }
    let mut value = value;
    if let (Some(id), "update_project") = (id, kind.as_str()) {
        crate::workspaces::projects::read_repository_entry(&mut value).map_err(|problem| {
            Box::new(crate::workspaces::projects::tracker_refusal(&problem).to_message(id))
        })?;
    }
    serde_json::from_value(value).map_err(|e| {
        Box::new(ServerMessage::error(
            id,
            ErrorCode::Malformed,
            format!("a malformed '{kind}': {e}"),
        ))
    })
}

/// The answer to a request on the token store that came to `done`: `confirm_required` is a reply,
/// not an error.
fn stored_answer(
    id: u64,
    done: Result<ServerBody, TokenFailure>,
) -> Result<ServerBody, Box<ServerMessage>> {
    match done {
        Err(TokenFailure::ConfirmRequired(projects)) => {
            Ok(ServerBody::ConfirmRequired { projects })
        }
        done => done.map_err(|failure| Box::new(failure.to_message(id))),
    }
}

/// The refusal of a token store request where there is no store.
fn no_token_store(id: u64) -> ServerMessage {
    let why = "this orchestrator keeps no GitHub tokens";
    ServerMessage::refused(id, "unsupported", why)
}

/// Unix seconds now.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error_code(text: &str) -> (Option<u64>, ErrorCode) {
        match *parse(text).expect_err("an error") {
            ServerMessage {
                id,
                body: ServerBody::Error { code, .. },
            } => (id, code),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_frame_that_is_not_a_request_object_is_malformed() {
        assert_eq!(error_code("nope"), (None, ErrorCode::Malformed));
        assert_eq!(error_code("[1]"), (None, ErrorCode::Malformed));
        assert_eq!(error_code(r#"{"id":4}"#), (Some(4), ErrorCode::Malformed));
    }

    #[test]
    fn an_unknown_type_is_named_with_its_id() {
        assert_eq!(
            error_code(r#"{"id":7,"type":"foo"}"#),
            (Some(7), ErrorCode::UnknownType)
        );
    }

    #[test]
    fn a_known_type_with_bad_fields_is_malformed() {
        assert_eq!(
            error_code(r#"{"id":8,"type":"read_session","daemon":1}"#),
            (Some(8), ErrorCode::Malformed)
        );
    }
}
