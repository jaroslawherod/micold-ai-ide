//! The Owner's enrollment requests of the client API (#1729, FR-019..FR-022): create, list and
//! revoke enrollment tokens, revoke a daemon, and the certificate state the Daemons list shows.
//! The service's stores block, so each call runs on a blocking thread. Who may ask is decided
//! before it gets here (`authz::may_manage_enrollment`).

use std::collections::HashMap;
use std::sync::Arc;

use micold_core::access::auth::UserId;
use micold_core::access::enroll::{
    CertState, CreateRefusal, CreateToken, EnrollmentService, RevokeTokenRefusal,
};
use micold_core::platform::client_api::messages::{
    CreatedEnrollmentToken, DaemonCert, DaemonDetail, EnrollmentTokenRow, ErrorCode,
};
use micold_core::platform::protocol::routing::WireDaemonId;

use crate::fleet::directory::ApiError;

/// What an Owner asked of `create_enrollment_token`.
pub struct NewToken {
    /// Seconds it stays valid.
    pub ttl_seconds: Option<u64>,
    /// A note.
    pub label: Option<String>,
    /// The daemon id it enrolls.
    pub bound_daemon_id: Option<String>,
}

/// Run `call` on a blocking thread.
async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(call).await.unwrap_or_else(|_| {
        Err(ApiError::new(
            ErrorCode::Internal,
            "the enrollment task failed",
        ))
    })
}

fn store_failed(error: impl std::fmt::Display) -> ApiError {
    tracing::error!(%error, "the enrollment store failed");
    ApiError::new(ErrorCode::Internal, "the enrollment store failed")
}

fn actor_id(actor: &str) -> Result<UserId, ApiError> {
    UserId::new(actor).map_err(store_failed)
}

fn daemon_id(text: &str) -> Result<WireDaemonId, ApiError> {
    text.parse().map_err(|_| {
        ApiError::refused(
            "invalid_daemon_id",
            "that is not a daemon id the orchestrator issues",
        )
    })
}

/// The command a daemon's operator runs for the token whose secret goes in `~/enroll.token`.
fn command(enroll_url: &str, ca_sha256: &str) -> String {
    format!(
        "micold-daemon enroll --enroll-url {enroll_url} --ca-sha256 {ca_sha256} \
         --token-file ~/enroll.token"
    )
}

/// The same enrollment as the `[orchestrator]` keys of `daemon.toml` (daemon-configuration.md);
/// the token file is an absolute path the operator chooses.
fn config_line(url: &str, enroll_url: &str, ca_sha256: &str) -> String {
    format!(
        "[orchestrator]\nurl = \"{url}\"\nenroll_url = \"{enroll_url}\"\nca_sha256 = \"{ca_sha256}\"\n\
         enrollment_token_file = \"/path/to/enroll.token\""
    )
}

/// Create a token for `actor`; the reply is the only place the secret appears.
pub async fn create(
    service: Arc<EnrollmentService>,
    actor: &str,
    request: NewToken,
    now: u64,
) -> Result<CreatedEnrollmentToken, ApiError> {
    let owner = actor_id(actor)?;
    blocking(move || {
        let Some(endpoints) = service.endpoints() else {
            return Err(ApiError::refused(
                "enroll_not_configured",
                "the orchestrator has no enrollment address: start it with --enroll-listen",
            ));
        };
        let bound = request
            .bound_daemon_id
            .as_deref()
            .map(daemon_id)
            .transpose()?;
        let created = service
            .create(
                &owner,
                &CreateToken {
                    ttl_secs: request.ttl_seconds,
                    label: request.label,
                    bound_daemon_id: bound,
                },
                now,
            )
            .map_err(|refusal| match refusal {
                CreateRefusal::TtlOutOfRange => {
                    ApiError::refused("ttl_out_of_range", "a token lives 5 minutes to 24 hours")
                }
                CreateRefusal::BadLabel => ApiError::refused(
                    "invalid_label",
                    "a label is at most 80 characters and has no control character",
                ),
                CreateRefusal::DaemonEnrolled => {
                    ApiError::refused("daemon_enrolled", "that daemon id is already enrolled")
                }
                CreateRefusal::Failed(reason) => store_failed(reason),
            })?;
        let ca_sha256 = service.ca().fingerprint().to_owned();
        Ok(CreatedEnrollmentToken {
            command: command(&endpoints.enroll_url, &ca_sha256),
            config_line: config_line(&endpoints.url, &endpoints.enroll_url, &ca_sha256),
            token_id: created.token_id,
            token: created.token,
            expires_at: created.expires_at,
            url: endpoints.url.clone(),
            enroll_url: endpoints.enroll_url.clone(),
            ca_sha256,
        })
    })
    .await
}

/// Every token, newest first, with its state at `now`.
pub async fn list(
    service: Arc<EnrollmentService>,
    now: u64,
) -> Result<Vec<EnrollmentTokenRow>, ApiError> {
    blocking(move || {
        Ok(service
            .list()
            .map_err(store_failed)?
            .into_iter()
            .map(|row| EnrollmentTokenRow {
                state: row.state(now).as_str().to_owned(),
                token_id: row.token_id,
                created_by: row.created_by.map(|user| user.as_str().to_owned()),
                created_at: row.created_at,
                expires_at: row.expires_at,
                label: row.label,
                used_by_daemon: row.used_by_daemon.map(|id| id.as_str().to_owned()),
            })
            .collect())
    })
    .await
}

/// Revoke the pending token `token_id`.
pub async fn revoke_token(
    service: Arc<EnrollmentService>,
    actor: &str,
    token_id: String,
    now: u64,
) -> Result<(), ApiError> {
    let owner = actor_id(actor)?;
    blocking(move || {
        service
            .revoke_pending_token(&owner, &token_id, now)
            .map_err(|refusal| match refusal {
                RevokeTokenRefusal::Unknown => {
                    ApiError::new(ErrorCode::NotFound, "no such enrollment token")
                }
                RevokeTokenRefusal::NotPending => ApiError::refused(
                    "not_pending",
                    "only a pending token is revoked: this one was used, revoked or expired",
                ),
                RevokeTokenRefusal::Failed(reason) => store_failed(reason),
            })
    })
    .await
}

/// Revoke an enrolled daemon and close its links.
pub async fn revoke_daemon(
    service: Arc<EnrollmentService>,
    actor: &str,
    daemon: &str,
    reason: String,
    now: u64,
) -> Result<(), ApiError> {
    let owner = actor_id(actor)?;
    let id = daemon_id(daemon)?;
    blocking(move || {
        if service.enrolled(&id).map_err(store_failed)?.is_none() {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                "no enrolled daemon has that id",
            ));
        }
        service
            .revoke_daemon(&owner, &id, reason.trim(), now)
            .map(|_| ())
            .map_err(store_failed)
    })
    .await
}

/// `details` with each enrolled daemon's certificate, as of `now`.
pub async fn with_certs(
    service: Option<Arc<EnrollmentService>>,
    mut details: Vec<DaemonDetail>,
    now: u64,
) -> Result<Vec<DaemonDetail>, ApiError> {
    let Some(service) = service else {
        return Ok(details);
    };
    let states: HashMap<WireDaemonId, (CertState, u64)> =
        blocking(move || service.cert_states(now).map_err(store_failed)).await?;
    for detail in &mut details {
        let known = detail.id.parse::<WireDaemonId>().ok();
        if let Some((state, expires_at)) = known.and_then(|id| states.get(&id).copied()) {
            detail.cert = Some(DaemonCert {
                state: state.as_str().to_owned(),
                expires_at: Some(expires_at),
            });
        }
    }
    Ok(details)
}
