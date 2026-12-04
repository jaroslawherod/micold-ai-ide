//! The resume rig (#1730 T007): a real orchestrator, a real daemon whose link dials it through a
//! cut-proxy, and a client of the orchestrator. Cutting the proxy stalls every byte of the link
//! in both directions without closing anything, as a network drop does; the daemon sees silence,
//! dials again, and its new connections stall too until the proxy is restored.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use interprocess::local_socket::tokio::{prelude::*, Stream};
use interprocess::local_socket::{GenericFilePath, ListenerOptions, ToFsName};
use micold_core::connect::{hello_message, Credentials};
use micold_core::orchestrator::{BacklogBound, LinkStatus};
use micold_core::protocol::codec::raw_frame_codec;
use micold_core::protocol::messages::{ClientMsg, DaemonMsg, SessionProcess};
use micold_core::protocol::routing::{
    control_body, control_payload, decode_routed_payload, encode_opaque_payload, message_req,
    ConnectionId, RoutedBody, RoutedHeader, Sequence,
};
use micold_core::session::SessionId;
use micold_daemon::catalog::Catalog;
use micold_daemon::orchestrator_link::{announcement, spawn_bounded, LinkHandle};
use micold_daemon::state::DaemonState;
use micold_daemon::supervisor::PtySession;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;
use tokio_util::codec::{Framed, LengthDelimitedCodec};

use crate::linked_daemon::config;
use crate::support::{within, Orchestrator};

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

/// A local-socket proxy that can stall the link without closing it.
pub struct CutProxy {
    _dir: tempfile::TempDir,
    pub socket: PathBuf,
    cut: watch::Sender<bool>,
}

impl CutProxy {
    /// Listen in a directory of its own and forward each connection to `target`.
    pub fn start(target: PathBuf) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("proxy.sock");
        let listener = ListenerOptions::new()
            .name(name(&socket))
            .create_tokio()
            .expect("the proxy listens");
        let (cut, cut_rx) = watch::channel(false);
        tokio::spawn(async move {
            while let Ok(conn) = listener.accept().await {
                tokio::spawn(pipe(conn, target.clone(), cut_rx.clone()));
            }
        });
        Self {
            _dir: dir,
            socket,
            cut,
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
}

async fn pipe(conn: Stream, target: PathBuf, cut: watch::Receiver<bool>) {
    let is_cut = *cut.borrow();
    if is_cut {
        return stall(conn).await;
    }
    let Ok(upstream) = Stream::connect(name(&target)).await else {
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
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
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

async fn stall(conn: Stream) {
    let _held = conn;
    std::future::pending::<()>().await;
}

/// An orchestrator, the proxy in front of it, and a daemon linked through the proxy.
pub struct Rig {
    pub orchestrator: Orchestrator,
    pub proxy: CutProxy,
    pub state: Arc<DaemonState>,
    pub link: LinkHandle,
}

impl Rig {
    /// Link daemon `alpha`, keeping at most `bound` of each conn's unacknowledged output.
    pub async fn start(bound: BacklogBound) -> Self {
        let orchestrator = Orchestrator::start().await;
        let proxy = CutProxy::start(orchestrator.socket.clone());
        let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
        let config = config("alpha", &proxy.socket);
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
        };
        rig.linked().await;
        rig
    }

    async fn linked(&self) {
        healed("the daemon links", async {
            while self.link.status() != LinkStatus::Linked {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
    }

    /// Cut the link and wait until the daemon has noticed (its liveness deadline). The
    /// orchestrator's clock moves past its deadline too, so it sees the silence as well.
    pub async fn cut(&self) {
        self.proxy.cut();
        self.orchestrator.clock.advance(Duration::from_secs(60));
        healed("the daemon sees the link lost", async {
            while self.link.status() == LinkStatus::Linked {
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
            DaemonMsg::StreamGap { .. } => self.gaps.push(msg),
            DaemonMsg::TerminalLogEnded { .. } => self.ended += 1,
            DaemonMsg::StreamEnded { reason } => panic!("the conn ended: {reason:?}"),
            _ => {}
        }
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
