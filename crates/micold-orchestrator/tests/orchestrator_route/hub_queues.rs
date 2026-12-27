//! FR-004, FR-006, contract §5: a route's queue toward its client never loses a final answer
//! silently. Whatever a full queue drops, or a link drop finds still queued, is either delivered
//! or reported `OutcomeUnknown`; the frames of a route are numbered without a gap. These drive the
//! hub directly so the queue is full at a known frame.

use std::time::Duration;

use bytes::Bytes;
use micold_core::fleet::route::ClientKey;
use micold_core::platform::protocol::messages::DaemonMsg;
use micold_core::platform::protocol::routing::{
    control_body, control_payload, decode_routed_payload, ConnectionId, RoutedBody,
    StreamEndReason, WireDaemonId,
};
use micold_orchestrator::fleet::hub::{Hub, Opened, ROUTE_QUEUE, WRITER_QUEUE};
use tokio::sync::mpsc;

struct Setup {
    hub: Hub,
    daemon: WireDaemonId,
    link_conn: u64,
    client_rx: mpsc::Receiver<Bytes>,
    _link_rx: mpsc::Receiver<Bytes>,
}

/// A route whose client's writer holds one frame and is read by nobody yet.
fn setup() -> Setup {
    let hub = Hub::default();
    let daemon: WireDaemonId = "box".parse().unwrap();
    let (link_tx, link_rx) = mpsc::channel(WRITER_QUEUE);
    hub.register_link(&daemon, link_tx);
    let (writer, client_rx) = mpsc::channel(1);
    let client = hub.register_client(writer);
    let key = ClientKey {
        client,
        daemon: daemon.clone(),
        conn: ConnectionId(1),
    };
    let Some(Opened::Route { link_conn, .. }) = hub.open_route(&key, false) else {
        panic!("the route opens");
    };
    Setup {
        hub,
        daemon,
        link_conn,
        client_rx,
        _link_rx: link_rx,
    }
}

fn answer(setup: &Setup, req: u64) {
    let inner = control_payload(&DaemonMsg::Pong { nonce: req }).unwrap();
    setup
        .hub
        .from_daemon(&setup.daemon, setup.link_conn, req, Some(req), &inner);
}

/// Everything the client's writer receives until the route's `StreamEnded`: `(seq, req, msg)`.
async fn drain(rx: &mut mpsc::Receiver<Bytes>) -> Vec<(u64, Option<u64>, DaemonMsg)> {
    let mut got = Vec::new();
    loop {
        let payload = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("the route ends")
            .expect("the writer stays open");
        let routed = decode_routed_payload(&payload).expect("a routed frame");
        let RoutedBody::Opaque(inner) = routed.body else {
            panic!("opaque expected");
        };
        let msg: DaemonMsg = serde_json::from_slice(control_body(inner).unwrap()).unwrap();
        let ended = matches!(msg, DaemonMsg::StreamEnded { .. });
        got.push((routed.header.seq.0, routed.header.req, msg));
        if ended {
            return got;
        }
    }
}

/// Every request is answered once or reported unknown once, in numbered frames with no gap.
fn assert_accounted(got: &[(u64, Option<u64>, DaemonMsg)], reqs: u64, reason: StreamEndReason) {
    for (index, (seq, _, _)) in got.iter().enumerate() {
        assert_eq!(*seq, index as u64 + 1, "frame {index} is out of sequence");
    }
    let mut seen = std::collections::BTreeSet::new();
    for (_, req, msg) in got {
        if let (Some(req), DaemonMsg::Pong { .. } | DaemonMsg::OutcomeUnknown { .. }) = (req, msg) {
            assert!(seen.insert(*req), "request {req} reported twice");
        }
    }
    assert_eq!(
        seen,
        (1..=reqs).collect(),
        "a request was neither answered nor reported unknown"
    );
    assert_eq!(
        got.last().map(|(_, _, msg)| msg),
        Some(&DaemonMsg::StreamEnded { reason })
    );
}

/// F1: the link drops while the route's queue is full of final answers: they are delivered, and
/// the requests still pending are `unknown`.
#[tokio::test]
async fn a_link_drop_with_a_full_queue_keeps_the_queued_answers() {
    let mut s = setup();
    let reqs = ROUTE_QUEUE as u64 + 2;
    for req in 1..=reqs {
        s.hub.forwarded(&s.daemon, s.link_conn, req);
    }
    // The queue takes ROUTE_QUEUE answers (the pump has not run); the last two stay pending.
    for req in 1..=ROUTE_QUEUE as u64 {
        answer(&s, req);
    }
    s.hub.end_link(&s.daemon);
    let got = drain(&mut s.client_rx).await;
    assert_accounted(&got, reqs, StreamEndReason::DaemonOffline);
}

/// #1730 FR-008: a lost link parks its routes, telling the client nothing; a relink whose daemon
/// no longer holds the conn (it restarted, announcing no streams) ends the route `daemon-offline`,
/// with no `LinkResume` for a daemon that has nothing to resume.
#[tokio::test]
async fn a_lost_link_parks_its_routes_until_a_relink_without_them() {
    let mut s = setup();
    assert!(s.hub.link_lost(&s.daemon, None).is_some());
    assert!(
        tokio::time::timeout(Duration::from_millis(100), s.client_rx.recv())
            .await
            .is_err(),
        "a parked route tells its client nothing"
    );
    let (tx, mut rx) = mpsc::channel(WRITER_QUEUE);
    s.hub.link_up(&s.daemon, tx, &[]);
    assert!(rx.try_recv().is_err(), "nothing to resume, no LinkResume");
    let got = drain(&mut s.client_rx).await;
    assert_eq!(
        got.last().map(|(_, _, msg)| msg),
        Some(&DaemonMsg::StreamEnded {
            reason: StreamEndReason::DaemonOffline
        })
    );
}

/// #1730: a relink's replay longer than the route queue, and the live frames right behind it, do
/// not end a route whose client has not read yet.
#[tokio::test]
async fn a_long_replay_and_the_live_frames_behind_it_fit() {
    let s = setup();
    assert!(s.hub.link_lost(&s.daemon, None).is_some());
    let replay = 4 * ROUTE_QUEUE as u64;
    let position = micold_core::fleet::resume::ConnPosition {
        conn: ConnectionId(s.link_conn),
        oldest_seq: 1,
        next_seq: replay + 1,
        inbound_last: 0,
        ended: false,
    };
    let (tx, _rx) = mpsc::channel(WRITER_QUEUE);
    s.hub.link_up(&s.daemon, tx, &[position]);
    let inner = control_payload(&DaemonMsg::Pong { nonce: 0 }).unwrap();
    for seq in 1..=replay + ROUTE_QUEUE as u64 {
        s.hub.from_daemon(&s.daemon, s.link_conn, seq, None, &inner);
    }
    assert_eq!(s.hub.route_count(), 1, "the route is not ended as too slow");
    s.hub.from_daemon(
        &s.daemon,
        s.link_conn,
        replay + ROUTE_QUEUE as u64 + 1,
        None,
        &inner,
    );
    assert_eq!(
        s.hub.route_count(),
        0,
        "past the queue, live frames still end it"
    );
}

/// F2 and F5: the answer that does not fit is not counted as answered, so it is `unknown`; the
/// route ends `slow-consumer` with the frames before it kept and no gap in the numbering.
#[tokio::test]
async fn a_slow_route_reports_the_dropped_answer_unknown() {
    let mut s = setup();
    let reqs = ROUTE_QUEUE as u64 + 3;
    for req in 1..=reqs {
        s.hub.forwarded(&s.daemon, s.link_conn, req);
    }
    // ROUTE_QUEUE answers fit; the next does not, and the route ends.
    for req in 1..=ROUTE_QUEUE as u64 + 1 {
        answer(&s, req);
    }
    let got = drain(&mut s.client_rx).await;
    assert_accounted(&got, reqs, StreamEndReason::SlowConsumer);
    assert!(
        got.iter().any(|(_, req, msg)| {
            *req == Some(ROUTE_QUEUE as u64 + 1) && matches!(msg, DaemonMsg::OutcomeUnknown { .. })
        }),
        "the dropped answer is reported unknown"
    );
}

/// #1730: a route opened while its daemon's link was parked, then unparked (the silent link
/// answered), is an ordinary route: a later relink of a restarted daemon ends it `daemon-offline`
/// instead of replaying it, which the daemon may have already executed.
#[tokio::test]
async fn a_route_opened_while_parked_is_ordinary_after_unpark() {
    let s = setup();
    assert!(s.hub.link_lost(&s.daemon, None).is_some());
    let (writer, mut rx2) = mpsc::channel(WRITER_QUEUE);
    let client = s.hub.register_client(writer);
    let key = ClientKey {
        client,
        daemon: s.daemon.clone(),
        conn: ConnectionId(1),
    };
    assert!(matches!(
        s.hub.open_route(&key, false),
        Some(Opened::Route { .. })
    ));
    s.hub.unpark(&s.daemon);
    assert!(s.hub.link_lost(&s.daemon, None).is_some());
    let (tx, _link_rx) = mpsc::channel(WRITER_QUEUE);
    s.hub.link_up(&s.daemon, tx, &[]);
    let got = drain(&mut rx2).await;
    assert_eq!(
        got.last().map(|(_, _, msg)| msg),
        Some(&DaemonMsg::StreamEnded {
            reason: StreamEndReason::DaemonOffline
        })
    );
}

/// A refused request on a conn with no route marks nothing: the client's next frame opens a route.
#[tokio::test]
async fn ending_a_route_that_is_not_there_marks_nothing() {
    let s = setup();
    let (writer, _rx) = mpsc::channel(WRITER_QUEUE);
    let client = s.hub.register_client(writer);
    let key = ClientKey {
        client,
        daemon: s.daemon.clone(),
        conn: ConnectionId(7),
    };
    s.hub
        .end_route(&key, Some(1), StreamEndReason::DaemonOffline);
    assert!(matches!(
        s.hub.open_route(&key, false),
        Some(Opened::Route { .. })
    ));
}
