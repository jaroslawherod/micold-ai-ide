//! The listener's enrolment endpoint on the orchestrator (#2689, FR-006, FR-012,
//! contracts/listener-enrollment.md): `POST /listener/v1/enrollment` and `GET /listener/v1/healthz`,
//! served on the enrollment listener only when the listener is enabled. Bearer-guarded with the
//! listener credential (constant-time compare). The minted token is only in the `200` body: never
//! logged, never in an error, status or audit record.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use serde::Deserialize;

use super::provisioning::{EnrollmentMinter, MintError};
use crate::platform::http_min;

/// The route prefix this module answers.
pub const PREFIX: &str = "/listener/v1";
/// The longest request body accepted.
const MAX_BODY: usize = 4 * 1024;
/// One call per daemon id per this long; more is `429`.
const PER_INSTANCE: Duration = Duration::from_secs(1);

/// Where a daemon id stands for the listener's enrolment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonStanding {
    /// A provisioned row in state Starting, without a certificate: a token may be minted.
    Starting,
    /// The daemon holds a certificate: `409 already_enrolled`.
    Enrolled,
    /// No Starting row (or it belongs to nobody): `404 unknown_daemon`.
    Unknown,
}

/// Answers where a daemon id stands (the provisioned-daemon rows and the enrolment store).
pub trait DaemonLookup: Send + Sync {
    /// The standing of `daemon_id`.
    fn standing<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, DaemonStanding>;

    /// The listener asked to enrol `daemon_id` on a volume it just made new, while the daemon holds
    /// a certificate: its certificate and area were on the old volume, so the daemon is lost.
    /// Records it where its owner looks (a coordinator replaces it at once). Nothing by default.
    fn volume_replaced<'a>(&'a self, _daemon_id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// [`DaemonLookup`] over the `provisioned_daemons` rows and the enrolment store.
pub struct StoreLookup {
    rows: Arc<crate::fleet::provisioned_store::SqlProvisionedStore>,
    enrollment: Arc<micold_core::access::enroll::EnrollmentService>,
}

impl StoreLookup {
    /// A lookup over `rows` and `enrollment`.
    pub fn new(
        rows: Arc<crate::fleet::provisioned_store::SqlProvisionedStore>,
        enrollment: Arc<micold_core::access::enroll::EnrollmentService>,
    ) -> Self {
        Self { rows, enrollment }
    }
}

impl DaemonLookup for StoreLookup {
    fn standing<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, DaemonStanding> {
        use micold_core::fleet::provisioning::ProvisionState;
        use micold_core::platform::protocol::routing::WireDaemonId;
        let (rows, enrollment, id) = (
            Arc::clone(&self.rows),
            Arc::clone(&self.enrollment),
            daemon_id.to_owned(),
        );
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let Ok(wire) = WireDaemonId::new(&id) else {
                    return DaemonStanding::Unknown;
                };
                if matches!(enrollment.enrolled(&wire), Ok(Some(_))) {
                    return DaemonStanding::Enrolled;
                }
                match rows.get(&id) {
                    Ok(Some(row)) if matches!(row.state, ProvisionState::Starting { .. }) => {
                        DaemonStanding::Starting
                    }
                    _ => DaemonStanding::Unknown,
                }
            })
            .await
            .unwrap_or(DaemonStanding::Unknown)
        })
    }

    fn volume_replaced<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, ()> {
        use micold_core::fleet::provisioning::{FailureRecord, ProvisionState, Step};
        let (rows, id) = (Arc::clone(&self.rows), daemon_id.to_owned());
        Box::pin(async move {
            let _ = tokio::task::spawn_blocking(move || {
                let state = ProvisionState::Failed {
                    failure: FailureRecord {
                        step: Step::AwaitPod,
                        cause: micold_core::fleet::upkeep::CAUSE_VOLUME_REPLACED.to_owned(),
                        reason: "the daemon's volume was replaced and it cannot enrol again"
                            .to_owned(),
                        elapsed_ms: 0,
                    },
                };
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                if let Err(error) = rows.set_state(&id, &state, None, now) {
                    tracing::warn!(daemon = %id, %error, "listener endpoint: the lost volume was not recorded");
                }
            })
            .await;
        })
    }
}

/// The endpoint's state.
pub struct ListenerApi {
    credential: Vec<u8>,
    lookup: Arc<dyn DaemonLookup>,
    minter: Arc<dyn EnrollmentMinter>,
    last_call: Mutex<HashMap<String, Instant>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EnrollmentRequest {
    daemon_id: String,
    /// The listener made the daemon's volume just now: an enrolled daemon has lost its certificate.
    #[serde(default)]
    new_volume: bool,
}

impl ListenerApi {
    /// An endpoint guarded by `credential` (trimmed), minting through `minter` for the ids
    /// `lookup` calls Starting.
    pub fn new(
        credential: &str,
        lookup: Arc<dyn DaemonLookup>,
        minter: Arc<dyn EnrollmentMinter>,
    ) -> Self {
        Self {
            credential: credential.trim().as_bytes().to_vec(),
            lookup,
            minter,
            last_call: Mutex::default(),
        }
    }

    /// Whether `path` belongs to this endpoint.
    pub fn owns(path: &str) -> bool {
        path == PREFIX || path.starts_with(&format!("{PREFIX}/"))
    }

    fn authorized(&self, header: Option<&str>) -> bool {
        let Some(given) = header.and_then(|h| h.strip_prefix("Bearer ")) else {
            return false;
        };
        let given = given.trim().as_bytes();
        !self.credential.is_empty() && constant_time_eq(given, &self.credential)
    }

    /// `true` when `daemon_id` was asked for less than a second ago (and records this call).
    fn too_soon(&self, daemon_id: &str) -> bool {
        let now = Instant::now();
        let mut calls = self
            .last_call
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        calls.retain(|_, at| now.duration_since(*at) < PER_INSTANCE);
        if calls.contains_key(daemon_id) {
            return true;
        }
        calls.insert(daemon_id.to_owned(), now);
        false
    }

    /// Answer one request: `method`, `path`, the `Authorization` header and the body.
    pub async fn handle(
        &self,
        method: &str,
        path: &str,
        authorization: Option<&str>,
        body: &[u8],
    ) -> (u16, String) {
        if !self.authorized(authorization) {
            tracing::warn!(path, "listener endpoint: bad or missing credential");
            return (401, http_min::error_body("unauthorized"));
        }
        match (method, path) {
            ("GET", "/listener/v1/healthz") => (200, "{}".to_owned()),
            ("POST", "/listener/v1/enrollment") => self.enrollment(body).await,
            _ => (404, http_min::error_body("not_found")),
        }
    }

    async fn enrollment(&self, body: &[u8]) -> (u16, String) {
        if body.len() > MAX_BODY {
            return (413, http_min::error_body("too_large"));
        }
        let Ok(request) = serde_json::from_slice::<EnrollmentRequest>(body) else {
            return (400, http_min::error_body("malformed_request"));
        };
        let id = request.daemon_id.clone();
        if self.too_soon(&id) {
            return (429, http_min::error_body("rate_limited"));
        }
        match self.lookup.standing(&id).await {
            DaemonStanding::Unknown => return (404, http_min::error_body("unknown_daemon")),
            DaemonStanding::Enrolled => {
                if request.new_volume {
                    tracing::warn!(daemon = %id, "listener endpoint: an enrolled daemon's volume was replaced");
                    self.lookup.volume_replaced(&id).await;
                }
                return (409, http_min::error_body("already_enrolled"));
            }
            DaemonStanding::Starting => {}
        }
        match self.minter.mint(&id).await {
            Ok(grant) => {
                tracing::info!(daemon = %id, "listener enrolment token minted");
                let body = serde_json::json!({
                    "enrollUrl": grant.enroll_url,
                    "caSha256": grant.ca_sha256,
                    "token": grant.token.expose(),
                    "expiresAt": serde_json::Value::Null,
                });
                (200, body.to_string())
            }
            Err(MintError::BadDaemonId) => (404, http_min::error_body("unknown_daemon")),
            Err(MintError::Enrolled) => (409, http_min::error_body("already_enrolled")),
            Err(MintError::Refused(reason)) => {
                tracing::warn!(daemon = %id, reason = %reason, "listener enrolment refused");
                (409, http_min::error_body("already_enrolled"))
            }
        }
    }
}

/// Equal length and bytes, without an early exit on the first difference.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::constant_time_eq;

    #[test]
    fn constant_time_eq_compares_length_and_bytes() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }
}
