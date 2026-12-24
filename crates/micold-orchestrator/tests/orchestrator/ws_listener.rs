//! #1732 T018: `--api-addr` turns the client API listener on; without it nothing is bound.

use std::ffi::OsString;
use std::time::Duration;

use micold_orchestrator::platform::config::{OrchestratorConfig, SystemDefaults};
use serde_json::json;

use crate::support::within;
use crate::ws_support::Ws;

/// A loopback port nothing listens on now.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Run the orchestrator as `main` would with `extra` arguments, in a temp dir; returns the dir.
fn start(
    extra: &[String],
) -> (
    tempfile::TempDir,
    tokio::task::JoinHandle<std::io::Result<()>>,
) {
    let dir = tempfile::tempdir().unwrap();
    let mut args: Vec<OsString> = vec![
        "--data-dir".into(),
        dir.path().into(),
        "--socket".into(),
        dir.path().join("o.sock").into(),
    ];
    args.extend(extra.iter().map(OsString::from));
    let config = OrchestratorConfig::from_args_env(&args, &|_| None, &SystemDefaults).unwrap();
    (
        dir,
        tokio::spawn(micold_orchestrator::platform::runtime::run(config, None)),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn api_addr_enables_the_listener() {
    let port = free_port();
    let (dir, _task) = start(&[
        format!("--api-addr=127.0.0.1:{port}"),
        "--allow-origin=http://127.0.0.1:8731".into(),
    ]);
    let addr = format!("127.0.0.1:{port}").parse().unwrap();
    // The store is open once the link socket exists; a real orchestrator needs a real token.
    within("the orchestrator serves", async {
        while !dir.path().join("o.sock").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    let token = crate::ws_support::local_sign_in(addr, dir.path(), "http://127.0.0.1:8731").await;
    let mut ws = Ws::connect_with_token(addr, Some("http://127.0.0.1:8731"), &token)
        .await
        .unwrap();
    assert_eq!(ws.ask(json!({"id":1,"type":"ping"})).await["type"], "pong");
    // The static test token is not accepted by a real orchestrator.
    let mut stranger = Ws::connect_unauthenticated(addr, "/api/ws", Some("http://127.0.0.1:8731"))
        .await
        .unwrap();
    stranger.send(json!({"type":"auth","token":"test"})).await;
    assert_eq!(stranger.closed_code().await, Some(4401));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_api_addr_nothing_is_bound() {
    let port = free_port();
    let (dir, task) = start(&[]);
    within("the orchestrator listens", async {
        while !dir.path().join("o.sock").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(!task.is_finished());
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_err());
}
