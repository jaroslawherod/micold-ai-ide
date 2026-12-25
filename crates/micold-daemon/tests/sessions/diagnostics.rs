//! Phase 10 (T080) — the diagnostics RPC surface end to end (FR-043–046).
//!
//! Drives `LogLocationRequest` / `RecentErrorsRequest` / `SetLogLevel` over an in-memory socket
//! against a `DaemonState` seeded with a test diagnostics handle, asserting each reply and that an
//! invalid log directive is refused specifically rather than silently accepted.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, ErrorKind, LogEntry, LogSink,
};
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::logging::Logging;
use micold_daemon::platform::state::DaemonState;

use crate::conn;
use conn::{connect, Client};

async fn next_control(client: &mut Client) -> DaemonMsg {
    loop {
        match client.next().await.unwrap().unwrap() {
            Frame::Control(DaemonMsg::CatalogChanged { .. }) => continue,
            Frame::Control(msg) => return msg,
            Frame::Grid(_) | Frame::Routed(_) => continue,
        }
    }
}

#[tokio::test]
async fn diagnostics_rpcs_serve_location_recent_errors_and_level() {
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    let logging = Logging::in_memory();
    // Seed a couple of recent errors so RecentErrors returns real content.
    for i in 0..3 {
        logging.push_error_for_test(LogEntry {
            timestamp_secs: 100 + i,
            level: "ERROR".into(),
            target: "micold_daemon".into(),
            message: format!("boom {i}"),
        });
    }
    state.set_diagnostics(logging);
    let mut client = connect(&state).await;

    // LogLocation reports the active sink (Stderr for the in-memory handle) and no file path.
    client
        .send(Frame::Control(ClientMsg::LogLocationRequest { req: 1 }))
        .await
        .unwrap();
    match next_control(&mut client).await {
        DaemonMsg::LogLocation { req, path, sink } => {
            assert_eq!(req, 1);
            assert_eq!(path, None);
            assert_eq!(sink, LogSink::Stderr);
        }
        other => panic!("expected LogLocation, got {other:?}"),
    }

    // RecentErrors returns the seeded entries, newest last, capped at the requested limit.
    client
        .send(Frame::Control(ClientMsg::RecentErrorsRequest {
            req: 2,
            limit: 2,
        }))
        .await
        .unwrap();
    match next_control(&mut client).await {
        DaemonMsg::RecentErrors { req, entries } => {
            assert_eq!(req, 2);
            assert_eq!(entries.len(), 2, "limit is honoured");
            assert_eq!(entries.last().unwrap().message, "boom 2", "newest last");
        }
        other => panic!("expected RecentErrors, got {other:?}"),
    }

    // A valid level change is acknowledged.
    client
        .send(Frame::Control(ClientMsg::SetLogLevel {
            req: 3,
            directives: "debug".into(),
        }))
        .await
        .unwrap();
    match next_control(&mut client).await {
        DaemonMsg::OperationOk { req, .. } => assert_eq!(req, 3),
        other => panic!("expected OperationOk, got {other:?}"),
    }

    // An invalid directive is refused specifically (InvalidInput), never silently accepted.
    client
        .send(Frame::Control(ClientMsg::SetLogLevel {
            req: 4,
            directives: "not a=valid=filter===".into(),
        }))
        .await
        .unwrap();
    match next_control(&mut client).await {
        DaemonMsg::OperationError { req, kind, .. } => {
            assert_eq!(req, 4);
            assert_eq!(kind, ErrorKind::InvalidInput);
        }
        other => panic!("expected OperationError, got {other:?}"),
    }
}

#[tokio::test]
async fn recent_errors_is_empty_when_diagnostics_are_unset() {
    // With no diagnostics handle (the ephemeral/test daemon), the RPC still answers — with an empty
    // list and the default sink — rather than hanging or erroring.
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    let mut client = connect(&state).await;

    client
        .send(Frame::Control(ClientMsg::RecentErrorsRequest {
            req: 1,
            limit: 10,
        }))
        .await
        .unwrap();
    match next_control(&mut client).await {
        DaemonMsg::RecentErrors { req, entries } => {
            assert_eq!(req, 1);
            assert!(entries.is_empty());
        }
        other => panic!("expected RecentErrors, got {other:?}"),
    }
}

/// #1524 T016a: the `config` section is served, and a rejected file is pushed without a request.
#[tokio::test]
async fn the_config_section_is_served_and_a_rejected_file_is_pushed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("daemon.toml");
    let valid = "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n";
    std::fs::write(&file, valid).unwrap();
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    let mut client = connect(&state).await;

    // Without a file the section is absent.
    client
        .send(Frame::Control(ClientMsg::ConfigRequest { req: 7 }))
        .await
        .unwrap();
    match next_control(&mut client).await {
        DaemonMsg::Config { req, status } => assert_eq!((req, status), (7, None)),
        other => panic!("expected Config, got {other:?}"),
    }

    let runtime =
        Arc::new(micold_daemon::platform::config_watch::ConfigRuntime::open(&file).unwrap());
    let pushing = Arc::clone(&state);
    runtime.on_change(Box::new(move |status| {
        pushing.broadcast(DaemonMsg::ConfigChanged {
            status: Some(status.clone()),
        });
    }));
    state.set_config(Arc::clone(&runtime));
    client
        .send(Frame::Control(ClientMsg::ConfigRequest { req: 8 }))
        .await
        .unwrap();
    match next_control(&mut client).await {
        DaemonMsg::Config { req, status } => {
            let status = status.expect("a daemon with a file reports it");
            assert_eq!((req, status.path.as_path()), (8, file.as_path()));
            assert_eq!(status.last_error, None);
        }
        other => panic!("expected Config, got {other:?}"),
    }

    std::fs::write(&file, "schema = 1\n[daemon\n").unwrap();
    runtime.check(std::time::Instant::now());
    match next_control(&mut client).await {
        DaemonMsg::ConfigChanged { status } => {
            assert!(status.unwrap().last_error.is_some());
        }
        other => panic!("expected ConfigChanged, got {other:?}"),
    }
}
