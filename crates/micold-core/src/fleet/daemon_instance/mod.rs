//! `DaemonTemplate` and `DaemonInstance` (`micold.dev/v1alpha1`, #2689, data-model.md): the
//! types, their CRD manifests, the pure reconcile the listener executes, retry bounds and names.
//! No I/O: the listener and the orchestrator's `crd` backend are in `micold-daemon`.

pub mod crd;
pub mod names;
pub mod reconcile;
pub mod retry;
pub mod room;
pub mod spec;
pub mod workload;

pub use spec::{
    settings_for, DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec,
    DaemonTemplateStatus, ParentRef, Phase, Reason, ResourceQuantities, Resources, Retention, Role,
    Roles, Storage, TemplateEnv, TemplateRef, TemplateSecret,
};
