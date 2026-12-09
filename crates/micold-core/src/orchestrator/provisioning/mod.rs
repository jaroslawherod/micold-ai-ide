//! The pure types of daemon provisioning in the orchestrator (#1957, data-model.md): what kinds
//! exist, their settings and validation, the provisioned daemon's state machine and the rules the
//! orchestrator applies before it acts. No I/O: the `Supervisor` and the per-kind adapters are in
//! `micold-daemon`.

pub mod container;
pub mod kind;
pub mod rules;
pub mod settings;
pub mod state;

pub use kind::ProvisionKind;
pub use rules::{
    check_version, may_replace, pin_fingerprint, require_pinned, PinRefusal, ReplaceRefusal,
    VersionVerdict,
};
pub use settings::{
    validate, AllowedSecret, FieldError, ImageSelection, KindSettings, ResourceLimits,
};
pub use state::{FailureRecord, ProvisionState, StateKind, TransitionError};
