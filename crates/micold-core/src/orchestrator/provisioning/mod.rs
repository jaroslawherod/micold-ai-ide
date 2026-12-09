//! The pure types of daemon provisioning in the orchestrator (#1957, data-model.md): what kinds
//! exist, their settings and validation, the provisioned daemon's state machine and the rules the
//! orchestrator applies before it acts. No I/O: the `Supervisor` and the per-kind adapters are in
//! `micold-daemon`.
