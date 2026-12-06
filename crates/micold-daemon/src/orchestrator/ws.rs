//! `/api/ws` (#1732, `specs/1732-client-ws-api/contracts/ws-protocol.md`): the browser-facing
//! client API. `tokio-tungstenite` with an upgrade callback (research R1): any other path is a
//! 404 and a foreign `Origin` a 403, logged, before any frame (FR-004). Then JSON text frames:
//! each request answered with its `id` (FR-001), a typed error for anything unknown or malformed
//! with the connection kept (FR-008), never a binary frame (FR-006), an application-level `pong`
//! (FR-005), and the change feed with exact resume (FR-003). A client silent for
//! [`IDLE`] is released; five malformed frames in a row close with 1008, an internal failure with
//! 1011. Every request is classified (FR-011) before it is served. Requests go through the
//! [`LinkDirectory`] only (FR-007).

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use micold_core::client_api::classify::{classify, Access, KINDS};
use micold_core::client_api::log::Since;
use micold_core::client_api::messages::{
    clone_refusal, Change, ClientRequest, ErrorCode, RequestBody, ServerBody, ServerMessage,
};
use micold_core::client_api::origin::OriginAllowList;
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

use super::authz;
use super::directory::{
    ApiError, CreateOptions, FileDiffRequest, GithubTokensChange, LinkDirectory, PrFileRequest,
    ReviewedFile,
};
use super::enroll_api;
use super::feed::{Feed, Subscribed, Subscription, BACKLOG, POLL};
use super::setup::SetupHandle;
use super::terminal::{Control, Sent, TerminalHandle};
use super::tokens::{TokenFailure, TokenService};
use super::transcript::TranscriptHandle;
use super::view::ViewHandle;
use micold_core::client_api::attach::prompt_images;
use micold_core::client_api::messages::{GithubTokenRow, RegistryProject, UpstreamCredentialRow};
use micold_core::orchestrator::Role;
use micold_core::session::SessionId;

/// The only path served.
pub const PATH: &str = "/api/ws";
/// A client with no message for this long is released (two 20 s heartbeat intervals, FR-005).
pub const IDLE: Duration = Duration::from_secs(40);
/// Malformed frames in a row that close the connection with 1008.
pub const MALFORMED_LIMIT: u32 = 5;
/// How long a connection may take to finish its upgrade before it is dropped.
pub const HANDSHAKE: Duration = Duration::from_secs(10);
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
    /// The role every connection acts as (#2126, FR-004). The API has no sign-in yet and listens
    /// on loopback only, so whoever connects is the orchestrator's owner; tests serve as another
    /// role to check the settings-write rule.
    pub role: Role,
    /// Where the orchestrator reads GitHub for the web client (#2126, FR-018):
    /// `MICOLD_GITHUB_API_URL`, else `https://api.github.com`; tests serve a loopback fake.
    pub github_api: String,
}

impl Default for ApiOptions {
    fn default() -> Self {
        Self {
            idle: IDLE,
            poll: POLL,
            handshake: HANDSHAKE,
            max_sockets: MAX_SOCKETS,
            backlog: BACKLOG,
            role: Role::Owner,
            github_api: super::github_api::base_url(),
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
    let feed = Feed::new(Arc::clone(&directory), options.poll, options.backlog);
    let slots = Arc::new(tokio::sync::Semaphore::new(options.max_sockets));
    let mut sockets = tokio::task::JoinSet::new();
    loop {
        while sockets.try_join_next().is_some() {}
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(e) => {
                tracing::warn!(error = %e, "client API accept failed");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(slot) = Arc::clone(&slots).try_acquire_owned() else {
            tracing::warn!(peer = %peer, "client API at its socket limit; connection dropped");
            continue;
        };
        let connection = Connection {
            directory: Arc::clone(&directory),
            feed: Arc::clone(&feed),
            idle: options.idle,
            role: options.role,
        };
        let allow = Arc::clone(&allow);
        let handshake = options.handshake;
        sockets.spawn(async move {
            let _slot = slot;
            match tokio::time::timeout(handshake, upgrade(stream, peer, &allow)).await {
                Ok(Some(socket)) => connection.run(socket).await,
                Ok(None) => {}
                Err(_) => tracing::debug!(peer = %peer, "client API upgrade timed out"),
            }
        });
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
) -> Option<WebSocketStream<TcpStream>> {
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
        Ok(response)
    };
    match tokio_tungstenite::accept_hdr_async(stream, check).await {
        Ok(socket) => Some(socket),
        Err(e) => {
            tracing::debug!(peer = %peer, error = %e, "client API upgrade not completed");
            None
        }
    }
}

/// What one socket needs.
struct Connection {
    directory: Arc<dyn LinkDirectory>,
    feed: Arc<Feed>,
    idle: Duration,
    role: Role,
}

/// Why a connection ends.
enum End {
    /// The client went or was released: no close frame of ours.
    Gone,
    /// Close with this code and reason.
    Close(CloseCode, &'static str),
}

/// How many unsolicited terminal messages wait for a socket before each relay holds its own.
const TERMINAL_QUEUE: usize = 64;

/// One socket's open terminals (#2061): the requests that name no daemon are served only for
/// these, each opened by an `open_terminal` that passed [`authz::may_drive`].
struct Terminals {
    /// Keyed by the parsed session id, so two spellings of one id name one terminal.
    open: HashMap<SessionId, TerminalHandle>,
    /// The structured transcripts this socket follows (#2061 M3a), each opened by an
    /// `open_transcript` that passed [`authz::may_drive`].
    transcripts: HashMap<String, TranscriptHandle>,
    /// The setup runs this socket follows (#2061 M6a2), by location id.
    setups: HashMap<String, SetupHandle>,
    /// The `create_worktree` requests in flight (#2061 M4a), aborted when the socket ends.
    creates: tokio::task::JoinSet<()>,
    /// What this socket's window reports in view (#2061 M5g1); ends with the socket.
    view: Option<ViewHandle>,
    sink: mpsc::Sender<ServerMessage>,
}

/// How many `create_worktree` requests one socket may have in flight.
const CREATES_IN_FLIGHT: usize = 2;

/// One socket's subscription: the feed's batches and the last seq it was sent.
struct Feeding {
    subscription: Subscription,
    cursor: u64,
}

impl Connection {
    async fn run(self, mut socket: WebSocketStream<TcpStream>) {
        let end = self.serve(&mut socket).await;
        if let End::Close(code, reason) = end {
            let frame = CloseFrame {
                code,
                reason: reason.into(),
            };
            let _ = socket.close(Some(frame)).await;
        }
    }

    async fn serve(&self, socket: &mut WebSocketStream<TcpStream>) -> End {
        let mut deadline = Instant::now() + self.idle;
        let mut malformed = 0u32;
        let mut feeding: Option<Feeding> = None;
        let (sink, mut unsolicited) = mpsc::channel(TERMINAL_QUEUE);
        let mut terminals = Terminals {
            open: HashMap::new(),
            transcripts: HashMap::new(),
            setups: HashMap::new(),
            creates: tokio::task::JoinSet::new(),
            view: None,
            sink,
        };
        loop {
            let batch = async {
                match feeding.as_mut() {
                    Some(f) => f.subscription.batches.recv().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                frame = socket.next() => {
                    let Some(Ok(frame)) = frame else { return End::Gone };
                    deadline = Instant::now() + self.idle;
                    let reply = match frame {
                        Message::Text(text) => {
                            self.request(text.as_str(), &mut feeding, &mut terminals).await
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
                        if send(socket, &reply).await.is_err() {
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
                                if send(socket, &message).await.is_err() {
                                    return End::Gone;
                                }
                                continue;
                            }
                        },
                        Err(RecvError::Closed) => return End::Close(CloseCode::Error, "internal failure"),
                    };
                    if let Some(message) = self.changes(f, changes) {
                        if send(socket, &message).await.is_err() {
                            return End::Gone;
                        }
                    }
                }
                Some(message) = unsolicited.recv() => {
                    if send(socket, &message).await.is_err() {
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
    ) -> Result<Result<Vec<ServerMessage>, ()>, Box<ServerMessage>> {
        let request = parse(text)?;
        let id = request.id;
        match classify(&request) {
            Access::Read => {}
            Access::Write => {
                if let Some(refusal) = self.refuse_drive(id, &request.body).await? {
                    return Err(Box::new(refusal));
                }
            }
            Access::SettingsWrite => {
                if !authz::may_write_settings(self.role) {
                    return Err(Box::new(ServerMessage::error(
                        Some(id),
                        ErrorCode::Forbidden,
                        "only the orchestrator's owner may change its settings",
                    )));
                }
            }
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
            } => {
                let session = self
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
                        },
                    )
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::SessionCreated { session }
            }
            RequestBody::EndSession { daemon, session } => {
                if let Some(key) = session_key(&session) {
                    terminals.open.remove(&key);
                }
                terminals.transcripts.remove(&session);
                self.directory
                    .end_session(&daemon, &session)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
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
                    terminals.open.insert(key, handle);
                }
                opened
            }
            RequestBody::CloseTerminal { session } => {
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
                return drive(id, terminals, &session, Control::Input(bytes));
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
                ServerBody::Ok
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
            RequestBody::AddProject { daemon, path, url } => match (path, url) {
                (Some(path), None) => {
                    self.directory
                        .add_project(&daemon, &path)
                        .await
                        .map_err(|e| Box::new(e.to_message(id)))?;
                    ServerBody::Ok
                }
                (None, Some(url)) => {
                    let repo = micold_core::github_url::parse_github_url(&url).map_err(|_| {
                        Box::new(ServerMessage::refused(
                            id,
                            clone_refusal::INVALID_URL,
                            "not a GitHub repository URL",
                        ))
                    })?;
                    let project = self
                        .directory
                        .add_project_url(&daemon, &repo)
                        .await
                        .map_err(|e| Box::new(e.to_message(id)))?;
                    ServerBody::ProjectAdded { project }
                }
                _ => {
                    return Err(Box::new(ServerMessage::refused(
                        id,
                        clone_refusal::BAD_REQUEST,
                        "give exactly one of `path` and `url`",
                    )))
                }
            },
            RequestBody::ForgetProject { daemon, project } => {
                self.directory
                    .forget_project(&daemon, &project)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::ListBranches { daemon, project } => {
                let rows = self
                    .directory
                    .list_branches(&daemon, &project)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Branches { rows }
            }
            RequestBody::ListIssues {
                daemon,
                project,
                search,
            } => {
                let (issues, total_open, complete) = self
                    .directory
                    .list_issues(&daemon, &project, search.as_deref())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Issues {
                    issues,
                    total_open,
                    complete,
                }
            }
            RequestBody::GetJiraToken { daemon, project } => ServerBody::JiraToken {
                saved: self
                    .directory
                    .jira_token(&daemon, &project, None)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::SetJiraToken {
                daemon,
                project,
                token,
            } => ServerBody::JiraToken {
                saved: self
                    .directory
                    .jira_token(&daemon, &project, Some(token.as_ref()))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::GetGithubTokens { daemon } => {
                github_tokens(
                    self.directory.as_ref(),
                    id,
                    &daemon,
                    GithubTokensChange::Read,
                )
                .await?
            }
            RequestBody::SetGithubTokens { daemon, enabled } => {
                github_tokens(
                    self.directory.as_ref(),
                    id,
                    &daemon,
                    GithubTokensChange::Enable(enabled),
                )
                .await?
            }
            RequestBody::SetGithubToken { daemon, token } => {
                github_tokens(
                    self.directory.as_ref(),
                    id,
                    &daemon,
                    GithubTokensChange::Token(token.as_ref()),
                )
                .await?
            }
            RequestBody::GetHeldTokens { daemon } => ServerBody::HeldTokens {
                tokens: self
                    .directory
                    .held_tokens(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::ListGithubTokens => self.tokens(id, |s| s.list()).await?,
            RequestBody::AddGithubToken { name, value, owner } => {
                let actor = self.actor();
                self.tokens(id, move |s| s.add(&actor, &name, &value, owner.as_deref()))
                    .await?
            }
            RequestBody::ReplaceGithubToken {
                token,
                value,
                owner,
            } => {
                let actor = self.actor();
                let (changed, new_value) = (
                    token.clone(),
                    micold_core::scoped_credential::SecretToken::new(value.expose().trim()),
                );
                let body = self
                    .tokens(id, move |s| {
                        s.replace(&actor, &token, &value, owner.as_deref())
                    })
                    .await?;
                // Work in hand holds the old value: it gets the new one before its next git
                // command (#2126 M5b, FR-010).
                self.directory
                    .token_changed(&changed, Some(new_value))
                    .await;
                body
            }
            RequestBody::RemoveGithubToken { token, confirm } => {
                let actor = self.actor();
                let changed = token.clone();
                let body = self
                    .tokens(id, move |s| s.remove(&actor, &token, confirm))
                    .await?;
                // Work in hand loses it: its git then fails naming the token (FR-010).
                self.directory.token_changed(&changed, None).await;
                body
            }
            RequestBody::MapProjectToken { project, token } => {
                let actor = self.actor();
                self.tokens(id, move |s| s.map(&actor, &project, token.as_deref()))
                    .await?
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
                        micold_core::scoped_credential::SecretToken::new(v.expose().trim())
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
                self.upstreams(id, move |s| s.upstreams.map(&actor, &project, &names))
                    .await?
            }
            RequestBody::ListProjectRegistry => self.registry(id, |s| s.registry()).await?,
            RequestBody::UpdateProject { project, patch } => {
                let actor = self.actor();
                self.registry(id, move |s| s.update_project(&actor, &project, &patch))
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
            RequestBody::GetLabelMapping { daemon } => ServerBody::LabelMapping {
                entries: self
                    .directory
                    .label_mapping(&daemon, None)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::SetLabelMapping { daemon, entries } => ServerBody::LabelMapping {
                entries: self
                    .directory
                    .label_mapping(&daemon, Some(&entries))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::GetSettings { daemon } => ServerBody::Settings {
                settings: self
                    .directory
                    .get_settings(&daemon)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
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
            RequestBody::ListTickets {
                daemon,
                project,
                search,
            } => {
                let (tickets, total_open, complete) = self
                    .directory
                    .list_tickets(&daemon, &project, search.as_deref())
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Tickets {
                    tickets,
                    total_open,
                    complete,
                }
            }
            RequestBody::ReviewStatus { daemon, project } => {
                let (rows, pull_requests, issues) = self
                    .directory
                    .review_status(&daemon, &project)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::ReviewStatus {
                    rows,
                    pull_requests,
                    issues,
                }
            }
            RequestBody::ListChanges {
                daemon,
                project,
                location,
            } => {
                let l = self
                    .directory
                    .list_changes(&daemon, &project, &location)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::ChangeList {
                    branch: l.branch,
                    base: l.base,
                    ahead: l.ahead,
                    behind: l.behind,
                    files: l.files,
                    total: l.total,
                    omitted: l.omitted,
                }
            }
            RequestBody::ListPrChanges {
                daemon,
                project,
                pr,
            } => {
                let (files, total, omitted) = self
                    .directory
                    .list_pr_changes(&daemon, &project, pr)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::PrChangeList {
                    files,
                    total,
                    omitted,
                }
            }
            RequestBody::FileDiff {
                daemon,
                project,
                location,
                path,
                from,
                force_large,
            } => {
                let file = FileDiffRequest {
                    path,
                    from,
                    force_large,
                };
                let diff = self
                    .directory
                    .file_diff(&daemon, &project, &location, &file)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::FileDiff { diff }
            }
            RequestBody::PrFileDiff {
                daemon,
                project,
                location,
                pr,
                path,
                force_large,
            } => {
                let file = PrFileRequest {
                    pr,
                    path,
                    force_large,
                };
                let (diff, pr) = self
                    .directory
                    .pr_file_diff(&daemon, &project, &location, &file)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::PrFileDiff { diff, pr }
            }
            RequestBody::GetReview {
                daemon,
                project,
                location,
            } => {
                let (comments, sending, marks) = self
                    .directory
                    .get_review(&daemon, &project, &location)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Review {
                    comments,
                    sending,
                    marks,
                }
            }
            RequestBody::EditReview {
                daemon,
                project,
                location,
                edit,
            } => {
                let (comments, sending, marks) = self
                    .directory
                    .edit_review(&daemon, &project, &location, &edit)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Review {
                    comments,
                    sending,
                    marks,
                }
            }
            RequestBody::SetReviewed {
                daemon,
                project,
                location,
                path,
                reviewed,
                pr,
            } => {
                let file = ReviewedFile {
                    path: &path,
                    reviewed,
                    pr,
                };
                let (comments, sending, marks) = self
                    .directory
                    .set_reviewed(&daemon, &project, &location, file)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Review {
                    comments,
                    sending,
                    marks,
                }
            }
            RequestBody::SendReview {
                daemon,
                project,
                location,
                pr,
            } => {
                let (comments, sending, marks) = self
                    .directory
                    .send_review(&daemon, &project, &location, pr)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Review {
                    comments,
                    sending,
                    marks,
                }
            }
            RequestBody::GetProjectSetup { daemon, project } => ServerBody::ProjectSetup {
                command: self
                    .directory
                    .project_setup(&daemon, &project, None)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::SetProjectSetup {
                daemon,
                project,
                command,
            } => ServerBody::ProjectSetup {
                command: self
                    .directory
                    .project_setup(&daemon, &project, Some(command.as_deref()))
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?,
            },
            RequestBody::RunSetup {
                daemon,
                project,
                location,
            } => {
                self.directory
                    .drive_setup(&daemon, &project, &location, false)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::StopSetup {
                daemon,
                project,
                location,
            } => {
                self.directory
                    .drive_setup(&daemon, &project, &location, true)
                    .await
                    .map_err(|e| Box::new(e.to_message(id)))?;
                ServerBody::Ok
            }
            RequestBody::OpenSetup {
                daemon,
                project,
                location,
            } => {
                let (opened, handle) = self
                    .directory
                    .open_setup(&daemon, &project, &location, terminals.sink.clone())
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
            RequestBody::CreateWorktree {
                daemon,
                project,
                branch,
                from,
            } => {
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
                let directory = Arc::clone(&self.directory);
                let sink = terminals.sink.clone();
                terminals.creates.spawn(async move {
                    let reply = match directory
                        .create_worktree(&daemon, &project, &branch, &from)
                        .await
                    {
                        Ok(location) => {
                            ServerMessage::reply(id, ServerBody::WorktreeCreated { location })
                        }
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

    /// The refusal of a write request whose daemon this viewer may not drive (#2061, D1,
    /// [`authz::may_drive`]); `None` when it may. A request that names no daemon
    /// (`terminal_input`, `terminal_resize`, `close_terminal`, `close_transcript`) addresses a stream this socket
    /// opened, and is served only for a session in its [`Terminals`], each checked here when
    /// opened.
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
    ) -> Result<Arc<micold_core::orchestrator::enroll::EnrollmentService>, Box<ServerMessage>> {
        if !authz::may_manage_enrollment(self.role) {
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

    /// Who the audit trail names for this connection's changes: its role, until sign-in names a
    /// user (#2126, FR-016).
    fn actor(&self) -> String {
        format!("client:{}", self.role.as_str())
    }

    /// Run `call` on the GitHub token store on a blocking thread (#2126): the token list, or the
    /// typed error; `confirm_required` is a reply, not an error.
    async fn tokens(
        &self,
        id: u64,
        call: impl FnOnce(&TokenService) -> Result<Vec<GithubTokenRow>, TokenFailure> + Send + 'static,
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
        call: impl FnOnce(&TokenService) -> Result<Vec<UpstreamCredentialRow>, TokenFailure>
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
        call: impl FnOnce(&TokenService) -> Result<Vec<RegistryProject>, TokenFailure> + Send + 'static,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        self.token_store(id, move |s| {
            call(s).map(|projects| ServerBody::ProjectRegistry { projects })
        })
        .await
    }

    /// `call` on the token store off the runtime's thread; a refusal is its typed error.
    async fn token_store(
        &self,
        id: u64,
        call: impl FnOnce(&TokenService) -> Result<ServerBody, TokenFailure> + Send + 'static,
    ) -> Result<ServerBody, Box<ServerMessage>> {
        let Some(store) = self.directory.github_token_store() else {
            return Err(Box::new(ServerMessage::refused(
                id,
                "unsupported",
                "this orchestrator keeps no GitHub tokens",
            )));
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
        match done {
            Ok(body) => Ok(body),
            Err(TokenFailure::ConfirmRequired(projects)) => {
                Ok(ServerBody::ConfirmRequired { projects })
            }
            Err(failure) => Err(Box::new(failure.to_message(id))),
        }
    }

    /// The directory's list, on its own task so a panic there is an internal failure.
    async fn list(&self) -> Result<micold_core::client_api::messages::Snapshot, ()> {
        let directory = Arc::clone(&self.directory);
        tokio::spawn(async move { directory.list().await })
            .await
            .map_err(|_| ())
    }

    async fn subscribe(
        &self,
        id: u64,
        since: Option<micold_core::client_api::messages::Position>,
        feeding: &mut Option<Feeding>,
    ) -> Vec<ServerMessage> {
        let epoch = self.feed.epoch();
        match self.feed.subscribe(since).await {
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
                        snapshot: Some(snapshot),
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

/// The terminal key of a session named on the wire; `None` for a string that is no session id.
fn session_key(session: &str) -> Option<SessionId> {
    session.parse().ok().map(SessionId)
}

impl Terminals {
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
    serde_json::from_value(value).map_err(|e| {
        Box::new(ServerMessage::error(
            id,
            ErrorCode::Malformed,
            format!("a malformed '{kind}': {e}"),
        ))
    })
}

async fn send(
    socket: &mut WebSocketStream<TcpStream>,
    message: &ServerMessage,
) -> Result<(), tokio_tungstenite::tungstenite::Error> {
    let text = serde_json::to_string(message).expect("a server message serializes");
    socket.send(Message::text(text)).await
}

/// The answer to a GitHub tokens request: the opt-in and whether a token is stored, never the
/// token (#2061 M5d2).
async fn github_tokens(
    directory: &dyn LinkDirectory,
    id: u64,
    daemon: &str,
    change: GithubTokensChange<'_>,
) -> Result<ServerBody, Box<ServerMessage>> {
    directory
        .github_tokens(daemon, change)
        .await
        .map(|state| ServerBody::GithubTokens {
            enabled: state.enabled,
            saved: state.saved,
        })
        .map_err(|e| Box::new(e.to_message(id)))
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
