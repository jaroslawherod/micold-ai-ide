//! FR-004, US2 scenarios 2 and 4: streams reach every attached client in order, none lost.

use std::sync::Arc;

use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg, SessionProcess};
use micold_daemon::platform::state::DaemonState;

use crate::support::{within, Orchestrator};
use crate::{shell_catalog, Client, Daemon};

#[tokio::test]
async fn frames_arrive_in_the_order_they_were_sent_none_lost() {
    let orchestrator = Orchestrator::start().await;
    let _daemon = Daemon::start(&orchestrator, "alpha").await;
    let mut client = Client::connect(&orchestrator).await;
    client.open("alpha", 1, "ordered").await;
    for nonce in 1..=300 {
        client.send("alpha", 1, &ClientMsg::Ping { nonce }).await;
    }
    for nonce in 1..=300 {
        match client.next_msg("alpha", 1).await {
            DaemonMsg::Pong { nonce: got } => assert_eq!(got, nonce),
            other => panic!("expected Pong {nonce}, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_terminal_stream_arrives_through_the_relay() {
    let orchestrator = Orchestrator::start().await;
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let (catalog, session) = shell_catalog(project.path(), store.path());
    let state = Arc::new(DaemonState::new(catalog));
    let daemon = Daemon::link_state(&orchestrator, "alpha", Arc::clone(&state));
    daemon.listed_online(&orchestrator).await;
    let mut client = Client::connect(&orchestrator).await;
    client.open("alpha", 1, "viewer").await;

    client
        .send(
            "alpha",
            1,
            &ClientMsg::SessionStart {
                session,
                allow_additional_session: false,
            },
        )
        .await;
    within("the session runs", async {
        while state.primary_pty(session).is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await;
    client
        .send(
            "alpha",
            1,
            &ClientMsg::TerminalLogOpen {
                session,
                process: SessionProcess::Primary,
                from: None,
            },
        )
        .await;
    within("the terminal's output", async {
        while !matches!(
            client.next_msg("alpha", 1).await,
            DaemonMsg::TerminalLogBytes { .. }
        ) {}
    })
    .await;
    for pty in state.remove_session(session) {
        let _ = pty.kill();
    }
}
