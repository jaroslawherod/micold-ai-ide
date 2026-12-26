//! Phase 10 (T080a) — the mandated FR-045 log events are actually emitted.
//!
//! Installs a global in-memory `tracing` subscriber and drives a connection, asserting that its
//! connect and disconnect are logged. The remaining FR-045 sites (startup/shutdown, endpoint bind,
//! session start/exit/restart-attempt/give-up) are placed at their call sites (`server::run`,
//! `state::start_session`, `state::supervise_exited_sessions`) and exercised by the daemon-lifecycle
//! and supervision suites.

#[path = "support/conn.rs"]
mod conn;

use conn::connect_as;
use std::io;
use std::sync::{Arc, Mutex};

use futures_util::SinkExt;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::ClientMsg;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone)]
struct BufWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl<'a> MakeWriter<'a> for BufWriter {
    type Writer = BufWriter;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn connection_lifecycle_events_are_logged_with_reason() {
    let buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let subscriber = tracing_subscriber::fmt()
        .with_writer(BufWriter(buf.clone()))
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("set global subscriber once");

    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));

    let mut client = connect_as(&state, "window-A").await;
    client
        .send(Frame::Control(ClientMsg::Goodbye))
        .await
        .unwrap();
    // Let the server tasks run their disconnect path.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    let logs = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
    for needle in [
        "client attached to daemon", // client connect
        "client disconnected",       // client disconnect
    ] {
        assert!(
            logs.contains(needle),
            "missing mandated log event {needle:?} (FR-045) in:\n{logs}"
        );
    }
}
