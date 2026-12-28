//! How a start learns that its daemon linked (`AwaitLink`) and how it gets the daemon's enrollment
//! token (`StartLinked`) (#1957, contracts/provisioner.md, start sequence 3 and 4).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::access::auth::UserId;
use micold_core::access::enroll::{CreateRefusal, CreateToken, Endpoints, EnrollmentService};
use micold_core::access::redact::Secret;
use micold_core::fleet::provisioning::{FailureCause, LinkRefusedReason, ProvisionFailure, Step};
use micold_core::platform::cancel::CancelToken;
use micold_core::platform::protocol::routing::WireDaemonId;
use tokio::sync::oneshot;

use super::supervisor::Clock;

/// How the orchestrator answered a provisioned daemon's link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkOutcome {
    /// The daemon linked and its version is supported.
    Accepted,
    /// The daemon linked and was refused.
    Refused(LinkRefusedReason),
}

/// The link layer reports each provisioned daemon's link here; a start waits for it.
#[derive(Default)]
pub struct LinkOutcomeSink {
    waiting: Mutex<HashMap<String, oneshot::Sender<LinkOutcome>>>,
    /// The daemons that linked while nobody waited: one whose start an orchestrator's restart
    /// interrupted may link again before that start is resumed (#2915).
    early: Mutex<HashSet<String>>,
}

/// What a start awaits after [`LinkOutcomeSink::expect`].
pub struct LinkWait(oneshot::Receiver<LinkOutcome>);

impl LinkOutcomeSink {
    /// An empty sink.
    pub fn new() -> Self {
        Self::default()
    }

    /// A start is about to start `daemon_id`'s daemon: register before it can link, so no link is
    /// missed. A second wait on the same daemon replaces the first. A link that came before counts,
    /// unless it was forgotten ([`Self::forget`]).
    pub fn expect(&self, daemon_id: &str) -> LinkWait {
        let (tx, rx) = oneshot::channel();
        let mut waiting = self.waiting.lock().unwrap_or_else(|p| p.into_inner());
        if self.early().remove(daemon_id) {
            let _ = tx.send(LinkOutcome::Accepted);
        } else {
            waiting.insert(daemon_id.to_owned(), tx);
        }
        LinkWait(rx)
    }

    /// The next start of `daemon_id` makes its daemon anew: a link of the one before is not its.
    pub fn forget(&self, daemon_id: &str) {
        self.early().remove(daemon_id);
    }

    /// Whether `daemon_id` linked while nobody waited for it; asked once per link (#3074 FR-013).
    pub fn take_early(&self, daemon_id: &str) -> bool {
        self.early().remove(daemon_id)
    }

    fn early(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.early.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Daemon `daemon_id` linked with `outcome`. `true` when a start was waiting for it; a daemon
    /// that links by itself (nobody waiting) is the normal case and answers `false`.
    pub fn report(&self, daemon_id: &str, outcome: LinkOutcome) -> bool {
        let mut waiting = self.waiting.lock().unwrap_or_else(|p| p.into_inner());
        let accepted = outcome == LinkOutcome::Accepted;
        let waiter = waiting.remove(daemon_id);
        let told = waiter.is_some_and(|tx| tx.send(outcome).is_ok());
        if accepted && !told {
            self.early().insert(daemon_id.to_owned());
        }
        told
    }
}

impl LinkWait {
    /// Wait up to `bound` (`StepBounds.start`) for the link. `Ok` when it was accepted; otherwise
    /// the failure of the step it belongs to: `LinkTimeout` at `Start`, a refusal at
    /// `VersionCheck`, `Cancelled` when `cancel` fires.
    pub async fn wait(self, bound: Duration, cancel: &CancelToken) -> Result<(), ProvisionFailure> {
        let fail = |step, cause| ProvisionFailure::new(step, cause);
        tokio::select! {
            () = cancel.cancelled() => Err(fail(Step::AwaitLink, FailureCause::Cancelled)),
            reported = tokio::time::timeout(bound, self.0) => match reported {
                Ok(Ok(LinkOutcome::Accepted)) => Ok(()),
                Ok(Ok(LinkOutcome::Refused(reason))) => {
                    Err(fail(Step::VersionCheck, FailureCause::LinkRefused(reason)))
                }
                Ok(Err(_)) | Err(_) => Err(fail(Step::AwaitLink, FailureCause::LinkTimeout)),
            },
        }
    }
}

/// What `StartLinked` writes to the target so the daemon enrolls itself.
pub struct EnrollmentGrant {
    /// The orchestrator's public URL.
    pub url: String,
    /// The enrollment URL.
    pub enroll_url: String,
    /// The CA fingerprint the daemon pins.
    pub ca_sha256: String,
    /// The token, single use and bound to the daemon's id. Never printed.
    pub token: Secret<String>,
}

/// Why no token was minted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MintError {
    /// The id is not a valid daemon id.
    BadDaemonId,
    /// The daemon already enrolled: its volume holds the certificate, so it needs no token.
    Enrolled,
    /// The store failed.
    Refused(String),
}

/// Mints and revokes the enrollment tokens of provisioned daemons.
pub trait EnrollmentMinter: Send + Sync {
    /// A token for `daemon_id`, valid for that id only and for one enrollment. Any earlier unused
    /// token of the daemon is revoked.
    fn mint<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, Result<EnrollmentGrant, MintError>>;
    /// Revoke what [`EnrollmentMinter::mint`] gave `daemon_id` when it is still unused.
    fn revoke_unused<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, ()>;
    /// Whether `daemon_id` enrolled and its certificate has expired (#3064); `false` when that
    /// cannot be told.
    fn expired<'a>(&'a self, _daemon_id: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async { false })
    }
    /// Whether `daemon_id` enrolled, also when it never linked (#3074 FR-027): its certificate is on
    /// its volume, and an id enrolls once. `true` when that cannot be told.
    fn enrolled<'a>(&'a self, _daemon_id: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async { true })
    }
}

/// The token lifetime of a provisioned daemon, seconds: long enough for a slow copy of the build.
const GRANT_TTL_SECS: u64 = 3600;

/// [`EnrollmentMinter`] over the enrollment service (`enroll_api.rs`, `tokens`).
pub struct ServiceMinter {
    service: Arc<EnrollmentService>,
    endpoints: Endpoints,
    actor: UserId,
    clock: Clock,
    /// Daemon id to the id of the token minted for it.
    minted: Mutex<HashMap<String, String>>,
}

impl ServiceMinter {
    /// A minter over `service` naming `endpoints`, acting as `actor` in the audit trail.
    pub fn new(
        service: Arc<EnrollmentService>,
        endpoints: Endpoints,
        actor: UserId,
        clock: Clock,
    ) -> Self {
        Self {
            service,
            endpoints,
            actor,
            clock,
            minted: Mutex::default(),
        }
    }

    fn take_minted(&self, daemon_id: &str) -> Option<String> {
        self.minted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(daemon_id)
    }

    /// Revoke the pending token `token_id`; an already spent one is fine.
    async fn revoke(&self, token_id: String) {
        let (service, actor, now) = (
            Arc::clone(&self.service),
            self.actor.clone(),
            (self.clock)(),
        );
        let _ = tokio::task::spawn_blocking(move || {
            let _ = service.revoke_pending_token(&actor, &token_id, now);
        })
        .await;
    }
}

impl EnrollmentMinter for ServiceMinter {
    fn mint<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, Result<EnrollmentGrant, MintError>> {
        Box::pin(async move {
            let bound = WireDaemonId::new(daemon_id).map_err(|_| MintError::BadDaemonId)?;
            if let Some(old) = self.take_minted(daemon_id) {
                self.revoke(old).await;
            }
            let request = CreateToken {
                ttl_secs: Some(GRANT_TTL_SECS),
                label: Some(format!("provisioned {daemon_id}")),
                bound_daemon_id: Some(bound),
            };
            let (service, actor, now) = (
                Arc::clone(&self.service),
                self.actor.clone(),
                (self.clock)(),
            );
            let created =
                tokio::task::spawn_blocking(move || service.create(&actor, &request, now))
                    .await
                    .map_err(|e| MintError::Refused(e.to_string()))?
                    .map_err(|e| match e {
                        CreateRefusal::DaemonEnrolled => MintError::Enrolled,
                        other => MintError::Refused(format!("{other:?}")),
                    })?;
            self.minted
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(daemon_id.to_owned(), created.token_id);
            Ok(EnrollmentGrant {
                url: self.endpoints.url.clone(),
                enroll_url: self.endpoints.enroll_url.clone(),
                ca_sha256: self.service.ca().fingerprint().to_owned(),
                token: Secret::new(created.token),
            })
        })
    }

    fn revoke_unused<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Some(token_id) = self.take_minted(daemon_id) {
                self.revoke(token_id).await;
            }
        })
    }

    fn enrolled<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, bool> {
        let service = Arc::clone(&self.service);
        Box::pin(async move {
            let Ok(id) = WireDaemonId::new(daemon_id) else {
                return true;
            };
            let enrolled = tokio::task::spawn_blocking(move || service.enrolled(&id)).await;
            !matches!(enrolled, Ok(Ok(None)))
        })
    }

    fn expired<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, bool> {
        let (service, now) = (Arc::clone(&self.service), (self.clock)());
        Box::pin(async move {
            let Ok(id) = WireDaemonId::new(daemon_id) else {
                return false;
            };
            let expired = tokio::task::spawn_blocking(move || service.is_expired(&id, now)).await;
            matches!(expired, Ok(Ok(true)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUND: Duration = Duration::from_secs(30);

    fn mismatch() -> LinkRefusedReason {
        LinkRefusedReason::VersionMismatch {
            found: "1.0".into(),
            supported: vec!["2.0".into()],
        }
    }

    #[tokio::test]
    async fn an_accepted_link_ends_the_wait() {
        let sink = LinkOutcomeSink::new();
        let wait = sink.expect("d1");
        assert!(sink.report("d1", LinkOutcome::Accepted));
        assert_eq!(wait.wait(BOUND, &CancelToken::new()).await, Ok(()));
    }

    #[tokio::test]
    async fn a_refused_version_fails_at_the_version_check_with_both_versions() {
        let sink = LinkOutcomeSink::new();
        let wait = sink.expect("d1");
        sink.report("d1", LinkOutcome::Refused(mismatch()));
        let failure = wait.wait(BOUND, &CancelToken::new()).await.unwrap_err();
        assert_eq!(failure.step, Step::VersionCheck);
        assert_eq!(failure.cause, FailureCause::LinkRefused(mismatch()));
    }

    #[tokio::test(start_paused = true)]
    async fn no_link_within_the_bound_is_a_link_timeout() {
        let sink = LinkOutcomeSink::new();
        let failure = sink
            .expect("d1")
            .wait(BOUND, &CancelToken::new())
            .await
            .unwrap_err();
        assert_eq!(
            (failure.step, failure.cause),
            (Step::AwaitLink, FailureCause::LinkTimeout)
        );
    }

    #[tokio::test]
    async fn a_cancel_ends_the_wait() {
        let sink = LinkOutcomeSink::new();
        let (cancel, wait) = (CancelToken::new(), sink.expect("d1"));
        cancel.cancel();
        let failure = wait.wait(BOUND, &cancel).await.unwrap_err();
        assert_eq!(failure.cause, FailureCause::Cancelled);
    }

    /// #2915: a daemon that linked again before its interrupted start is resumed is not waited for
    /// until the bound, at which its pod would be deleted under it.
    #[tokio::test(start_paused = true)]
    async fn a_link_before_the_wait_counts_once() {
        let sink = LinkOutcomeSink::new();
        assert!(!sink.report("d1", LinkOutcome::Accepted));
        let linked = sink.expect("d1").wait(BOUND, &CancelToken::new()).await;
        assert_eq!(linked, Ok(()));
        let again = sink.expect("d1").wait(BOUND, &CancelToken::new()).await;
        assert_eq!(again.unwrap_err().cause, FailureCause::LinkTimeout);
    }

    #[test]
    fn a_link_nobody_waits_for_is_not_reported_and_a_report_is_heard_once() {
        let sink = LinkOutcomeSink::new();
        assert!(!sink.report("d1", LinkOutcome::Accepted));
        sink.forget("d1");
        let _wait = sink.expect("d1");
        assert!(sink.report("d1", LinkOutcome::Accepted));
        assert!(!sink.report("d1", LinkOutcome::Accepted));
    }
}
