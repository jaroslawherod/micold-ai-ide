//! #1742 M4 (T038, US3.2, SC-004): when the orchestrator drains, a daemon link over TLS is closed
//! with code 1012 (the daemon redials at once), whether it is linked or has said nothing yet, and
//! a daemon whose link was closed that way reports "not linked", never a TLS failure.

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt as _;
use micold_core::fleet::dial::LinkStatus;
use micold_daemon::fleet::carrier::ws_stream::CLOSE_GOING_AWAY;
use micold_daemon::fleet::orchestrator_link::dial::{attempt_on, Handshake};
use micold_daemon::fleet::orchestrator_link::{announcement, tls};
use micold_orchestrator::platform::shutdown::Shutdown;

use crate::support::{record_when, WITHIN};
use crate::tls_support::*;

fn target(port: u16, pki: &Pki, pair: &Pair) -> tls::TlsTarget {
    tls::TlsTarget {
        host: "localhost".to_owned(),
        port,
        ca_file: pki.ca_file.clone(),
        cert_file: pair.cert.clone(),
        key_file: pair.key.clone(),
        enroll_url: None,
    }
}

/// Real links closed with 1012: the dialing side reads the code of the orchestrator's Close.
#[tokio::test(flavor = "multi_thread")]
async fn a_linked_and_a_silent_tls_link_are_closed_1012_when_the_orchestrator_drains() {
    let pki = Pki::new();
    let server = pki.server("server");
    let shutdown = Shutdown::with_deadline(Duration::from_secs(60), || {});
    let (orchestrator, addr) = tls_orchestrator_draining(
        free_port(),
        &server,
        &pki.ca_file,
        Arc::new(Revoked::default()),
        shutdown.clone(),
    )
    .await;
    // One link all the way up, one that dialed and said nothing.
    let pair = pki.daemon("alpha", "alpha");
    let config = daemon_config("alpha", addr.port(), &pki.ca_file, &pair);
    let linked = tls::dial_tls_ws(&target(addr.port(), &pki, &pair))
        .await
        .expect("dials");
    let linked_close = linked.peer_close();
    let Handshake::Linked(mut framed) = attempt_on(linked, &announcement(&config), None, true)
        .await
        .expect("the handshake runs")
    else {
        panic!("the link is not accepted");
    };
    record_when(&orchestrator, "alpha", |r| r["health"] == "online").await;
    let other = pki.daemon("beta", "beta");
    let silent = tls::dial_tls_ws(&target(addr.port(), &pki, &other))
        .await
        .expect("dials");
    let silent_close = silent.peer_close();
    let mut silent = silent;

    shutdown.trigger();
    let ended = tokio::time::timeout(WITHIN, async {
        while framed.next().await.is_some_and(|frame| frame.is_ok()) {}
        let mut rest = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut silent, &mut rest).await
    })
    .await;
    assert!(ended.is_ok(), "the links stayed open after the signal");
    assert_eq!(linked_close.code(), Some(CLOSE_GOING_AWAY));
    assert_eq!(silent_close.code(), Some(CLOSE_GOING_AWAY));
    shutdown.wait_for_tasks().await;
    shutdown.finished();
}

/// A real daemon linked over TLS when the orchestrator drains reports "not linked", not a failure.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_whose_link_was_closed_1012_is_not_linked_and_not_failed() {
    let pki = Pki::new();
    let server = pki.server("server");
    let shutdown = Shutdown::with_deadline(Duration::from_secs(60), || {});
    let (_orchestrator, addr) = tls_orchestrator_draining(
        free_port(),
        &server,
        &pki.ca_file,
        Arc::new(Revoked::default()),
        shutdown.clone(),
    )
    .await;
    let pair = pki.daemon("alpha", "alpha");
    let daemon = TlsDaemon::start(&daemon_config("alpha", addr.port(), &pki.ca_file, &pair));
    daemon.linked().await;
    shutdown.trigger();
    let status = daemon
        .status_when(WITHIN, |status| *status != LinkStatus::Linked)
        .await;
    assert_eq!(status, LinkStatus::NotLinked);
    // And it stays that: the orchestrator accepts nobody now, and the daemon does not call it a
    // TLS failure or a refusal while it redials.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let later = daemon.link.status();
    assert!(
        matches!(later, LinkStatus::NotLinked | LinkStatus::Linking),
        "{later:?}"
    );
    shutdown.finished();
}
