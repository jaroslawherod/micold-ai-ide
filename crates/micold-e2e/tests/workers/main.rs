//! The `workers` suite (#2915, specs/2915-worker-pods/quickstart.md B): each worker of a coordinator in a pod of its own, end to end
//! on kind, on the release of `scripts/e2e/e2e-kind-workers.sh`: three places, so one coordinator and two workers. `rows` has W1 to W9;
//! `tuning` the values of a project and `proposals` how they are asked for and answered (#2996), `additions` its harness additions,
//! `flow` the flow of a project that its worker runs with a model that follows a script (#3060),
//! `reach` what these pods can reach on the network (#3015), `crew` a coordinator in its own pod and what the tests read of its workers.

// The coordinator suite's rig (a project's access, the reading of a refusal) and the tokens suite's helpers.
#[allow(dead_code)]
#[path = "../coordinator/rig.rs"]
mod rig;
#[allow(dead_code)]
#[path = "../tokens/support.rs"]
mod support;

mod additions;
mod crew;
mod flow;
mod proposals;
mod reach;
mod rows;
mod tuning;
