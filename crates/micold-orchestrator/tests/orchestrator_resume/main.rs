//! #1730 US3, US4.2, Edge Cases: a routed client's streams survive a cut of the daemon's link
//! (Unix carrier). A real orchestrator, a real daemon dialling it through a cut-proxy that stalls
//! the link without closing it, and clients of the orchestrator reading a session that prints
//! numbered lines at 50 lines/s while the link is down.
// unix-only: the sessions are `sh` loops on a PTY.
#![cfg(unix)]

#[path = "../orchestrator/support.rs"]
mod support;

#[path = "../support/linked_daemon.rs"]
mod linked_daemon;

mod rig;

#[path = "../orchestrator_tls/tls_support.rs"]
mod tls_support;

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use micold_core::fleet::resume::{BacklogBound, RESUME_WINDOW};
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::platform::protocol::routing::StreamEndReason;
use micold_core::sessions::session::SessionId;

use rig::{read_until, Carrier, Client, Output, Rig};

/// Every number `1..=n`, once each, in order.
fn all_once(lines: &[u32], n: u32) {
    assert_eq!(
        lines,
        (1..=n).collect::<Vec<_>>(),
        "every item once, in order"
    );
}

/// Run each `$test` on both carriers (T032): the Unix local socket and the mTLS WebSocket, each
/// behind a cut-proxy of its own kind, as a test attributed with `$attr`.
macro_rules! on_both_carriers {
    ($test:ident: $($attr:meta),+) => {
        mod $test {
            use super::*;

            $(#[$attr])+
            async fn unix() {
                super::$test(Carrier::Unix).await;
            }

            $(#[$attr])+
            async fn tls() {
                super::$test(Carrier::Tls).await;
            }
        }
    };
}

/// A client subscribed on conn 1 that has read the first line.
async fn subscribed(rig: &Rig, session: SessionId) -> (Client, Output) {
    let mut client = Client::connect(&rig.orchestrator).await;
    client.open(1).await;
    client.subscribe(1, session).await;
    let mut output = Output::default();
    read_until(&mut client, 1, &mut output, |o| o.last() >= 1).await;
    (client, output)
}

/// US3.1, US4.2: a cut while the session prints; the client, never resubscribing, reads every
/// line printed before, during and after it exactly once, in order, with no gap notice.
async fn a_cut_loses_and_repeats_nothing(carrier: Carrier) {
    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    let session = rig.emitter(1000, 60);
    let (mut client, mut output) = subscribed(&rig, session).await;
    rig.cut().await;
    rig.restore().await;
    read_until(&mut client, 1, &mut output, |o| o.last() >= 1000).await;
    all_once(&output.lines, 1000);
    assert!(output.gaps.is_empty(), "{:?}", output.gaps);
}

/// SC-002's second half: structured events broadcast while the link is down reach the client
/// once each and in order, beside the terminal output.
async fn structured_events_survive_a_cut_once_and_in_order(carrier: Carrier) {
    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    let session = rig.emitter(300, 60);
    let (mut client, mut output) = subscribed(&rig, session).await;
    let events = rig.events(session, 100);
    rig.cut().await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    rig.restore().await;
    read_until(&mut client, 1, &mut output, |o| {
        o.last() >= 300 && o.last_event() >= 100
    })
    .await;
    events.await.unwrap();
    all_once(&output.lines, 300);
    all_once(&output.events, 100);
    assert!(output.gaps.is_empty(), "{:?}", output.gaps);
}

on_both_carriers!(structured_events_survive_a_cut_once_and_in_order: tokio::test(flavor = "multi_thread"));

/// US3.2: output past a tiny backlog while the link is down: exactly one gap notice with counts,
/// then the stream goes on live.
async fn an_overflowed_backlog_gives_one_gap_notice_then_live_output(carrier: Carrier) {
    let rig = Rig::start_on(
        carrier,
        BacklogBound {
            frames: 4,
            bytes: usize::MAX,
        },
    )
    .await;
    let session = rig.emitter(1000, 60);
    let (mut client, mut output) = subscribed(&rig, session).await;
    rig.cut().await;
    rig.restore().await;
    read_until(&mut client, 1, &mut output, |o| o.last() >= 1000).await;
    assert_eq!(output.gaps.len(), 1, "one gap notice: {:?}", output.gaps);
    let DaemonMsg::StreamGap { frames, bytes } = output.gaps[0] else {
        unreachable!()
    };
    assert!(frames.is_some_and(|f| f > 0), "frames counted: {frames:?}");
    assert!(bytes.is_some_and(|b| b > 0), "bytes counted: {bytes:?}");
    // Lines are in order, some missing in the gap.
    assert!(output.lines.windows(2).all(|w| w[0] < w[1]), "in order");
    assert!(output.lines.len() < 1000, "the gap lost lines");
}

/// US3.3: a stream that ended during the drop gives its remaining lines, then its end, once.
async fn a_stream_that_ended_during_the_drop_gives_its_tail_then_its_end_once(carrier: Carrier) {
    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    // About 6 s of output: over before the daemon even notices the cut.
    let session = rig.emitter(300, 0);
    let (mut client, mut output) = subscribed(&rig, session).await;
    rig.cut().await;
    rig.restore().await;
    read_until(&mut client, 1, &mut output, |o| o.ended > 0).await;
    all_once(&output.lines, 300);
    client.quiet_on(1, Duration::from_secs(2)).await;
    assert_eq!(output.ended, 1);
}

/// Edge Cases: a subscribe and an unsubscribe sent while the link is down apply on resume.
async fn subscribe_and_unsubscribe_while_down_apply_on_resume(carrier: Carrier) {
    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    let session = rig.emitter(1000, 60);
    let (mut leaving, _) = subscribed(&rig, session).await;
    let mut joining = Client::connect(&rig.orchestrator).await;
    joining.open(1).await;
    rig.cut().await;
    leaving
        .send(1, &ClientMsg::TerminalLogClose { session })
        .await;
    leaving.send(1, &ClientMsg::Ping { nonce: 7 }).await;
    joining.subscribe(1, session).await;
    rig.restore().await;

    // Both read at once: a client that stops reading is dropped by the orchestrator.
    let mut output = Output::default();
    let joined = read_until(&mut joining, 1, &mut output, |o| o.last() >= 1000);
    let left = async {
        loop {
            if let (1, DaemonMsg::Pong { nonce: 7 }) = leaving.next().await {
                break;
            }
        }
        // After the unsubscribe's answer, no more output for the client that left.
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let (1, msg @ DaemonMsg::TerminalLogBytes { .. }) = leaving.next().await {
                    return msg;
                }
            }
        })
        .await
    };
    let ((), late) = tokio::join!(joined, left);
    all_once(&output.lines, 1000);
    assert!(late.is_err(), "output after the unsubscribe: {late:?}");
}

/// Edge Cases: two clients on the same session each resume from their own position.
async fn two_clients_each_resume(carrier: Carrier) {
    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    let session = rig.emitter(1000, 60);
    let (mut one, mut first) = subscribed(&rig, session).await;
    let (mut two, mut second) = subscribed(&rig, session).await;
    rig.cut().await;
    rig.restore().await;
    tokio::join!(
        read_until(&mut one, 1, &mut first, |o| o.last() >= 1000),
        read_until(&mut two, 1, &mut second, |o| o.last() >= 1000),
    );
    all_once(&first.lines, 1000);
    all_once(&second.lines, 1000);
}

on_both_carriers!(a_cut_loses_and_repeats_nothing: tokio::test(flavor = "multi_thread"));
on_both_carriers!(an_overflowed_backlog_gives_one_gap_notice_then_live_output: tokio::test(flavor = "multi_thread"));
on_both_carriers!(a_stream_that_ended_during_the_drop_gives_its_tail_then_its_end_once: tokio::test(flavor = "multi_thread"));
on_both_carriers!(subscribe_and_unsubscribe_while_down_apply_on_resume: tokio::test(flavor = "multi_thread"));
on_both_carriers!(two_clients_each_resume: tokio::test(flavor = "multi_thread"));

/// Edge Cases: an orchestrator that restarted holds no conn (Unix carrier only: the restart helper
/// rebinds the local socket, not a TLS listener); the relinking daemon's parked conns
/// close (the client is gone with the old orchestrator) and its sessions run on.
#[tokio::test]
async fn an_orchestrator_restart_closes_the_parked_conns() {
    let rig = Rig::start(BacklogBound::default()).await;
    let session = rig.emitter(1000, 60);
    // Kept open: the conn must close because the new orchestrator does not hold it.
    let (_client, _) = subscribed(&rig, session).await;
    let Rig {
        orchestrator,
        proxy,
        state,
        link,
        pki,
    } = rig;
    let orchestrator = orchestrator.restart().await;
    let rig = Rig {
        orchestrator,
        proxy,
        state,
        link,
        pki,
    };
    rig::healed("the parked conn closes after the relink", async {
        while rig.state.client_count() != 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(
        rig.state.live_session(session).is_some(),
        "the session runs on"
    );
    let mut again = Client::connect(&rig.orchestrator).await;
    again.open(1).await;
    again.send(1, &ClientMsg::Ping { nonce: 3 }).await;
    loop {
        if let (1, DaemonMsg::Pong { nonce: 3 }) = again.next().await {
            break;
        }
    }
}

/// SC-003 (T034): a 5-minute outage on `carrier`. The clock is paused, so it costs nothing; the
/// dials that reach the proxy are counted against the capped delay once the backoff has grown, every
/// session runs on and the link is restored.
async fn a_five_minute_outage_ends_no_session_and_dials_no_faster_than_the_cap(carrier: Carrier) {
    /// The backoff's cap (#1725 FR-006); the delay is never shorter.
    const CAP: Duration = Duration::from_secs(15);
    /// Long enough for 1, 2, 4, 8, 15 s to have run, with a stalled dial or two between.
    const GROWN: Duration = Duration::from_secs(120);
    const OUTAGE: Duration = Duration::from_secs(5 * 60);

    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    let session = rig.emitter(10, 3600);
    rig.cut().await;
    tokio::time::sleep(GROWN).await;
    let before = rig.proxy.attempts();
    tokio::time::sleep(OUTAGE - GROWN).await;
    let dials = rig.proxy.attempts() - before;
    let most = ((OUTAGE - GROWN).as_secs() / CAP.as_secs()) as usize + 1;
    assert!(dials >= 1, "the daemon kept dialling through the outage");
    assert!(
        dials <= most,
        "{dials} dials in {:?}: more than one per {CAP:?}",
        OUTAGE - GROWN
    );
    assert!(
        rig.state.live_session(session).is_some(),
        "the session ran through the outage"
    );
    rig.proxy.restore();
    rig.linked_within(Duration::from_secs(180)).await;
    support::record_when(&rig.orchestrator, "alpha", |r| r["health"] == "online").await;
    assert!(
        rig.state.live_session(session).is_some(),
        "the session runs on after the relink"
    );
}

on_both_carriers!(a_five_minute_outage_ends_no_session_and_dials_no_faster_than_the_cap: tokio::test(start_paused = true), ignore = "SC-003: 5-minute outage; run with --include-ignored");

/// T037, FR-008: a cut that outlasts `RESUME_WINDOW` ends the parked route: the client is told the
/// daemon is offline; a relink inside the window resumes it (`a_cut_loses_and_repeats_nothing` and the soak). The
/// clock is paused after the cut, so the 15 minutes cost nothing.
async fn a_parked_route_ends_when_the_resume_window_is_over(carrier: Carrier) {
    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    let mut client = Client::connect(&rig.orchestrator).await;
    client.open(1).await;
    rig.cut().await;
    // Paused only now: TLS work before the cut needs real time to pass.
    tokio::time::pause();
    // The window starts when the orchestrator parks the route, which a real task does; step the
    // paused clock so that task runs between the steps.
    let step = Duration::from_secs(30);
    let mut waited = Duration::ZERO;
    let reason = loop {
        assert!(
            waited <= RESUME_WINDOW + Duration::from_secs(120),
            "the route was still held after the resume window"
        );
        if let Ok((1, DaemonMsg::StreamEnded { reason })) =
            tokio::time::timeout(step, client.next()).await
        {
            break reason;
        }
        waited += step;
    };
    assert!(
        waited + 2 * step >= RESUME_WINDOW,
        "the route ended after {waited:?}, before the resume window"
    );
    assert_eq!(reason, StreamEndReason::DaemonOffline);
}

on_both_carriers!(a_parked_route_ends_when_the_resume_window_is_over: tokio::test);

/// SC-002 (T035): 20 consecutive 60 s cuts on `carrier` with a session emitting 50 lines/s, each
/// read by a client that never resubscribes: every line once, in order, no gap notice. The 60 s are
/// real: the proxy stalls the link for that long. Beside the output, the daemon broadcasts 10
/// structured events/s, which arrive once each and in order too (requests a client sends while the
/// link is down are not events).
async fn twenty_60_s_cuts_lose_and_repeat_nothing(carrier: Carrier) {
    const UP: u8 = 0;
    const DOWN: u8 = 1;
    const HEALED: u8 = 2;
    const RUNS: u32 = 20;
    const CUT: Duration = Duration::from_secs(60);
    /// The heal after the restore, and the read after it, are each bounded by this.
    const HEAL: Duration = Duration::from_secs(120);
    // 50 lines/s for each run's cut, plus the time to heal, with room.
    const LINES: u32 = 50 * 110;
    const EVENTS: u32 = 10 * 110;

    let rig = Rig::start_on(carrier, BacklogBound::default()).await;
    for run in 1..=RUNS {
        let session = rig.emitter(LINES, 5);
        let (mut client, mut output) = subscribed(&rig, session).await;
        let events = rig.events(session, EVENTS);
        // The cut and the restore run beside a client that reads all the while: a client that
        // stops reading is dropped by the orchestrator.
        let phase = AtomicU8::new(UP);
        let driver = async {
            rig.cut().await;
            phase.store(DOWN, Ordering::SeqCst);
            tokio::time::sleep(CUT).await;
            rig.restore().await;
            phase.store(HEALED, Ordering::SeqCst);
        };
        let reader = async {
            let deadline = std::time::Instant::now() + 2 * HEAL;
            while phase.load(Ordering::SeqCst) != HEALED
                || output.last() < LINES
                || output.last_event() < EVENTS
            {
                assert!(
                    output.ended == 0 && std::time::Instant::now() < deadline,
                    "run {run}: the stream stopped at line {}, event {}",
                    output.last(),
                    output.last_event()
                );
                let read = tokio::time::timeout(Duration::from_millis(50), client.next()).await;
                if let Ok((1, msg)) = read {
                    output.take(msg);
                }
            }
        };
        tokio::join!(driver, reader);
        events.await.unwrap();
        all_once(&output.lines, LINES);
        all_once(&output.events, EVENTS);
        assert!(output.gaps.is_empty(), "run {run}: {:?}", output.gaps);
    }
}

on_both_carriers!(twenty_60_s_cuts_lose_and_repeat_nothing: tokio::test(flavor = "multi_thread"), ignore = "SC-002 soak: 20 x 60 s per carrier; run with --include-ignored");
