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

use std::time::Duration;

use micold_core::orchestrator::BacklogBound;
use micold_core::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::session::SessionId;

use rig::{read_until, Client, Output, Rig};

/// Every line `1..=n`, once each, in order.
fn all_once(lines: &[u32], n: u32) {
    assert_eq!(
        lines,
        (1..=n).collect::<Vec<_>>(),
        "every line once, in order"
    );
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
#[tokio::test]
async fn a_cut_loses_and_repeats_nothing() {
    let rig = Rig::start(BacklogBound::default()).await;
    let session = rig.emitter(1000, 60);
    let (mut client, mut output) = subscribed(&rig, session).await;
    rig.cut().await;
    rig.restore().await;
    read_until(&mut client, 1, &mut output, |o| o.last() >= 1000).await;
    all_once(&output.lines, 1000);
    assert!(output.gaps.is_empty(), "{:?}", output.gaps);
}

/// US3.2: output past a tiny backlog while the link is down: exactly one gap notice with counts,
/// then the stream goes on live.
#[tokio::test]
async fn an_overflowed_backlog_gives_one_gap_notice_then_live_output() {
    let rig = Rig::start(BacklogBound {
        frames: 4,
        bytes: usize::MAX,
    })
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
#[tokio::test]
async fn a_stream_that_ended_during_the_drop_gives_its_tail_then_its_end_once() {
    let rig = Rig::start(BacklogBound::default()).await;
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
#[tokio::test]
async fn subscribe_and_unsubscribe_while_down_apply_on_resume() {
    let rig = Rig::start(BacklogBound::default()).await;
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
#[tokio::test]
async fn two_clients_each_resume() {
    let rig = Rig::start(BacklogBound::default()).await;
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

/// Edge Cases: an orchestrator that restarted holds no conn; the relinking daemon's parked conns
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
    } = rig;
    let orchestrator = orchestrator.restart().await;
    let rig = Rig {
        orchestrator,
        proxy,
        state,
        link,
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
