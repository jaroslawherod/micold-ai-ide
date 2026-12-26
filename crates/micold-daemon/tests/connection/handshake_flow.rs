//! T020 (handshake path) — the daemon accept path speaks the strict handshake end to end.
//!
//! Drives `server::serve_connection` over an in-memory duplex with a real `ClientCodec`: a matching
//! Hello gets a Welcome (then Ping→Pong); a mismatched Hello gets a Refused and a closed connection.

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::{ClientCodec, Frame};
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg, RefusalReason};
use micold_core::platform::protocol::version::{
    BUILD_FINGERPRINT, PACKAGE_VERSION, PROTOCOL_VERSION, SCHEMA_HASH,
};
use tokio_util::codec::Framed;

#[tokio::test]
async fn matching_handshake_gets_welcome_and_pong() {
    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    let state = std::sync::Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    let server = tokio::spawn(micold_daemon::platform::server::serve_connection(
        state, server_io,
    ));
    let mut client = Framed::new(client_io, ClientCodec::new());

    client
        .send(Frame::Control(ClientMsg::Hello {
            protocol_version: PROTOCOL_VERSION,
            schema_hash: SCHEMA_HASH,
            client_build: "test-client".into(),
            client_instance: micold_core::platform::protocol::messages::ClientInstance::current(),
            client_package_version: PACKAGE_VERSION.into(),
            // Feature 027: the host-process placement presents no token, and a fingerprint
            // mismatch is not a refusal there. `BUILD_FINGERPRINT` because these tests compile
            // against the same core as the daemon they drive.
            auth_token: None,
            client_fingerprint: BUILD_FINGERPRINT.into(),
            require_fingerprint_match: false,
        }))
        .await
        .unwrap();

    match client.next().await.unwrap().unwrap() {
        Frame::Control(DaemonMsg::Welcome { .. }) => {}
        other => panic!("expected Welcome, got {other:?}"),
    }

    // Post-handshake Ping is answered with Pong.
    client
        .send(Frame::Control(ClientMsg::Ping { nonce: 99 }))
        .await
        .unwrap();
    assert_eq!(
        client.next().await.unwrap().unwrap(),
        Frame::Control(DaemonMsg::Pong { nonce: 99 })
    );

    client
        .send(Frame::Control(ClientMsg::Goodbye))
        .await
        .unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn mismatched_handshake_is_refused_naming_both_sides() {
    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    let state = std::sync::Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    let server = tokio::spawn(micold_daemon::platform::server::serve_connection(
        state, server_io,
    ));
    let mut client = Framed::new(client_io, ClientCodec::new());

    // A different protocol version must be refused.
    client
        .send(Frame::Control(ClientMsg::Hello {
            protocol_version: PROTOCOL_VERSION + 1,
            schema_hash: SCHEMA_HASH,
            client_build: "stale-client".into(),
            client_instance: micold_core::platform::protocol::messages::ClientInstance::current(),
            client_package_version: PACKAGE_VERSION.into(),
            // Feature 027: the host-process placement presents no token, and a fingerprint
            // mismatch is not a refusal there. `BUILD_FINGERPRINT` because these tests compile
            // against the same core as the daemon they drive.
            auth_token: None,
            client_fingerprint: BUILD_FINGERPRINT.into(),
            require_fingerprint_match: false,
        }))
        .await
        .unwrap();

    match client.next().await.unwrap().unwrap() {
        Frame::Control(DaemonMsg::Refused {
            reason:
                RefusalReason::VersionMismatch {
                    client: c,
                    daemon: d,
                    ..
                },
        }) => {
            assert_eq!(c, PROTOCOL_VERSION + 1);
            assert_eq!(d, PROTOCOL_VERSION);
        }
        other => panic!("expected Refused::VersionMismatch, got {other:?}"),
    }

    // The daemon closes the connection after refusing.
    assert!(
        client.next().await.is_none(),
        "connection must close after refusal"
    );
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn build_mismatch_is_refused_distinctly_when_contract_still_matches() {
    // T093 (convergence F2, FR-022a/SC-009a) — a same-contract `.deb` upgrade must be caught end to
    // end through the real accept path, not only at the pure `handshake::evaluate` unit level
    // (`crates/micold-core/tests/handshake.rs`).
    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    let state = std::sync::Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    let server = tokio::spawn(micold_daemon::platform::server::serve_connection(
        state, server_io,
    ));
    let mut client = Framed::new(client_io, ClientCodec::new());

    // Matching contract, but a package version that differs from this build's own.
    client
        .send(Frame::Control(ClientMsg::Hello {
            protocol_version: PROTOCOL_VERSION,
            schema_hash: SCHEMA_HASH,
            client_build: "micold-ai-ide/0.0.0-stale".into(),
            client_instance: micold_core::platform::protocol::messages::ClientInstance::current(),
            client_package_version: "0.0.0-stale".into(),
            auth_token: None,
            client_fingerprint: BUILD_FINGERPRINT.into(),
            require_fingerprint_match: false,
        }))
        .await
        .unwrap();

    match client.next().await.unwrap().unwrap() {
        Frame::Control(DaemonMsg::Refused {
            reason:
                RefusalReason::BuildMismatch {
                    client_build,
                    daemon_build,
                },
        }) => {
            assert_eq!(client_build, "micold-ai-ide/0.0.0-stale");
            assert_eq!(
                daemon_build,
                micold_daemon::platform::server::daemon_build()
            );
        }
        other => panic!("expected Refused::BuildMismatch, got {other:?}"),
    }

    // Same as a contract mismatch: the daemon closes the connection after refusing.
    assert!(
        client.next().await.is_none(),
        "connection must close after refusal"
    );
    server.await.unwrap().unwrap();
}

/// #1723 FR-006: a routed envelope on a plain connection closes it and delivers nothing; the
/// `Ping` inside is not answered.
#[tokio::test]
async fn a_routed_frame_on_a_plain_connection_closes_it_and_delivers_nothing() {
    use micold_core::platform::protocol::routing::{ConnectionId, RoutedEnvelope, Sequence};

    let state = std::sync::Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    let mut client = crate::conn::connect(&state).await;

    client
        .send(Frame::Routed(RoutedEnvelope {
            target: "local".parse().unwrap(),
            conn: ConnectionId(1),
            seq: Sequence(1),
            msg: ClientMsg::Ping { nonce: 5 },
        }))
        .await
        .unwrap();

    let next = tokio::time::timeout(std::time::Duration::from_secs(10), client.next())
        .await
        .expect("the daemon closes the connection");
    assert!(
        !matches!(next, Some(Ok(Frame::Control(DaemonMsg::Pong { .. })))),
        "the wrapped Ping must not be delivered, got {next:?}"
    );
    assert!(next.is_none() || matches!(next, Some(Err(_))), "{next:?}");
}

/// #2999, contract P4.1: a message this version removed is an unknown one. It ends the connection
/// that sent it, and no other.
#[tokio::test]
async fn a_removed_message_ends_its_own_connection_only() {
    use micold_core::platform::protocol::envelope::{Encoding, Kind};
    use tokio::io::AsyncWriteExt;

    let state = std::sync::Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    let mut other = crate::conn::connect(&state).await;
    let mut old = crate::conn::connect(&state).await;

    let body = br#"{"Attach":{"project":"/repo","force":false}}"#;
    let mut frame = (body.len() as u32 + 4).to_le_bytes().to_vec();
    frame.extend([Encoding::Json as u8, Kind::Control as u8, 0, 0]);
    frame.extend(body);
    old.get_mut().write_all(&frame).await.unwrap();

    let within = std::time::Duration::from_secs(10);
    let next = tokio::time::timeout(within, old.next())
        .await
        .expect("the daemon closes the connection");
    assert!(next.is_none() || matches!(next, Some(Err(_))), "{next:?}");

    other
        .send(Frame::Control(ClientMsg::Ping { nonce: 7 }))
        .await
        .unwrap();
    let answer = tokio::time::timeout(within, other.next()).await.unwrap();
    assert_eq!(
        answer.unwrap().unwrap(),
        Frame::Control(DaemonMsg::Pong { nonce: 7 })
    );
}
