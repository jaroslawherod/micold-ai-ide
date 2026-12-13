//! `provision_daemon` (#1731): mint a token bound to a daemon id, render its `daemon.toml` and
//! deliver both to the placement the Owner named. Who may ask is decided before it gets here
//! (`authz::may_manage_enrollment`). The token travels only to the placement: it is in no reply,
//! log line or audit entry (FR-003), and a failed delivery revokes it (FR-009).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use futures_util::FutureExt;
use micold_core::client_api::messages::{DaemonProvisioned, ProvisionPlacement};
use micold_core::orchestrator::enroll::{CreateRefusal, CreateToken, EnrollmentService};
use micold_core::orchestrator::provisioning::{
    render_daemon_toml, DaemonTomlInput, DeliveryAttempt, DeliveryLog, Placement, TOKEN_FILE_NAME,
};
use micold_core::orchestrator::redact::scrub_secrets;
use micold_core::orchestrator::UserId;
use micold_core::protocol::routing::WireDaemonId;

use super::directory::ApiError;

/// The file the daemon reads its configuration from, beside its `secrets` directory.
const CONFIG_FILE_NAME: &str = "daemon.toml";

/// What a provisioning needs besides the enrollment service: where host daemons are kept and the
/// in-memory record of delivery attempts (FR-012).
#[derive(Debug)]
pub struct Provisioner {
    host_dir: PathBuf,
    log: Arc<DeliveryLog>,
}

impl Provisioner {
    /// Host daemons are delivered under `host_dir/<daemon id>/`.
    pub fn new(host_dir: PathBuf) -> Self {
        Self {
            host_dir,
            log: Arc::default(),
        }
    }

    /// The delivery attempts, for the daemon list.
    pub fn log(&self) -> &Arc<DeliveryLog> {
        &self.log
    }
}

/// A delivery that did not complete: the step and why, never a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryFailure {
    /// The step that failed (`config`, `token`).
    pub step: String,
    /// Why.
    pub reason: String,
}

/// A place a daemon's configuration and token are delivered to.
pub trait PlacementTarget: Send + Sync {
    /// The kind's wire name.
    fn kind(&self) -> &'static str;
    /// The absolute path the delivered token file has on the placement.
    fn token_file(&self) -> String;
    /// Deliver `config` and `token`; the paths delivered, or the failing step. A retry replaces
    /// what an earlier attempt left.
    fn deliver<'a>(
        &'a self,
        config: &'a str,
        token: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, DeliveryFailure>>;
}

/// The orchestrator's own host: files written locally, 0600, by this process's user.
struct HostTarget {
    dir: PathBuf,
}

impl PlacementTarget for HostTarget {
    fn kind(&self) -> &'static str {
        "host"
    }

    fn token_file(&self) -> String {
        self.dir.join(TOKEN_FILE_NAME).display().to_string()
    }

    fn deliver<'a>(
        &'a self,
        config: &'a str,
        token: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, DeliveryFailure>> {
        let dir = self.dir.clone();
        let (config, token) = (config.to_owned(), token.to_owned());
        async move {
            tokio::task::spawn_blocking(move || {
                // The token first: a config that names a missing token file never exists.
                let token_path = dir.join(TOKEN_FILE_NAME);
                write_private(&token_path, token.as_bytes()).map_err(|e| failure("token", &e))?;
                let config_path = dir.join(CONFIG_FILE_NAME);
                write_private(&config_path, config.as_bytes())
                    .map_err(|e| failure("config", &e))?;
                Ok(vec![
                    config_path.display().to_string(),
                    token_path.display().to_string(),
                ])
            })
            .await
            .unwrap_or_else(|_| {
                Err(DeliveryFailure {
                    step: "config".to_owned(),
                    reason: "the delivery task failed".to_owned(),
                })
            })
        }
        .boxed()
    }
}

fn failure(step: &str, error: &std::io::Error) -> DeliveryFailure {
    DeliveryFailure {
        step: step.to_owned(),
        reason: scrub_secrets(&error.to_string()),
    }
}

/// Write `bytes` to `path` (parents made 0700), replacing it: a sibling file created 0600
/// exclusively, then renamed, so the content is never readable by anyone else.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path.parent().unwrap_or(Path::new("."));
    create_private_dir(parent)?;
    let temp = parent.join(format!(".{}.part", std::process::id()));
    let _ = std::fs::remove_file(&temp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let moved = written.and_then(|()| std::fs::rename(&temp, path));
    if moved.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    moved
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// The target of `placement` for `daemon`, or why it is refused.
fn target_of(
    provisioner: &Provisioner,
    daemon: &WireDaemonId,
    placement: &ProvisionPlacement,
) -> Result<Box<dyn PlacementTarget>, ApiError> {
    let invalid = |reason: String| ApiError::refused("invalid_placement", reason);
    match Placement::from_wire(placement).map_err(|e| invalid(e.0))? {
        Placement::Host => Ok(Box::new(HostTarget {
            dir: provisioner.host_dir.join(daemon.as_str()),
        })),
        other => Err(invalid(format!(
            "provisioning a {} daemon is not available yet",
            other.kind()
        ))),
    }
}

/// The daemon id, refused unless it is one the orchestrator issues and is safe as a file name.
fn daemon_id(text: &str) -> Result<WireDaemonId, ApiError> {
    let id: WireDaemonId = text.parse().map_err(|_| {
        ApiError::refused(
            "invalid_daemon_id",
            "that is not a daemon id the orchestrator issues",
        )
    })?;
    let safe = id
        .as_str()
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !id.as_str().starts_with('.');
    if safe {
        Ok(id)
    } else {
        Err(ApiError::refused(
            "invalid_daemon_id",
            "a managed daemon's id has letters, digits, `-` and `_` only",
        ))
    }
}

/// What an Owner asked of `provision_daemon`.
pub struct Request {
    /// The daemon id.
    pub daemon_id: String,
    /// Where it runs.
    pub placement: ProvisionPlacement,
    /// Seconds the token stays valid.
    pub ttl_seconds: Option<u64>,
}

/// Provision `request` for `actor`: refused before anything is made when the orchestrator has no
/// enrollment address or the placement is invalid; a token (replacing an unused one, FR-011) is
/// minted only for a placement that can be delivered to, and revoked again when delivery fails.
pub async fn provision(
    service: Arc<EnrollmentService>,
    provisioner: &Provisioner,
    actor: &str,
    request: Request,
    now: u64,
) -> Result<DaemonProvisioned, ApiError> {
    let owner = UserId::new(actor).map_err(store_failed)?;
    let Some(endpoints) = service.endpoints().cloned() else {
        return Err(ApiError::refused(
            "enroll_not_configured",
            "the orchestrator has no enrollment address: start it with --enroll-listen",
        ));
    };
    let daemon = daemon_id(&request.daemon_id)?;
    let target = target_of(provisioner, &daemon, &request.placement)?;
    let kind = target.kind();
    let created = {
        let service = Arc::clone(&service);
        let owner = owner.clone();
        let bound = daemon.clone();
        let (ttl_secs, label) = (request.ttl_seconds, Some("provisioned".to_owned()));
        blocking(move || {
            service
                .create(
                    &owner,
                    &CreateToken {
                        ttl_secs,
                        label,
                        bound_daemon_id: Some(bound),
                    },
                    now,
                )
                .map_err(create_refusal)
        })
        .await?
    };
    let ca_sha256 = service.ca().fingerprint().to_owned();
    let name = daemon.to_string();
    let config = render_daemon_toml(&DaemonTomlInput {
        name: &name,
        url: &endpoints.url,
        enroll_url: &endpoints.enroll_url,
        ca_sha256: &ca_sha256,
        enrollment_token_file: &target.token_file(),
    });
    let outcome = target.deliver(&config, &created.token).await;
    let service_for_audit = Arc::clone(&service);
    let audit = |outcome: String| {
        let service = Arc::clone(&service_for_audit);
        let (actor, daemon, kind) = (actor.to_owned(), daemon.to_string(), kind);
        async move {
            let _ = blocking(move || {
                service
                    .record_provisioned(&actor, &daemon, kind, &outcome, now)
                    .map_err(store_failed)
            })
            .await;
        }
    };
    match outcome {
        Ok(delivered) => {
            provisioner.log.record(
                daemon.as_str(),
                DeliveryAttempt {
                    kind,
                    failure: None,
                    at: now,
                },
            );
            audit("delivered".to_owned()).await;
            Ok(DaemonProvisioned {
                daemon_id: daemon.to_string(),
                token_id: created.token_id,
                expires_at: created.expires_at,
                delivered,
            })
        }
        Err(DeliveryFailure { step, reason }) => {
            let reason = scrub_secrets(&reason);
            // No usable token is left behind (FR-009).
            let revoked = {
                let service = Arc::clone(&service);
                let token_id = created.token_id.clone();
                blocking(move || {
                    service
                        .revoke_token(&owner, &token_id, now)
                        .map_err(store_failed)
                })
                .await
            };
            if let Err(error) = revoked {
                tracing::error!(error = %error.message, "the token of a failed delivery was not revoked");
            }
            provisioner.log.record(
                daemon.as_str(),
                DeliveryAttempt {
                    kind,
                    failure: Some((step.clone(), reason.clone())),
                    at: now,
                },
            );
            audit(format!("failed at {step}: {reason}")).await;
            Err(ApiError::refused(
                "delivery_failed",
                format!("delivery failed at {step}: {reason}"),
            ))
        }
    }
}

fn create_refusal(refusal: CreateRefusal) -> ApiError {
    match refusal {
        CreateRefusal::TtlOutOfRange => {
            ApiError::refused("ttl_out_of_range", "a token lives 5 minutes to 24 hours")
        }
        CreateRefusal::BadLabel => ApiError::refused("invalid_label", "the label is not valid"),
        CreateRefusal::DaemonEnrolled => {
            ApiError::refused("daemon_enrolled", "that daemon id is already enrolled")
        }
        CreateRefusal::Failed(reason) => store_failed(reason),
    }
}

fn store_failed(error: impl std::fmt::Display) -> ApiError {
    super::enroll_api::store_failed(error)
}

async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    super::enroll_api::blocking(call).await
}
