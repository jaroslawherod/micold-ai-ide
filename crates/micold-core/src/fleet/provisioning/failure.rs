//! Steps, failure causes and their reason texts for a pod start (#1957, contracts/provisioner.md).
//! One text per cause. Neutral: nothing here knows a container runtime, SSH or the cluster API.

use std::sync::Arc;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use crate::platform::cancel::CancelToken;

/// How many trailing lines of a tool's output a reason carries.
pub const OUTPUT_LINES: usize = 40;

/// One start step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Create the Secrets holding the daemon's configuration and enrollment token.
    CreateSecrets,
    /// Create the persistent volume claim.
    CreateVolume,
    /// Create the pod.
    CreatePod,
    /// Wait for the pod to run.
    AwaitPod,
    /// Wait for the daemon to link to the orchestrator.
    AwaitLink,
    /// Check the daemon's version.
    VersionCheck,
}

impl Step {
    /// The label the row shows.
    pub fn label(self) -> &'static str {
        match self {
            Step::CreateSecrets => "creating the secrets",
            Step::CreateVolume => "creating the volume",
            Step::CreatePod => "creating the pod",
            Step::AwaitPod => "waiting for the pod",
            Step::AwaitLink => "waiting for the daemon to link",
            Step::VersionCheck => "checking the daemon version",
        }
    }
}

/// Why the orchestrator refused a daemon's link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkRefusedReason {
    /// The daemon's version is not one this orchestrator supports.
    VersionMismatch {
        /// What the daemon reports.
        found: String,
        /// The versions the orchestrator supports.
        supported: Vec<String>,
    },
}

/// Why a step failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureCause {
    /// The orchestrator refused the daemon's link.
    LinkRefused(LinkRefusedReason),
    /// The daemon did not link within the bound.
    LinkTimeout,
    /// The orchestrator's ServiceAccount may not do this.
    RbacDenied {
        /// The verb.
        verb: String,
        /// The resource.
        resource: String,
    },
    /// The cluster's quota refused the pod or volume.
    QuotaExceeded,
    /// The named storage class does not exist.
    StorageClassMissing,
    /// A sign-in secret the daemon is allowed to use does not exist in the namespace.
    SecretMissing {
        /// The secret's name.
        name: String,
    },
    /// The project repository could not be cloned into the pod.
    CloneFailed,
    /// A cluster object of the name exists that this orchestrator did not create.
    NameClash,
    /// No node can run the pod.
    PodUnschedulable,
    /// The daemon runs another version than the orchestrator supports.
    VersionMismatch {
        /// What the daemon reports.
        found: String,
        /// What this orchestrator expects.
        expected: String,
    },
    /// The step outlived its bound.
    TimedOut {
        /// The bound it outlived.
        bound: Duration,
    },
    /// The orchestrator stopped while the start ran; the row is restored on the next start.
    Interrupted,
    /// The owner stopped the start.
    Cancelled,
    /// The operation is not supported yet for this kind.
    Unsupported,
    /// The provisioning task failed unexpectedly.
    Internal,
    /// The `crd` backend's listener wrote no status in time, or its lease is stale (#2689).
    ListenerNotRunning,
    /// The image could not be pulled within the bound.
    ImagePull,
    /// The volume could not be made or bound within the bound.
    StorageFailed,
    /// The volume is gone or holds no certificate of a daemon that enrolled: an id enrolls once, so
    /// it can never link again (#3074).
    VolumeReplaced,
    /// The cluster had no room for the pod within the bound (#2915): no failed attempt.
    NoRoom(Room),
}

/// What a pod waits for (#2915 research R4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Room {
    /// A place of the template.
    Place,
    /// A node that can take it.
    Node,
    /// The namespace's quota.
    Quota,
}

/// A start that waits for room, with the cluster's own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoomWait {
    /// What it waits for.
    pub room: Room,
    /// Why, in plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl FailureCause {
    /// The cause text.
    pub fn text(&self) -> String {
        match self {
            FailureCause::LinkRefused(LinkRefusedReason::VersionMismatch { found, supported }) => {
                format!(
                    "the daemon linked but runs version {found}; this orchestrator supports {}",
                    supported.join(", ")
                )
            }
            FailureCause::LinkTimeout => {
                "the daemon started but did not link to the orchestrator in time".into()
            }
            FailureCause::RbacDenied { verb, resource } => format!(
                "the cluster refused to {verb} {resource} for the orchestrator's service account"
            ),
            FailureCause::QuotaExceeded => "the cluster's quota refused the request".into(),
            FailureCause::StorageClassMissing => {
                "the storage class does not exist in the cluster".into()
            }
            FailureCause::SecretMissing { name } => {
                format!("the sign-in secret {name} does not exist in the namespace")
            }
            FailureCause::CloneFailed => "the project repository could not be cloned".into(),
            FailureCause::NameClash => "an object of that name exists that was not created by this orchestrator; it was left alone".into(),
            FailureCause::PodUnschedulable => "no node can run the pod".into(),
            FailureCause::VersionMismatch { found, expected } => format!(
                "the daemon runs version {found} but this orchestrator expects {expected}"
            ),
            FailureCause::TimedOut { bound } => {
                format!("did not finish within {}", bound_text(*bound))
            }
            FailureCause::Interrupted => "the orchestrator stopped while this was running".into(),
            FailureCause::Cancelled => "stopped by you".into(),
            FailureCause::Unsupported => "not supported yet".into(),
            FailureCause::Internal => "the provisioning task failed unexpectedly".into(),
            FailureCause::ListenerNotRunning => {
                "the daemon listener is not running; no daemon instance was acted on".into()
            }
            FailureCause::ImagePull => "the daemon image could not be pulled".into(),
            FailureCause::StorageFailed => "the daemon volume could not be made or bound".into(),
            FailureCause::VolumeReplaced => {
                "the daemon's volume was replaced and it cannot enrol again".into()
            }
            FailureCause::NoRoom(Room::Place) => "the template's instance limit is reached".into(),
            FailureCause::NoRoom(Room::Node) => "no node has room for the pod".into(),
            FailureCause::NoRoom(Room::Quota) => "the namespace's quota is used up".into(),
        }
    }

    /// Whether the text is followed by the failing tool's output.
    fn has_output(&self) -> bool {
        !matches!(
            self,
            FailureCause::Cancelled
                | FailureCause::Interrupted
                | FailureCause::Unsupported
                | FailureCause::Internal
                | FailureCause::ListenerNotRunning
                | FailureCause::TimedOut { .. }
                | FailureCause::LinkTimeout
                | FailureCause::VolumeReplaced
                | FailureCause::LinkRefused(_)
        )
    }
}

/// `15 minutes`, `120 seconds`: whole minutes when it is a whole number of them.
fn bound_text(bound: Duration) -> String {
    let secs = bound.as_secs();
    if secs >= 60 && secs.is_multiple_of(60) {
        let minutes = secs / 60;
        format!("{minutes} minute{}", if minutes == 1 { "" } else { "s" })
    } else {
        format!("{secs} second{}", if secs == 1 { "" } else { "s" })
    }
}

/// A failed start: the step, the cause and the output of the tool that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisionFailure {
    /// The step that failed.
    pub step: Step,
    /// Why.
    pub cause: FailureCause,
    /// The failing tool's output; may be empty.
    pub output: String,
}

impl ProvisionFailure {
    /// A failure with no tool output.
    pub fn new(step: Step, cause: FailureCause) -> Self {
        Self {
            step,
            cause,
            output: String::new(),
        }
    }

    /// The same failure carrying `output`.
    pub fn with_output(mut self, output: impl Into<String>) -> Self {
        self.output = output.into();
        self
    }

    /// `"<step label> failed: <cause text>"`, then the last [`OUTPUT_LINES`] lines of the output
    /// where the cause has one.
    pub fn reason(&self) -> String {
        let head = format!("{} failed: {}", self.step.label(), self.cause.text());
        let lines: Vec<&str> = self.output.lines().collect();
        if !self.cause.has_output() || lines.iter().all(|l| l.trim().is_empty()) {
            return head;
        }
        let tail = &lines[lines.len().saturating_sub(OUTPUT_LINES)..];
        format!("{head}\n{}", tail.join("\n"))
    }
}

/// What a start reports as it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvisionEvent {
    /// A step began.
    Entered(Step),
    /// The pod waits for room; the next [`ProvisionEvent::Entered`] ends the wait.
    Waiting(RoomWait),
}

/// Receives a start's events.
pub type EventSink = Arc<dyn Fn(ProvisionEvent) + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_names_the_step_and_the_cause() {
        let failure = ProvisionFailure::new(
            Step::CreatePod,
            FailureCause::RbacDenied {
                verb: "create".into(),
                resource: "pods".into(),
            },
        );
        let reason = failure.reason();
        assert!(reason.starts_with("creating the pod failed:"), "{reason}");
        assert!(reason.contains("create pods"), "{reason}");
    }

    #[test]
    fn every_cause_text_names_itself() {
        let cases = [
            (
                FailureCause::LinkRefused(LinkRefusedReason::VersionMismatch {
                    found: "1.0".into(),
                    supported: vec!["2.0".into(), "2.1".into()],
                }),
                "2.0, 2.1",
            ),
            (FailureCause::LinkTimeout, "link"),
            (FailureCause::QuotaExceeded, "quota"),
            (FailureCause::StorageClassMissing, "storage class"),
            (
                FailureCause::SecretMissing {
                    name: "micold-signin-claude".into(),
                },
                "micold-signin-claude",
            ),
            (FailureCause::CloneFailed, "clone"),
            (FailureCause::NameClash, "not created by this orchestrator"),
            (FailureCause::PodUnschedulable, "no node"),
            (
                FailureCause::VersionMismatch {
                    found: "1.0".into(),
                    expected: "2.0".into(),
                },
                "1.0",
            ),
            (FailureCause::Interrupted, "stopped"),
            (FailureCause::Cancelled, "stopped by you"),
            (FailureCause::Unsupported, "not supported"),
            (FailureCause::Internal, "unexpectedly"),
            (FailureCause::ListenerNotRunning, "listener is not running"),
            (FailureCause::VolumeReplaced, "cannot enrol again"),
        ];
        for (cause, needle) in cases {
            let text = cause.text();
            assert!(text.contains(needle), "{cause:?}: {text}");
        }
    }

    #[test]
    fn a_timeout_names_its_bound_in_minutes_or_seconds() {
        let text = |secs| {
            FailureCause::TimedOut {
                bound: Duration::from_secs(secs),
            }
            .text()
        };
        assert_eq!(text(900), "did not finish within 15 minutes");
        assert_eq!(text(60), "did not finish within 1 minute");
        assert_eq!(text(90), "did not finish within 90 seconds");
        assert_eq!(text(1), "did not finish within 1 second");
    }

    #[test]
    fn output_follows_the_reason_for_a_cause_that_has_one_and_is_cut_to_forty_lines() {
        let output: String = (0..60).map(|n| format!("line {n}\n")).collect();
        let failure =
            ProvisionFailure::new(Step::CreatePod, FailureCause::CloneFailed).with_output(output);
        let reason = failure.reason();
        assert!(
            reason.contains("line 59") && reason.contains("line 20"),
            "{reason}"
        );
        assert!(!reason.contains("line 19\n"), "{reason}");

        let quiet =
            ProvisionFailure::new(Step::AwaitLink, FailureCause::LinkTimeout).with_output("noise");
        assert!(!quiet.reason().contains("noise"));
        let blank =
            ProvisionFailure::new(Step::CreatePod, FailureCause::CloneFailed).with_output("  \n\n");
        assert_eq!(
            blank.reason(),
            format!(
                "creating the pod failed: {}",
                FailureCause::CloneFailed.text()
            )
        );
    }

    #[test]
    fn a_step_serializes_in_snake_case() {
        assert_eq!(
            serde_json::to_string(&Step::AwaitLink).unwrap(),
            "\"await_link\""
        );
        let back: Step = serde_json::from_str("\"create_secrets\"").unwrap();
        assert_eq!(back, Step::CreateSecrets);
    }

    #[test]
    fn the_cancel_token_is_shared_by_clones() {
        let token = CancelToken::new();
        let other = token.clone();
        assert!(!token.is_cancelled());
        other.cancel();
        assert!(token.is_cancelled());
    }
}
