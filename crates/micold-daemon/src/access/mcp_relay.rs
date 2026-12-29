//! The credential relay for MCP tools (#2175, FR-037 to FR-043, plan D19 to D21).
//!
//! A session of a project with a mapped upstream credential is given the relay's loopback address
//! and a per-(task, upstream) token, never the credential. The relay looks the token up, drops the
//! agent's `Authorization`, adds the credential's own header and forwards the call to the
//! credential's URL only: no redirect is followed, the host never changes (FR-041). The value lives
//! in [`UpstreamHoldings`], in memory, until the task ends (FR-039) and is never logged.
//!
//! The reply is streamed: a blocking `ureq` reader on a `spawn_blocking` thread feeds a bounded
//! channel that the connection task writes to the socket, so a slow client back-pressures the reader
//! and an event stream is not buffered. The idle limit is a receive timeout on that channel.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::access::upstream_credentials::{
    relay_path, UpstreamCredential, UpstreamGrant, UpstreamName, RELAY_SCHEME,
};
use micold_core::coordination::work_order::{TaskId, LEASE_SECS};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, Semaphore};

/// The largest request body the relay forwards (`413` over it).
pub const RELAY_MAX_BODY: usize = 4 * 1024 * 1024;
/// Concurrent upstream streams of one task (`429` for the next).
pub const RELAY_MAX_STREAMS: usize = 8;
/// How long a reply may be silent before the relay ends it.
pub const IDLE: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const CHUNK: usize = 16 * 1024;
const CHANNEL: usize = 8;
/// Request headers that reach the upstream; everything else is dropped.
const FORWARD: &[&str] = &[
    "content-type",
    "accept",
    "mcp-session-id",
    "mcp-protocol-version",
    "last-event-id",
];
/// Reply headers never passed back: hop-by-hop ones.
const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];
/// The header naming the credential an upstream `401` came from.
pub const CREDENTIAL_HEADER: &str = "X-Micold-Credential";

/// One upstream a session reaches: its name and the token it presents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayEntry {
    /// The credential's name.
    pub name: UpstreamName,
    /// The per-(task, upstream) relay token.
    pub token: String,
}

struct Held {
    task: TaskId,
    project: String,
    credential: UpstreamCredential,
    /// `None` after a revoke: a call then fails naming the credential (FR-042).
    value: Option<Arc<SecretToken>>,
    lease: Duration,
    lease_until: Instant,
}

#[derive(Default)]
struct Inner {
    by_token: HashMap<String, Held>,
    streams: HashMap<TaskId, Arc<Semaphore>>,
}

/// The mapped upstreams of one project, sent ahead of any session start (#2679). No relay token
/// exists for them until a session starts.
struct ProjectSet {
    /// The orchestrator's `<daemon>:<identity>`.
    id: String,
    grants: Vec<UpstreamGrant>,
    lease_until: Instant,
}

impl ProjectSet {
    fn identity(&self) -> &str {
        self.id
            .split_once(':')
            .map_or(&self.id, |(_, identity)| identity)
    }
}

/// A holding the daemon opened from a [`ProjectSet`] for a location with no task.
struct Opened {
    task: TaskId,
    project: PathBuf,
}

/// [`ProjectSet`]s by project path, and the holdings opened from them by location directory.
#[derive(Default)]
struct Ahead {
    sets: HashMap<PathBuf, ProjectSet>,
    opened: HashMap<PathBuf, Opened>,
}

const SET_LEASE: Duration = Duration::from_secs(LEASE_SECS);

/// The upstream credentials a daemon holds for its tasks: memory only (FR-039).
#[derive(Default)]
pub struct UpstreamHoldings {
    inner: Mutex<Inner>,
    /// Every `(task, project, upstream name)` ever held, in order: what a test reads to see what
    /// an order handed over. Names only, never a value.
    handed: Mutex<Vec<(TaskId, String, String)>>,
    /// Locked before `inner`, never after it.
    ahead: Mutex<Ahead>,
}

/// What a presented token resolves to.
enum Resolved {
    /// Unknown, for another upstream, or its task ended: answer a bare `403`.
    Forbidden,
    Call(Call),
}

struct Call {
    credential: UpstreamCredential,
    project: String,
    /// The value, or why none can be used (names the credential, never a value).
    value: Result<Arc<SecretToken>, String>,
    streams: Arc<Semaphore>,
}

impl UpstreamHoldings {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold `grants` for `task` of `project` for `lease`, replacing an earlier holding of the task.
    /// Each credential gets a fresh random relay token, except one the task already held: it keeps
    /// its token, so a session already bound to it still works after a second order for the task.
    pub fn hold(
        &self,
        task: &TaskId,
        project: &str,
        grants: &[UpstreamGrant],
        lease: Duration,
    ) -> Vec<RelayEntry> {
        let kept = self.entries_of(task);
        self.end(task);
        self.handed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(grants.iter().map(|g| {
                (
                    task.clone(),
                    project.to_owned(),
                    g.credential.name.as_str().to_owned(),
                )
            }));
        let mut inner = self.lock();
        let mut entries = Vec::new();
        for grant in grants {
            // 244 random bits from two v4 UUIDs: unguessable, never derived from a name or id.
            let token = kept
                .iter()
                .find(|e| e.name == grant.credential.name)
                .map_or_else(
                    || {
                        format!(
                            "{}{}",
                            uuid::Uuid::new_v4().simple(),
                            uuid::Uuid::new_v4().simple()
                        )
                    },
                    |e| e.token.clone(),
                );
            inner.by_token.insert(
                token.clone(),
                Held {
                    task: task.clone(),
                    project: project.to_owned(),
                    credential: grant.credential.clone(),
                    value: Some(Arc::new(grant.value.clone())),
                    lease,
                    lease_until: Instant::now() + lease,
                },
            );
            entries.push(RelayEntry {
                name: grant.credential.name.clone(),
                token,
            });
        }
        if !entries.is_empty() {
            inner
                .streams
                .insert(task.clone(), Arc::new(Semaphore::new(RELAY_MAX_STREAMS)));
        }
        entries
    }

    fn ahead(&self) -> MutexGuard<'_, Ahead> {
        self.ahead.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keep `grants` as the upstreams of the project at `project`, known to the orchestrator as
    /// `id`, replacing the set kept before; the holdings opened from it follow (a kept upstream
    /// keeps its relay token, an unmapped one's is refused). An empty set forgets the project.
    pub fn set_project(&self, project: &Path, id: &str, grants: Vec<UpstreamGrant>) {
        let mut ahead = self.ahead();
        let set = ProjectSet {
            id: id.to_owned(),
            grants,
            lease_until: Instant::now() + SET_LEASE,
        };
        for opened in ahead.opened.values().filter(|o| o.project == project) {
            self.hold(&opened.task, set.identity(), &set.grants, SET_LEASE);
        }
        if set.grants.is_empty() {
            ahead.opened.retain(|_, o| o.project != project);
            ahead.sets.remove(project);
        } else {
            ahead.sets.insert(project.to_path_buf(), set);
        }
    }

    /// The names in the set kept for the project at `project`: for a test to see a
    /// `WorkOrderKind::Upstreams` order land.
    pub fn names_ahead(&self, project: &Path) -> Vec<String> {
        let ahead = self.ahead();
        let grants = ahead.sets.get(project).into_iter().flat_map(|s| &s.grants);
        grants.map(|g| g.credential.name.to_string()).collect()
    }

    /// The entries for the location `dir` (at `cwd`) of the project at `project`, which has no
    /// task: its holding, under the id the location's task would have, is opened from the
    /// project's set on the first ask. `open` false only reads what was opened before (a crash
    /// respawn keeps what the session started with). Empty for a project with no set, or one
    /// whose lease ran out.
    pub fn entries_ahead(
        &self,
        project: &Path,
        cwd: &Path,
        dir: &str,
        open: bool,
    ) -> Vec<RelayEntry> {
        let mut ahead = self.ahead();
        if let Some(opened) = ahead.opened.get(cwd) {
            return self.entries_of(&opened.task);
        }
        let Some(set) = ahead.sets.get(project) else {
            return Vec::new();
        };
        if !open || Instant::now() > set.lease_until {
            return Vec::new();
        }
        let task = TaskId::for_location(&format!("{}#{dir}", set.id));
        let entries = self.hold(&task, set.identity(), &set.grants, SET_LEASE);
        ahead.opened.insert(
            cwd.to_path_buf(),
            Opened {
                task,
                project: project.to_path_buf(),
            },
        );
        entries
    }

    /// End the holdings opened for locations that are no longer `occupied` (FR-012).
    pub fn close_vacant(&self, occupied: &HashSet<PathBuf>) {
        self.ahead().opened.retain(|cwd, opened| {
            let keep = occupied.contains(cwd);
            if !keep {
                self.end(&opened.task);
            }
            keep
        });
    }

    /// Every `(task, project, upstream name)` this daemon was handed, oldest first.
    pub fn handed(&self) -> Vec<(TaskId, String, String)> {
        self.handed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Drop everything `task` holds: its tokens are refused from now on (SC-019).
    pub fn end(&self, task: &TaskId) {
        let mut inner = self.lock();
        inner.by_token.retain(|_, held| held.task != *task);
        inner.streams.remove(task);
    }

    /// The relay entries `task` holds.
    pub fn entries_of(&self, task: &TaskId) -> Vec<RelayEntry> {
        let mut entries: Vec<RelayEntry> = self
            .lock()
            .by_token
            .iter()
            .filter(|(_, held)| held.task == *task)
            .map(|(token, held)| RelayEntry {
                name: held.credential.name.clone(),
                token: token.clone(),
            })
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        entries
    }

    /// Replace the value of upstream `name` for each of `tasks` that holds it (FR-042); a call in
    /// flight keeps the value it started with.
    pub fn update(&self, name: &str, value: &SecretToken, tasks: &[TaskId]) {
        let mut ahead = self.ahead();
        for grant in ahead.sets.values_mut().flat_map(|set| &mut set.grants) {
            if grant.credential.name.as_str() == name {
                grant.value = value.clone();
            }
        }
        let opened = ahead.opened.values().map(|o| &o.task);
        let tasks: Vec<TaskId> = opened.chain(tasks).cloned().collect();
        self.each(name, &tasks, |held| {
            held.value = Some(Arc::new(value.clone()));
            held.lease_until = Instant::now() + held.lease;
        });
    }

    /// Drop the value of upstream `name` for `tasks`: the next call fails naming it.
    pub fn revoke(&self, name: &str, tasks: &[TaskId]) {
        let mut ahead = self.ahead();
        for set in ahead.sets.values_mut() {
            set.grants.retain(|g| g.credential.name.as_str() != name);
        }
        let opened = ahead.opened.values().map(|o| &o.task);
        let tasks: Vec<TaskId> = opened.chain(tasks).cloned().collect();
        self.each(name, &tasks, |held| held.value = None);
    }

    fn each(&self, name: &str, tasks: &[TaskId], mut change: impl FnMut(&mut Held)) {
        let mut inner = self.lock();
        for held in inner.by_token.values_mut() {
            if held.credential.name.as_str() == name && tasks.contains(&held.task) {
                change(held);
            }
        }
    }

    /// The value `task` holds for upstream `name`, `None` once revoked or not held: for a test to
    /// see an `UpstreamUpdate` or `UpstreamRevoke` land.
    pub fn value_of(&self, name: &str, task: &TaskId) -> Option<SecretToken> {
        self.lock()
            .by_token
            .values()
            .find(|h| h.credential.name.as_str() == name && h.task == *task)
            .and_then(|h| h.value.as_deref().cloned())
    }

    /// Renew every lease: the orchestrator is heard from.
    pub fn renew(&self) {
        let now = Instant::now();
        for set in self.ahead().sets.values_mut() {
            set.lease_until = now + SET_LEASE;
        }
        for held in self.lock().by_token.values_mut() {
            held.lease_until = now + held.lease;
        }
    }

    /// What is held, never a value: `(upstream, project, task)`.
    pub fn rows(&self) -> Vec<(String, String, TaskId)> {
        let mut rows: Vec<_> = self
            .lock()
            .by_token
            .values()
            .map(|h| {
                (
                    h.credential.name.to_string(),
                    h.project.clone(),
                    h.task.clone(),
                )
            })
            .collect();
        rows.sort();
        rows
    }

    fn resolve(&self, token: &str, name: &str) -> Resolved {
        let inner = self.lock();
        let Some(held) = inner.by_token.get(token) else {
            return Resolved::Forbidden;
        };
        if held.credential.name.as_str() != name {
            return Resolved::Forbidden;
        }
        let credential = held.credential.clone();
        let value = match &held.value {
            None => Err(format!(
                "the upstream credential {name} was removed; {} cannot use it",
                held.project
            )),
            Some(_) if Instant::now() > held.lease_until => Err(format!(
                "the lease of the upstream credential {name} ran out: the daemon lost its orchestrator"
            )),
            Some(value) => Ok(Arc::clone(value)),
        };
        let Some(streams) = inner.streams.get(&held.task).cloned() else {
            return Resolved::Forbidden;
        };
        Resolved::Call(Call {
            credential,
            project: held.project.clone(),
            value,
            streams,
        })
    }
}

/// The relay's loopback listener state.
pub struct Relay {
    addr: SocketAddr,
    holdings: Arc<UpstreamHoldings>,
    idle: Duration,
}

impl Relay {
    /// Bind an ephemeral loopback port over `holdings`; the OS picks a free one, so a taken port
    /// cannot clash.
    pub async fn bind(holdings: Arc<UpstreamHoldings>) -> io::Result<(Self, TcpListener)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        Ok((
            Self {
                addr,
                holdings,
                idle: IDLE,
            },
            listener,
        ))
    }

    /// The same relay with another idle limit (tests).
    #[must_use]
    pub fn with_idle(mut self, idle: Duration) -> Self {
        self.idle = idle;
        self
    }

    /// The URL the agent calls for `entry`: `http://127.0.0.1:<port>/u/<name>`.
    pub fn url_for(&self, name: &UpstreamName) -> String {
        format!("http://{}{}", self.addr, relay_path(name))
    }
}

/// Accept connections until the listener fails.
pub async fn serve(listener: TcpListener, relay: Arc<Relay>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let relay = Arc::clone(&relay);
        tokio::spawn(async move {
            let _ = handle(stream, &relay).await;
        });
    }
}

/// A request head with every header kept (the daemon's `http::Head` keeps three).
#[derive(Debug, PartialEq, Eq)]
pub struct RelayHead {
    /// The method.
    pub method: String,
    /// The target.
    pub target: String,
    /// Headers in order, names lower-cased.
    pub headers: Vec<(String, String)>,
}

impl RelayHead {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Parse a head ended by a blank line; `None` when the request line is malformed.
pub fn parse_relay_head(head: &[u8]) -> Option<RelayHead> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split("\r\n");
    let mut request = lines.next()?.split(' ');
    let (method, target, version) = (request.next()?, request.next()?, request.next()?);
    if method.is_empty() || !target.starts_with('/') || !version.starts_with("HTTP/") {
        return None;
    }
    let headers = lines
        .filter(|l| !l.is_empty())
        .map(|l| {
            let (n, v) = l.split_once(':')?;
            Some((n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(RelayHead {
        method: method.to_owned(),
        target: target.to_owned(),
        headers,
    })
}

/// The upstream name and the path suffix of a relay target `/u/<name>[/rest]`.
fn split_target(target: &str) -> Option<(&str, &str)> {
    let rest = target.strip_prefix("/u/")?;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    Some((&rest[..end], &rest[end..]))
}

/// Whether a path suffix climbs out of the credential's base path: a `.` or `..` segment, plain or
/// percent-encoded, or an encoded slash that a server may decode into one.
fn escapes_base(suffix: &str) -> bool {
    let path = suffix.split(['?', '#']).next().unwrap_or_default();
    let lowered = path.to_ascii_lowercase();
    lowered.contains("%2f") || lowered.contains("%5c") || lowered.contains('\\') || {
        lowered
            .split('/')
            .any(|seg| matches!(seg, "." | ".." | "%2e" | "%2e%2e" | ".%2e" | "%2e."))
    }
}

enum Incoming {
    Head(RelayHead, Vec<u8>),
    Reply(u16, &'static str),
    Closed,
}

async fn read_relay_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Incoming> {
    use tokio::io::AsyncReadExt as _;
    let mut buf = Vec::with_capacity(1024);
    let end = loop {
        if let Some(end) = crate::platform::http::find_head_end(&buf) {
            break end;
        }
        if buf.len() >= crate::platform::http::MAX_HEAD {
            crate::platform::http::drain(stream, 0).await;
            return Ok(Incoming::Reply(431, "Request Header Fields Too Large"));
        }
        let mut chunk = [0u8; 1024];
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(Incoming::Closed);
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    Ok(match parse_relay_head(&buf[..end]) {
        Some(head) => Incoming::Head(head, buf[end..].to_vec()),
        None => Incoming::Reply(400, "Bad Request"),
    })
}

async fn handle(mut stream: TcpStream, relay: &Relay) -> io::Result<()> {
    let (head, rest) = match read_relay_head(&mut stream).await? {
        Incoming::Head(head, rest) => (head, rest),
        Incoming::Reply(status, reason) => {
            return crate::platform::http::respond(&mut stream, status, reason).await
        }
        Incoming::Closed => return Ok(()),
    };
    let bearer = head
        .header("authorization")
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case(RELAY_SCHEME))
        .map(|(_, token)| token.trim());
    let call = match (bearer, split_target(&head.target)) {
        (Some(token), Some((name, _))) => match relay.holdings.resolve(token, name) {
            Resolved::Call(call) => call,
            Resolved::Forbidden => {
                return crate::platform::http::respond(&mut stream, 403, "Forbidden").await
            }
        },
        _ => return crate::platform::http::respond(&mut stream, 403, "Forbidden").await,
    };
    let name = call.credential.name.to_string();
    let suffix = split_target(&head.target).map_or("", |(_, suffix)| suffix);
    if head.header("transfer-encoding").is_some() {
        return crate::platform::http::respond(&mut stream, 411, "Length Required").await;
    }
    let length = head
        .header("content-length")
        .and_then(|v| v.parse::<usize>().ok());
    let has_body = !matches!(head.method.as_str(), "GET" | "HEAD" | "DELETE" | "OPTIONS");
    if has_body && length.is_none() {
        return crate::platform::http::respond(&mut stream, 411, "Length Required").await;
    }
    let body = match crate::platform::http::read_body(
        &mut stream,
        rest,
        length.unwrap_or(0),
        RELAY_MAX_BODY,
    )
    .await?
    {
        crate::platform::http::Body::Complete(body) => body,
        crate::platform::http::Body::TooLarge => {
            return crate::platform::http::respond(&mut stream, 413, "Payload Too Large").await;
        }
    };
    let value = match call.value {
        Ok(value) => value,
        Err(message) => return text(&mut stream, 502, "Bad Gateway", &name, &message).await,
    };
    let Ok(permit) = Arc::clone(&call.streams).try_acquire_owned() else {
        let message = format!("too many open streams for the upstream credential {name}");
        return text(&mut stream, 429, "Too Many Requests", &name, &message).await;
    };
    if escapes_base(suffix) {
        return crate::platform::http::respond(&mut stream, 400, "Bad Request").await;
    }
    let url = call.credential.url.join(suffix);
    let request = Outgoing {
        method: head.method.clone(),
        url,
        headers: head
            .headers
            .iter()
            .filter(|(n, _)| FORWARD.contains(&n.as_str()))
            .cloned()
            .collect(),
        auth: call.credential.auth.header_for(&value),
        body,
    };
    let (tx, mut rx) = mpsc::channel::<Msg>(CHANNEL);
    // The permit lives as long as this connection, not the blocking reader: a stalled upstream
    // frees its stream slot when the agent is answered or gone.
    let _held = permit;
    let worker = tokio::task::spawn_blocking(move || forward(request, &tx));
    let first = tokio::time::timeout(relay.idle, rx.recv()).await;
    let (status, headers) = match first {
        Ok(Some(Msg::Head { status, headers })) => (status, headers),
        Ok(Some(Msg::Fail(why))) => {
            tracing::warn!(upstream = %name, project = %call.project, "upstream call failed: {why}");
            let message = format!("the upstream credential {name}: {why}");
            return text(&mut stream, 502, "Bad Gateway", &name, &message).await;
        }
        Ok(Some(Msg::Chunk(_)) | None) => return Ok(()),
        Err(_) => {
            let message = format!("the upstream of the credential {name} did not answer in time");
            return text(&mut stream, 504, "Gateway Timeout", &name, &message).await;
        }
    };
    if (300..400).contains(&status) {
        let message = format!(
            "the upstream of the credential {name} redirected; the relay follows no redirect"
        );
        return text(&mut stream, 502, "Bad Gateway", &name, &message).await;
    }
    let mut out = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (n, v) in &headers {
        out.push_str(&format!("{n}: {v}\r\n"));
    }
    if status == 401 {
        tracing::warn!(upstream = %name, project = %call.project, "upstream answered 401");
        out.push_str(&format!("{CREDENTIAL_HEADER}: {name}\r\n"));
    }
    out.push_str("Connection: close\r\n\r\n");
    stream.write_all(out.as_bytes()).await?;
    // Ends when the upstream finished, failed mid-body, or was silent past the idle limit.
    while let Ok(Some(Msg::Chunk(bytes))) = tokio::time::timeout(relay.idle, rx.recv()).await {
        if stream.write_all(&bytes).await.is_err() {
            break;
        }
    }
    let _ = stream.flush().await;
    // The receiver drops here, so the reader's next send fails and it lets the upstream go.
    drop(rx);
    drop(worker);
    Ok(())
}

async fn text<S: AsyncWrite + Unpin>(
    stream: &mut S,
    status: u16,
    reason: &str,
    credential: &str,
    message: &str,
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n{CREDENTIAL_HEADER}: {credential}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        message.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(message.as_bytes()).await?;
    stream.flush().await
}

fn reason(status: u16) -> &'static str {
    ureq::http::StatusCode::from_u16(status)
        .ok()
        .and_then(|s| s.canonical_reason())
        .unwrap_or("Unknown")
}

struct Outgoing {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    auth: (String, String),
    body: Vec<u8>,
}

enum Msg {
    Head {
        status: u16,
        headers: Vec<(String, String)>,
    },
    Chunk(Vec<u8>),
    Fail(String),
}

/// Call the upstream and stream its reply into `tx`; ends when the receiver is gone.
fn forward(mut request: Outgoing, tx: &mpsc::Sender<Msg>) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        // An upstream that takes the call and never answers frees its reader after the idle limit.
        .timeout_recv_response(Some(IDLE))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut builder = ureq::http::Request::builder()
        .method(request.method.as_str())
        .uri(&request.url);
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }
    builder = builder
        .header(&request.auth.0, &request.auth.1)
        .header("User-Agent", "micold-ai-ide");
    let body = std::mem::take(&mut request.body);
    let sent = if body.is_empty() {
        builder.body(()).map(|r| agent.run(r))
    } else {
        builder.body(body).map(|r| agent.run(r))
    };
    let response = match sent {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => return fail(tx, &error.to_string(), &request),
        Err(error) => return fail(tx, &error.to_string(), &request),
    };
    let headers = response
        .headers()
        .iter()
        .filter(|(n, _)| !HOP_BY_HOP.contains(&n.as_str()))
        .filter_map(|(n, v)| Some((n.as_str().to_owned(), v.to_str().ok()?.to_owned())))
        .collect();
    let status = response.status().as_u16();
    if tx.blocking_send(Msg::Head { status, headers }).is_err() {
        return;
    }
    let mut reader = response.into_body().into_reader();
    let mut buf = vec![0u8; CHUNK];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if tx.blocking_send(Msg::Chunk(buf[..n].to_vec())).is_err() {
                    return;
                }
            }
        }
    }
}

/// A failure's text, with the request's secrets removed (the transport error may echo a header).
fn fail(tx: &mpsc::Sender<Msg>, error: &str, request: &Outgoing) {
    let mut text = error.to_owned();
    // The whole header text (`Bearer <value>`) and the bare value after its scheme.
    let (_, header) = &request.auth;
    let bare = header.rsplit(' ').next().unwrap_or(header);
    for secret in [header.as_str(), bare] {
        if !secret.is_empty() {
            text = text.replace(secret, "<redacted>");
        }
    }
    let _ = tx.blocking_send(Msg::Fail(text));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suffix_that_leaves_the_base_path_is_refused() {
        for bad in [
            "/../admin",
            "/a/../../b",
            "/%2e%2e/x",
            "/a/%2E./b",
            "/a%2fb",
            "/a\\b",
            "/./x",
        ] {
            assert!(escapes_base(bad), "{bad}");
        }
        for good in ["", "/tools/list", "/a.b/c..d", "/x?next=../y", "/x?a=%2f"] {
            assert!(!escapes_base(good), "{good}");
        }
    }

    #[test]
    fn a_head_keeps_every_header_lower_cased() {
        let head = parse_relay_head(
            b"POST /u/m/tools HTTP/1.1\r\nHost: x\r\nMcp-Session-Id: s1\r\nAuthorization: Bearer t\r\n\r\n",
        )
        .unwrap();
        assert_eq!(head.method, "POST");
        assert_eq!(head.header("mcp-session-id"), Some("s1"));
        assert_eq!(head.header("authorization"), Some("Bearer t"));
        assert!(parse_relay_head(b"nonsense\r\n\r\n").is_none());
        assert!(parse_relay_head(b"GET /x HTTP/1.1\r\nbroken\r\n\r\n").is_none());
    }

    #[test]
    fn a_target_splits_into_a_name_and_a_suffix() {
        assert_eq!(split_target("/u/m/a/b?q=1"), Some(("m", "/a/b?q=1")));
        assert_eq!(split_target("/u/m"), Some(("m", "")));
        assert_eq!(split_target("/u/m?q=1"), Some(("m", "?q=1")));
        assert_eq!(split_target("/other"), None);
    }
}
