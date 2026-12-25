//! What the links and the client sessions share (#1726): the route table, each live link's queue
//! and each client's writer. One lock, never held across an `.await`.
//!
//! Frames toward a client go through one bounded queue per route, drained by a pump task into the
//! client's writer queue, so a client that stops reading stalls only its own routes: a full route
//! queue ends that route with `slow-consumer` and nothing else (FR-004).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bytes::Bytes;
use micold_core::access::revocation::Revoked;
use micold_core::fleet::resume::{Accept, BacklogBound, ConnPosition, ConnResume, Receiver};
use micold_core::fleet::route::{ClientId, ClientKey, DroppedRoute, RouteTable};
use micold_core::platform::limits::{ByteBucket, Limit};
use micold_core::platform::protocol::messages::DaemonMsg;
use micold_core::platform::protocol::routing::{
    control_body, control_payload, decode_routed_payload, encode_json_payload,
    encode_opaque_payload, ConnectionId, RoutedBody, RoutedHeader, Sequence, StreamEndReason,
    WireDaemonId,
};
use tokio::sync::{broadcast, mpsc, Notify};
use tokio::task::AbortHandle;

use micold_daemon::fleet::orchestrator_link::resend::{Gapped, Resender};

/// Frames that may wait toward one client on one route.
pub const ROUTE_QUEUE: usize = 64;

/// Frames that may wait toward one daemon on one route: a client may burst this many requests
/// before its daemon has read any of them.
pub const TO_LINK_QUEUE: usize = 1024;

/// Frames that may wait in a client's writer, and toward a link.
pub const WRITER_QUEUE: usize = 256;

/// The queue toward a daemon's link.
#[derive(Clone)]
pub struct LinkOut {
    generation: u64,
    /// Whole link-frame payloads, written by the link task.
    pub tx: mpsc::Sender<Bytes>,
    /// Poked by [`Hub::reset_link`]: the link's loop then closes its transport (#2061 M5g3a).
    reset: Arc<Notify>,
    /// What the link may still carry, each direction on its own (#1742, FR-005); none when the
    /// cap is off.
    bandwidth: Option<LinkBandwidth>,
}

/// One link's two byte buckets (#1742, FR-005): daemon to orchestrator, and back.
#[derive(Clone)]
struct LinkBandwidth {
    inbound: ByteBucket,
    outbound: ByteBucket,
}

struct RouteOut {
    /// Toward the client, drained by `pump`. Unbounded: a route with [`ROUTE_QUEUE`] live frames
    /// waiting ends as too slow. A relink's replay, which the daemon's backlog bounds, does not
    /// count, nor do the live frames queued behind it until the replay is drained (#1730).
    queue: mpsc::UnboundedSender<Bytes>,
    /// Frames queued so far.
    queued: u64,
    /// Frames the pump has handed to the client's writer so far.
    drained: Arc<AtomicU64>,
    /// `queued` after the last replayed frame: what the client must drain before live frames count.
    replay_mark: u64,
    /// The last seq of the daemon's replay after a relink: frames up to it are let in past the
    /// queue's limit.
    replay_end: u64,
    pump: AbortHandle,
    /// Toward the daemon's link, drained by `forwarder`: a daemon that stops reading fills this
    /// route's queue, not the client's read loop. The forwarder numbers and keeps each frame until
    /// the daemon acknowledges it, and replays on relink (#1730 FR-007).
    to_link: mpsc::Sender<Bytes>,
    forwarder: Resender,
    json: bool,
    seq: u64,
    /// The daemon-to-orchestrator position on this conn: a replay's duplicates are dropped.
    receiver: Receiver,
    /// The last seq acknowledged to the daemon.
    acked: u64,
    /// Opened on a silent link whose routes were parked: the daemon may never have seen it.
    after_loss: bool,
}

#[derive(Default)]
struct Inner {
    routes: RouteTable,
    links: HashMap<WireDaemonId, LinkOut>,
    clients: HashMap<ClientId, mpsc::Sender<Bytes>>,
    out: HashMap<(WireDaemonId, u64), RouteOut>,
    /// Conns ended as `slow-consumer`: frames on them are dropped until the client closes them,
    /// so a client that keeps writing does not reopen a route it cannot keep up with.
    ended: HashSet<ClientKey>,
    /// Daemons whose link was lost while they had routes, each with the token of that loss: the
    /// routes wait for a relink to resume them, or for `RESUME_WINDOW` to end them (#1730).
    parked: HashMap<WireDaemonId, u64>,
    /// The bytes per second each link may carry in each direction; none is no cap.
    link_rate: Option<std::num::NonZeroU32>,
}

/// The shared routing state.
pub struct Hub {
    inner: Mutex<Inner>,
    next_id: AtomicU64,
    /// The buckets' clock starts here.
    origin: Instant,
}

impl Default for Hub {
    fn default() -> Self {
        Self {
            inner: Mutex::default(),
            next_id: AtomicU64::default(),
            origin: Instant::now(),
        }
    }
}

/// What opening or finding a route for a client frame came to.
pub enum Opened {
    /// The route exists; send the frame on this link conn with [`Hub::to_daemon`].
    Route {
        /// The conn on the link.
        link_conn: u64,
    },
    /// The daemon has no registered link.
    NoLink,
    /// The conn was ended as too slow and the client has not closed it: drop the frame.
    Ended,
}

impl Hub {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Cap each daemon link at `rate` bytes per second in each direction from now on (#1742,
    /// FR-005); links already up keep what they have.
    pub fn set_link_rate(&self, rate: Limit) {
        self.lock().link_rate = match rate {
            Limit::Off => None,
            Limit::On(rate) => Some(rate),
        };
    }

    /// Whether links are capped at all.
    pub fn link_capped(&self) -> bool {
        self.lock().link_rate.is_some()
    }

    /// A new link entry's buckets, full.
    fn bandwidth(&self, inner: &Inner) -> Option<LinkBandwidth> {
        let now = self.now_ms();
        inner.link_rate.map(|rate| LinkBandwidth {
            inbound: ByteBucket::new(rate, now),
            outbound: ByteBucket::new(rate, now),
        })
    }

    /// Charge `bytes` read from `daemon`'s link against its inbound cap: how long its read loop
    /// waits before reading the next frame (FR-005). Zero when uncapped.
    pub fn charge_inbound(&self, daemon: &WireDaemonId, bytes: usize) -> Duration {
        let now = self.now_ms();
        let mut guard = self.lock();
        guard
            .links
            .get_mut(daemon)
            .and_then(|link| link.bandwidth.as_mut())
            .map_or(Duration::ZERO, |b| b.inbound.charge(bytes, now))
    }

    /// When the next frame bound for `daemon` may be taken so its outbound traffic stays within
    /// the cap: none when it may be taken now (FR-005). Callers wait on this instead of
    /// [`Self::to_daemon`], which never waits.
    pub fn outbound_ready_at(&self, daemon: &WireDaemonId) -> Option<Instant> {
        let now = self.now_ms();
        let owed = self
            .lock()
            .links
            .get(daemon)?
            .bandwidth
            .as_ref()?
            .outbound
            .owed(now);
        (!owed.is_zero()).then(|| Instant::now() + owed)
    }

    fn id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// A daemon's link is up and takes frames through `tx`. Returns its generation, which
    /// [`Self::unregister_link`] needs, so a replaced link's end does not unhook its successor.
    /// Routes already open stay as they are; a relinking daemon uses [`Self::link_up`].
    pub fn register_link(&self, daemon: &WireDaemonId, tx: mpsc::Sender<Bytes>) -> u64 {
        let generation = self.id();
        let mut inner = self.lock();
        let link = LinkOut {
            generation,
            tx,
            reset: Arc::default(),
            bandwidth: self.bandwidth(&inner),
        };
        inner.links.insert(daemon.clone(), link);
        generation
    }

    /// The signal [`Self::reset_link`] pokes for the link of `generation`, while it is the
    /// registered one.
    pub fn reset_signal(&self, daemon: &WireDaemonId, generation: u64) -> Option<Arc<Notify>> {
        let inner = self.lock();
        let link = inner
            .links
            .get(daemon)
            .filter(|l| l.generation == generation)?;
        Some(Arc::clone(&link.reset))
    }

    /// Ask the registered link of `daemon` to close its transport so the daemon dials again
    /// (#2061 M5g3a). False when no link is registered. The request is remembered until the loop
    /// takes it.
    pub fn reset_link(&self, daemon: &WireDaemonId) -> bool {
        let Some(link) = self.lock().links.get(daemon).map(|l| Arc::clone(&l.reset)) else {
            return false;
        };
        link.notify_one();
        true
    }

    /// Whether `daemon` has a registered link now (a lost link parks its routes but is not one).
    pub fn has_link(&self, daemon: &WireDaemonId) -> bool {
        self.lock().links.contains_key(daemon)
    }

    /// The link of `daemon` is gone (or silent): park its routes (#1730 FR-008). Clients keep
    /// their routes and may go on sending: frames wait in each route's backlog. `unhook` is `Some`
    /// to also unhook the link, only when it is still the registered one. Returns the token the
    /// caller passes to [`Self::expire`] after `RESUME_WINDOW`, when this call parked them.
    pub fn link_lost(&self, daemon: &WireDaemonId, unhook: Option<u64>) -> Option<u64> {
        let token = self.id();
        let mut inner = self.lock();
        if let Some(generation) = unhook {
            if inner
                .links
                .get(daemon)
                .is_some_and(|l| l.generation == generation)
            {
                inner.links.remove(daemon);
            } else {
                return None;
            }
        }
        if inner.parked.contains_key(daemon) || !inner.out.keys().any(|(d, _)| d == daemon) {
            return None;
        }
        inner.parked.insert(daemon.clone(), token);
        Some(token)
    }

    /// The link of `daemon` that went silent answers again: its routes, still on it, are live.
    pub fn unpark(&self, daemon: &WireDaemonId) {
        let mut inner = self.lock();
        inner.parked.remove(daemon);
        for ((d, _), out) in &mut inner.out {
            if d == daemon {
                out.after_loss = false;
            }
        }
    }

    /// The resume window of the loss `token` is over: end its routes, unless a relink resumed them.
    pub fn expire(&self, daemon: &WireDaemonId, token: u64) {
        {
            let mut inner = self.lock();
            if inner.parked.get(daemon) != Some(&token) {
                return;
            }
            inner.parked.remove(daemon);
        }
        self.end_link(daemon);
    }

    /// End every route on `daemon`, telling each client `OutcomeUnknown` for every request not yet
    /// answered, then `StreamEnded(DaemonOffline)`.
    pub fn end_link(&self, daemon: &WireDaemonId) {
        let ended = {
            let mut inner = self.lock();
            inner.parked.remove(daemon);
            let dropped = inner.routes.drop_link(daemon);
            dropped
                .into_iter()
                .filter_map(|d| {
                    let out = inner.out.remove(&(daemon.clone(), d.link_conn))?;
                    Some((d, out))
                })
                .collect::<Vec<_>>()
        };
        for (dropped, out) in ended {
            let tail = end_tail(&dropped, &out, StreamEndReason::DaemonOffline);
            finish(out, tail);
        }
    }

    /// [`Self::register_link`] for a daemon that announced the conns it kept, `streams` (#1730,
    /// contracts/resume.md). Under one lock, so no route opens in between: the link is registered;
    /// when the daemon kept any conn, `LinkResume` is queued naming each route it also holds, with
    /// the last seq received on it; each such route then resumes on the link, replaying what the
    /// daemon lacks. A route the daemon does not hold (it restarted) ends `daemon-offline`.
    pub fn link_up(
        &self,
        daemon: &WireDaemonId,
        link: mpsc::Sender<Bytes>,
        streams: &[ConnPosition],
    ) -> u64 {
        let generation = self.id();
        let positions: HashMap<u64, &ConnPosition> =
            streams.iter().map(|p| (p.conn.0, p)).collect();
        let (resumed, ended) = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            let bandwidth = self.bandwidth(inner);
            inner.links.insert(
                daemon.clone(),
                LinkOut {
                    generation,
                    tx: link.clone(),
                    reset: Arc::default(),
                    bandwidth,
                },
            );
            inner.parked.remove(daemon);
            let mut held = Vec::new();
            let mut fresh = Vec::new();
            let mut gone = Vec::new();
            for ((d, link_conn), out) in &mut inner.out {
                if d != daemon {
                    continue;
                }
                let after_loss = std::mem::take(&mut out.after_loss);
                match positions.get(link_conn) {
                    Some(position) => {
                        out.replay_end = position.next_seq.saturating_sub(1);
                        held.push((*link_conn, out.receiver.last_seq(), position.inbound_last));
                    }
                    // Opened on the silent old link after the loss, never answered: it starts over
                    // on this link from its first frame.
                    None if after_loss && out.receiver.last_seq() == 0 => {
                        fresh.push(*link_conn);
                    }
                    None => gone.push(*link_conn),
                }
            }
            let conns = held
                .iter()
                .map(|(conn, last_seq, _)| ConnResume {
                    conn: ConnectionId(*conn),
                    last_seq: *last_seq,
                })
                .collect();
            let frame = Bytes::from(
                control_payload(&DaemonMsg::LinkResume { conns }).expect("a message encodes"),
            );
            // Only a daemon that kept conns waits for it. A fresh link's queue: it always fits.
            if !streams.is_empty() {
                let _ = link.try_send(frame);
            }
            let attach = held
                .iter()
                .map(|(conn, _, inbound_last)| (*conn, *inbound_last));
            for (conn, inbound_last) in attach.chain(fresh.iter().map(|conn| (*conn, 0))) {
                if let Some(out) = inner.out.get(&(daemon.clone(), conn)) {
                    out.forwarder.attach(link.clone(), inbound_last);
                }
            }
            let mut ended = Vec::new();
            for link_conn in gone {
                let Some(key) = inner.routes.client_of(daemon, link_conn).cloned() else {
                    continue;
                };
                let dropped = inner.routes.close(&key);
                if let (Some(dropped), Some(out)) =
                    (dropped, inner.out.remove(&(daemon.clone(), link_conn)))
                {
                    ended.push((dropped, out));
                }
            }
            (held.len(), ended)
        };
        tracing::debug!(
            daemon = daemon.as_str(),
            resumed,
            ended = ended.len(),
            "link resumed"
        );
        for (dropped, out) in ended {
            let tail = end_tail(&dropped, &out, StreamEndReason::DaemonOffline);
            finish(out, tail);
        }
        generation
    }

    /// The daemon has every frame of `link_conn` up to `seq`: trim that route's backlog.
    pub fn daemon_acked(&self, daemon: &WireDaemonId, link_conn: u64, seq: u64) {
        if let Some(out) = self.lock().out.get(&(daemon.clone(), link_conn)) {
            out.forwarder.ack(seq);
        }
    }

    /// The `(conn, seq)` acknowledgements owed to `daemon`: each route's last received seq that
    /// moved since the last acknowledgement sent ([`Self::ack_sent`]).
    pub fn pending_acks(&self, daemon: &WireDaemonId) -> Vec<(u64, u64)> {
        self.lock()
            .out
            .iter()
            .filter(|((d, _), out)| d == daemon && out.receiver.last_seq() > out.acked)
            .map(|((_, conn), out)| (*conn, out.receiver.last_seq()))
            .collect()
    }

    /// An acknowledgement of `seq` on `link_conn` was sent to `daemon`.
    pub fn ack_sent(&self, daemon: &WireDaemonId, link_conn: u64, seq: u64) {
        if let Some(out) = self.lock().out.get_mut(&(daemon.clone(), link_conn)) {
            out.acked = out.acked.max(seq);
        }
    }

    /// A client session starts, writing through `writer`.
    pub fn register_client(&self, writer: mpsc::Sender<Bytes>) -> ClientId {
        let id = self.id();
        self.lock().clients.insert(id, writer);
        id
    }

    /// A client left: close its routes. Each daemon's link is told, with an empty frame queued
    /// behind what the route already sent, to end the conn. Requests in flight get no answer
    /// (nobody is left to read it).
    pub fn client_gone(&self, client: ClientId) {
        let mut inner = self.lock();
        inner.clients.remove(&client);
        inner.ended.retain(|k| k.client != client);
        for dropped in inner.routes.close_client(client) {
            if let Some(out) = inner
                .out
                .remove(&(dropped.key.daemon.clone(), dropped.link_conn))
            {
                out.pump.abort();
                close_in_order(&out.to_link, dropped.link_conn);
            }
        }
    }

    /// Find or open the route for `key`, with `json` the form the client speaks on it. `None`
    /// when `client` is unknown (it left meanwhile).
    pub fn open_route(&self, key: &ClientKey, json: bool) -> Option<Opened> {
        let mut inner = self.lock();
        let client_tx = inner.clients.get(&key.client)?.clone();
        if inner.ended.contains(key) {
            return Some(Opened::Ended);
        }
        let Some(link) = inner.links.get(&key.daemon).cloned() else {
            // A route kept across a lost link takes frames meanwhile: they wait in its backlog
            // for the relink (#1730, subscribe while down). A new one is refused.
            return Some(match inner.routes.link_conn(key) {
                Some(link_conn) if inner.out.contains_key(&(key.daemon.clone(), link_conn)) => {
                    Opened::Route { link_conn }
                }
                _ => Opened::NoLink,
            });
        };
        let (link_conn, fresh) = inner.routes.open(key);
        if fresh {
            let after_loss = inner.parked.contains_key(&key.daemon);
            let (queue, rx) = mpsc::unbounded_channel();
            let drained = Arc::new(AtomicU64::new(0));
            let pump = tokio::spawn(pump(rx, client_tx, Arc::clone(&drained))).abort_handle();
            let (to_link, link_rx) = mpsc::channel(TO_LINK_QUEUE);
            let forwarder = Resender::spawn(
                link_rx,
                Some(link.tx.clone()),
                BacklogBound::default(),
                Box::new(restamp),
                // Client frames lost to an overflow cannot be replayed: the conn ends instead of
                // going on without them. The daemon closes it, its end comes back, and the route
                // ends with each pending request `unknown`.
                Box::new(move |_, _| Some(Gapped::End(close_frame(link_conn)))),
            );
            inner.out.insert(
                (key.daemon.clone(), link_conn),
                RouteOut {
                    queue,
                    queued: 0,
                    drained,
                    replay_mark: 0,
                    replay_end: 0,
                    pump,
                    to_link,
                    forwarder,
                    json,
                    seq: 0,
                    receiver: Receiver::default(),
                    acked: 0,
                    after_loss,
                },
            );
        }
        Some(Opened::Route { link_conn })
    }

    /// End the route of `key` with `reason`, as a refusal of its daemon ends it: its client gets
    /// `OutcomeUnknown` for each pending request (`req`, the refused one, included) and
    /// `StreamEnded`; the daemon's link, if any, is told to close the conn.
    pub fn end_route(&self, key: &ClientKey, req: Option<u64>, reason: StreamEndReason) {
        let (dropped, out, link) = {
            let mut inner = self.lock();
            // The refused request is answered `unknown` with the others.
            if let (Some(req), Some(link_conn)) = (req, inner.routes.link_conn(key)) {
                inner.routes.forwarded(&key.daemon, link_conn, req);
            }
            // Its client's next frames on the conn are dropped until it closes the conn, as for a
            // route ended too slow, so the conn's numbering never restarts.
            let Some(dropped) = inner.routes.close(key) else {
                return;
            };
            inner.ended.insert(key.clone());
            let Some(out) = inner.out.remove(&(key.daemon.clone(), dropped.link_conn)) else {
                return;
            };
            (dropped, out, inner.links.get(&key.daemon).cloned())
        };
        let tail = end_tail(&dropped, &out, reason);
        end_slow(out, tail, link, dropped.link_conn);
    }

    /// Whether `key` has a route, live or parked.
    pub fn holds_route(&self, key: &ClientKey) -> bool {
        let inner = self.lock();
        inner
            .routes
            .link_conn(key)
            .is_some_and(|link_conn| inner.out.contains_key(&(key.daemon.clone(), link_conn)))
    }

    /// Note a request forwarded on a route.
    pub fn forwarded(&self, daemon: &WireDaemonId, link_conn: u64, req: u64) {
        self.lock().routes.forwarded(daemon, link_conn, req);
    }

    /// The client closed its conn: end the route, telling the daemon's link after the frames the
    /// route already sent.
    pub fn client_closed(&self, key: &ClientKey) {
        let mut inner = self.lock();
        inner.ended.remove(key);
        let Some(dropped) = inner.routes.close(key) else {
            return;
        };
        if let Some(out) = inner.out.remove(&(key.daemon.clone(), dropped.link_conn)) {
            out.pump.abort();
            close_in_order(&out.to_link, dropped.link_conn);
        }
    }

    /// Queue a client frame toward the daemon on its route. A full queue means the daemon is not
    /// keeping up with this route: the route ends (`slow-consumer`, its requests `unknown`) and
    /// nothing else waits (FR-004).
    pub fn to_daemon(&self, key: &ClientKey, link_conn: u64, frame: Bytes) {
        let slot = (key.daemon.clone(), link_conn);
        let slow = {
            let mut guard = self.lock();
            let state = &mut *guard;
            let len = frame.len();
            match state.out.get(&slot) {
                None => return,
                Some(out) if out.to_link.try_send(frame).is_ok() => {
                    // Counted against the cap, never refused: the sender waits on
                    // `outbound_ready_at`.
                    let now = self.now_ms();
                    if let Some(b) = state
                        .links
                        .get_mut(&key.daemon)
                        .and_then(|link| link.bandwidth.as_mut())
                    {
                        b.outbound.charge(len, now);
                    }
                    return;
                }
                Some(_) => {}
            }
            let out = state.out.remove(&slot).expect("just found");
            let dropped = state.routes.close(key);
            state.ended.insert(key.clone());
            let tail = dropped.map_or_else(Vec::new, |d| {
                end_tail(&d, &out, StreamEndReason::SlowConsumer)
            });
            (out, tail, state.links.get(&key.daemon).cloned())
        };
        end_slow(slow.0, slow.1, slow.2, link_conn);
    }

    /// A frame from `daemon`'s link on `link_conn`, carrying `req` if it is a final answer: hand
    /// `inner` (one inner frame payload) to the client. An empty `inner` is the daemon ending the
    /// conn. A full route queue ends the route as `slow-consumer`, telling the daemon to close it.
    pub fn from_daemon(
        &self,
        daemon: &WireDaemonId,
        link_conn: u64,
        seq: u64,
        req: Option<u64>,
        inner: &[u8],
    ) {
        enum Next {
            Nothing,
            Ended(RouteOut, Vec<Bytes>),
            Slow(RouteOut, Vec<Bytes>, Option<LinkOut>),
        }
        let next = {
            let mut guard = self.lock();
            let state = &mut *guard;
            match state.routes.client_of(daemon, link_conn).cloned() {
                None => Next::Nothing,
                Some(key) => {
                    let slot = (daemon.clone(), link_conn);
                    let duplicate = state
                        .out
                        .get_mut(&slot)
                        .is_some_and(|out| out.receiver.accept(seq) == Accept::Duplicate);
                    if duplicate {
                        // A replay's frame this route already has (#1730).
                        Next::Nothing
                    } else if inner.is_empty() {
                        let dropped = state.routes.close(&key);
                        match (dropped, state.out.remove(&slot)) {
                            (Some(dropped), Some(out)) => {
                                let tail = end_tail(&dropped, &out, StreamEndReason::Closed);
                                Next::Ended(out, tail)
                            }
                            _ => Next::Nothing,
                        }
                    } else if let Some(out) = state.out.get_mut(&slot) {
                        let client_seq = out.seq + 1;
                        let header = RoutedHeader {
                            target: Some(daemon.clone()),
                            conn: key.conn,
                            seq: Sequence(client_seq),
                            req,
                        };
                        let payload = Bytes::from(client_form(&header, inner, out.json));
                        // The daemon's own seq tells a replayed frame from a live one.
                        let replayed = seq <= out.replay_end;
                        if (replayed || live_waiting(out) < ROUTE_QUEUE as u64)
                            && queue_frame(out, payload, replayed)
                        {
                            // Answered only once the frame is queued: a frame that never was
                            // leaves its request pending, so it is reported `unknown`.
                            out.seq = client_seq;
                            if let Some(req) = req {
                                state.routes.answered(daemon, link_conn, req);
                            }
                            Next::Nothing
                        } else {
                            // Full (or the pump ended): this route alone is too slow.
                            let out = state.out.remove(&slot).expect("just found");
                            let dropped = state.routes.close(&key);
                            state.ended.insert(key.clone());
                            let tail = dropped.map_or_else(Vec::new, |d| {
                                end_tail(&d, &out, StreamEndReason::SlowConsumer)
                            });
                            Next::Slow(out, tail, state.links.get(daemon).cloned())
                        }
                    } else {
                        Next::Nothing
                    }
                }
            }
        };
        match next {
            Next::Nothing => {}
            Next::Ended(out, tail) => finish(out, tail),
            Next::Slow(out, tail, link) => end_slow(out, tail, link, link_conn),
        }
    }

    /// Send the client a frame that is not on a route (a refusal, an answer of the orchestrator's
    /// own). Delivered in the background when the writer is full.
    pub fn to_client(&self, client: ClientId, payload: Bytes) {
        let tx = self.lock().clients.get(&client).cloned();
        if let Some(tx) = tx {
            if let Err(mpsc::error::TrySendError::Full(payload)) = tx.try_send(payload) {
                tokio::spawn(async move {
                    let _ = tx.send(payload).await;
                });
            }
        }
    }

    /// How many routes are open (tests).
    pub fn route_count(&self) -> usize {
        self.lock().routes.len()
    }
}

/// The frames that close a dropped route: `OutcomeUnknown` for each request still pending, then
/// `StreamEnded` with `reason`. Numbered on from what the route already sent.
fn end_tail(dropped: &DroppedRoute, out: &RouteOut, reason: StreamEndReason) -> Vec<Bytes> {
    let mut seq = out.seq;
    let mut tail = Vec::new();
    for req in &dropped.pending {
        seq += 1;
        tail.push(frame_for(
            &dropped.key,
            out.json,
            seq,
            Some(*req),
            &DaemonMsg::OutcomeUnknown { req: *req },
        ));
    }
    tail.push(frame_for(
        &dropped.key,
        out.json,
        seq + 1,
        None,
        &DaemonMsg::StreamEnded { reason },
    ));
    tail
}

/// The payload a client gets for `inner` from the daemon, in the form it speaks.
fn client_form(header: &RoutedHeader, inner: &[u8], json: bool) -> Vec<u8> {
    if json {
        if let Some(body) = control_body(inner) {
            if let Ok(msg) = serde_json::from_slice::<serde_json::Value>(body) {
                if let Ok(payload) = encode_json_payload(header, &msg) {
                    return payload;
                }
            }
        }
    }
    encode_opaque_payload(header, inner)
}

/// Close the link of every daemon revoked on this replica or, through the 2 s poll, on another
/// (#1729 FR-014, SC-003): the link's loop closes its transport as on a reset, its record turns
/// `offline`, and the daemon's next connect is refused as revoked. Ends with the orchestrator.
pub fn watch_revocations(
    shared: std::sync::Weak<crate::platform::runtime::Shared>,
    mut revoked: broadcast::Receiver<Revoked>,
) {
    tokio::spawn(async move {
        loop {
            let event = match revoked.recv().await {
                Ok(event) => event,
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    tracing::warn!(missed, "revocations missed by the link watch");
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            };
            let Some(shared) = shared.upgrade() else {
                return;
            };
            if shared.hub().reset_link(&event.daemon_id) {
                tracing::info!(daemon = %event.daemon_id, "revoked daemon's link closed");
            }
        }
    });
}

/// A frame of the orchestrator's own for a route, in the form its client speaks.
pub fn frame_for(
    key: &ClientKey,
    json: bool,
    seq: u64,
    req: Option<u64>,
    msg: &DaemonMsg,
) -> Bytes {
    let header = RoutedHeader {
        target: Some(key.daemon.clone()),
        conn: key.conn,
        seq: Sequence(seq),
        req,
    };
    let payload = if json {
        encode_json_payload(&header, msg).expect("a message encodes")
    } else {
        encode_opaque_payload(&header, &control_payload(msg).expect("a message encodes"))
    };
    Bytes::from(payload)
}

/// A frame for the orchestrator's own conversation with a client: no target.
pub fn orchestrator_frame(
    conn: ConnectionId,
    seq: u64,
    req: Option<u64>,
    json: bool,
    msg: &DaemonMsg,
) -> Bytes {
    let header = RoutedHeader {
        target: None,
        conn,
        seq: Sequence(seq),
        req,
    };
    let payload = if json {
        encode_json_payload(&header, msg).expect("a message encodes")
    } else {
        encode_opaque_payload(&header, &control_payload(msg).expect("a message encodes"))
    };
    Bytes::from(payload)
}

/// Live frames waiting toward the route's client: those queued after the last replayed one and
/// not yet drained. The queue is in order, so the replay drains first.
fn live_waiting(out: &RouteOut) -> u64 {
    let drained = out.drained.load(Ordering::Acquire).max(out.replay_mark);
    out.queued.saturating_sub(drained)
}

/// Queue `frame` toward the route's client; a `replayed` one moves the replay mark past it.
fn queue_frame(out: &mut RouteOut, frame: Bytes, replayed: bool) -> bool {
    if out.queue.send(frame).is_err() {
        return false;
    }
    out.queued += 1;
    if replayed {
        out.replay_mark = out.queued;
    }
    true
}

/// Pump a route's queue into its client's writer, counting each frame handed over.
async fn pump(
    mut rx: mpsc::UnboundedReceiver<Bytes>,
    client: mpsc::Sender<Bytes>,
    drained: Arc<AtomicU64>,
) {
    while let Some(frame) = rx.recv().await {
        let sent = client.send(frame).await.is_ok();
        drained.fetch_add(1, Ordering::AcqRel);
        if !sent {
            break;
        }
    }
}

/// End a route in order: the `tail` frames queue behind what is already waiting, and the pump
/// ends by itself when the queue closes. Nothing already queued is dropped.
fn finish(mut out: RouteOut, tail: Vec<Bytes>) {
    out.forwarder.abort();
    for frame in tail {
        if !queue_frame(&mut out, frame, false) {
            break;
        }
    }
}

/// End a route the orchestrator ends (too slow, refused): tell the client, and tell the daemon's
/// link, when there is one, to end the conn.
fn end_slow(out: RouteOut, tail: Vec<Bytes>, link: Option<LinkOut>, link_conn: u64) {
    finish(out, tail);
    if let Some(link) = link {
        let payload = close_frame(link_conn);
        if let Err(mpsc::error::TrySendError::Full(payload)) = link.tx.try_send(payload) {
            tokio::spawn(async move {
                let _ = link.tx.send(payload).await;
            });
        }
    }
}

/// A client frame toward the daemon, numbered `seq` in its route's stream (#1730): the routed
/// header is rewritten, the inner frame kept as it is.
fn restamp(seq: u64, frame: &Bytes) -> Bytes {
    let Ok(routed) = decode_routed_payload(frame) else {
        return frame.clone();
    };
    let RoutedBody::Opaque(inner) = routed.body else {
        return frame.clone();
    };
    let header = RoutedHeader {
        seq: Sequence(seq),
        ..routed.header
    };
    Bytes::from(encode_opaque_payload(&header, inner))
}

/// The frame that tells a daemon's link to end `link_conn`: an opaque frame with an empty inner
/// part.
fn close_frame(link_conn: u64) -> Bytes {
    let header = RoutedHeader {
        target: None,
        conn: ConnectionId(link_conn),
        seq: Sequence(0),
        req: None,
    };
    Bytes::from(encode_opaque_payload(&header, &[]))
}

/// Queue the end of `link_conn` behind what the route already sent toward its daemon. The
/// forwarder ends once the queue, now without its sender, is drained.
fn close_in_order(to_link: &mpsc::Sender<Bytes>, link_conn: u64) {
    let frame = close_frame(link_conn);
    if let Err(mpsc::error::TrySendError::Full(frame)) = to_link.try_send(frame) {
        let to_link = to_link.clone();
        tokio::spawn(async move {
            let _ = to_link.send(frame).await;
        });
    }
}
