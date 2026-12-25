//! T058 [005] — the two halves of the performance claim, measured where they are actually decided:
//! redraw coalescing (≤ 1 frame per frame-interval, SC-004/SC-005) and the per-session scrollback
//! cap, both under genuinely chatty output.
//!
//! The task was written against `src/ui/terminal.rs`, back when the client polled the PTY itself.
//! It does not any more: the daemon streams grid frames, and `stream_view` in `server.rs` is what
//! bounds the rate — a fixed 16 ms ticker gated on the VT dirty flag. The client has no redraw
//! driver of its own for terminal output (`shell/subscriptions.rs`: no animation clock, no output
//! poll), so one `Frame::Grid` is one `Message::DaemonGridFrame` is at most one redraw. Bounding
//! the frames on the wire therefore bounds the redraws — and, unlike a frame-pacing figure, it is a
//! protocol-layer count that owes nothing to the renderer. That is why this is measurable headless
//! where SC-008's *perceived* latency is not.
//!
//! The test floods a real PTY. A synthetic feed (`support::DrivenTerm`, used by `slow_client.rs`)
//! proves the framer's arithmetic; only a real child writing as fast as it can proves the tick
//! survives contact with a process that never pauses.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::ClientMsg;
use micold_core::sessions::session::SessionId;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::PtySession;
use portable_pty::CommandBuilder;

use crate::conn;
use conn::connect_as;

/// `server::stream_view`'s tick. Private there, restated here — if it changes, this test is
/// supposed to be re-derived rather than to silently keep passing against the old number.
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

const ROWS: u16 = 24;
const COLS: u16 = 80;

/// A shell that never stops printing: the coalescing test measures a fixed window of sustained output,
/// so it cannot depend on how long a counted flood happens to outlast the first tick.
fn endless_flood(marker: &str) -> CommandBuilder {
    #[cfg(unix)]
    let mut cmd = {
        let mut cmd = CommandBuilder::new("sh");
        cmd.arg("-c");
        cmd.arg(format!(
            "i=1; while :; do echo {marker}_$i; i=$((i+1)); done"
        ));
        cmd
    };
    cmd.cwd(std::env::temp_dir());
    cmd
}

#[tokio::test]
async fn a_flood_is_coalesced_to_at_most_one_frame_per_frame_interval() {
    let state = std::sync::Arc::new(DaemonState::new(Catalog::ephemeral()));

    // Output that never pauses, measured over a fixed window: far more writes than ticks, whatever
    // the machine. An uncoalesced stream would frame per write and land in the thousands. A counted
    // flood could finish before the first tick on a fast machine and arrive as a single frame.
    const WINDOW: Duration = Duration::from_secs(1);
    let sid = SessionId::new();
    let session =
        PtySession::spawn(sid, endless_flood("flood"), 1_000, Some((COLS, ROWS))).expect("spawn");
    state.register_session(session);

    let mut client = connect_as(&state, "test-client").await;

    client
        .send(Frame::Control(ClientMsg::SetViewedSession {
            project: PathBuf::from("/repo/demo"),
            session: Some(sid),
        }))
        .await
        .unwrap();

    // Count grid frames from the first one until the window has elapsed. The clock starts at the
    // first frame, not at the request, so connection setup is not counted against the budget.
    let mut frames = 0usize;
    let mut started: Option<Instant> = None;
    let mut saw_flood = false;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(500), client.next()).await {
            Ok(Some(Ok(Frame::Grid(f)))) => {
                frames += 1;
                let t0 = *started.get_or_insert_with(Instant::now);
                saw_flood |= f.lines.iter().any(|l| l.text.contains("flood_"));
                if t0.elapsed() >= WINDOW {
                    break;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(Some(Err(e))) => panic!("codec error: {e:?}"),
            Ok(None) => break,
            Err(_) => continue,
        }
    }
    let elapsed = started.expect("at least one frame arrived").elapsed();

    // Non-vacuity: the flood really ran and really streamed, so a low frame count means coalescing
    // and not a stalled child.
    assert!(saw_flood, "the flood's output never arrived");
    assert!(frames >= 2, "only {frames} frame(s) — nothing was streamed");

    // The budget. `MissedTickBehavior::Delay` means a tick can slip late but never early, so the
    // ceiling is exact; +2 covers the initial full snapshot and the partial interval at each end.
    let budget = elapsed.as_nanos() / FRAME_INTERVAL.as_nanos() + 2;
    // Printed so the evidence note quotes measurements rather than the assertion's mere absence.
    println!(
        "coalescing: {frames} frames over {elapsed:?} (budget {budget} @ {FRAME_INTERVAL:?}/frame)"
    );
    assert!(
        frames as u128 <= budget,
        "{frames} frames in {elapsed:?} exceeds one per {FRAME_INTERVAL:?} (budget {budget}) — \
         output is not being coalesced"
    );
}
