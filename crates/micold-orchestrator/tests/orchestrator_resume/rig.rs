//! The resume rig (#1730 T007): a real orchestrator, a real daemon whose link dials it through a
//! cut-proxy, and a client of the orchestrator. Cutting the proxy stalls every byte of the link
//! in both directions without closing anything, as a network drop does; the daemon sees silence,
//! dials again, and its new connections stall too until the proxy is restored.

use std::future::Future;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use interprocess::local_socket::tokio::{prelude::*, Stream};
use interprocess::local_socket::{GenericFilePath, ListenerOptions, ToFsName};
use micold_core::fleet::connect::{hello_message, Credentials};
use micold_core::fleet::dial::LinkStatus;
use micold_core::fleet::resume::BacklogBound;
use micold_core::platform::protocol::codec::raw_frame_codec;
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg, SessionProcess};
use micold_core::platform::protocol::routing::{
    control_body, control_payload, decode_routed_payload, encode_opaque_payload, message_req,
    ConnectionId, RoutedBody, RoutedHeader, Sequence,
};
use micold_core::sessions::session::SessionId;
use micold_daemon::fleet::orchestrator_link::{announcement, spawn_bounded, LinkHandle};
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::PtySession;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;
use tokio_util::codec::{Framed, LengthDelimitedCodec};

use crate::linked_daemon::config;
use crate::support::{within, Orchestrator};
use crate::tls_support::{daemon_config, tls_orchestrator, Pki, Revoked};

/// How long a cut may take to be noticed and healed: the daemon's liveness deadline, a redial and
/// the relink, on a loaded machine.
const HEAL: Duration = Duration::from_secs(60);

/// Await `fut` for at most [`HEAL`] of real time.
pub async fn healed<F: std::future::Future>(what: &str, fut: F) -> F::Output {
    tokio::time::timeout(HEAL, fut)
        .await
        .unwrap_or_else(|_| panic!("{what}: not within {HEAL:?}"))
}

fn name(path: &Path) -> interprocess::local_socket::Name<'_> {
    path.as_os_str()
        .to_fs_name::<GenericFilePath>()
        .expect("a socket name")
}

/// What the link under test rides on.
#[derive(Clone, Copy, Debug)]
pub enum Carrier {
    /// #1725's local socket.
    Unix,
    /// #1730's mTLS WebSocket.
    Tls,
}

/// A proxy that can stall the link without closing it, in front of a local socket or a TCP port.
pub struct CutProxy {
    _dir: Option<tempfile::TempDir>,
    /// The proxy's local socket (a Unix proxy).
    pub socket: PathBuf,
    /// The proxy's port (a TCP proxy).
    pub port: u16,
    cut: watch::Sender<bool>,
    attempts: Arc<AtomicUsize>,
}

impl CutProxy {
    /// Listen in a directory of its own and forward each connection to the local socket `target`.
    pub fn start(target: PathBuf) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("proxy.sock");
        let listener = ListenerOptions::new()
            .name(name(&socket))
            .create_tokio()
            .expect("the proxy listens");
        let proxy = Self::new(Some(dir), socket, 0);
        let (cut, attempts) = (proxy.cut.subscribe(), Arc::clone(&proxy.attempts));
        tokio::spawn(async move {
            while let Ok(conn) = listener.accept().await {
                attempts.fetch_add(1, Ordering::SeqCst);
                let target = target.clone();
                let upstream = async move { Stream::connect(name(&target)).await.ok() };
                tokio::spawn(pipe(conn, upstream, cut.clone()));
            }
        });
        proxy
    }

    /// Listen on a free loopback port and forward each connection to `target`.
    pub async fn start_tcp(target: SocketAddr) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let proxy = Self::new(None, PathBuf::new(), port);
        let (cut, attempts) = (proxy.cut.subscribe(), Arc::clone(&proxy.attempts));
        tokio::spawn(async move {
            while let Ok((conn, _)) = listener.accept().await {
                attempts.fetch_add(1, Ordering::SeqCst);
                let upstream = async move { tokio::net::TcpStream::connect(target).await.ok() };
                tokio::spawn(pipe(conn, upstream, cut.clone()));
            }
        });
        proxy
    }

    fn new(dir: Option<tempfile::TempDir>, socket: PathBuf, port: u16) -> Self {
        Self {
            _dir: dir,
            socket,
            port,
            cut: watch::channel(false).0,
            attempts: Arc::default(),
        }
    }

    /// Stall every connection, open and new, without closing any.
    pub fn cut(&self) {
        self.cut.send_replace(true);
    }

    /// New connections go through again; the stalled ones stay stalled, as dead routes do.
    pub fn restore(&self) {
        self.cut.send_replace(false);
    }

    /// The connections the proxy has accepted so far: the daemon's dial attempts that arrived.
    pub fn attempts(&self) -> usize {
        self.attempts.load(Ordering::SeqCst)
    }
}

async fn pipe<C, U>(conn: C, upstream: impl Future<Output = Option<U>>, cut: watch::Receiver<bool>)
where
    C: AsyncRead + AsyncWrite + Unpin,
    U: AsyncRead + AsyncWrite + Unpin,
{
    let is_cut = *cut.borrow();
    if is_cut {
        let _held = conn;
        return std::future::pending().await;
    }
    let Some(upstream) = upstream.await else {
        return;
    };
    let (down_r, down_w) = tokio::io::split(conn);
    let (up_r, up_w) = tokio::io::split(upstream);
    tokio::join!(
        copy(down_r, up_w, cut.clone()),
        copy(up_r, down_w, cut.clone())
    );
}

/// Copy until the proxy is cut; then hold both ends open for ever.
async fn copy<R, W>(mut from: R, mut to: W, mut cut: watch::Receiver<bool>)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0_u8; 16 * 1024];
    let gate = cut.clone();
    loop {
        tokio::select! {
            biased;
            () = async { drop(cut.wait_for(|c| *c).await) } => break,
            read = from.read(&mut buf) => match read {
                Ok(0) | Err(_) => return,
                Ok(n) => {
                    let is_cut = *gate.borrow();
                    if is_cut || to.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            },
        }
    }
    let _held = (from, to);
    std::future::pending::<()>().await;
}

/// An orchestrator, the proxy in front of it, and a daemon linked through the proxy.
pub struct Rig {
    pub orchestrator: Orchestrator,
    pub proxy: CutProxy,
    pub state: Arc<DaemonState>,
    pub link: LinkHandle,
    /// The test CA's directory: the daemon reads its certificate files at every dial.
    pub pki: Option<Pki>,
}

impl Rig {
    /// Link daemon `alpha` over the Unix carrier, keeping at most `bound` of each conn's
    /// unacknowledged output.
    pub async fn start(bound: BacklogBound) -> Self {
        Self::start_on(Carrier::Unix, bound).await
    }

    /// [`Self::start`] on `carrier`; the TLS one links over mTLS through a TCP cut-proxy.
    pub async fn start_on(carrier: Carrier, bound: BacklogBound) -> Self {
        let (orchestrator, proxy, config, pki) = match carrier {
            Carrier::Unix => {
                let orchestrator = Orchestrator::start().await;
                let proxy = CutProxy::start(orchestrator.socket.clone());
                let config = config("alpha", &proxy.socket);
                (orchestrator, proxy, config, None)
            }
            Carrier::Tls => {
                let pki = Pki::new();
                let server = pki.server("server");
                let (orchestrator, addr) = tls_orchestrator(
                    SocketAddr::from(([127, 0, 0, 1], 0)),
                    &server,
                    &pki.ca_file,
                    Arc::new(Revoked::default()),
                )
                .await;
                let proxy = CutProxy::start_tcp(addr).await;
                let pair = pki.daemon("alpha", "alpha");
                let config = daemon_config("alpha", proxy.port, &pki.ca_file, &pair);
                (orchestrator, proxy, config, Some(pki))
            }
        };
        let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
        let link = spawn_bounded(
            &config,
            announcement(&config),
            Some(Arc::clone(&state)),
            bound,
        )
        .expect("the link is enabled");
        let rig = Self {
            orchestrator,
            proxy,
            state,
            link,
            pki,
        };
        rig.linked().await;
        rig
    }

    async fn linked(&self) {
        self.linked_within(HEAL).await;
    }

    /// Wait for the daemon to be linked, for at most `wait` of the runtime's clock.
    pub async fn linked_within(&self, wait: Duration) {
        tokio::time::timeout(wait, async {
            while self.link.status() != LinkStatus::Linked {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "the daemon links: not within {wait:?}; status {:?}, {} dials reached the proxy",
                self.link.status(),
                self.proxy.attempts()
            )
        });
    }

    /// Cut the link and wait until both ends have noticed: the daemon (its liveness deadline) and
    /// the orchestrator, which lists the daemon `offline`. The orchestrator judges silence on its
    /// test clock, which only moves when told to, and a frame still in flight when the cut lands
    /// stamps the old link as live at the new time: so the clock moves again until the
    /// orchestrator has dropped the old link. Redialling before that is refused `AlreadyLinked`.
    pub async fn cut(&self) {
        self.proxy.cut();
        healed("the daemon and the orchestrator see the link lost", async {
            loop {
                self.orchestrator.clock.advance(Duration::from_secs(60));
                let daemons = self.orchestrator.daemons().await;
                let offline = daemons
                    .iter()
                    .any(|d| d["id"] == "alpha" && d["health"] == "offline");
                if offline && self.link.status() != LinkStatus::Linked {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
    }

    /// Restore the proxy and wait until the daemon has linked again.
    pub async fn restore(&self) {
        self.proxy.restore();
        self.linked().await;
    }

    /// A session printing `L1` to `L<lines>`, one line every 20 ms (50 lines/s), then sleeping
    /// for `linger` seconds (0: it exits, ending its output).
    pub fn emitter(&self, lines: u32, linger: u32) -> SessionId {
        let session = SessionId::new();
        let mut cmd = portable_pty::CommandBuilder::new("sh");
        cmd.arg("-c");
        cmd.arg(format!(
            "i=1; while [ $i -le {lines} ]; do echo L$i; i=$((i+1)); sleep 0.02; done; sleep {linger}"
        ));
        self.state
            .register_session(PtySession::spawn(session, cmd, 200, None).expect("sh spawns"));
        session
    }

    /// Structured events: `count` `SessionTitleChanged` pushes titled `E1` to `E<count>`, ten a
    /// second, broadcast to every client of the daemon (SC-002's 10 events/s).
    pub fn events(&self, session: SessionId, count: u32) -> tokio::task::JoinHandle<()> {
        let state = Arc::clone(&self.state);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            for n in 1..=count {
                tick.tick().await;
                let title = Some(format!("E{n}"));
                state.broadcast(DaemonMsg::SessionTitleChanged { session, title });
            }
        })
    }
}

/// A client of the orchestrator speaking routed frames to daemon `alpha`.
pub struct Client {
    framed: Framed<Stream, LengthDelimitedCodec>,
    seq: u64,
}

impl Client {
    pub async fn connect(orchestrator: &Orchestrator) -> Self {
        let mut framed = Framed::new(orchestrator.dial().await, raw_frame_codec());
        let hello = hello_message("resume-test", &Credentials::default());
        framed
            .send(Bytes::from(control_payload(&hello).unwrap()))
            .await
            .unwrap();
        let welcome = within("Welcome", framed.next()).await.unwrap().unwrap();
        let msg: DaemonMsg = serde_json::from_slice(control_body(&welcome).unwrap()).unwrap();
        assert!(matches!(msg, DaemonMsg::Welcome { .. }), "{msg:?}");
        Self { framed, seq: 0 }
    }

    /// Send `msg` on `conn`.
    pub async fn send(&mut self, conn: u64, msg: &ClientMsg) {
        self.seq += 1;
        let header = RoutedHeader {
            target: Some("alpha".parse().unwrap()),
            conn: ConnectionId(conn),
            seq: Sequence(self.seq),
            req: message_req(&serde_json::to_value(msg).unwrap()),
        };
        let payload = encode_opaque_payload(&header, &control_payload(msg).unwrap());
        self.framed.send(Bytes::from(payload)).await.unwrap();
    }

    /// Open `conn`: `Hello`, then its `Welcome`.
    pub async fn open(&mut self, conn: u64) {
        let hello = hello_message(&format!("resume-{conn}"), &Credentials::default());
        self.send(conn, &hello).await;
        loop {
            if let (c, DaemonMsg::Welcome { .. }) = self.next().await {
                assert_eq!(c, conn);
                return;
            }
        }
    }

    /// Ask for `session`'s output on `conn`, from its oldest byte.
    pub async fn subscribe(&mut self, conn: u64, session: SessionId) {
        let open = ClientMsg::TerminalLogOpen {
            session,
            process: SessionProcess::Primary,
            from: None,
        };
        self.send(conn, &open).await;
    }

    /// The next control message, with its conn; grid frames are skipped.
    pub async fn next(&mut self) -> (u64, DaemonMsg) {
        loop {
            let payload = healed("a frame", self.framed.next())
                .await
                .expect("the orchestrator keeps the client")
                .expect("a frame");
            let routed = decode_routed_payload(&payload).expect("a routed frame");
            let RoutedBody::Opaque(inner) = routed.body else {
                continue;
            };
            if let Some(body) = control_body(inner) {
                return (routed.header.conn.0, serde_json::from_slice(body).unwrap());
            }
        }
    }

    /// Nothing at all on `conn` for `wait`.
    pub async fn quiet_on(&mut self, conn: u64, wait: Duration) {
        let _ = tokio::time::timeout(wait, async {
            loop {
                let (c, msg) = self.next().await;
                assert_ne!(c, conn, "an unexpected {msg:?}");
            }
        })
        .await;
    }
}

/// What a client read of one terminal stream: its lines, checked byte by byte.
#[derive(Default)]
pub struct Output {
    /// The `L<n>` numbers, in the order they arrived.
    pub lines: Vec<u32>,
    /// The gap notices.
    pub gaps: Vec<DaemonMsg>,
    /// The `E<n>` numbers of the structured events, in the order they arrived.
    pub events: Vec<u32>,
    /// `TerminalLogEnded` arrived.
    pub ended: u32,
    next_pos: Option<u64>,
    partial: Vec<u8>,
}

impl Output {
    /// Take `msg`; bytes must start where the last ended, except right after a gap notice.
    pub fn take(&mut self, msg: DaemonMsg) {
        match msg {
            DaemonMsg::TerminalLogOpened { pos, .. } => self.next_pos = Some(pos),
            DaemonMsg::TerminalLogBytes { pos, bytes, .. } => {
                match self.next_pos {
                    Some(next) if self.gaps.is_empty() || next == pos => {
                        assert_eq!(pos, next, "output is contiguous: no byte lost or repeated");
                    }
                    _ => self.partial.clear(),
                }
                self.next_pos = Some(pos + bytes.len() as u64);
                self.partial.extend_from_slice(&bytes);
                while let Some(end) = self.partial.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = self.partial.drain(..=end).collect();
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim_end_matches(['\r', '\n']);
                    if let Some(n) = text.strip_prefix('L').and_then(|n| n.parse().ok()) {
                        self.lines.push(n);
                    }
                }
            }
            DaemonMsg::SessionTitleChanged { title: Some(t), .. } => {
                if let Some(n) = t.strip_prefix('E').and_then(|n| n.parse().ok()) {
                    self.events.push(n);
                }
            }
            DaemonMsg::StreamGap { .. } => self.gaps.push(msg),
            DaemonMsg::TerminalLogEnded { .. } => self.ended += 1,
            DaemonMsg::StreamEnded { reason } => panic!("the conn ended: {reason:?}"),
            _ => {}
        }
    }

    /// The last event read, 0 before any.
    pub fn last_event(&self) -> u32 {
        self.events.last().copied().unwrap_or(0)
    }

    /// The last line read, 0 before any.
    pub fn last(&self) -> u32 {
        self.lines.last().copied().unwrap_or(0)
    }
}

/// Read `conn`'s terminal stream into `output` until `done` holds.
pub async fn read_until(
    client: &mut Client,
    conn: u64,
    output: &mut Output,
    done: impl Fn(&Output) -> bool,
) {
    while !done(output) {
        let (c, msg) = client.next().await;
        if c == conn {
            output.take(msg);
        }
    }
}
