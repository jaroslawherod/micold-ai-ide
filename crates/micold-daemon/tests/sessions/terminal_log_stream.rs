//! #2061 T008 (FR-005, FR-012, research R1/R4): a PTY process's output is served to a connection by
//! `TerminalLogOpen` — from the oldest retained byte, from a mid position, with a gap past the ring,
//! and with a reset for a position of another epoch — then live, each byte once.
// unix-only: drives real PTY processes through `sh`, `head` and `tr`.
#![cfg(unix)]

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, RefusedRequest, SessionProcess, TerminalLogCursor,
};
use micold_core::sessions::session::SessionId;
use micold_core::sessions::terminal_log::TERMINAL_LOG_BYTES;
use micold_daemon::sessions::supervisor::PtySession;
use portable_pty::CommandBuilder;

use crate::conn::{connect, service, Client};

fn sh(script: &str) -> CommandBuilder {
    let mut cmd = CommandBuilder::new("sh");
    cmd.arg("-c");
    cmd.arg(script);
    cmd
}

/// The next `TerminalLog*` or `SessionRequestRefused` message for `session`, within 20 s.
async fn next_log(client: &mut Client, session: SessionId) -> DaemonMsg {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Frame::Control(msg) = client.next().await.expect("stream open").unwrap() {
                match &msg {
                    DaemonMsg::TerminalLogOpened { session: s, .. }
                    | DaemonMsg::TerminalLogBytes { session: s, .. }
                    | DaemonMsg::TerminalLogGap { session: s, .. }
                    | DaemonMsg::TerminalLogReset { session: s, .. }
                    | DaemonMsg::SessionRequestRefused { session: s, .. }
                        if *s == session =>
                    {
                        return msg
                    }
                    _ => {}
                }
            }
        }
    })
    .await
    .expect("a log message in time")
}

async fn open(client: &mut Client, session: SessionId, from: Option<TerminalLogCursor>) {
    client
        .send(Frame::Control(ClientMsg::TerminalLogOpen {
            session,
            process: SessionProcess::Primary,
            from,
        }))
        .await
        .expect("the open is sent");
}

/// Reads `TerminalLogBytes` until `want` bytes arrived; asserts each starts where the last ended.
async fn bytes_from(
    client: &mut Client,
    session: SessionId,
    mut next: u64,
    want: usize,
) -> Vec<u8> {
    let mut got = Vec::new();
    while got.len() < want {
        match next_log(client, session).await {
            DaemonMsg::TerminalLogBytes { pos, bytes, .. } => {
                assert_eq!(pos, next, "contiguous output");
                next += bytes.len() as u64;
                got.extend(bytes);
            }
            other => panic!("expected bytes, got {other:?}"),
        }
    }
    got
}

/// Waits until the process's log holds at least `len` bytes.
async fn logged(pty: &PtySession, len: u64) -> u64 {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let (opening, _) = pty.output_log().open(None);
            let end = opening.replay.from + opening.replay.bytes.len() as u64;
            if end >= len {
                return opening.epoch;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the output is logged in time")
}

#[tokio::test]
async fn the_log_is_served_from_the_start_then_live_each_byte_once() {
    let store = tempfile::tempdir().unwrap();
    let state = service(store.path());
    let session = SessionId::new();
    let pty = state.register_session(
        PtySession::spawn(
            session,
            sh("printf hello; sleep 1; printf world; sleep 30"),
            100,
            None,
        )
        .unwrap(),
    );
    let epoch = logged(&pty, 5).await;
    let mut client = connect(&state).await;
    open(&mut client, session, None).await;
    assert_eq!(
        next_log(&mut client, session).await,
        DaemonMsg::TerminalLogOpened {
            session,
            epoch,
            start: 0,
            pos: 0
        }
    );
    assert_eq!(bytes_from(&mut client, session, 0, 10).await, b"helloworld");
    pty.teardown(Duration::from_secs(2));
}

#[tokio::test]
async fn the_log_is_served_from_a_mid_position() {
    let store = tempfile::tempdir().unwrap();
    let state = service(store.path());
    let session = SessionId::new();
    let pty = state.register_session(
        PtySession::spawn(session, sh("printf hello; sleep 30"), 100, None).unwrap(),
    );
    let epoch = logged(&pty, 5).await;
    let mut client = connect(&state).await;
    open(
        &mut client,
        session,
        Some(TerminalLogCursor { epoch, pos: 2 }),
    )
    .await;
    assert!(matches!(
        next_log(&mut client, session).await,
        DaemonMsg::TerminalLogOpened {
            pos: 2,
            start: 0,
            ..
        }
    ));
    assert_eq!(bytes_from(&mut client, session, 2, 3).await, b"llo");
    pty.teardown(Duration::from_secs(2));
}

#[tokio::test]
async fn a_position_past_the_ring_gets_a_gap_first() {
    let store = tempfile::tempdir().unwrap();
    let state = service(store.path());
    let session = SessionId::new();
    let total = TERMINAL_LOG_BYTES + 100_000;
    let script = format!("head -c {total} /dev/zero | tr '\\0' x; sleep 30");
    let pty = state.register_session(PtySession::spawn(session, sh(&script), 100, None).unwrap());
    let epoch = logged(&pty, total as u64).await;
    let mut client = connect(&state).await;
    open(
        &mut client,
        session,
        Some(TerminalLogCursor { epoch, pos: 0 }),
    )
    .await;
    let DaemonMsg::TerminalLogOpened { start, pos, .. } = next_log(&mut client, session).await
    else {
        panic!("expected the opening");
    };
    assert!(start > 0, "the ring evicted the oldest bytes");
    assert_eq!(pos, start);
    assert_eq!(
        next_log(&mut client, session).await,
        DaemonMsg::TerminalLogGap {
            session,
            epoch,
            from: 0,
            to: start
        }
    );
    let replay = bytes_from(&mut client, session, start, TERMINAL_LOG_BYTES).await;
    assert_eq!(replay.len(), TERMINAL_LOG_BYTES);
    pty.teardown(Duration::from_secs(2));
}

#[tokio::test]
async fn a_position_of_another_epoch_is_reset_to_the_current_one() {
    let store = tempfile::tempdir().unwrap();
    let state = service(store.path());
    let session = SessionId::new();
    // The process before a restart, then the one after it: each has its own epoch.
    let before = PtySession::spawn(session, sh("printf old; sleep 30"), 100, None).unwrap();
    let old_epoch = before.output_log().epoch();
    before.teardown(Duration::from_secs(2));
    drop(before);
    let pty = state.register_session(
        PtySession::spawn(session, sh("printf new; sleep 30"), 100, None).unwrap(),
    );
    let epoch = logged(&pty, 3).await;
    assert!(epoch > old_epoch, "a restart starts a new epoch");
    let mut client = connect(&state).await;
    open(
        &mut client,
        session,
        Some(TerminalLogCursor {
            epoch: old_epoch,
            pos: 3,
        }),
    )
    .await;
    assert!(matches!(
        next_log(&mut client, session).await,
        DaemonMsg::TerminalLogOpened { pos: 0, .. }
    ));
    assert_eq!(
        next_log(&mut client, session).await,
        DaemonMsg::TerminalLogReset {
            session,
            epoch,
            pos: 0
        }
    );
    assert_eq!(bytes_from(&mut client, session, 0, 3).await, b"new");
    pty.teardown(Duration::from_secs(2));
}

#[tokio::test]
async fn a_session_with_no_running_process_is_refused() {
    let store = tempfile::tempdir().unwrap();
    let state = service(store.path());
    let session = SessionId::new();
    let mut client = connect(&state).await;
    open(&mut client, session, None).await;
    assert!(matches!(
        next_log(&mut client, session).await,
        DaemonMsg::SessionRequestRefused {
            request: RefusedRequest::TerminalLog,
            ..
        }
    ));
}
