//! Client-side connect + handshake, with auto-spawn (protocol.md §2/§4, FR-003, T026/T026a).
//!
//! Lives in the core so the client and the daemon compile against **one** definition of where the
//! endpoint is and how the handshake goes — a client and daemon can never disagree about either.
//! (It is also what lets the headless suite test auto-spawn without pulling in a GUI crate.)
//!
//! The cold-start path (SC-003) is: try to connect → nothing listening → spawn a detached daemon →
//! poll the endpoint until it answers → `Hello` → `Welcome`. No install step, no supervisor.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use interprocess::local_socket::tokio::prelude::*;
use interprocess::local_socket::tokio::Stream;
use interprocess::local_socket::{GenericFilePath, Name, ToFsName};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_util::codec::Framed;

use crate::fleet::endpoint::{DialAddress, Endpoint};
use crate::fleet::sandbox::placement::Placement;
use crate::platform::protocol::codec::{ClientCodec, Frame};
use crate::platform::protocol::messages::{
    CatalogSnapshot, ClientInstance, ClientMsg, DaemonMsg, DaemonSettings, RefusalReason,
};
use crate::platform::protocol::version::{
    BUILD_FINGERPRINT, PACKAGE_VERSION, PROTOCOL_VERSION, SCHEMA_HASH,
};

/// The byte stream underneath a daemon connection.
///
/// An enum rather than a generic parameter, because `DaemonConnection` is a concrete type the
/// client's subscription holds across awaits, and making it generic would push a type parameter
/// through every one of those call sites for no gain. Two variants is the whole space: there are
/// two transports, and the second exists because a bind-mounted Unix socket does not survive
/// Docker Desktop's file sharing (research R1).
#[derive(Debug)]
pub enum Transport {
    /// The Unix socket or Windows named pipe: the host-process placement, unchanged.
    Local(Stream),
    /// Loopback TCP: the sandbox placement.
    Loopback(tokio::net::TcpStream),
    /// The stdio of an `ssh` child that runs the remote helper's bridge (feature 489).
    Ssh(crate::fleet::ssh::SshStdio),
    /// One routed conn of the client's orchestrator connection (#1726, R6): an in-memory pipe whose
    /// other end the client's orchestrator multiplexer reads and writes.
    Routed(tokio::io::DuplexStream),
}

macro_rules! delegate {
    ($self:ident, $method:ident $(, $arg:expr)*) => {
        match $self.get_mut() {
            Transport::Local(s) => Pin::new(s).$method($($arg),*),
            Transport::Loopback(s) => Pin::new(s).$method($($arg),*),
            Transport::Ssh(s) => Pin::new(s).$method($($arg),*),
            Transport::Routed(s) => Pin::new(s).$method($($arg),*),
        }
    };
}

impl AsyncRead for Transport {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        delegate!(self, poll_read, cx, buf)
    }
}

impl AsyncWrite for Transport {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        delegate!(self, poll_write, cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        delegate!(self, poll_flush, cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        delegate!(self, poll_shutdown, cx)
    }
}

/// A handshaked connection to the daemon.
pub type DaemonConnection = Framed<Transport, ClientCodec>;

/// What a client presents about itself beyond the three identity constants (feature 027).
///
/// Defaulted so the host-process path is unchanged: no token, and a fingerprint mismatch is not a
/// refusal. Both only become interesting for a sandbox, and the second only for a *locally built*
/// one — see `contracts/protocol-delta.md` for why that asymmetry is deliberate.
#[derive(Debug, Clone, Default)]
pub struct Credentials {
    /// The shared secret, when the daemon requires one.
    ///
    /// [`PresentedToken`] rather than `String` so this struct's derived `Debug` cannot carry it —
    /// the same reason the wire field is wrapped (T118, rule P-3).
    pub auth_token: Option<crate::platform::protocol::messages::PresentedToken>,
    /// Whether a build-fingerprint mismatch refuses the connection.
    pub require_fingerprint_match: bool,
}

/// What the daemon said when we introduced ourselves.
pub struct Welcome {
    /// The daemon's build string (named in diagnostics).
    pub daemon_build: String,
    /// The catalog as of the handshake.
    pub catalog: CatalogSnapshot,
    /// The service-owned settings.
    pub settings: DaemonSettings,
    /// The Claude plan's usage the service holds (feature 490, W1).
    pub plan_usage: Option<crate::sessions::plan_usage::UsageReading>,
}

/// The outcome of a connect attempt.
pub enum Connected {
    /// Handshake accepted. The connection is boxed (clippy::large_enum_variant) — `DaemonSettings`
    /// gained a `String` field for the environment-include setting (FR-012b, BUG-003), which tipped
    /// this variant well past `Refused`'s size.
    Ready(Box<DaemonConnection>, Welcome),
    /// Handshake refused — typically a version/schema mismatch needing the restart action (FR-022).
    Refused(RefusalReason),
}

/// How long to wait for a freshly-spawned daemon to start accepting.
pub const SPAWN_TIMEOUT: Duration = Duration::from_secs(10);

fn fs_name(endpoint: &Endpoint) -> io::Result<Name<'_>> {
    endpoint
        .socket_path
        .as_os_str()
        .to_fs_name::<GenericFilePath>()
}

/// Whether an error means "nothing is listening yet", which is a normal cold-start state rather
/// than a failure. Shared by both transports so they cannot disagree about it.
fn is_absent(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::AddrNotAvailable
            | io::ErrorKind::TimedOut
    )
}

/// Whether an error means the daemon went away *during* the handshake.
///
/// This is the other half of [`is_absent`], and it exists because of one race the daemon cannot
/// close from its side (contract §4.14/§4.15, research R5). A connect succeeds the moment the
/// kernel puts it on the listener's backlog — the daemon need never accept it — so a client that
/// dials at the instant an idle daemon stops gets an open stream and then a reset, an abort or a
/// clean EOF, depending on how far the handshake got. There is no ordering the daemon can adopt
/// that removes that instant; the remedy is here, where the client can simply look again.
///
/// From the caller's point of view a daemon that vanishes mid-handshake and a daemon that was
/// never there are the same thing, and are treated the same: nobody is listening, start one.
fn vanished_mid_handshake(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::UnexpectedEof
            // macOS reports a peer that already closed as ENOTCONN (os error 57) where Linux says
            // ECONNRESET/EPIPE: the same departing daemon, so the same remedy.
            | io::ErrorKind::NotConnected
    )
}

/// Open a raw connection to the endpoint, or `None` if nothing is listening.
pub async fn dial(endpoint: &Endpoint) -> io::Result<Option<Transport>> {
    dial_address(&DialAddress::Local(endpoint.clone())).await
}

/// Open a raw connection to a dial address, or `None` if nothing is listening.
pub async fn dial_address(address: &DialAddress) -> io::Result<Option<Transport>> {
    match address {
        DialAddress::Local(endpoint) => {
            let connected = Stream::connect(fs_name(endpoint)?).await;
            match connected {
                Ok(stream) => Ok(Some(Transport::Local(stream))),
                Err(e) if is_absent(&e) => Ok(None),
                Err(e) => Err(e),
            }
        }
        // Reaching a remote host is provisioning plus a bridge, not a dial: `ssh::provision::connect`.
        DialAddress::Ssh(_) => Ok(None),
        DialAddress::Loopback { .. } => {
            let addr = address.socket_addr().expect("loopback has an address");
            match tokio::net::TcpStream::connect(addr).await {
                Ok(stream) => {
                    // Terminal traffic is small and latency-sensitive; Nagle would coalesce a
                    // keystroke with whatever came next and show up as input lag.
                    let _ = stream.set_nodelay(true);
                    Ok(Some(Transport::Loopback(stream)))
                }
                Err(e) if is_absent(&e) => Ok(None),
                Err(e) => Err(e),
            }
        }
    }
}

/// Perform the `Hello`/`Welcome` handshake over an open stream, presenting no credentials.
pub async fn handshake(stream: Transport, client_build: &str) -> io::Result<Connected> {
    handshake_with(stream, client_build, &Credentials::default()).await
}

/// The `Hello` every connection opens with: this build's protocol, schema and package, this
/// process's instance and the `credentials`. The orchestrator link's daemon sends it too (#1725).
pub fn hello_message(client_build: &str, credentials: &Credentials) -> ClientMsg {
    ClientMsg::Hello {
        protocol_version: PROTOCOL_VERSION,
        schema_hash: SCHEMA_HASH,
        client_build: client_build.to_string(),
        // This process's own instance, not a parameter: an instance identifies the *process*,
        // so letting a caller pass one in would let two connections of one process disagree
        // about which window they are — the exact confusion BUG-022 is about.
        client_instance: ClientInstance::current(),
        client_package_version: PACKAGE_VERSION.to_string(),
        auth_token: credentials.auth_token.clone(),
        client_fingerprint: BUILD_FINGERPRINT.to_string(),
        require_fingerprint_match: credentials.require_fingerprint_match,
    }
}

/// The orchestrator ended a routed handshake in place of the daemon's answer (#1726): carried in
/// the [`io::Error`] [`handshake_with`] returns, read back with [`route_ended`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteEnded(pub crate::platform::protocol::routing::StreamEndReason);

impl std::fmt::Display for RouteEnded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the orchestrator ended the route: {:?}", self.0)
    }
}

impl std::error::Error for RouteEnded {}

/// Why the orchestrator ended the route `e` came from, when it did.
pub fn route_ended(e: &io::Error) -> Option<crate::platform::protocol::routing::StreamEndReason> {
    e.get_ref()?.downcast_ref::<RouteEnded>().map(|r| r.0)
}

/// How long [`connect_at`] waits for the daemon's answer. A daemon claims its endpoint before it
/// reads its state (#2309: so a twin exits), and the kernel completes a dial from then on, so a
/// daemon still waiting on its data lock or restoring sessions has a listener nobody accepts from.
/// Past this a client reads "not up yet" and polls again, instead of hanging until the daemon is.
/// Only a dial carries it: the SSH provision handshake spans the connect, auth and remote daemon
/// start, so its caller bounds it by its own timeout.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Perform the handshake, presenting the token and fingerprint policy in `credentials`. It waits
/// as long as the daemon takes; [`connect_at`] bounds it.
pub async fn handshake_with(
    stream: Transport,
    client_build: &str,
    credentials: &Credentials,
) -> io::Result<Connected> {
    handshake_unbounded(stream, client_build, credentials).await
}

/// [`handshake_with`] that gives up after `limit` with an [`io::ErrorKind::TimedOut`] error.
async fn handshake_within(
    stream: Transport,
    client_build: &str,
    credentials: &Credentials,
    limit: Duration,
) -> io::Result<Connected> {
    tokio::time::timeout(
        limit,
        handshake_unbounded(stream, client_build, credentials),
    )
    .await
    .unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the daemon accepted the connection but did not answer the handshake",
        ))
    })
}

async fn handshake_unbounded(
    stream: Transport,
    client_build: &str,
    credentials: &Credentials,
) -> io::Result<Connected> {
    let mut framed = Framed::new(stream, ClientCodec::new());
    framed
        .send(Frame::Control(hello_message(client_build, credentials)))
        .await
        .map_err(io::Error::from)?;

    match framed.next().await {
        Some(Ok(Frame::Control(DaemonMsg::Welcome {
            daemon_build,
            catalog,
            settings,
            plan_usage,
        }))) => Ok(Connected::Ready(
            Box::new(framed),
            Welcome {
                daemon_build,
                catalog,
                settings,
                plan_usage,
            },
        )),
        Some(Ok(Frame::Control(DaemonMsg::Refused { reason }))) => Ok(Connected::Refused(reason)),
        // On a route, the orchestrator answers for an absent daemon (#1726): typed, so a caller
        // tells "not linked yet" from a reason to give up without reading the message.
        Some(Ok(Frame::Control(DaemonMsg::StreamEnded { reason }))) => Err(io::Error::new(
            io::ErrorKind::ConnectionAborted,
            RouteEnded(reason),
        )),
        Some(Ok(other)) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("expected Welcome or Refused, got {other:?}"),
        )),
        // `io::Error::from`, not `io::Error::other`: a reset arriving here is how a departing
        // daemon most often ends a handshake, and [`vanished_mid_handshake`] can only recognise it
        // if the kind survives the trip through the codec's error type.
        Some(Err(e)) => Err(io::Error::from(e)),
        None => Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "daemon closed the connection during the handshake",
        )),
    }
}

/// Connect to a daemon if one is listening, else `None`. Does not spawn.
pub async fn connect(endpoint: &Endpoint, client_build: &str) -> io::Result<Option<Connected>> {
    connect_at(
        &DialAddress::Local(endpoint.clone()),
        client_build,
        &Credentials::default(),
    )
    .await
}

/// Connect to whatever is listening at `address`, presenting `credentials`. Does not start one.
pub async fn connect_at(
    address: &DialAddress,
    client_build: &str,
    credentials: &Credentials,
) -> io::Result<Option<Connected>> {
    connect_at_within(address, client_build, credentials, HANDSHAKE_TIMEOUT).await
}

async fn connect_at_within(
    address: &DialAddress,
    client_build: &str,
    credentials: &Credentials,
    limit: Duration,
) -> io::Result<Option<Connected>> {
    match dial_address(address).await? {
        Some(stream) => match handshake_within(stream, client_build, credentials, limit).await {
            Ok(connected) => Ok(Some(connected)),
            // Not a failure to report: see [`vanished_mid_handshake`]. Reported as absence so
            // every caller absorbs it the way it already absorbs a cold endpoint.
            Err(e) if vanished_mid_handshake(&e) => Ok(None),
            // A daemon that has claimed its endpoint but not begun to accept (#2309): not up yet.
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(None),
            Err(e) => Err(e),
        },
        None => Ok(None),
    }
}

/// Connect for a resolved [`Placement`], starting the daemon if none is listening.
///
/// Replaces the old `connect_or_spawn`, whose name encoded the assumption this feature removes:
/// that starting a daemon means spawning a host process. Only the host placement is startable from
/// here — a sandbox has to be created, image-acquired and started, which is a multi-stage operation
/// with progress the user watches, so it belongs to the client's sandbox lifecycle rather than to a
/// one-shot connect.
///
/// **It never substitutes one placement for another** (rule P-2). A sandbox placement with nothing
/// listening returns [`io::ErrorKind::NotConnected`], not a host-process daemon. That is FR-035's
/// guarantee, and it is enforced here because here is where it would be easiest to break.
pub async fn connect_or_start(
    placement: &Placement,
    address: &DialAddress,
    client_build: &str,
    credentials: &Credentials,
    timeout: Duration,
) -> io::Result<Connected> {
    if let Some(connected) = connect_at(address, client_build, credentials).await? {
        return Ok(connected);
    }

    match placement {
        Placement::HostProcess => {
            let endpoint = match address {
                DialAddress::Local(e) => e.clone(),
                DialAddress::Loopback { .. } | DialAddress::Ssh(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "the host placement is reached over its local endpoint",
                    ))
                }
            };
            connect_or_spawn(&endpoint, client_build, timeout).await
        }
        Placement::LocalSandbox(_) => Err(io::Error::new(
            io::ErrorKind::NotConnected,
            format!(
                "no sandboxed daemon is listening on {} — the sandbox must be started first",
                address.describe()
            ),
        )),
        Placement::Remote(_) => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "a remote daemon cannot be started from here",
        )),
    }
}

/// How long a spawned daemon is given to take the endpoint before another is spawned.
///
/// One spawn is not always enough, and the reason is the idle stop (US3): a daemon spawned while
/// the previous one is still unwinding finds the endpoint owned, says so, and exits — correctly,
/// since two daemons on one endpoint is the failure the singleton exists to prevent. By the time
/// the old one has released it there is nobody left to answer, and waiting longer does not change
/// that. So the poll spawns again, rather than waiting out the timeout for a daemon that already
/// gave up. Long enough that a healthy cold start is never spawned over.
const RESPAWN_AFTER: Duration = Duration::from_secs(1);

/// Connect, spawning a detached daemon if none is listening, then polling until it accepts
/// (FR-003; closes the SC-003 cold-start path).
///
/// Also closes the connect-as-the-window-expires race (FR-016, contract §4.15): between
/// [`vanished_mid_handshake`] reading a departing daemon as absence and [`RESPAWN_AFTER`] spawning
/// over one that lost the endpoint race, a connect issued at the moment an idle daemon stops ends
/// attached to a fresh one rather than reaching the user as an error.
pub async fn connect_or_spawn(
    endpoint: &Endpoint,
    client_build: &str,
    timeout: Duration,
) -> io::Result<Connected> {
    connect_or_spawn_reading(endpoint, client_build, timeout, None).await
}

/// [`connect_or_spawn`] that, given the daemon's data directory, also reads the start script's
/// result after it spawned a daemon: a start the script refused ends at once with the failure
/// block (exit status and output tail) instead of waiting out `timeout` (#1533, US4.1).
pub async fn connect_or_spawn_reading(
    endpoint: &Endpoint,
    client_build: &str,
    timeout: Duration,
    data_dir: Option<&std::path::Path>,
) -> io::Result<Connected> {
    let since_secs = crate::fleet::startup_result::now_secs();
    connect_or_spawn_with(
        endpoint,
        timeout,
        || async move {
            if let Some(connected) = connect(endpoint, client_build).await? {
                return Ok(Some(connected));
            }
            // A start the script refused ends at once with its failure block.
            match data_dir.and_then(|d| crate::fleet::startup_result::fresh_refusal(d, since_secs))
            {
                Some(block) => Err(io::Error::other(block)),
                None => Ok(None),
            }
        },
        || crate::fleet::spawn::spawn_detached_daemon().map(|_| ()),
        "micold-daemon",
    )
    .await
}

/// The loop under [`connect_or_spawn`], with what it connects and what it spawns as parameters
/// (#1726, R6): a client starts the orchestrator through it as it starts the host daemon.
/// `connect` answers `None` while nothing accepts on `endpoint`; `spawn` starts one, again after
/// [`RESPAWN_AFTER`] while nothing accepts (a start that lost the singleton race exits). `what` names
/// the process in the timeout error.
pub async fn connect_or_spawn_with<T, C, Fut, S>(
    endpoint: &Endpoint,
    timeout: Duration,
    mut connect: C,
    mut spawn: S,
    what: &str,
) -> io::Result<T>
where
    C: FnMut() -> Fut,
    Fut: std::future::Future<Output = io::Result<Option<T>>>,
    S: FnMut() -> io::Result<()>,
{
    // Ready when it *accepts*, not when exec returns — poll until it answers.
    let deadline = std::time::Instant::now() + timeout;
    let mut backoff = Duration::from_millis(10);
    let mut spawned_at: Option<std::time::Instant> = None;
    loop {
        if let Some(connected) = connect().await? {
            return Ok(connected);
        }
        if spawned_at.is_none_or(|at| at.elapsed() >= RESPAWN_AFTER) {
            spawn()?;
            spawned_at = Some(std::time::Instant::now());
        }
        if std::time::Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "spawned {what} did not start accepting on {} within {:?}",
                    endpoint.socket_path.display(),
                    timeout
                ),
            ));
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::protocol::codec::CodecError;

    /// A daemon that bound its endpoint but does not accept yet (it waits on the data lock) leaves
    /// a dial that succeeds and a handshake that never answers: that must end, as `TimedOut`.
    #[tokio::test]
    async fn a_handshake_with_a_listener_that_never_answers_times_out() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let err = handshake_within(
            Transport::Loopback(stream),
            "t",
            &Credentials::default(),
            Duration::from_millis(100),
        )
        .await
        .err()
        .expect("a silent listener cannot welcome");
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }

    /// The same silent listener, dialled: a daemon that has not begun to accept is "not up yet".
    #[tokio::test]
    async fn dialling_a_listener_that_never_answers_reads_as_not_up_yet() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = DialAddress::Loopback {
            port: listener.local_addr().unwrap().port(),
        };
        let connected = connect_at_within(
            &address,
            "t",
            &Credentials::default(),
            Duration::from_millis(100),
        )
        .await
        .expect("a timed-out handshake is absence, not an error");
        assert!(connected.is_none());
    }

    /// FR-016, §4.14: a reset that arrives through the codec is still a reset.
    ///
    /// The race this guards is not reproducible on demand — it needs a connect to land inside the
    /// instant an idle daemon is unwinding, which `tests/idle_race.rs` reaches roughly one run in
    /// five — so the classification it depends on is pinned here, where it is deterministic.
    ///
    /// The failure this prevents is invisible at the call site: `io::Error::other` compiles, reads
    /// fine, and turns "the daemon went away, look again" into "show the user an error", because
    /// the only thing that distinguishes the two is a kind that conversion throws away.
    #[test]
    fn a_reset_arriving_through_the_codec_is_still_read_as_the_daemon_going_away() {
        for kind in [
            io::ErrorKind::ConnectionReset,
            io::ErrorKind::ConnectionAborted,
            io::ErrorKind::BrokenPipe,
            io::ErrorKind::UnexpectedEof,
        ] {
            let wrapped: io::Error =
                CodecError::Io(io::Error::new(kind, "the other end went")).into();
            assert_eq!(wrapped.kind(), kind, "the kind must survive the codec");
            assert!(
                vanished_mid_handshake(&wrapped),
                "a {kind:?} reaching the client through the codec must read as absence, not as a \
                 failure to put in front of the user"
            );
        }
    }

    /// macOS answers a handshake on a socket the departing daemon already closed with ENOTCONN
    /// (os error 57), which Rust maps to `NotConnected`; Linux never does. Pinned here because the
    /// race test only meets it on macOS.
    #[test]
    fn a_not_connected_error_is_read_as_the_daemon_going_away() {
        // ENOTCONN: 57 on macOS, 107 on Linux, WSAENOTCONN (10057) on Windows.
        let raw = 107;
        let enotconn = io::Error::from_raw_os_error(raw);
        assert_eq!(enotconn.kind(), io::ErrorKind::NotConnected);
        assert!(vanished_mid_handshake(&enotconn));
        let wrapped: io::Error = CodecError::Io(enotconn).into();
        assert!(vanished_mid_handshake(&wrapped));
    }

    /// The other direction, so the conversion above cannot be "call everything a disconnect".
    ///
    /// A frame the daemon should never have sent is this layer's own failure and has no kind to
    /// preserve; reading it as absence would make the client spawn a second daemon over a healthy
    /// one every time the two disagreed about the protocol.
    #[test]
    fn a_protocol_failure_is_not_mistaken_for_a_departing_daemon() {
        let wrapped: io::Error =
            CodecError::ControlNotJson(crate::platform::protocol::envelope::Encoding::Postcard)
                .into();
        assert_eq!(wrapped.kind(), io::ErrorKind::Other);
        assert!(!vanished_mid_handshake(&wrapped));
    }
}
