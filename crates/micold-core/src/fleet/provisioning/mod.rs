//! The pure types of daemon provisioning in the orchestrator (#1957, data-model.md): what kinds
//! exist, their settings and validation, the provisioned daemon's state machine and the rules the
//! orchestrator applies before it acts. No I/O: the `Supervisor` and the per-kind adapters are in
//! `micold-daemon`.

pub mod failure;
pub mod kind;
pub mod pod;
pub mod rules;
pub mod settings;
pub mod state;
pub mod worker_file;

pub use failure::{
    EventSink, FailureCause, LinkRefusedReason, ProvisionEvent, ProvisionFailure, Room, RoomWait,
    Step,
};
pub use kind::ProvisionKind;
pub use rules::{check_version, may_replace, ReplaceRefusal, VersionVerdict};
pub use settings::{validate, AllowedSecret, FieldError, KindSettings, KubernetesSettings};
pub use state::{FailureRecord, ProvisionState, StateKind, TransitionError};
