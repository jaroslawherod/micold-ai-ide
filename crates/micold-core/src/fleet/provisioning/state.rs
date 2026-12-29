//! The provisioned daemon's state and its allowed transitions (data-model.md, *ProvisionState*).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::failure::{RoomWait, Step};

/// The last failed attempt, as stored and shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FailureRecord {
    /// The step that failed.
    pub step: Step,
    /// The cause's short name.
    pub cause: String,
    /// The reason text; never holds a secret.
    pub reason: String,
    /// How long the attempt ran, milliseconds.
    pub elapsed_ms: u64,
}

/// What the orchestrator last knew of a provisioned daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ProvisionState {
    /// Not running.
    Stopped,
    /// A start attempt is under way.
    Starting {
        /// The step it is on.
        step: Step,
        /// When the attempt began, unix seconds.
        since: u64,
        /// The room its pod waits for (#2915).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        waiting: Option<RoomWait>,
    },
    /// Believed running; link health comes from the registry.
    Running,
    /// Being stopped.
    Stopping,
    /// The last attempt failed.
    Failed {
        /// What failed.
        failure: FailureRecord,
    },
    /// The daemon linked but runs a version this orchestrator does not support.
    VersionMismatch {
        /// What the daemon reports.
        daemon_version: String,
        /// What the orchestrator supports.
        supported: Vec<String>,
    },
    /// Being removed; the row is deleted when it ends.
    Removing,
}

/// The state without its payload, for the transition table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateKind {
    /// [`ProvisionState::Stopped`].
    Stopped,
    /// [`ProvisionState::Starting`].
    Starting,
    /// [`ProvisionState::Running`].
    Running,
    /// [`ProvisionState::Stopping`].
    Stopping,
    /// [`ProvisionState::Failed`].
    Failed,
    /// [`ProvisionState::VersionMismatch`].
    VersionMismatch,
    /// [`ProvisionState::Removing`].
    Removing,
}

/// Why a transition is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    /// A start was asked while one is under way.
    AlreadyStarting,
    /// The table does not allow it.
    NotAllowed {
        /// From.
        from: StateKind,
        /// To.
        to: StateKind,
    },
}

impl ProvisionState {
    /// The payload-free state.
    pub fn kind(&self) -> StateKind {
        match self {
            Self::Stopped => StateKind::Stopped,
            Self::Starting { .. } => StateKind::Starting,
            Self::Running => StateKind::Running,
            Self::Stopping => StateKind::Stopping,
            Self::Failed { .. } => StateKind::Failed,
            Self::VersionMismatch { .. } => StateKind::VersionMismatch,
            Self::Removing => StateKind::Removing,
        }
    }

    /// Whether moving to `to` is allowed.
    pub fn check_transition(&self, to: StateKind) -> Result<(), TransitionError> {
        use StateKind::*;
        let from = self.kind();
        let allowed = matches!(
            (from, to),
            (Stopped | Failed, Starting)
                | (Starting, Running | Failed | Stopping | VersionMismatch)
                | (Running, Stopping | VersionMismatch)
                // What a failed start left is suspended, not removed (#2968).
                | (Failed, Stopping)
                | (VersionMismatch, Stopping)
                | (Stopping, Stopped)
                | (Stopped | Failed | Running | VersionMismatch, Removing)
        );
        if allowed {
            Ok(())
        } else if (from, to) == (Starting, Starting) {
            Err(TransitionError::AlreadyStarting)
        } else {
            Err(TransitionError::NotAllowed { from, to })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use StateKind::*;

    fn sample(kind: StateKind) -> ProvisionState {
        match kind {
            Stopped => ProvisionState::Stopped,
            Starting => ProvisionState::Starting {
                step: Step::CreatePod,
                since: 1,
                waiting: None,
            },
            Running => ProvisionState::Running,
            Stopping => ProvisionState::Stopping,
            Failed => ProvisionState::Failed {
                failure: FailureRecord {
                    step: Step::AwaitPod,
                    cause: "copy_failed".into(),
                    reason: "no".into(),
                    elapsed_ms: 5,
                },
            },
            VersionMismatch => ProvisionState::VersionMismatch {
                daemon_version: "1.0".into(),
                supported: vec!["2.0".into()],
            },
            Removing => ProvisionState::Removing,
        }
    }

    const ALL: [StateKind; 7] = [
        Stopped,
        Starting,
        Running,
        Stopping,
        Failed,
        VersionMismatch,
        Removing,
    ];

    const ALLOWED: [(StateKind, StateKind); 15] = [
        (Stopped, Starting),
        (Failed, Starting),
        (Starting, Running),
        (Starting, Failed),
        (Starting, Stopping),
        (Starting, VersionMismatch),
        (Running, Stopping),
        (Running, VersionMismatch),
        (VersionMismatch, Stopping),
        (Stopping, Stopped),
        (Stopped, Removing),
        (Failed, Removing),
        (Failed, Stopping),
        (Running, Removing),
        (VersionMismatch, Removing),
    ];

    #[test]
    fn kind_names_each_state() {
        for kind in ALL {
            assert_eq!(sample(kind).kind(), kind);
        }
    }

    #[test]
    fn exactly_the_listed_transitions_are_allowed() {
        for from in ALL {
            for to in ALL {
                let result = sample(from).check_transition(to);
                if ALLOWED.contains(&(from, to)) {
                    assert_eq!(result, Ok(()), "{from:?} -> {to:?}");
                } else {
                    assert!(result.is_err(), "{from:?} -> {to:?} should be refused");
                }
            }
        }
    }

    #[test]
    fn a_second_start_is_already_starting() {
        assert_eq!(
            sample(Starting).check_transition(Starting),
            Err(TransitionError::AlreadyStarting)
        );
        assert_eq!(
            sample(Running).check_transition(Starting),
            Err(TransitionError::NotAllowed {
                from: Running,
                to: Starting
            })
        );
    }

    #[test]
    fn state_round_trips_through_json_tagged_by_state() {
        let json = serde_json::to_value(sample(Starting)).unwrap();
        assert_eq!(json["state"], "starting");
        assert_eq!(json["step"], "create_pod");
        for kind in ALL {
            let value = serde_json::to_value(sample(kind)).unwrap();
            let back: ProvisionState = serde_json::from_value(value).unwrap();
            assert_eq!(back, sample(kind));
        }
    }
}
