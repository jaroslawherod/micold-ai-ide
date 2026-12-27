//! #1730 US1, US2, US4 on the TLS WebSocket carrier: a daemon with `[orchestrator]` and a
//! certificate links to an orchestrator's `[link_listener]` over mTLS; each bad-certificate case
//! is refused before a registry entry exists (SC-004), and the daemon's status names a TLS
//! failure's reason (FR-011). Certificates come from a test CA issuing #1729's profile.
// unix-only: the routed session is an `sh` loop on a PTY.
#![cfg(unix)]

#[path = "../orchestrator/support.rs"]
mod support;

#[path = "../support/linked_daemon.rs"]
mod linked_daemon;

#[allow(dead_code)]
#[path = "../orchestrator_resume/rig.rs"]
mod rig;

mod returning;
mod shutdown;
mod tls_support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::announce::RefuseReason;
use micold_core::fleet::dial::{LinkStatus, TlsFailure};
use micold_core::sessions::session::SessionId;
use micold_daemon::fleet::orchestrator_link::announcement;
use micold_daemon::sessions::supervisor::PtySession;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use support::{record_when, Orchestrator, WITHIN};
use tls_support::*;

/// Nothing is listed for `id` (SC-004: no registry entry).
async fn not_listed(orchestrator: &Orchestrator, id: &str) {
    let daemons = orchestrator.daemons().await;
    assert!(
        daemons.iter().all(|d| d["id"] != id),
        "{id} has a registry entry: {daemons:?}"
    );
}

/// A rig: CA, server certificate for localhost, an orchestrator listening on a free port.
struct Setup {
    pki: Pki,
    orchestrator: Orchestrator,
    port: u16,
    revoked: Arc<Revoked>,
}

async fn setup() -> Setup {
    let pki = Pki::new();
    let server = pki.server("server");
    let revoked = Arc::new(Revoked::default());
    let (orchestrator, addr) =
        tls_orchestrator(free_port(), &server, &pki.ca_file, Arc::clone(&revoked)).await;
    Setup {
        pki,
        orchestrator,
        port: addr.port(),
        revoked,
    }
}

impl Setup {
    fn daemon(&self, id: &str, pair: &Pair) -> TlsDaemon {
        TlsDaemon::start(&daemon_config(id, self.port, &self.pki.ca_file, pair))
    }
}

// ---- SC-001 ----

/// The address this host reaches the network from, never loopback: a connected UDP socket sends
/// nothing, it only makes the kernel pick the route's source address.
fn non_loopback_address() -> Option<std::net::IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// SC-001: an orchestrator listening on a host address (nothing on loopback) is linked over mTLS
/// by a daemon dialling that address, and lists it `online` under its certificate's id.
#[tokio::test(flavor = "multi_thread")]
async fn sc001_a_daemon_links_over_a_non_loopback_address() {
    let Some(ip) = non_loopback_address() else {
        eprintln!("skipped: this host has no non-loopback address with a route");
        return;
    };
    let pki = Pki::new();
    let server = pki.server_at("server", &ip.to_string(), unix_now());
    let (orchestrator, addr) = tls_orchestrator(
        std::net::SocketAddr::new(ip, 0),
        &server,
        &pki.ca_file,
        Arc::new(Revoked::default()),
    )
    .await;
    assert_eq!(addr.ip(), ip, "the listener is on the host address");
    let pair = pki.daemon("alpha", "alpha");
    let config = daemon_config_at("alpha", &ip.to_string(), addr.port(), &pki.ca_file, &pair);
    let daemon = TlsDaemon::start(&config);
    daemon.linked().await;
    let record = record_when(&orchestrator, "alpha", |r| r["health"] == "online").await;
    assert_eq!(record["id"], "alpha");
}

// ---- US1 ----

#[tokio::test(flavor = "multi_thread")]
async fn us1_1_a_daemon_links_over_mtls_and_a_session_is_routed_to_it() {
    let rig = setup().await;
    let pair = rig.pki.daemon("alpha", "alpha");
    let daemon = rig.daemon("alpha", &pair);
    daemon.linked().await;
    record_when(&rig.orchestrator, "alpha", |r| r["health"] == "online").await;
    assert_eq!(
        daemon.link.state().report().carrier.as_deref(),
        Some("tls-websocket")
    );

    // A session on the daemon, read by a client of the orchestrator over the routed link.
    let session = SessionId::new();
    let mut cmd = portable_pty::CommandBuilder::new("sh");
    cmd.arg("-c");
    cmd.arg("echo L1; sleep 30");
    daemon
        .state
        .register_session(PtySession::spawn(session, cmd, 200, None).expect("sh spawns"));
    let mut client = rig::Client::connect(&rig.orchestrator).await;
    client.open(1).await;
    client.subscribe(1, session).await;
    let mut output = rig::Output::default();
    rig::read_until(&mut client, 1, &mut output, |o| o.last() >= 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn us1_2_an_announced_id_other_than_the_certificates_is_refused_naming_both() {
    let rig = setup().await;
    let pair = rig.pki.daemon("alpha", "alpha");
    let daemon = rig.daemon("beta", &pair);
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::Refused(_)))
        .await;
    assert_eq!(status, LinkStatus::Refused(RefuseReason::IdentityMismatch));
    let detail = daemon.link.state().detail;
    assert!(
        detail.contains("alpha") && detail.contains("beta"),
        "{detail}"
    );
    not_listed(&rig.orchestrator, "beta").await;
    not_listed(&rig.orchestrator, "alpha").await;
}

/// The daemon's status for a server certificate that fails, and the reason its report carries.
async fn server_failure(rig: &Setup, ca: &std::path::Path) -> (LinkStatus, Option<String>) {
    let pair = rig.pki.daemon("alpha", "alpha");
    let daemon = TlsDaemon::start(&daemon_config("alpha", rig.port, ca, &pair));
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::TlsFailed(_)))
        .await;
    not_listed(&rig.orchestrator, "alpha").await;
    (status, daemon.link.state().report().reason)
}

#[tokio::test(flavor = "multi_thread")]
async fn us1_3_a_server_certificate_of_another_ca_is_an_unknown_ca_failure() {
    let rig = setup().await;
    let other = Pki::new();
    let (status, reason) = server_failure(&rig, &other.ca_file).await;
    assert_eq!(status, LinkStatus::TlsFailed(TlsFailure::UnknownCa));
    assert_eq!(reason.as_deref(), Some("unknown-ca"));
}

#[tokio::test(flavor = "multi_thread")]
async fn us1_3_an_expired_or_misnamed_server_certificate_is_reported_by_reason() {
    let pki = Pki::new();
    let revoked = Arc::new(Revoked::default());
    for (server, failure) in [
        (
            pki.server_at("old", "localhost", unix_now() - 10 * 24 * 3600),
            TlsFailure::Expired,
        ),
        (
            pki.server_at("misnamed", "other.example", unix_now()),
            TlsFailure::HostnameMismatch,
        ),
    ] {
        let (orchestrator, addr) =
            tls_orchestrator(free_port(), &server, &pki.ca_file, Arc::clone(&revoked)).await;
        let pair = pki.daemon("alpha", "alpha");
        let daemon = TlsDaemon::start(&daemon_config("alpha", addr.port(), &pki.ca_file, &pair));
        let status = daemon
            .status_when(WITHIN, |s| matches!(s, LinkStatus::TlsFailed(_)))
            .await;
        assert_eq!(status, LinkStatus::TlsFailed(failure.clone()));
        assert_eq!(
            daemon.link.state().report().reason.as_deref(),
            Some(failure.word())
        );
        not_listed(&orchestrator, "alpha").await;
        daemon.link.abort();
    }
}

// ---- US2, SC-004: one test per case ----

#[tokio::test(flavor = "multi_thread")]
async fn sc004_no_client_certificate_fails_the_handshake_before_any_link_byte() {
    let rig = setup().await;
    let roots = micold_daemon::fleet::carrier::tls_files::read_roots(&rig.pki.ca_file).unwrap();
    let config = rustls::ClientConfig::builder_with_provider(
        micold_daemon::fleet::carrier::tls_files::ring_provider(),
    )
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", rig.port))
        .await
        .unwrap();
    let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
    // TLS 1.3 completes the client side first; the refusal arrives on the first read.
    let refused = match tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
    {
        Err(_) => true,
        Ok(mut tls) => {
            let _ = tls.write_all(b"GET /link HTTP/1.1\r\n\r\n").await;
            let mut buf = [0_u8; 64];
            !matches!(tls.read(&mut buf).await, Ok(n) if n > 0)
        }
    };
    assert!(refused, "a peer without a certificate read a byte");
    not_listed(&rig.orchestrator, "alpha").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sc004_a_client_certificate_of_another_ca_is_refused() {
    let rig = setup().await;
    let other = Pki::new();
    let pair = other.daemon("alpha", "alpha");
    let daemon = rig.daemon("alpha", &pair);
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::TlsFailed(_)))
        .await;
    // The orchestrator's alert for a certificate its CA did not sign reaches the daemon as TLS's
    // own words; there is no `UnknownCa` for it (that names the server's certificate).
    assert!(
        matches!(&status, LinkStatus::TlsFailed(TlsFailure::Other(why)) if why.contains("DecryptError")),
        "{status:?}"
    );
    not_listed(&rig.orchestrator, "alpha").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sc004_an_expired_client_certificate_is_refused() {
    let rig = setup().await;
    let pair = rig.pki.expired_daemon("alpha", "alpha");
    let daemon = rig.daemon("alpha", &pair);
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::TlsFailed(_)))
        .await;
    assert_eq!(status, LinkStatus::TlsFailed(TlsFailure::Expired));
    not_listed(&rig.orchestrator, "alpha").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sc004_a_revoked_serial_is_refused_and_shown_as_revoked() {
    let rig = setup().await;
    let pair = rig.pki.daemon("alpha", "alpha");
    rig.revoked.0.lock().unwrap().push(pair.serial.clone());
    let daemon = rig.daemon("alpha", &pair);
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::TlsFailed(_)))
        .await;
    assert_eq!(status, LinkStatus::TlsFailed(TlsFailure::Revoked));
    let report = daemon.link.state().report();
    assert_eq!(report.reason.as_deref(), Some("revoked"));
    assert!(report.detail.contains(&pair.serial), "{}", report.detail);
    not_listed(&rig.orchestrator, "alpha").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sc004_a_mismatched_announced_id_is_refused() {
    let rig = setup().await;
    let pair = rig.pki.daemon("alpha", "alpha");
    let daemon = rig.daemon("gamma", &pair);
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::Refused(_)))
        .await;
    assert_eq!(status, LinkStatus::Refused(RefuseReason::IdentityMismatch));
    not_listed(&rig.orchestrator, "gamma").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sc004_a_mismatched_announced_tenant_is_refused() {
    let rig = setup().await;
    let pair = rig
        .pki
        .daemon_at("alpha", "alpha", Some("acme"), unix_now());
    let config = daemon_config("alpha", rig.port, &rig.pki.ca_file, &pair);
    let announced = micold_core::fleet::announce::LinkAnnouncement {
        tenant: Some("other".into()),
        ..announcement(&config)
    };
    let daemon = TlsDaemon::announcing(&config, announced);
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::Refused(_)))
        .await;
    assert_eq!(status, LinkStatus::Refused(RefuseReason::TenantMismatch));
    not_listed(&rig.orchestrator, "alpha").await;
}

// ---- US4, FR-010 ----

#[tokio::test(flavor = "multi_thread")]
async fn us4_an_unreachable_orchestrator_backs_off_leaves_sessions_alone_and_relinks_on_return() {
    let pki = Pki::new();
    let addr = free_port();
    let pair = pki.daemon("alpha", "alpha");
    let daemon = TlsDaemon::start(&daemon_config("alpha", addr.port(), &pki.ca_file, &pair));
    let session = SessionId::new();
    let mut cmd = portable_pty::CommandBuilder::new("sh");
    cmd.arg("-c");
    cmd.arg("sleep 60");
    daemon
        .state
        .register_session(PtySession::spawn(session, cmd, 200, None).expect("sh spawns"));
    let live = daemon.state.live_session_count();
    assert!(live >= 1);
    // Unreachable is not a TLS failure: not linked, and the dial retries on the connect backoff.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(daemon.link.status(), LinkStatus::NotLinked);
    assert_eq!(daemon.link.state().report().reason, None);
    assert_eq!(daemon.state.live_session_count(), live);

    let server = pki.server("server");
    let (orchestrator, _) =
        tls_orchestrator(addr, &server, &pki.ca_file, Arc::new(Revoked::default())).await;
    daemon
        .status_when(REDIAL, |s| *s == LinkStatus::Linked)
        .await;
    record_when(&orchestrator, "alpha", |r| r["health"] == "online").await;
    assert_eq!(daemon.state.live_session_count(), live);
}

#[tokio::test(flavor = "multi_thread")]
async fn fr010_a_daemon_certificate_renewed_on_disk_is_used_at_the_next_dial() {
    let rig = setup().await;
    let pair = rig.pki.expired_daemon("alpha", "alpha");
    let daemon = rig.daemon("alpha", &pair);
    daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::TlsFailed(_)))
        .await;
    replace(&pair, &rig.pki.daemon("fresh", "alpha"));
    daemon
        .status_when(REDIAL, |s| *s == LinkStatus::Linked)
        .await;
    record_when(&rig.orchestrator, "alpha", |r| r["health"] == "online").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn fr010_a_server_certificate_replaced_on_disk_is_used_at_the_next_accept() {
    let pki = Pki::new();
    let server = pki.server("server");
    let (orchestrator, addr) = tls_orchestrator(
        free_port(),
        &server,
        &pki.ca_file,
        Arc::new(Revoked::default()),
    )
    .await;
    replace(
        &server,
        &pki.server_at("old", "localhost", unix_now() - 10 * 24 * 3600),
    );
    let pair = pki.daemon("alpha", "alpha");
    let daemon = TlsDaemon::start(&daemon_config("alpha", addr.port(), &pki.ca_file, &pair));
    let status = daemon
        .status_when(WITHIN, |s| matches!(s, LinkStatus::TlsFailed(_)))
        .await;
    assert_eq!(status, LinkStatus::TlsFailed(TlsFailure::Expired));
    not_listed(&orchestrator, "alpha").await;
}
