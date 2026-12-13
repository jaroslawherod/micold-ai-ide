//! Provisioning a managed daemon (#1731): the `daemon.toml` the orchestrator renders for it, the
//! placement it is delivered to, the enrollment state shown in Settings → Daemons and the bounded
//! record of delivery attempts. Pure: no file, no network, no secret value (FR-003).

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use super::auth::{EnrollmentRow, EnrollmentState as TokenState};
use crate::client_api::messages::ProvisionPlacement;

/// Where the delivered daemon keeps its enrollment token, relative to its configuration directory.
pub const TOKEN_FILE_NAME: &str = "secrets/enroll.token";

/// The last attempts kept per daemon id, and the daemon ids kept: a small, bounded memory.
const ATTEMPTS_PER_DAEMON: usize = 4;
const MAX_DAEMONS: usize = 256;

/// Where a managed daemon runs, with what each kind needs to be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// The orchestrator's own host.
    Host,
    /// A host reached over SSH.
    Ssh { target: String },
    /// A running container.
    Container { runtime: String, container: String },
    /// A Kubernetes namespace the Owner prepared.
    Pod { context: String, namespace: String },
}

/// Why a placement was refused before anything was made (`invalid_placement`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidPlacement(pub String);

impl Placement {
    /// The kind's wire name.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Ssh { .. } => "ssh",
            Self::Container { .. } => "container",
            Self::Pod { .. } => "pod",
        }
    }

    /// Validate the wire form: a known kind with every field it needs, none blank.
    pub fn from_wire(wire: &ProvisionPlacement) -> Result<Self, InvalidPlacement> {
        let need = |field: &Option<String>, name: &str| {
            field
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| InvalidPlacement(format!("`{name}` is required for {}", wire.kind)))
        };
        match wire.kind.as_str() {
            "host" => Ok(Self::Host),
            "ssh" => Ok(Self::Ssh {
                target: need(&wire.ssh_target, "ssh_target")?,
            }),
            "container" => Ok(Self::Container {
                runtime: need(&wire.runtime, "runtime")?,
                container: need(&wire.container, "container")?,
            }),
            "pod" => Ok(Self::Pod {
                context: need(&wire.context, "context")?,
                namespace: need(&wire.namespace, "namespace")?,
            }),
            other => Err(InvalidPlacement(format!("unknown kind `{other}`"))),
        }
    }
}

/// What the rendered `daemon.toml` names. Paths, never secret values.
pub struct DaemonTomlInput<'a> {
    /// The daemon's name, its bound daemon id.
    pub name: &'a str,
    /// The orchestrator's link URL.
    pub url: &'a str,
    /// Where the daemon enrolls.
    pub enroll_url: &'a str,
    /// SHA-256 of the orchestrator's CA certificate, lower-case hex.
    pub ca_sha256: &'a str,
    /// Absolute path of the token file on the placement.
    pub enrollment_token_file: &'a str,
}

/// A managed host daemon's whole `daemon.toml`: its name, `kind = "host"`, the automatic socket,
/// and an `[orchestrator]` section with `url`, `enroll_url`, `ca_sha256` and
/// `enrollment_token_file` only (validation rule O4 forbids the key and certificate paths beside a
/// token file). Container and pod placements (M3) add their own `[listen]` and `[auth]`.
pub fn render_daemon_toml(input: &DaemonTomlInput<'_>) -> String {
    let quoted = |text: &str| toml::Value::String(text.to_owned()).to_string();
    format!(
        "schema = 1\n[daemon]\nname = {}\nkind = \"host\"\n[listen]\nsocket = \"auto\"\n\
         [orchestrator]\nurl = {}\nenroll_url = {}\nca_sha256 = {}\nenrollment_token_file = {}\n",
        quoted(input.name),
        quoted(input.url),
        quoted(input.enroll_url),
        quoted(input.ca_sha256),
        quoted(input.enrollment_token_file),
    )
}

/// How far a managed daemon's enrollment has got (FR-006), derived, never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnrollmentState {
    /// A token waits to be used.
    Pending { expires_at: u64 },
    /// The daemon enrolled.
    Enrolled,
    /// The token expired unused.
    Expired,
    /// The token was revoked unused.
    Revoked,
    /// An enroll with the token was refused.
    Refused { reason: String },
    /// The last delivery failed at `step`; its token is revoked.
    DeliveryFailed { step: String, reason: String },
}

impl EnrollmentState {
    /// The wire name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending { .. } => "pending",
            Self::Enrolled => "enrolled",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::Refused { .. } => "refused",
            Self::DeliveryFailed { .. } => "delivery_failed",
        }
    }
}

/// One delivery's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryAttempt {
    /// The placement kind's wire name.
    pub kind: &'static str,
    /// `None` when it delivered, else the failing step and a reason (never a secret).
    pub failure: Option<(String, String)>,
    /// Unix seconds.
    pub at: u64,
}

/// The state of a daemon id: `enrolled` (it holds a certificate), its newest token's row, and its
/// latest delivery attempt. Enrolled beats a failed delivery, which beats the token's own state; a
/// recorded refusal beats an expired, revoked or pending token.
pub fn derive_state(
    enrolled: bool,
    newest_token: Option<&EnrollmentRow>,
    latest_attempt: Option<&DeliveryAttempt>,
    now: u64,
) -> Option<EnrollmentState> {
    if enrolled {
        return Some(EnrollmentState::Enrolled);
    }
    if let Some((step, reason)) = latest_attempt.and_then(|attempt| attempt.failure.clone()) {
        return Some(EnrollmentState::DeliveryFailed { step, reason });
    }
    let row = newest_token?;
    if let Some(reason) = &row.refused_reason {
        return Some(EnrollmentState::Refused {
            reason: reason.clone(),
        });
    }
    Some(match row.state(now) {
        TokenState::Pending => EnrollmentState::Pending {
            expires_at: row.expires_at,
        },
        TokenState::Redeemed => EnrollmentState::Enrolled,
        TokenState::Revoked => EnrollmentState::Revoked,
        TokenState::Expired => EnrollmentState::Expired,
    })
}

/// The last few delivery attempts per daemon id, in memory (FR-012: nothing is stored).
#[derive(Debug, Default)]
pub struct DeliveryLog {
    attempts: Mutex<BTreeMap<String, VecDeque<DeliveryAttempt>>>,
}

impl DeliveryLog {
    /// Remember `attempt` for `daemon`. A success clears the failures before it.
    pub fn record(&self, daemon: &str, attempt: DeliveryAttempt) {
        let mut all = self.attempts.lock().unwrap_or_else(PoisonError::into_inner);
        if !all.contains_key(daemon) && all.len() >= MAX_DAEMONS {
            if let Some(oldest) = all
                .iter()
                .min_by_key(|(_, queue)| queue.back().map_or(0, |last| last.at))
                .map(|(id, _)| id.clone())
            {
                all.remove(&oldest);
            }
        }
        let queue = all.entry(daemon.to_owned()).or_default();
        if attempt.failure.is_none() {
            queue.clear();
        }
        queue.push_back(attempt);
        while queue.len() > ATTEMPTS_PER_DAEMON {
            queue.pop_front();
        }
    }

    /// The newest attempt for `daemon`.
    pub fn latest(&self, daemon: &str) -> Option<DeliveryAttempt> {
        let all = self.attempts.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(daemon).and_then(|queue| queue.back().cloned())
    }

    /// Forget `daemon`'s attempts (it enrolled).
    pub fn clear(&self, daemon: &str) {
        self.attempts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(daemon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon_config::parse;

    fn input() -> DaemonTomlInput<'static> {
        DaemonTomlInput {
            name: "box-1",
            url: "https://orch.example:8443",
            enroll_url: "https://orch.example:8444/enroll",
            ca_sha256: "ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12",
            enrollment_token_file: "/home/u/.micold/secrets/enroll.token",
        }
    }

    #[test]
    fn the_rendered_config_passes_the_daemons_own_validation_and_names_the_token_file_only() {
        let text = render_daemon_toml(&input());
        let config = parse(&text, "daemon.toml").unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        let o = config.orchestrator.unwrap();
        assert_eq!(
            o.enrollment_token_file.unwrap().path().to_str(),
            Some("/home/u/.micold/secrets/enroll.token")
        );
        assert!(o.cert_file.is_none() && o.key_file.is_none());
        assert_eq!(
            o.enroll_url.as_deref(),
            Some("https://orch.example:8444/enroll")
        );
        let keys: Vec<&str> = text
            .lines()
            .filter_map(|line| line.split_once(" = ").map(|(key, _)| key))
            .collect();
        assert_eq!(
            keys,
            [
                "schema",
                "name",
                "kind",
                "socket",
                "url",
                "enroll_url",
                "ca_sha256",
                "enrollment_token_file"
            ],
            "no secret value or key path: {text}"
        );
    }

    #[test]
    fn a_path_with_a_quote_cannot_break_out_of_its_string() {
        let mut i = input();
        i.enrollment_token_file = "/x\"\nurl = \"https://evil";
        let text = render_daemon_toml(&i);
        let config = parse(&text, "daemon.toml").unwrap();
        assert_eq!(
            config.orchestrator.unwrap().url.as_deref(),
            Some("https://orch.example:8443")
        );
    }

    fn row(redeemed: Option<u64>, revoked: Option<u64>, refused: Option<&str>) -> EnrollmentRow {
        EnrollmentRow {
            token_id: "t".into(),
            label: None,
            bound_daemon_id: None,
            created_by: None,
            created_at: 10,
            expires_at: 100,
            used_by_daemon: None,
            redeemed_at: redeemed,
            revoked_at: revoked,
            refused_reason: refused.map(str::to_owned),
        }
    }

    fn failed() -> DeliveryAttempt {
        DeliveryAttempt {
            kind: "host",
            failure: Some(("write".into(), "disk full".into())),
            at: 50,
        }
    }

    #[test]
    fn each_of_the_six_states_is_derived_with_its_precedence() {
        let pending = row(None, None, None);
        assert_eq!(
            derive_state(false, Some(&pending), None, 20),
            Some(EnrollmentState::Pending { expires_at: 100 })
        );
        assert_eq!(
            derive_state(false, Some(&pending), None, 100),
            Some(EnrollmentState::Expired)
        );
        assert_eq!(
            derive_state(false, Some(&row(None, Some(30), None)), None, 40),
            Some(EnrollmentState::Revoked)
        );
        assert_eq!(
            derive_state(
                false,
                Some(&row(None, None, Some("token_expired"))),
                None,
                20
            ),
            Some(EnrollmentState::Refused {
                reason: "token_expired".into()
            })
        );
        assert_eq!(
            derive_state(false, Some(&pending), Some(&failed()), 20),
            Some(EnrollmentState::DeliveryFailed {
                step: "write".into(),
                reason: "disk full".into()
            })
        );
        assert_eq!(
            derive_state(true, Some(&pending), Some(&failed()), 20),
            Some(EnrollmentState::Enrolled)
        );
        assert_eq!(derive_state(false, None, None, 20), None);
    }

    #[test]
    fn the_delivery_log_is_bounded_and_a_success_clears_the_failures() {
        let log = DeliveryLog::default();
        for at in 0..10 {
            log.record("d", DeliveryAttempt { at, ..failed() });
        }
        assert_eq!(log.latest("d").unwrap().at, 9);
        assert!(log.attempts.lock().unwrap()["d"].len() <= ATTEMPTS_PER_DAEMON);
        log.record(
            "d",
            DeliveryAttempt {
                kind: "host",
                failure: None,
                at: 11,
            },
        );
        assert_eq!(log.attempts.lock().unwrap()["d"].len(), 1);
        for n in 0..(MAX_DAEMONS + 5) {
            log.record(&format!("x{n}"), failed());
        }
        assert!(log.attempts.lock().unwrap().len() <= MAX_DAEMONS);
    }

    fn wire(kind: &str) -> ProvisionPlacement {
        ProvisionPlacement {
            kind: kind.into(),
            ssh_target: None,
            runtime: None,
            container: None,
            context: None,
            namespace: None,
        }
    }

    #[test]
    fn a_placement_needs_its_kinds_fields_and_a_known_kind() {
        assert_eq!(Placement::from_wire(&wire("host")), Ok(Placement::Host));
        assert!(Placement::from_wire(&wire("ssh")).is_err());
        assert!(Placement::from_wire(&wire("vm")).is_err());
        let ssh = ProvisionPlacement {
            ssh_target: Some(" box ".into()),
            ..wire("ssh")
        };
        assert_eq!(
            Placement::from_wire(&ssh),
            Ok(Placement::Ssh {
                target: "box".into()
            })
        );
        let blank = ProvisionPlacement {
            namespace: Some("  ".into()),
            context: Some("c".into()),
            ..wire("pod")
        };
        assert!(Placement::from_wire(&blank).is_err());
    }
}
