//! One connection to the orchestrator (contracts/link.md, steps 1 to 3): the preamble, the verdict,
//! `Hello`/`Welcome`, then the post-`Hello` messages until the link ends.

use std::io;
use std::sync::Arc;

use super::provisioning::LinkOutcome;
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use micold_core::access::cert_identity::{check_link_certificate, identity_of};
use micold_core::access::enroll::{EnrollError, EnrollRefusal, EnrollmentService, LinkIdentity};
use micold_core::access::revocation::RevocationSource as _;
use micold_core::fleet::announce::{
    decode_first_frame, refusal_message, FirstFrame, LinkAnnouncement, LinkVerdict, RefuseReason,
    MAX_PREAMBLE_FRAME,
};
use micold_core::fleet::announce::{CertChallenge, CertFrame, CERT_RENEW_CAPABILITY, EDGE_MCP};
use micold_core::fleet::edge::crd::Reason as EdgeReason;
use micold_core::fleet::provisioning::LinkRefusedReason;
use micold_core::fleet::registry::{
    Claim, ClaimFailure, ConfirmRefused, LinkAction, LinkToken, Registry, Snapshot,
};
use micold_core::fleet::resume::RESUME_WINDOW;
use micold_core::platform::metrics::{Channel, Direction, Gauge};
use micold_core::platform::protocol::codec::{raw_frame_codec, DaemonCodec, Frame};
use micold_core::platform::protocol::envelope::{EnvelopeHeader, Kind, HEADER_LEN};
use micold_core::platform::protocol::handshake;
use micold_core::platform::protocol::hashing;
use micold_core::platform::protocol::keepalive::{CHECK_INTERVAL, LIVENESS_DEADLINE};
use micold_core::platform::protocol::messages::{
    CatalogSnapshot, ClientMsg, DaemonMsg, RefusalReason, TaskFlowRef,
};
use micold_core::platform::protocol::routing::{
    control_payload, decode_routed_payload, ConnectionId, RoutedBody, RoutedPayload, WireDaemonId,
};
use micold_core::platform::protocol::version::{MIN_COMPATIBLE_PROTOCOL_VERSION, PROTOCOL_VERSION};
use micold_core::platform::settings::Settings;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio_util::codec::{Framed, LengthDelimitedCodec};

use super::hub::{Hub, WRITER_QUEUE};
use super::{client, query};
use crate::platform::runtime::Shared;
use micold_daemon::platform::server::daemon_build;

fn preamble_codec() -> LengthDelimitedCodec {
    LengthDelimitedCodec::builder()
        .length_field_type::<u32>()
        .little_endian()
        .max_frame_length(MAX_PREAMBLE_FRAME)
        .new_codec()
}

fn invalid(why: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// How long a draining link may take to flush its queue and close its transport.
const DRAIN_CLOSE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Serve one connection of the local socket until it ends. An error closes it and is logged by
/// the caller.
pub async fn serve_connection<S>(shared: Arc<Shared>, stream: S) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_carrier(shared, stream, None).await
}

/// Serve one daemon link of the TLS WebSocket carrier (#1730) whose verified client certificate is
/// `certificate` (DER): only a link announcement is served, and its identity is the certificate's
/// (FR-003, FR-009).
pub async fn serve_tls_connection<S>(
    shared: Arc<Shared>,
    stream: S,
    certificate: Vec<u8>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_carrier(shared, stream, Some(certificate)).await
}

async fn serve_carrier<S>(
    shared: Arc<Shared>,
    stream: S,
    certificate: Option<Vec<u8>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut framed = Framed::new(stream, preamble_codec());
    // A peer that has said nothing when the stop signal arrives is sent away at once: the
    // transport is shut down (1012 over TLS) instead of waiting out the deadline (#1742).
    let first = tokio::select! {
        first = tokio::time::timeout(LIVENESS_DEADLINE, framed.next()) => first
            .map_err(|_| invalid("no preamble within the deadline"))?,
        () = shared.shutdown().links_token().cancelled() => {
            let _ = tokio::time::timeout(DRAIN_CLOSE_TIMEOUT, SinkExt::<Bytes>::close(&mut framed)).await;
            return Ok(());
        }
    };
    let body = match first {
        Some(frame) => frame?,
        None => return Ok(()),
    };
    if let Some(certificate) = certificate {
        // The TLS carrier carries daemon links only: clients and listings use the local socket.
        return match decode_first_frame(&body).map_err(invalid)? {
            FirstFrame::Announcement(announcement) => {
                tls_link(shared, framed, announcement, &certificate).await
            }
            FirstFrame::Query(_) => Err(invalid("the TLS link carrier serves daemon links only")),
        };
    }
    if client::is_client_first_frame(&body) {
        return client::serve(shared, framed, body.freeze()).await;
    }
    match decode_first_frame(&body).map_err(invalid)? {
        FirstFrame::Query(query) => {
            framed
                .send(Bytes::from(query::listing(&shared, query)))
                .await
        }
        FirstFrame::Announcement(announcement) => link(shared, framed, announcement).await,
    }
}

/// The identity and revocation checks of contracts/link-carrier.md, before the registry is claimed:
/// a refusal is logged with the daemon id and serial and written as the verdict.
async fn tls_link<S>(
    shared: Arc<Shared>,
    mut framed: Framed<S, LengthDelimitedCodec>,
    mut announcement: LinkAnnouncement,
    certificate: &[u8],
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // On a blocking thread: the revocation source reads the SQL store, which refuses a caller
    // inside the runtime, and a refusal there reads as "revoked" (fail closed).
    let checked = {
        let (shared, certificate) = (Arc::clone(&shared), certificate.to_vec());
        let (id, tenant) = (announcement.id.clone(), announcement.tenant.clone());
        tokio::task::spawn_blocking(move || {
            check_link_certificate(&certificate, &id, tenant.as_deref(), shared.revocations())
        })
        .await
        .map_err(io::Error::other)?
    };
    match checked {
        Ok(identity) => {
            // The record's tenant is the certificate's.
            announcement.tenant = identity.tenant.map(|t| t.as_str().to_owned());
            link(shared, framed, announcement).await
        }
        Err(refusal) => {
            let serial = identity_of(certificate)
                .map(|i| i.serial)
                .unwrap_or_default();
            tracing::warn!(
                daemon = %announcement.id,
                serial,
                reason = refusal.reason().word(),
                "daemon link refused: {}",
                refusal.message()
            );
            send_refusal(
                &mut framed,
                refusal.reason(),
                refusal.message(),
                &announcement,
            )
            .await
        }
    }
}

async fn link<S>(
    shared: Arc<Shared>,
    mut framed: Framed<S, LengthDelimitedCodec>,
    mut announcement: LinkAnnouncement,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let identity = match certify(&shared, &mut framed, &mut announcement).await? {
        Certified::Linked(identity) => identity,
        Certified::Refused(reason) => return refuse(&mut framed, reason, &announcement).await,
    };
    // An edge and a daemon share one id space: `Edge` resources decide which a link is (#2051).
    let is_edge = shared.edges().is_edge(&announcement.id);
    let says_edge = announcement.capabilities.contains(EDGE_MCP);
    if is_edge != says_edge {
        let reason = if is_edge {
            RefuseReason::KindMismatch
        } else {
            RefuseReason::CertificateNotEnrolled
        };
        tracing::warn!(id = %announcement.id, reason = reason.word(), "edge link refused");
        return refuse(&mut framed, reason, &announcement).await;
    }
    if is_edge && identity.is_none() {
        // No self-registration: an edge link carries a certificate issued for its `Edge` (FR-012).
        tracing::warn!(id = %announcement.id, "edge link without a certificate refused");
        return refuse(&mut framed, RefuseReason::BadCertificate, &announcement).await;
    }
    let claim = {
        let mut registry = shared.registry();
        match registry.claim(&announcement, shared.now()) {
            Claim::NeedsUpdate { snapshot } => Claim::NeedsUpdate {
                snapshot: seen(&mut registry, &shared, &announcement.id).unwrap_or(snapshot),
            },
            claim => claim,
        }
    };
    let link = match claim {
        Claim::Reserved { link, snapshot } => {
            shared.save(Some(snapshot));
            link
        }
        Claim::Refused(RefuseReason::AlreadyLinked) if is_edge => {
            shared
                .edges()
                .refused(&announcement.id, EdgeReason::DuplicateName);
            return refuse(&mut framed, RefuseReason::DuplicateName, &announcement).await;
        }
        Claim::Refused(reason) => return refuse(&mut framed, reason, &announcement).await,
        Claim::NeedsUpdate { snapshot } => {
            shared.save(Some(snapshot));
            report_link(
                &shared,
                &announcement.id.to_string(),
                version_outcome(announcement.protocol_version.to_string()),
                true,
            );
            return refuse(&mut framed, RefuseReason::VersionMismatch, &announcement).await;
        }
    };
    let served = after_claim(&shared, framed, link, &announcement, identity).await;
    shared.update(|registry| registry.closed(link));
    served
}

/// `daemon` dialed with a valid identity and is refused: it is seen all the same (#3074, FR-017).
/// In the lock of the refusal, so it is never listed without the time.
fn seen(registry: &mut Registry, shared: &Shared, daemon: &WireDaemonId) -> Option<Snapshot> {
    registry.seen(daemon, shared.wall_secs())
}

/// What the certificate step at connect came to (#1729 R12, FR-016).
enum Certified {
    /// Go on; with the certificate's identity when the daemon presented one.
    Linked(Option<LinkIdentity>),
    /// Refuse the link.
    Refused(RefuseReason),
}

/// Run `call` on the service on a blocking thread: a SQL store blocks.
async fn blocking<T: Send + 'static>(
    service: &Arc<EnrollmentService>,
    call: impl FnOnce(&EnrollmentService) -> T + Send + 'static,
) -> io::Result<T> {
    let service = Arc::clone(service);
    tokio::task::spawn_blocking(move || call(&service))
        .await
        .map_err(io::Error::other)
}

/// Notes for the failed workers of `daemon` that it is another process; the boot id is stored by then,
/// so nothing else would note it after a failure.
async fn note_restarted(services: Arc<crate::platform::runtime::Services>, daemon: String) {
    for wait in [1, 5, 30, 0] {
        let (services, id) = (Arc::clone(&services), daemon.clone());
        let noted = tokio::task::spawn_blocking(move || {
            services.coordination.queue.note_daemon_restarted(&id)
        });
        match noted.await {
            Ok(Ok(())) => return,
            Ok(Err(error)) => {
                tracing::warn!(daemon, %error, "the restart of a daemon was not noted for its workers");
            }
            Err(error) => {
                tracing::warn!(daemon, %error, "the restart of a daemon was not noted for its workers");
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
    }
}

/// With a CA, a daemon announcing `cert-renew` is challenged and its certificate decides the
/// link's id: an announced id that differs is ignored, logged and audited (FR-016). A daemon
/// without a certificate keeps socket trust (R12), unless its id is an enrolled one, which must
/// prove its certificate; a revoked one is refused as revoked (FR-014).
async fn certify<S>(
    shared: &Shared,
    framed: &mut Framed<S, LengthDelimitedCodec>,
    announcement: &mut LinkAnnouncement,
) -> io::Result<Certified>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Some(service) = shared.enrollment().cloned() else {
        return Ok(Certified::Linked(None));
    };
    // A peer of a version this orchestrator does not link is refused by the claim, with the
    // version verdict every older daemon reads; it is never challenged.
    if !(MIN_COMPATIBLE_PROTOCOL_VERSION..=PROTOCOL_VERSION)
        .contains(&announcement.protocol_version)
    {
        return Ok(Certified::Linked(None));
    }
    let now = shared.wall_secs();
    if !announcement.capabilities.contains(CERT_RENEW_CAPABILITY) {
        let id = announcement.id.clone();
        let enrolled = blocking(&service, move |s| s.enrolled(&id)).await?;
        return Ok(match enrolled {
            Ok(None) => Certified::Linked(None),
            Ok(Some(row)) if row.revoked_at.is_some() => Certified::Refused(RefuseReason::Revoked),
            Ok(Some(_)) | Err(_) => Certified::Refused(RefuseReason::BadCertificate),
        });
    }
    let challenge = service.challenge(now).map_err(invalid)?;
    let frame = CertFrame::CertChallenge(CertChallenge {
        nonce: hashing::hex(&challenge.nonce),
        orchestrator_id: challenge.orchestrator_id.clone(),
    });
    send_bounded(
        framed,
        Bytes::from(serde_json::to_vec(&frame).map_err(invalid)?),
    )
    .await?;
    let answer = tokio::time::timeout(LIVENESS_DEADLINE, framed.next())
        .await
        .map_err(|_| invalid("no certificate proof within the deadline"))?
        .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))??;
    let CertFrame::CertProof(proof) = serde_json::from_slice(&answer).map_err(invalid)? else {
        return Err(invalid("expected a certificate proof"));
    };
    let Ok(signature) = STANDARD.decode(proof.signature.as_bytes()) else {
        return Ok(Certified::Refused(RefuseReason::BadCertificate));
    };
    let nonce = challenge.nonce;
    let checked = blocking(&service, move |s| {
        s.check_connect(proof.cert_pem.as_bytes(), &nonce, &signature, now)
    })
    .await?;
    let identity = match checked {
        Ok(identity) => identity,
        Err(refusal) => {
            tracing::warn!(daemon = %announcement.id, %refusal, "link certificate refused");
            if matches!(refusal, EnrollRefusal::CertExpired) {
                shared
                    .edges()
                    .refused(&announcement.id, EdgeReason::CertificateExpired);
            }
            return Ok(Certified::Refused(match refusal {
                EnrollRefusal::Revoked => RefuseReason::Revoked,
                _ => RefuseReason::BadCertificate,
            }));
        }
    };
    if identity.daemon_id() != &announcement.id {
        tracing::warn!(
            certificate = %identity.daemon_id(),
            announced = %announcement.id,
            "link announced another daemon id than its certificate's; the certificate's is used"
        );
        let (named, announced) = (identity.clone(), announcement.id.clone());
        if let Err(e) = blocking(&service, move |s| {
            s.identity_mismatch(&named, &announced, now)
        })
        .await?
        {
            tracing::warn!(error = %e, "identity mismatch not audited");
        }
        announcement.id = identity.daemon_id().clone();
    }
    Ok(Certified::Linked(Some(identity)))
}

/// Write the refusal verdict; the caller then drops the connection.
async fn refuse<S>(
    framed: &mut Framed<S, LengthDelimitedCodec>,
    reason: RefuseReason,
    announcement: &LinkAnnouncement,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let message = refusal_message(
        reason,
        &announcement.id,
        announcement.protocol_version,
        PROTOCOL_VERSION,
    );
    send_refusal(framed, reason, message, announcement).await
}

/// Write the refusal verdict `reason` with `message`.
async fn send_refusal<S>(
    framed: &mut Framed<S, LengthDelimitedCodec>,
    reason: RefuseReason,
    message: String,
    announcement: &LinkAnnouncement,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let verdict = LinkVerdict::Refused {
        reason,
        orchestrator_version: PROTOCOL_VERSION,
        daemon_version: announcement.protocol_version,
        message,
    };
    let body = Bytes::from(serde_json::to_vec(&verdict).map_err(invalid)?);
    send_bounded(framed, body).await
}

async fn after_claim<S>(
    shared: &Arc<Shared>,
    mut framed: Framed<S, LengthDelimitedCodec>,
    link: LinkToken,
    announcement: &LinkAnnouncement,
    identity: Option<LinkIdentity>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let accepted = serde_json::to_vec(&LinkVerdict::Accepted {
        capabilities: micold_core::coordination::work_order::ORCHESTRATOR_CAPABILITIES
            .iter()
            .map(|c| (*c).to_owned())
            .collect(),
    })
    .map_err(invalid)?;
    // A timed-out send ends the link; `link` then releases the reservation (`Registry::closed`).
    send_bounded(&mut framed, Bytes::from(accepted)).await?;
    // From here the frames are the wire protocol's.
    let mut framed = framed.map_codec(|_| DaemonCodec::new());

    // A reservation lasts at most the deadline: no `Hello` by then, or a closed connection,
    // releases it (`claim_failed(Dropped)`).
    let dropped = || {
        shared.update(|registry| registry.claim_failed(link, ClaimFailure::Dropped));
    };
    let Ok(hello) = tokio::time::timeout(LIVENESS_DEADLINE, framed.next()).await else {
        dropped();
        return Err(invalid("no Hello within the deadline"));
    };
    let intro = match hello {
        Some(Ok(Frame::Control(msg))) => match client::introduction_of(msg) {
            Some(intro) => intro,
            None => {
                dropped();
                return Err(invalid("expected Hello as the first frame"));
            }
        },
        Some(Ok(_)) => {
            dropped();
            return Err(invalid("expected Hello as the first frame"));
        }
        Some(Err(e)) => {
            dropped();
            return Err(io::Error::other(e));
        }
        None => {
            dropped();
            return Ok(());
        }
    };
    // An orchestrator holds no token and has no image to be stale against.
    let expectation = handshake::Expectation {
        build: daemon_build(),
        ..Default::default()
    };
    if let Err(reason) = handshake::evaluate_introduction(&intro, &expectation) {
        // Released before the refusal is written, so a listing read after it sees the outcome.
        let mismatch = matches!(reason, RefusalReason::VersionMismatch { .. });
        shared.update(|registry| {
            let (action, snapshot) = registry.claim_failed(link, claim_failure(&reason));
            let seen = seen(registry, shared, &announcement.id);
            (action, seen.or(snapshot))
        });
        report_link(
            shared,
            &announcement.id.to_string(),
            refused_outcome(&reason),
            mismatch,
        );
        return send_bounded(&mut framed, Frame::Control(DaemonMsg::Refused { reason })).await;
    }
    // Refused when the token expired or a replaced silent link answered meanwhile: either way
    // this link closes. A live old link is named, so the daemon learns why without redialling;
    // the wire has no `AlreadyLinked`, so it goes as `NotPermitted` with the preamble's sentence.
    // The hub takes the link under the same registry guard: a daemon listed `online` takes
    // conversations (#2835). Their frames, and `LinkResume` before them, wait in `outbound` until
    // `steady` writes them, after the `Welcome`.
    let (out_tx, outbound) = mpsc::channel::<Bytes>(WRITER_QUEUE);
    let (confirmed, registered) = {
        let mut registry = shared.registry();
        let confirmed = registry.confirm(link, shared.now(), shared.wall_secs());
        let registered = confirmed.is_ok().then(|| Registered {
            shared,
            daemon: &announcement.id,
            generation: shared.hub().link_up(
                &announcement.id,
                out_tx.clone(),
                &announcement.streams,
            ),
        });
        (confirmed, registered)
    };
    match confirmed {
        Ok(confirmed) => {
            // What this daemon reported on an earlier link is not this link's (#2452, FR-006).
            shared.facts().clear(announcement.id.as_str());
            shared.save(Some(confirmed.snapshot));
            report_link(
                shared,
                &announcement.id.to_string(),
                LinkOutcome::Accepted,
                false,
            );
        }
        Err(ConfirmRefused::Stale) => return Ok(()),
        Err(ConfirmRefused::AlreadyLinked) => {
            let detail = refusal_message(
                RefuseReason::AlreadyLinked,
                &announcement.id,
                announcement.protocol_version,
                PROTOCOL_VERSION,
            );
            let refused = DaemonMsg::Refused {
                reason: RefusalReason::NotPermitted { detail },
            };
            return send_bounded(&mut framed, Frame::Control(refused)).await;
        }
    }
    let welcome = DaemonMsg::Welcome {
        daemon_build: daemon_build(),
        catalog: CatalogSnapshot::default(),
        settings: micold_daemon::platform::catalog::wire_settings(&Settings::default()),
        plan_usage: None,
    };
    // The record is `online` already, so a failed send must not leave it so (#3334).
    match send_bounded(&mut framed, Frame::Control(welcome)).await {
        Ok(()) => {}
        // Silent for the whole deadline: `offline` now, and the link ends.
        Err(error) if error.kind() == io::ErrorKind::TimedOut => {
            shared.update(|registry| registry.reset(link));
            return Err(error);
        }
        // The transport is gone: the loop of `steady` turns it `offline` at the deadline.
        Err(error) => {
            tracing::debug!(daemon = %announcement.id, %error, "the welcome was not written");
        }
    }

    let Some(registered) = registered else {
        return Ok(());
    };
    let outbound = (out_tx, outbound);
    steady(
        shared,
        framed,
        link,
        announcement,
        identity,
        (outbound, registered),
    )
    .await
}

/// Tell a start waiting for daemon `id` (#1957) how its link was answered.
fn report_link(shared: &Shared, id: &str, outcome: LinkOutcome, is_version: bool) {
    let Some(service) = shared.provisioning() else {
        return;
    };
    let accepted = matches!(outcome, LinkOutcome::Accepted);
    // Only a real version refusal moves a provisioned daemon's state; any other refusal
    // still ends a waiting start but says nothing about the version.
    let mismatch = match &outcome {
        LinkOutcome::Refused(LinkRefusedReason::VersionMismatch { found, supported })
            if is_version =>
        {
            Some((found.clone(), supported.clone()))
        }
        _ => None,
    };
    // Nobody waits for it: the daemon is running already, so its state follows the link (FR-007a).
    if service.links().report(id, outcome) {
        return;
    }
    let service = Arc::clone(service);
    let id = id.to_owned();
    if let Some((found, supported)) = mismatch {
        tokio::spawn(async move { service.version_mismatch(&id, &found, &supported).await });
    } else if accepted {
        tokio::spawn(async move { service.linked(&id).await });
    }
}

/// A version refusal as a start waiting for the link reads it.
fn version_outcome(found: String) -> LinkOutcome {
    let supported = (MIN_COMPATIBLE_PROTOCOL_VERSION..=PROTOCOL_VERSION)
        .map(|v| v.to_string())
        .collect();
    LinkOutcome::Refused(LinkRefusedReason::VersionMismatch { found, supported })
}

/// How a `Hello` refusal reads to a start waiting for the link.
fn refused_outcome(reason: &RefusalReason) -> LinkOutcome {
    match reason {
        RefusalReason::VersionMismatch { client, .. } => version_outcome(client.to_string()),
        other => version_outcome(format!("{other:?}")),
    }
}

/// What a `Hello` refusal means for the reservation it ends.
fn claim_failure(reason: &RefusalReason) -> ClaimFailure {
    match reason {
        RefusalReason::VersionMismatch { client, .. } => ClaimFailure::VersionMismatch {
            daemon_version: *client,
        },
        RefusalReason::BuildMismatch { .. } => ClaimFailure::BuildMismatch,
        RefusalReason::AuthRejected => ClaimFailure::AuthRejected,
        _ => ClaimFailure::Dropped,
    }
}

/// Send one frame, giving up after the liveness deadline (FR-011): a peer that keeps the socket
/// open but stops reading must not hold the link task, its reservation or the steady loop, whose
/// timer would then never mark it offline. A send not done by then is `TimedOut`.
async fn send_bounded<K, I>(framed: &mut K, item: I) -> io::Result<()>
where
    K: futures_util::Sink<I> + Unpin,
    K::Error: Into<io::Error>,
{
    tokio::time::timeout(LIVENESS_DEADLINE, framed.send(item))
        .await
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                format!("a frame was not written within {LIVENESS_DEADLINE:?}"),
            )
        })?
        .map_err(Into::into)
}

/// The steady state (contracts/link.md, step 4): every inbound frame is an answer or a routed
/// frame of a client's conversation (#1726), a timer sends `LinkPing` when the link is idle and
/// marks the daemon `offline` when it has been silent past the deadline. After `Expired` the loop
/// keeps reading, so a later frame brings the daemon back `online` on the same link. When the
/// transport ends the id is free for a new link at once (`Registry::ended`), but the loop lets the
/// deadline run out first, so a drop is seen as silence and the record turns `offline` like any
/// other. The loop ends as soon as its `LinkToken` is replaced (a call returns `Stale`), which
/// closes a replaced silent link. Whenever the link stops being live (transport end, `Goodbye`,
/// silence, replacement) every client conversation on it ends: `OutcomeUnknown` for each request
/// not answered, then `StreamEnded` (FR-006, FR-012).
async fn steady<S>(
    shared: &Arc<Shared>,
    framed: Framed<S, DaemonCodec>,
    link: LinkToken,
    announcement: &LinkAnnouncement,
    mut identity: Option<LinkIdentity>,
    ((out_tx, mut out_rx), registered): (Outbound, Registered<'_>),
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Raw frames: a client's frames are relayed as bytes, never decoded as messages. The socket is
    // written by a task of its own: a loop that wrote while the daemon wrote back would stop
    // reading, and two full socket buffers would hold both sides for ever.
    let (mut sink, mut stream) = framed.map_codec(|_| raw_frame_codec()).split();
    let metrics = Arc::clone(shared.metrics());
    // Counted from the welcome until the transport ends (#1742, FR-002).
    let mut linked = Some(metrics.connected(Gauge::LinkedDaemons));
    let writer_metrics = Arc::clone(&metrics);
    let draining = shared.shutdown().links_token().clone();
    let mut writing = AbortOnDrop(tokio::spawn(async move {
        loop {
            let payload = tokio::select! {
                payload = out_rx.recv() => match payload {
                    Some(payload) => payload,
                    None => break,
                },
                // The drain (#1742, FR-007): what is queued is written, then the transport is
                // shut down, which a TLS link sends as close 1012.
                () = draining.cancelled() => {
                    while let Ok(payload) = out_rx.try_recv() {
                        let n = payload.len() as u64;
                        send_bounded(&mut sink, payload).await?;
                        writer_metrics.add_bytes(Channel::Link, Direction::Out, n);
                    }
                    let _ = tokio::time::timeout(DRAIN_CLOSE_TIMEOUT, sink.close()).await;
                    break;
                }
            };
            let n = payload.len() as u64;
            send_bounded(&mut sink, payload).await?;
            writer_metrics.add_bytes(Channel::Link, Direction::Out, n);
        }
        Ok::<(), io::Error>(())
    }));
    let daemon = &announcement.id;
    let peer = announcement
        .capabilities
        .contains(micold_core::coordination::work_order::CAP_MCP_PEER);
    let facts_cap = announcement
        .capabilities
        .contains(micold_core::coordination::work_order::CAP_DAEMON_FACTS);
    let backup_cap = announcement
        .capabilities
        .contains(micold_core::coordination::work_order::CAP_COORDINATOR_AREA_BACKUP);
    // The store keeps one tenant's coordinators: another tenant's daemon is never backed up.
    let default_tenant = announcement
        .tenant
        .as_deref()
        .is_none_or(|t| t == micold_core::fleet::record::TenantId::default().as_str());
    // This link's area bundle being joined from its parts (#2460 M4).
    let mut joining = micold_daemon::fleet::orchestrator_link::area_parts::Joining::default();
    let hub = shared.hub();
    let ping_tx = out_tx;
    let generation = registered.generation;
    // #2126 M9 (FR-023): a daemon back as another process holds nothing of its earlier tasks.
    // Their hand-over notes stay (#2309, FR-010): a token changed before Restart still names the
    // task, and Restart hands the current token again, replacing the note.
    let (_, _, restarted) = shared
        .tasks()
        .observe_restart(daemon.as_str(), announcement.boot_id.as_deref());
    if let Some(services) = shared.services().filter(|_| restarted) {
        // No session outlives its daemon: a failed worker that is live now was started again (#2904).
        tokio::spawn(note_restarted(
            Arc::clone(services),
            daemon.as_str().to_owned(),
        ));
    }
    {
        // A stateless daemon back with an empty catalog lists its placed projects again, then the
        // registry follows what it lists (#2277, research R2): in one task, so the two never
        // race. One that restarted only gains placements; one that did not loses those it no
        // longer lists.
        let (shared, daemon) = (Arc::clone(shared), daemon.as_str().to_owned());
        tokio::spawn(async move {
            if restarted {
                // #2614: the location tokens first, so a session the daemon resumes once its
                // project is listed starts with its project's token.
                let directory = super::directory::InProcess::new(Arc::clone(&shared))
                    .with_services(shared.services().cloned());
                let reheld = directory.rehold_locations(&daemon).await;
                // Then the sessions over several repositories, which no project's list brings back.
                directory.hold_workspaces(Some(&daemon), None).await;
                // #2679: and the upstreams of its placed projects, ahead of the resumes too.
                directory.push_upstreams(Some(&daemon), None).await;
                relist_placed(Arc::clone(&shared), daemon.clone(), reheld.ordered.clone()).await;
                drop(reheld);
            }
            rehold_owed_upstreams(Arc::clone(&shared), daemon.clone()).await;
            follow_catalog(Arc::clone(&shared), daemon.clone(), restarted).await;
            let services = shared.services().cloned();
            let directory = super::directory::InProcess::new(shared).with_services(services);
            directory.give_missing_flows(&daemon).await;
        });
    }
    // Bound here so the link leaves the hub before the writer is aborted.
    let _registered = registered;
    // An edge shows `Online` while its link is steady (#2051, FR-005).
    let edge = announcement
        .capabilities
        .contains(EDGE_MCP)
        .then(|| shared.edges().link_up(daemon, shared.wall_secs()))
        .flatten();
    let reset = hub.reset_signal(daemon, generation).unwrap_or_default();
    // A revocation published between the connect check and this registration found no link to
    // close: look again now that the link can be reset (FR-014).
    if let (Some(service), Some(current)) = (shared.enrollment(), identity.clone()) {
        let revoked = blocking(service, move |s| {
            s.is_revoked(current.daemon_id(), current.serial().as_str())
        })
        .await?;
        if revoked {
            hub.reset_link(daemon);
        }
    }
    let mut timer = tokio::time::interval(CHECK_INTERVAL);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut asked = shared.link_checks();
    let mut open = true;
    let mut expired = false;
    let mut nonce = 0_u64;
    // The next frame is read no sooner than this: the daemon's link is held to its cap (FR-005).
    let mut read_after = tokio::time::Instant::now();
    let mut end = |open: &mut bool| {
        drop(linked.take());
        if std::mem::take(open) {
            // The id is free before the clients hear the link is gone, so a daemon that links
            // again at once is not refused as already linked. The link is unhooked as well, so
            // a route opened before the deadline runs out is refused `offline` at once rather
            // than sent into a closed socket (#1726 FR-002).
            shared.update(|registry| registry.ended(link));
            park(shared, daemon, Some(generation));
        }
    };
    loop {
        tokio::select! {
            frame = async {
                // Only while the cap holds the link back: a timer that is already due still costs a
                // driver tick, which a link that is not capped must not pay on every frame.
                if read_after > tokio::time::Instant::now() {
                    tokio::time::sleep_until(read_after).await;
                }
                stream.next().await
            }, if open => {
                // A read error, like the end of the stream, is silence: the deadline runs out
                // first, so the record turns `offline` and the loop ends after that.
                let Some(Ok(payload)) = frame else {
                    // Already reported offline: nothing is left to wait for.
                    if expired {
                        return Ok(());
                    }
                    end(&mut open);
                    continue;
                };
                metrics.add_bytes(Channel::Link, Direction::In, payload.len() as u64);
                // Never longer than half the liveness deadline: a link held back must not read as silent.
                let held = hub
                    .charge_inbound(daemon, payload.len())
                    .min(micold_core::platform::protocol::keepalive::LIVENESS_DEADLINE / 2);
                read_after = tokio::time::Instant::now() + held;
                let returned = std::mem::take(&mut expired);
                if returned {
                    // Silent, not gone: its routes never left this link (#1730).
                    hub.unpark(daemon);
                }
                let (answered, snapshot, health_changed) = shared.registry().answered_noting(
                    link,
                    shared.now(),
                    shared.wall_secs(),
                );
                if health_changed {
                    shared.save(snapshot);
                } else {
                    // Only the last-seen second moved: kept, but no client lists it (BUG-2213).
                    shared.save_quietly(snapshot);
                }
                if answered == LinkAction::Stale {
                    return Ok(());
                }
                // After the registry lists it online again: an order to an offline daemon is refused.
                if returned {
                    tokio::spawn(resend_upstreams(
                        Arc::clone(shared),
                        daemon.as_str().to_owned(),
                    ));
                }
                if let Some(edge) = &edge {
                    edge.seen(shared.wall_secs());
                }
                let caps = Caps { peer, facts: facts_cap, backup: backup_cap };
                match inbound(hub, daemon, caps, &payload) {
                    Inbound::Goodbye | Inbound::Invalid => end(&mut open),
                    Inbound::Handled => {}
                    Inbound::Facts(facts) => {
                        // Only this daemon's confirmed link reports: a replaced or unconfirmed
                        // link's frame is not its facts.
                        if shared.registry().confirmed_link(daemon) == Some(link) {
                            shared.facts().store(daemon.as_str(), link, *facts, shared.now(), shared.wall_secs());
                        }
                    }
                    Inbound::TokenUse(batch) => {
                        // The clock of a board move; the link's has only seconds.
                        let received = crate::coordination::board::wall_ms();
                        if let Some(services) = shared.services() {
                            let writer = Arc::clone(&services.token_use);
                            let tenant = announcement.tenant.clone();
                            let tenant = tenant.unwrap_or_else(|| {
                                micold_core::fleet::record::TenantId::default().as_str().to_owned()
                            });
                            let (daemon, tx) = (daemon.as_str().to_owned(), ping_tx.clone());
                            tokio::spawn(store_token_use(writer, tenant, daemon, *batch, received, tx));
                        }
                    }
                    Inbound::TaskSteps(flow, steps) => {
                        // Off the loop; those that are stored first do not matter, each says when
                        // it was read.
                        if let Some(services) = shared.services().filter(|_| default_tenant) {
                            let coordination = Arc::clone(&services.coordination);
                            let daemon = daemon.as_str().to_owned();
                            tokio::task::spawn_blocking(move || {
                                coordination.steps_told(&daemon, &flow, &steps);
                            });
                        }
                    }
                    Inbound::AreaBundle(part) => {
                        // Joined on this link, then handed to the one writer, never waited on: the
                        // store decides whether this daemon's bundle is kept (FR-023).
                        let received_at = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
                        let services = shared.services().filter(|_| default_tenant);
                        let joined = services.map(|_| joining.part(daemon.as_str(), part, received_at));
                        if let (Some(services), Some(Some(received))) = (services, joined) {
                            let writer: Arc<dyn crate::coordination::area_backups::BackupWriter> =
                                Arc::clone(&services.coordination) as _;
                            let coordinator = received.coordinator.clone();
                            if !shared.area_backups().offer(&writer, received) {
                                tracing::warn!(
                                    daemon = daemon.as_str(),
                                    coordinator,
                                    "an area backup was dropped: the pending backups are full"
                                );
                            }
                        }
                    }
                    Inbound::Peer {
                        req,
                        identity,
                        call,
                    } => {
                        // Off the loop: a fan-out never blocks reads, acks or pings of this link.
                        let (shared, caller, tx) =
                            (Arc::clone(shared), daemon.clone(), ping_tx.clone());
                        tokio::spawn(async move {
                            let result = super::peer::answer(&shared, &caller, &identity, call).await;
                            let reply = DaemonMsg::PeerAnswer { req, result };
                            if let Ok(frame) = control_payload(&reply) {
                                let _ = tx.send(Bytes::from(frame)).await;
                            }
                        });
                    }
                    Inbound::Coordinator {
                        req,
                        session,
                        tool,
                        args,
                    } => {
                        let (shared, tx) = (Arc::clone(shared), ping_tx.clone());
                        tokio::spawn(async move {
                            let result =
                                crate::coordination::coordinator_calls::answer(&shared, session, tool, args).await;
                            let reply = DaemonMsg::CoordinatorAnswer { req, result };
                            if let Ok(frame) = control_payload(&reply) {
                                let _ = tx.send(Bytes::from(frame)).await;
                            }
                        });
                    }
                    Inbound::Renew(csr_pem) => {
                        let reply = renew(shared, &mut identity, csr_pem).await;
                        if let Ok(reply) = control_payload(&reply) {
                            let _ = ping_tx.send(Bytes::from(reply)).await;
                        }
                    }
                }
            }
            () = expiry(identity.as_ref()) => {
                // The certificate the link stands on ran out unrenewed: the daemon must link again
                // with a valid one, and a revoke always finds a serial to signal (FR-012, FR-014).
                tracing::warn!(%daemon, "link certificate expired; closing the link");
                if let Some(edge) = &edge {
                    edge.closing_because(EdgeReason::CertificateExpired);
                }
                shared.update(|registry| registry.reset(link));
                return Ok(());
            }
            () = shared.shutdown().links_token().cancelled() => {
                // The writer flushes its queue and closes the transport (1012 over TLS); the
                // daemon redials a replica at once. Bounded: the watchdog forces the exit anyway.
                let _ = tokio::time::timeout(DRAIN_CLOSE_TIMEOUT, &mut writing.0).await;
                return Ok(());
            }
            () = reset.notified() => {
                // A reset on purpose (#2061 M5g3a): the record turns `offline` and the id is free
                // now; returning closes the transport, and the daemon dials again by itself.
                shared.update(|registry| registry.reset(link));
                return Ok(());
            }
            _ = &mut writing.0, if open => {
                // The daemon stopped reading (or the socket failed): the link is lost.
                end(&mut open);
            }
            () = check_due(&mut timer, asked.as_mut()) => {
                let action = shared.update(|registry| registry.tick(link, shared.now()));
                match action {
                    LinkAction::Stale => return Ok(()),
                    LinkAction::Expired if !open => return Ok(()),
                    LinkAction::Expired => {
                        expired = true;
                        park(shared, daemon, None);
                    }
                    // Closed after the deadline had already run out: nothing is left to wait for.
                    _ if !open && expired => return Ok(()),
                    _ if open => {
                        // Acknowledge what each route received this second (#1730 FR-007).
                        for (conn, seq) in hub.pending_acks(daemon) {
                            let ack = DaemonMsg::LinkAck { conn: ConnectionId(conn), seq };
                            let frame = control_payload(&ack).expect("an ack encodes");
                            // A full queue leaves it owed for the next tick.
                            if ping_tx.try_send(Bytes::from(frame)).is_ok() {
                                hub.ack_sent(daemon, conn, seq);
                            }
                        }
                        if action != LinkAction::SendPing {
                            continue;
                        }
                        nonce += 1;
                        let ping = Bytes::from(
                            control_payload(&DaemonMsg::LinkPing { nonce }).expect("a ping encodes"),
                        );
                        // A full queue means the writer is stuck: the daemon is not reading, and
                        // its silence will expire the link.
                        let _ = ping_tx.try_send(ping);
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Send `daemon`, whose silent link answers again, the upstreams it could not be sent meanwhile:
/// those kept ahead of starts with no location order (#3186), then the owed location orders.
/// The next check of a link: on `timer`, or as soon as `asked` changes.
async fn check_due(
    timer: &mut tokio::time::Interval,
    asked: Option<&mut tokio::sync::watch::Receiver<()>>,
) {
    let asked = async {
        if let Some(asked) = asked {
            if asked.changed().await.is_ok() {
                return;
            }
        }
        std::future::pending().await
    };
    tokio::select! {
        _ = timer.tick() => {}
        () = asked => {}
    }
}

async fn resend_upstreams(shared: Arc<Shared>, daemon: String) {
    let services = shared.services().cloned();
    super::directory::InProcess::new(Arc::clone(&shared))
        .with_services(services)
        .push_upstreams(Some(&daemon), None)
        .await;
    rehold_owed_upstreams(shared, daemon).await;
}

/// Send `daemon`, whose link returned, the upstream holdings changed while it was away (#2680).
async fn rehold_owed_upstreams(shared: Arc<Shared>, daemon: String) {
    let services = shared.services().cloned();
    super::directory::InProcess::new(shared)
        .with_services(services)
        .rehold_owed_upstreams(&daemon)
        .await;
}

/// A daemon that restarted and holds no project (it keeps no catalog, #2126 M9, FR-023) is given
/// the projects the registry places on it, so it lists them again without the user adding them.
/// A daemon that lists a project of its own is left as it is; the `ordered` ones (adopted by the
/// location orders sent first, #2614) are listed anyway, which restores their sessions. It may not
/// answer at once, so the first tries wait for it.
async fn relist_placed(shared: Arc<Shared>, daemon: String, ordered: Vec<String>) {
    let Some(store) = shared.services().cloned() else {
        return;
    };
    let id = daemon.clone();
    let placed = tokio::task::spawn_blocking(move || {
        store.projects.rows.list().map(|rows| {
            rows.into_iter()
                .flat_map(|row| row.placements)
                .filter(|(d, _)| *d == id)
                .map(|(_, path)| path)
                .collect::<Vec<_>>()
        })
    })
    .await;
    let Ok(Ok(paths)) = placed else {
        return;
    };
    if paths.is_empty() && ordered.is_empty() {
        return;
    }
    let directory = super::directory::InProcess::new(shared);
    for attempt in 0..5 {
        match directory.relist_placed(&daemon, &paths, &ordered).await {
            Ok(()) => return,
            Err(err) if attempt == 4 => {
                tracing::warn!(%daemon, error = %err.message, "could not list the placed projects again");
            }
            Err(_) => tokio::time::sleep(std::time::Duration::from_secs(1)).await,
        }
    }
}

/// Reconcile the registry with `daemon`'s catalog (#2277, FR-004): add-only after a restart,
/// in full otherwise. It may not answer at once, so the first tries wait for it.
async fn follow_catalog(shared: Arc<Shared>, daemon: String, restarted: bool) {
    if shared.services().is_none() {
        return;
    }
    let mode = if restarted {
        crate::workspaces::projects_store::Reconcile::AddOnly
    } else {
        crate::workspaces::projects_store::Reconcile::Full
    };
    let directory = super::directory::InProcess::new(shared);
    for attempt in 0..5 {
        if directory.reconcile_registry(&daemon, mode).await {
            return;
        }
        if attempt < 4 {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }
    tracing::warn!(%daemon, "the registry was not reconciled with the daemon's projects");
}

/// Aborts its task when dropped, including when the future owning it is cancelled.
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// What a link's writer task writes, and the sender the hub holds.
type Outbound = (mpsc::Sender<Bytes>, mpsc::Receiver<Bytes>);

/// The link registered in the hub: unhooks it, and parks what is left on it, however the link
/// task returns.
struct Registered<'a> {
    shared: &'a Arc<Shared>,
    daemon: &'a WireDaemonId,
    generation: u64,
}

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        park(self.shared, self.daemon, Some(self.generation));
    }
}

/// Park the routes of `daemon`'s lost link (#1730 FR-008) and end them after `RESUME_WINDOW`
/// unless the daemon relinks first.
fn park(shared: &Arc<Shared>, daemon: &WireDaemonId, unhook: Option<u64>) {
    let Some(token) = shared.hub().link_lost(daemon, unhook) else {
        return;
    };
    let shared = Arc::clone(shared);
    let daemon = daemon.clone();
    tokio::spawn(async move {
        tokio::time::sleep(RESUME_WINDOW).await;
        shared.hub().expire(&daemon, token);
    });
}

enum Inbound {
    Handled,
    /// A batch of a session's token use (#3141).
    TokenUse(Box<micold_core::sessions::token_use::UseBatch>),
    /// Which steps of a task ran (#3061), a `StepsReport` as JSON.
    TaskSteps(TaskFlowRef, String),
    /// A `RenewRequest` with its CSR (#1729 FR-011).
    Renew(String),
    /// A `PeerCall` from a daemon that announced `mcp-peer/1` (#1727).
    Peer {
        req: u64,
        identity: micold_core::workspaces::project_identity::ProjectIdentity,
        call: micold_core::platform::mcp::peer::PeerOp,
    },
    /// A `CoordinatorCall` from a daemon that announced `coordinator-call/1` (#2778 M2).
    Coordinator {
        req: u64,
        session: String,
        tool: String,
        args: String,
    },
    /// A daemon's `DaemonFacts` from a link that announced `daemon-facts/1` (#2452).
    Facts(Box<micold_core::fleet::facts::DaemonFacts>),
    /// A daemon's area backup from a link that announced `coordinator-area-backup/1` (#2460 M4).
    AreaBundle(micold_daemon::fleet::orchestrator_link::area_parts::Part),
    Goodbye,
    /// A frame that is not a message: the link is treated as silent.
    Invalid,
}

/// Stores `batch` and answers the daemon, which sends its next one only then (#3141).
async fn store_token_use(
    writer: Arc<crate::sessions::token_use::TokenUse>,
    tenant: String,
    daemon: String,
    batch: micold_core::sessions::token_use::UseBatch,
    received: i64,
    tx: mpsc::Sender<Bytes>,
) {
    let n = batch.n;
    let told = Arc::clone(&writer);
    let stored =
        tokio::task::spawn_blocking(move || writer.store(&tenant, &daemon, &batch, received)).await;
    let stored = match stored {
        Ok(crate::sessions::token_use::Stored::Done(touched)) => {
            told.tell(touched);
            true
        }
        _ => false,
    };
    match control_payload(&DaemonMsg::TokenUseStored { n, stored }) {
        // A closed link: the daemon sends the batch again on the next one.
        Ok(payload) => drop(tx.send(Bytes::from(payload)).await),
        Err(error) => tracing::warn!(%error, "a token-use answer was not encoded"),
    }
}

/// The capabilities `inbound` acts on, from the daemon's announcement.
#[derive(Debug, Clone, Copy)]
struct Caps {
    /// `mcp-peer/1`: a `PeerCall` is answered.
    peer: bool,
    /// `daemon-facts/1`: a `DaemonFacts` is kept.
    facts: bool,
    /// `coordinator-area-backup/1`: a `CoordinatorAreaBundle` is handed to the store.
    backup: bool,
}

/// One frame from a daemon: a routed frame goes to its client, `Goodbye` ends the link, any other
/// message is ignored.
fn inbound(hub: &Hub, daemon: &WireDaemonId, caps: Caps, payload: &[u8]) -> Inbound {
    let Caps {
        peer,
        facts: facts_cap,
        backup,
    } = caps;
    let Ok((envelope, _)) = EnvelopeHeader::parse(payload) else {
        return Inbound::Invalid;
    };
    match envelope.kind {
        Kind::Control => match serde_json::from_slice::<ClientMsg>(&payload[HEADER_LEN..]) {
            Ok(ClientMsg::Goodbye) => Inbound::Goodbye,
            Ok(ClientMsg::RenewRequest { csr_pem }) => Inbound::Renew(csr_pem),
            Ok(ClientMsg::PeerCall {
                req,
                identity,
                call,
            }) if peer => Inbound::Peer {
                req,
                identity,
                call,
            },
            Ok(ClientMsg::CoordinatorCall {
                req,
                session,
                tool,
                args,
            }) => Inbound::Coordinator {
                req,
                session,
                tool,
                args,
            },
            Ok(ClientMsg::DaemonFacts { facts }) if facts_cap => Inbound::Facts(Box::new(facts)),
            Ok(ClientMsg::CoordinatorAreaBundle {
                coordinator,
                head,
                size,
                offset,
                bundle,
            }) if backup => {
                Inbound::AreaBundle(micold_daemon::fleet::orchestrator_link::area_parts::Part {
                    coordinator,
                    head,
                    size,
                    offset,
                    bundle,
                })
            }
            Ok(ClientMsg::TokenUse { batch }) => Inbound::TokenUse(Box::new(batch)),
            Ok(ClientMsg::TaskSteps {
                task,
                digest,
                steps,
            }) => Inbound::TaskSteps(TaskFlowRef { task, digest }, steps),
            Ok(ClientMsg::LinkAck { conn, seq }) => {
                hub.daemon_acked(daemon, conn.0, seq);
                Inbound::Handled
            }
            Ok(_) => Inbound::Handled,
            Err(_) => Inbound::Invalid,
        },
        Kind::Routed => match decode_routed_payload(payload) {
            Ok(RoutedPayload {
                header,
                body: RoutedBody::Opaque(inner),
            }) => {
                hub.from_daemon(daemon, header.conn.0, header.seq.0, header.req, inner);
                Inbound::Handled
            }
            _ => Inbound::Invalid,
        },
        Kind::Grid => Inbound::Invalid,
    }
}

/// Renew the link's certificate (FR-011): only a link whose certificate was verified at connect
/// renews, for the daemon that certificate names; the renewed certificate is the link's identity
/// from then on, so the link and its sessions stay up across any number of renewals (SC-002).
async fn renew(shared: &Shared, identity: &mut Option<LinkIdentity>, csr_pem: String) -> DaemonMsg {
    let refused = |error: &str| DaemonMsg::RenewRefused {
        error: error.to_owned(),
    };
    let (Some(service), Some(current)) = (shared.enrollment().cloned(), identity.clone()) else {
        return refused("not_enrolled");
    };
    let now = shared.wall_secs();
    let renewed = blocking(&service, move |s| {
        s.renew(&current, csr_pem.as_bytes(), now)
    })
    .await;
    match renewed {
        Ok(Ok((enrolled, next))) => {
            *identity = Some(next);
            DaemonMsg::RenewReply {
                certificate_pem: enrolled.certificate_pem,
                not_after: enrolled.not_after,
            }
        }
        Ok(Err(EnrollError::Refused(refusal))) => refused(refusal.as_str()),
        Ok(Err(EnrollError::Failed(why))) => {
            tracing::warn!(why, "link renewal failed");
            refused("failed")
        }
        Err(e) => {
            tracing::warn!(error = %e, "link renewal failed");
            refused("failed")
        }
    }
}

/// Resolves when the link's certificate expires; never for a link without one.
async fn expiry(identity: Option<&LinkIdentity>) {
    let Some(identity) = identity else {
        return std::future::pending().await;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let left = identity.not_after().saturating_sub(now) + 1;
    tokio::time::sleep(std::time::Duration::from_secs(left)).await;
}

#[cfg(test)]
mod tests {
    use micold_core::fleet::facts::{DaemonFacts, MemoryFigures};

    use super::*;

    fn facts() -> DaemonFacts {
        DaemonFacts {
            memory: Some(MemoryFigures {
                limit_mib: 6144,
                available_mib: 4000,
            }),
            live_workers: 2,
            live_coordinators: 1,
            worker_cap: Some(3),
            memory_floor_mib: Some(1536),
            load_limit: 4.0,
            load1: Some(0.5),
            cores: 4,
            git_author: false,
            measured: Default::default(),
            worker: Default::default(),
        }
    }

    fn frame(msg: &ClientMsg) -> Vec<u8> {
        control_payload(msg).expect("encodes")
    }

    fn read(facts_cap: bool, payload: &[u8]) -> Inbound {
        let daemon = WireDaemonId::new("a").unwrap();
        let caps = Caps {
            peer: false,
            facts: facts_cap,
            backup: facts_cap,
        };
        inbound(&Hub::default(), &daemon, caps, payload)
    }

    /// #2452 FR-004: a report is kept only from a daemon that announced the capability; from any
    /// other it is ignored and the link stays.
    #[test]
    fn a_facts_frame_is_kept_only_from_a_daemon_that_announced_the_capability() {
        let payload = frame(&ClientMsg::DaemonFacts { facts: facts() });
        assert!(matches!(read(true, &payload), Inbound::Facts(got) if *got == facts()));
        assert!(matches!(read(false, &payload), Inbound::Handled));
    }

    /// #2460 M4 (FR-022): an area backup is handed on only from a daemon that announced the
    /// capability; from any other it is ignored and the link stays.
    #[test]
    fn an_area_bundle_is_handed_on_only_from_a_daemon_that_announced_the_capability() {
        let payload = frame(&ClientMsg::CoordinatorAreaBundle {
            coordinator: "c1".into(),
            head: "h".into(),
            size: 1,
            offset: 0,
            bundle: Some(vec![7]),
        });
        assert!(matches!(
            read(true, &payload),
            Inbound::AreaBundle(micold_daemon::fleet::orchestrator_link::area_parts::Part { coordinator, bundle: Some(b), .. })
                if coordinator == "c1" && b == [7]
        ));
        assert!(matches!(read(false, &payload), Inbound::Handled));
    }
}
