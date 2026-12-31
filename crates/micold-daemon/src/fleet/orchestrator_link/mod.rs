//! The daemon's side of the orchestrator link (#1725): a background task that dials the
//! orchestrator, announces this daemon, answers its pings and dials again when the link is lost
//! or refused, over #1725's local socket or #1730's TLS WebSocket. It reads only the configuration it is given and writes only its own status cell:
//! the link task itself takes no `DaemonState` lock a session waits on, so an orchestrator outage
//! never touches a session (FR-008). The orchestrator's clients (#1726) arrive as routed `conn`s,
//! each a virtual connection served by `server::serve_connection`: those lock state exactly as
//! socket clients do, and an outage parks them for the next link to resume (#1730), ending them only
//! past `RESUME_WINDOW`. A daemon with neither `[orchestrator]` nor `[orchestrator_link] enabled =
//! true` spawns nothing.

use std::collections::BTreeSet;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;

use micold_core::fleet::announce::{LinkAnnouncement, RefuseReason};
use micold_core::fleet::connect::dial_address;
use micold_core::fleet::dial::{jittered, LinkStatus, RetryPolicy, TlsFailure};
use micold_core::fleet::endpoint::{link_endpoint, DialAddress};
use micold_core::fleet::link_status::LinkStatusReport;
use micold_core::fleet::resume::{BacklogBound, RESUME_WINDOW};
use micold_core::platform::daemon_config::DaemonConfig;
use micold_core::platform::protocol::version::PROTOCOL_VERSION;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub mod area_backup;
pub mod area_parts;
pub mod dial;
pub mod facts;
pub mod renew;
pub mod resend;
pub mod task_steps;
pub mod tls;
pub mod token_use;
pub mod virtual_conn;

use dial::Handshake;

/// What this daemon announces it can do.
/// `work-order/1` (#2126 M5a): this daemon executes `ClientMsg::WorkOrder`.
/// `task-token/1` (#2126 M5b): it holds a token per task and clones by order.
/// `migration/1` (#2126 M6): it answers `ClientMsg::{MigrationStart, MigrationAck,
/// MigrationConfirmed, MigrationFailed}`; `migration/2` (#2126 M8): also `MigrationStart` with
/// format 2.
/// `startup-edit/1` (#2061 M6a3b): it answers `ClientMsg::{StartupScriptGet, StartupScriptSet}`.
const CAPABILITIES: &[&str] = &[
    "sessions",
    micold_core::coordination::work_order::CAP_WORK_ORDER,
    // Task sockets are Unix sockets: a daemon without them takes no token (review A F7).
    #[cfg(unix)]
    micold_core::coordination::work_order::CAP_TASK_TOKEN,
    #[cfg(unix)]
    micold_core::coordination::work_order::CAP_HELD_TOKENS,
    // Step 1 of the migration of its projects and per-daemon token (#2126 M6, FR-024).
    micold_core::fleet::migration::CAP_MIGRATION_1,
    // Step 2: its projects' Jira settings (#2126 M8, FR-023).
    micold_core::fleet::migration::CAP_MIGRATION_2,
    crate::platform::startup_edit::CAPABILITY,
    micold_core::coordination::work_order::CAP_SESSION_ENV,
    micold_core::coordination::work_order::CAP_CLAUDE_STATE,
    micold_core::coordination::work_order::CAP_MCP_RELAY,
    // It keeps its projects' upstreams for starts with no location order (#2679).
    micold_core::coordination::work_order::CAP_PROJECT_UPSTREAMS,
    // It reads `PermissionMode::Auto` and launches `--permission-mode auto` (#2206).
    micold_core::coordination::work_order::CAP_PERMISSION_AUTO,
    // It serves and asks peer calls across the daemons of a project (#1727).
    micold_core::coordination::work_order::CAP_MCP_PEER,
    // It follows the project's tracker handed with a work order (#2341, FR-010).
    micold_core::coordination::work_order::CAP_ISSUE_TRACKER,
    // It pushes its headroom to an orchestrator that lists the capability (#2452).
    micold_core::coordination::work_order::CAP_DAEMON_FACTS,
    // It starts coordinator sessions in their state areas and keeps those areas (#2460 M1).
    micold_core::coordination::work_order::CAP_COORDINATOR_AREA,
    // It backs its state areas up to an orchestrator that lists the capability (#2460 M4).
    micold_core::coordination::work_order::CAP_COORDINATOR_AREA_BACKUP,
    // It restores a state area from the orchestrator's backup (#2460 M5).
    micold_core::coordination::work_order::CAP_COORDINATOR_AREA_RESTORE,
    micold_core::coordination::work_order::CAP_COORDINATOR_AREA_FILES,
    // It lays out a several-repository workspace root and starts a session there (#2778 M2).
    micold_core::coordination::work_order::CAP_WORKSPACE_PROVISION,
    // It keeps the flow of a task and runs its worker by it (#3060).
    micold_core::coordination::work_order::CAP_TASK_FLOW,
    // It tells which steps of a task's flow ran, when asked and at each change (#3061).
    micold_core::coordination::work_order::CAP_TASK_STEPS,
    // It holds one token per repository for a session there, and is handed them again (#2816).
    micold_core::coordination::work_order::CAP_WORKSPACE_ACCESS,
    // It tells what of a worker's work is saved nowhere else (#2915).
    micold_core::coordination::work_order::CAP_UNSAVED_WORK,
    // It stores the model and effort a session starts on before its first launch (#2811).
    micold_core::coordination::work_order::CAP_SESSION_PICKS,
    // It keeps its sessions from working while the orchestrator decides about its pod (#2996).
    micold_core::coordination::work_order::CAP_WORKER_HOLD,
    // It hands its token use over before its instance is deleted (#3141).
    micold_core::coordination::work_order::CAP_TOKEN_USE_DRAIN,
    // It hands a waiting message over during a turn, and tells when the agent has it (#3218).
    micold_core::coordination::work_order::CAP_SEND_NOW,
    // It renders draft comments without sending them, and marks them sent (#3178).
    micold_core::coordination::work_order::CAP_REVIEW_RENDER,
    micold_core::coordination::work_order::CAP_INTERRUPT_AND_SEND,
];

/// The project identities a link announces: every catalog project's but a coordinator state
/// area's, which belongs to no project (#2460 FR-018).
pub fn announced_identities(
    catalog: micold_core::platform::protocol::messages::CatalogSnapshot,
) -> Vec<micold_core::workspaces::project_identity::ProjectIdentity> {
    catalog
        .projects
        .into_iter()
        .filter(|p| p.area.is_none())
        .map(|p| p.identity)
        .collect()
}

/// Kind e2e only (#2126 M7, SC-012): a comma list that replaces the capabilities this daemon
/// announces, so the orchestrator meets a daemon of an older release on a lagging host. Unset
/// (production), the daemon announces everything it can do.
const CAPABILITIES_ENV: &str = "MICOLD_LINK_CAPABILITIES";

/// The capabilities announced: the names in `only` (the knob's value, split on commas) when it
/// names any, else all.
fn announced_capabilities(only: Option<&str>) -> BTreeSet<String> {
    let named: BTreeSet<String> = only
        .into_iter()
        .flat_map(|list| list.split(','))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if named.is_empty() {
        CAPABILITIES.iter().map(|c| (*c).to_owned()).collect()
    } else {
        named
    }
}

/// The announced capabilities, warning when the e2e knob overrides them.
fn announced_from_env() -> BTreeSet<String> {
    let knob = std::env::var(CAPABILITIES_ENV).ok();
    let announced = announced_capabilities(knob.as_deref());
    if knob.is_some() {
        tracing::warn!(
            ?announced,
            env = CAPABILITIES_ENV,
            "announcing overridden link capabilities; this knob is for e2e tests only"
        );
    }
    announced
}

#[cfg(test)]
mod capability_tests {
    use super::*;

    #[test]
    fn unset_announces_everything_and_a_list_announces_only_that() {
        assert!(announced_capabilities(None)
            .contains(micold_core::coordination::work_order::CAP_WORK_ORDER));
        assert_eq!(
            announced_capabilities(Some("sessions")),
            BTreeSet::from(["sessions".to_owned()])
        );
        assert_eq!(
            announced_capabilities(Some(" sessions , startup-edit/1,")),
            BTreeSet::from(["sessions".to_owned(), "startup-edit/1".to_owned()])
        );
        assert_eq!(
            announced_capabilities(Some("")),
            announced_capabilities(None)
        );
        assert_eq!(
            announced_capabilities(Some(" , ")),
            announced_capabilities(None)
        );
    }
}

/// This process's boot id: one fresh value per daemon process, announced on every link.
fn boot_id() -> String {
    static BOOT_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BOOT_ID
        .get_or_init(|| uuid::Uuid::new_v4().to_string())
        .clone()
}

/// What the status cell holds: the status, the orchestrator's sentence when it refused, when the
/// status was entered and how many dials reached the endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkState {
    /// Where the link stands.
    pub status: LinkStatus,
    /// The refusal's sentence (the orchestrator's message, or the refused `Hello`'s reason);
    /// empty for every other status.
    pub detail: String,
    /// When the link entered this status, in Unix seconds. A retry refused the same way again
    /// keeps the first refusal's time.
    pub since: u64,
    /// Dials that reached the endpoint, each counted when it begins.
    pub attempts: u64,
    /// The carrier: `unix` or `tls-websocket` (#1730).
    pub carrier: &'static str,
}

impl LinkState {
    /// The `link` object of `status.json` (FR-012).
    pub fn report(&self) -> LinkStatusReport {
        LinkStatusReport::new(&self.status, self.since, &self.detail).on(self.carrier)
    }
}

/// The running link task and its status cell.
pub struct LinkHandle {
    state: watch::Receiver<LinkState>,
    task: JoinHandle<()>,
}

impl LinkHandle {
    /// Where the link stands now.
    pub fn status(&self) -> LinkStatus {
        self.state.borrow().status.clone()
    }

    /// The whole status cell now.
    pub fn state(&self) -> LinkState {
        self.state.borrow().clone()
    }

    /// A receiver that wakes on each change of the cell.
    pub fn watch(&self) -> watch::Receiver<LinkState> {
        self.state.clone()
    }

    /// Whether the task has ended (it only does when aborted).
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    /// Stop dialling.
    pub fn abort(&self) {
        self.task.abort();
    }
}

/// Spawn the link task when `[orchestrator]` holds a certificate pair (TLS WebSocket, #1730) or
/// `[orchestrator_link]` is enabled with a usable endpoint; otherwise return before spawning or
/// opening anything (FR-010). Never awaited by the caller.
pub fn spawn(config: &Arc<DaemonConfig>) -> Option<LinkHandle> {
    spawn_with(config, announcement(config), None)
}

/// [`spawn`], announcing `announcement` instead of the one `config` gives (a test announces
/// another protocol version this way).
#[doc(hidden)]
pub fn spawn_as(config: &Arc<DaemonConfig>, announcement: LinkAnnouncement) -> Option<LinkHandle> {
    spawn_with(config, announcement, None)
}

/// [`spawn_as`], serving the orchestrator's routed clients with `state` (#1726); with none they
/// are ignored.
#[doc(hidden)]
pub fn spawn_with(
    config: &Arc<DaemonConfig>,
    announcement: LinkAnnouncement,
    served: Option<Arc<crate::platform::state::DaemonState>>,
) -> Option<LinkHandle> {
    let cert = match renew::LinkCert::from_config(config) {
        Ok(cert) => cert.map(Arc::new),
        Err(e) => {
            tracing::warn!(
                error = %e,
                "the enrolled certificate cannot be read; an enrolled daemon's link is refused until it can"
            );
            None
        }
    };
    spawn_certified(config, announcement, served, cert)
}

/// [`spawn_with`], reporting facts on `timing` instead of the contract's (#2452): a test shortens
/// the interval to see a report in milliseconds.
#[doc(hidden)]
pub fn spawn_timed(
    config: &Arc<DaemonConfig>,
    announcement: LinkAnnouncement,
    served: Option<Arc<crate::platform::state::DaemonState>>,
    timing: facts::FactsTiming,
) -> Option<LinkHandle> {
    let cert = match renew::LinkCert::from_config(config) {
        Ok(cert) => cert.map(Arc::new),
        Err(e) => {
            tracing::warn!(error = %e, "the enrolled certificate cannot be read");
            None
        }
    };
    spawn_link(
        config,
        announcement,
        served,
        BacklogBound::default(),
        cert,
        timing,
    )
}

/// [`spawn_with`], presenting `cert` at connect and renewing it over the link (#1729 M2); the
/// announcement gains the `cert-renew` capability.
#[doc(hidden)]
pub fn spawn_certified(
    config: &Arc<DaemonConfig>,
    mut announcement: LinkAnnouncement,
    served: Option<Arc<crate::platform::state::DaemonState>>,
    cert: Option<Arc<renew::LinkCert>>,
) -> Option<LinkHandle> {
    if cert.is_some() {
        announcement
            .capabilities
            .insert(micold_core::fleet::announce::CERT_RENEW_CAPABILITY.to_owned());
    }
    spawn_link(
        config,
        announcement,
        served,
        BacklogBound::default(),
        cert,
        facts::FactsTiming::default(),
    )
}

/// [`spawn_with`], keeping at most `bound` of each conn's unacknowledged output (#1730): a test
/// injects a tiny bound to overflow it.
#[doc(hidden)]
pub fn spawn_bounded(
    config: &Arc<DaemonConfig>,
    announcement: LinkAnnouncement,
    served: Option<Arc<crate::platform::state::DaemonState>>,
    bound: BacklogBound,
) -> Option<LinkHandle> {
    spawn_link(
        config,
        announcement,
        served,
        bound,
        None,
        facts::FactsTiming::default(),
    )
}

fn spawn_link(
    config: &Arc<DaemonConfig>,
    announcement: LinkAnnouncement,
    served: Option<Arc<crate::platform::state::DaemonState>>,
    bound: BacklogBound,
    cert: Option<Arc<renew::LinkCert>>,
    timing: facts::FactsTiming,
) -> Option<LinkHandle> {
    let carrier = carrier_of(config)?;
    let reporter = Reporter::new(carrier.name());
    let state = reporter.tx.subscribe();
    let task = tokio::spawn(run(
        carrier,
        announcement,
        reporter,
        served,
        bound,
        cert,
        timing,
    ));
    Some(LinkHandle { state, task })
}

/// What a link dials over.
enum Carrier {
    /// #1725's local socket.
    Unix(DialAddress),
    /// #1730's TLS WebSocket.
    Tls(tls::TlsTarget),
}

impl Carrier {
    fn name(&self) -> &'static str {
        match self {
            Self::Unix(_) => "unix",
            Self::Tls(_) => "tls-websocket",
        }
    }
}

/// The carrier `config` selects (plan, "Carrier selection"): `[orchestrator]` with a certificate
/// pair dials TLS WebSocket; `[orchestrator_link] enabled` the local socket; neither, nothing. An
/// `[orchestrator]` with no certificate pair yet waits for enrollment (#1729) and dials nothing.
fn carrier_of(config: &DaemonConfig) -> Option<Carrier> {
    let unix = config.orchestrator_link.as_ref().filter(|l| l.enabled);
    if let Some(orchestrator) = &config.orchestrator {
        return match tls::TlsTarget::of(orchestrator) {
            Some(target) => {
                if unix.is_some() {
                    tracing::warn!(
                        "both [orchestrator] and [orchestrator_link] are set (config check rule \
                         L2): dialling [orchestrator]"
                    );
                }
                Some(Carrier::Tls(target))
            }
            None if orchestrator.cert_file.is_none() || orchestrator.key_file.is_none() => {
                tracing::info!("orchestrator link awaiting enrollment: no certificate yet");
                None
            }
            None => {
                tracing::warn!("[orchestrator] needs an https url and a ca_file to dial");
                None
            }
        };
    }
    let link = unix?;
    // An empty socket is refused by `config check` (L1); a daemon started with one does not dial.
    if link
        .socket
        .as_ref()
        .is_some_and(|s| s.as_os_str().is_empty())
    {
        return None;
    }
    let endpoint = link_endpoint(link.socket.as_deref())
        .inspect_err(|e| {
            tracing::warn!(error = %e, "orchestrator link enabled but its endpoint cannot be resolved");
        })
        .ok()?;
    Some(Carrier::Unix(DialAddress::Local(endpoint)))
}

/// Whether a daemon of `config` dials an orchestrator, so runs outside local mode (#2126 M9).
pub fn orchestrated(config: &DaemonConfig) -> bool {
    carrier_of(config).is_some()
}

/// Spawn the link task for the configuration the daemon started with, if it has one.
pub fn spawn_for(state: &Arc<crate::platform::state::DaemonState>) -> Option<LinkHandle> {
    let config = state.config_current()?;
    if orchestrated(&config) {
        state.set_dials_orchestrator();
    }
    let announcement = announcement(&config);
    spawn_with(&config, announcement, Some(Arc::clone(state)))
}

/// What a daemon of `config` announces.
pub fn announcement(config: &DaemonConfig) -> LinkAnnouncement {
    LinkAnnouncement {
        format: micold_core::fleet::announce::ANNOUNCEMENT_FORMAT,
        id: config.wire_id(),
        kind: config.daemon.kind.into(),
        name: config.daemon.name.clone(),
        protocol_version: PROTOCOL_VERSION,
        capabilities: announced_from_env(),
        tenant: None,
        streams: Vec::new(),
        boot_id: Some(boot_id()),
        project_identities: Vec::new(),
    }
}

/// The delay before the next dial after a link that was up ended with the peer's close `code`
/// (#1742, FR-007): a close 1012 is the orchestrator draining, so the daemon redials a replica
/// within one second, `unit` of it, not after the loss delay; anything else keeps the loss delay.
fn delay_after_end(policy: &mut RetryPolicy, code: Option<u16>, unit: f64) -> std::time::Duration {
    // Either way the failure backoff starts again at one second.
    let loss = policy.after_loss();
    if code == Some(crate::fleet::carrier::ws_stream::CLOSE_GOING_AWAY) {
        return std::time::Duration::from_secs(1).mul_f64(unit.clamp(0.0, 1.0));
    }
    jittered(loss, unit)
}

/// A value in `0.0..1.0` for the jitter, from the standard library's per-process random state.
fn jitter_unit() -> f64 {
    let bits = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    (bits >> 11) as f64 / (1_u64 << 53) as f64
}

/// Now, in Unix seconds.
pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Sets the status cell and logs the settled states once each.
struct Reporter {
    tx: watch::Sender<LinkState>,
    /// The last settled (not `Linking`) state: a retry that ends the same way keeps its `since`
    /// and logs nothing.
    settled: LinkState,
}

impl Reporter {
    fn new(carrier: &'static str) -> Self {
        let settled = LinkState {
            status: LinkStatus::NotLinked,
            detail: String::new(),
            since: unix_now(),
            attempts: 0,
            carrier,
        };
        let (tx, _) = watch::channel(settled.clone());
        Self { tx, settled }
    }

    /// A dial reached the endpoint.
    fn linking(&mut self) {
        self.settled.attempts += 1;
        self.tx.send_replace(LinkState {
            status: LinkStatus::Linking,
            detail: String::new(),
            since: unix_now(),
            attempts: self.settled.attempts,
            carrier: self.settled.carrier,
        });
    }

    fn set(&mut self, status: LinkStatus, detail: &str) {
        let changed = status != self.settled.status || detail != self.settled.detail;
        if changed {
            let before = std::mem::replace(&mut self.settled.status, status.clone());
            self.settled.detail = detail.to_owned();
            self.settled.since = unix_now();
            Self::log(&before, &status, detail);
        }
        self.tx.send_replace(self.settled.clone());
    }

    /// One line per change of settled status (FR-012), none per retry.
    fn log(before: &LinkStatus, status: &LinkStatus, detail: &str) {
        if before == status {
            return;
        }
        match (before, status) {
            (LinkStatus::Linked, LinkStatus::NotLinked) => {
                tracing::warn!("orchestrator link lost");
            }
            // A refused daemon whose orchestrator then went away.
            (_, LinkStatus::NotLinked) => tracing::info!("orchestrator link not linked"),
            (_, LinkStatus::Linked) => tracing::info!("orchestrator link up"),
            (_, LinkStatus::TlsFailed(failure)) => tracing::warn!(
                reason = failure.word(),
                detail,
                "orchestrator link TLS failed"
            ),
            _ => tracing::warn!(state = status.name(), detail, "orchestrator link refused"),
        }
    }
}

async fn run(
    carrier: Carrier,
    announcement: LinkAnnouncement,
    report: Reporter,
    state: Option<Arc<crate::platform::state::DaemonState>>,
    bound: BacklogBound,
    cert: Option<Arc<renew::LinkCert>>,
    timing: facts::FactsTiming,
) {
    let mut link = Link {
        announcement,
        report,
        policy: RetryPolicy::new(),
        conns: dial::Conns::new(),
        parked_since: None,
        state,
        bound,
        cert,
        timing,
        kept_out: None,
    };
    loop {
        if link
            .parked_since
            .is_some_and(|since| since.elapsed() >= RESUME_WINDOW)
        {
            // The resume window is over: the conns end as a dropped socket ends a client.
            link.conns.clear();
            link.parked_since = None;
        }
        let delay = match &carrier {
            Carrier::Unix(address) => match dial_address(address).await {
                Ok(Some(stream)) => link.over(stream, false, None).await,
                // Nothing listens, or the dial failed: not an error to report.
                Ok(None) | Err(_) => link.unreachable(),
            },
            Carrier::Tls(target) => match link.dial(target).await {
                Ok(stream) => {
                    let closed = stream.peer_close();
                    link.over(stream, true, Some(closed)).await
                }
                Err(tls::DialError::Unreachable(e)) => {
                    tracing::debug!(error = %e, "orchestrator unreachable");
                    link.unreachable()
                }
                Err(tls::DialError::Tls(failure)) => {
                    let detail = failure.detail().to_owned();
                    link.report.set(LinkStatus::TlsFailed(failure), &detail);
                    jittered(link.policy.after_refusal(), jitter_unit())
                }
            },
        };
        tokio::time::sleep(delay).await;
    }
}

/// One link task's state across dials, whatever the carrier.
struct Link {
    announcement: LinkAnnouncement,
    report: Reporter,
    policy: RetryPolicy,
    /// The conns of the last link, parked for the next one to resume (#1730), and since when.
    conns: dial::Conns,
    parked_since: Option<tokio::time::Instant>,
    state: Option<Arc<crate::platform::state::DaemonState>>,
    bound: BacklogBound,
    /// The enrolled certificate, presented at connect and renewed over the link (#1729 M2).
    cert: Option<Arc<renew::LinkCert>>,
    /// How often it reports its facts, when the orchestrator keeps them (#2452).
    timing: facts::FactsTiming,
    /// Why the last return after an expiry failed, so a retry that fails the same way is silent.
    kept_out: Option<String>,
}

impl Link {
    /// Dial `target`, with a new certificate when ours expired while this daemon was off (#3064):
    /// over the link, which is where it is renewed, an expired one is refused for good.
    async fn dial(
        &mut self,
        target: &tls::TlsTarget,
    ) -> Result<
        crate::fleet::carrier::WsStream<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>,
        tls::DialError,
    > {
        if let (Some(cert), Some(url)) = (&self.cert, &target.enroll_url) {
            if unix_now() > cert.not_after() {
                match crate::access::enroll::re_enroll(url, &target.ca_file, cert).await {
                    Ok(()) => {
                        tracing::info!("the certificate had expired; enrolled again");
                        self.kept_out = None;
                    }
                    Err(e) => {
                        let why = e.to_string();
                        if self.kept_out.as_ref() != Some(&why) {
                            tracing::warn!(error = %why, "the certificate expired and no new one was given");
                        }
                        self.kept_out = Some(why);
                    }
                }
            }
        }
        tls::dial_tls_ws(target).await
    }

    /// Nothing answered the dial.
    fn unreachable(&mut self) -> std::time::Duration {
        self.report.set(LinkStatus::NotLinked, "");
        self.policy.after_failure()
    }

    /// Run the link over `stream` (a TLS one when `tls`) until it ends; the delay before the next
    /// dial.
    async fn over<S>(
        &mut self,
        stream: S,
        tls: bool,
        closed: Option<crate::fleet::carrier::ws_stream::PeerClose>,
    ) -> std::time::Duration
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    {
        self.report.linking();
        let announced = LinkAnnouncement {
            streams: self.conns.iter().map(|(id, c)| c.position(*id)).collect(),
            project_identities: self.state.as_ref().map_or_else(Vec::new, |state| {
                announced_identities(state.catalog_snapshot())
            }),
            ..self.announcement.clone()
        };
        match dial::attempt_caps(stream, &announced, self.cert.as_deref(), tls).await {
            Ok((Handshake::Linked(framed), listed)) => {
                let peer = listed
                    .contains(micold_core::coordination::work_order::CAP_MCP_PEER)
                    .then(|| announced.id.clone());
                let facts = micold_core::coordination::work_order::takes_daemon_facts(&listed)
                    .then_some(self.timing);
                let backup = area_backup::enabled(&listed, area_backup::BackupTiming::default());
                let token_use = token_use::enabled(&listed);
                let task_steps =
                    listed.contains(micold_core::coordination::work_order::CAP_TASK_STEPS);
                self.policy.on_linked();
                self.report.set(LinkStatus::Linked, "");
                self.parked_since = None;
                if let Some(state) = &self.state {
                    crate::sessions::resume_hold::linked(state, &listed).await;
                }
                let ended = dial::steady_peer(
                    framed,
                    self.state.clone(),
                    &mut self.conns,
                    self.bound,
                    self.cert.clone(),
                    peer,
                    dial::Pushes {
                        facts,
                        backup,
                        token_use,
                        task_steps,
                    },
                )
                .await;
                if let Err(e) = &ended {
                    tracing::debug!(error = %e, "orchestrator link ended");
                }
                if !self.conns.is_empty() {
                    self.parked_since = Some(tokio::time::Instant::now());
                }
                // Not a failure: the orchestrator closing 1012 is a rollout, and the link is simply
                // not linked until the redial (#1742, FR-007).
                self.report.set(LinkStatus::NotLinked, "");
                delay_after_end(
                    &mut self.policy,
                    closed.and_then(|closed| closed.code()),
                    jitter_unit(),
                )
            }
            Ok((Handshake::Refused { reason, message }, _)) => {
                // A revoked certificate passes TLS: the refusal says so (FR-011).
                let status = match reason {
                    RefuseReason::Revoked => LinkStatus::TlsFailed(TlsFailure::Revoked),
                    reason => LinkStatus::Refused(reason),
                };
                self.report.set(status, &message);
                jittered(self.policy.after_refusal(), jitter_unit())
            }
            Ok((Handshake::HelloRefused(detail), _)) => {
                self.report
                    .set(LinkStatus::HelloRefused(detail.clone()), &detail);
                jittered(self.policy.after_refusal(), jitter_unit())
            }
            Err(e) => {
                tracing::debug!(error = %e, "orchestrator dial failed");
                self.report.set(LinkStatus::NotLinked, "");
                self.policy.after_failure()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{delay_after_end, RetryPolicy, CAPABILITIES};

    /// #1742 T039 (US3, contracts/client-api.md *Daemon link*): a link closed 1012 redials after a
    /// delay in 0..=1 s, and the backoff for a failed dial starts again at one second; any other
    /// close keeps the loss delay (1 s to 1.2 s).
    #[test]
    fn a_close_1012_redials_within_a_second_and_any_other_keeps_the_loss_delay() {
        for (unit, expected) in [
            (0.0, Duration::ZERO),
            (0.25, Duration::from_millis(250)),
            (0.5, Duration::from_millis(500)),
            (1.0, Duration::from_secs(1)),
        ] {
            let mut policy = RetryPolicy::new();
            let delay = delay_after_end(&mut policy, Some(1012), unit);
            assert_eq!(delay, expected, "unit {unit}");
            // Dials that fail while the replica starts back off from one second.
            assert_eq!(policy.after_failure(), Duration::from_secs(2));
        }
        for code in [None, Some(1000), Some(1001), Some(4429)] {
            let delay = delay_after_end(&mut RetryPolicy::new(), code, 0.0);
            assert_eq!(delay, Duration::from_secs(1), "{code:?}");
            let delay = delay_after_end(&mut RetryPolicy::new(), code, 1.0);
            assert_eq!(delay, Duration::from_millis(1200), "{code:?}");
        }
    }

    /// #2206 FR-011: the link announces `permission-auto/1`, which the orchestrator's capability
    /// gate for an explicit Auto reads.
    #[test]
    fn the_announced_capabilities_include_permission_auto() {
        assert!(
            CAPABILITIES.contains(&"permission-auto/1"),
            "{CAPABILITIES:?}"
        );
    }

    /// #3218 FR-022: the link announces `send-now/1`, without which the orchestrator offers nothing.
    #[test]
    fn the_announced_capabilities_include_send_now() {
        assert!(CAPABILITIES.contains(&"send-now/1"), "{CAPABILITIES:?}");
    }

    /// #3218 US3: without `send-now/2` the orchestrator refuses **Interrupt and send now**.
    #[test]
    fn the_announced_capabilities_include_interrupt_and_send() {
        assert!(CAPABILITIES.contains(&"send-now/2"), "{CAPABILITIES:?}");
    }

    /// #2460 M5: the link announces `coordinator-area-restore/1`, the one thing that lets the
    /// orchestrator send it a restore.
    #[test]
    fn the_announced_capabilities_include_the_area_restore() {
        assert!(
            CAPABILITIES.contains(&"coordinator-area-restore/1"),
            "{CAPABILITIES:?}"
        );
    }
}
